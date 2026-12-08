//! The guide's window: the navigation on the left (the guide's page tree), the page on the right, a title bar with
//! Back, Contents and the close cross. Drawn in `screen_render_post`, over the open container screen (W over an item)
//! or over the mod's own screen (`/guideme`, `mod_screen_open`). Scenes are Sunrise's `DrawContext::draw_scene`:
//! drag to turn them, scroll over one to zoom.

use crate::book::{self, Guide, with_guides};
use crate::md::{self, Block, Link, Span};
use mod_api::serde_json::Value;
use mod_api::client::hud_layout;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const BG: u32 = 0xF01A_1B22;
const NAV_BG: u32 = 0xF022_2430;
const EDGE: u32 = 0xFF4A_4E60;
const TEXT: u32 = 0xFFD8_D8D8;
const DIM: u32 = 0xFF90_90A0;
const LINK: u32 = 0xFF6F_A8FF;
const HEAD: u32 = 0xFFFF_E080;
const NAV_W: f32 = 132.0;
const LINE: f32 = 10.0;

#[derive(Clone, Debug)]
pub(crate) enum Target {
    Page(usize, String),
    Item(String),
    Back,
    /// The title bar's Forward: the page Back left.
    Forward,
    Contents,
    Close,
    Scene(usize),
    /// A scene's corner buttons: zoom in (true) or out, and back to its first view.
    SceneZoom(usize, bool),
    SceneReset(usize),
    Nav,
    /// A tooltip of its own (a fluid slot's name and amount).
    Tip(String),
    /// The title bar's Home: back to the gallery of guides.
    Home,
    /// The title bar's Search: every guide's pages by their words.
    Search,
    /// A gallery tile: that guide's start page.
    Tile(usize),
    /// A `<CommandLink>`: run this command.
    Command(String),
}

#[derive(Default)]
pub(crate) struct View {
    pub open: bool,
    /// Opened with `mod_screen_open` (our own screen), not over another.
    pub own_screen: bool,
    pub guide: usize,
    pub page: String,
    pub history: Vec<(usize, String)>,
    /// Where Back came from, for Forward (most recent last); cleared by going anywhere new.
    pub ahead: Vec<(usize, String)>,
    pub scroll: f32,
    pub nav_scroll: f32,
    /// Each scene's turn and zoom on this page, by its order: (yaw, pitch, zoom).
    pub scenes: HashMap<usize, (f32, f32, f32)>,
    pub dragging: Option<usize>,
    /// The scene being dragged turns (left button) or moves (right button, GuideME's translate).
    pub panning: bool,
    /// Each scene's move, in blocks, and its scale (GUI pixels per block) from the last frame.
    pub pans: HashMap<usize, [f32; 3]>,
    pub scene_scale: HashMap<usize, f32>,
    pub targets: Vec<([f32; 4], Target)>,
    /// This frame's scene annotations with text: where each was drawn and its tooltip.
    pub tips: Vec<Tip>,
    pub rect: [f32; 4],
    pub content: [f32; 4],
    pub nav: [f32; 4],
    /// The page height last frame, to keep the scroll in range.
    pub page_height: f32,
    pub nav_height: f32,
    /// An open asked for by a command, done on the next frame (it needs the mutable host).
    pub pending: Option<(usize, String)>,
    pub lang: String,
    /// The shown guide's namespace (inline pictures resolve against it while drawing).
    pub ns: String,
    /// What the pointer is over this frame, its tooltip drawn after the locks are released.
    pub hover: Option<Target>,
    /// The home (gallery of guides) is shown instead of a page.
    pub home: bool,
    /// The home's search, its selected tile, scroll (kept between opens) and layout from the last frame.
    pub query: String,
    pub sel: usize,
    pub home_scroll: f32,
    pub home_height: f32,
    pub home_area: [f32; 4],
    pub cols: usize,
    /// The tiles the search keeps, by guide, from the last frame (keys act on them).
    pub tiles: Vec<usize>,
    /// Scroll the selected tile into view on the next frame (it moved by key).
    pub reveal: bool,
    /// The search (shown in the home's place), its words and the pages found from the last frame.
    pub searching: bool,
    /// A `<CommandLink>`'s command, sent on the next frame (sending needs the frame hook's mutable host).
    pub command: Option<String>,
    pub squery: String,
    pub hits: Vec<(usize, String)>,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);

pub(crate) fn with<T>(f: impl FnOnce(&mut View) -> T) -> T {
    let mut g = VIEW.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(View::default))
}

pub(crate) fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// History marks for the gallery and the search (its words as the page), beside real (guide, page) entries.
pub(crate) const AT_HOME: usize = usize::MAX - 1;
pub(crate) const AT_SEARCH: usize = usize::MAX - 2;

impl View {
    /// Where the window is now, as a history entry: a page, the gallery or the search with its words.
    pub(crate) fn here(&self) -> (usize, String) {
        match (self.home, self.searching) {
            (true, true) => (AT_SEARCH, self.squery.clone()),
            (true, false) => (AT_HOME, String::new()),
            _ => (self.guide, self.page.clone()),
        }
    }
    /// Shows a history entry (no history change).
    fn show(&mut self, (g, p): (usize, String)) {
        self.scroll = 0.0;
        self.scenes.clear();
        self.pans.clear();
        self.dragging = None;
        match g {
            AT_HOME | AT_SEARCH => {
                self.home = true;
                self.searching = g == AT_SEARCH;
                if self.searching {
                    self.squery = p;
                    self.sel = 0;
                    self.home_scroll = 0.0;
                }
            }
            _ => {
                self.home = false;
                self.searching = false;
                self.guide = g;
                self.page = p;
            }
        }
    }
    pub(crate) fn forward(&mut self) {
        if let Some(next) = self.ahead.pop() {
            self.history.push(self.here());
            self.show(next);
        }
    }
    pub(crate) fn go(&mut self, guide: usize, page: String) {
        if self.open {
            self.history.push(self.here());
            self.ahead.clear();
        }
        self.open = true;
        self.home = false;
        self.searching = false;
        self.guide = guide;
        self.page = page;
        self.scroll = 0.0;
        self.scenes.clear();
        self.pans.clear();
    }
    pub(crate) fn back(&mut self) {
        if let Some(prev) = self.history.pop() {
            self.ahead.push(self.here());
            self.show(prev);
        }
    }
    /// Shows the gallery of guides (search and scroll kept).
    pub(crate) fn go_home(&mut self) {
        // From a page or the search, Back returns there.
        if self.open && (!self.home || self.searching) {
            self.history.push(self.here());
            self.ahead.clear();
        }
        self.open = true;
        self.home = true;
        self.searching = false;
        self.scenes.clear();
        self.pans.clear();
        self.dragging = None;
    }
    pub(crate) fn close(&mut self) {
        self.open = false;
        self.home = false;
        self.own_screen = false;
        self.history.clear();
        self.ahead.clear();
        self.dragging = None;
    }
    pub(crate) fn target_at(&self, at: [f32; 2]) -> Option<Target> {
        self.targets.iter().rev().find(|(r, _)| inside(*r, at)).map(|(_, t)| t.clone())
    }
}

/// `<IfMods items="a:x,b:y">...</IfMods>`: the part shows only when every item named is in the game (one item of
/// each other mod a page talks about, as our guide tools write it); the tags themselves never show.
pub(crate) fn if_mods(host: &dyn Host, body: &str) -> String {
    if !body.contains("<IfMods") {
        return body.to_owned();
    }
    let mut out = String::new();
    let mut rest = body;
    while let Some(start) = rest.find("<IfMods") {
        out.push_str(&rest[..start]);
        let head_end = rest[start..].find('>').map_or(rest.len(), |e| start + e + 1);
        let head = &rest[start..head_end];
        let close = rest[head_end..].find("</IfMods>").map_or(rest.len(), |e| head_end + e);
        let items = head.split("items=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
        let ids = ids(host);
        if items.split(',').map(str::trim).filter(|i| !i.is_empty()).all(|i| ids.contains_key(i)) {
            out.push_str(rest[head_end..close].trim_start_matches('\n'));
        }
        rest = rest.get(close + "</IfMods>".len()..).unwrap_or("").trim_start_matches('\n');
    }
    out.push_str(rest);
    out
}

/// Item keys by id, made once.
fn ids(host: &dyn Host) -> &'static HashMap<String, ItemKey> {
    static IDS: OnceLock<HashMap<String, ItemKey>> = OnceLock::new();
    IDS.get_or_init(|| host.item_keys().into_iter().filter_map(|k| Some((k.id(host)?.to_owned(), k))).collect())
}

/// A page's blocks with its item mentions linked (`md::autolink`), made once per page and language: the
/// search over every name is too slow for each frame.
fn linked_blocks(host: &dyn ClientHost, gs: &[Guide], key: (usize, &str, &str), make: impl FnOnce() -> Vec<Block>) -> Vec<Block> {
    static CACHE: Mutex<Option<((usize, String, String), Vec<Block>)>> = Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, b)) = g.as_ref()
        && (k.0, k.1.as_str(), k.2.as_str()) == key
    {
        return b.clone();
    }
    let own: Vec<String> = gs.get(key.0).and_then(|g| g.pages.get(key.1)).map(|p| p.items.clone()).unwrap_or_default();
    let names = linkable(host, gs, key.2);
    let blocks = md::autolink(make(), &names, |id| {
        !own.iter().any(|i| i == id || i.ends_with(&format!(":{id}"))) && book::page_in(gs, id).is_some_and(|(gi, p)| (gi, p.as_str()) != (key.0, key.1))
    });
    *g = Some(((key.0, key.1.to_owned(), key.2.to_owned()), blocks.clone()));
    blocks
}

/// The names (4 characters or more) of the items that have a guide page, in the game's language, longest first.
fn linkable(host: &dyn ClientHost, gs: &[Guide], lang: &str) -> Vec<(String, String)> {
    static NAMES: Mutex<Option<(String, Vec<(String, String)>)>> = Mutex::new(None);
    let mut g = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((l, n)) = g.as_ref()
        && l == lang
    {
        return n.clone();
    }
    let mut names: Vec<(String, String)> = ids(host)
        .keys()
        .filter(|id| book::page_in(gs, id).is_some())
        .map(|id| (item_name(host, id), id.clone()))
        .filter(|(n, _)| n.chars().count() >= 4)
        .collect();
    names.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    names.dedup_by(|a, b| a.0 == b.0);
    *g = Some((lang.to_owned(), names.clone()));
    names
}

/// An item's name in the game's language (its tooltip's first line).
fn item_name(host: &dyn ClientHost, id: &str) -> String {
    static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut g = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let names = g.get_or_insert_with(HashMap::new);
    if let Some(n) = names.get(id) {
        return n.clone();
    }
    let name = ids(host)
        .get(id)
        .and_then(|k| ItemResource::of(&ItemStack::of(*k)).tooltip(host, false, false))
        .and_then(|lines| lines.into_iter().find_map(|e| match e {
            TooltipElement::Text(t, _) => Some(host.text_string(&t)),
            _ => None,
        }))
        .unwrap_or_else(|| id.to_owned());
    names.insert(id.to_owned(), name.clone());
    name
}

pub(crate) fn tr(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(key).unwrap_or_else(|| fallback.to_owned())
}

/// The selected language's locale id (`en_us`, `zh_cn`), for a guide's `_<lang>/` page folders.
pub(crate) fn language(host: &dyn ClientHost) -> String {
    pick_language(
        host.client_session().client_language().as_deref(),
        host.translate("guideme.lang_code"),
        host.translate("language.code"),
    )
}

/// The client's applied language (a locale id) when the session has one; else a lang file's `guideme.lang_code`;
/// else vanilla's `language.code` mapped back to a locale id (in 26.3 it is a tag such as `zho-Hans_CN`).
pub(crate) fn pick_language(client: Option<&str>, own: Option<String>, vanilla: Option<String>) -> String {
    if let Some(c) = client.map(str::trim).filter(|c| !c.is_empty()) {
        return c.to_lowercase();
    }
    own.map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty())
        .or_else(|| vanilla.map(|c| locale_from_code(&c)))
        .unwrap_or_else(|| "en_us".to_owned())
}

