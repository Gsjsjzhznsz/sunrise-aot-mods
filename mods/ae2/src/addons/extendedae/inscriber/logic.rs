//! The Extended Inscriber's rules without the host: its four threads (`InscriberThread`), settings, which slots a
//! face reaches, what automation may insert or take, and the menu's data slots.

use mod_api::{Compound, Direction, JavaString, Tag};

pub(super) const THREADS: usize = 4;
/// Each thread's slots: top, bottom, middle, output.
pub(super) const PER_THREAD: usize = 4;
pub(super) const CARD_FROM: usize = THREADS * PER_THREAD;
pub(super) const CARD_SLOTS: usize = 4;
pub(super) const SLOTS: usize = CARD_FROM + CARD_SLOTS;
pub(super) const SPEED_CARD: &str = "ae2:speed_card";
/// `InscriberBlockEntity.MAX_PROCESSING_STEPS`.
pub(super) const MAX_STEPS: i32 = 200;
/// The AE a step of progress costs a speed factor (`powerConsumption = 10 * speedFactor`).
pub(super) const AE_PER_STEP: f64 = 10.0;
/// `setInternalMaxPower(1600)`; also the crank's cap.
pub(super) const INTERNAL_MAX: f64 = 1600.0;
/// The game's FE buffer, emptied into the AE buffer each tick: 1600 AE at the default 2 AE per FE.
pub(super) const FE_BUFFER: i32 = 800;
/// The press shuts for this many ticks: the item is made at the eighth, the press opens at the sixteenth.
pub(super) const PRESS_MADE_AT: i32 = 8;
pub(super) const PRESS_OPENS_AT: i32 = 16;

/// A thread's slot in the order of the container (and of upstream's menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Top = 0,
    Bottom = 1,
    Middle = 2,
    Output = 3,
}

impl Part {
    pub(super) const ALL: [Part; PER_THREAD] = [Part::Top, Part::Bottom, Part::Middle, Part::Output];
}

/// The container slot of `part` in thread `thread`.
pub(super) const fn slot(thread: usize, part: Part) -> usize {
    thread * PER_THREAD + part as usize
}

/// The thread and part a container slot is; None for a card slot or out of range.
pub(super) fn part_of(slot: usize) -> Option<(usize, Part)> {
    (slot < CARD_FROM).then(|| (slot / PER_THREAD, Part::ALL[slot % PER_THREAD]))
}

// ---- Settings

pub(super) const K_SEPARATE: &str = "separate_sides";
pub(super) const K_EXPORT: &str = "auto_export";
pub(super) const K_STACK: &str = "stacksize";
pub(super) const STACKED: u32 = 64;
pub(super) const SINGLE: u32 = 1;

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

fn int_of(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&js(key))? {
        Tag::Byte(n) => Some(i64::from(*n)),
        Tag::Short(n) => Some(i64::from(*n)),
        Tag::Int(n) => Some(i64::from(*n)),
        Tag::Long(n) => Some(*n),
        _ => None,
    }
}

/// `INSCRIBER_SEPARATE_SIDES`, `AUTO_EXPORT` and the input stack size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Settings {
    pub(super) separate_sides: bool,
    pub(super) auto_export: bool,
    /// How many of an item an input slot holds: 1 or 64 (never above the item's own limit).
    pub(super) stack_size: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { separate_sides: false, auto_export: false, stack_size: STACKED }
    }
}

impl Settings {
    pub(super) fn from_nbt(nbt: &Compound) -> Self {
        Self {
            separate_sides: int_of(nbt, K_SEPARATE).is_some_and(|v| v != 0),
            auto_export: int_of(nbt, K_EXPORT).is_some_and(|v| v != 0),
            stack_size: if int_of(nbt, K_STACK) == Some(i64::from(SINGLE)) { SINGLE } else { STACKED },
        }
    }

    pub(super) fn write(&self, nbt: &mut Compound) {
        nbt.insert(js(K_SEPARATE), Tag::Byte(i8::from(self.separate_sides)));
        nbt.insert(js(K_EXPORT), Tag::Byte(i8::from(self.auto_export)));
        nbt.insert(js(K_STACK), Tag::Int(self.stack_size as i32));
    }

    /// The setting a menu button flips; false for an id that is no setting.
    pub(super) fn press(&mut self, button: i32) -> bool {
        match button {
            BTN_SEPARATE => self.separate_sides = !self.separate_sides,
            BTN_EXPORT => self.auto_export = !self.auto_export,
            BTN_STACK => self.stack_size = if self.stack_size == SINGLE { STACKED } else { SINGLE },
            _ => return false,
        }
        true
    }
}

