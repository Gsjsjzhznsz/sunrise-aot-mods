//! The menu, the things on screen and the first-run card. No game calls: it reads a `World` and draws on a `Painter`.
use crate::doc::{Doc, NEWS};
use crate::features::*;
use crate::motion::{Id, id, lerp, nth, out_cubic};
use crate::paint::*;
use crate::sky::{self, Sky, switch};
use crate::sound::Cue;
use crate::spots::{At, Book, MAX_NAME, dimension_name, tidy};

mod panels;
mod view;

/// What the game told us this tick.
#[derive(Clone, Debug, Default)]
pub struct World {
    pub pos: [i32; 3],
    pub yaw: f32,
    pub biome: Option<String>,
    pub dimension: String,
    pub time: i64,
    pub fps: u32,
    pub ping: Option<u32>,
    pub gear: Vec<Gear>,
    pub effects: Vec<Effect>,
    /// Height of the game's own effect icons in the top right corner.
    pub icons: f32,
    pub eye: [f64; 3],
    /// On the death screen. Until the respawn the game still knows only the death before this one.
    pub dead: bool,
    /// While the game shows a food bar.
    pub food: Option<Food>,
    pub death: Option<At>,
    /// The player's own world, not somebody else's server.
    pub own: bool,
    pub supplies: Vec<Supply>,
    /// Empty inventory slots.
    pub free: u32,
    /// How far down the game's boss bars reach.
    pub bars: f32,
    /// Movement keys and mouse buttons held, for Keystrokes.
    pub keys: Keys,
    /// Clicks in the last second: left and right.
    pub cps: [u16; 2],
    /// Attack charge, 0 to 1.
    pub attack: f32,
    /// Blocks per second over the ground.
    pub pace: f32,
    /// Block and sky light where the player stands.
    pub light: Option<[i32; 2]>,
    /// The item being used: ticks used and ticks in all.
    pub item_use: Option<ItemCharge>,
}
/// What the player is holding down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keys {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    /// Left and right mouse buttons.
    pub mouse: [bool; 2],
}
/// How far along a held item's use is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemCharge {
    pub used: i32,
    pub total: i32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supply {
    /// Which item, for `Painter::item`.
    pub item: usize,
    pub count: u32,
}
/// A line of the pickup list.
struct Picked {
    item: usize,
    name: String,
    count: u32,
    age: f32,
    /// Time since the count last went up.
    bump: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Food {
    pub level: i32,
    pub saturation: f32,
    /// What the food in hand would add, when it can be eaten now.
    pub gain: Option<(i32, f32)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    pub left: u32,
    pub max: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub name: String,
    /// Texture path, when it is one of the game's own.
    pub icon: Option<String>,
    /// Ticks left; below 0 it never ends.
    pub ticks: i32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Snd {
    Click,
    On,
    Off,
    Tick,
    Snap,
    Drop,
    Open,
    Close,
    Step(u8),
}
/// What only the game can do, done after drawing.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Close,
    /// A key of `KEYS`, and what it is now.
    Bind(usize, String),
    ResetKey(usize),
    Save,
}
/// `mymod:deep_dark` as "Deep dark", for things without a translation.
pub fn plain(id: &str) -> String {
    let words = id.rsplit([':', '/', '.']).next().unwrap_or(id).replace('_', " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
/// `key.keyboard.right.shift` as "Right Shift", when the game has no better name.
pub fn key_label(key: &str) -> String {
    let words = key.strip_prefix("key.").unwrap_or(key);
    let words = words.strip_prefix("keyboard.").unwrap_or(words);
    words.split('.').map(plain).collect::<Vec<_>>().join(" ")
}
#[derive(Clone, Default)]
pub struct Cap {
    /// What is printed on the key.
    pub label: String,
    pub changed: bool,
}

/// Digits a coordinate field takes: -30000000 is the longest X or Z, -4096 the lowest Y.
pub const XYZ_DIGITS: [usize; 3] = [8, 5, 8];
pub const XYZ_MAX: [i32; 3] = [30_000_000, 4096, 30_000_000];
const HEAD: f32 = 36.;
const LIST: f32 = 144.;
const INSET: f32 = 6.;
const ROW: Id = id("row");
const OPT: Id = id("opt");
const EL: Id = id("element");
/// The most lines the pickup list shows.
const PICKED: usize = 6;
const SAMPLE_GEAR: [(&str, Gear); 2] = [("item/diamond_chestplate", Gear { left: 400, max: 500 }), ("item/diamond_pickaxe", Gear { left: 1200, max: 1500 })];

pub struct App {
    pub doc: Doc,
    /// This world's waypoints.
    pub book: Book,
    undo: Vec<(Doc, Book)>,
    pub open: bool,
    /// How far the menu has unfolded.
    p: f32,
    /// No starting point chosen yet.
    pub welcome: bool,
    /// The card asking for one is open.
    card: bool,
    wp: f32,
    preset: usize,
    sel: usize,
    sel_t: f32,
    dir: f32,
    query: String,
    scroll: [f32; 2],
    bar: f32,
    reveal: Option<usize>,
    drag: Option<usize>,
    grab: [f32; 2],
    from: [f32; 2],
    before: Doc,
    rects: [Option<[f32; 4]>; ELEMENTS],
    /// What each element measured while it last had something to say.
    size: [[f32; 2]; ELEMENTS],
    /// How far each element makes room for the ones before it in its corner.
    push: [f32; ELEMENTS],
    guide: [Option<f32>; 2],
    guide_at: [f32; 2],
    row_hover: Option<usize>,
    el_hover: Option<usize>,
    typed: f32,
    /// The key of `KEYS` waiting for a press.
    pub binding: Option<usize>,
    pub keys: [Cap; KEYS.len()],
    /// The waypoint being renamed, and its name so far.
    naming: Option<(usize, String)>,
    /// The click this frame belonged to the waypoint being renamed.
    kept: bool,
    /// The waypoint pointed at in the list.
    spot_hover: Option<usize>,
    want_mark: bool,
    want_add: bool,
    /// Coordinates typed for a new waypoint: X, Y and Z as typed.
    pub xyz: [String; 3],
    /// Which coordinate field has the caret.
    pub xyz_at: Option<usize>,
    /// What was on the clipboard when the mouse was pressed, for the Paste button.
    pub clip: Option<String>,
    /// Ticks since the player was last dead. For a moment after a respawn the game still says they stand where they fell.
    calm: u32,
    /// How much closer the view is, and how fast that changes.
    zoom: [f32; 2],
    /// How far fullbright has come up, 0 to 1.
    glow: f32,
    feed: Vec<Picked>,
    /// Features the player has not looked at since an update brought them.
    fresh: [bool; COUNT],
    toast: Option<(String, f32)>,
    jobs: Vec<(f32, usize, bool)>,
    pub acts: Vec<Act>,
    pub sounds: Vec<Snd>,
    /// The floating menu's sounds, drained by the game glue after the frame.
    pub cues: Vec<(Cue, f32)>,
    gui: panels::Gui,
}

impl App {
    pub fn new(doc: Doc, welcome: bool) -> Self {
        Self {
            doc, book: Book::default(), undo: Vec::new(), open: false, p: 0., welcome, card: false, wp: 0., preset: 1, sel: COORDS, sel_t: 9., dir: 1., query: String::new(),
            scroll: [0.; 2], bar: 0., reveal: None, drag: None, grab: [0.; 2], from: [0.; 2], before: doc, rects: [None; ELEMENTS], size: [[0.; 2]; ELEMENTS], push: [0.; ELEMENTS],
            guide: [None; 2], guide_at: [0.; 2], row_hover: None, el_hover: None, typed: 9., binding: None, keys: std::array::from_fn(|i| Cap { label: key_label(KEYS[i].default), changed: false }),
            naming: None, kept: false, spot_hover: None, want_mark: false, want_add: false, xyz: Default::default(), xyz_at: None, clip: None, calm: 0, zoom: [1., 0.], glow: 0., feed: Vec::new(), fresh: [false; COUNT], toast: None, jobs: Vec::new(), acts: Vec::new(), sounds: Vec::new(), cues: Vec::new(), gui: panels::Gui::default(),
        }
    }
    pub fn reduced(&self) -> bool {
        self.doc.get(SETTINGS, "motion") == 1
    }
    pub fn muted(&self) -> bool {
        !self.doc.is(SETTINGS, "sounds")
    }
    /// Blur wanted behind the menu, in the game's own units.
    pub fn blur(&self) -> f32 {
        f32::from(self.doc.get(SETTINGS, "blur")) * out_cubic(self.p.max(self.wp))
    }
    /// Whether anything but the things on screen is showing.
    pub fn busy(&self) -> bool {
        self.p > 0. || self.wp > 0.
    }
    /// Whether the floating ClickGUI is the chosen style.
    pub fn floating(&self) -> bool {
        self.doc.get(SETTINGS, "style") == 1
    }
    fn cue(&mut self, c: Cue, pitch: f32) {
        self.cues.push((c, pitch));
    }
    /// The right mouse button went down while no key was being asked for.
    pub fn right_click(&mut self) {
        if self.floating() && self.binding.is_none() {
            self.gui.rpress = true;
            self.gui.rdelay = 1;
        }
    }
    /// Classic plays the game's own sounds; the floating style plays its synth.
    fn play(&mut self, s: Snd) {
        if self.floating() {
            let (c, p) = match s {
                Snd::Click => (Cue::Click, 1.),
                Snd::On => (Cue::On, 1.5),
                Snd::Off => (Cue::Off, 1.5),
                Snd::Tick => (Cue::Tick, 1.),
                Snd::Snap => (Cue::Snap, 1.),
                Snd::Drop => (Cue::Drop, 1.),
                Snd::Open => (Cue::Open, 1.),
                Snd::Close => (Cue::Close, 1.),
                Snd::Step(n) => (Cue::On, 1. + 0.06 * f32::from(n)),
            };
            self.cues.push((c, p));
        } else {
            self.sounds.push(s);
        }
    }
    fn remember(&mut self, before: Doc, book: Book) {
        if before != self.doc || book != self.book {
            self.undo.push((before, book));
            if self.undo.len() > 50 {
                self.undo.remove(0);
            }
        }
    }
    fn change(&mut self, f: impl FnOnce(&mut Doc)) {
        let (before, book) = (self.doc, self.book.clone());
        f(&mut self.doc);
        self.remember(before, book);
    }
    fn change_book(&mut self, f: impl FnOnce(&mut Book)) {
        let (before, book) = (self.doc, self.book.clone());
        f(&mut self.book);
        self.remember(before, book);
    }
    fn undo(&mut self) {
        if let Some((doc, book)) = self.undo.pop() {
            (self.doc, self.book, self.naming) = (doc, book, None);
            self.jobs.clear();
            if self.floating() {
                self.cue(Cue::Undo, 1.);
            } else {
                self.play(Snd::Off);
            }
        }
    }
    fn flip(&mut self, i: usize) {
        self.change(|d| d.on[i] = !d.on[i]);
        self.play(if self.doc.on[i] { Snd::On } else { Snd::Off });
    }
    fn pick(&mut self, i: usize) {
        self.fresh[i] = false;
        if i != self.sel {
            self.dir = if i > self.sel { 1. } else { -1. };
            self.finish_naming();
            (self.sel, self.sel_t, self.scroll[1], self.binding, self.xyz_at) = (i, 0., 0., None, None);
        }
    }
    fn shown(&self, i: usize) -> bool {
        if self.welcome { PRESETS[self.preset].on[i] } else { self.doc.on[i] }
    }

    /// Shown, or shown for a moment because the mouse is on its row.
    pub fn showing(&self, i: usize) -> bool {
        self.shown(i) || self.open && self.row_hover == Some(i)
    }

    // ---- What the game tells us ------------------------------------------
    pub fn opened(&mut self) {
        self.gui.clear();
        (self.query, self.binding, self.naming, self.xyz_at, self.drag, self.typed) = (String::new(), None, None, None, None, 9.);
        // They found it, so the hint can go.
        if let Some((_, age)) = &mut self.toast {
            *age = age.max(3.6);
        }
        self.card = self.welcome;
        self.open = !self.welcome;
        self.sel_t = 9.;
        self.play(Snd::Open);
    }
    /// The screen is gone, by Escape or because the game replaced it.
    pub fn closed(&mut self) {
        if self.card {
            self.choose(self.preset);
        } else if self.open {
            self.play(Snd::Close);
        }
        self.finish_naming();
        (self.open, self.drag, self.binding, self.xyz_at, self.guide) = (false, None, None, None, [None; 2]);
        self.gui.clear();
        self.acts.push(Act::Save);
    }
    pub fn typed(&mut self, c: char) {
        if let Some((_, name)) = &mut self.naming {
            if !c.is_control() && name.chars().count() < MAX_NAME {
                name.push(c);
                self.typed = 0.;
            }
        } else if let Some(k) = self.xyz_at {
            let field = &mut self.xyz[k];
            if c.is_ascii_digit() && field.trim_start_matches('-').len() < XYZ_DIGITS[k] || c == '-' && field.is_empty() {
                field.push(c);
                self.typed = 0.;
            }
        } else if self.open && self.binding.is_none() && !c.is_control() && (c != ' ' || !self.query.is_empty()) && self.query.chars().count() < 24 {
            self.query.push(c);
            if self.floating() {
                self.cue(Cue::Type, 1.);
                self.after_type();
            } else {
                self.searched();
            }
        }
    }
    fn searched(&mut self) {
        (self.typed, self.scroll[0]) = (0., 0.);
        if self.query.trim().is_empty() {
            return;
        }
        if let Some(first) = crate::search::search(&self.query, false).first().map(|h| h.feature) {
            self.pick(first);
        }
    }
    /// A key went down over our screen. Returns whether it was ours; the game closes the screen on Escape itself.
    pub fn key(&mut self, key: &str, ctrl: bool, repeat: bool, menu_key: &str) -> bool {
        let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
        if self.binding.is_some() {
            if !repeat {
                if name == "escape" { self.binding = None } else { self.bind(key) }
            }
            return true;
        }
        if let Some((_, text)) = &mut self.naming {
            match name {
                "enter" | "keypad.enter" => self.finish_naming(),
                "escape" => self.naming = None,
                "backspace" if ctrl => text.clear(),
                "backspace" => _ = text.pop(),
                // The letters arrive as typing; nothing else may move the list or close the menu.
                _ => return false,
            }
            self.typed = 0.;
            return true;
        }
        if let Some(k) = self.xyz_at {
            match name {
                "escape" => self.xyz_at = None,
                "enter" | "keypad.enter" if !repeat => {
                    if self.xyz_value().is_some() {
                        self.want_add = true;
                    } else {
                        self.play(Snd::Off);
                    }
                }
                "tab" if !repeat => self.xyz_at = Some((k + 1) % 3),
                "backspace" if ctrl => self.xyz[k].clear(),
                "backspace" => _ = self.xyz[k].pop(),
                _ => {}
            }
            self.typed = 0.;
            return true;
        }
        if self.card {
            match name {
                "left" | "right" => {
                    self.preset = if name == "left" { self.preset.saturating_sub(1) } else { (self.preset + 1).min(PRESETS.len() - 1) };
                    self.play(Snd::Tick);
                }
                "enter" | "keypad.enter" => self.choose(self.preset),
                _ => return false,
            }
            return true;
        }
        // A letter bound to the menu is also a letter to search with, so it cannot close it.
        if key == menu_key && name.len() > 1 {
            if !repeat {
                self.acts.push(Act::Close);
            }
            return true;
        }
        if self.floating() && matches!(name, "down" | "up" | "enter" | "keypad.enter") {
            match name {
                "down" => self.float_arrow(1),
                "up" => self.float_arrow(-1),
                _ if !repeat => self.float_enter(),
                _ => {}
            }
            return true;
        }
        match name {
            "z" if ctrl => self.undo(),
            "escape" if !self.query.is_empty() => {
                self.query.clear();
                self.typed = 0.;
                if self.floating() {
                    self.cue(Cue::Click, 1.);
                }
            }
            "backspace" => {
                if ctrl { self.query.clear() } else { _ = self.query.pop() }
                if self.floating() {
                    self.after_type();
                } else {
                    self.searched();
                }
            }
            "down" | "up" => {
                let found = if self.query.trim().is_empty() { (0..COUNT).collect::<Vec<_>>() } else { crate::search::find(&self.query, false) };
                let at = found.iter().position(|&i| i == self.sel);
                let to = match (at, name) {
                    (Some(i), "down") => (i + 1).min(found.len().saturating_sub(1)),
                    (Some(i), _) => i.saturating_sub(1),
                    (None, _) => 0,
                };
                if let Some(&i) = found.get(to) {
                    self.pick(i);
                    self.reveal = Some(i);
                    self.play(Snd::Tick);
                }
            }
            "enter" | "keypad.enter" if !repeat && !FEATURES[self.sel].fixed && (self.query.trim().is_empty() || crate::search::find(&self.query, false).contains(&self.sel)) => self.flip(self.sel),
            _ => return false,
        }
        true
    }
    /// A key or mouse button was pressed while one was asked for.
    pub fn bind(&mut self, key: &str) {
        if let Some(k) = self.binding.take() {
            self.acts.push(Act::Bind(k, key.to_owned()));
            self.play(Snd::On);
        }
    }
    /// The typed coordinates, when all three are whole numbers a world can hold.
    pub fn xyz_value(&self) -> Option<[i32; 3]> {
        let one = |k: usize| self.xyz[k].parse::<i32>().ok().filter(|v| v.abs() <= XYZ_MAX[k]);
        Some([one(0)?, one(1)?, one(2)?])
    }
    /// Whether a field holds something that cannot be a coordinate.
    pub fn xyz_bad(&self, k: usize) -> bool {
        let text = &self.xyz[k];
        !text.is_empty() && !text.parse::<i32>().is_ok_and(|v| v.abs() <= XYZ_MAX[k])
    }
    /// Puts clipboard text where it can go: into the name being typed, or into the coordinate fields on the
    /// waypoints page. Numbers fill X, Y and Z in turn. Returns whether anything was taken.
    pub fn paste(&mut self, text: Option<&str>) -> bool {
        let Some(text) = text else { return false };
        if let Some((_, name)) = &mut self.naming {
            let mut added = false;
            for c in text.chars().filter(|c| !c.is_control()) {
                if name.chars().count() >= MAX_NAME {
                    break;
                }
                name.push(c);
                added = true;
            }
            if added {
                self.typed = 0.;
            }
            return added;
        }
        if !self.open || self.sel != SPOTS {
            return false;
        }
        let nums = crate::spots::numbers(text);
        if nums.is_empty() {
            return false;
        }
        for (field, n) in self.xyz.iter_mut().zip(&nums) {
            *field = n.to_string();
        }
        self.xyz_at = Some(nums.len().min(3) - 1);
        self.typed = 0.;
        true
    }
    fn finish_naming(&mut self) {
        if let Some((id, name)) = self.naming.take() {
            let name = tidy(&name);
            // An empty name keeps the old one.
            if !name.is_empty() {
                self.change_book(|b| b.spots.iter_mut().filter(|s| s.id == id).for_each(|s| s.name = name.clone()));
            }
        }
    }

    // ---- The world -----------------------------------------------------------
    /// Another world or server: its own waypoints, and nothing to undo from the last one.
    pub fn enter(&mut self, book: Book) {
        (self.book, self.naming) = (book, None);
        self.undo.clear();
        self.feed.clear();
        if self.doc.seen < NEWS && !self.welcome {
            self.doc.seen = NEWS;
            LATER.into_iter().for_each(|i| self.fresh[i] = true);
            self.toast = Some((format!("New: keystrokes, clear fog and more. Press {}", self.keys[MENU_KEY].label), -2.));
            self.acts.push(Act::Save);
        }
    }
    /// Marks where the player stands.
    pub fn mark(&mut self, world: &World) {
        let at = At { pos: world.pos, dimension: world.dimension.clone() };
        if let Some(spot) = self.book.near(&at) {
            self.toast = Some((format!("Already marked: {}", spot.name), 0.));
            self.play(Snd::Off);
            return;
        }
        self.change_book(|b| _ = b.add(at.clone(), world.biome.as_deref(), INKS.len()));
        let text = match self.book.near(&at) {
            Some(spot) => format!("Marked {}", spot.name),
            None => "There is no room for more waypoints".into(),
        };
        // Marking a spot says they want to see it.
        self.doc.on[SPOTS] = true;
        if !self.open {
            self.toast = Some((text, 0.));
        }
        self.play(Snd::Drop);
        self.acts.push(Act::Save);
    }
    /// The last death, unless the player has been there since.
    fn death<'a>(&self, world: &'a World) -> Option<&'a At> {
        world.death.as_ref().filter(|d| !world.dead && self.book.settled.as_ref() != Some(*d))
    }
    /// Adds a waypoint where the typed coordinates say, in the world the player is in.
    pub fn add_at(&mut self, world: &World) {
        let Some(pos) = self.xyz_value() else { return };
        let at = At { pos, dimension: world.dimension.clone() };
        if let Some(spot) = self.book.near(&at) {
            self.toast = Some((format!("Already marked: {}", spot.name), 0.));
            self.play(Snd::Off);
            return;
        }
        self.change_book(|b| _ = b.add(at.clone(), None, INKS.len()));
        let Some(spot) = self.book.near(&at) else {
            self.toast = Some(("There is no room for more waypoints".into(), 0.));
            self.play(Snd::Off);
            return;
        };
        self.toast = Some((format!("Marked {}", spot.name), 0.));
        // Adding a spot says they want to see it.
        self.doc.on[SPOTS] = true;
        (self.xyz, self.xyz_at) = (Default::default(), None);
        self.play(Snd::Drop);
        self.acts.push(Act::Save);
    }
    /// Every tick: reaching the last death settles it.
    pub fn tick(&mut self, world: &World) {
        if world.dead {
            self.calm = 0;
            // Dying twice in the same place is still a death to go back for.
            if self.book.settled.take().is_some() {
                self.acts.push(Act::Save);
            }
            return;
        }
        self.calm = self.calm.saturating_add(1);
        let there = self.death(world).and_then(|d| d.distance(world.eye, &world.dimension)).is_some_and(|d| d < 4.);
        if there && self.calm > 100 && self.doc.is(DEATH, "clear") {
            self.book.settled = world.death.clone();
            self.acts.push(Act::Save);
        }
    }
    /// The key of a feature that is switched on and off while playing.
    pub fn press(&mut self, i: usize) {
        let name = FEATURES[i].name;
        self.flip(i);
        self.toast = Some((format!("{name} {}", if self.doc.on[i] { "on" } else { "off" }), 1.8));
        self.acts.push(Act::Save);
    }
    /// The player picked something up.
    pub fn picked(&mut self, item: usize, name: String, count: u32) {
        let stay = f32::from(self.doc.get(PICKS, "stay"));
        if let Some(p) = self.feed.iter_mut().find(|p| p.item == item && p.age < stay) {
            (p.count, p.age, p.bump) = (p.count + count, p.age.min(0.3), 0.);
            return;
        }
        self.feed.push(Picked { item, name, count, age: 0., bump: 9. });
        // The oldest makes room.
        let live = self.feed.iter().filter(|p| p.age < stay).count();
        if live > PICKED && let Some(p) = self.feed.iter_mut().find(|p| p.age < stay) {
            p.age = stay;
        }
    }
    /// Every frame: fullbright comes up and goes down instead of jumping. Returns how strong it is now, 0 to 1.
    pub fn glow(&mut self, dt: f32) -> f32 {
        let to = if self.showing(BRIGHT) { f32::from(self.doc.get(BRIGHT, "by")) / 100. } else { 0. };
        let most = if self.reduced() { 1. } else { dt.clamp(0., 0.05) / 0.4 };
        self.glow += (to - self.glow).clamp(-most, most);
        self.glow
    }
    /// Every frame, whether anything is drawn or not.
    pub fn look(&mut self, dt: f32, held: bool) {
        let to = if held && self.doc.on[ZOOM] { f32::from(self.doc.get(ZOOM, "by")) } else { 1. };
        if !self.doc.is(ZOOM, "smooth") || self.reduced() {
            self.zoom = [to, 0.];
            return;
        }
        // Eased in powers, so 2x to 4x takes as long as 4x to 8x.
        let (mut x, mut v, to) = (self.zoom[0].ln(), self.zoom[1], to.ln());
        let w = std::f32::consts::TAU * 2.8;
        let dt = dt.clamp(0., 0.05);
        let steps = (dt / 0.004).ceil().max(1.);
        for _ in 0..steps as u32 {
            v += (w * w * (to - x) - 2. * w * v) * dt / steps;
            x += v * dt / steps;
        }
        self.zoom = if (to - x).abs() < 0.0005 && v.abs() < 0.005 { [to.exp(), 0.] } else { [x.exp(), v] };
    }
    pub fn zoomed(&self) -> bool {
        self.zoom[0] > 1.001
    }
    /// A field of view in degrees, as close as the player asked for.
    pub fn fov(&self, degrees: f32) -> f32 {
        if self.zoomed() { ((degrees.to_radians() / 2.).tan() / self.zoom[0]).atan().to_degrees() * 2. } else { degrees }
    }
    /// The mouse sensitivity that turns the zoomed view as far across the screen as usual. The game turns by the
    /// cube of `0.6 s + 0.2`.
    pub fn sensitivity(&self, s: f64) -> f64 {
        if self.zoomed() { ((s * 0.6 + 0.2) / f64::from(self.zoom[0]).cbrt() - 0.2) / 0.6 } else { s }
    }
    /// The wheel turned while zooming.
    pub fn zoom_by(&mut self, up: bool) {
        let Some((n, Kind::Range { min, max, step, .. })) = FEATURES[ZOOM].opts.iter().enumerate().find(|o| o.1.key == "by").map(|(n, o)| (n, &o.kind)) else { return };
        let v = &mut self.doc.val[ZOOM][n];
        let to = (*v + if up { *step } else { -step }).clamp(*min, *max);
        if to != *v {
            *v = to;
            self.play(Snd::Tick);
        }
    }

    fn choose(&mut self, i: usize) {
        self.doc.on = PRESETS[i].on;
        (self.welcome, self.card) = (false, false);
        self.undo.clear();
        self.play(Snd::On);
        self.toast = Some((format!("Press {} to change anything", self.keys[MENU_KEY].label), 0.));
        self.acts.extend([Act::Close, Act::Save]);
    }

    fn go(p: &Painter, v: f32, on: bool, up: f32, down: f32) -> f32 {
        if p.m.reduced { f32::from(u8::from(on)) } else { (v + if on { p.m.dt / up } else { -p.m.dt / down }).clamp(0., 1.) }
    }
    pub fn frame(&mut self, p: &mut Painter, world: &World) {
        let dt = p.m.dt;
        p.m.reduced = self.reduced();
        self.typed += dt;
        self.sel_t += dt;
        let stay = f32::from(self.doc.get(PICKS, "stay"));
        self.feed.iter_mut().for_each(|p| (p.age, p.bump) = (p.age + dt, p.bump + dt));
        self.feed.retain(|p| p.age < stay + 0.4);
        let mut due = Vec::new();
        self.jobs.retain_mut(|job| {
            job.0 -= dt;
            if job.0 <= 0. {
                due.push((job.1, job.2));
            }
            job.0 > 0.
        });
        for (i, on) in due {
            self.doc.on[i] = on;
            if self.floating() {
                self.float_job(i, on);
            } else {
                self.play(Snd::Step(i as u8));
            }
        }
        self.p = Self::go(p, self.p, self.open && self.drag.is_none(), 0.28, 0.16);
        self.wp = Self::go(p, self.wp, self.card, 0.34, 0.16);
        let (w, h) = (p.w, p.h);
        p.fill(0., 0., w, h, INK, 0.22 * out_cubic(self.p.max(self.wp)));
        if std::mem::take(&mut self.want_mark) {
            self.mark(world);
        }
        if std::mem::take(&mut self.want_add) {
            self.add_at(world);
        }
        let click = p.ptr.clicked();
        self.kept = false;
        self.markers(p, world);
        self.hunger(p, world);
        self.spot_hover = None;
        self.el_hover = None;
        self.push = self.stack(world);
        let drag = self.drag;
        for i in (0..ELEMENTS).filter(|&i| Some(i) != drag) {
            self.element(p, world, i);
        }
        self.guides(p);
        if let Some(i) = self.drag {
            self.element(p, world, i);
        }
        self.row_hover = None;
        if self.floating() {
            self.floating_menu(p, world);
        } else {
            self.menu(p, world);
        }
        // A click anywhere else keeps the name as typed.
        if click && !self.kept {
            self.finish_naming();
        }
        self.first_run(p, world);
        if let Some((text, age)) = self.toast.take() {
            let a = p.m.spring_from(id("toast"), if age < 3.6 { 1. } else { 0. }, 5., 0.7, 0.);
            let tw = p.width(&text) + 16.;
            p.push(w / 2. - tw / 2., h - 78. + (1. - a) * 10., 1., a.clamp(0., 1.));
            p.plate(0., 0., tw, 16., NIGHT, 0.88);
            p.text(&text, 8., 4., SNOW, 1.);
            p.pop();
            if age < 4.5 {
                self.toast = Some((text, age + dt));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::view::{clock, facing, left};
    use super::*;
    use crate::motion::Motion;

    struct Rig {
        app: App,
        m: Motion,
        ptr: Pointer,
        world: World,
        size: [f32; 2],
        px: f32,
        paper: fake::Paper,
    }
    impl Rig {
        fn new(welcome: bool) -> Self {
            let world = World { pos: [-1797, 71, 799], yaw: -90., biome: Some("Cherry Grove".into()), dimension: "minecraft:overworld".into(), time: 23150 + 24000 * 13, fps: 120, eye: [-1796.5, 72.6, 799.5], ..World::default() };
            Self { app: App::new(Doc::default(), welcome), m: Motion::default(), ptr: Pointer::default(), world, size: [960., 540.], px: 2., paper: fake::Paper::default() }
        }
        fn run(&mut self, ms: u32, at: [f32; 2]) {
            for _ in 0..(ms / 8).max(1) {
                self.m.begin(0.008);
                self.app.look(0.008, false);
                self.ptr.begin(at);
                self.paper = fake::Paper::default();
                self.app.frame(&mut Painter::new(&mut self.paper, &mut self.m, &mut self.ptr, self.px, self.size), &self.world);
                assert_eq!(self.paper.depth, 0, "every clip is closed");
                self.ptr.end();
            }
        }
        fn click(&mut self, at: [f32; 2]) {
            self.run(16, at);
            self.ptr.press(at);
            self.ptr.release(at);
            self.run(32, at);
        }
        fn find(&self, text: &str) -> [f32; 2] {
            self.paper.texts.iter().rfind(|t| t.0 == text).unwrap_or_else(|| panic!("{text:?} is not drawn")).1
        }
        fn shows(&self, text: &str) -> bool {
            self.paper.texts.iter().any(|t| t.0.contains(text))
        }
    }
    const FAR: [f32; 2] = [480., 500.];

    #[test]
    fn it_opens_shows_everything_and_closes() {
        let mut r = Rig::new(false);
        r.run(500, FAR);
        assert!(r.shows("Cherry Grove, facing east") && r.shows("5:09 am") && r.shows("Day 14") && !r.shows("Daybreak"));
        r.app.opened();
        r.run(600, FAR);
        for f in FEATURES.iter().take(5) {
            assert!(r.shows(f.name), "{}", f.name);
        }
        assert!(r.app.key("key.keyboard.right.shift", false, false, "key.keyboard.right.shift"));
        assert_eq!(r.app.acts, [Act::Close]);
        r.app.closed();
        r.run(400, FAR);
        assert!(!r.shows("Waypoints") && !r.app.busy());
    }
    #[test]
    fn a_switch_turns_a_feature_on_and_undo_takes_it_back() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.run(600, FAR);
        let [x, y] = r.find("Speed");
        r.click([x + 97., y + 3.]);
        assert!(r.app.doc.on[SPEED] && r.app.sel == SPEED);
        r.run(400, FAR);
        assert!(r.shows("fps"));
        assert!(r.app.key("key.keyboard.z", true, false, ""));
        assert!(!r.app.doc.on[SPEED]);
    }
    #[test]
    fn dragging_folds_the_menu_snaps_and_is_remembered() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.run(800, FAR);
        let grab = [r.app.rects[CLOCK].unwrap()[0] + 10., 12.];
        r.run(16, grab);
        r.ptr.press(grab);
        r.run(16, grab);
        r.run(16, [400., 300.]);
        assert_eq!(r.app.drag, Some(CLOCK));
        r.run(400, [14., 300.]);
        assert!(r.app.p == 0. && r.app.open, "the menu is out of the way");
        r.ptr.release([14., 300.]);
        r.run(500, [14., 300.]);
        let place = r.app.doc.place[CLOCK];
        assert_eq!((place.anchor, place.offset[0]), ([0., 0.5], INSET));
        assert!(r.app.p == 1. && r.app.sel == CLOCK && r.app.doc.moved);
        r.app.key("key.keyboard.z", true, false, "");
        assert_eq!(r.app.doc.place[CLOCK], FEATURES[CLOCK].place);
    }
    #[test]
    fn a_drag_inside_one_slow_frame_still_counts() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.run(800, FAR);
        let [x, y, ..] = r.app.rects[COORDS].unwrap();
        r.ptr.press([x + 20., y + 8.]);
        r.ptr.release([x + 20., 300.]);
        r.run(500, [x + 20., 300.]);
        assert_eq!(r.app.doc.place[COORDS].anchor, [0., 0.5]);
        assert!(r.app.drag.is_none() && r.app.p == 1.);
    }
    #[test]
    fn things_in_a_corner_make_room_for_each_other() {
        let mut r = Rig::new(false);
        r.app.doc.on[SPEED] = true;
        r.run(600, FAR);
        let gap = |r: &Rig, a: usize, b: usize| r.app.rects[b].unwrap()[1] - r.app.rects[a].unwrap()[1] - r.app.rects[a].unwrap()[3];
        let before = gap(&r, COORDS, SPEED);
        assert!((0. ..4.).contains(&before));
        r.app.doc.val[COORDS][1] = 1;
        r.app.doc.val[COORDS][4] = 2;
        r.run(900, FAR);
        assert!((gap(&r, COORDS, SPEED) - 2.).abs() < 0.1, "pushed down, not covered");
        r.app.doc.val[COORDS] = Doc::default().val[COORDS];
        r.run(900, FAR);
        assert!((gap(&r, COORDS, SPEED) - before).abs() < 0.1, "and back again");
        (r.world.icons, r.app.doc.on[EFFECTS]) = (26., false);
        r.run(900, FAR);
        assert!((r.app.rects[CLOCK].unwrap()[1] - 32.).abs() < 0.1, "below the game's own icons");
    }
    #[test]
    fn scrolling_over_something_resizes_it() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.run(800, FAR);
        let [x, y, ..] = r.app.rects[COORDS].unwrap();
        r.ptr.turn(1.);
        r.run(32, [x + 20., y + 8.]);
        assert_eq!(r.app.doc.get(COORDS, "size"), 2);
    }
    #[test]
    fn typing_searches_enter_switches_escape_clears_then_closes() {
        let mut r = Rig::new(false);
        r.app.opened();
        "fps".chars().for_each(|c| r.app.typed(c));
        assert_eq!(r.app.sel, SPEED);
        r.run(400, FAR);
        assert!(!r.shows("Clock"));
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        assert!(r.app.doc.on[SPEED]);
        assert!(r.app.key("key.keyboard.escape", false, false, ""));
        assert!(!r.app.key("key.keyboard.escape", false, false, ""), "the second one is the game's, and closes the screen");
        "qq".chars().for_each(|c| r.app.typed(c));
        r.run(100, FAR);
        assert!(r.shows("Nothing matches"));
    }
    #[test]
    fn a_letter_as_the_menu_key_still_types() {
        let mut r = Rig::new(false);
        r.app.opened();
        assert!(!r.app.key("key.keyboard.m", false, false, "key.keyboard.m"));
        assert!(r.app.acts.is_empty());
    }
    #[test]
    fn the_first_run_previews_then_applies() {
        let mut r = Rig::new(true);
        r.app.opened();
        r.run(900, FAR);
        assert!(r.shows("Good morning") && !r.shows("fps"));
        let at = r.find("Everything");
        r.run(400, at);
        assert!(r.shows("fps") && !r.app.doc.on[SPEED], "previewed, not chosen");
        r.click(at);
        assert!(r.app.doc.on[SPEED] && !r.app.welcome && r.app.acts.contains(&Act::Close));
        r.app.closed();
        r.run(400, FAR);
        assert!(r.shows("Press Right Shift to change anything"));
    }
    #[test]
    fn arrow_keys_win_over_a_resting_mouse() {
        let mut r = Rig::new(true);
        r.app.opened();
        r.run(900, FAR);
        let at = r.find("Survival");
        r.run(200, at);
        assert!(r.app.key("key.keyboard.right", false, false, ""));
        r.run(200, at);
        assert_eq!(r.app.preset, 2);
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        assert!(r.app.doc.on[SPEED]);
    }
    #[test]
    fn leaving_the_first_run_still_gives_a_good_setup() {
        let mut r = Rig::new(true);
        r.app.opened();
        r.run(300, FAR);
        r.app.closed();
        assert_eq!(r.app.doc.on, PRESETS[1].on);
        assert!(!r.app.welcome);
    }
    #[test]
    fn nothing_worn_draws_nothing_until_you_arrange() {
        let mut r = Rig::new(false);
        r.run(400, FAR);
        assert!(r.app.rects[GEAR].is_none() && r.app.rects[EFFECTS].is_none());
        r.app.opened();
        r.run(600, FAR);
        assert!(r.app.rects[GEAR].is_some() && r.shows("400"), "shows an example to place");
    }
    #[test]
    fn every_page_draws_on_every_window() {
        for (size, px) in [([320., 240.], 1.), ([427., 240.], 3.), ([480., 270.], 4.), ([960., 540.], 2.), ([1920., 1080.], 1.)] {
            for welcome in [false, true] {
                let mut r = Rig::new(welcome);
                (r.size, r.px) = (size, px);
                r.app.opened();
                for i in 0..COUNT {
                    r.app.pick(i);
                    r.run(300, [size[0] / 2., size[1] / 2.]);
                }
            }
        }
    }
    #[test]
    fn presets_flip_one_by_one_and_undo_at_once() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.app.start_from(0);
        r.run(16, FAR);
        assert!(r.app.doc.on[GEAR] != r.app.doc.on[EFFECTS]);
        r.run(400, FAR);
        assert_eq!(r.app.doc.on, PRESETS[0].on);
        r.app.undo();
        assert_eq!(r.app.doc.on, Doc::default().on);
    }
    /// Opens the menu on the waypoints page with one spot 100 blocks ahead.
    fn with_spot() -> Rig {
        let mut r = Rig::new(false);
        r.app.mark(&World { pos: [-1697, 71, 799], ..r.world.clone() });
        r.run(600, FAR);
        r
    }
    #[test]
    fn marking_names_the_spot_and_never_twice() {
        let mut r = Rig::new(false);
        r.app.doc.on[SPOTS] = false;
        let here = r.world.clone();
        r.app.mark(&here);
        assert!(r.app.doc.on[SPOTS] && r.app.acts.contains(&Act::Save));
        assert_eq!(r.app.book.spots[0].name, "Cherry Grove");
        r.run(100, FAR);
        assert!(r.shows("Marked Cherry Grove"));
        r.app.mark(&here);
        assert_eq!(r.app.book.spots.len(), 1);
        r.run(100, FAR);
        assert!(r.shows("Already marked: Cherry Grove"));
    }
    #[test]
    fn looking_at_a_waypoint_names_it() {
        let mut r = with_spot();
        r.app.toast = None;
        r.run(400, AWAY);
        assert!(r.shows("Cherry Grove") && r.shows("100 m"), "it is straight ahead");
        r.app.book.spots[0].at.pos[2] += 60;
        r.run(600, AWAY);
        assert!(!r.shows("100 m") && !r.shows("117 m"), "now it is off to the side");
        r.app.doc.val[SPOTS][1] = 1;
        r.run(600, AWAY);
        assert!(r.shows("117 m"), "unless names always show");
        r.world.dimension = "minecraft:the_nether".into();
        r.run(100, AWAY);
        assert!(!r.shows("117 m"));
    }
    #[test]
    fn only_the_waypoint_looked_at_opens() {
        let mut r = with_spot();
        r.world.death = Some(At { pos: [-1697, 71, 801], dimension: "minecraft:overworld".into() });
        r.run(800, AWAY);
        assert!(r.shows("Cherry Grove") && !r.shows("You died here"));
    }
    #[test]
    fn a_click_renames_enter_keeps_escape_does_not() {
        let mut r = with_spot();
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        let at = r.find("Cherry Grove");
        r.click([at[0] + 4., at[1] + 3.]);
        assert!(r.app.naming.is_some());
        assert!(r.app.key("key.keyboard.backspace", true, false, ""));
        "Home base".chars().for_each(|c| r.app.typed(c));
        assert!(r.app.query.is_empty(), "typing went to the name");
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        assert_eq!(r.app.book.spots[0].name, "Home base");
        r.run(100, FAR);
        let at = r.find("Home base");
        r.click([at[0] + 4., at[1] + 3.]);
        r.app.typed('!');
        assert!(r.app.key("key.keyboard.escape", false, false, ""));
        assert_eq!(r.app.book.spots[0].name, "Home base");
        r.click([at[0] + 4., at[1] + 3.]);
        r.app.typed('2');
        r.run(16, FAR);
        r.click(r.find("Show name"));
        assert_eq!(r.app.book.spots[0].name, "Home base2", "clicking elsewhere keeps it");
        r.app.undo();
        assert_eq!(r.app.book.spots[0].name, "Home base");
    }
    #[test]
    fn a_waypoint_can_be_recoloured_removed_and_brought_back() {
        let mut r = with_spot();
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        let [x, y] = r.find("Cherry Grove");
        let ink = r.app.book.spots[0].ink;
        r.click([x - 10., y + 4.]);
        assert_eq!(r.app.book.spots[0].ink, ink + 1);
        r.run(300, [x + 2., y + 4.]);
        let [x, y] = r.find("Remove");
        r.click([x + 8., y + 4.]);
        assert!(r.app.book.spots.is_empty());
        assert!(r.app.key("key.keyboard.z", true, false, ""));
        assert_eq!(r.app.book.spots.len(), 1);
    }
    #[test]
    fn the_button_marks_where_you_stand() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        assert!(r.shows("No waypoints in this world yet."));
        let [x, y] = r.find("Mark this spot");
        r.click([x + 5., y + 4.]);
        assert_eq!(r.app.book.spots[0].at.pos, r.world.pos);
    }
    #[test]
    fn the_last_death_stays_until_you_are_back() {
        let mut r = Rig::new(false);
        let grave = At { pos: [-1797 + 61, 71, 799], dimension: "minecraft:overworld".into() };
        r.world.death = Some(grave.clone());
        r.app.tick(&r.world);
        r.run(800, AWAY);
        assert!(r.shows("You died here") && r.shows("61 m"));
        (r.world.eye, r.world.dead) = ([-1735.5, 72.6, 799.5], true);
        r.app.tick(&r.world);
        assert_eq!(r.app.book.settled, None, "dying there is not going back");
        r.world.dead = false;
        r.app.tick(&r.world);
        assert_eq!(r.app.book.settled, None, "just respawned, and the game has not moved them yet");
        (0..100).for_each(|_| r.app.tick(&r.world));
        assert_eq!(r.app.book.settled, Some(grave));
        r.world.eye = [-1796.5, 72.6, 799.5];
        r.run(400, AWAY);
        assert!(!r.shows("You died here"));
        r.world.dead = true;
        r.app.tick(&r.world);
        r.world.dead = false;
        r.run(400, AWAY);
        assert!(r.shows("You died here"), "the same place again");
        r.world.death = Some(At { pos: [0, 10, 0], dimension: "minecraft:the_nether".into() });
        assert!(r.app.death(&r.world).is_some(), "a new death is marked again");
        r.app.opened();
        r.app.pick(DEATH);
        r.run(400, FAR);
        assert!(r.shows("in the Nether"));
    }
    #[test]
    fn zoom_eases_in_and_back_to_exactly_normal() {
        let mut app = App::new(Doc::default(), false);
        app.look(0.008, true);
        assert!(app.zoomed() && app.fov(70.) > 60., "it does not jump");
        (0..200).for_each(|_| app.look(0.008, true));
        assert!((app.zoom[0] - 4.).abs() < 0.01);
        let want = ((35_f32.to_radians()).tan() / 4.).atan().to_degrees() * 2.;
        assert!((app.fov(70.) - want).abs() < 0.05);
        let turn = |s: f64| (s * 0.6 + 0.2).powi(3);
        assert!((turn(app.sensitivity(0.5)) * 4. / turn(0.5) - 1.).abs() < 0.01);
        (0..300).for_each(|_| app.look(0.008, false));
        assert_eq!((app.fov(70.), app.sensitivity(0.5)), (70., 0.5));
        app.doc.val[ZOOM][2] = 0;
        app.look(0.008, true);
        assert_eq!(app.zoom[0], 4.);
        app.doc.on[ZOOM] = false;
        app.look(0.008, true);
        assert!(!app.zoomed());
    }
    #[test]
    fn the_wheel_changes_the_zoom_within_its_limits() {
        let mut app = App::new(Doc::default(), false);
        (0..30).for_each(|_| app.zoom_by(true));
        assert_eq!(app.doc.get(ZOOM, "by"), 10);
        (0..30).for_each(|_| app.zoom_by(false));
        assert_eq!(app.doc.get(ZOOM, "by"), 2);
    }
    #[test]
    fn hidden_hunger_shows_only_with_a_food_bar() {
        let mut r = Rig::new(false);
        let bars = |r: &Rig| r.paper.fills.iter().filter(|f| f.0[1] == 499. && f.1 & 0xFF_FFFF == AMBER).map(|f| f.0[2]).collect::<Vec<_>>();
        r.run(400, AWAY);
        assert!(bars(&r).is_empty());
        r.world.food = Some(Food { level: 14, saturation: 10., gain: Some((19, 16.)) });
        r.run(1500, AWAY);
        let got = bars(&r);
        assert!(got.len() == 2 && (got[0] - 64.8).abs() < 0.6 && (got[1] - 40.5).abs() < 0.6, "{got:?}");
    }
    #[test]
    fn people_coming_from_0_1_hear_the_news_once() {
        let mut r = Rig::new(false);
        r.app.doc = Doc::read("moved=1\n");
        r.app.enter(Book::default());
        r.run(1000, AWAY);
        assert!(r.shows("New: keystrokes, clear fog and more. Press Right Shift"));
        assert_eq!(Doc::read(&r.app.doc.write()).seen, NEWS);
    }
    #[test]
    fn another_world_has_its_own_waypoints() {
        let mut r = with_spot();
        r.app.enter(Book::default());
        assert!(r.app.book.spots.is_empty());
        r.app.undo();
        assert!(r.app.book.spots.is_empty(), "undo never brings back another world's");
    }
    /// The compass strip's texts, left to right.
    fn strip(r: &Rig) -> Vec<String> {
        let names = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
        let mut on: Vec<_> = r.paper.texts.iter().filter(|t| t.1[1] < 24. && names.contains(&t.0.as_str())).collect();
        on.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        on.into_iter().map(|t| t.0.clone()).collect()
    }
    #[test]
    fn the_compass_turns_with_you() {
        let mut r = Rig::new(false);
        r.app.doc.on[COMPASS] = true;
        r.world.yaw = -90.;
        r.run(800, AWAY);
        assert_eq!(strip(&r), ["NE", "E", "SE"]);
        let x = r.find("E")[0];
        assert!((x + 2.5 - 480.).abs() < 1.5, "east is in the middle: {x}");
        r.world.yaw = 180.;
        r.run(100, AWAY);
        assert_eq!(strip(&r), ["NW", "N", "NE"]);
        r.world.bars = 19.;
        r.run(800, AWAY);
        assert!(r.find("N")[1] > 24., "boss bars push it down");
    }
    #[test]
    fn the_compass_points_at_waypoints_and_keeps_the_last_death_in_view() {
        let mut r = with_spot();
        r.app.doc.on[COMPASS] = true;
        r.world.yaw = -90.;
        let gems = |r: &Rig, c: u32| r.paper.fills.iter().filter(|f| f.1 & 0xFF_FFFF == c && f.0[1] < 34.).map(|f| f.0[0] + f.0[2] / 2.).collect::<Vec<_>>();
        let ink = INKS[usize::from(r.app.book.spots[0].ink)];
        r.run(800, AWAY);
        assert!(gems(&r, ink).iter().any(|x| (x - 480.).abs() < 1.5), "straight ahead");
        r.world.yaw = 90.;
        r.world.death = Some(At { pos: [-1697, 71, 799], dimension: "minecraft:overworld".into() });
        r.run(100, AWAY);
        assert!(gems(&r, EMBER).iter().any(|x| (x - 480.).abs() > 75.), "behind you, so at an end");
    }
    #[test]
    fn supplies_say_what_is_left() {
        let mut r = Rig::new(false);
        r.app.doc.on[SUPPLIES] = true;
        (r.world.supplies, r.world.free) = (vec![Supply { item: 0, count: 412 }, Supply { item: 1, count: 0 }], 7);
        r.run(800, AWAY);
        assert!(r.shows("412") && r.shows("7 free"));
        assert_eq!(r.paper.texts.iter().find(|t| t.0 == "0").unwrap().2 & 0xFF_FFFF, EMBER, "out of arrows");
        r.world.free = 0;
        r.run(50, AWAY);
        assert!(r.shows("Full"));
    }
    #[test]
    fn pickups_add_up_and_leave() {
        let mut r = Rig::new(false);
        r.app.picked(3, "Oak Log".into(), 2);
        r.run(400, AWAY);
        assert!(r.shows("+2") && r.shows("Oak Log"));
        r.app.picked(3, "Oak Log".into(), 5);
        r.app.picked(4, "Dirt".into(), 1);
        r.run(400, AWAY);
        assert!(r.shows("+7") && r.shows("+1") && r.app.feed.len() == 2);
        r.run(6000, AWAY);
        assert!(r.app.feed.is_empty() && !r.shows("Dirt") && !r.shows("Cobblestone"), "and no sample either");
        (0..20).for_each(|i| r.app.picked(i, "Thing".into(), 1));
        assert_eq!(r.app.feed.iter().filter(|p| p.age == 0.).count(), PICKED);
    }
    #[test]
    fn an_empty_panel_never_shows_its_sample_while_playing() {
        let mut r = Rig::new(false);
        r.world.gear = vec![Gear { left: 33, max: 100 }];
        r.run(800, AWAY);
        assert!(r.shows("33"));
        r.world.gear.clear();
        for _ in 0..30 {
            r.run(16, AWAY);
            assert!(!r.shows("400") && !r.shows("1200"));
        }
    }
    #[test]
    fn fullbright_comes_up_smoothly_even_on_servers() {
        let mut app = App::new(Doc::default(), false);
        assert_eq!(app.glow(0.016), 0.);
        app.press(BRIGHT);
        let first = app.glow(0.016);
        assert!(first > 0. && first < 0.1);
        (0..40).for_each(|_| _ = app.glow(0.016));
        assert_eq!(app.glow(0.016), 1.);
        assert_eq!(app.toast.as_ref().unwrap().0, "Fullbright on");
        app.press(BRIGHT);
        (0..40).for_each(|_| _ = app.glow(0.016));
        assert_eq!(app.glow(0.016), 0.);
        assert_eq!(app.toast.as_ref().unwrap().0, "Fullbright off");
    }
    #[test]
    fn a_waypoint_can_be_typed_in_and_added() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        let [x, y] = r.find("X");
        r.click([x + 2., y + 3.]);
        assert_eq!(r.app.xyz_at, Some(0));
        "-1-2a9000000".chars().for_each(|c| r.app.typed(c));
        assert_eq!(r.app.xyz[0], "-12900000", "only digits, and a minus only first");
        assert!(r.app.key("key.keyboard.backspace", false, false, ""));
        assert_eq!(r.app.xyz[0], "-1290000");
        for _ in 0..10 {
            r.app.key("key.keyboard.backspace", false, false, "");
        }
        assert!(r.app.key("key.keyboard.tab", false, false, ""));
        assert_eq!(r.app.xyz_at, Some(1));
        "-194445".chars().for_each(|c| r.app.typed(c));
        assert_eq!(r.app.xyz[1], "-19444", "a Y has five digits at most");
        assert!(r.app.xyz_bad(1), "and -19444 is below any world");
        for _ in 0..5 {
            r.app.key("key.keyboard.backspace", false, false, "");
        }
        "-42".chars().for_each(|c| r.app.typed(c));
        r.app.key("key.keyboard.tab", false, false, "");
        assert_eq!(r.app.xyz_at, Some(2));
        r.app.key("key.keyboard.tab", false, false, "");
        assert_eq!(r.app.xyz_at, Some(0), "tab goes round");
        assert!(r.app.key("key.keyboard.escape", false, false, ""));
        assert_eq!(r.app.xyz_at, None);
        assert_eq!(r.app.xyz, ["", "-42", ""]);
        // Fill all three properly, then add.
        assert!(r.app.paste(Some("-19444 -42 -10739")));
        r.run(400, FAR);
        let [ax, ay] = r.find("Add waypoint");
        r.click([ax + 4., ay + 4.]);
        assert_eq!(r.app.book.spots.len(), 1);
        let spot = r.app.book.spots[0].clone();
        assert_eq!((spot.at.pos, spot.name.as_str(), spot.at.dimension.as_str()), ([-19444, -42, -10739], "Spot", "minecraft:overworld"));
        assert_eq!((r.app.xyz[0].as_str(), r.app.xyz_at), ("", None));
        assert!(r.app.doc.on[SPOTS] && r.app.acts.contains(&Act::Save));
        r.app.undo();
        assert!(r.app.book.spots.is_empty());
    }
    #[test]
    fn the_paste_button_fills_the_fields_and_enter_adds_them() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        r.app.clip = Some("X: -19444, Y: -42, Z: -10739".into());
        r.run(16, FAR);
        let [x, y] = r.find("Paste");
        r.click([x + 4., y + 3.]);
        assert_eq!(r.app.xyz, ["-19444", "-42", "-10739"]);
        assert_eq!(r.app.xyz_at, Some(2));
        r.world.dimension = "minecraft:the_nether".into();
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        r.run(16, FAR);
        let spot = r.app.book.spots.last().unwrap().clone();
        assert_eq!((spot.at.pos, spot.at.dimension.as_str()), ([-19444, -42, -10739], "minecraft:the_nether"));
        assert!(r.shows("Marked Spot"));
        // Junk on the clipboard leaves the fields alone.
        r.app.clip = Some("nothing here".into());
        r.run(16, FAR);
        let [x, y] = r.find("Paste");
        r.click([x + 4., y + 3.]);
        assert!(r.app.xyz.iter().all(String::is_empty));
        // Two numbers fill X and Y, which is not enough to add.
        assert!(r.app.paste(Some("120 -60")));
        assert_eq!(r.app.xyz, ["120", "-60", ""]);
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        r.run(300, FAR);
        assert_eq!(r.app.book.spots.len(), 1);
        assert!(!r.shows("Add waypoint"));
    }
    #[test]
    fn coordinates_out_of_reach_cannot_be_added() {
        let mut r = Rig::new(false);
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        r.app.paste(Some("30000001 -4097 1"));
        assert!(r.app.xyz_bad(0) && r.app.xyz_bad(1) && !r.app.xyz_bad(2));
        assert_eq!(r.app.xyz_value(), None);
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        r.run(300, FAR);
        assert!(r.app.book.spots.is_empty() && !r.shows("Add waypoint"));
        assert!(r.app.paste(Some("30000000 -4096 1")));
        r.run(300, FAR);
        assert!(r.shows("Add waypoint"));
    }
    #[test]
    fn adding_where_one_already_is_says_so_and_keeps_the_numbers() {
        let mut r = Rig::new(false);
        r.app.mark(&r.world.clone());
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        assert!(r.app.paste(Some("-1799 71 799")));
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        r.run(100, FAR);
        assert_eq!(r.app.book.spots.len(), 1);
        assert!(r.shows("Already marked: Cherry Grove"));
        assert_eq!(r.app.xyz[0], "-1799", "left in the field to fix");
    }
    #[test]
    fn clipboard_text_can_be_pasted_into_a_name() {
        let mut r = with_spot();
        r.app.opened();
        r.app.pick(SPOTS);
        r.run(800, FAR);
        let at = r.find("Cherry Grove");
        r.click([at[0] + 4., at[1] + 3.]);
        assert!(r.app.paste(Some(" near spawn")));
        assert_eq!(r.app.naming.as_ref().unwrap().1, "Cherry Grove near spawn");
        assert!(r.app.paste(Some(" and a very long tail that will not fit")));
        assert_eq!(r.app.naming.as_ref().unwrap().1.chars().count(), MAX_NAME);
        assert!(!r.app.paste(None));
    }
    #[test]
    fn keys_have_readable_names() {
        assert_eq!(["key.keyboard.right.shift", "key.keyboard.b", "key.mouse.middle"].map(key_label), ["Right Shift", "B", "Mouse Middle"]);
    }
    #[test]
    fn times_read_like_people_say_them() {
        assert_eq!((clock(0, false), clock(0, true)), ("6:00 am".into(), "6:00".into()));
        assert_eq!((clock(6000, false), clock(18000, false)), ("12:00 pm".into(), "12:00 am".into()));
        assert_eq!((left(20), left(0), left(1199), left(-1), left(72000)), ("0:01".into(), "0:00".into(), "1:00".into(), "\u{221e}".into(), "1:00:00".into()));
        assert_eq!((facing(0.), facing(180.), facing(-180.), facing(-90.), facing(725.)), ("south", "north", "north", "east", "south"));
    }


    fn floating() -> Rig {
        let mut r = Rig::new(false);
        let idx = FEATURES[SETTINGS].opts.iter().position(|o| o.key == "style").unwrap();
        r.app.doc.val[SETTINGS][idx] = 1;
        r
    }
    #[test]
    fn the_floating_menu_shows_six_panels_and_a_click_toggles() {
        let mut r = floating();
        r.app.opened();
        r.run(1400, FAR);
        for p in PANELS.iter() {
            assert!(r.shows(p.title), "{}", p.title);
        }
        assert!(r.shows("Coordinates") && r.shows("Hidden hunger"));
        let at = r.find("Compass");
        r.click([at[0] + 4., at[1] + 3.]);
        r.run(200, FAR);
        assert!(r.app.doc.on[COMPASS]);
        assert!(r.app.cues.iter().any(|c| c.0 == Cue::On), "a note for the new module: {:?}", r.app.cues);
        assert!(r.app.sounds.is_empty(), "the floating style does not play the game's sounds");
        assert!(r.app.key("key.keyboard.z", true, false, ""));
        assert!(!r.app.doc.on[COMPASS]);
        assert!(r.app.cues.iter().any(|c| c.0 == Cue::Undo));
    }
    #[test]
    fn right_click_opens_the_options_and_a_click_inside_them_is_their_own() {
        let mut r = floating();
        r.app.opened();
        r.run(1400, FAR);
        let at = r.find("Armor and tools");
        r.run(100, at);
        r.app.right_click();
        r.run(80, at);
        let pi = panel_of(GEAR);
        assert_eq!(r.app.doc.panes[pi].open, GEAR as i16);
        r.run(700, at);
        let at = r.find("Percent");
        r.click([at[0] + 3., at[1] + 3.]);
        r.run(100, FAR);
        assert_eq!(r.app.doc.get(GEAR, "show"), 1);
        assert!(r.app.doc.on[GEAR], "the module itself was not turned off");
    }
    #[test]
    fn floating_search_folds_what_does_not_match_and_enter_toggles_the_best() {
        let mut r = floating();
        r.app.opened();
        r.run(1400, FAR);
        "armor".chars().for_each(|c| r.app.typed(c));
        r.run(900, FAR);
        assert!(r.shows("Armor") && r.shows("tools"), "the matched letters are drawn, so the name comes in pieces");
        assert!(!r.shows("Clock"), "rows that do not match fold away");
        assert!(r.app.key("key.keyboard.enter", false, false, ""));
        assert!(!r.app.doc.on[GEAR]);
        assert!(r.app.key("key.keyboard.escape", false, false, ""));
        r.run(900, FAR);
        assert!(r.app.query.is_empty() && r.shows("Clock"));
        "zzz".chars().for_each(|c| r.app.typed(c));
        r.run(600, FAR);
        assert!(r.shows("Nothing matches"));
    }
    #[test]
    fn floating_headers_fold_and_drag_and_are_remembered() {
        let mut r = floating();
        r.app.opened();
        r.run(1400, FAR);
        let at = r.find("Action");
        r.click([at[0] + 4., at[1] + 3.]);
        r.run(600, FAR);
        assert!(r.app.doc.panes[PANEL_ACTION].folded && r.app.doc.panes[PANEL_ACTION].placed);
        let at = r.find("Daybreak");
        let before = r.app.doc.panes[PANEL_DAYBREAK];
        r.run(100, [at[0] + 3., at[1] + 3.]);
        r.ptr.press([at[0] + 3., at[1] + 3.]);
        r.run(16, [at[0] + 3., at[1] + 3.]);
        r.run(16, [at[0] - 60., at[1] + 90.]);
        r.run(16, [at[0] - 120., at[1] + 150.]);
        r.ptr.release([at[0] - 120., at[1] + 150.]);
        r.run(400, [at[0] - 120., at[1] + 150.]);
        let after = r.app.doc.panes[PANEL_DAYBREAK];
        assert!(after.placed && (after.x != before.x || after.y != before.y), "{before:?} -> {after:?}");
    }
    #[test]
    fn a_floating_preset_flips_everything_in_one_undo_step() {
        let mut r = floating();
        r.app.opened();
        r.run(1400, FAR);
        let at = r.find("Settings");
        r.click([at[0] + 4., at[1] + 3.]);
        r.run(800, FAR);
        let at = r.find("Minimal");
        r.click([at[0] + 4., at[1] + 3.]);
        r.run(1200, FAR);
        assert_eq!(r.app.doc.on, PRESETS[0].on);
        assert!(r.app.key("key.keyboard.z", true, false, ""));
        assert_eq!(r.app.doc.on, Doc::default().on);
    }
    #[test]
    fn every_floating_drawer_draws_on_every_window() {
        for (size, px) in [([320., 240.], 1.), ([427., 240.], 3.), ([480., 270.], 4.), ([960., 540.], 2.), ([1920., 1080.], 1.)] {
            let mut r = floating();
            (r.size, r.px) = (size, px);
            r.app.opened();
            let mid = [size[0] / 2., size[1] / 2.];
            r.run(400, mid);
            for pi in 0..PANEL_COUNT {
                for &f in PANELS[pi].ids {
                    r.app.doc.panes[pi].open = f as i16;
                    r.run(120, mid);
                }
                r.app.doc.panes[pi].open = -1;
            }
            let idx = FEATURES[SETTINGS].opts.iter().position(|o| o.key == "motion").unwrap();
            r.app.doc.val[SETTINGS][idx] = 1;
            r.run(120, mid);
        }
    }
}
