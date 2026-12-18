//! The menu, the things on screen and the first-run card. No game calls: it reads a `World` and draws on a `Painter`.
use crate::doc::Doc;
use crate::features::*;
use crate::motion::{Id, id, lerp, nth, out_cubic};
use crate::paint::*;
use crate::sky::{self, Sky, switch};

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
    Bind(String),
    ResetKey,
    Save,
}

const HEAD: f32 = 36.;
const LIST: f32 = 144.;
const INSET: f32 = 6.;
const ROW: Id = id("row");
const OPT: Id = id("opt");
const EL: Id = id("element");
const SAMPLE_GEAR: [(&str, Gear); 2] = [("item/diamond_chestplate", Gear { left: 400, max: 500 }), ("item/diamond_pickaxe", Gear { left: 1200, max: 1500 })];

pub struct App {
    pub doc: Doc,
    undo: Vec<Doc>,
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
    /// How far each element makes room for the ones before it in its corner.
    push: [f32; ELEMENTS],
    guide: [Option<f32>; 2],
    guide_at: [f32; 2],
    row_hover: Option<usize>,
    el_hover: Option<usize>,
    typed: f32,
    pub binding: bool,
    pub key_label: String,
    pub key_changed: bool,
    toast: Option<(String, f32)>,
    jobs: Vec<(f32, usize, bool)>,
    pub acts: Vec<Act>,
    pub sounds: Vec<Snd>,
}