pub(super) const BTN_SEPARATE: i32 = 1;
pub(super) const BTN_EXPORT: i32 = 2;
pub(super) const BTN_STACK: i32 = 3;

// ---- Threads

/// One inscription job: AE2's inscriber, four times over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Thread {
    pub(super) progress: i32,
    /// 0 with the press open; else the ticks since it shut, counted from 1.
    pub(super) smash: i32,
    /// How many times the press has shut: the client times each shutting by it.
    pub(super) presses: i64,
}

fn key(name: &str, thread: usize) -> JavaString {
    JavaString::from(format!("{name}{thread}").as_str())
}

impl Thread {
    pub(super) fn from_nbt(nbt: &Compound, thread: usize) -> Self {
        let get = |name: &str| int_of(nbt, &format!("{name}{thread}")).unwrap_or(0);
        Self {
            progress: get("processingTime").clamp(0, i64::from(MAX_STEPS)) as i32,
            smash: get("finalStep").clamp(0, i64::from(PRESS_OPENS_AT) + 1) as i32,
            presses: get("presses").max(0),
        }
    }

    pub(super) fn write(&self, nbt: &mut Compound, thread: usize) {
        nbt.insert(key("processingTime", thread), Tag::Int(self.progress));
        nbt.insert(key("finalStep", thread), Tag::Int(self.smash));
        nbt.insert(key("presses", thread), Tag::Long(self.presses));
    }

    /// `InscriberBlockEntity.tickingRequest`, one thread. With the press shut it counts on: `true` at the step the
    /// item is made, and the caller then crafts if the job and room are still there. Open, a thread with work
    /// (`can_work`: a recipe and room for its result) pays `pay` for a step of `speed`; past `MAX_STEPS` the press
    /// shuts. A thread without work loses its progress.
    pub(super) fn tick(&mut self, can_work: bool, speed: i32, pay: impl FnOnce() -> bool) -> bool {
        if self.smash > 0 {
            let step = self.smash;
            self.smash += 1;
            if step == PRESS_MADE_AT {
                self.progress = 0;
                return true;
            }
            if step >= PRESS_OPENS_AT {
                self.smash = 0;
            }
            return false;
        }
        if !can_work {
            self.progress = 0;
        } else if pay() {
            self.progress += speed;
            if self.progress > MAX_STEPS {
                self.progress = MAX_STEPS;
                self.smash = 1;
                self.presses += 1;
            }
        }
        false
    }
}

// ---- Automation

/// The slots a face reaches, in the order a hopper tries them: with separate sides the top face the four top
/// presses, the bottom face the bottom presses and the sides the middles and outputs, else every face all of them.
pub(super) fn face_slots(separate: bool, side: Option<Direction>) -> Vec<usize> {
    let parts = |wanted: &[Part]| -> Vec<usize> { (0..THREADS).flat_map(|t| wanted.iter().map(move |p| slot(t, *p))).collect() };
    match (separate, side) {
        (true, Some(Direction::Up)) => parts(&[Part::Top]),
        (true, Some(Direction::Down)) => parts(&[Part::Bottom]),
        (true, Some(_)) => parts(&[Part::Middle, Part::Output]),
        _ => parts(&Part::ALL),
    }
}

/// `AutomationFilter.allowExtract`: nothing while that thread's press is shut; the output always, the presses only
/// with separate sides, the middle never.
pub(super) fn may_extract(separate: bool, thread: &Thread, part: Part) -> bool {
    thread.smash == 0
        && match part {
            Part::Output => true,
            Part::Top | Part::Bottom => separate,
            Part::Middle => false,
        }
}

/// The most of an item (stack limit `item_max`) an input slot holds when automation puts it in, 0 for none:
/// `AutomationFilter` (nothing while the press is shut, nothing into the output) and `BaseFilter` (`accepts`).
pub(super) fn insert_limit(settings: &Settings, thread: &Thread, part: Part, accepts: bool, item_max: u32) -> u32 {
    if part == Part::Output || thread.smash != 0 || !accepts {
        return 0;
    }
    settings.stack_size.min(item_max)
}

// ---- Menu data

/// The menu's data slots: each thread's progress, then separate sides, auto export and the stack size.
pub(super) const DATA_SLOTS: usize = 7;
pub(super) const D_SEPARATE: usize = THREADS;
pub(super) const D_EXPORT: usize = THREADS + 1;
pub(super) const D_STACK: usize = THREADS + 2;

pub(super) fn data_slots(threads: &[Thread; THREADS], settings: &Settings) -> [i32; DATA_SLOTS] {
    let mut d = [0; DATA_SLOTS];
    for (slot, thread) in d.iter_mut().zip(threads) {
        *slot = thread.progress;
    }
    d[D_SEPARATE] = i32::from(settings.separate_sides);
    d[D_EXPORT] = i32::from(settings.auto_export);
    d[D_STACK] = settings.stack_size as i32;
    d
}

