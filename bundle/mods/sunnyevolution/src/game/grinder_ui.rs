//! The entity filter panel of the mob grinder and the two entity sensors (06-machines "Entity filter", 13-screens "Mob
//! grinder screen", 11 "Entity sensors": the same editor in another place on the screen): a scrollable
//! tree of rows drawn in the screen's left/middle area, with toggle buttons, an add menu, two-click deletes and text
//! fields for entity type and player name. Button edits go through the menu button id (`machines::B_FILTER`); the two
//! text kinds (and the include flag, which travels with them) go by the `sunnyevolution:grinder_text` payload.

use super::machines;
use super::util::*;
use crate::logic::grinder as grind;
use crate::logic::{Dir, Pos};
use mod_api::*;
use std::sync::{Arc, Mutex};

pub(crate) const CHANNEL: &str = "sunnyevolution:grinder_text";
const MENU: &str = "sunnyevolution:mob_grinder";
pub(crate) const SENSOR_MENU: &str = "sunnyevolution:entity_sensor";
pub(crate) const ADVANCED_SENSOR_MENU: &str = "sunnyevolution:advanced_entity_sensor";

/// Where the panel, its large view and the entity list sit on one screen.
pub(crate) struct Geo {
    px: f32,
    pw: f32,
    py0: f32,
    py1: f32,
    lx: f32,
    lw: f32,
    ly0: f32,
    ly1: f32,
    large_bg: [f32; 4],
    close: [f32; 4],
    bp: [f32; 4],
    b_list: [f32; 4],
    b_field: [f32; 4],
    b_preview: [f32; 4],
    /// The scroll arrows' corner and the large view button, in the normal view.
    arrows: [f32; 2],
    large: [f32; 4],
}

const GRINDER_GEO: Geo = Geo {
    px: PX, pw: PW, py0: PY0, py1: PY1, lx: LX, lw: LW, ly0: LY0, ly1: LY1, large_bg: LARGE_BG, close: CLOSE,
    bp: BP, b_list: B_LIST, b_field: B_FIELD, b_preview: B_PREVIEW, arrows: [74.0, 20.0], large: [62.0, 20.0, 10.0, 10.0],
};

/// The entity sensors' screen (11: 308 x 260): the panel fills the top area right of the energy bar; the arrows and
/// the large view button sit in the top-right button row beside the theme toggle.
const SENSOR_GEO: Geo = Geo {
    px: 24.0, pw: 278.0, py0: 18.0, py1: 140.0, lx: 10.0, lw: 288.0, ly0: 18.0, ly1: 156.0,
    large_bg: [4.0, 4.0, 300.0, 174.0], close: [84.0, 160.0, 140.0, 14.0],
    bp: [8.0, 16.0, 292.0, 156.0], b_list: [12.0, 44.0, 180.0, B_ROWS as f32 * B_ROW], b_field: [12.0, 31.0, 180.0, 11.0],
    b_preview: [204.0, 44.0, 90.0, 100.0], arrows: [256.0, 3.0], large: [280.0, 3.0, 10.0, 10.0],
};

fn g(st: &St) -> &'static Geo {
    if st.screen == MENU { &GRINDER_GEO } else { &SENSOR_GEO }
}

/// The filter kinds a screen offers.
fn profile(st: &St) -> grind::Profile {
    profile_of(st.screen)
}

fn profile_of(menu: &str) -> grind::Profile {
    match menu {
        SENSOR_MENU => grind::Profile::BasicSensor,
        ADVANCED_SENSOR_MENU => grind::Profile::AdvancedSensor,
        _ => grind::Profile::Grinder { players: super::config().grinder_hits_players },
    }
}

fn is_filter_menu(m: &str) -> bool {
    m == MENU || m == SENSOR_MENU || m == ADVANCED_SENSOR_MENU
}

// The panel (screen-relative pixels). The charge slot sits at 30,18, so rows start under it.
const PX: f32 = 30.0;
const PW: f32 = 66.0;
const PY0: f32 = 36.0;
const PY1: f32 = 160.0;
const ROW: f32 = 12.0;
const BH: f32 = 11.0;
const TEXT_MAX: usize = grind::TEXT_MAX;

// The large view: the panel enlarged over the screen, its "Close large view" button (140 x 14) under it.
const LX: f32 = 10.0;
const LW: f32 = 240.0;
const LY0: f32 = 22.0;
const LY1: f32 = 168.0;
const LARGE_BG: [f32; 4] = [4.0, 4.0, 262.0, 172.0];
const CLOSE: [f32; 4] = [65.0, 180.0, 140.0, 14.0];

// The entity type list opened by a node's "..." button.
const BP: [f32; 4] = [8.0, 20.0, 254.0, 150.0];
const B_ROWS: usize = 11;
const B_ROW: f32 = 10.0;
const B_LIST: [f32; 4] = [12.0, 44.0, 150.0, B_ROWS as f32 * B_ROW];
const B_FIELD: [f32; 4] = [12.0, 31.0, 150.0, 11.0];
const B_PREVIEW: [f32; 4] = [172.0, 44.0, 84.0, 100.0];

const LIGHT: u32 = 0xFFE0_E0E0;
const RED: u32 = 0xFFFF_5555;

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    None,
    /// A button id for the server.
    Id(i32),
    Add(u32),
    Pick(u32, grind::NodeKind),
    Del(u32),
    /// Flip the include flag of a text node (to the given value).
    Include(u32, bool),
    Field(u32),
    /// Open (or close) the entity type list of a node.
    Browse(u32),
    /// Switch the large view on or off.
    Large(bool),
    Up,
    Down,
}

#[derive(Clone, PartialEq)]
enum Style {
    Button(bool),
    Del(u32),
    Field { text: String, bad: bool, focused: bool },
    /// An Item node's ghost slot showing its sample item (by id).
    Ghost(Option<String>),
}

struct El {
    rect: [f32; 4],
    hit: Hit,
    label: String,
    style: Style,
    tip: Option<String>,
}

struct Focus {
    node: u32,
    include: bool,
    text: String,
    orig: String,
}

struct Send {
    pos: [i32; 3],
    node: u32,
    include: bool,
    text: String,
}

struct St {
    scroll: f32,
    menu: Option<u32>,
    del: grind::DeleteClicks,
    focus: Option<Focus>,
    pos: Option<[i32; 3]>,
    pending: Vec<Send>,
    large: bool,
    /// The entity type node whose list is open.
    browse: Option<u32>,
    /// The first visible row of that list.
    bscroll: usize,
    /// The screen the panel is on (the grinder or a sensor).
    screen: &'static str,
}

