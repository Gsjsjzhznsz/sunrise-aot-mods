//! The player's choices: values, undo, and the file they live in. No game calls.
use crate::features::{COUNT, FEATURES, Kind, MAX_OPTS, Place};
use std::{fmt::Write, fs, io, path::Path};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Doc {
    pub on: [bool; COUNT],
    pub val: [[i16; MAX_OPTS]; COUNT],
    pub place: [Place; COUNT],
    /// The player has moved something, so the hint has done its job.
    pub moved: bool,
}
impl Default for Doc {
    fn default() -> Self {
        let mut doc = Self { on: [false; COUNT], val: [[0; MAX_OPTS]; COUNT], place: [FEATURES[0].place; COUNT], moved: false };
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
        let _ = writeln!(out, "moved={}", u8::from(self.moved));
        for (i, f) in FEATURES.iter().enumerate() {
            if !f.fixed {
                let Place { anchor: [a, b], offset: [x, y] } = self.place[i];
                let _ = writeln!(out, "{}.on={}\n{}.place={a} {b} {x} {y}", f.key, u8::from(self.on[i]), f.key);
            }
            for (o, v) in f.opts.iter().zip(self.val[i]) {
                if !matches!(o.kind, Kind::Presets | Kind::MenuKey) {
                    let _ = writeln!(out, "{}.{}={v}", f.key, o.key);
                }
            }
        }
        out
    }
    /// Reads what it understands and keeps the default for the rest, so an old, new or hand-edited file still loads.
    pub fn read(text: &str) -> Self {
        let mut doc = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            if key == "moved" {
                doc.moved = value == "1";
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
                        Kind::MenuKey | Kind::Presets => false,
                    };
                    if ok {
                        doc.val[i][n] = v;
                    }
                }
            }
        }
        doc
    }
    /// Writes beside the file first, so a crash never leaves half of it.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, self.write())?;
        fs::rename(part, path)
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
        let mut want = Doc::default();
        want.val[CLOCK][4] = 2;
        assert_eq!(Doc::read(text), want);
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