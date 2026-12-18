//! What Daybreak offers, as data. The menu, search, saving and undo all read this table.
pub enum Kind {
    Toggle,
    /// One of a few words.
    Pick(&'static [&'static str]),
    Range { min: i16, max: i16, step: i16, unit: &'static str },
    Ink,
    MenuKey,
    Presets,
}
pub struct Opt {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub default: i16,
}
pub struct Feature {
    pub key: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub desc: &'static str,
    /// Other words people may search for.
    pub words: &'static str,
    /// Has no switch.
    pub fixed: bool,
    pub on: bool,
    /// Distance from its corner: 0 left or top, 1 right or bottom.
    pub place: Place,
    pub opts: &'static [Opt],
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    /// 0, 0.5 or 1 across and down the screen.
    pub anchor: [f32; 2],
    pub offset: [f32; 2],
}
const fn at(ax: f32, ay: f32, x: f32, y: f32) -> Place {
    Place { anchor: [ax, ay], offset: [x, y] }
}
const fn toggle(key: &'static str, label: &'static str, on: bool) -> Opt {
    Opt { key, label, kind: Kind::Toggle, default: on as i16 }
}
const INK: Opt = Opt { key: "ink", label: "Color", kind: Kind::Ink, default: 0 };
const LOOK: Opt = Opt { key: "look", label: "Background", kind: Kind::Pick(&["Plate", "None"]), default: 0 };
const SIZE: Opt = Opt { key: "size", label: "Size", kind: Kind::Pick(&["Small", "Normal", "Big"]), default: 1 };

pub const COORDS: usize = 0;
pub const CLOCK: usize = 1;
pub const SPEED: usize = 2;
pub const GEAR: usize = 3;
pub const EFFECTS: usize = 4;
pub const SETTINGS: usize = 5;
pub const COUNT: usize = 6;
/// Features that draw something the player can move.
pub const ELEMENTS: usize = 5;
pub const MAX_OPTS: usize = 8;

pub static FEATURES: [Feature; COUNT] = [
    Feature {
        key: "coords", group: "On screen", name: "Coordinates", icon: "item/compass_20", fixed: false, on: true,
        desc: "Where you are, which way you face, and the biome.",
        words: "xyz position where am i location direction facing biome nether", place: at(0., 0., 6., 6.),
        opts: &[toggle("biome", "Biome and direction", true), toggle("nether", "Nether position", false), INK, LOOK, SIZE],
    },
    Feature {
        key: "clock", group: "On screen", name: "Clock", icon: "item/clock_20", fixed: false, on: true,
        desc: "The time in your world, so you know when to head home.",
        words: "time day night", place: at(1., 0., 6., 6.),
        opts: &[toggle("h24", "24-hour clock", false), toggle("day", "Day number", true), INK, LOOK, SIZE],
    },
    Feature {
        key: "speed", group: "On screen", name: "Speed", icon: "item/comparator", fixed: false, on: false,
        desc: "Frames per second, and the delay to the server.",
        words: "fps ping lag latency performance ms frames", place: at(0., 0., 6., 37.),
        opts: &[toggle("ping", "Ping", true), INK, LOOK, SIZE],
    },
    Feature {
        key: "gear", group: "On screen", name: "Armor and tools", icon: "item/diamond_chestplate", fixed: false, on: true,
        desc: "How much use is left in what you wear and hold.",
        words: "durability gear equipment pickaxe sword health", place: at(1., 1., 6., 6.),
        opts: &[
            Opt { key: "show", label: "Show", kind: Kind::Pick(&["Uses", "Percent"]), default: 0 },
            Opt { key: "warn", label: "Warn below", kind: Kind::Range { min: 0, max: 50, step: 5, unit: "%" }, default: 10 },
            INK, LOOK, SIZE,
        ],
    },
    Feature {
        key: "effects", group: "On screen", name: "Effects", icon: "item/potion", fixed: false, on: true,
        desc: "Active potion effects and the time they have left.",
        words: "potion beacon timer speed strength buff", place: at(1., 0., 6., 26.),
        opts: &[Opt { key: "soon", label: "Blink before it ends", kind: Kind::Range { min: 0, max: 30, step: 5, unit: " s" }, default: 10 }, INK, LOOK, SIZE],
    },
    Feature {
        key: "menu", group: "Daybreak", name: "Settings", icon: "block/sunflower_front", fixed: true, on: true,
        desc: "How the menu itself looks and sounds.",
        words: "daybreak preset minimal survival everything sound motion animation blur key menu", place: at(0., 0., 0., 0.),
        opts: &[
            Opt { key: "presets", label: "Start again from", kind: Kind::Presets, default: 0 },
            toggle("sounds", "Menu sounds", true),
            Opt { key: "motion", label: "Motion", kind: Kind::Pick(&["Full", "Less"]), default: 0 },
            Opt { key: "blur", label: "Blur", kind: Kind::Range { min: 0, max: 10, step: 1, unit: "" }, default: 5 },
            Opt { key: "key", label: "Open the menu", kind: Kind::MenuKey, default: 0 },
        ],
    },
];

pub struct Preset {
    pub name: &'static str,
    pub desc: &'static str,
    pub on: [bool; COUNT],
    pub icons: &'static [&'static str],
}
pub static PRESETS: [Preset; 3] = [
    Preset { name: "Minimal", desc: "Just where and when", on: [true, true, false, false, false, true], icons: &["item/compass_20", "item/clock_20"] },
    Preset { name: "Survival", desc: "Adds gear and potion timers", on: [true, true, false, true, true, true], icons: &["item/compass_20", "item/clock_20", "item/diamond_chestplate", "item/potion"] },
    Preset { name: "Everything", desc: "All of it, trim later", on: [true; COUNT], icons: &["item/compass_20", "item/clock_20", "item/comparator", "item/diamond_chestplate", "item/potion"] },
];

/// How well `query` (lower case) finds a feature: lower is better, `None` is no match.
pub fn score(f: &Feature, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let name = f.name.to_lowercase();
    match name.find(query) {
        Some(0) => Some(0),
        Some(i) if name.as_bytes()[i - 1] == b' ' => Some(1),
        Some(_) => Some(2),
        None if f.words.split(' ').any(|w| w.starts_with(query)) || (query.len() > 2 && f.words.contains(query)) => Some(3),
        None => None,
    }
}
pub fn find(query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut hits: Vec<(u8, usize)> = FEATURES.iter().enumerate().filter_map(|(i, f)| Some((score(f, &query)?, i))).collect();
    hits.sort();
    hits.into_iter().map(|h| h.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn people_find_things_in_their_own_words() {
        assert_eq!(find("where am i"), [COORDS]);
        assert_eq!(find("XYZ"), [COORDS]);
        assert_eq!(find("fps"), [SPEED]);
        assert_eq!(find("dura"), [GEAR]);
        assert_eq!(find("tools"), [GEAR]);
        assert_eq!(find("zzz"), [] as [usize; 0]);
        assert_eq!(find("").len(), COUNT);
    }
    #[test]
    fn a_name_beats_a_keyword() {
        // "speed" is also a word for Effects.
        assert_eq!(find("speed")[0], SPEED);
    }
    #[test]
    fn the_table_is_sound() {
        for f in &FEATURES {
            assert!(f.opts.len() <= MAX_OPTS);
            for o in f.opts {
                if let Kind::Range { min, max, step, .. } = o.kind {
                    assert!(min <= o.default && o.default <= max && (max - min) % step == 0);
                }
            }
        }
    }
}