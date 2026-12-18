//! The player's choices: values, undo, and the file they live in. No game calls.
use crate::features::{COUNT, FEATURES, Kind, LATER, MAX_OPTS, PANEL_COUNT, PANELS, Place};
use std::{fmt::Write, io, path::Path};

/// Goes up when a version brings something worth a hint.
pub const NEWS: u8 = 4;

/// One floating panel: where it was dragged, whether its body is folded, and which module's options are open (-1 none).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pane {
    pub placed: bool,
    pub x: f32,
    pub y: f32,
    pub folded: bool,
    pub open: i16,
}
impl Default for Pane {
    fn default() -> Self {
        Self { placed: false, x: 0., y: 0., folded: false, open: -1 }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Doc {
    pub on: [bool; COUNT],
    pub val: [[i16; MAX_OPTS]; COUNT],
    pub place: [Place; COUNT],
    /// The player has moved something, so the hint has done its job.
    pub moved: bool,
    /// The last `NEWS` the player was told about.
    pub seen: u8,
    /// The floating menu's panels and the order they stack in.
    pub panes: [Pane; PANEL_COUNT],
    pub order: [u8; PANEL_COUNT],
}
impl Default for Doc {
    fn default() -> Self {
        let mut doc = Self { on: [false; COUNT], val: [[0; MAX_OPTS]; COUNT], place: [FEATURES[0].place; COUNT], moved: false, seen: NEWS, panes: [Pane::default(); PANEL_COUNT], order: std::array::from_fn(|i| i as u8) };
        for (i, f) in FEATURES.iter().enumerate() {
            doc.on[i] = f.on;
            doc.reset(i);
        }
        doc
    }
}
impl Doc {
    pub fn get(&self, feature: usize, key: &str) -> i16 {
        FEATURES[feature].opts.iter().position(|o| o.key == key).map_or(0, |i| self.val[feature][i])
    }
    pub fn is(&self, feature: usize, key: &str) -> bool {
        self.get(feature, key) != 0
    }
    pub fn reset(&mut self, i: usize) {
        self.place[i] = FEATURES[i].place;
        for (v, o) in self.val[i].iter_mut().zip(FEATURES[i].opts) {
            *v = o.default;
        }
    }
    pub fn changed(&self, i: usize) -> bool {
        let mut fresh = *self;
        fresh.reset(i);
        fresh != *self
    }
    pub fn write(&self) -> String {
        let mut out = String::from("# Daybreak settings. Change them in game: press Right Shift.\n");
        let _ = writeln!(out, "moved={}\nseen={}", u8::from(self.moved), self.seen);
        for (i, f) in FEATURES.iter().enumerate() {
            if !f.fixed {
                let Place { anchor: [a, b], offset: [x, y] } = self.place[i];
                let _ = writeln!(out, "{}.on={}\n{}.place={a} {b} {x} {y}", f.key, u8::from(self.on[i]), f.key);
            }
            for (o, v) in f.opts.iter().zip(self.val[i]) {
                if o.kind.stored() {
                    let _ = writeln!(out, "{}.{}={v}", f.key, o.key);
                }
            }
        }
        let order = self.order.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        let _ = writeln!(out, "ui.order={order}");
        for (i, p) in PANELS.iter().zip(&self.panes) {
            let _ = writeln!(out, "ui.{}={} {} {} {} {}", i.key, u8::from(p.placed), p.x, p.y, u8::from(p.folded), p.open);
        }
        out
    }
    /// Reads what it understands and keeps the default for the rest, so an old, new or hand-edited file still loads.
    pub fn read(text: &str) -> Self {
        // Files from before 0.2 do not say.
        let mut doc = Self { seen: 1, ..Self::default() };
        LATER.into_iter().for_each(|i| doc.on[i] = false);
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            if key == "moved" {
                doc.moved = value == "1";
            }
            if key == "seen" {
                doc.seen = value.parse().unwrap_or(NEWS);
            }
            if let Some(rest) = key.trim().strip_prefix("ui.") {
                if rest == "order" {
                    let n: Vec<u8> = value.split(' ').filter_map(|n| n.parse().ok()).collect();
                    if n.len() == PANEL_COUNT && (0..PANEL_COUNT as u8).all(|k| n.contains(&k)) {
                        doc.order = std::array::from_fn(|k| n[k]);
                    }
                } else if let Some(pi) = PANELS.iter().position(|p| p.key == rest) {
                    let n: Vec<f32> = value.split(' ').filter_map(|n| n.parse().ok()).filter(|n: &f32| n.is_finite()).collect();
                    if let [placed, x, y, folded, open] = n[..] {
                        let want = open as i16;
                        let open = if want >= 0 && PANELS[pi].ids.contains(&(want as usize)) { want } else { -1 };
                        doc.panes[pi] = Pane { placed: placed != 0., x, y, folded: folded != 0., open };
                    }
                }
                continue;
            }
            let Some((f, key)) = key.trim().split_once('.') else { continue };
            let Some(i) = FEATURES.iter().position(|k| k.key == f) else { continue };
            match key {
                "on" if !FEATURES[i].fixed => doc.on[i] = value == "1",
                "place" => {
                    let n: Vec<f32> = value.split(' ').filter_map(|n| n.parse().ok()).filter(|n: &f32| n.is_finite()).collect();
                    if let [a, b, x, y] = n[..] && [a, b].iter().all(|v| [0., 0.5, 1.].contains(v)) {
                        doc.place[i] = Place { anchor: [a, b], offset: [x, y] };
                    }
                }
                _ => {
                    let Some(n) = FEATURES[i].opts.iter().position(|o| o.key == key) else { continue };
                    let Ok(v) = value.parse::<i16>() else { continue };
                    let ok = match FEATURES[i].opts[n].kind {
                        Kind::Toggle => (0..=1).contains(&v),
                        Kind::Pick(items) => (0..items.len() as i16).contains(&v),
                        Kind::Range { min, max, step, .. } => (min..=max).contains(&v) && (v - min) % step == 0,
                        Kind::Ink => (0..crate::paint::INKS.len() as i16).contains(&v),
                        Kind::Key(_) | Kind::Presets | Kind::Spots | Kind::Death => false,
                    };
                    if ok {
                        doc.val[i][n] = v;
                    }
                }
            }
        }
        doc
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        crate::spots::write_whole(path, &self.write())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::*;
    #[test]
    fn what_is_saved_comes_back() {
        let mut doc = Doc { moved: true, ..Doc::default() };
        doc.on[SPEED] = true;
        doc.on[CLOCK] = false;
        doc.val[GEAR][1] = 25;
        doc.place[COORDS] = Place { anchor: [0.5, 1.], offset: [-12.5, 40.] };
        assert_eq!(Doc::read(&doc.write()), doc);
    }
    #[test]
    fn a_broken_file_never_breaks_the_mod() {
        let text = "gear.warn=9999\ngear.warn=3\ncoords.ink=-4\ncoords.place=7 0 NaN\nnope.on=1\nclock.on\n=\nmenu.on=0\nclock.size=2";
        let mut want = Doc { seen: 1, ..Doc::default() };
        LATER.into_iter().for_each(|i| want.on[i] = false);
        want.val[CLOCK][4] = 2;
        assert_eq!(Doc::read(text), want);
    }
    #[test]
    fn settings_from_0_1_gain_the_new_features_and_keep_the_old_choices() {
        let doc = Doc::read("moved=1\ncoords.on=0\ncoords.place=0 0 6 6\nclock.h24=1\nmenu.blur=3\n");
        assert!(!doc.on[COORDS] && doc.is(CLOCK, "h24") && doc.moved && doc.get(SETTINGS, "blur") == 3);
        assert!(doc.on[HUNGER] && doc.on[SPOTS] && doc.on[DEATH] && doc.on[ZOOM]);
        assert!(doc.seen < NEWS);
        assert_eq!(Doc::read(&Doc::default().write()).seen, NEWS);
    }
    #[test]
    fn an_update_never_puts_something_new_on_the_screen() {
        let old = "seen=2\nmoved=1\ncoords.on=1\nzoom.on=1\n";
        assert!(LATER.into_iter().all(|i| !Doc::read(old).on[i]));
        assert!(Doc::default().on[PICKS], "a first install has them");
        assert!(Doc::read("seen=2\ncompass.on=1\n").on[COMPASS], "a choice in the file counts");
    }
    #[test]
    fn panels_and_their_order_are_saved() {
        let mut doc = Doc::default();
        doc.panes[2] = Pane { placed: true, x: 12.5, y: 34., folded: true, open: ATTACK as i16 };
        doc.order = [5, 4, 3, 2, 1, 0];
        let back = Doc::read(&doc.write());
        assert_eq!(back.panes[2], doc.panes[2]);
        assert_eq!(back.order, doc.order);
        let junk = Doc::read("ui.order=0 0 1 2 3 4\nui.look=1 9 nan 0 3\nui.nope=1 2 3 4 5\nui.survive=1 20 30 1 999\n");
        assert_eq!(junk.panes[0], Pane::default(), "a bad panel line is ignored");
        assert_eq!(junk.panes[1].open, -1, "an option that is not this panel's is dropped");
        assert_eq!(junk.order, [0, 1, 2, 3, 4, 5]);
    }
    #[test]
    fn reset_is_offered_only_after_a_change() {
        let mut doc = Doc::default();
        assert!((0..COUNT).all(|i| !doc.changed(i)));
        doc.val[CLOCK][0] = 1;
        assert!(doc.changed(CLOCK) && !doc.changed(GEAR));
        doc.reset(CLOCK);
        assert!(!doc.changed(CLOCK));
    }
}