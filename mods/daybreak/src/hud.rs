//! On-screen keys, attack, pace, light and item use bars. No game calls: reads a `World` and draws on a `Painter`.
use crate::app::World;
use crate::doc::Doc;
use crate::features::{ATTACK, KEYSTROKES, LIGHT_LEVEL, PACE, USE};
use crate::paint::{AMBER, ASH, DUSK, EMBER, INK, Painter};

const SAFE: u32 = 0x86D6A4;

/// Writes a piece of text at `x` unless only measuring, and returns where the next piece starts.
fn say(p: &mut Painter, dry: bool, text: &str, x: f32, y: f32, c: u32) -> f32 {
    if !dry {
        p.text_sh(text, x, y, c, 1.);
    }
    x + p.width(text)
}

/// A 40 by 5 bar with an ink plate behind it, filling a clamped fraction of the way.
fn bar(p: &mut Painter, dry: bool, w: f32, h: f32, fraction: f32, c: u32) {
    if dry {
        return;
    }
    p.plate(0., 0., w, h, INK, 0.85);
    let filled = w * fraction;
    if filled > 0. {
        p.fill(0., 0., filled.max(1.), h, c, 1.);
    }
}

/// Draws, or only measures when `dry`, what one of these elements says. `i` is the feature index.
pub fn content(i: usize, p: &mut Painter, world: &World, doc: &Doc, c: u32, dry: bool) -> [f32; 2] {
    match i {
        KEYSTROKES => {
            const GAP: f32 = 2.;
            const KEY_H: f32 = 14.;
            let keys = &world.keys;
            let mouse = doc.is(KEYSTROKES, "mouse");
            let cps = doc.is(KEYSTROKES, "cps");
            let mut rows: Vec<Vec<(String, bool)>> = vec![
                vec![("W".to_owned(), keys.forward)],
                vec![("A".to_owned(), keys.left), ("S".to_owned(), keys.back), ("D".to_owned(), keys.right)],
                vec![("Shift".to_owned(), keys.sneak), ("Space".to_owned(), keys.jump)],
            ];
            if mouse {
                let (left, right) = if cps {
                    (format!("LMB {}", world.cps[0]), format!("RMB {}", world.cps[1]))
                } else {
                    ("LMB".to_owned(), "RMB".to_owned())
                };
                rows.push(vec![(left, keys.mouse[0]), (right, keys.mouse[1])]);
            }
            // Measure every row first so the block width is the same when only measuring.
            let mut sizes: Vec<Vec<f32>> = Vec::with_capacity(rows.len());
            let mut block = 0_f32;
            for row in &rows {
                let widths: Vec<f32> = row.iter().map(|(label, _)| (p.width(label) + 8.).max(14.)).collect();
                let row_w = widths.iter().sum::<f32>() + GAP * (row.len().saturating_sub(1) as f32);
                block = block.max(row_w);
                sizes.push(widths);
            }
            let height = rows.len() as f32 * KEY_H + GAP * (rows.len().saturating_sub(1) as f32);
            if !dry {
                for (r, row) in rows.iter().enumerate() {
                    let widths = &sizes[r];
                    let row_w = widths.iter().sum::<f32>() + GAP * (row.len().saturating_sub(1) as f32);
                    let mut x = (block - row_w) / 2.;
                    let y = r as f32 * (KEY_H + GAP);
                    for ((label, held), w) in row.iter().zip(widths) {
                        let (fill, ink) = if *held { (AMBER, INK) } else { (DUSK, c) };
                        p.plate(x, y, *w, KEY_H, fill, 0.95);
                        p.outline(x, y, *w, KEY_H, INK, 0.75);
                        let tx = x + (*w - p.width(label)) / 2.;
                        p.text_sh(label, tx, y + (KEY_H - 8.) / 2., ink, 1.);
                        x += *w + GAP;
                    }
                }
            }
            [block, height]
        }
        ATTACK => {
            let attack = if world.attack.is_finite() { world.attack.clamp(0., 1.) } else { 0. };
            let fill = if attack >= 0.999 { AMBER } else { c };
            bar(p, dry, 40., 5., attack, fill);
            [40., 5.]
        }
        PACE => {
            let pace = if world.pace.is_finite() { world.pace.max(0.) } else { 0. };
            let (value, unit) = if doc.is(PACE, "kmh") { (pace * 3.6, "km/h") } else { (pace, "b/s") };
            let text = format!("{value:.1}");
            let x = say(p, dry, &text, 0., 0., c);
            let x = say(p, dry, unit, x + 4., 0., ASH);
            [x, 8.]
        }
        LIGHT_LEVEL => {
            let [block, sky] = world.light.unwrap_or([7, 15]);
            let mut x = say(p, dry, "Light", 0., 0., ASH) + 4.;
            x = say(p, dry, &block.to_string(), x, 0., c);
            if doc.is(LIGHT_LEVEL, "sky") {
                x = say(p, dry, ",", x + 4., 0., ASH) + 4.;
                x = say(p, dry, "Sky", x, 0., ASH) + 4.;
                x = say(p, dry, &sky.to_string(), x, 0., c);
            }
            if doc.is(LIGHT_LEVEL, "warn") {
                let (text, color) = if crate::dark::dark(block, sky, &world.dimension).is_some() {
                    ("Mobs can spawn", EMBER)
                } else {
                    ("Safe", SAFE)
                };
                x = say(p, dry, ",", x + 4., 0., ASH) + 4.;
                x = say(p, dry, text, x, 0., color);
            }
            [x, 8.]
        }
        USE => {
            let charge = world.item_use.unwrap_or(crate::app::ItemCharge { used: 12, total: 37 });
            let fraction = (charge.used as f32 / charge.total.max(1) as f32).clamp(0., 1.);
            bar(p, dry, 40., 5., fraction, AMBER);
            let mut w = 40.;
            if doc.is(USE, "seconds") && charge.used < charge.total {
                let left = charge.total.saturating_sub(charge.used).max(0) as f32 / 20.;
                let text = format!("{left:.1} s");
                let end = say(p, dry, &text, w + 4., 0., c);
                w = end;
            }
            [w, 8.]
        }
        _ => [0., 0.],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ItemCharge, Keys};
    use crate::features::FEATURES;
    use crate::motion::Motion;
    use crate::paint::{SNOW, fake, Pointer};

    const C: u32 = 0x86BDF5;

    fn rgb(argb: u32) -> u32 {
        argb & 0xFF_FFFF
    }

    fn set(doc: &mut Doc, feature: usize, key: &str, value: i16) {
        let n = FEATURES[feature].opts.iter().position(|o| o.key == key).unwrap();
        doc.val[feature][n] = value;
    }

    fn render(i: usize, world: &World, doc: &Doc, c: u32, dry: bool) -> (fake::Paper, [f32; 2]) {
        let (mut paper, mut m, mut ptr) = (fake::Paper::default(), Motion::default(), Pointer::default());
        let size = {
            let mut p = Painter::new(&mut paper, &mut m, &mut ptr, 2., [400., 200.]);
            content(i, &mut p, world, doc, c, dry)
        };
        (paper, size)
    }

    fn has_text(paper: &fake::Paper, want: &str) -> bool {
        paper.texts.iter().any(|(t, _, _)| t == want)
    }

    fn text_color(paper: &fake::Paper, want: &str) -> Option<u32> {
        paper.texts.iter().find(|(t, _, _)| t == want).map(|(_, _, c)| rgb(*c))
    }

    fn has_fill(paper: &fake::Paper, want: u32) -> bool {
        paper.fills.iter().any(|(_, c)| rgb(*c) == want)
    }

    fn fill_width(paper: &fake::Paper, want: u32) -> Option<f32> {
        paper.fills.iter().find(|(_, c)| rgb(*c) == want).map(|(r, _)| r[2])
    }

    fn text_w(text: &str) -> f32 {
        text.chars().count() as f32 * 6. - 1.
    }

    #[test]
    fn dry_measures_without_drawing_or_changing_size() {
        let doc = Doc::default();
        let mut world = World::default();
        world.dimension = "minecraft:overworld".into();
        world.pace = 4.3;
        world.attack = 0.5;
        world.light = Some([7, 15]);
        world.item_use = Some(ItemCharge { used: 10, total: 20 });
        for i in [KEYSTROKES, ATTACK, PACE, LIGHT_LEVEL, USE] {
            let (paper, dry) = render(i, &world, &doc, C, true);
            assert!(paper.texts.is_empty() && paper.fills.is_empty(), "feature {i} drew while measuring");
            assert_eq!(paper.depth, 0, "feature {i} clipped while measuring");
            assert!(dry.iter().all(|v| v.is_finite() && *v > 0.), "feature {i} size {dry:?}");
            for c in [C, AMBER, SNOW] {
                let (_, size) = render(i, &world, &doc, c, false);
                assert_eq!(size, dry, "feature {i} size depends on ink");
            }
            let (paper, size) = render(i, &world, &doc, C, false);
            assert_eq!(size, dry, "feature {i} dry and wet sizes differ");
            assert!(paper.texts.len() + paper.fills.len() > 0, "feature {i} drew nothing");
        }
        let (paper, size) = render(999, &world, &doc, C, false);
        assert_eq!(size, [0., 0.]);
        assert!(paper.texts.is_empty() && paper.fills.is_empty());
        assert_eq!(render(999, &world, &doc, C, true).1, [0., 0.]);
    }

    #[test]
    fn keystrokes_draw_keys_mouse_and_cps() {
        let mut world = World::default();
        world.dimension = "minecraft:overworld".into();
        let doc = Doc::default();
        let (paper, size) = render(KEYSTROKES, &world, &doc, C, false);
        for label in ["W", "A", "S", "D", "Shift", "Space", "LMB 0", "RMB 0"] {
            assert!(has_text(&paper, label), "missing {label}");
        }
        assert_eq!(size[1], 62., "three key rows and a mouse row");
        assert!(has_fill(&paper, DUSK));
        assert!(!has_fill(&paper, AMBER), "nothing is held in the sample");

        let mut lit = world.clone();
        lit.keys.forward = true;
        let (paper, _) = render(KEYSTROKES, &lit, &doc, C, false);
        assert!(has_fill(&paper, AMBER), "a held key lights up");

        let mut lit = World::default();
        lit.keys = Keys { mouse: [true, false], ..Default::default() };
        let (paper, _) = render(KEYSTROKES, &lit, &doc, C, false);
        assert!(has_fill(&paper, AMBER), "a held mouse button lights up");

        let mut world = World::default();
        world.cps = [4, 1];
        let (paper, _) = render(KEYSTROKES, &world, &doc, C, false);
        assert!(has_text(&paper, "LMB 4") && has_text(&paper, "RMB 1"));

        let mut no_cps = Doc::default();
        set(&mut no_cps, KEYSTROKES, "cps", 0);
        let (paper, _) = render(KEYSTROKES, &world, &no_cps, C, false);
        assert!(has_text(&paper, "LMB") && has_text(&paper, "RMB"));
        assert!(paper.texts.iter().all(|(t, _, _)| !t.chars().any(|ch| ch.is_ascii_digit())), "cps off shows no numbers");

        let mut no_mouse = Doc::default();
        set(&mut no_mouse, KEYSTROKES, "mouse", 0);
        let (paper, size) = render(KEYSTROKES, &world, &no_mouse, C, false);
        assert!(paper.texts.iter().all(|(t, _, _)| !t.starts_with("LMB") && !t.starts_with("RMB")), "mouse off hides buttons");
        assert_eq!(size[1], 46., "three key rows only");
    }

    #[test]
    fn attack_bar_fills_and_turns_amber_when_full() {
        let doc = Doc::default();
        let mut world = World::default();
        let (paper, size) = render(ATTACK, &world, &doc, C, false);
        assert_eq!(size, [40., 5.]);
        assert!(has_fill(&paper, INK));
        assert!(!has_fill(&paper, C) && !has_fill(&paper, SNOW) && !has_fill(&paper, AMBER), "empty bar has no fill");

        world.attack = 0.25;
        let (paper, _) = render(ATTACK, &world, &doc, C, false);
        let w = fill_width(&paper, C).expect("partial fill");
        assert!((8.5..=11.5).contains(&w), "quarter fill is about 10 wide, got {w}");
        assert!(!has_fill(&paper, AMBER));

        world.attack = 1.;
        let (paper, _) = render(ATTACK, &world, &doc, C, false);
        let w = fill_width(&paper, AMBER).expect("full fill");
        assert!((39.5..=40.5).contains(&w), "full fill is 40 wide, got {w}");

        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -2., 9.] {
            world.attack = v;
            let (paper, size) = render(ATTACK, &world, &doc, C, false);
            assert_eq!(size, [40., 5.]);
            assert!(paper.fills.iter().all(|(r, _)| r.iter().all(|v| v.is_finite()) && r[2] > 0. && r[3] > 0.));
        }
    }

    #[test]
    fn pace_shows_blocks_per_second_or_kmh() {
        let doc = Doc::default();
        let mut world = World::default();
        world.pace = 4.3;
        let (paper, size) = render(PACE, &world, &doc, C, false);
        assert!(has_text(&paper, "4.3") && has_text(&paper, "b/s"));
        assert_eq!(text_color(&paper, "4.3"), Some(C));
        assert_eq!(text_color(&paper, "b/s"), Some(ASH));
        assert_eq!(size, [text_w("4.3") + 4. + text_w("b/s"), 8.]);

        let mut kmh = Doc::default();
        set(&mut kmh, PACE, "kmh", 1);
        let (paper, size) = render(PACE, &world, &kmh, C, false);
        assert!(has_text(&paper, "15.5") && has_text(&paper, "km/h"));
        assert_eq!(text_color(&paper, "15.5"), Some(C));
        assert_eq!(text_color(&paper, "km/h"), Some(ASH));
        assert_eq!(size, [text_w("15.5") + 4. + text_w("km/h"), 8.]);

        world.pace = f32::NAN;
        let (_, size) = render(PACE, &world, &doc, C, false);
        assert!(size.iter().all(|v| v.is_finite() && *v > 0.));
    }

    #[test]
    fn light_shows_levels_and_spawn_warning() {
        let doc = Doc::default();
        let mut world = World::default();
        world.dimension = "minecraft:overworld".into();

        // No light data: shows the safe overworld sample.
        let (paper, size) = render(LIGHT_LEVEL, &world, &doc, C, false);
        for t in ["Light", "7", "Sky", "15", "Safe"] {
            assert!(has_text(&paper, t), "missing {t}");
        }
        assert_eq!(text_color(&paper, "Safe"), Some(SAFE));
        assert_eq!(size[1], 8.);
        assert!(size[0].is_finite() && size[0] > 0.);

        let mut no_sky = Doc::default();
        set(&mut no_sky, LIGHT_LEVEL, "sky", 0);
        let (paper, _) = render(LIGHT_LEVEL, &world, &no_sky, C, false);
        assert!(!has_text(&paper, "Sky") && !has_text(&paper, "15"), "sky option off hides sky");
        assert!(has_text(&paper, "Safe"));

        world.light = Some([0, 0]);
        let (paper, _) = render(LIGHT_LEVEL, &world, &doc, C, false);
        assert!(has_text(&paper, "Mobs can spawn"));
        assert_eq!(text_color(&paper, "Mobs can spawn"), Some(EMBER));
        assert!(!has_text(&paper, "Safe"));

        let mut no_warn = Doc::default();
        set(&mut no_warn, LIGHT_LEVEL, "warn", 0);
        let (paper, _) = render(LIGHT_LEVEL, &world, &no_warn, C, false);
        assert!(!has_text(&paper, "Mobs can spawn") && !has_text(&paper, "Safe"));

        // Sky is shown even when it equals block light.
        world.light = Some([7, 7]);
        let (paper, _) = render(LIGHT_LEVEL, &world, &doc, C, false);
        assert!(has_text(&paper, "Sky") && has_text(&paper, "7"));

        // Sky light alone is still not enough at night.
        world.light = Some([0, 15]);
        let (paper, _) = render(LIGHT_LEVEL, &world, &doc, C, false);
        assert!(has_text(&paper, "Mobs can spawn") && has_text(&paper, "Sky") && has_text(&paper, "15"));

        // A torch makes it safe.
        world.light = Some([9, 0]);
        let (paper, _) = render(LIGHT_LEVEL, &world, &doc, C, false);
        assert!(has_text(&paper, "Safe") && !has_text(&paper, "Mobs can spawn"));

        // Out-of-range light values never panic.
        for light in [[i32::MIN, i32::MAX], [-1, -1], [i32::MAX, i32::MAX]] {
            world.light = Some(light);
            let (paper, size) = render(LIGHT_LEVEL, &world, &doc, C, false);
            assert!(size.iter().all(|v| v.is_finite() && *v > 0.));
            assert!(paper.texts.iter().all(|(_, at, _)| at.iter().all(|v| v.is_finite())));
        }
    }

    #[test]
    fn item_use_shows_bar_and_seconds() {
        let doc = Doc::default();
        let mut world = World::default();
        // Sample when None: 12 of 37 ticks, 25 ticks left.
        let (paper, size) = render(USE, &world, &doc, C, false);
        let w = fill_width(&paper, AMBER).expect("sample fill");
        assert!((40. * 12. / 37. - 0.6..=40. * 12. / 37. + 0.6).contains(&w), "fill fraction, got {w}");
        let secs = format!("{:.1} s", 25.0_f32 / 20.);
        assert!(has_text(&paper, &secs), "expected seconds {secs}");
        assert_eq!(text_color(&paper, &secs), Some(C));
        assert_eq!(size, [40. + 4. + text_w(&secs), 8.]);

        world.item_use = Some(ItemCharge { used: 20, total: 40 });
        let (paper, _) = render(USE, &world, &doc, C, false);
        let w = fill_width(&paper, AMBER).expect("half fill");
        assert!((w - 20.).abs() < 0.01, "half fill is 20 wide, got {w}");
        assert!(has_text(&paper, &format!("{:.1} s", 20.0_f32 / 20.)));

        let mut no_secs = Doc::default();
        set(&mut no_secs, USE, "seconds", 0);
        let (paper, size) = render(USE, &world, &no_secs, C, false);
        assert_eq!(size, [40., 8.]);
        assert!(paper.texts.is_empty(), "seconds option off hides the time");

        for charge in [
            ItemCharge { used: -5, total: 10 },
            ItemCharge { used: 99, total: 0 },
            ItemCharge { used: 0, total: 0 },
            ItemCharge { used: i32::MAX, total: i32::MIN },
        ] {
            world.item_use = Some(charge);
            let (paper, size) = render(USE, &world, &doc, C, false);
            assert!(size.iter().all(|v| v.is_finite() && *v > 0.));
            assert!(paper.fills.iter().all(|(r, _)| r.iter().all(|v| v.is_finite()) && r[2] > 0. && r[3] > 0.));
        }
    }

    #[test]
    fn everything_stays_inside_its_measured_size() {
        let doc = Doc::default();
        let mut world = World::default();
        world.dimension = "minecraft:overworld".into();
        world.pace = 12.7;
        world.attack = 0.37;
        world.cps = [12, 7];
        world.light = Some([0, 13]);
        world.item_use = Some(ItemCharge { used: 30, total: 37 });
        for feature in [KEYSTROKES, ATTACK, PACE, LIGHT_LEVEL, USE] {
            let (paper, size) = render(feature, &world, &doc, C, false);
            assert!(size.iter().all(|v| v.is_finite() && *v > 0.), "feature {feature} size {size:?}");
            for (rect, _) in &paper.fills {
                assert!(rect.iter().all(|v| v.is_finite()) && rect[2] > 0. && rect[3] > 0., "bad fill {rect:?}");
                assert!(rect[0] >= -0.01 && rect[1] >= -0.01, "fill {rect:?} starts outside {size:?} for {feature}");
                assert!(rect[0] + rect[2] <= size[0] + 1.01 && rect[1] + rect[3] <= size[1] + 1.01, "fill {rect:?} outside {size:?} for {feature}");
            }
            for (text, at, _) in &paper.texts {
                assert!(at[0].is_finite() && at[1].is_finite(), "bad text position {at:?}");
                assert!(at[0] >= -0.01 && at[0] + text_w(text) <= size[0] + 1.01, "text {text:?} at {at:?} outside {size:?} for {feature}");
                assert!(at[1] >= -0.01 && at[1] + 8. <= size[1] + 1.01, "text {text:?} at {at:?} outside {size:?} for {feature}");
            }
        }
    }
}