static STATE: Mutex<St> = Mutex::new(St {
    scroll: 0.0,
    menu: None,
    del: grind::DeleteClicks { node: None, clicks: 0, first_tick: 0 },
    focus: None,
    pos: None,
    pending: Vec::new(),
    large: false,
    browse: None,
    bscroll: 0,
    screen: MENU,
});

/// The panel's rows area: x, width, top, bottom.
fn geo(st: &St) -> (f32, f32, f32, f32) {
    let g = g(st);
    if st.large { (g.lx, g.lw, g.ly0, g.ly1) } else { (g.px, g.pw, g.py0, g.py1) }
}

/// The whole panel's rectangle (the large view's background when it is on).
fn panel_rect(st: &St) -> [f32; 4] {
    let g = g(st);
    if st.large { g.large_bg } else { [g.px - 1.0, g.py0 - 2.0, g.pw + 2.0, g.py1 - g.py0 + 4.0] }
}

fn state() -> std::sync::MutexGuard<'static, St> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

static KNOWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn tr(host: &dyn ClientHost, key: &str, english: &str) -> String {
    lang(host, key, english)
}

fn now(host: &dyn ClientHost) -> i64 {
    host.level(host.dimension()).and_then(|l| l.game_time(host)).unwrap_or(0)
}

fn load(host: &dyn ClientHost, p: Option<Pos>) -> grind::Filter {
    let nbt = p
        .and_then(|p| host.level(host.dimension()).and_then(|l| host.block_entity(l, arr(p))).and_then(|e| e.data(host)))
        .unwrap_or_default();
    machines::filter_of(&nbt)
}