/// A language tag (`zho-Hans_CN`, `jpn_JP`, `pt-BR`) as a Minecraft locale id (`zh_cn`, `ja_jp`, `pt_br`): the script
/// part dropped, ISO 639-2/3 language codes shortened to their two-letter form where one exists.
pub(crate) fn locale_from_code(code: &str) -> String {
    let code = code.trim().replace('-', "_");
    let mut parts = code.split('_').filter(|p| !p.is_empty());
    let lang = parts.next().unwrap_or("en").to_lowercase();
    // The region is the last two-letter or three-digit part (a four-letter part is a script: Hans, Hant, Latn).
    let region = code.split('_').skip(1).filter(|p| p.len() != 4).last().map(str::to_lowercase);
    const THREE_TO_TWO: &[(&str, &str)] = &[
        ("zho", "zh"), ("chi", "zh"), ("jpn", "ja"), ("kor", "ko"), ("deu", "de"), ("ger", "de"), ("spa", "es"),
        ("fra", "fr"), ("fre", "fr"), ("ita", "it"), ("por", "pt"), ("rus", "ru"), ("ukr", "uk"), ("pol", "pl"),
        ("nld", "nl"), ("dut", "nl"), ("swe", "sv"), ("nor", "no"), ("nob", "nb"), ("nno", "nn"), ("dan", "da"),
        ("fin", "fi"), ("ces", "cs"), ("cze", "cs"), ("slk", "sk"), ("slo", "sk"), ("hun", "hu"), ("ron", "ro"),
        ("rum", "ro"), ("bul", "bg"), ("ell", "el"), ("gre", "el"), ("tur", "tr"), ("ara", "ar"), ("heb", "he"),
        ("hin", "hi"), ("tha", "th"), ("vie", "vi"), ("ind", "id"), ("msa", "ms"), ("may", "ms"), ("eng", "en"),
        ("cat", "ca"), ("hrv", "hr"), ("srp", "sr"), ("slv", "sl"), ("lit", "lt"), ("lav", "lv"), ("est", "et"),
        ("fas", "fa"), ("per", "fa"), ("bel", "be"), ("kaz", "kk"), ("isl", "is"), ("ice", "is"), ("gle", "ga"),
        ("cym", "cy"), ("wel", "cy"), ("eus", "eu"), ("baq", "eu"), ("glg", "gl"), ("afr", "af"), ("fil", "fil"),
    ];
    let lang = THREE_TO_TWO.iter().find(|(three, _)| *three == lang).map_or(lang.clone(), |(_, two)| (*two).to_owned());
    match region {
        Some(r) => format!("{lang}_{r}"),
        None => lang,
    }
}

/// Cuts the click places pushed since `first` to `area` (what a clip showed of them), dropping those wholly outside.
pub(crate) fn cut_targets(v: &mut View, first: usize, area: [f32; 4]) {
    let mut i = first;
    while i < v.targets.len() {
        match cut(v.targets[i].0, area) {
            Some(r) => {
                v.targets[i].0 = r;
                i += 1;
            }
            None => {
                v.targets.remove(i);
            }
        }
    }
}

/// The part of `r` inside `area`, None when they don't meet.
pub(crate) fn cut(r: [f32; 4], area: [f32; 4]) -> Option<[f32; 4]> {
    let (x0, y0) = (r[0].max(area[0]), r[1].max(area[1]));
    let (x1, y1) = ((r[0] + r[2]).min(area[0] + area[2]), (r[1] + r[3]).min(area[1] + area[3]));
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// `<KeyBind>` and `<PlayerName>` spans (`\u{3}`) as the text they show now: the key's Controls label, the player.
fn resolve_spans(host: &dyn ClientHost, spans: &[Span]) -> Vec<Span> {
    spans
        .iter()
        .map(|s| match s.text.strip_prefix('\u{3}') {
            Some("@player") => Span { text: tr(host, "guideme.player", "you"), ..s.clone() },
            Some(id) => {
                // A vanilla mapping (`key.jump`), else a mod's (`key.<mod>.<name>`, as Java names them).
                let vanilla = host.vanilla_key_mapping(id).ok().and_then(|m| m.translated_key_message(host).ok());
                let modded = || {
                    let (owner, name) = id.strip_prefix("key.")?.split_once('.')?;
                    host.mod_key_mapping(owner, name).ok()?.translated_key_message(host).ok()
                };
                let label = vanilla.or_else(modded).map(|t| host.text_string(&t)).unwrap_or_else(|| id.to_owned());
                Span { text: label, ..s.clone() }
            }
            None => s.clone(),
        })
        .collect()
}

/// Lays out styled words in a width, drawing the visible ones; returns the height used.
#[allow(clippy::too_many_arguments)]
/// A table cell's width on one line: its words (bold in a header) and its item links (icon and name).
fn cell_width(host: &dyn ClientHost, draw: &mut dyn DrawContext, cell: &[Span], header: bool) -> f32 {
    let space = draw.text_width(" ");
    let mut w = 0.0;
    for s in cell {
        if s.text == "\n" {
            continue;
        }
        if s.text.starts_with('\u{2}') {
            // An inline picture: about an icon's width.
            w += 10.0 + space;
        } else if let Some(id) = s.text.strip_prefix('\u{1}') {
            w += 10.0 + draw.text_width(&item_name(host, id)) + space;
        } else {
            let shown = if s.bold || header { format!("§l{}", s.text) } else { s.text.clone() };
            w += draw.text_width(&shown);
        }
    }
    w
}

/// Table columns from their one-line widths: as wide as they need when the page has room (the rest shared out evenly),
/// else cut in proportion, never under a third of an even share so a short column stays readable.
pub(crate) fn column_widths(natural: &[f32], width: f32) -> Vec<f32> {
    let n = natural.len().max(1) as f32;
    let total: f32 = natural.iter().sum();
    if total <= width {
        let extra = (width - total) / n;
        return natural.iter().map(|w| w + extra).collect();
    }
    // Each column first gets its floor; the rest of the page goes to what columns need beyond it, in proportion.
    let floor = width / n / 3.0;
    let excess: Vec<f32> = natural.iter().map(|w| (w - floor).max(0.0)).collect();
    let spare = (width - floor * n).max(0.0);
    let sum: f32 = excess.iter().sum::<f32>().max(f32::EPSILON);
    excess.iter().map(|e| floor + e * spare / sum).collect()
}

fn flow(
    v: &mut View,
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    spans: &[Span],
    at: [f32; 2],
    width: f32,
    colour: u32,
    clip: [f32; 2],
) -> f32 {
    let resolved = resolve_spans(host, spans);
    let spans: &[Span] = &resolved;
    let (left, mut x, mut y) = (at[0], at[0], at[1]);
    let space = draw.text_width(" ");
    // Any part of the line on the page: the page's clip cuts the rest.
    let visible = |y: f32| y + LINE > clip[0] && y < clip[1];
    let g = v.guide;
    let page = v.page.clone();
    for s in spans {
        if s.text == "\n" {
            x = left;
            y += LINE;
            continue;
        }
        // An inline picture: scaled to the line's height, its alt text when the guide has no such picture.
        if let Some(rest) = s.text.strip_prefix('\u{2}') {
            let (src, alt) = rest.split_once('\u{0}').unwrap_or((rest, ""));
            let ns = v.ns.clone();
            match image(host, &ns, &page, src) {
                Some((pic, size)) => {
                    let h = 9.0;
                    let w = (size[0] as f32 * h / size[1].max(1) as f32).min(width);
                    if x > left && x + w > left + width {
                        x = left;
                        y += LINE;
                    }
                    if visible(y) {
                        let dst = [x, y - 1.0, w, h];
                        match pic {
                            Pic::Texture(id) => {
                                let tex = [size[0] as i32, size[1] as i32];
                                let _ = draw.draw_gui(&mut |c| c.texture(&id, dst, GuiBlitRegion::new([0.0, 0.0], tex, tex), 0xFFFF_FFFF));
                            }
                            Pic::Sprite(name) => {
                                let _ = draw.sprite(&name, [0.0, 0.0, size[0] as f32, size[1] as f32], dst, None);
                            }
                        }
                    }
                    x += w + space;
                }
                None => {
                    let ww = draw.text_width(alt);
                    if x > left && x + ww > left + width {
                        x = left;
                        y += LINE;
                    }
                    if visible(y) {
                        draw.text(alt, [x, y], DIM, false);
                    }
                    x += ww + space;
                }
            }
            continue;
        }
        // An item link: its icon, then its name.
        if let Some(id) = s.text.strip_prefix('\u{1}') {
            let name = item_name(host, id);
            let w = 10.0 + draw.text_width(&name);
            if x > left && x + w > left + width {
                x = left;
                y += LINE;
            }
            if visible(y)
                && let Some(k) = ids(host).get(id)
            {
                draw.item(*k, [x, y - 1.0], 9.0);
            }
            if w <= width {
                if visible(y) {
                    draw.text(&name, [x + 10.0, y], LINK, false);
                    v.targets.push(([x, y - 1.0, w, LINE], Target::Item(id.to_owned())));
                }
                x += w + space;
                continue;
            }
            // Wider than the space (a narrow table column): the name wraps by words after the icon.
            let indent = x + 10.0;
            let mut wx = indent;
            for word in name.split(' ').filter(|w| !w.is_empty()) {
                let ww = draw.text_width(word);
                if wx > indent && wx + ww > left + width {
                    wx = indent;
                    y += LINE;
                }
                if visible(y) {
                    draw.text(word, [wx, y], LINK, false);
                    v.targets.push(([wx, y - 1.0, ww, LINE], Target::Item(id.to_owned())));
                }
                wx += ww + space;
            }
            x = wx;
            continue;
        }
        let words: Vec<&str> = s.text.split(' ').collect();
        let lead = s.text.starts_with(' ');
        for (wi, word) in words.iter().enumerate() {
            if word.is_empty() {
                if wi == 0 && lead && x > left {
                    x += space;
                }
                continue;
            }
            let shown = if s.bold { format!("§l{word}") } else if s.italic { format!("§o{word}") } else { (*word).to_owned() };
            let ww = draw.text_width(&shown);
            if x > left && x + ww > left + width {
                x = left;
                y += LINE;
            }
            let col = if s.link.is_some() { LINK } else if s.code { 0xFFB0_E0B0 } else if s.bold { 0xFFFF_FFFF } else { colour };
            if visible(y) {
                if s.code {
                    draw.fill([x - 1.0, y - 1.0, ww + 2.0, LINE], 0x40FF_FFFF);
                }
                draw.text(&shown, [x, y], col, false);
                match &s.link {
                    Some(Link::Page(p)) => {
                        let target = book::resolve(&page, p);
                        v.targets.push(([x, y - 1.0, ww, LINE], Target::Page(g, target)));
                    }
                    Some(Link::Item(id)) => v.targets.push(([x, y - 1.0, ww, LINE], Target::Item(id.clone()))),
                    Some(Link::Command(c)) => v.targets.push(([x, y - 1.0, ww, LINE], Target::Command(c.clone()))),
                    _ => {}
                }
            }
            x += ww;
            if wi + 1 < words.len() {
                x += space;
            }
        }
    }
    y - at[1] + LINE
}

/// The recipe that makes `item` (or has id `recipe`), in vanilla's types and the guide's own.
/// The vanilla recipe types `<Recipe>` and `<RecipeFor>` look in. The server sends them to the clients
/// (`datapack_sync`): a client's own table has only vanilla's and content mods' recipes, not a native mod's
/// `data/` ones (Tinkers' `<Recipe id="tconstruct:common/fantastic_foundry">` drew nothing).
pub(crate) const VANILLA_KINDS: [&str; 8] = [
    "minecraft:crafting_shaped",
    "minecraft:crafting_shapeless",
    "minecraft:crafting_transmute",
    "minecraft:smelting",
    "minecraft:blasting",
    "minecraft:smoking",
    "minecraft:stonecutting",
    "minecraft:smithing_transform",
];

fn find_recipe(host: &dyn Host, guide: &Guide, item: Option<&str>, recipe: Option<&str>) -> Option<Recipe> {
    let mut kinds: Vec<String> = VANILLA_KINDS
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    kinds.extend(guide.recipe_types.iter().cloned());
    for kind in &kinds {
        for r in host.recipes_of_type(kind).iter() {
            if recipe.is_some_and(|id| r.id == id || r.id.ends_with(&format!(":{}", id.split(':').next_back().unwrap_or(id)))) {
                return Some(r.clone());
            }
            if let Some(item) = item {
                let made = r.results.first().and_then(|s| s.item().id(host).map(str::to_owned)).or_else(|| result_id(&r.json));
                if made.as_deref() == Some(item) {
                    return Some(r.clone());
                }
            }
        }
    }
    None
}

fn result_id(v: &Value) -> Option<String> {
    let r = &v["result"];
    r.as_str().or_else(|| r["id"].as_str()).or_else(|| r["item"].as_str()).map(|s| book::item_id("minecraft", s))
}

fn ingredient_items(host: &dyn Host, v: &Value) -> Vec<ItemKey> {
    let inner = v.get("ingredient").unwrap_or(v);
    match host.recipe_ingredient(&inner.to_string()) {
        Ok(Some(ing)) => ing.order.iter().filter_map(|id| ids(host).get(id).copied()).collect(),
        _ => Vec::new(),
    }
}

fn cycle(list: &[ItemKey], millis: u64) -> Option<ItemKey> {
    (!list.is_empty()).then(|| list[(millis / 1000) as usize % list.len()])
}

fn slot(draw: &mut dyn DrawContext, at: [f32; 2]) {
    draw.fill([at[0], at[1], 18.0, 18.0], 0xFF37_3737);
    draw.fill([at[0] + 1.0, at[1] + 1.0, 16.0, 16.0], 0xFF8B_8B8B);
}

/// A recipe as a grid of inputs, an arrow and its result; returns its height.
#[allow(clippy::too_many_arguments)]
fn draw_recipe(v: &mut View, host: &dyn ClientHost, draw: &mut dyn DrawContext, r: &Recipe, at: [f32; 2], show: bool, millis: u64, layout: Option<&Value>) -> f32 {
    if !VANILLA_KINDS.contains(&r.kind.as_str()) {
        return draw_mod_recipe(v, host, draw, r, at, show, millis, layout);
    }
    let json = &*r.json;
    let mut cells: Vec<(usize, usize, Vec<ItemKey>)> = Vec::new();
    if r.kind == "minecraft:crafting_shaped" {
        let pattern: Vec<&str> = json["pattern"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        for (y, row) in pattern.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if ch != ' ' {
                    cells.push((x, y, ingredient_items(host, &json["key"][ch.to_string()])));
                }
            }
        }
    } else {
        let list: Vec<Vec<ItemKey>> = if !r.ingredients.is_empty() {
            r.ingredients.iter().map(|i| i.order.iter().filter_map(|id| ids(host).get(id).copied()).collect()).collect()
        } else {
            ["ingredient", "input", "template", "base", "addition", "material"]
                .iter()
                .filter(|k| !json[**k].is_null())
                .map(|k| ingredient_items(host, &json[*k]))
                .chain(json["ingredients"].as_array().into_iter().flatten().map(|i| ingredient_items(host, i)))
                .collect()
        };
        let crafting = r.kind.starts_with("minecraft:crafting");
        let side = if crafting { if list.len() <= 4 { 2 } else { 3 } } else { list.len().max(1) };
        for (i, items) in list.into_iter().enumerate() {
            cells.push((i % side, i / side, items));
        }
    }
    let rows = cells.iter().map(|c| c.1 + 1).max().unwrap_or(1).max(1);
    let cols = cells.iter().map(|c| c.0 + 1).max().unwrap_or(1).max(1);
    let h = rows as f32 * 18.0;
    if show {
        for (x, y, items) in &cells {
            let p = [at[0] + *x as f32 * 18.0, at[1] + *y as f32 * 18.0];
            slot(draw, p);
            if let Some(k) = cycle(items, millis) {
                draw.item(k, [p[0] + 1.0, p[1] + 1.0], 16.0);
                v.targets.push(([p[0], p[1], 18.0, 18.0], Target::Item(k.id(host).unwrap_or_default().to_owned())));
            }
        }
        let ax = at[0] + cols as f32 * 18.0 + 6.0;
        let ay = at[1] + (h - 9.0) / 2.0;
        draw.text("->", [ax, ay], TEXT, false);
        let rp = [ax + 18.0, at[1] + (h - 18.0) / 2.0];
        slot(draw, rp);
        let result = r.results.first().cloned().or_else(|| result_id(json).and_then(|id| ids(host).get(&id).and_then(|k| ItemStack::new(*k, json["result"]["count"].as_u64().unwrap_or(1) as u32))));
        if let Some(stack) = result {
            draw.gui_draw_item_with(&stack, [rp[0] + 1.0, rp[1] + 1.0], None);
            v.targets.push(([rp[0], rp[1], 18.0, 18.0], Target::Item(stack.item().id(host).unwrap_or_default().to_owned())));
        }
    }
    h + 6.0
}

