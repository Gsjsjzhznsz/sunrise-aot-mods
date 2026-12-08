//! The advanced displacer's screen (10 "Screen (240 x 177)"): the place list on the left (scroll bar, 12-high rows
//! with a name field, lock and delete buttons, hover highlight, double-click rename, right-click teleport, drag to
//! move), the info panel, Set here, the use mode, Add new with its add-to-top / add-to-bottom arrows, the fuel panel
//! and the +1 / +16 / All fuel buttons, and the theme toggle. It is a blockless mod menu over the first advanced
//! displacer on the player; it draws the client's copy of that stack every frame. Every change is one action message
//! (`displacer::ACTION_CHANNEL`), checked on the server (Q26: indices, locks, names, the list size, 20 a second).

use super::displacer::{
    self as dsp, ADVANCED, MENU, OP_ADD, OP_DELETE, OP_FUEL, OP_LOCK, OP_MODE, OP_MOVE, OP_RENAME, OP_SELECT, OP_SET_HERE,
    OP_TELEPORT_TO,
};
use super::util::*;
use super::config;
use crate::logic::displacer::AdvancedDisplacer;
use crate::logic::Pos;
use mod_api::*;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const W: f32 = 240.0;
const H: f32 = 177.0;
const BAR: [f32; 4] = [5.0, 15.0, 10.0, 157.0];
const LIST: [f32; 4] = [16.0, 15.0, 122.0, 157.0];
const ROW_W: f32 = 120.0;
const ROW_H: f32 = 12.0;
const ROW_STEP: f32 = 13.0;
const ROWS: usize = 12;
const INFO: [f32; 4] = [140.0, 15.0, 95.0, 42.0];
const SET_HERE: [f32; 4] = [140.0, 59.0, 95.0, 15.0];
const MODE: [f32; 4] = [140.0, 96.0, 95.0, 24.0];
const ADD: [f32; 4] = [140.0, 122.0, 77.0, 15.0];
const STRIP: [f32; 4] = [217.0, 122.0, 18.0, 15.0];
const ADD_TOP: [f32; 4] = [218.0, 123.0, 16.0, 6.0];
const ADD_BOTTOM: [f32; 4] = [218.0, 130.0, 16.0, 6.0];
const FUEL: [f32; 4] = [140.0, 140.0, 95.0, 14.0];
const FUEL_1: [f32; 4] = [140.0, 158.0, 20.0, 13.0];
const FUEL_16: [f32; 4] = [161.0, 158.0, 28.0, 13.0];
const FUEL_ALL: [f32; 4] = [190.0, 158.0, 45.0, 13.0];
const THEME: [f32; 4] = [W - 3.0 - 8.0, 3.0, 8.0, 8.0];
/// A second click within 10 ticks (500 ms) on an unlocked entry renames it.
const DOUBLE_CLICK_MS: u128 = 500;

struct Menus;

#[derive(Default)]
struct Ui {
    /// The scroll position, kept for the session.
    scroll: usize,
    /// After adding at the bottom: scroll to the end once the list has grown.
    scroll_to_end: bool,
    /// The entry whose name is being edited, its text and whether all of it is selected.
    editing: Option<usize>,
    text: String,
    select_all: bool,
    /// After Add new: start editing the new entry once the list has grown past this length.
    edit_when_longer: Option<usize>,
    last_click: Option<(usize, Instant)>,
    /// A left press on a row (index, where): a drag once the mouse leaves the row.
    press: Option<(usize, [f32; 2])>,
    dragging: bool,
    /// Actions waiting for the client tick: (op, a, b, name).
    pending: Vec<(u8, usize, usize, String)>,
    /// Close the screen on the next client tick.
    close: bool,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);

fn ui<T>(f: impl FnOnce(&mut Ui) -> T) -> T {
    let mut g = UI.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Ui::default))
}

fn queue(op: u8, a: usize, b: usize, name: &str) {
    ui(|u| u.pending.push((op, a, b, name.to_owned())));
}

static LIMIT: Mutex<Option<crate::logic::vault::RateLimit>> = Mutex::new(None);