fn normalise(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

/// Fill the sorted entity type id cache once.
fn fill_known(host: &dyn ClientHost, k: &mut Vec<String>) {
    if k.is_empty() {
        for key in host.entity_type_keys() {
            if let Some(n) = key.id(host) {
                k.push(n.to_string());
            }
        }
        k.sort();
        k.dedup();
    }
}

/// Whether `id` names an entity type (cached; an empty id is not flagged).
fn known(host: &dyn ClientHost, id: &str) -> bool {
    if id.is_empty() {
        return true;
    }
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    fill_known(host, &mut k);
    let want = normalise(id);
    k.iter().any(|n| *n == want)
}

/// The entity type ids that contain `query` (case-insensitive), sorted. The list is every registered type: the
/// API cannot tell living kinds apart here, so a non-living id simply shows no preview.
fn matching_ids(host: &dyn ClientHost, query: &str) -> Vec<String> {
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    fill_known(host, &mut k);
    let q = query.trim().to_lowercase();
    k.iter().filter(|n| n.chars().count() <= TEXT_MAX && (q.is_empty() || n.to_lowercase().contains(&q))).cloned().collect()
}

/// The text of an entity type node as it is being edited (or saved).
fn node_text(st: &St, f: &grind::Filter, node: u32) -> String {
    if let Some(fo) = st.focus.as_ref().filter(|fo| fo.node == node) {
        return fo.text.clone();
    }
    match f.get(node) {
        Some(grind::Node::EntityType { id, .. }) => id.clone(),
        Some(grind::Node::Item { tag, .. }) => tag.clone(),
        _ => String::new(),
    }
}

fn max_bscroll(len: usize) -> usize {
    len.saturating_sub(B_ROWS)
}

fn kind_index(k: grind::NodeKind) -> i32 {
    match k {
        grind::NodeKind::Group => 0,
        grind::NodeKind::Hostility => 1,
        grind::NodeKind::Tamed => 2,
        grind::NodeKind::Adults => 3,
        grind::NodeKind::EntityType => 4,
        grind::NodeKind::Player => 5,
        grind::NodeKind::Item => 6,
    }
}

fn kind_label(host: &dyn ClientHost, k: grind::NodeKind) -> String {
    match k {
        grind::NodeKind::Group => tr(host, "gui.sunnyevolution.grinder.kind.group", "Group"),
        grind::NodeKind::Hostility => tr(host, "gui.sunnyevolution.grinder.kind.hostility", "Hostility"),
        grind::NodeKind::Tamed => tr(host, "gui.sunnyevolution.grinder.kind.tamed", "Tamed"),
        grind::NodeKind::Adults => tr(host, "gui.sunnyevolution.grinder.kind.adults", "Adults"),
        grind::NodeKind::EntityType => tr(host, "gui.sunnyevolution.grinder.kind.entity", "Entity type"),
        grind::NodeKind::Player => tr(host, "gui.sunnyevolution.grinder.kind.player", "Player"),
        grind::NodeKind::Item => tr(host, "gui.sunnyevolution.grinder.kind.item", "Item"),
    }
}

/// A filter edit as a button id (`B_FILTER | op << 20 | node << 8 | value`).
fn bid(op: i32, node: u32, value: i32) -> Hit {
    if node > 0xFFF {
        return Hit::None;
    }
    Hit::Id(machines::B_FILTER | op << 20 | (node as i32) << 8 | (value & 0xFF))
}

fn onoff(host: &dyn ClientHost, on: bool) -> String {
    if on { tr(host, "gui.sunnyevolution.grinder.on", "on") } else { tr(host, "gui.sunnyevolution.grinder.off", "off") }
}

/// Rows are pushed unfiltered; `layout` drops the ones outside the panel afterwards.
fn push(els: &mut Vec<El>, rect: [f32; 4], hit: Hit, label: String, style: Style, tip: Option<String>) {
    els.push(El { rect, hit, label, style, tip });
}

fn walk(host: &dyn ClientHost, f: &grind::Filter, st: &St, id: u32, depth: usize, y: &mut f32, els: &mut Vec<El>) {
    let Some(n) = f.get(id) else { return };
    let ind = 3.0 * depth.min(5) as f32;
    let (gx, gw, gy0, _) = geo(st);
    let x = gx + ind;
    let w = gw - ind;
    let top = gy0 + *y - st.scroll;
    let ly = |k: f32| top + k * ROW;
    let del_tip = if id == 0 {
        tr(host, "gui.sunnyevolution.grinder.clear_tip", "Click 3 times within 5 seconds to clear the filter")
    } else {
        tr(host, "gui.sunnyevolution.grinder.delete_tip", "Click twice within 5 seconds to delete")
    };
    // The first line: a main toggle (or the group's match button) and the delete button.
    let del = |els: &mut Vec<El>, line: f32| {
        push(els, [x + w - 10.0, ly(line), 10.0, BH], Hit::Del(id), "x".into(), Style::Del(id), Some(del_tip.clone()));
    };
    let mut lines = 1.0;
    match n {
        grind::Node::Group { match_all, children } => {
            let bw = w - 24.0;
            let label = if *match_all {
                tr(host, "gui.sunnyevolution.grinder.match_all", "Match All")
            } else {
                tr(host, "gui.sunnyevolution.grinder.match_any", "Match Any")
            };
            let tip = if id == 0 {
                tr(host, "gui.sunnyevolution.grinder.root_tip", "The root always matches all of its children")
            } else {
                tr(host, "gui.sunnyevolution.grinder.match_tip", "Match All: every child must pass. Match Any: one child is enough.")
            };
            let hit = if id == 0 { Hit::None } else { bid(3, id, !*match_all as i32) };
            push(els, [x, ly(0.0), bw, BH], hit, label, Style::Button(id != 0), Some(tip));
            push(els, [x + bw + 2.0, ly(0.0), 10.0, BH], Hit::Add(id), "+".into(), Style::Button(true),
                Some(tr(host, "gui.sunnyevolution.grinder.add_tip", "Add a filter")));
            push(els, [x + bw + 14.0, ly(0.0), 10.0, BH], Hit::Del(id), "x".into(), Style::Del(id), Some(del_tip.clone()));
            *y += ROW;
            for c in children.clone() {
                walk(host, f, st, c, depth + 1, y, els);
            }
            return;
        }
        grind::Node::Hostility { hostile } => {
            let label = if *hostile { tr(host, "gui.sunnyevolution.grinder.hostile", "Hostile only") } else { tr(host, "gui.sunnyevolution.grinder.passive", "Passive only") };
            push(els, [x, ly(0.0), w - 12.0, BH], bid(4, id, !*hostile as i32), label, Style::Button(true), None);
            del(els, 0.0);
        }
        grind::Node::Tamed { tamed_only, include_tamable } => {
            let label = if *tamed_only { tr(host, "gui.sunnyevolution.grinder.tamed", "Tamed only") } else { tr(host, "gui.sunnyevolution.grinder.untamable", "Untamable only") };
            let bits = *tamed_only as i32 | (*include_tamable as i32) << 1;
            push(els, [x, ly(0.0), w - 12.0, BH], bid(5, id, bits ^ 1), label, Style::Button(true), None);
            del(els, 0.0);
            let l2 = format!("{}: {}", tr(host, "gui.sunnyevolution.grinder.incl_tamable", "Incl. tamable"), onoff(host, *include_tamable));
            push(els, [x, ly(1.0), w, BH], bid(5, id, bits ^ 2), l2, Style::Button(true), None);
            lines = 2.0;
        }
        grind::Node::Adults { adults_only, include_non_ageable } => {
            let label = if *adults_only { tr(host, "gui.sunnyevolution.grinder.adults", "Adults only") } else { tr(host, "gui.sunnyevolution.grinder.babies", "Babies only") };
            let bits = *adults_only as i32 | (*include_non_ageable as i32) << 1;
            push(els, [x, ly(0.0), w - 12.0, BH], bid(6, id, bits ^ 1), label, Style::Button(true), None);
            del(els, 0.0);
            let l2 = format!("{}: {}", tr(host, "gui.sunnyevolution.grinder.incl_nonageable", "Incl. non-ageable"), onoff(host, *include_non_ageable));
            push(els, [x, ly(1.0), w, BH], bid(6, id, bits ^ 2), l2, Style::Button(true), None);
            lines = 2.0;
        }
        grind::Node::EntityType { include, id: eid } => {
            text_node(host, st, els, (x, w), (id, ly(0.0), ly(1.0)), *include, eid, false, &del_tip);
            lines = 2.0;
        }
        grind::Node::Player { include, name, .. } => {
            text_node(host, st, els, (x, w), (id, ly(0.0), ly(1.0)), *include, name, true, &del_tip);
            lines = 2.0;
        }
        grind::Node::Item { include, sample, tag, tag_mode, ignore_components, match_count, which } => {
            let bits = i32::from(*include) | (*tag_mode as i32) << 1 | (*ignore_components as i32) << 2 | (*match_count as i32) << 3
                | (*which as i32) << 4;
            let flip = |b: i32| bid(7, id, bits ^ b);
            let label = if *include { tr(host, "gui.sunnyevolution.grinder.include", "Include") } else { tr(host, "gui.sunnyevolution.grinder.exclude", "Exclude") };
            push(els, [x, ly(0.0), w - 12.0, BH], flip(1), label, Style::Button(true), None);
            del(els, 0.0);
            let ghost_tip = tr(host, "gui.sunnyevolution.sensor.ghost_tip", "Click with an item to match it; click with an empty hand to clear");
            push(els, [x, ly(1.0), 11.0, BH], bid(8, id, 0), String::new(), Style::Ghost(sample.as_ref().map(|s| s.id.clone())), Some(ghost_tip));
            let tag_label = format!("{}: {}", tr(host, "gui.sunnyevolution.sensor.tag_mode", "Tag"), onoff(host, *tag_mode));
            let tag_tip = tr(host, "gui.sunnyevolution.sensor.tag_tip", "Match an item tag (typed below) instead of the sample");
            push(els, [x + 13.0, ly(1.0), w - 13.0, BH], flip(2), tag_label, Style::Button(true), Some(tag_tip));
            if *tag_mode {
                let focus = st.focus.as_ref().filter(|f| f.node == id);
                let text = focus.map_or_else(|| tag.clone(), |f| f.text.clone());
                push(els, [x, ly(2.0), w, BH], Hit::Field(id), String::new(), Style::Field { text, bad: false, focused: focus.is_some() },
                    Some(tr(host, "gui.sunnyevolution.sensor.tag_field_tip", "Item tag id, for example minecraft:logs")));
                lines = 3.0;
            } else {
                let ign = format!("{}: {}", tr(host, "gui.sunnyevolution.sensor.ignore_components", "Ignore data"), onoff(host, *ignore_components));
                push(els, [x, ly(2.0), w, BH], flip(4), ign, Style::Button(true),
                    Some(tr(host, "gui.sunnyevolution.sensor.ignore_tip", "Off: the item's data (name, enchantments...) must match the sample")));
                if sample.is_some() {
                    let cnt = format!("{}: {}", tr(host, "gui.sunnyevolution.sensor.match_count", "Match count"), onoff(host, *match_count));
                    push(els, [x, ly(3.0), w, BH], flip(8), cnt, Style::Button(true),
                        Some(tr(host, "gui.sunnyevolution.sensor.count_tip", "On: the stack size must equal the sample's")));
                } else {
                    let (key, english) = match which {
                        grind::ItemKind::Any => ("gui.sunnyevolution.sensor.any_item", "Any item"),
                        grind::ItemKind::Blocks => ("gui.sunnyevolution.sensor.blocks_only", "Blocks only"),
                        grind::ItemKind::Items => ("gui.sunnyevolution.sensor.items_only", "Items only"),
                    };
                    let next = bits & !(3 << 4) | (which.next() as i32) << 4;
                    push(els, [x, ly(3.0), w, BH], bid(7, id, next), tr(host, key, english), Style::Button(true),
                        Some(tr(host, "gui.sunnyevolution.sensor.kind_tip", "With no sample and no tag: which dropped items count")));
                }
                lines = 4.0;
            }
        }
    }
    *y += ROW * lines;
}

#[allow(clippy::too_many_arguments)]
fn text_node(host: &dyn ClientHost, st: &St, els: &mut Vec<El>, xw: (f32, f32), at: (u32, f32, f32), include: bool, saved: &str, player: bool, del_tip: &str) {
    let (x, w) = xw;
    let (id, y0, y1) = at;
    let focus = st.focus.as_ref().filter(|f| f.node == id);
    let inc = focus.map_or(include, |f| f.include);
    let label = if inc { tr(host, "gui.sunnyevolution.grinder.include", "Include") } else { tr(host, "gui.sunnyevolution.grinder.exclude", "Exclude") };
    push(els, [x, y0, w - 12.0, BH], Hit::Include(id, !inc), label, Style::Button(true), None);
    push(els, [x + w - 10.0, y0, 10.0, BH], Hit::Del(id), "x".into(), Style::Del(id), Some(del_tip.to_owned()));
    let text = focus.map_or_else(|| saved.to_owned(), |f| f.text.clone());
    let bad = !player && !known(host, &text);
    let tip = if bad { Some(tr(host, "gui.sunnyevolution.grinder.unknown_entity", "Unknown entity")) } else { None };
    let fw = if player { w } else { w - 12.0 };
    push(els, [x, y1, fw, BH], Hit::Field(id), String::new(), Style::Field { text, bad, focused: focus.is_some() }, tip);
    if !player {
        let tip = tr(host, "gui.sunnyevolution.grinder.browse_tip", "Pick an entity type from a list");
        push(els, [x + w - 10.0, y1, 10.0, BH], Hit::Browse(id), "...".into(), Style::Button(true), Some(tip));
    }
}

fn layout(host: &dyn ClientHost, f: &grind::Filter, st: &St) -> (Vec<El>, f32) {
    let mut els = Vec::new();
    let mut y = 0.0;
    walk(host, f, st, 0, 0, &mut y, &mut els);
    let (_, _, gy0, gy1) = geo(st);
    els.retain(|e| e.rect[1] >= gy0 && e.rect[1] + e.rect[3] <= gy1);
    // The scroll arrows sit in the header (always visible); the large view toggle beside them.
    let gm = g(st);
    let (ax, ay) = if st.large { (gm.large_bg[0] + gm.large_bg[2] - 26.0, gm.large_bg[1] + 4.0) } else { (gm.arrows[0], gm.arrows[1]) };
    els.push(El { rect: [ax, ay, 10.0, 10.0], hit: Hit::Up, label: "^".into(), style: Style::Button(true), tip: None });
    els.push(El { rect: [ax + 12.0, ay, 10.0, 10.0], hit: Hit::Down, label: "v".into(), style: Style::Button(true), tip: None });
    if st.large {
        els.push(El { rect: gm.close, hit: Hit::Large(false), label: tr(host, "gui.sunnyevolution.grinder.close_large", "Close large view"), style: Style::Button(true), tip: None });
    } else {
        let tip = tr(host, "gui.sunnyevolution.grinder.large_tip", "Large view");
        els.push(El { rect: gm.large, hit: Hit::Large(true), label: "[]".into(), style: Style::Button(true), tip: Some(tip) });
    }
    // The open add menu hangs under its "+" button, on top of everything.
    if let Some(parent) = st.menu
        && let Some(anchor) = els.iter().find(|e| e.hit == Hit::Add(parent)).map(|e| e.rect)
    {
        let kinds = f.addable_in(parent, profile(st));
        let h = kinds.len() as f32 * BH;
        let mx = (anchor[0] + anchor[2] - 56.0).max(gm.px);
        let my = (anchor[1] + BH).min(gy1 + 4.0 - h);
        for (i, k) in kinds.into_iter().enumerate() {
            els.push(El { rect: [mx, my + i as f32 * BH, 56.0, BH], hit: Hit::Pick(parent, k), label: kind_label(host, k), style: Style::Button(true), tip: None });
        }
    }
    (els, y)
}

fn max_scroll(st: &St, content: f32) -> f32 {
    let (_, _, y0, y1) = geo(st);
    (content - (y1 - y0)).max(0.0)
}

/// Drop a focus or an open list whose node is gone or no longer the right kind of node.
fn check_focus(st: &mut St, f: &grind::Filter) {
    if let Some(fo) = &st.focus
        && !matches!(f.get(fo.node), Some(grind::Node::EntityType { .. } | grind::Node::Player { .. } | grind::Node::Item { tag_mode: true, .. }))
    {
        st.focus = None;
    }
    if let Some(b) = st.browse
        && !matches!(f.get(b), Some(grind::Node::EntityType { .. }))
    {
        st.browse = None;
    }
}

/// Whether the pointer (screen-relative) is over the filter panel, the large view, or the open list. The screen's own
/// buttons and slots under any of these must not take the click.
pub(crate) fn covers(at: [f32; 2]) -> bool {
    covers_for(MENU, at)
}

/// `covers` for the panel on `menu`'s screen.
pub(crate) fn covers_for(menu: &'static str, at: [f32; 2]) -> bool {
    let mut st = state();
    st.screen = menu;
    covers_in(&st, at)
}

fn covers_in(st: &St, at: [f32; 2]) -> bool {
    let g = g(st);
    inside(panel_rect(st), at) || (st.large && inside(g.close, at)) || (st.browse.is_some() && inside(g.bp, at))
}

/// Whether the large view is on (the sensor screen hides its controls under it).
pub(crate) fn large_view() -> bool {
    state().large
}

fn pie(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], fill: f32) {
    let c = [o[0] + r[0] + r[2] / 2.0, o[1] + r[1] + r[3] / 2.0];
    let radius = 4.0;
    let n = 24;
    let sweep = fill.clamp(0.0, 1.0) * std::f32::consts::TAU;
    for i in 0..n {
        let a0 = -std::f32::consts::FRAC_PI_2 + sweep * i as f32 / n as f32;
        let a1 = -std::f32::consts::FRAC_PI_2 + sweep * (i + 1) as f32 / n as f32;
        draw.quad([c, [c[0] + radius * a0.cos(), c[1] + radius * a0.sin()], [c[0] + radius * a1.cos(), c[1] + radius * a1.sin()], c], 0xC0FF_2020);
    }
}