/// One slot of a mod's recipe: items to cycle through (with a count), or a fluid and its amount (mB).
enum Cell {
    Items(Vec<ItemKey>, u32),
    Fluid(String, u64),
}

/// `a.0.b`: a key path into a recipe's JSON.
fn at_path<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |v, k| match k.parse::<usize>() {
        Ok(i) if v.is_array() => &v[i],
        _ => &v[k],
    })
}

/// A JSON value of a mod's recipe as slots: a fluid (`{"fluid": id, "amount": n}`, a fluid `tag` with an amount),
/// an item (`"id"`, `{"item"|"id": id, "count": n}`), an ingredient (a `#tag`, a list), or a list of them.
fn cells_of(host: &dyn Host, ns: &str, v: &Value, out: &mut Vec<Cell>) {
    if v.is_null() {
        return;
    }
    if let Some(a) = v.as_array()
        && a.iter().all(Value::is_object)
        && a.iter().any(|x| !x["amount"].is_null() || !x["fluid"].is_null() || !x["item"].is_null() || !x["count"].is_null())
    {
        for x in a {
            cells_of(host, ns, x, out);
        }
        return;
    }
    let amount = v["amount"].as_u64();
    if let Some(f) = v["fluid"].as_str().or_else(|| v["fluid"]["fluid"].as_str()) {
        out.push(Cell::Fluid(book::item_id("minecraft", f), amount.or_else(|| v["fluid"]["amount"].as_u64()).unwrap_or(0)));
        return;
    }
    if let (Some(tag), Some(n)) = (v["tag"].as_str(), amount) {
        // A fluid tag (`c:molten_iron`): the guide's own fluid of that name.
        let name = tag.rsplit([':', '/']).next().unwrap_or(tag);
        out.push(Cell::Fluid(format!("{ns}:{name}"), n));
        return;
    }
    // Wrappers the game can't read: Mantle's fluid container shows its `display` item, Forge's difference its `base`.
    for k in ["display", "base"] {
        if v[k].is_object() {
            return cells_of(host, ns, &v[k], out);
        }
    }
    let count = v["count"].as_u64().unwrap_or(1) as u32;
    // An item tag in the old `{"tag": t}` form: the game reads `#t`.
    if let Some(tag) = v["tag"].as_str() {
        // Forge's tags are the common `c:` ones here.
        let mut items = ingredient_items(host, &Value::String(format!("#{tag}")));
        if items.is_empty() && let Some(rest) = tag.strip_prefix("forge:") {
            items = ingredient_items(host, &Value::String(format!("#c:{rest}")));
        }
        if !items.is_empty() {
            out.push(Cell::Items(items, count));
        }
        return;
    }
    let id = v.as_str().filter(|s| !s.starts_with('#')).or_else(|| v["item"].as_str()).or_else(|| v["id"].as_str());
    let items = match id.and_then(|i| ids(host).get(&book::item_id("minecraft", i)).copied()) {
        Some(k) => vec![k],
        None => ingredient_items(host, v),
    };
    if !items.is_empty() {
        out.push(Cell::Items(items, count));
    }
}

fn fluid_tip(host: &dyn ClientHost, id: &str, mb: u64) -> String {
    let name = host.fluid_name(id);
    if mb == 0 { name } else { format!("{name}\n§7{} B", trim_num(mb as f64 / 1000.0)) }
}

fn trim_num(x: f64) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A mod's own recipe type: its inputs, an arrow (after the machine that makes it, when the guide names one), and its
/// outputs, from the guide's layout (`guide.json` "recipe_layouts") or the JSON's usual keys; returns its height.
#[allow(clippy::too_many_arguments)]
fn draw_mod_recipe(v: &mut View, host: &dyn ClientHost, draw: &mut dyn DrawContext, r: &Recipe, at: [f32; 2], show: bool, millis: u64, layout: Option<&Value>) -> f32 {
    let json = &*r.json;
    let ns = r.kind.split(':').next().unwrap_or("minecraft");
    let keys = |name: &str, default: &[&str]| -> Vec<String> {
        match layout.and_then(|l| l[name].as_array()) {
            Some(a) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
            None => default.iter().map(|s| (*s).to_owned()).collect(),
        }
    };
    let mut inputs = Vec::new();
    // A plural key (`inputs`, `ingredients`, `outputs`) is a list of slots; a singular one is one slot, a list there
    // being an ingredient's alternatives.
    let each = |k: &str, out: &mut Vec<Cell>| {
        let val = at_path(json, k);
        match val.as_array() {
            Some(a) if k.ends_with('s') => a.iter().for_each(|x| cells_of(host, ns, x, out)),
            _ => cells_of(host, ns, val, out),
        }
    };
    for k in keys("inputs", &["cast", "ingredient", "input", "inputs", "ingredients", "fluid", "fluids", "catalyst"]) {
        each(&k, &mut inputs);
    }
    if inputs.is_empty() {
        for i in &r.ingredients {
            inputs.push(Cell::Items(i.order.iter().filter_map(|id| ids(host).get(id).copied()).collect(), 1));
        }
    }
    let mut outputs = Vec::new();
    for k in keys("outputs", &["result", "results", "output", "outputs", "byproducts"]) {
        each(&k, &mut outputs);
    }
    if outputs.is_empty() {
        outputs.extend(r.results.iter().map(|s| Cell::Items(vec![s.item()], s.count())));
    }
    let label = layout.and_then(|l| l["label"].as_str()).map(|k| tr(host, k, k));
    let machine = layout.and_then(|l| l["machine"].as_str()).and_then(|m| ids(host).get(&book::item_id(ns, m)).copied());
    let top = if label.is_some() { LINE + 2.0 } else { 0.0 };
    let cols = 3usize;
    let rows = inputs.len().div_ceil(cols).max(outputs.len().div_ceil(2)).max(1);
    let h = top + rows as f32 * 18.0;
    if show {
        if let Some(l) = &label {
            draw.text(l, at, DIM, false);
        }
        let y0 = at[1] + top;
        let put = |v: &mut View, draw: &mut dyn DrawContext, c: &Cell, p: [f32; 2]| {
            slot(draw, p);
            match c {
                Cell::Items(items, n) => {
                    if let Some(k) = cycle(items, millis) {
                        match ItemStack::new(k, *n).filter(|_| *n > 1) {
                            Some(st) => draw.gui_draw_item_with(&st, [p[0] + 1.0, p[1] + 1.0], None),
                            None => {
                                draw.item(k, [p[0] + 1.0, p[1] + 1.0], 16.0);
                            }
                        }
                        v.targets.push(([p[0], p[1], 18.0, 18.0], Target::Item(k.id(host).unwrap_or_default().to_owned())));
                    }
                }
                Cell::Fluid(f, mb) => {
                    draw.fluid(f, [p[0] + 1.0, p[1] + 1.0], 16.0);
                    v.targets.push(([p[0], p[1], 18.0, 18.0], Target::Tip(fluid_tip(host, f, *mb))));
                }
            }
        };
        for (i, c) in inputs.iter().enumerate() {
            put(v, draw, c, [at[0] + (i % cols) as f32 * 18.0, y0 + (i / cols) as f32 * 18.0]);
        }
        let ax = at[0] + inputs.len().clamp(1, cols) as f32 * 18.0 + 6.0;
        let mid = y0 + (rows as f32 * 18.0 - 18.0) / 2.0;
        if let Some(k) = machine {
            draw.item(k, [ax, mid + 1.0], 16.0);
            v.targets.push(([ax, mid + 1.0, 16.0, 16.0], Target::Item(k.id(host).unwrap_or_default().to_owned())));
        }
        let arrow = ax + if machine.is_some() { 20.0 } else { 0.0 };
        draw.text("->", [arrow, mid + 5.0], TEXT, false);
        let ox = arrow + 18.0;
        for (i, c) in outputs.iter().enumerate() {
            put(v, draw, c, [ox + (i % 2) as f32 * 18.0, y0 + (i / 2) as f32 * 18.0]);
        }
    }
    h + 6.0
}

/// The block entity a scene's `<Block entity=... nbt=...>` asks for, its fields read from the SNBT.
fn scene_entity(host: &dyn Host, s: &md::Scene, pos: [i32; 3], at: u64) -> Option<SceneBlockEntity> {
    let (_, ty, nbt) = s.entities.iter().find(|e| e.0 == pos)?;
    let Some(crate::snbt::Tag::Compound(mut c)) = crate::snbt::parse(nbt) else { return None };
    lerp_fields(&mut c, &s.anim, pos, at);
    // Items placed in the block (a pedestal's, an inscriber's, a casting table's): the structure's `Items` list, each
    // at its `Slot`, so the block entity's Part draws them as in the world.
    let items = scene_items(&c)
        .into_iter()
        .map(|o| o.and_then(|(id, n)| ids(host).get(&id).and_then(|k| ItemStack::new(*k, n))))
        .collect();
    let fields = mod_api::item::containers::ModBlockEntityFields { nbt: compound(&c), items, ..Default::default() };
    Some(SceneBlockEntity::new(Identifier::parse(ty).ok()?, fields))
}

use mod_api::JavaString;