/// Q26: at most 20 actions a second per player.
pub(crate) fn admit(host: &dyn Host, uuid: u128) -> bool {
    let t = host.player(uuid).and_then(|p| p.level(host)).and_then(|l| l.game_time(host)).unwrap_or(0).max(0) as u64;
    let mut g = LIMIT.lock().unwrap_or_else(|e| e.into_inner());
    let lim = g.get_or_insert_with(Default::default);
    if t % 200 == 0 {
        lim.forget_before(t);
    }
    lim.admit(uuid, Pos::default(), t)
}

pub(crate) fn register(r: &mut dyn Registrar) {
    r.menu_part(MENU, Menus);
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

#[mod_api::sunrise_part]
impl MenuPart for Menus {
    /// The screen sends no menu buttons (its actions go through the action message).
    fn menu_button_valid(&self, _host: &dyn Host, _event: &mut MenuButtonValidEvent<'_>) -> Flow {
        Flow::Cancel
    }
}

// ---- Client ----------------------------------------------------------------------------------------------------------

/// The advanced displacer the screen shows: the client's copy, in the search order (main hand, offhand, armour,
/// main inventory).
fn held(host: &dyn ClientHost) -> Option<AdvancedDisplacer> {
    let p = host.local_player()?;
    let main = p.selected_slot(host)? as u32;
    let order = [main, 40, 39, 38, 37, 36].into_iter().chain((0..36).filter(move |s| *s != main));
    for slot in order {
        if let Some(s) = p.with_inventory(host, |inv| inv.get(slot).and_then(|s| s.project())).flatten()
            && id_of(host, &s) == ADVANCED
        {
            return Some(dsp::advanced_of(&s));
        }
    }
    None
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn abs(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn t(host: &dyn ClientHost, key: &str, english: &str) -> String {
    lang(host, &format!("gui.sunnyevolution.displacer.{key}"), english)
}

fn dark() -> bool {
    super::config_ui::theme_dir() == "dark"
}

fn text_colour() -> u32 {
    if dark() { 0xFFE0_E0E0 } else { 0xFF30_3030 }
}

fn row_rect(k: usize) -> [f32; 4] {
    [LIST[0] + 1.0, LIST[1] + 1.0 + k as f32 * ROW_STEP, ROW_W, ROW_H]
}

fn lock_rect(k: usize) -> [f32; 4] {
    let r = row_rect(k);
    [r[0] + r[2] - 9.0 - 1.0, r[1] + 2.0, 8.0, 8.0]
}

fn delete_rect(k: usize) -> [f32; 4] {
    let l = lock_rect(k);
    [l[0] - 9.0, l[1], 8.0, 8.0]
}

/// The row's name area (hover, clicks): the row minus 18 px on the right (10 when locked).
fn name_area(k: usize, locked: bool) -> [f32; 4] {
    let r = row_rect(k);
    [r[0], r[1], r[2] - if locked { 10.0 } else { 18.0 }, r[3]]
}

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    ui(|u| {
        u.editing = None;
        u.press = None;
        u.dragging = false;
        u.close = false;
    });
    let layout = MenuScreenLayout { width: W, height: H, slots: Vec::new(), inventory_x: 40.0, inventory_y: H + 200.0,
        own_labels: true, own_background: true, ..MenuScreenLayout::default() };
    Some(MenuScreen::new(layout)
        .with_draw(|host, frame, draw| draw_screen(host, draw, frame.origin, frame.at))
        .with_click(|host, frame, right| click(host, frame.at, right))
        .with_tooltip(|host, frame, _slot, lines| tooltip(host, frame.at, lines)))
}

/// The screen has no inventory: every player slot is hidden.
fn hide_slots(host: &dyn ClientHost) {
    for s in 0..36 {
        if host.screen_slot(MENU, s).is_some() {
            let _ = host.set_screen_slot(MENU, s, None);
        }
    }
}

/// A name cut to fit `width` pixels.
fn fit(draw: &dyn DrawContext, s: &str, width: f32) -> String {
    if draw.text_width(s) <= width {
        return s.to_owned();
    }
    let mut out: String = s.to_owned();
    while !out.is_empty() && draw.text_width(&out) > width {
        out.pop();
    }
    out
}

/// The end of a long text, so the caret stays in view.
fn fit_tail(draw: &dyn DrawContext, s: &str, width: f32) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() && draw.text_width(&chars.iter().collect::<String>()) > width {
        chars.remove(0);
    }
    chars.into_iter().collect()
}

/// A shaded panel (dark border, light inner edge, slot-coloured fill).
fn panel(draw: &mut dyn DrawContext, r: [f32; 4]) {
    draw.fill(r, 0xFF37_3737);
    draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0], 0xFFFF_FFFF);
    draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF8B_8B8B);
}