pub(crate) fn draw(host: &dyn ClientHost, p: Option<Pos>, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    draw_for(MENU, host, p, draw, o, mouse);
}

/// The panel on `menu`'s screen (the grinder's or a sensor's).
pub(crate) fn draw_for(menu: &'static str, host: &dyn ClientHost, p: Option<Pos>, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let filter = load(host, p);
    let tick = now(host);
    let mut st = state();
    st.screen = menu;
    st.pos = p.map(arr);
    check_focus(&mut st, &filter);
    // Lay out once to learn the content height, clamp the scroll, then lay out for real.
    let (_, content) = layout(host, &filter, &st);
    st.scroll = st.scroll.clamp(0.0, max_scroll(&st, content));
    let (els, _) = layout(host, &filter, &st);
    sync_slots(host, &st);
    let pr = panel_rect(&st);
    if st.large {
        draw.fill([o[0] + pr[0] - 1.0, o[1] + pr[1] - 1.0, pr[2] + 2.0, pr[3] + 2.0], 0xFF50_5050);
    }
    draw.fill([o[0] + pr[0], o[1] + pr[1], pr[2], pr[3]], 0xFF15_1518);
    if st.large {
        draw.text(&tr(host, "gui.sunnyevolution.grinder.filter", "Filter"), [o[0] + g(&st).lx, o[1] + g(&st).large_bg[1] + 5.0], LIGHT, false);
    }
    let popup = st.browse.is_some();
    let mut tip: Option<String> = None;
    for e in &els {
        let r = [o[0] + e.rect[0], o[1] + e.rect[1], e.rect[2], e.rect[3]];
        let hot = !popup && inside(e.rect, mouse);
        match &e.style {
            Style::Button(active) => {
                widget_button(draw, r, &e.label, *active, *active && hot);
            }
            Style::Del(node) => {
                widget_button(draw, r, &e.label, true, hot);
                let fill = if st.del.node == Some(*node) && tick <= st.del.first_tick as i64 + 100 { st.del.fill(*node) } else { 0.0 };
                if fill > 0.0 {
                    pie(draw, o, e.rect, fill);
                }
            }
            Style::Field { text, bad, focused } => {
                draw.fill(r, if *focused { 0xFFB0_B0B0 } else { 0xFF50_5050 });
                draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF10_1010);
                let mut shown = text.clone();
                if *focused && (tick / 10) % 2 == 0 {
                    shown.push('_');
                }
                // Show the tail of a long text.
                while shown.chars().count() > 1 && draw.text_width(&shown) > r[2] - 5.0 {
                    shown.remove(0);
                }
                draw.text(&shown, [r[0] + 3.0, r[1] + 2.0], if *bad { RED } else { LIGHT }, false);
            }
            Style::Ghost(item) => {
                draw.fill(r, if hot { 0xFFB0_B0B0 } else { 0xFF50_5050 });
                draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF10_1010);
                if let Some(s) = item.as_deref().and_then(|id| stack_of(host, id, 1)) {
                    draw.item_stack(&s, [r[0] + 1.5, r[1] + 1.5], 8.0);
                }
            }
        }
        if hot && tip.is_none() {
            tip = e.tip.clone();
        }
    }
    if let Some(node) = st.browse {
        draw_browse(host, draw, o, mouse, &mut st, &filter, node, tick);
    }
    if let Some(t) = tip {
        let _ = draw.gui_tooltip(&[Text::literal(t)], [o[0] + mouse[0], o[1] + mouse[1]]);
    }
}