/// The animation's `<At>` steps at tick `at`: each sets (or with air removes) its block, and its block entity.
pub(crate) fn animate(cells: &mut Vec<([i32; 3], String)>, entities: &mut Vec<([i32; 3], String, String)>, anim: &md::Animation, at: u64) {
    for step in &anim.steps {
        let md::Step::Set { pos, ticks, id, entity } = step else { continue };
        if at < ticks.0 || at >= ticks.1 {
            continue;
        }
        if let Some(id) = id {
            cells.retain(|c| c.0 != *pos);
            if id != "minecraft:air" {
                cells.push((*pos, id.clone()));
            }
        }
        if let Some((ty, nbt)) = entity {
            entities.retain(|e| e.0 != *pos);
            entities.push((*pos, ty.clone(), nbt.clone()));
        }
    }
}

/// The animation's `<Lerp>` steps for the block entity at `pos` at tick `at`: each number at its dotted path, between
/// its two values over its ticks (its end value after them; untouched before them).
pub(crate) fn lerp_fields(c: &mut Vec<(String, crate::snbt::Tag)>, anim: &md::Animation, pos: [i32; 3], at: u64) {
    for step in &anim.steps {
        let md::Step::Lerp { pos: p, ticks, field, from, to } = step else { continue };
        if *p != pos || at < ticks.0 {
            continue;
        }
        let f = if ticks.1 == u64::MAX || at >= ticks.1 { 1.0 } else { (at - ticks.0) as f64 / (ticks.1 - ticks.0) as f64 };
        let value = from + (to - from) * f;
        // Whole numbers stay whole (an Int field); a fraction is a Double.
        let value = if from.fract() == 0.0 && to.fract() == 0.0 { value.round() } else { value };
        set_path(c, &field.split('.').collect::<Vec<_>>(), value);
    }
}

fn set_path(c: &mut Vec<(String, crate::snbt::Tag)>, path: &[&str], value: f64) {
    use crate::snbt::Tag as S;
    let Some((first, rest)) = path.split_first() else { return };
    let i = match c.iter().position(|(k, _)| k == first) {
        Some(i) => i,
        None => {
            c.push((first.to_string(), if rest.is_empty() { S::Num(0.0) } else { S::Compound(Vec::new()) }));
            c.len() - 1
        }
    };
    match (&mut c[i].1, rest.is_empty()) {
        (t, true) => *t = S::Num(value),
        (S::Compound(inner), false) => set_path(inner, rest, value),
        _ => {}
    }
}

/// Where each `<MovingItem>` is at tick `at` (with `partial` into the next): (item id, scene point).
pub(crate) fn moving_at(anim: &md::Animation, at: u64, partial: f32) -> Vec<(String, [f32; 3])> {
    anim.moving
        .iter()
        .filter(|m| at >= m.ticks.0 && at < m.ticks.1)
        .map(|m| {
            let span = m.ticks.1.saturating_sub(m.ticks.0).max(1) as f32;
            let f = (((at - m.ticks.0) as f32 + partial) / span).min(1.0);
            (m.item.clone(), std::array::from_fn(|i| m.from[i] + (m.to[i] - m.from[i]) * f))
        })
        .collect()
}

/// A structure block entity's `Items` (`[{Slot: 0b, id: "ae2:silicon", count: 1}]`, `Count` in older saves) as slots:
/// each item at its `Slot` (in list order when there is none), empty slots between, at most 64.
pub(crate) fn scene_items(c: &[(String, crate::snbt::Tag)]) -> Vec<Option<(String, u32)>> {
    use crate::snbt::Tag as S;
    let mut out: Vec<Option<(String, u32)>> = Vec::new();
    let Some((_, S::List(list))) = c.iter().find(|(k, _)| k == "Items") else { return out };
    for (i, it) in list.iter().enumerate() {
        let S::Compound(f) = it else { continue };
        let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let Some(S::Str(id)) = get("id") else { continue };
        let n = match get("count").or_else(|| get("Count")) { Some(S::Num(n)) if *n >= 1.0 => *n as u32, _ => 1 };
        let slot = match get("Slot") { Some(S::Num(n)) if *n >= 0.0 => *n as usize, _ => i };
        if slot >= 64 {
            continue;
        }
        if out.len() <= slot {
            out.resize(slot + 1, None);
        }
        out[slot] = Some((id.clone(), n));
    }
    out
}

fn compound(c: &[(String, crate::snbt::Tag)]) -> Compound {
    let mut out = Compound::new();
    for (k, v) in c {
        out.insert(JavaString::from(k.as_str()), nbt_tag(v));
    }
    out
}

fn nbt_tag(t: &crate::snbt::Tag) -> Tag {
    use crate::snbt::Tag as S;
    match t {
        S::Compound(c) => Tag::Compound(compound(c)),
        S::List(l) => Tag::List(l.iter().map(nbt_tag).collect()),
        S::Str(s) => Tag::String(JavaString::from(s.as_str())),
        S::Num(n) if n.fract() == 0.0 && n.abs() < 2.0e9 => Tag::Int(*n as i32),
        S::Num(n) => Tag::Double(n.to_bits()),
    }
}

fn scene_blocks(guide: &Guide, page: &str, s: &md::Scene) -> Vec<([i32; 3], String)> {
    let mut out = s.blocks.clone();
    for src in &s.structures {
        let path = book::resolve(page, src);
        let found = guide.scenes.get(&path).or_else(|| guide.scenes.get(&path.replace(".snbt", ".json")));
        out.extend(found.cloned().unwrap_or_default());
    }
    out
}

pub(crate) fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], millis: u64) {
    let hover = with(|v| {
        if !v.open {
            return None;
        }
        v.targets.clear();
        v.tips.clear();
        if v.lang.is_empty() {
            v.lang = language(host);
        }
        with_guides(|guides| {
            if v.home && v.searching {
                render_search(v, host, draw, guides, mouse, millis);
                return;
            }
            if v.home {
                render_home(v, host, draw, guides, mouse, millis);
                return;
            }
            let Some(guide) = guides.get(v.guide) else {
                v.open = false;
                return;
            };
            v.ns = guide.ns.clone();
            render(v, host, draw, guides, guide, mouse, millis);
        });
        v.hover.take()
    });
    // No lock held from here: the tooltip may call back into this mod (item_tooltip, `api`).
    match hover {
        Some(Target::Item(id)) => {
            let Some(k) = ids(host).get(&id) else { return };
            let mut lines: Vec<Text> = ItemResource::of(&ItemStack::of(*k))
                .tooltip(host, false, false)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|e| match e {
                    TooltipElement::Text(t, _) => Some(t),
                    _ => None,
                })
                .collect();
            if book::page_of_item(&id).is_some() {
                lines.push(Text::literal(format!("§7{}", tr(host, "guideme.click_to_open", "Click to open its page"))));
            }
            let _ = draw.gui_tooltip(&lines, mouse);
        }
        Some(Target::Tip(t)) => {
            let lines: Vec<Text> = t.lines().map(Text::literal).collect();
            let _ = draw.gui_tooltip(&lines, mouse);
        }
        _ => {}
    }
}

/// Whether the guide is open, without waiting: the lock held means the guide's own draw is asking (a tooltip), so
/// it is open. For hooks the game may call while the guide draws.
pub(crate) fn open_or_busy() -> bool {
    match VIEW.try_lock() {
        Ok(g) => g.as_ref().is_some_and(|v| v.open),
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner().as_ref().is_some_and(|v| v.open),
        Err(std::sync::TryLockError::WouldBlock) => true,
    }
}