/// The list scroll after clamping to the list.
fn scroll_of(n: usize) -> usize {
    ui(|u| {
        let max = n.saturating_sub(ROWS);
        if u.scroll_to_end {
            u.scroll = max;
            u.scroll_to_end = false;
        }
        u.scroll = u.scroll.min(max);
        u.scroll
    })
}

/// The row under a point (screen coordinates), clamped to the visible rows when `clamp`.
fn row_at(at: [f32; 2], clamp: bool) -> Option<(usize, bool)> {
    let y = at[1] - (LIST[1] + 1.0);
    if !clamp && (y < 0.0 || !inside(LIST, at)) {
        return None;
    }
    let k = ((y / ROW_STEP).floor().max(0.0) as usize).min(ROWS - 1);
    let upper = y - k as f32 * ROW_STEP < ROW_H / 2.0;
    Some((k, upper))
}

fn draw_screen(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    hide_slots(host);
    draw.sprite(&format!("sunnyevolution:gui/{}/advanced_displacer", super::config_ui::theme_dir()), [0.0, 0.0, W, H], [o[0], o[1], W, H], None);
    let fg = text_colour();
    let title = lang(host, "item.sunnyevolution.advanced_displacer", "Advanced Displacer");
    draw.text(&title, [o[0] + ((W - draw.text_width(&title)) / 2.0).floor(), o[1] + 4.0], fg, false);
    // Theme toggle.
    draw.fill(abs(o, THEME), if dark() { 0xFFD0_D0D0 } else { 0xFF30_3030 });
    draw.fill([o[0] + THEME[0] + 2.0, o[1] + THEME[1] + 2.0, 4.0, 4.0], if dark() { 0xFF30_3030 } else { 0xFFD0_D0D0 });
    let Some(a) = held(host) else { return };
    let n = a.places.len();
    // A new entry from Add new: its name field opens at once with all text selected.
    ui(|u| {
        if let Some(len) = u.edit_when_longer
            && n > len
        {
            u.edit_when_longer = None;
            if let Some(p) = a.places.get(a.selected) {
                u.editing = Some(a.selected);
                u.text = p.name.clone();
                u.select_all = true;
            }
        }
    });
    let scroll = scroll_of(n);
    let (editing, text, select_all, press, dragging) = ui(|u| (u.editing, u.text.clone(), u.select_all, u.press, u.dragging));
    // Scroll bar (vanilla style).
    draw.fill(abs(o, BAR), 0xFF00_0000);
    draw.fill([o[0] + BAR[0] + 1.0, o[1] + BAR[1] + 1.0, BAR[2] - 2.0, BAR[3] - 2.0], 0xFF55_5555);
    let track = BAR[3] - 2.0;
    let thumb = if n > ROWS { (track * ROWS as f32 / n as f32).max(10.0) } else { track };
    let ty = if n > ROWS { (track - thumb) * scroll as f32 / (n - ROWS) as f32 } else { 0.0 };
    let tr = [o[0] + BAR[0] + 1.0, o[1] + BAR[1] + 1.0 + ty, BAR[2] - 2.0, thumb];
    draw.fill(tr, 0xFFC6_C6C6);
    draw.fill([tr[0], tr[1], tr[2] - 1.0, tr[3] - 1.0], 0xFFFF_FFFF);
    draw.fill([tr[0] + 1.0, tr[1] + 1.0, tr[2] - 2.0, tr[3] - 2.0], 0xFFC6_C6C6);
    // The list.
    panel(draw, abs(o, LIST));
    for k in 0..ROWS {
        let i = scroll + k;
        let r = abs(o, row_rect(k));
        let Some(p) = a.places.get(i) else {
            draw.sprite("sunnyevolution:gui/dislocator/slot", [0.0, 0.0, ROW_W, ROW_H], r, None);
            continue;
        };
        let selected = i == a.selected;
        draw.sprite(if selected { "sunnyevolution:gui/dislocator/slot_selected" } else { "sunnyevolution:gui/dislocator/slot" }, [0.0, 0.0, ROW_W, ROW_H], r, None);
        if !selected && !dragging && inside(name_area(k, p.locked), mouse) {
            draw.sprite("sunnyevolution:gui/dislocator/slot_selected", [0.0, 0.0, ROW_W, ROW_H], r, Some(0x30FF_FFFF));
        }
        let nr = [r[0] + 1.0, r[1] + 2.0, 100.0, 10.0];
        if editing == Some(i) {
            draw.fill(nr, 0xFF00_0000);
            let shown = fit_tail(&*draw, &text, nr[2] - 4.0);
            if select_all && !shown.is_empty() {
                draw.fill([nr[0] + 1.0, nr[1], draw.text_width(&shown) + 1.0, 9.0], 0xFF00_00C0);
            }
            draw.text(&shown, [nr[0] + 1.0, nr[1] + 1.0], 0xFFE0_E0E0, false);
            let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() / 300 % 2 == 0).unwrap_or(true);
            if blink {
                let x = nr[0] + 1.0 + draw.text_width(&shown);
                draw.fill([x, nr[1], 1.0, 9.0], 0xFFD0_D0D0);
            }
        } else {
            let name = fit(&*draw, &p.name, nr[2]);
            draw.text(&name, [nr[0] + 1.0, nr[1] + 1.0], 0xFFFF_FFFF, true);
        }
        let lock = abs(o, lock_rect(k));
        draw.sprite(if p.locked { "sunnyevolution:gui/dislocator/locked" } else { "sunnyevolution:gui/dislocator/unlocked" }, [0.0, 0.0, 8.0, 8.0], lock, None);
        if !p.locked {
            draw.sprite("sunnyevolution:gui/dislocator/delete", [0.0, 0.0, 8.0, 8.0], abs(o, delete_rect(k)), None);
        }
    }
    // Dragging: the ghost row follows the mouse (clamped to the list), a green line marks the drop gap.
    if dragging && let Some((from, at0)) = press {
        let _ = at0;
        if from < n {
            let y = (mouse[1] - ROW_H / 2.0).clamp(LIST[1] + 1.0, LIST[1] + LIST[3] - 1.0 - ROW_H);
            draw.sprite("sunnyevolution:gui/dislocator/slot_selected", [0.0, 0.0, ROW_W, ROW_H], [o[0] + LIST[0] + 1.0, o[1] + y, ROW_W, ROW_H], Some(0x60FF_FFFF));
            if let Some((k, upper)) = row_at(mouse, true) {
                let gap_k = if upper { k } else { k + 1 };
                let ly = LIST[1] + 1.0 + gap_k as f32 * ROW_STEP - 2.0;
                draw.fill([o[0] + LIST[0] + 1.0, o[1] + ly, ROW_W, 3.0], 0x6000_FF00);
            }
        }
    }
    // Info panel.
    panel(draw, abs(o, INFO));
    let sel = a.selected_place();
    if let Some(p) = sel {
        let l = &p.location;
        let dim = l.dimension.split_once(':').map_or(l.dimension.as_str(), |(_, d)| d).to_owned();
        let lines = [format!("X: {}", l.x.trunc() as i64), format!("Y: {}", l.y.trunc() as i64), format!("Z: {}", l.z.trunc() as i64), dim];
        for (k, s) in lines.iter().enumerate() {
            let s = fit(&*draw, s, INFO[2] - 4.0);
            draw.text(&s, [o[0] + INFO[0] + 2.0, o[1] + INFO[1] + 2.0 + k as f32 * 10.0], 0xFFFF_FFFF, true);
        }
    }
    let b = |draw: &mut dyn DrawContext, r: [f32; 4], label: &str, active: bool| widget_button(draw, abs(o, r), label, active, active && inside(r, mouse));
    b(draw, SET_HERE, &t(host, "set_here", "Set here"), sel.is_some_and(|p| !p.locked));
    // Mode: two-line label.
    widget_button(draw, abs(o, MODE), "", true, inside(MODE, mouse));
    let l1 = t(host, "mode", "Use mode:");
    let l2 = if a.blink { t(host, "mode_blink", "Blink") } else { t(host, "mode_teleport", "Teleport") };
    for (k, s) in [l1, l2].iter().enumerate() {
        draw.text(s, [o[0] + MODE[0] + ((MODE[2] - draw.text_width(s)) / 2.0).floor(), o[1] + MODE[1] + 3.0 + k as f32 * 10.0], 0xFFFF_FFFF, true);
    }
    let room = n < config().displacer.max_places;
    b(draw, ADD, &t(host, "add", "Add new"), room);
    draw.fill(abs(o, STRIP), 0xFF00_0000);
    for (r, sprite) in [(ADD_TOP, "sunnyevolution:gui/dislocator/add_top"), (ADD_BOTTOM, "sunnyevolution:gui/dislocator/add_bottom")] {
        if inside(r, mouse) && room {
            draw.fill(abs(o, r), 0x40FF_FFFF);
        }
        draw.sprite(sprite, [0.0, 0.0, 8.0, 8.0], [o[0] + r[0] + 4.0, o[1] + r[1] - 1.0, 8.0, 8.0], None);
    }
    // Fuel.
    panel(draw, abs(o, FUEL));
    let fuel = match a.fuel_numbers() {
        (f, Some(c)) => t(host, "fuel_blinks", "Fuel: %1$s (+%2$s blinks)").replace("%1$s", &f.to_string()).replace("%2$s", &c.to_string()),
        (f, None) => t(host, "fuel", "Fuel: %1$s").replace("%1$s", &f.to_string()),
    };
    draw.text(&fuel, [o[0] + FUEL[0] + 3.0, o[1] + FUEL[1] + 3.0], 0xFFFF_FFFF, true);
    let not_full = a.fuel < config().displacer.max_fuel;
    b(draw, FUEL_1, "+1", not_full);
    b(draw, FUEL_16, "+16", not_full);
    b(draw, FUEL_ALL, &t(host, "fuel_all", "All"), not_full);
}