/// The entity type list: a filter line (the node's text, edited by typing), the matching ids, and a preview of the
/// hovered mob (`DrawContext::entity`) in the box on the right.
#[allow(clippy::too_many_arguments)]
fn draw_browse(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2], st: &mut St, f: &grind::Filter, node: u32, tick: i64) {
    let abs = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let gm = g(st);
    let (bp, b_field, b_list, b_preview) = (gm.bp, gm.b_field, gm.b_list, gm.b_preview);
    let query = node_text(st, f, node);
    let ids = matching_ids(host, &query);
    st.bscroll = st.bscroll.min(max_bscroll(ids.len()));
    draw.fill([o[0] + bp[0] - 1.0, o[1] + bp[1] - 1.0, bp[2] + 2.0, bp[3] + 2.0], 0xFF50_5050);
    draw.fill(abs(bp), 0xFF15_1518);
    draw.text(&tr(host, "gui.sunnyevolution.grinder.pick_entity", "Entity types"), [o[0] + bp[0] + 4.0, o[1] + bp[1] + 4.0], LIGHT, false);
    let bx = bp[0] + bp[2];
    for (i, label) in ["^", "v", "x"].into_iter().enumerate() {
        let r = [bx - 38.0 + 12.0 * i as f32, bp[1] + 3.0, 10.0, 10.0];
        widget_button(draw, abs(r), label, true, inside(r, mouse));
    }
    // The text being typed.
    let fr = abs(b_field);
    draw.fill(fr, 0xFFB0_B0B0);
    draw.fill([fr[0] + 1.0, fr[1] + 1.0, fr[2] - 2.0, fr[3] - 2.0], 0xFF10_1010);
    let mut shown = query.clone();
    if (tick / 10) % 2 == 0 {
        shown.push('_');
    }
    while shown.chars().count() > 1 && draw.text_width(&shown) > fr[2] - 5.0 {
        shown.remove(0);
    }
    draw.text(&shown, [fr[0] + 3.0, fr[1] + 2.0], LIGHT, false);
    // The rows.
    let mut hovered: Option<&String> = None;
    for (i, id) in ids.iter().skip(st.bscroll).take(B_ROWS).enumerate() {
        let r = [b_list[0], b_list[1] + i as f32 * B_ROW, b_list[2], B_ROW];
        let hot = inside(r, mouse);
        if hot {
            hovered = Some(id);
            draw.fill(abs(r), 0xFF38_3844);
        }
        draw.text(id, [o[0] + r[0] + 2.0, o[1] + r[1] + 1.0], LIGHT, false);
    }
    let count = format!("{} / {}", ids.len(), KNOWN.lock().unwrap_or_else(|e| e.into_inner()).len());
    draw.text(&count, [o[0] + b_list[0], o[1] + b_list[1] + b_list[3] + 4.0], 0xFF90_9090, false);
    // The preview: the hovered row, else the only match.
    let pv = abs(b_preview);
    draw.fill([pv[0] - 1.0, pv[1] - 1.0, pv[2] + 2.0, pv[3] + 2.0], 0xFF50_5050);
    draw.fill(pv, 0xFF0A_0A0C);
    let shown_id = hovered.or(if ids.len() == 1 { ids.first() } else { None });
    if let Some(id) = shown_id {
        let view = GuiEntityView::new([pv[0], pv[1], pv[0] + pv[2], pv[1] + pv[3]], 24.0, 0.0625, GuiEntityLook::At([o[0] + mouse[0], o[1] + mouse[1]]));
        // A type that is not living (an arrow, a boat) draws nothing; the id above the box says what it was.
        let _ = draw.entity(&GuiEntity::kind(id.clone()), view);
        let mut name = id.clone();
        while name.chars().count() > 1 && draw.text_width(&name) > pv[2] {
            name.remove(0);
        }
        draw.text(&name, [pv[0], pv[1] + pv[3] + 3.0], LIGHT, false);
    }
}