fn render(v: &mut View, host: &dyn ClientHost, draw: &mut dyn DrawContext, guides: &[Guide], guide: &Guide, mouse: [f32; 2], millis: u64) {
    let [sw, sh] = draw.size();
    let (w, h) = ((sw - 16.0).min(480.0), (sh - 16.0).min(320.0));
    let (x0, y0) = (((sw - w) / 2.0).floor(), ((sh - h) / 2.0).floor());
    v.rect = [x0, y0, w, h];
    // Twice: one fill over a screen's slots still lets them show through.
    draw.fill([0.0, 0.0, sw, sh], 0xA000_0000);
    draw.fill([x0 - 1.0, y0 - 1.0, w + 2.0, h + 2.0], EDGE);
    draw.fill([x0, y0, w, h], BG);
    draw.fill([x0, y0, w, h], BG);
    // Title bar: the guide's name, then Back, Contents and the cross on the right.
    // guide.json's "title": a translation key, or the name itself (no key-like dots).
    let fallback = if guide.title.contains('.') { format!("{} Guide", guide.ns) } else { guide.title.clone() };
    let title = tr(host, &guide.title, &fallback);
    draw.text(&title, [x0 + 6.0, y0 + 5.0], HEAD, true);
    let close = [x0 + w - 14.0, y0 + 3.0, 11.0, 11.0];
    draw.text("x", [close[0] + 3.0, close[1] + 1.0], if inside(close, mouse) { 0xFFFF_FFFF } else { DIM }, false);
    v.targets.push((close, Target::Close));
    let contents = tr(host, "guideme.contents", "Contents");
    let back = format!("< {}", tr(host, "gui.back", "Back"));
    let cw = draw.text_width(&contents);
    let bw = draw.text_width(&back);
    let cr = [close[0] - cw - 10.0, y0 + 3.0, cw + 4.0, 11.0];
    let fwd = format!("{} >", tr(host, "guideme.forward", "Forward"));
    let fdw = draw.text_width(&fwd);
    let fdr = [cr[0] - fdw - 10.0, y0 + 3.0, fdw + 4.0, 11.0];
    let br = [fdr[0] - bw - 10.0, y0 + 3.0, bw + 4.0, 11.0];
    let home = tr(host, "guideme.home", "Home");
    let hw = draw.text_width(&home);
    let hr = [br[0] - hw - 10.0, y0 + 3.0, hw + 4.0, 11.0];
    let find = tr(host, "guideme.search", "Search");
    let fw = draw.text_width(&find);
    let fr = [hr[0] - fw - 10.0, y0 + 3.0, fw + 4.0, 11.0];
    for (r, t, target, enabled) in [
        (cr, &contents, Target::Contents, true),
        (br, &back, Target::Back, !v.history.is_empty()),
        (fdr, &fwd, Target::Forward, !v.ahead.is_empty()),
        (hr, &home, Target::Home, true),
        (fr, &find, Target::Search, true),
    ] {
        let col = if !enabled { 0xFF50_5060 } else if inside(r, mouse) { 0xFFFF_FFFF } else { DIM };
        draw.text(t, [r[0] + 2.0, r[1] + 1.0], col, false);
        if enabled {
            v.targets.push((r, target));
        }
    }
    draw.fill([x0, y0 + 16.0, w, 1.0], EDGE);
    // Navigation: the page tree, current page highlighted, scrolled on its own.
    let nav = [x0, y0 + 17.0, NAV_W, h - 17.0];
    v.nav = nav;
    draw.fill(nav, NAV_BG);
    draw.fill([x0 + NAV_W, y0 + 17.0, 1.0, h - 17.0], EDGE);
    let mut rows: Vec<(usize, String)> = Vec::new();
    fn walk(g: &Guide, parent: Option<&str>, depth: usize, rows: &mut Vec<(usize, String)>) {
        for c in g.children(parent) {
            rows.push((depth, c.clone()));
            if depth < 6 {
                walk(g, Some(c), depth + 1, rows);
            }
        }
    }
    walk(guide, None, 0, &mut rows);
    // The panel's own target first: the rows drawn over it are found before it.
    v.targets.push((nav, Target::Nav));
    let mut y = nav[1] + 4.0 - v.nav_scroll;
    // The tree is cut to its panel (GuideME's scissor), so a row scrolled half out shows its half.
    let nav_first = v.targets.len();
    let mut tree = |draw: &mut dyn DrawContext| {
    for (depth, path) in &rows {
        let Some(p) = guide.page(path, &v.lang) else { continue };
        if !p.requires.iter().all(|i| ids(host).contains_key(i.as_str())) {
            continue;
        }
        let r = [nav[0] + 2.0, y, NAV_W - 4.0, 12.0];
        if y + 12.0 > nav[1] && y < nav[1] + nav[3] {
            if *path == v.page {
                draw.fill(r, 0x6050_70C0);
            } else if inside(r, mouse) {
                draw.fill(r, 0x3080_80A0);
            }
            let ix = r[0] + 2.0 + *depth as f32 * 6.0;
            let mut tx = ix;
            if let Some(icon) = p.nav.icon.as_ref().and_then(|i| ids(host).get(&book::item_id(&guide.ns, i))) {
                draw.item(*icon, [ix, y + 1.5], 9.0);
                tx += 11.0;
            }
            let mut label = p.nav.title.clone();
            while draw.text_width(&label) > r[0] + r[2] - tx && label.chars().count() > 3 {
                label.pop();
            }
            draw.text(&label, [tx, y + 2.0], if *path == v.page { 0xFFFF_FFFF } else { TEXT }, false);
            v.targets.push((r, Target::Page(v.guide, path.clone())));
        }
        y += 12.0;
    }
    };
    // `with_scissor` calls back only when it clips; refused, the tree is drawn uncut.
    if draw.with_scissor(nav, &mut tree).is_err() {
        tree(draw);
    }
    cut_targets(v, nav_first, nav);
    v.nav_height = y + v.nav_scroll - nav[1];
    // The page.
    let content = [x0 + NAV_W + 8.0, y0 + 20.0, w - NAV_W - 16.0, h - 24.0];
    v.content = content;
    let clip = [content[1], content[1] + content[3]];
    let Some(page) = guide.page(&v.page, &v.lang).cloned() else {
        draw.text(&format!("{}?", v.page), [content[0], content[1]], TEXT, false);
        return;
    };
    let body = if_mods(host, &page.body);
    let blocks = linked_blocks(host, guides, (v.guide, &v.page, &v.lang), || md::blocks(&body, &guide.ns));
    let (left, width) = (content[0], content[2]);
    let mut y = content[1] - v.scroll;
    let mut scene_n = 0;
    // The page is cut to its panel (GuideME's scroll area scissor): what is partly on it shows its part, and the
    // places that take clicks are cut to match.
    let page_first = v.targets.len();
    let mut body = |draw: &mut dyn DrawContext| {
    // A commands page says who may run it: "Everyone", or the operator level the server checks (the menu only lists
    // what the player's level allows).
    if guide.commands {
        let who = match page.level {
            0 => tr(host, "guideme.commands.everyone", "Everyone can run this"),
            n => tr(host, "guideme.commands.level", "Operator level %s").replacen("%s", &n.to_string(), 1),
        };
        if y + LINE > clip[0] && y < clip[1] {
            let tw = draw.text_width(&who);
            draw.text(&who, [left + width - tw, y], DIM, false);
        }
        y += LINE + 2.0;
    }
    for b in &blocks {
        match b {
            Block::Heading(level, spans) => {
                y += if *level <= 1 { 2.0 } else { 4.0 };
                let spans: Vec<Span> = spans.iter().map(|s| Span { bold: true, ..s.clone() }).collect();
                y += flow(v, host, draw, &spans, [left, y], width, HEAD, clip) + 3.0;
                if *level <= 2 && y - 1.0 > clip[0] && y - 2.0 < clip[1] {
                    draw.fill([left, y - 2.0, width, 1.0], 0x60FF_E080);
                }
                y += 2.0;
            }
            Block::Para(spans) => y += flow(v, host, draw, spans, [left, y], width, TEXT, clip) + 4.0,
            Block::Quote(spans) => {
                let top = y;
                y += flow(v, host, draw, spans, [left + 8.0, y], width - 8.0, DIM, clip);
                if y > clip[0] && top - 1.0 < clip[1] {
                    draw.fill([left + 2.0, top - 1.0, 2.0, y - top], DIM);
                }
                y += 4.0;
            }
            Block::Item(depth, n, spans) => {
                let indent = 10.0 + *depth as f32 * 10.0;
                let mark = n.map(|n| format!("{n}.")).unwrap_or_else(|| "•".to_owned());
                if y + LINE > clip[0] && y < clip[1] {
                    draw.text(&mark, [left + indent - 9.0, y], DIM, false);
                }
                y += flow(v, host, draw, spans, [left + indent, y], width - indent, TEXT, clip) + 1.0;
            }
            Block::Code(code) => {
                for line in code.lines() {
                    if y + LINE > clip[0] && y < clip[1] {
                        draw.fill([left, y - 1.0, width, LINE], 0x40000000);
                        draw.text(line, [left + 2.0, y], 0xFFB0_E0B0, false);
                    }
                    y += LINE;
                }
                y += 4.0;
            }
            Block::Rule => {
                if y >= clip[0] && y < clip[1] {
                    draw.fill([left, y + 3.0, width, 1.0], EDGE);
                }
                y += 8.0;
            }
            Block::Table(rows) => {
                let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                // Each column as wide as its widest cell on one line (a header bold), then fitted to the page.
                let mut natural = vec![0.0f32; cols];
                for (ri, row) in rows.iter().enumerate() {
                    for (ci, cell) in row.iter().enumerate() {
                        natural[ci] = natural[ci].max(cell_width(host, draw, cell, ri == 0) + 4.0);
                    }
                }
                let widths = column_widths(&natural, width);
                let mut starts = Vec::with_capacity(cols);
                let mut at = left;
                for w in &widths {
                    starts.push(at);
                    at += w;
                }
                for (ri, row) in rows.iter().enumerate() {
                    let mut tallest: f32 = LINE;
                    for (ci, cell) in row.iter().enumerate() {
                        let spans: Vec<Span> = cell.iter().map(|s| Span { bold: s.bold || ri == 0, ..s.clone() }).collect();
                        tallest = tallest.max(flow(v, host, draw, &spans, [starts[ci] + 2.0, y], widths[ci] - 4.0, TEXT, clip));
                    }
                    y += tallest + 2.0;
                    if y > clip[0] && y < clip[1] {
                        draw.fill([left, y - 1.0, width, 1.0], 0x30FF_FFFF);
                    }
                }
                y += 4.0;
            }
            Block::Items(items) => {
                let mut x = left;
                let mut tallest: f32 = 0.0;
                for (id, scale) in items {
                    let size = (16.0 * scale.clamp(1.0, 4.0)).min(64.0);
                    if x + size > left + width && x > left {
                        x = left;
                        y += tallest + 4.0;
                        tallest = 0.0;
                    }
                    if y + size > clip[0] && y < clip[1]
                        && let Some(k) = ids(host).get(id)
                    {
                        draw.item(*k, [x, y], size);
                        v.targets.push(([x, y, size, size], Target::Item(id.clone())));
                    }
                    x += size + 6.0;
                    tallest = tallest.max(size);
                }
                y += tallest + 6.0;
            }
            Block::RecipeFor(id) | Block::Recipe(id) => {
                let (item, recipe) = if matches!(b, Block::RecipeFor(_)) { (Some(id.as_str()), None) } else { (None, Some(id.as_str())) };
                if let Some(r) = find_recipe(host, guide, item, recipe) {
                    let layout = guide.layouts.get(&r.kind);
                    let hh = draw_recipe(v, host, draw, &r, [left, y], false, millis, layout);
                    let show = y + hh > clip[0] && y < clip[1];
                    draw_recipe(v, host, draw, &r, [left, y], show, millis, layout);
                    y += hh;
                }
            }
            Block::Scene(s) => {
                let mut cells = scene_blocks(guide, &v.page, s);
                let mut s = s.clone();
                for src in &s.structures.clone() {
                    let path = book::resolve(&v.page, src);
                    let found = guide.scene_entities.get(&path).or_else(|| guide.scene_entities.get(&path.replace(".snbt", ".json")));
                    s.entities.extend(found.cloned().unwrap_or_default());
                }
                let at = s.anim.at(millis / 50);
                animate(&mut cells, &mut s.entities, &s.anim, at);
                let s = &s;
                let idx = scene_n;
                scene_n += 1;
                if cells.is_empty() {
                    continue;
                }
                let (lo, hi) = cells.iter().fold(([i32::MAX; 3], [i32::MIN; 3]), |(lo, hi), (p, _)| {
                    (std::array::from_fn(|i| lo[i].min(p[i])), std::array::from_fn(|i| hi[i].max(p[i] + 1)))
                });
                let extent = (0..3).map(|i| (hi[i] - lo[i]) as f32).fold(1.0, f32::max);
                // As in Java the box grows with the scene's size times its `zoom` (default 1; about 17 GUI pixels a
                // block at zoom 1 in the isometric view), never under the usual box, and never past the page's width
                // or 80% of its visible height, so the whole scene shows centred without scrolling.
                let want = ((width * 0.8).min(150.0).max(80.0)).max(extent * 1.45 * 12.0 * s.zoom.clamp(0.25, 8.0));
                let size = want.min(width).min((clip[1] - clip[0]) * 0.8).max(80.0);
                let rect = [left + (width - size) / 2.0, y, size, size];
                // Drawn while any of it is on the page, cut to the page's area, so it slides in and out with the scroll.
                if y + size > clip[0] && y < clip[1] {
                    let (yaw, pitch, zoom) = *v.scenes.entry(idx).or_insert((s.yaw, s.pitch, 1.0));
                    let pan = v.pans.get(&idx).copied().unwrap_or([0.0; 3]);
                    let center: [f32; 3] = std::array::from_fn(|i| (lo[i] + hi[i]) as f32 / 2.0 - pan[i]);
                    let blocks: Vec<SceneBlock> = cells
                        .iter()
                        // A state whose properties this port's block lacks (AE2's formed rings): the block's default state.
                        .filter_map(|(p, id)| {
                            host.block_state_id(id)
                                .or_else(|| host.block_state_id(id.split('[').next().unwrap_or(id)))
                                .map(|st| SceneBlock::new(*p, st, scene_entity(host, s, *p, at)))
                        })
                        .collect();
                    // A living scene: the blocks' animate ticks (flames, smoke, drips) and the mods' particles run on
                    // the scene's own clock, 20 ticks a second, kept per scene on the page.
                    // Living entities standing in it (at most the API's 16).
                    let mobs: Vec<mod_api::SceneEntity> = s
                        .mobs
                        .iter()
                        .take(mod_api::SCENE_MAX_ENTITIES)
                        .map(|(id, pos, yaw, data)| {
                            let data = match crate::snbt::parse(data) {
                                Some(crate::snbt::Tag::Compound(c)) => compound(&c),
                                _ => Compound::new(),
                            };
                            mod_api::SceneEntity::new(mod_api::GuiEntity::with_data(id.clone(), data), *pos).turned(*yaw, *yaw, 0.0)
                        })
                        .collect();
                    let scene = mod_api::Scene::new(blocks)
                        .with_entities(mobs)
                        .with_clock(mod_api::SceneClock::new(idx as u32, millis / 50, (millis % 50) as f32 / 50.0));
                    // An isometric view spans about 1.4 blocks per block of the scene's longest side.
                    let scale = size / extent / 1.45 * zoom;
                    v.scene_scale.insert(idx, scale);
                    // The whole box: the page's clip cuts what is scrolled off (the scene keeps its depth).
                    draw.fill(rect, 0x3000_0000);
                    // The scene's box is its corners (x0, y0, x1, y1), not a size.
                    let _ = draw.draw_scene([rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]], &scene, SceneView::new(center, yaw, pitch, scale));
                    if scene.blocks.is_empty() {
                        draw.text("?", [rect[0] + 2.0, rect[1] + 2.0], DIM, false);
                    }
                    let sv = SceneView::new(center, yaw, pitch, scale);
                    annotations(draw, &mut v.tips, rect, &s.annotations, sv);
                    let flying = moving_at(&s.anim, at, (millis % 50) as f32 / 50.0);
                    if !flying.is_empty() {
                        let size = (scale * 0.5).clamp(6.0, 16.0);
                        let mut paint = |d: &mut dyn DrawContext| {
                            for (item, p) in &flying {
                                if let Some(k) = ids(host).get(item) {
                                    let [x, y] = scene_point(rect, sv, *p);
                                    d.item(*k, [x - size / 2.0, y - size / 2.0], size);
                                }
                            }
                        };
                        if draw.with_scissor(rect, &mut paint).is_err() {
                            paint(draw);
                        }
                    }
                    v.targets.push((rect, Target::Scene(idx)));
                    // GuideME's corner buttons: zoom in, zoom out, back to the first view.
                    for (k, (label, t)) in [("+", Target::SceneZoom(idx, true)), ("-", Target::SceneZoom(idx, false)), ("⟲", Target::SceneReset(idx))].into_iter().enumerate() {
                        let b = [rect[0] + rect[2] - 12.0, rect[1] + 2.0 + k as f32 * 12.0, 10.0, 10.0];
                        let over = inside(b, mouse);
                        draw.fill(b, if over { 0xC040_4860 } else { 0x8020_2430 });
                        let lw = draw.text_width(label);
                        draw.text(label, [b[0] + (b[2] - lw) / 2.0, b[1] + 1.0], if over { 0xFFFF_FFFF } else { DIM }, false);
                        v.targets.push((b, t));
                    }
                    // The block under the pointer: outlined, named by its tooltip, and a click opens its page.
                    if v.dragging.is_none()
                        && inside(rect, mouse)
                        && !inside([rect[0] + rect[2] - 12.0, rect[1] + 2.0, 10.0, 34.0], mouse)
                        && let Some((p, id)) = scene_pick(rect, sv, &cells, mouse)
                    {
                        let lo = [p[0] as f32, p[1] as f32, p[2] as f32];
                        let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
                        // One GUI pixel wide at any zoom, and cut to the scene's box.
                        let outline = md::Annotation { shape: md::Shape::Box(lo, hi), color: 0xFFFF_FFFF, thickness: 1.0 / sv.scale.max(0.01), text: String::new() };
                        let mut none = Vec::new();
                        let mut paint = |d: &mut dyn DrawContext| annotations(d, &mut none, rect, std::slice::from_ref(&outline), sv);
                        if draw.with_scissor(rect, &mut paint).is_err() {
                            paint(draw);
                        }
                        let item = id.split('[').next().unwrap_or(&id).to_owned();
                        v.targets.push(([mouse[0], mouse[1], 1.0, 1.0], Target::Item(item)));
                    }
                }
                // How to move it, right under the box.
                let hint = tr(host, "guideme.scene_hint", "Drag to turn, scroll to zoom");
                let hw = draw.text_width(&hint);
                if y + size + LINE > clip[0] && y + size < clip[1] {
                    draw.text(&hint, [left + (width - hw) / 2.0, y + size + 2.0], DIM, false);
                }
                y += size + LINE + 6.0;
            }
            Block::SubPages(_) | Block::CategoryIndex(_) => {
                // The pages under this one, or in a category, as links with their icons.
                let list: Vec<String> = match b {
                    Block::CategoryIndex(cat) => {
                        let mut l: Vec<(String, String)> = guide
                            .pages
                            .iter()
                            .filter(|(_, p)| p.categories.iter().any(|c| c == cat))
                            .map(|(k, p)| (p.nav.title.clone(), k.clone()))
                            .collect();
                        l.sort();
                        l.into_iter().map(|(_, k)| k).collect()
                    }
                    _ => guide.children(Some(&v.page)).into_iter().cloned().collect(),
                };
                for path in list {
                    let Some(p) = guide.page(&path, &v.lang) else { continue };
                    if y + LINE > clip[0] && y < clip[1] {
                        if let Some(icon) = p.nav.icon.as_ref().and_then(|i| ids(host).get(&book::item_id(&guide.ns, i))) {
                            draw.item(*icon, [left + 4.0, y - 1.0], 9.0);
                        }
                        draw.text(&p.nav.title, [left + 16.0, y], LINK, false);
                        let tw = draw.text_width(&p.nav.title);
                        v.targets.push(([left, y - 1.0, tw + 16.0, LINE], Target::Page(v.guide, path.clone())));
                    }
                    y += LINE + 1.0;
                }
                y += 4.0;
            }
            Block::Image(alt, src) => {
                // The PNG where the guide has it (see `image`); its alt text when the guide has no such picture.
                if let Some((pic, size)) = image(host, &guide.ns, &v.page, src) {
                    let scale = (width / size[0] as f32).min(1.0);
                    let (w, h) = (size[0] as f32 * scale, size[1] as f32 * scale);
                    if y + h > clip[0] && y < clip[1] {
                        let dst = [left + (width - w) / 2.0, y, w, h];
                        match pic {
                            Pic::Texture(id) => {
                                let tex = [size[0] as i32, size[1] as i32];
                                let _ = draw.draw_gui(&mut |c| c.texture(&id, dst, GuiBlitRegion::new([0.0, 0.0], tex, tex), 0xFFFF_FFFF));
                            }
                            Pic::Sprite(name) => {
                                let _ = draw.sprite(&name, [0.0, 0.0, size[0] as f32, size[1] as f32], dst, None);
                            }
                        }
                    }
                    y += h + 6.0;
                } else {
                    if y + LINE > clip[0] && y < clip[1] {
                        draw.text(&format!("[{alt}]"), [left, y], DIM, false);
                    }
                    y += LINE + 4.0;
                }
            }
        }
    }
    };
    if draw.with_scissor(content, &mut body).is_err() {
        body(draw);
    }
    cut_targets(v, page_first, content);
    v.page_height = y + v.scroll - content[1];
    // A scroll bar when the page is longer than the panel.
    if v.page_height > content[3] {
        let track = [x0 + w - 4.0, content[1], 2.0, content[3]];
        draw.fill(track, 0x40FF_FFFF);
        let thumb = (content[3] * content[3] / v.page_height).max(10.0);
        let at = content[1] + (content[3] - thumb) * (v.scroll / (v.page_height - content[3]).max(1.0));
        draw.fill([track[0], at, 2.0, thumb], 0xC0FF_FFFF);
    }
    // The tooltip under the pointer is drawn by `draw` once the guide's locks are released: an item's tooltip runs
    // every mod's tooltip hook (this one's too), which would wait forever for the locks this frame holds.
    v.hover = v.target_at(mouse);
    // Over a scene, an annotation's text (the last drawn on top wins); the scene still takes the drag and the wheel.
    if matches!(v.hover, Some(Target::Scene(_)))
        && let Some(t) = v.tips.iter().rev().find(|t| t.hit(mouse))
    {
        v.hover = Some(Target::Tip(t.text.clone()));
    }
}