fn click(host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<i32> {
    let a = held(host)?;
    let sound = || {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.3), 0);
    };
    let n = a.places.len();
    let scroll = ui(|u| u.scroll);
    // Clicking anywhere but the field being edited ends editing.
    let editing = ui(|u| u.editing);
    if inside(THEME, at) && !right {
        sound();
        super::config_ui::toggle_theme();
        return None;
    }
    if let Some((k, _)) = row_at(at, false) {
        let i = scroll + k;
        let Some(p) = a.places.get(i) else {
            ui(|u| u.editing = None);
            return None;
        };
        if !right && inside(lock_rect(k), at) {
            sound();
            queue(OP_LOCK, i, 0, "");
            return None;
        }
        if !right && !p.locked && inside(delete_rect(k), at) {
            sound();
            ui(|u| u.editing = None);
            queue(OP_DELETE, i, 0, "");
            return None;
        }
        if !inside(name_area(k, p.locked), at) {
            return None;
        }
        if right {
            // Teleport to that entry; the screen closes.
            ui(|u| {
                u.editing = None;
                u.close = true;
            });
            queue(OP_TELEPORT_TO, i, 0, "");
            return None;
        }
        if editing == Some(i) {
            return None;
        }
        ui(|u| u.editing = None);
        let now = Instant::now();
        let double = ui(|u| {
            let d = u.last_click.is_some_and(|(r, when)| r == i && now.duration_since(when).as_millis() < DOUBLE_CLICK_MS);
            u.last_click = Some((i, now));
            u.press = Some((i, at));
            u.dragging = false;
            d
        });
        if i != a.selected {
            queue(OP_SELECT, i, 0, "");
        } else if double && !p.locked {
            ui(|u| {
                u.editing = Some(i);
                u.text = p.name.clone();
                u.select_all = false;
            });
        }
        return None;
    }
    ui(|u| u.editing = None);
    if right {
        return None;
    }
    if inside(BAR, at) && n > ROWS {
        let f = ((at[1] - BAR[1]) / BAR[3]).clamp(0.0, 1.0);
        ui(|u| u.scroll = (f * (n - ROWS) as f32).round() as usize);
        return None;
    }
    let sel = a.selected_place();
    let room = n < config().displacer.max_places;
    if inside(SET_HERE, at) && sel.is_some_and(|p| !p.locked) {
        sound();
        queue(OP_SET_HERE, a.selected, 0, "");
    } else if inside(MODE, at) {
        sound();
        queue(OP_MODE, usize::from(!a.blink), 0, "");
    } else if inside(ADD, at) && room {
        sound();
        ui(|u| u.edit_when_longer = Some(n));
        queue(OP_ADD, 2, 0, "");
    } else if inside(ADD_TOP, at) && room {
        sound();
        ui(|u| {
            u.edit_when_longer = Some(n);
            u.scroll = 0;
        });
        queue(OP_ADD, 0, 0, "");
    } else if inside(ADD_BOTTOM, at) && room {
        sound();
        ui(|u| {
            u.edit_when_longer = Some(n);
            u.scroll_to_end = true;
        });
        queue(OP_ADD, 1, 0, "");
    } else if inside(FUEL_1, at) {
        sound();
        queue(OP_FUEL, 1, 0, "");
    } else if inside(FUEL_16, at) {
        sound();
        queue(OP_FUEL, 16, 0, "");
    } else if inside(FUEL_ALL, at) {
        sound();
        queue(OP_FUEL, 0, 0, "");
    }
    None
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let Some(a) = held(host) else { return };
    if ui(|u| u.dragging) {
        return;
    }
    let grey = 0xFFAA_AAAA;
    let line = |lines: &mut Vec<(Text, u32)>, s: String, c: u32| lines.push((Text::literal(s), c));
    let scroll = ui(|u| u.scroll);
    if let Some((k, _)) = row_at(at, false)
        && let Some(p) = a.places.get(scroll + k)
    {
        line(lines, p.name.clone(), 0xFF55_FFFF);
        line(lines, t(host, "tip_teleport", "Right-click to teleport"), grey);
        line(lines, t(host, "tip_rename", "Double-click to rename"), grey);
        line(lines, t(host, "tip_unlocked", "(must be unlocked)"), grey);
        line(lines, t(host, "tip_drag", "Click and drag to move"), grey);
        return;
    }
    if inside(INFO, at)
        && let Some(p) = a.selected_place()
    {
        let l = &p.location;
        let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
        let dim = if shift { l.dimension.clone() } else { l.dimension.split_once(':').map_or(l.dimension.as_str(), |(_, d)| d).to_owned() };
        line(lines, p.name.clone(), 0xFF55_FFFF);
        for s in [format!("X: {}", l.x.trunc() as i64), format!("Y: {}", l.y.trunc() as i64), format!("Z: {}", l.z.trunc() as i64), dim] {
            line(lines, s, 0xFFFF_AA00);
        }
        return;
    }
    let tip = if inside(SET_HERE, at) {
        t(host, "tip_set_here", "Moves the selected place to where you stand (unlocked places only)")
    } else if inside(MODE, at) {
        t(host, "tip_mode", "Right-click with the displacer teleports to the selected place or blinks; key binds exist for both")
    } else if inside(ADD, at) {
        t(host, "tip_add", "Adds where you stand below the selected place")
    } else if inside(ADD_TOP, at) {
        t(host, "tip_add_top", "Add to the top")
    } else if inside(ADD_BOTTOM, at) {
        t(host, "tip_add_bottom", "Add to the bottom")
    } else if inside(FUEL, at) {
        t(host, "tip_fuel", "Total teleports remaining")
    } else if inside(FUEL_1, at) || inside(FUEL_16, at) || inside(FUEL_ALL, at) {
        t(host, "tip_fuel_add", "Takes ender pearls from your inventory: 1 pearl is 1 fuel")
    } else if inside(THEME, at) {
        t(host, "tip_theme", "Light / dark theme")
    } else {
        return;
    };
    line(lines, tip, 0xFFFF_FFFF);
}