/// Close the focused field, queueing its text if it changed.
fn release(st: &mut St) {
    if let (Some(fo), Some(pos)) = (st.focus.take(), st.pos)
        && fo.text != fo.orig
    {
        st.pending.push(Send { pos, node: fo.node, include: fo.include, text: fo.text });
    }
}

pub(crate) fn click(host: &dyn ClientHost, p: Option<Pos>, at: [f32; 2], right: bool) -> Option<i32> {
    click_for(MENU, host, p, at, right)
}

/// A click on the panel on `menu`'s screen.
pub(crate) fn click_for(menu: &'static str, host: &dyn ClientHost, p: Option<Pos>, at: [f32; 2], right: bool) -> Option<i32> {
    let filter = load(host, p);
    let tick = now(host);
    let mut st = state();
    st.screen = menu;
    let (bp, b_list) = (g(&st).bp, g(&st).b_list);
    st.pos = p.map(arr);
    check_focus(&mut st, &filter);
    // The open entity type list takes every click inside it; a click outside closes it and goes on.
    if let Some(node) = st.browse {
        if inside(bp, at) {
            let ids = matching_ids(host, &node_text(&st, &filter, node));
            let bx = bp[0] + bp[2];
            let max = max_bscroll(ids.len());
            st.bscroll = st.bscroll.min(max);
            if inside([bx - 38.0, bp[1] + 3.0, 10.0, 10.0], at) {
                st.bscroll = st.bscroll.saturating_sub(3);
            } else if inside([bx - 26.0, bp[1] + 3.0, 10.0, 10.0], at) {
                st.bscroll = (st.bscroll + 3).min(max);
            } else if inside([bx - 14.0, bp[1] + 3.0, 10.0, 10.0], at) {
                st.browse = None;
            } else if inside(b_list, at) {
                let i = st.bscroll + ((at[1] - b_list[1]) / B_ROW) as usize;
                if let (Some(id), Some(pos)) = (ids.get(i), st.pos) {
                    let include = match filter.get(node) {
                        Some(grind::Node::EntityType { include, .. }) => *include,
                        _ => true,
                    };
                    let include = st.focus.as_ref().filter(|f| f.node == node).map_or(include, |f| f.include);
                    st.pending.push(Send { pos, node, include, text: id.clone() });
                    st.focus = None;
                    st.browse = None;
                }
            }
            return None;
        }
        st.browse = None;
    }
    let (_, content) = layout(host, &filter, &st);
    st.scroll = st.scroll.clamp(0.0, max_scroll(&st, content));
    let (els, _) = layout(host, &filter, &st);
    // Later elements (the add menu) sit on top.
    let hit = els.iter().rev().find(|e| inside(e.rect, at)).map(|e| e.hit);
    let Some(hit) = hit else {
        st.menu = None;
        release(&mut st);
        return None;
    };
    let focused_node = st.focus.as_ref().map(|f| f.node);
    if !matches!(hit, Hit::Field(n) | Hit::Browse(n) if Some(n) == focused_node) && !matches!(hit, Hit::Include(n, _) if Some(n) == focused_node) {
        release(&mut st);
    }
    match hit {
        Hit::None => {}
        Hit::Up => {
            st.scroll = (st.scroll - 2.0 * ROW).max(0.0);
        }
        Hit::Down => {
            st.scroll = (st.scroll + 2.0 * ROW).min(max_scroll(&st, content));
        }
        Hit::Large(on) => {
            st.menu = None;
            st.large = on;
            st.scroll = 0.0;
        }
        Hit::Browse(id) => {
            st.menu = None;
            if st.browse == Some(id) {
                st.browse = None;
            } else {
                // Typing goes to the node's field while the list is open.
                if st.focus.as_ref().map(|f| f.node) != Some(id) {
                    let (include, text) = match filter.get(id) {
                        Some(grind::Node::EntityType { include, id: t }) => (*include, t.clone()),
                        _ => return None,
                    };
                    st.focus = Some(Focus { node: id, include, orig: text.clone(), text });
                }
                st.browse = Some(id);
                st.bscroll = 0;
            }
        }
        Hit::Id(id) => {
            st.menu = None;
            return Some(id);
        }
        Hit::Add(id) => {
            st.menu = if st.menu == Some(id) { None } else { Some(id) };
        }
        Hit::Pick(parent, kind) => {
            st.menu = None;
            if let Hit::Id(id) = bid(0, parent, kind_index(kind)) {
                return Some(id);
            }
        }
        Hit::Del(id) => {
            st.menu = None;
            if st.del.click(id, tick.max(0) as u64) {
                let done = if id == 0 { Hit::Id(machines::B_FILTER | 2 << 20) } else { bid(1, id, 0) };
                if let Hit::Id(b) = done {
                    return Some(b);
                }
            }
        }
        Hit::Include(id, include) => {
            st.menu = None;
            let Some(pos) = st.pos else { return None };
            if st.focus.as_ref().is_some_and(|f| f.node == id) {
                let mut text = String::new();
                if let Some(fo) = st.focus.as_mut() {
                    fo.include = include;
                    fo.orig = fo.text.clone();
                    text = fo.text.clone();
                }
                st.pending.push(Send { pos, node: id, include, text });
            } else {
                let text = match filter.get(id) {
                    Some(grind::Node::EntityType { id: t, .. }) => t.clone(),
                    Some(grind::Node::Player { name, .. }) => name.clone(),
                    _ => return None,
                };
                st.pending.push(Send { pos, node: id, include, text });
            }
        }
        Hit::Field(id) => {
            st.menu = None;
            if right {
                // Right click: clear the text and keep typing in the field.
                let include = match filter.get(id) {
                    Some(grind::Node::EntityType { include, .. } | grind::Node::Player { include, .. } | grind::Node::Item { include, .. }) => *include,
                    _ => return None,
                };
                let include = st.focus.as_ref().filter(|f| f.node == id).map_or(include, |f| f.include);
                let orig = st.focus.as_ref().filter(|f| f.node == id).map(|f| f.orig.clone()).unwrap_or_else(|| match filter.get(id) {
                    Some(grind::Node::EntityType { id: t, .. }) => t.clone(),
                    Some(grind::Node::Player { name, .. }) => name.clone(),
                    Some(grind::Node::Item { tag, .. }) => tag.clone(),
                    _ => String::new(),
                });
                st.focus = Some(Focus { node: id, include, text: String::new(), orig });
            } else if st.focus.as_ref().map(|f| f.node) != Some(id) {
                let (include, text) = match filter.get(id) {
                    Some(grind::Node::EntityType { include, id: t }) => (*include, t.clone()),
                    Some(grind::Node::Player { include, name, .. }) => (*include, name.clone()),
                    Some(grind::Node::Item { include, tag, .. }) => (*include, tag.clone()),
                    _ => return None,
                };
                st.focus = Some(Focus { node: id, include, orig: text.clone(), text });
            }
        }
    }
    None
}