/// An annotation with text, as drawn this frame: its GUI points (a line's two ends, a box's corners, a diamond's
/// centre) for the pointer test.
pub(crate) struct Tip {
    pts: Vec<[f32; 2]>,
    line: bool,
    pad: f32,
    text: String,
}

impl Tip {
    fn hit(&self, at: [f32; 2]) -> bool {
        if self.line {
            let (a, b) = (self.pts[0], self.pts[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-6);
            let t = (((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0);
            let q = [a[0] + d[0] * t - at[0], a[1] + d[1] * t - at[1]];
            return q[0] * q[0] + q[1] * q[1] <= self.pad * self.pad;
        }
        let (lo, hi) = self.pts.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), p| {
            ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
        });
        at[0] >= lo[0] - self.pad && at[0] <= hi[0] + self.pad && at[1] >= lo[1] - self.pad && at[1] <= hi[1] + self.pad
    }
}

/// Where scene point `p` lands in the GUI box `rect` (x, y, w, h) seen as `view` says. The API draws the scene but
/// hands back no matrix, so this is `SceneView`'s documented transform: the view's centre at the box's middle,
/// `scale` GUI pixels a block, unturned seen from the north, `yaw` turning it counterclockwise seen from above and
/// `pitch` tilting its top towards the viewer (Sunrise's `scene_matrix`: middle * scale(-s) * rotX(-pitch) *
/// rotY(yaw) * (p - centre), GUI y down).
pub(crate) fn scene_point(rect: [f32; 4], view: SceneView, p: [f32; 3]) -> [f32; 2] {
    let v = [p[0] - view.center[0], p[1] - view.center[1], p[2] - view.center[2]];
    let (sy, cy) = view.yaw.to_radians().sin_cos();
    let x1 = v[0] * cy + v[2] * sy;
    let z1 = -v[0] * sy + v[2] * cy;
    let (sp, cp) = (-view.pitch).to_radians().sin_cos();
    let y2 = v[1] * cp - z1 * sp;
    [rect[0] + rect[2] / 2.0 - view.scale * x1, rect[1] + rect[3] / 2.0 - view.scale * y2]
}

/// The scene's annotations (GuideME's `BoxAnnotation`, `LineAnnotation`, `DiamondAnnotation`) over it, cut to its
/// box. Drawn on top of the blocks (GuideME's `alwaysOnTop`): the scene's depth isn't handed back to test against.
fn annotations(draw: &mut dyn DrawContext, tips: &mut Vec<Tip>, rect: [f32; 4], list: &[md::Annotation], view: SceneView) {
    if list.is_empty() {
        return;
    }
    let at = |p: [f32; 3]| scene_point(rect, view, p);
    // (from, to, width, argb) lines and (centre, argb) diamonds in GUI pixels.
    let mut lines: Vec<([f32; 2], [f32; 2], f32, u32)> = Vec::new();
    let mut diamonds: Vec<([f32; 2], u32)> = Vec::new();
    for a in list {
        let width = (a.thickness * view.scale).max(1.0);
        let pts: Vec<[f32; 2]> = match &a.shape {
            md::Shape::Line(f, t) => {
                let (f, t) = (at(*f), at(*t));
                lines.push((f, t, width, a.color));
                vec![f, t]
            }
            md::Shape::Box(lo, hi) => {
                let c: Vec<[f32; 2]> = (0..8)
                    .map(|i| at([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]))
                    .collect();
                // The 12 edges: corners differing in one axis bit.
                for i in 0..8usize {
                    for bit in [1, 2, 4] {
                        if i & bit == 0 {
                            lines.push((c[i], c[i | bit], width, a.color));
                        }
                    }
                }
                c
            }
            md::Shape::Diamond(p) => {
                let p = at(*p);
                diamonds.push((p, a.color));
                vec![p]
            }
        };
        if !a.text.is_empty() {
            let line = matches!(a.shape, md::Shape::Line(..));
            let pad = if line { (width / 2.0).max(3.0) } else if pts.len() == 1 { 5.0 } else { 1.0 };
            tips.push(Tip { pts, line, pad, text: a.text.clone() });
        }
    }
    let _ = draw.draw_gui(&mut |c| {
        c.scope(&[], Some(rect), &mut |c| {
            for (f, t, w, argb) in &lines {
                let d = [t[0] - f[0], t[1] - f[1]];
                let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
                if len < 0.01 {
                    continue;
                }
                // A line is a fill along x, turned to the segment (positive turns clockwise, GUI y down).
                c.scope(&[hud_layout::PoseOp::Translate(f[0], f[1]), hud_layout::PoseOp::Rotate(d[1].atan2(d[0]))], None, &mut |c| {
                    c.fill([-w / 2.0, -w / 2.0, len + w, *w], *argb)
                })?;
            }
            for (p, argb) in &diamonds {
                c.scope(&[hud_layout::PoseOp::Translate(p[0], p[1]), hud_layout::PoseOp::Rotate(std::f32::consts::FRAC_PI_4)], None, &mut |c| {
                    c.fill([-4.5, -4.5, 9.0, 9.0], 0xFF00_0000)?;
                    c.fill([-3.5, -3.5, 7.0, 7.0], *argb)
                })?;
            }
            Ok(())
        })
    });
}

/// Where a page picture is drawn from.
enum Pic {
    /// The PNG itself, any resource (`GuiCanvas::texture`).
    Texture(Identifier),
    /// A GUI atlas sprite.
    Sprite(String),
}

/// A page picture and its size. `src` is read as GuideME reads it (relative to the page, `/` from the guide's root,
/// `ns:path` from that namespace's guide root). The PNG in `assets/<ns>/ae2guide/` is drawn straight from there, its
/// size read from its header when the guides were loaded; else the GUI atlas's `<ns>:gui/ae2guide/<path>` or
/// `<ns>:gui/guide/<path>` (the copy under `textures/gui/` that our upstream tools and older guides ship).
fn image(host: &dyn ClientHost, guide_ns: &str, page: &str, src: &str) -> Option<(Pic, [u32; 2])> {
    if src.is_empty() || src.contains("://") {
        return None;
    }
    let (ns, path) = match src.split_once(':') {
        Some((n, p)) => (n.to_owned(), p.trim_start_matches('/').to_owned()),
        None => (guide_ns.to_owned(), book::resolve(page, src)),
    };
    if let Some(size) = book::image_size(&ns, &path)
        && let Ok(id) = Identifier::from_parts(&ns, &format!("ae2guide/{path}"))
    {
        return Some((Pic::Texture(id), size));
    }
    let path = path.strip_suffix(".png").unwrap_or(&path).to_owned();
    for dir in ["gui/ae2guide/", "gui/guide/"] {
        let Ok(id) = Identifier::from_parts(&ns, &format!("{dir}{path}")) else { continue };
        if let Some(r) = host.gui_sprite(&id)
            && r.size[0] > 0
        {
            return Some((Pic::Sprite(format!("{ns}:{dir}{path}")), r.size));
        }
    }
    None
}

/// A click: true when the guide took it (every click while it is open).
pub(crate) fn click(at: [f32; 2], button: i32) -> bool {
    with(|v| {
        if !v.open {
            return false;
        }
        match v.target_at(at) {
            Some(Target::Close) => v.close(),
            Some(Target::Home) => v.go_home(),
            Some(Target::Search) => {
                if !(v.home && v.searching) {
                    v.history.push(v.here());
                    v.ahead.clear();
                }
                v.home = true;
                v.searching = true;
                v.sel = 0;
                v.home_scroll = 0.0;
            }
            Some(Target::Tile(g)) => open_tile(v, g),
            Some(Target::Command(c)) => {
                v.close();
                v.command = Some(c);
            }
            Some(Target::Back) => v.back(),
            Some(Target::Forward) => v.forward(),
            Some(Target::Contents) => {
                let start = with_guides(|g| g.get(v.guide).map(|g| g.start.clone()));
                if let Some(s) = start {
                    let g = v.guide;
                    v.go(g, s);
                }
            }
            Some(Target::Page(g, p)) => {
                if p != v.page || g != v.guide {
                    v.go(g, p);
                }
            }
            Some(Target::Item(id)) => {
                if let Some((g, p)) = book::page_of_item(&id)
                    && (p != v.page || g != v.guide)
                {
                    v.go(g, p);
                }
            }
            Some(Target::Scene(i)) => {
                if button == 0 || button == 1 {
                    v.dragging = Some(i);
                    v.panning = button == 1;
                }
            }
            Some(Target::SceneZoom(i, zoom_in)) => {
                if let Some(s) = v.scenes.get_mut(&i) {
                    s.2 = (s.2 * if zoom_in { 1.25 } else { 1.0 / 1.25 }).clamp(0.3, 5.0);
                }
            }
            Some(Target::SceneReset(i)) => {
                v.scenes.remove(&i);
                v.pans.remove(&i);
            }
            Some(Target::Tip(_)) => {}
            Some(Target::Nav) | None => {
                if !inside(v.rect, at) && !v.own_screen {
                    v.close();
                }
            }
        }
        true
    })
}

pub(crate) fn drag(delta: [f32; 2]) -> bool {
    with(|v| {
        let Some(i) = v.dragging else { return v.open };
        if v.panning {
            // Move the scene with the pointer: the screen's right and down as directions in the scene (see `scene_point`).
            let (Some(&(yaw, pitch, _)), Some(&scale)) = (v.scenes.get(&i), v.scene_scale.get(&i)) else { return true };
            let (sy, cy) = yaw.to_radians().sin_cos();
            let (sp, cp) = (-pitch).to_radians().sin_cos();
            let right = [-cy, 0.0, -sy];
            let down = [-sy * sp, -cp, cy * sp];
            let p = v.pans.entry(i).or_insert([0.0; 3]);
            for k in 0..3 {
                p[k] += (right[k] * delta[0] + down[k] * delta[1]) / scale.max(0.01);
            }
            return true;
        }
        if let Some(s) = v.scenes.get_mut(&i) {
            s.0 += delta[0] * 1.5;
            s.1 = (s.1 + delta[1] * 1.5).clamp(-89.0, 89.0);
        }
        true
    })
}

pub(crate) fn release() -> bool {
    with(|v| {
        v.dragging = None;
        v.open
    })
}

pub(crate) fn scroll(at: [f32; 2], dy: f32) -> bool {
    with(|v| {
        if !v.open {
            return false;
        }
        match v.target_at(at) {
            Some(Target::Scene(i)) => {
                if let Some(s) = v.scenes.get_mut(&i) {
                    s.2 = (s.2 * if dy > 0.0 { 1.15 } else { 1.0 / 1.15 }).clamp(0.3, 5.0);
                }
            }
            _ if v.home => {
                v.home_scroll = (v.home_scroll - dy * 24.0).clamp(0.0, (v.home_height - v.home_area[3]).max(0.0));
            }
            _ if inside(v.nav, at) => {
                v.nav_scroll = (v.nav_scroll - dy * 24.0).clamp(0.0, (v.nav_height - v.nav[3]).max(0.0));
            }
            _ => {
                v.scroll = (v.scroll - dy * 24.0).clamp(0.0, (v.page_height - v.content[3]).max(0.0));
            }
        }
        true
    })
}

/// Opens a gallery tile's guide at its start page.
pub(crate) fn open_tile(v: &mut View, g: usize) {
    if let Some(start) = with_guides(|gs| gs.get(g).map(|x| x.start.clone())) {
        v.go(g, start);
    }
}

/// The home's tiles: every guide (not the commands books), named and pictured by the package that installs it.
fn home_entries(host: &dyn ClientHost, guides: &[Guide]) -> Vec<crate::home::Entry> {
    let packages = crate::home::PACKAGES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut out: Vec<crate::home::Entry> = guides
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.commands && !g.pages.is_empty())
        .map(|(gi, g)| {
            let pkg = packages
                .iter()
                .find(|p| p.id == g.ns)
                .or_else(|| packages.iter().find(|p| p.namespaces.iter().any(|n| *n == g.ns)));
            let fallback = if g.title.contains('.') { g.ns.clone() } else { g.title.clone() };
            let name = pkg.map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| tr(host, &g.title, &fallback));
            crate::home::Entry {
                guide: gi,
                ns: g.ns.clone(),
                id: pkg.map(|p| p.id.clone()).unwrap_or_else(|| g.ns.clone()),
                name,
                icon: pkg.and_then(|p| p.icon.as_deref()).and_then(crate::home::icon_resource).or_else(|| Some(format!("{}:icon.png", g.ns))),
                item: g
                    .pages
                    .get(&g.start)
                    .and_then(|p| p.nav.icon.as_ref())
                    .or_else(|| {
                        let mut keys: Vec<&String> = g.pages.keys().collect();
                        keys.sort();
                        keys.iter().find_map(|k| g.pages[*k].nav.icon.as_ref().or(g.pages[*k].items.first()))
                    })
                    .map(|i| book::item_id(&g.ns, i)),
            }
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

const TILE: [f32; 2] = [76.0, 70.0];
const GAP: f32 = 6.0;

/// Icons the game refused (no such resource): drawn as the fallback from then on, without asking every frame.
static NO_ICON: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A tile's picture in `r` (square): the package icon, else its guide's item, else its initial on a colour of its own.
fn tile_icon(host: &dyn ClientHost, draw: &mut dyn DrawContext, e: &crate::home::Entry, r: [f32; 4]) {
    if let Some(icon) = &e.icon
        && !NO_ICON.lock().unwrap_or_else(|x| x.into_inner()).contains(icon)
        && let Ok(id) = Identifier::parse(icon)
    {
        // Refused (`UnknownTexture`) when the package's icon is not a resource the game has.
        let ok = draw.draw_gui(&mut |c| c.texture(&id, r, GuiBlitRegion::new([0.0, 0.0], [1, 1], [1, 1]), 0xFFFF_FFFF)).is_ok();
        if ok {
            return;
        }
        NO_ICON.lock().unwrap_or_else(|x| x.into_inner()).push(icon.clone());
    }
    if let Some(k) = e.item.as_ref().and_then(|i| ids(host).get(i)) {
        draw.item(*k, [r[0], r[1]], r[2]);
        return;
    }
    let hue = e.ns.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let col = 0xFF00_0000 | ((0x40 + (hue & 0x7F)) << 16) | ((0x40 + ((hue >> 8) & 0x7F)) << 8) | (0x40 + ((hue >> 16) & 0x7F));
    draw.fill(r, col);
    let letter: String = e.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    let lw = draw.text_width(&letter);
    draw.text(&letter, [r[0] + (r[2] - lw) / 2.0, r[1] + (r[3] - 8.0) / 2.0], 0xFFFF_FFFF, true);
}

/// `text` broken into lines of `width` at spaces.
fn wrap(draw: &mut dyn DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if draw.text_width(&format!("{l} {word}")) <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// `text` cut with an ellipsis to fit `width`.
fn fit(draw: &mut dyn DrawContext, text: &str, width: f32) -> String {
    if draw.text_width(text) <= width {
        return text.to_owned();
    }
    let mut s: String = text.to_owned();
    while !s.is_empty() && draw.text_width(&format!("{s}…")) > width {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

/// The home: a search field and a gallery of every mod with a guide.
fn render_home(v: &mut View, host: &dyn ClientHost, draw: &mut dyn DrawContext, guides: &[Guide], mouse: [f32; 2], millis: u64) {
    let [sw, sh] = draw.size();
    let (w, h) = ((sw - 16.0).min(480.0), (sh - 16.0).min(320.0));
    let (x0, y0) = (((sw - w) / 2.0).floor(), ((sh - h) / 2.0).floor());
    v.rect = [x0, y0, w, h];
    draw.fill([0.0, 0.0, sw, sh], 0xA000_0000);
    draw.fill([x0 - 1.0, y0 - 1.0, w + 2.0, h + 2.0], EDGE);
    draw.fill([x0, y0, w, h], BG);
    draw.fill([x0, y0, w, h], BG);
    draw.text(&tr(host, "guideme.home.title", "Guides"), [x0 + 6.0, y0 + 5.0], HEAD, true);
    let close = [x0 + w - 14.0, y0 + 3.0, 11.0, 11.0];
    draw.text("x", [close[0] + 3.0, close[1] + 1.0], if inside(close, mouse) { 0xFFFF_FFFF } else { DIM }, false);
    v.targets.push((close, Target::Close));
    draw.fill([x0, y0 + 16.0, w, 1.0], EDGE);
    // The search field: always focused while the home shows; typing goes here.
    let field = [x0 + 8.0, y0 + 22.0, w - 16.0, 14.0];
    draw.fill([field[0] - 1.0, field[1] - 1.0, field[2] + 2.0, field[3] + 2.0], 0xFF80_88A8);
    draw.fill(field, 0xFF10_1118);
    let tx = field[0] + 4.0;
    let room = field[2] - 12.0;
    if v.query.is_empty() {
        draw.text(&tr(host, "guideme.home.search", "Search mods by name..."), [tx, field[1] + 3.0], 0xFF60_6070, false);
    }
    // The end of a long query shows, the caret after it.
    let mut shown = v.query.clone();
    while !shown.is_empty() && draw.text_width(&shown) > room {
        shown.remove(0);
    }
    draw.text(&shown, [tx, field[1] + 3.0], TEXT, false);
    if millis / 500 % 2 == 0 {
        let cx = tx + draw.text_width(&shown);
        draw.fill([cx + 1.0, field[1] + 2.0, 1.0, 10.0], 0xFFE0_E0E0);
    }
    // The gallery.
    let all = home_entries(host, guides);
    let tiles = crate::home::filter(&all, &v.query);
    v.tiles = tiles.iter().map(|e| e.guide).collect();
    let area = [x0 + 8.0, y0 + 42.0, w - 16.0, h - 48.0];
    v.home_area = area;
    let cols = crate::home::columns(area[2] - 6.0, TILE[0], GAP);
    v.cols = cols;
    v.sel = v.sel.min(tiles.len().saturating_sub(1));
    let rows = tiles.len().div_ceil(cols);
    let row_h = TILE[1] + GAP;
    v.home_height = rows as f32 * row_h;
    if v.reveal && !tiles.is_empty() {
        let top = (v.sel / cols) as f32 * row_h;
        if top < v.home_scroll {
            v.home_scroll = top;
        } else if top + TILE[1] > v.home_scroll + area[3] {
            v.home_scroll = top + TILE[1] - area[3];
        }
        v.reveal = false;
    }
    v.home_scroll = v.home_scroll.clamp(0.0, (v.home_height - area[3]).max(0.0));
    if tiles.is_empty() {
        let msg = if v.query.trim().is_empty() {
            tr(host, "guideme.home.none", "No installed mod has a guide")
        } else {
            tr(host, "guideme.home.empty", "No mod guides match \"%s\"").replacen("%s", v.query.trim(), 1)
        };
        let msg = fit(draw, &msg, area[2] - 8.0);
        let mw = draw.text_width(&msg);
        draw.text(&msg, [area[0] + (area[2] - mw) / 2.0, area[1] + area[3] / 2.0 - 8.0], DIM, false);
        return;
    }
    let grid_w = cols as f32 * (TILE[0] + GAP) - GAP;
    let left = area[0] + ((area[2] - 6.0 - grid_w) / 2.0).max(0.0).floor();
    let first = v.targets.len();
    let over_area = inside(area, mouse);
    let (sel, scroll) = (v.sel, v.home_scroll);
    let mut hovered = None;
    let mut placed: Vec<([f32; 4], Target)> = Vec::new();
    let mut grid = |draw: &mut dyn DrawContext| {
        for (i, e) in tiles.iter().enumerate() {
            let (row, col) = (i / cols, i % cols);
            let r = [left + col as f32 * (TILE[0] + GAP), area[1] + row as f32 * row_h - scroll, TILE[0], TILE[1]];
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            let over = over_area && inside(r, mouse);
            if over {
                hovered = Some(i);
            }
            let edge = if i == sel { 0xFFFF_E080 } else if over { 0xFFA0_A8C8 } else { EDGE };
            draw.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], edge);
            draw.fill(r, if over { 0xFF30_3448 } else { NAV_BG });
            tile_icon(host, draw, e, [r[0] + (r[2] - 32.0) / 2.0, r[1] + 5.0, 32.0, 32.0]);
            // The full name, wrapped by words over up to three lines (a single word too long for a line is cut).
            let col = if over || i == sel { 0xFFFF_FFFF } else { TEXT };
            for (li, line) in wrap(draw, &e.name, r[2] - 6.0).iter().take(3).enumerate() {
                let line = fit(draw, line, r[2] - 4.0);
                let nw = draw.text_width(&line);
                draw.text(&line, [r[0] + (r[2] - nw) / 2.0, r[1] + 40.0 + li as f32 * 9.0], col, false);
            }
            placed.push((r, Target::Tile(e.guide)));
        }
    };
    if draw.with_scissor(area, &mut grid).is_err() {
        grid(draw);
    }
    v.targets.extend(placed);
    cut_targets(v, first, area);
    // A pointer that moved picks the tile under it (Enter then opens it); one resting leaves the keys' choice alone.
    static LAST_MOUSE: Mutex<[f32; 2]> = Mutex::new([f32::NAN, f32::NAN]);
    let moved = std::mem::replace(&mut *LAST_MOUSE.lock().unwrap_or_else(|e| e.into_inner()), mouse) != mouse;
    if let Some(i) = hovered
        && moved
    {
        v.sel = i;
    }
    // A scroll bar when the tiles overflow.
    if v.home_height > area[3] {
        let bar_h = (area[3] * area[3] / v.home_height).max(12.0);
        let bar_y = area[1] + (area[3] - bar_h) * v.home_scroll / (v.home_height - area[3]);
        draw.fill([area[0] + area[2] - 3.0, area[1], 3.0, area[3]], 0x40FF_FFFF);
        draw.fill([area[0] + area[2] - 3.0, bar_y, 3.0, bar_h], 0xC0FF_FFFF);
    }
}

/// A key on the home: arrows move the selection, Enter opens it, Backspace edits the search. True when taken.
pub(crate) fn home_key(key: &str) -> bool {
    with(|v| {
        if !(v.open && v.home) {
            return false;
        }
        match key {
            "key.keyboard.enter" | "key.keyboard.keypad.enter" if v.searching => {
                if let Some((g, p)) = v.hits.get(v.sel).cloned() {
                    v.go(g, p);
                }
            }
            "key.keyboard.backspace" if v.searching => {
                v.squery.pop();
                v.sel = 0;
                v.home_scroll = 0.0;
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                if let Some(&g) = v.tiles.get(v.sel) {
                    open_tile(v, g);
                }
            }
            "key.keyboard.backspace" => {
                v.query.pop();
                v.sel = 0;
                v.home_scroll = 0.0;
            }
            k => {
                let n = crate::home::step(v.sel, v.cols.max(1), v.tiles.len(), k);
                if n != v.sel {
                    v.sel = n;
                    v.reveal = true;
                }
            }
        }
        true
    })
}

/// A typed character on the home goes into the search.
pub(crate) fn home_char(c: char) -> bool {
    with(|v| {
        if !(v.open && v.home) {
            return false;
        }
        let q = if v.searching { &mut v.squery } else { &mut v.query };
        if !c.is_control() && q.chars().count() < 64 {
            q.push(c);
            v.sel = 0;
            v.home_scroll = 0.0;
        }
        true
    })
}

/// The scene block under `mouse`: of the blocks whose projected cube covers the point, the one nearest the viewer.
pub(crate) fn scene_pick(rect: [f32; 4], view: SceneView, cells: &[([i32; 3], String)], mouse: [f32; 2]) -> Option<([i32; 3], String)> {
    let (sy, cy) = view.yaw.to_radians().sin_cos();
    let (sp, cp) = (-view.pitch).to_radians().sin_cos();
    // Depth along the view: smaller is nearer (the same turn as `scene_point`).
    let depth = |p: [f32; 3]| {
        let v = [p[0] - view.center[0], p[1] - view.center[1], p[2] - view.center[2]];
        let z1 = -v[0] * sy + v[2] * cy;
        v[1] * sp + z1 * cp
    };
    let mut best: Option<(f32, usize)> = None;
    for (i, (p, _)) in cells.iter().enumerate() {
        let c: Vec<[f32; 2]> = (0..8)
            .map(|k| scene_point(rect, view, [(p[0] + (k & 1)) as f32, (p[1] + ((k >> 1) & 1)) as f32, (p[2] + ((k >> 2) & 1)) as f32]))
            .collect();
        if !in_hull(&c, mouse) {
            continue;
        }
        let d = depth([p[0] as f32 + 0.5, p[1] as f32 + 0.5, p[2] as f32 + 0.5]);
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| cells[i].clone())
}

/// Whether `q` is inside the convex hull of `pts`.
pub(crate) fn in_hull(pts: &[[f32; 2]], q: [f32; 2]) -> bool {
    let mut p: Vec<[f32; 2]> = pts.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut hull: Vec<[f32; 2]> = Vec::new();
    for pass in 0..2 {
        let start = hull.len();
        let it: Box<dyn Iterator<Item = &[f32; 2]>> = if pass == 0 { Box::new(p.iter()) } else { Box::new(p.iter().rev()) };
        for &x in it {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], x) <= 0.0 {
                hull.pop();
            }
            hull.push(x);
        }
        hull.pop();
    }
    hull.len() >= 3 && (0..hull.len()).all(|i| cross(hull[i], hull[(i + 1) % hull.len()], q) >= 0.0)
}

/// The search: a field and the pages whose words match, each its title, its guide and the text around the match.
fn render_search(v: &mut View, host: &dyn ClientHost, draw: &mut dyn DrawContext, guides: &[Guide], mouse: [f32; 2], millis: u64) {
    let [sw, sh] = draw.size();
    let (w, h) = ((sw - 16.0).min(480.0), (sh - 16.0).min(320.0));
    let (x0, y0) = (((sw - w) / 2.0).floor(), ((sh - h) / 2.0).floor());
    v.rect = [x0, y0, w, h];
    draw.fill([0.0, 0.0, sw, sh], 0xA000_0000);
    draw.fill([x0 - 1.0, y0 - 1.0, w + 2.0, h + 2.0], EDGE);
    draw.fill([x0, y0, w, h], BG);
    draw.text(&tr(host, "guideme.search.title", "Search the guides"), [x0 + 6.0, y0 + 5.0], HEAD, true);
    let close = [x0 + w - 14.0, y0 + 3.0, 11.0, 11.0];
    draw.text("x", [close[0] + 3.0, close[1] + 1.0], if inside(close, mouse) { 0xFFFF_FFFF } else { DIM }, false);
    v.targets.push((close, Target::Close));
    let home = tr(host, "guideme.home", "Home");
    let hw = draw.text_width(&home);
    let hr = [close[0] - hw - 10.0, y0 + 3.0, hw + 4.0, 11.0];
    draw.text(&home, [hr[0] + 2.0, hr[1] + 1.0], if inside(hr, mouse) { 0xFFFF_FFFF } else { DIM }, false);
    v.targets.push((hr, Target::Home));
    draw.fill([x0, y0 + 16.0, w, 1.0], EDGE);
    let field = [x0 + 8.0, y0 + 22.0, w - 16.0, 14.0];
    draw.fill([field[0] - 1.0, field[1] - 1.0, field[2] + 2.0, field[3] + 2.0], 0xFF80_88A8);
    draw.fill(field, 0xFF10_1118);
    let tx = field[0] + 4.0;
    if v.squery.is_empty() {
        draw.text(&tr(host, "guideme.search.hint", "Search every guide's pages..."), [tx, field[1] + 3.0], 0xFF60_6070, false);
    }
    let mut shown = v.squery.clone();
    while !shown.is_empty() && draw.text_width(&shown) > field[2] - 12.0 {
        shown.remove(0);
    }
    draw.text(&shown, [tx, field[1] + 3.0], TEXT, false);
    if millis / 500 % 2 == 0 {
        let cx = tx + draw.text_width(&shown);
        draw.fill([cx + 1.0, field[1] + 2.0, 1.0, 10.0], 0xFFE0_E0E0);
    }
    let lang = v.lang.clone();
    let allowed = |g: &Guide, path: &str| g.page(path, &lang).is_some_and(|p| p.requires.iter().all(|i| ids(host).contains_key(i.as_str())));
    let hits = crate::search::search(guides, &lang, &v.squery, 200, &allowed);
    v.hits = hits.iter().map(|h| (h.guide, h.page.clone())).collect();
    v.tiles = (0..hits.len()).collect();
    v.cols = 1;
    let area = [x0 + 8.0, y0 + 42.0, w - 16.0, h - 48.0];
    v.home_area = area;
    v.sel = v.sel.min(hits.len().saturating_sub(1));
    const ROW: f32 = 24.0;
    v.home_height = hits.len() as f32 * ROW;
    if v.reveal && !hits.is_empty() {
        let top = v.sel as f32 * ROW;
        if top < v.home_scroll {
            v.home_scroll = top;
        } else if top + ROW > v.home_scroll + area[3] {
            v.home_scroll = top + ROW - area[3];
        }
        v.reveal = false;
    }
    v.home_scroll = v.home_scroll.clamp(0.0, (v.home_height - area[3]).max(0.0));
    if hits.is_empty() {
        let msg = if v.squery.trim().is_empty() {
            tr(host, "guideme.search.start", "Type to search")
        } else {
            tr(host, "guideme.search.none", "No page matches \"%s\"").replacen("%s", v.squery.trim(), 1)
        };
        let msg = fit(draw, &msg, area[2] - 8.0);
        let mw = draw.text_width(&msg);
        draw.text(&msg, [area[0] + (area[2] - mw) / 2.0, area[1] + area[3] / 2.0 - 8.0], DIM, false);
        return;
    }
    let first = v.targets.len();
    let (sel, scroll, over_area) = (v.sel, v.home_scroll, inside(area, mouse));
    let lang = v.lang.clone();
    let mut placed: Vec<([f32; 4], Target)> = Vec::new();
    let mut hovered = None;
    let mut list = |draw: &mut dyn DrawContext| {
        for (i, hit) in hits.iter().enumerate() {
            let r = [area[0], area[1] + i as f32 * ROW - scroll, area[2] - 6.0, ROW - 2.0];
            if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                continue;
            }
            let over = over_area && inside(r, mouse);
            if over {
                hovered = Some(i);
            }
            draw.fill(r, if i == sel { 0x6050_70C0 } else if over { 0x3080_80A0 } else { NAV_BG });
            let Some(g) = guides.get(hit.guide) else { continue };
            let mut x = r[0] + 3.0;
            if let Some(icon) = g.page(&hit.page, &lang).and_then(|p| p.nav.icon.as_ref()).and_then(|i| ids(host).get(&book::item_id(&g.ns, i))) {
                draw.item(*icon, [x, r[1] + 2.0], 9.0);
                x += 11.0;
            }
            let gname = guide_name(host, g);
            let gw = draw.text_width(&gname).min(r[2] / 3.0);
            let gname = fit(draw, &gname, gw + 1.0);
            let gx = r[0] + r[2] - draw.text_width(&gname) - 3.0;
            draw.text(&gname, [gx, r[1] + 2.0], DIM, false);
            let title = fit(draw, &hit.title, (gx - 6.0 - x).max(10.0));
            draw.text(&title, [x, r[1] + 2.0], 0xFFFF_FFFF, false);
            let snip = fit(draw, &hit.snippet, r[2] - 6.0);
            draw.text(&snip, [r[0] + 3.0, r[1] + 12.0], DIM, false);
            placed.push((r, Target::Page(hit.guide, hit.page.clone())));
        }
    };
    if draw.with_scissor(area, &mut list).is_err() {
        list(draw);
    }
    v.targets.extend(placed);
    cut_targets(v, first, area);
    if let Some(i) = hovered {
        v.sel = i;
    }
    if v.home_height > area[3] {
        let bar_h = (area[3] * area[3] / v.home_height).max(12.0);
        let bar_y = area[1] + (area[3] - bar_h) * v.home_scroll / (v.home_height - area[3]);
        draw.fill([area[0] + area[2] - 3.0, area[1], 3.0, area[3]], 0x40FF_FFFF);
        draw.fill([area[0] + area[2] - 3.0, bar_y, 3.0, bar_h], 0xC0FF_FFFF);
    }
}

/// A guide's name as the home shows it: the installing package's name, else its own title, else its namespace.
pub(crate) fn guide_name(host: &dyn ClientHost, g: &Guide) -> String {
    let packages = crate::home::PACKAGES.lock().unwrap_or_else(|e| e.into_inner());
    let pkg = packages.iter().find(|p| p.id == g.ns).or_else(|| packages.iter().find(|p| p.namespaces.iter().any(|n| *n == g.ns)));
    if let Some(n) = pkg.map(|p| p.name.clone()).filter(|n| !n.is_empty()) {
        return n;
    }
    let fallback = if g.title.contains('.') { g.ns.clone() } else { g.title.clone() };
    tr(host, &g.title, &fallback)
}