fn our_screen_open(host: &dyn ClientHost) -> bool {
    host.local_player().and_then(|p| p.container_menu(host)).is_some_and(|m| m.kind(host).flatten().as_deref() == Some(MENU))
}

/// Send the edited name (each change of the text goes to the server).
fn send_name(u: &mut Ui) {
    if let Some(i) = u.editing {
        let name: String = u.text.chars().take(config().displacer.name_max_length).collect();
        u.pending.push((OP_RENAME, i, 0, name));
    }
}

/// A character typed while a screen is open. True when the name field took it.
pub(crate) fn char_typed(c: char) -> bool {
    ui(|u| {
        if u.editing.is_none() {
            return false;
        }
        if c.is_control() {
            return true;
        }
        if u.select_all {
            u.text.clear();
            u.select_all = false;
        }
        if u.text.chars().count() < config().displacer.name_max_length {
            u.text.push(c);
            send_name(u);
        }
        true
    })
}

/// A key pressed while a screen is open. True when consumed (every key while a name is being edited).
pub(crate) fn key_pressed(key: &str) -> bool {
    ui(|u| {
        if u.editing.is_none() {
            return false;
        }
        match key {
            "key.keyboard.backspace" => {
                if u.select_all {
                    u.text.clear();
                    u.select_all = false;
                } else {
                    u.text.pop();
                }
                send_name(u);
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" | "key.keyboard.escape" => u.editing = None,
            _ => {}
        }
        true
    })
}

fn rel(screen: &ScreenView<'_>) -> [f32; 2] {
    [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]]
}