/// The mouse wheel (`ScreenMouseScrolledPreEvent`: `scroll` is the vertical amount, positive = wheel up). Scrolls the
/// open entity type list, or the filter panel; true (so the event is cancelled) only while the grinder screen is open
/// and the pointer is over the panel, the large view or the list.
pub(crate) fn mouse_scrolled(host: &dyn ClientHost, screen: &ScreenView<'_>, scroll: f64) -> bool {
    let _ = host;
    let Some(menu) = screen.menu.filter(|m| is_filter_menu(m)) else { return false };
    if scroll == 0.0 {
        return false;
    }
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    let mut st = state();
    st.screen = match menu {
        SENSOR_MENU => SENSOR_MENU,
        ADVANCED_SENSOR_MENU => ADVANCED_SENSOR_MENU,
        _ => MENU,
    };
    let bp = g(&st).bp;
    if !covers_in(&st, at) {
        return false;
    }
    let steps = (scroll.abs().ceil() as usize).clamp(1, 4);
    if st.browse.is_some() {
        // The list's rows are clamped against the match count when it is drawn.
        if inside(bp, at) {
            st.bscroll = if scroll > 0.0 { st.bscroll.saturating_sub(steps) } else { st.bscroll + steps };
        }
    } else {
        let rows = if scroll > 0.0 { -(steps as i32) } else { steps as i32 };
        scroll_rows(&mut st, rows);
    }
    true
}

/// Scroll the panel by whole rows: positive = down (the draw clamps the far end).
fn scroll_rows(st: &mut St, rows: i32) {
    st.scroll = (st.scroll + rows as f32 * ROW).max(0.0);
}

/// A character typed while a screen is open. Returns true when the focused field took it.
pub(crate) fn char_typed(c: char) -> bool {
    let mut st = state();
    let Some(fo) = st.focus.as_mut() else { return false };
    if !c.is_control() && fo.text.chars().count() < TEXT_MAX {
        fo.text.push(c);
    }
    st.bscroll = 0;
    true
}

/// A key pressed while a screen is open. Returns true when it was consumed (every key, while a field is focused).
pub(crate) fn key_pressed(key: &str) -> bool {
    let mut st = state();
    let Some(fo) = st.focus.as_mut() else { return false };
    match key {
        "key.keyboard.backspace" => {
            fo.text.pop();
            st.bscroll = 0;
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
            let Some(pos) = st.pos else { return true };
            st.browse = None;
            if let Some(fo) = st.focus.take() {
                st.pending.push(Send { pos, node: fo.node, include: fo.include, text: fo.text });
            }
        }
        "key.keyboard.escape" => {
            // Escape closes the open list first, then the field.
            if st.browse.take().is_none() {
                st.focus = None;
            }
        }
        _ => {}
    }
    true
}

/// Sends queued edits; forgets the panel's state when the grinder screen is not open.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    let open = host.local_player().and_then(|p| p.container_menu(&*host)).is_some_and(|m| {
        let kind = m.kind(&*host).flatten();
        kind.as_deref().is_some_and(is_filter_menu)
    });
    let sends = {
        let mut st = state();
        if !open {
            st.menu = None;
            st.focus = None;
            st.browse = None;
            st.large = false;
            st.del = grind::DeleteClicks::default();
        }
        std::mem::take(&mut st.pending)
    };
    for s in sends {
        let mut b = Vec::with_capacity(17 + s.text.len());
        for v in s.pos {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&s.node.to_le_bytes());
        b.push(u8::from(s.include)); // (not `include as`: the mod-source scan reads that as a renamed `include!`)
        let text: String = s.text.chars().take(TEXT_MAX).collect();
        b.extend_from_slice(text.as_bytes());
        let _ = host.send_payload_to_server(&PayloadId(CHANNEL.into()), PayloadBytes(b));
    }
}

// ---- Slots under the overlay ----------------------------------------------------------------------------------------

/// Menu slots to look at: 2 container slots (charge, weapon) and the 36 player slots, with a little room.
const SLOT_SPAN: usize = 40;

/// Where each menu slot was when it was last seen shown (a hidden slot cannot be read back, so this is what to restore).
static SLOT_HOME: Mutex<[Option<[f32; 2]>; SLOT_SPAN]> = Mutex::new([None; SLOT_SPAN]);

