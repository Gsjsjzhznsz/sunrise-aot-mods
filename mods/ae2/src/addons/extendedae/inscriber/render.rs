//! The four presses in the world (`ExInscriberTESR`): each thread's heads, its three inputs and its press motion.

use super::host::{self, LOOK};
use super::logic::THREADS;
use crate::addons::extendedae::machine_kit::orient;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// How long a press takes to shut and open again, in units of 0.4 s (`easeCompressMotion`, `easeDecompressMotion`).
const MOTION: f32 = 0.4;
/// The heads' travel, and the cavity's quarters the four presses sit in (in sixteenths of a block).
const TRAVEL: f32 = 2.5;
const CENTRES: [[f32; 2]; THREADS] = [[5.0, 4.5], [11.0, 4.5], [5.0, 10.5], [11.0, 10.5]];
const HEAD: f32 = 2.5;
const ITEM_SCALE: f32 = 0.2;

/// One thread as the clients are told: top, bottom, middle and output ids and the press count while it is shut.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) top: String,
    pub(super) bottom: String,
    pub(super) middle: String,
    pub(super) output: String,
    pub(super) press: i64,
}

/// `host::look_of`'s text back to the four threads; None for text that is not one.
pub(super) fn parse_look(text: &str) -> Option<[Look; THREADS]> {
    let threads: Vec<Look> = text
        .split(';')
        .map(|part| {
            let f: Vec<&str> = part.split(',').collect();
            let [top, bottom, middle, output, press] = f[..] else { return None };
            Some(Look { top: top.to_owned(), bottom: bottom.to_owned(), middle: middle.to_owned(), output: output.to_owned(), press: press.parse().ok()? })
        })
        .collect::<Option<_>>()?;
    threads.try_into().ok()
}

/// How far the heads have come in at `t` (0 open, 1 shut) of the motion in units of 0.4 s.
pub(super) fn press_shut(t: f32) -> f32 {
    let t = t.clamp(0.0, 2.0);
    if t > 1.0 { 1.0 - (t - 1.0).powi(5) } else { 1.0 + 2.70158 * (t - 1.0).powi(3) + 1.70158 * (t - 1.0).powi(2) }
}

/// The turns that put the model as its blockstate does, in the order they are drawn (the first is outermost): the
/// facing's turn about y or x, then the spin about the block's own axis. A drawn turn is the blockstate's, reversed.
pub(super) fn orientation(facing: Direction, spin: u8) -> Vec<([f32; 3], f32)> {
    let (y, x) = match facing {
        Direction::North => (0, 0),
        Direction::South => (180, 0),
        Direction::West => (270, 0),
        Direction::East => (90, 0),
        Direction::Up => (0, 270),
        Direction::Down => (0, 90),
    };
    let z = 90 * i32::from(spin % 4);
    [([0.0, 1.0, 0.0], y), ([1.0, 0.0, 0.0], x), ([0.0, 0.0, 1.0], z)]
        .into_iter()
        .filter(|(_, degrees)| *degrees != 0)
        .map(|(axis, degrees)| (axis, (360 - degrees) as f32 % 360.0))
        .collect()
}

/// When each shut press was first seen, for its motion (by position, thread and the press's count).
static PRESSES: Mutex<Option<HashMap<([i32; 3], usize, i64), Instant>>> = Mutex::new(None);

fn shut_for(pos: [i32; 3], thread: usize, press: i64) -> f32 {
    if press == 0 {
        return 0.0;
    }
    let started = {
        let mut g = PRESSES.lock().unwrap_or_else(|e| e.into_inner());
        let seen = g.get_or_insert_with(HashMap::new);
        seen.retain(|_, at| at.elapsed().as_secs_f32() < 3.0);
        *seen.entry((pos, thread, press)).or_insert_with(Instant::now)
    };
    press_shut(started.elapsed().as_secs_f32() / MOTION)
}