impl App {
    pub fn new(doc: Doc, welcome: bool) -> Self {
        Self {
            doc, undo: Vec::new(), open: false, p: 0., welcome, card: false, wp: 0., preset: 1, sel: COORDS, sel_t: 9., dir: 1., query: String::new(),
            scroll: [0.; 2], bar: 0., reveal: None, drag: None, grab: [0.; 2], from: [0.; 2], before: doc, rects: [None; ELEMENTS], push: [0.; ELEMENTS],
            guide: [None; 2], guide_at: [0.; 2], row_hover: None, el_hover: None, typed: 9., binding: false, key_label: "Right Shift".into(),
            key_changed: false, toast: None, jobs: Vec::new(), acts: Vec::new(), sounds: Vec::new(),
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
    fn play(&mut self, s: Snd) {
        self.sounds.push(s);
    }
    fn remember(&mut self, before: Doc) {
        if before != self.doc {
            self.undo.push(before);
            if self.undo.len() > 50 {
                self.undo.remove(0);
            }
        }
    }
    fn change(&mut self, f: impl FnOnce(&mut Doc)) {
        let before = self.doc;
        f(&mut self.doc);
        self.remember(before);
    }
    fn undo(&mut self) {
        if let Some(doc) = self.undo.pop() {
            self.doc = doc;
            self.jobs.clear();
            self.play(Snd::Off);
        }
    }
    fn flip(&mut self, i: usize) {
        self.change(|d| d.on[i] = !d.on[i]);
        self.play(if self.doc.on[i] { Snd::On } else { Snd::Off });
    }
    fn pick(&mut self, i: usize) {
        if i != self.sel {
            self.dir = if i > self.sel { 1. } else { -1. };
            (self.sel, self.sel_t, self.scroll[1], self.binding) = (i, 0., 0., false);
        }
    }
    fn shown(&self, i: usize) -> bool {
        if self.welcome { PRESETS[self.preset].on[i] } else { self.doc.on[i] }
    }

    // ---- What the game tells us ------------------------------------------
    pub fn opened(&mut self) {
        (self.query, self.binding, self.drag, self.typed) = (String::new(), false, None, 9.);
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
        (self.open, self.drag, self.binding, self.guide) = (false, None, false, [None; 2]);
        self.acts.push(Act::Save);
    }
    pub fn typed(&mut self, c: char) {
        if self.open && !self.binding && !c.is_control() && (c != ' ' || !self.query.is_empty()) && self.query.chars().count() < 24 {
            self.query.push(c);
            self.searched();
        }
    }
    fn searched(&mut self) {
        (self.typed, self.scroll[0]) = (0., 0.);
        if let Some(&first) = find(&self.query).first() && !self.query.trim().is_empty() {
            self.pick(first);
        }
    }
    /// A key went down over our screen. Returns whether it was ours; the game closes the screen on Escape itself.
    pub fn key(&mut self, key: &str, ctrl: bool, repeat: bool, menu_key: &str) -> bool {
        let name = key.strip_prefix("key.keyboard.").unwrap_or(key);
        if self.binding {
            if !repeat {
                self.binding = false;
                if name != "escape" {
                    self.acts.push(Act::Bind(key.to_owned()));
                    self.play(Snd::On);
                }
            }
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
        match name {
            "z" if ctrl => self.undo(),
            "escape" if !self.query.is_empty() => {
                self.query.clear();
                self.typed = 0.;
            }
            "backspace" => {
                if ctrl { self.query.clear() } else { _ = self.query.pop() }
                self.searched();
            }
            "down" | "up" => {
                let found = find(&self.query);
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
            "enter" | "keypad.enter" if !repeat && !FEATURES[self.sel].fixed && find(&self.query).contains(&self.sel) => self.flip(self.sel),
            _ => return false,
        }
        true
    }
    fn choose(&mut self, i: usize) {
        self.doc.on = PRESETS[i].on;
        (self.welcome, self.card) = (false, false);
        self.undo.clear();
        self.play(Snd::On);
        self.toast = Some((format!("Press {} to change anything", self.key_label), 0.));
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
            self.play(Snd::Step(i as u8));
        }
        self.p = Self::go(p, self.p, self.open && self.drag.is_none(), 0.28, 0.16);
        self.wp = Self::go(p, self.wp, self.card, 0.34, 0.16);
        let (w, h) = (p.w, p.h);
        p.fill(0., 0., w, h, INK, 0.22 * out_cubic(self.p.max(self.wp)));
        self.el_hover = None;
        self.push = self.stack(world.icons);
        let drag = self.drag;
        for i in (0..ELEMENTS).filter(|&i| Some(i) != drag) {
            self.element(p, world, i);
        }
        self.guides(p);
        if let Some(i) = self.drag {
            self.element(p, world, i);
        }
        self.row_hover = None;
        self.menu(p, world);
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
            let world = World { pos: [-1797, 71, 799], yaw: -90., biome: Some("Cherry Grove".into()), dimension: "minecraft:overworld".into(), time: 23150 + 24000 * 13, fps: 120, ..World::default() };
            Self { app: App::new(Doc::default(), welcome), m: Motion::default(), ptr: Pointer::default(), world, size: [960., 540.], px: 2., paper: fake::Paper::default() }
        }
        fn run(&mut self, ms: u32, at: [f32; 2]) {
            for _ in 0..(ms / 8).max(1) {
                self.m.begin(0.008);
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
        for f in &FEATURES {
            assert!(r.shows(f.name), "{}", f.name);
        }
        assert!(r.app.key("key.keyboard.right.shift", false, false, "key.keyboard.right.shift"));
        assert_eq!(r.app.acts, [Act::Close]);
        r.app.closed();
        r.run(400, FAR);
        assert!(!r.shows("Settings") && !r.app.busy());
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
    #[test]
    fn times_read_like_people_say_them() {
        assert_eq!((clock(0, false), clock(0, true)), ("6:00 am".into(), "6:00".into()));
        assert_eq!((clock(6000, false), clock(18000, false)), ("12:00 pm".into(), "12:00 am".into()));
        assert_eq!((left(20), left(0), left(1199), left(-1), left(72000)), ("0:01".into(), "0:00".into(), "1:00".into(), "\u{221e}".into(), "1:00:00".into()));
        assert_eq!((facing(0.), facing(180.), facing(-180.), facing(-90.), facing(725.)), ("south", "north", "north", "east", "south"));
    }
}