/// The FE in the game's buffer moved into the AE buffer as far as it has room at `ratio` AE per FE; the FE left.
pub(super) fn fe_into_buffer(held: i32, buffer: &mut f64, ratio: f64) -> i32 {
    if held <= 0 || !(ratio.is_finite() && ratio > 0.0) {
        return held.max(0);
    }
    let room = ((INTERNAL_MAX - *buffer).max(0.0) / ratio).floor();
    let fe = f64::from(held).min(room) as i32;
    *buffer += f64::from(fe) * ratio;
    held - fe
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn run(thread: &mut Thread, speed: i32, ticks: usize) -> usize {
        (0..ticks).filter(|_| thread.tick(true, speed, || true)).count()
    }

    #[test]
    fn slots_follow_the_menu_json() {
        assert_eq!(SLOTS, 20);
        assert_eq!([0, 1, 2, 3].map(|i| slot(0, Part::ALL[i])), [0, 1, 2, 3]);
        assert_eq!((0..THREADS).map(|t| slot(t, Part::Output)).collect::<Vec<_>>(), [3, 7, 11, 15]);
        assert_eq!(part_of(6), Some((1, Part::Middle)));
        assert_eq!(part_of(15), Some((3, Part::Output)));
        assert_eq!(part_of(CARD_FROM), None);
    }

    #[test]
    fn one_thread_finishes_its_200_steps_by_the_speed_cards() {
        // The press shuts the tick progress passes 200: 101, 67, 41, 21 and 5 ticks at 2, 3, 5, 10 and 50.
        for (speed, ticks) in [(2, 101), (3, 67), (5, 41), (10, 21), (50, 5)] {
            let mut t = Thread::default();
            assert_eq!(run(&mut t, speed, ticks - 1), 0);
            assert_eq!(t.smash, 0, "speed {speed} one tick early");
            t.tick(true, speed, || true);
            assert_eq!((t.progress, t.smash, t.presses), (MAX_STEPS, 1, 1), "speed {speed}");
        }
    }

    #[test]
    fn the_item_is_made_at_the_eighth_step_and_the_press_opens_at_the_sixteenth() {
        let mut t = Thread { progress: MAX_STEPS, smash: 1, presses: 1 };
        let made: Vec<bool> = (0..16).map(|_| t.tick(true, 2, || panic!("a shut press draws no power"))).collect();
        assert_eq!(made.iter().position(|m| *m), Some(7));
        assert_eq!(made.iter().filter(|m| **m).count(), 1);
        assert_eq!((t.smash, t.progress), (0, 0));
        let mut again = Thread { progress: MAX_STEPS, smash: 1, presses: 1 };
        for _ in 0..15 {
            again.tick(true, 2, || true);
        }
        assert_eq!(again.smash, 16, "still shut one step short");
        again.tick(true, 2, || true);
        assert_eq!(again.smash, 0);
    }

    #[test]
    fn a_thread_without_work_loses_its_progress_and_pays_nothing() {
        let mut t = Thread { progress: 120, ..Thread::default() };
        assert!(!t.tick(false, 2, || panic!("no work, no power")));
        assert_eq!(t, Thread::default());
    }

    #[test]
    fn a_thread_without_power_waits() {
        let asked = Cell::new(0);
        let mut t = Thread { progress: 40, ..Thread::default() };
        t.tick(true, 5, || {
            asked.set(asked.get() + 1);
            false
        });
        assert_eq!((t.progress, asked.get()), (40, 1));
    }

    #[test]
    fn a_shut_press_keeps_its_progress_through_a_missing_recipe() {
        let mut t = Thread { progress: MAX_STEPS, smash: 3, presses: 2 };
        t.tick(false, 2, || true);
        assert_eq!((t.progress, t.smash), (MAX_STEPS, 4));
    }

    #[test]
    fn threads_save_under_their_own_keys() {
        let mut nbt = Compound::new();
        let a = Thread { progress: 77, smash: 9, presses: 12 };
        let b = Thread { progress: 3, smash: 0, presses: 1 };
        a.write(&mut nbt, 1);
        b.write(&mut nbt, 3);
        assert_eq!((Thread::from_nbt(&nbt, 1), Thread::from_nbt(&nbt, 3), Thread::from_nbt(&nbt, 0)), (a, b, Thread::default()));
        nbt.insert(js("processingTime2"), Tag::Int(9_999));
        nbt.insert(js("finalStep2"), Tag::Int(-4));
        assert_eq!(Thread::from_nbt(&nbt, 2), Thread { progress: MAX_STEPS, smash: 0, presses: 0 });
    }

    #[test]
    fn settings_default_to_stacks_of_64_and_round_trip() {
        let none = Settings::from_nbt(&Compound::new());
        assert_eq!(none, Settings { separate_sides: false, auto_export: false, stack_size: 64 });
        let set = Settings { separate_sides: true, auto_export: true, stack_size: 1 };
        let mut nbt = Compound::new();
        set.write(&mut nbt);
        assert_eq!(Settings::from_nbt(&nbt), set);
        nbt.insert(js(K_STACK), Tag::Int(7));
        assert_eq!(Settings::from_nbt(&nbt).stack_size, 64, "only 1 and 64 are sizes");
    }

    #[test]
    fn buttons_flip_their_setting() {
        let mut s = Settings::default();
        assert!(s.press(BTN_SEPARATE) && s.separate_sides);
        assert!(s.press(BTN_EXPORT) && s.auto_export);
        assert!(s.press(BTN_STACK) && s.stack_size == 1);
        assert!(s.press(BTN_STACK) && s.stack_size == 64);
        assert!(s.press(BTN_SEPARATE) && !s.separate_sides);
        assert!(!s.press(0) && !s.press(99));
    }

    #[test]
    fn combined_faces_reach_every_slot_and_separate_ones_split_them() {
        let all: Vec<usize> = (0..16).collect();
        assert_eq!(face_slots(false, Some(Direction::Up)), all);
        assert_eq!(face_slots(false, Some(Direction::North)), all);
        assert_eq!(face_slots(true, None), all);
        assert_eq!(face_slots(true, Some(Direction::Up)), [0, 4, 8, 12]);
        assert_eq!(face_slots(true, Some(Direction::Down)), [1, 5, 9, 13]);
        for side in [Direction::North, Direction::South, Direction::West, Direction::East] {
            assert_eq!(face_slots(true, Some(side)), [2, 3, 6, 7, 10, 11, 14, 15]);
        }
    }

    #[test]
    fn separate_sides_open_the_presses_for_extraction_and_never_the_middle() {
        let open = Thread::default();
        let shut = Thread { smash: 4, ..Thread::default() };
        for separate in [false, true] {
            assert!(may_extract(separate, &open, Part::Output));
            assert!(!may_extract(separate, &open, Part::Middle));
            assert!(!may_extract(separate, &shut, Part::Output), "nothing leaves a shut press");
        }
        assert!(!may_extract(false, &open, Part::Top) && !may_extract(false, &open, Part::Bottom));
        assert!(may_extract(true, &open, Part::Top) && may_extract(true, &open, Part::Bottom));
        assert!(!may_extract(true, &shut, Part::Top));
    }

    #[test]
    fn inserts_stop_at_the_stack_size_and_the_items_own_limit() {
        let open = Thread::default();
        let big = Settings::default();
        let small = Settings { stack_size: 1, ..big };
        assert_eq!(insert_limit(&big, &open, Part::Middle, true, 64), 64);
        assert_eq!(insert_limit(&big, &open, Part::Top, true, 16), 16);
        assert_eq!(insert_limit(&small, &open, Part::Bottom, true, 64), 1);
        assert_eq!(insert_limit(&big, &open, Part::Middle, false, 64), 0, "BaseFilter said no");
        assert_eq!(insert_limit(&big, &open, Part::Output, true, 64), 0);
        assert_eq!(insert_limit(&big, &Thread { smash: 1, ..open }, Part::Middle, true, 64), 0);
    }

    #[test]
    fn data_slots_carry_progress_then_settings() {
        let threads = [10, 20, 30, 200].map(|progress| Thread { progress, ..Thread::default() });
        let d = data_slots(&threads, &Settings { separate_sides: true, auto_export: false, stack_size: 1 });
        assert_eq!(d, [10, 20, 30, 200, 1, 0, 1]);
        assert_eq!(d.len(), DATA_SLOTS);
    }

    #[test]
    fn fe_fills_the_buffer_up_to_its_cap() {
        let mut buffer = 1_000.0;
        assert_eq!(fe_into_buffer(500, &mut buffer, 2.0), 200);
        assert_eq!(buffer, INTERNAL_MAX);
        assert_eq!(fe_into_buffer(10, &mut buffer, 2.0), 10);
        assert_eq!(fe_into_buffer(-3, &mut buffer, 2.0), 0);
        let mut empty = 0.0;
        assert_eq!(fe_into_buffer(300, &mut empty, 2.0), 0);
        assert_eq!(empty, 600.0);
    }
}