pub(super) fn forget() {
    *PRESSES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(Tag::String(text)) = event.entity.nbt().get(&host::js(LOOK)) else { return };
    let Some(looks) = parse_look(&text.to_string_lossy()) else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let facing = orient::facing_at(host, level, event.pos);
    let spin = orient::spin_at(host, level, event.pos);
    let stack = |id: &str| (!id.is_empty()).then(|| host::item_key(host, id)).flatten().and_then(|k| ItemStack::new(k, 1));
    let shuts: Vec<f32> = looks.iter().enumerate().map(|(t, look)| shut_for(event.pos, t, look.press)).collect();
    let draw = &mut *event.draw;
    draw.push();
    for (axis, degrees) in orientation(facing, spin) {
        draw.rotate_about(axis, degrees, [0.5, 0.5, 0.5]);
    }
    let face = || Some(CubeFace::new("extendedae:block/ex_inscriber_inside"));
    for (t, look) in looks.iter().enumerate() {
        let [cx, cz] = CENTRES[t];
        let lift = TRAVEL * shuts[t];
        draw.cube([cx - HEAD, 11.0 - lift, cz - HEAD], [cx + HEAD, 12.0 - lift, cz + HEAD], [face(), face(), face(), face(), face(), face()], 0xFF_FFFF);
        draw.cube([cx - HEAD, 4.0 + lift, cz - HEAD], [cx + HEAD, 5.0 + lift, cz + HEAD], [face(), face(), face(), face(), face(), face()], 0xFF_FFFF);
        let mut flat = |stack: ItemStack, y: f32, flip: bool| {
            draw.push();
            draw.translate([cx / 16.0, y / 16.0, cz / 16.0]);
            draw.rotate_about([1.0, 0.0, 0.0], if flip { -90.0 } else { 90.0 }, [0.0, 0.0, 0.0]);
            draw.scale([ITEM_SCALE, ITEM_SCALE, ITEM_SCALE]);
            draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
            draw.pop();
        };
        if let Some(top) = stack(&look.top) {
            flat(top, 10.9 - lift, true);
        }
        if let Some(bottom) = stack(&look.bottom) {
            flat(bottom, 5.1 + lift, false);
        }
        if let Some(middle) = stack(&look.middle).or_else(|| stack(&look.output)) {
            flat(middle, 8.0, false);
        }
    }
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_text_round_trips_four_threads() {
        let text = "ae2:silicon_press,,ae2:silicon,,0;,,,ae2:printed_silicon,0;a,b,c,d,7;,,,,0";
        let looks = parse_look(text).expect("parses");
        assert_eq!(looks[0], Look { top: "ae2:silicon_press".into(), middle: "ae2:silicon".into(), ..Look::default() });
        assert_eq!(looks[1].output, "ae2:printed_silicon");
        assert_eq!((looks[2].bottom.as_str(), looks[2].press), ("b", 7));
        assert_eq!(looks[3], Look::default());
    }

    #[test]
    fn a_look_of_the_wrong_shape_is_refused() {
        assert_eq!(parse_look(""), None);
        assert_eq!(parse_look(",,,,0;,,,,0;,,,,0"), None, "three threads");
        assert_eq!(parse_look(",,,,0;,,,,0;,,,,0;,,,,0;,,,,0"), None, "five threads");
        assert_eq!(parse_look(",,,0;,,,,0;,,,,0;,,,,0"), None, "a thread of four fields");
        assert_eq!(parse_look(",,,,x;,,,,0;,,,,0;,,,,0"), None, "a press that is no number");
    }

    #[test]
    fn the_press_motion_runs_open_shut_open() {
        assert!(press_shut(0.0).abs() < 1e-3);
        assert!((press_shut(1.0) - 1.0).abs() < 1e-6);
        assert!(press_shut(2.0).abs() < 1e-6);
        assert!((press_shut(5.0)).abs() < 1e-6, "past the end it stays open");
        assert!(press_shut(0.5) > 0.0 && press_shut(1.5) > 0.0 && press_shut(1.5) < 1.0);
    }

    #[test]
    fn orientation_reverses_the_blockstates_turns() {
        let x = [1.0, 0.0, 0.0];
        let y = [0.0, 1.0, 0.0];
        let z = [0.0, 0.0, 1.0];
        assert!(orientation(Direction::North, 0).is_empty());
        assert_eq!(orientation(Direction::Up, 0), [(x, 90.0)], "x 270 in the blockstate");
        assert_eq!(orientation(Direction::Down, 0), [(x, 270.0)]);
        assert_eq!(orientation(Direction::South, 0), [(y, 180.0)]);
        assert_eq!(orientation(Direction::East, 1), [(y, 270.0), (z, 270.0)]);
        assert_eq!(orientation(Direction::West, 3), [(y, 90.0), (z, 90.0)]);
        assert_eq!(orientation(Direction::North, 2), [(z, 180.0)]);
    }

    #[test]
    fn a_shut_press_is_timed_from_the_first_time_it_is_seen() {
        forget();
        assert_eq!(shut_for([1, 2, 3], 0, 0), 0.0);
        let first = shut_for([1, 2, 3], 1, 5);
        assert!(first < 0.5, "just shut: {first}");
        forget();
    }
}