pub(crate) fn mouse_scrolled(screen: &ScreenView<'_>, scroll: f64) -> bool {
    if screen.menu != Some(MENU) || scroll == 0.0 {
        return false;
    }
    let at = rel(screen);
    if !inside([BAR[0], LIST[1], LIST[0] + LIST[2] - BAR[0], LIST[3]], at) {
        return false;
    }
    ui(|u| {
        u.scroll = if scroll > 0.0 { u.scroll.saturating_sub(1) } else { u.scroll + 1 };
    });
    true
}

/// A left drag: leaving the pressed row starts moving it.
pub(crate) fn mouse_dragged(screen: &ScreenView<'_>, button: i32) -> bool {
    if screen.menu != Some(MENU) || button != 0 {
        return false;
    }
    let at = rel(screen);
    ui(|u| {
        let Some((i, _)) = u.press else { return false };
        if !u.dragging {
            let k = i.wrapping_sub(u.scroll);
            if k < ROWS && inside(row_rect(k), at) {
                return false;
            }
            u.dragging = true;
            u.editing = None;
        }
        true
    })
}

/// Releasing a drag over a row moves the entry to the gap (above the row in its upper half, below otherwise).
pub(crate) fn mouse_released(screen: &ScreenView<'_>, button: i32) -> bool {
    if screen.menu != Some(MENU) || button != 0 {
        return false;
    }
    let at = rel(screen);
    ui(|u| {
        let press = u.press.take();
        let was = std::mem::take(&mut u.dragging);
        let Some((from, _)) = press else { return false };
        if !was {
            return false;
        }
        if inside(LIST, at)
            && let Some((k, upper)) = row_at(at, true)
        {
            let gap = u.scroll + if upper { k } else { k + 1 };
            u.pending.push((OP_MOVE, from, gap, String::new()));
        }
        true
    })
}

/// Client tick: send queued actions; close when the player died or carries no advanced displacer.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    let open = our_screen_open(&*host);
    let (sends, close) = ui(|u| {
        if !open {
            u.editing = None;
            u.press = None;
            u.dragging = false;
        }
        (std::mem::take(&mut u.pending), std::mem::take(&mut u.close))
    });
    for (op, a, b, name) in sends {
        dsp::send_action(host, op, a, b, &name);
    }
    if open {
        let dead = host.local_player().and_then(|p| p.entity().is_alive(&*host)) == Some(false);
        if close || dead || held(&*host).is_none() {
            let _ = host.close_screen();
        }
    }
    dsp::client_tick(host);
}