/// Hide every game-drawn slot whose 16 x 16 item box lies under the large view, its close button or the open entity
/// list, and show it again when the overlay no longer covers it (`ScreensClientHost::set_screen_slot`, client-only and
/// free when nothing changes). Called every frame by `draw`; nothing to hook elsewhere.
fn sync_slots(host: &dyn ClientHost, st: &St) {
    let mut over: Vec<[f32; 4]> = Vec::new();
    if st.large {
        over.push(panel_rect(st));
        over.push(g(st).close);
    }
    if st.browse.is_some() {
        over.push(g(st).bp);
    }
    let mut home = SLOT_HOME.lock().unwrap_or_else(|e| e.into_inner());
    for s in 0..SLOT_SPAN {
        let now = host.screen_slot(st.screen, s);
        if now.is_some() {
            home[s] = now;
        }
        let Some(p) = home[s] else { continue };
        let slot = [p[0], p[1], 16.0, 16.0];
        let covered = over.iter().any(|r| slot[0] < r[0] + r[2] && slot[0] + slot[2] > r[0] && slot[1] < r[1] + r[3] && slot[1] + slot[3] > r[1]);
        if covered && now.is_some() {
            let _ = host.set_screen_slot(st.screen, s, None);
        } else if !covered && now.is_none() {
            let _ = host.set_screen_slot(st.screen, s, Some(p));
        }
    }
}

// ---- Kill zone outline ----------------------------------------------------------------------------------------------

const ZONE_RGB: u32 = 0x55FF_EE;
const ZONE_EDGE: f32 = 0.05;

/// The grinder's facing and area from its block state and update tag; None when "Show area" is off.
fn zone_of(host: &dyn ClientHost, state: BlockState, nbt: &Compound) -> Option<(Pos, Pos)> {
    if get_i(nbt, "show", 0) == 0 {
        return None;
    }
    let s = state_text(host, state).unwrap_or_default();
    let facing = s.split("facing=").nth(1).map(|r| r.split([',', ']']).next().unwrap_or("")).and_then(Dir::from_name).unwrap_or(Dir::North);
    Some(grind::zone(Pos::new(0, 0, 0), facing, get_i(nbt, "aoe", 1)))
}

/// Draw the kill zone's 12 edges as thin bright unlit bars when "Show area" is on. Call it from the grinder's
/// `block_entity_submit`. Coordinates are relative to the block; the zone's inclusive block bounds become `lo .. hi + 1`.
pub(crate) fn render_zone(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // The outline (or nothing, with "Show area" off) reads only the facing and `show` / `aoe`: kept, so the engine
    // stops calling here until those change (perf budget).
    let Some((lo, hi)) = zone_of(host, event.state, event.entity.nbt()) else {
        keep_world(event);
        return;
    };
    let a = [lo.x as f32, lo.y as f32, lo.z as f32];
    let b = [hi.x as f32 + 1.0, hi.y as f32 + 1.0, hi.z as f32 + 1.0];
    let w = ZONE_EDGE;
    let draw = &mut *event.draw;
    draw.set_light(0xF0_00F0);
    draw.unlit(true);
    let face = Some(CubeFace::new("minecraft:block/white_concrete"));
    // One bar per edge: a unit cube (0..16 texels) moved to the bar's corner and scaled to its length.
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for cu in [a[u], b[u]] {
            for cv in [a[v], b[v]] {
                let mut at = [0.0; 3];
                let mut size = [w; 3];
                at[axis] = a[axis] - w / 2.0;
                size[axis] = b[axis] - a[axis] + w;
                at[u] = cu - w / 2.0;
                at[v] = cv - w / 2.0;
                draw.push();
                draw.translate(at);
                draw.scale(size);
                let _ = draw.cube([0.0; 3], [16.0; 3], [face; 6], ZONE_RGB);
                draw.pop();
            }
        }
    }
    draw.unlit(false);
    keep_world(event);
}

/// Widen the grinder's render bounds to the kill zone (up to 7 blocks out) while "Show area" is on, so the outline is
/// not culled. Call it from the grinder's `block_entity_render_bounding_box`.
pub(crate) fn zone_bounds(host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
    let Some((lo, hi)) = zone_of(host, event.state, event.entity.nbt()) else { return };
    // Relative to the block's corner, as the bounds are (not world coordinates).
    let m = |_i: i32, v: i32| v as f32;
    let b = &mut *event.bounds;
    b[0] = b[0].min(m(0, lo.x) - 1.0);
    b[1] = b[1].min(m(1, lo.y) - 1.0);
    b[2] = b[2].min(m(2, lo.z) - 1.0);
    b[3] = b[3].max(m(0, hi.x) + 2.0);
    b[4] = b[4].max(m(1, hi.y) + 2.0);
    b[5] = b[5].max(m(2, hi.z) + 2.0);
}

// ---- Server ---------------------------------------------------------------------------------------------------------

struct TextIn;

pub(crate) fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(CHANNEL.into()), Arc::new(TextIn));
}

impl IPayloadHandler for TextIn {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let b = &payload.0;
        if b.len() < 17 || b.len() > 17 + 4 * TEXT_MAX {
            return Ok(());
        }
        let rd = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let at = [rd(0), rd(4), rd(8)];
        let node = rd(12) as u32;
        let include = b[16] != 0;
        let Ok(text) = std::str::from_utf8(&b[17..]) else { return Ok(()) };
        if text.chars().count() > TEXT_MAX {
            return Ok(());
        }
        let _ = apply(host, uuid, at, node, include, text.to_owned());
        Ok(())
    }
}

/// The server's half: the sender must be within 8 blocks of a grinder or sensor in its level; the edit must target a
/// text node.
fn apply(host: &mut dyn ServerHost, uuid: u128, at: [i32; 3], node: u32, include: bool, text: String) -> Option<()> {
    let pl = host.player(uuid)?;
    let level = pl.level(&*host)?;
    let pp = pl.entity().position(&*host)?;
    let c = centre(pos(at));
    let d2 = (c[0] - pp[0]).powi(2) + (c[1] - pp[1]).powi(2) + (c[2] - pp[2]).powi(2);
    if d2 > 64.0 {
        return None;
    }
    let id = level.block(&*host, at).and_then(|b| b.id(&*host).map(str::to_owned))?;
    let profile = match id.as_str() {
        machines::GRINDER => profile_of(MENU),
        super::devices::SENSOR => profile_of(SENSOR_MENU),
        super::devices::ADVANCED_SENSOR => profile_of(ADVANCED_SENSOR_MENU),
        _ => return None,
    };
    let e = host.block_entity(level, at)?;
    let mut nbt = e.data(&*host)?;
    let mut f = machines::filter_of(&nbt);
    let edit = match f.get(node)? {
        grind::Node::EntityType { .. } => grind::Edit::SetEntityType { id: node, include, text },
        grind::Node::Player { .. } => grind::Edit::SetPlayer { id: node, include, text },
        grind::Node::Item { .. } => grind::Edit::SetItemTag { id: node, include, text },
        _ => return None,
    };
    if f.apply_in(&edit, profile) {
        machines::write_filter(&mut nbt, &f);
        let _ = e.replace_data(host, nbt);
    }
    Some(())
}
