//! TickManagerService / TickTracker: a block entity that has nothing to do until a known tick sleeps until then, so
//! its tick costs a map lookup instead of a copy of its fields and the device pass.
//!
//! - A device opts in by saying, during its run, when it next needs one (`request`). The import and export buses
//!   (their TickRates pace), the storage bus (its container sweep's wait) and the interface (its 5-tick stocking)
//!   do. Any device that says nothing still runs every tick, as before (`run_device` asks for the next tick for every
//!   block that isn't one of those).
//! - For a cable bus cell, the earliest request of its parts wins.
//! - Woken early (`alertDevice` / `wakeDevice`):
//!   - all of them on any network change, and on a networks' pass that changed a grid's power (`wake_all`), so
//!     lights and looks follow the network as before;
//!   - none sleeps longer than `IDLE` (20 ticks) on its own, so each is seen inside the networks' 2-second window;
//!   - one by a neighbour change, a use of its block, or a screen action on it (`wake`);
//!   - every tick while a player has its screen open.
//! - The devices' own pacing is unchanged: a bus woken early checks its own due tick and does nothing before it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::util::Pos;

struct Entry {
    due: u64,
    wake: u64,
    last: u64,
}

static WAKE: AtomicU64 = AtomicU64::new(0);
static SCHED: Mutex<Option<HashMap<(&'static str, Pos), Entry>>> = Mutex::new(None);

thread_local! {
    /// This run's tick, how many ticks since the block entity last ran, and the earliest tick asked for.
    static RUN: std::cell::Cell<(u64, u64, Option<u64>)> = const { std::cell::Cell::new((0, 1, None)) };
}

fn with<R>(f: impl FnOnce(&mut HashMap<(&'static str, Pos), Entry>) -> R) -> R {
    let mut g = SCHED.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// Whether the block entity at `pos` sleeps this tick. When it runs, the run's bookkeeping starts here.
pub(crate) fn sleeping(dim: &'static str, pos: Pos, tick: u64) -> bool {
    let wake = WAKE.load(Relaxed);
    let (asleep, last) = with(|m| match m.get(&(dim, pos)) {
        Some(e) if tick >= e.last => (e.wake == wake && tick < e.due, Some(e.last)),
        _ => (false, None),
    });
    if !asleep {
        let elapsed = last.map_or(1, |l| tick.saturating_sub(l).max(1));
        RUN.set((tick, elapsed, None));
    }
    asleep
}

/// The run ended: it sleeps until the earliest tick asked for (the next one when nothing was).
pub(crate) fn ran(dim: &'static str, pos: Pos) {
    let (tick, _, asked) = RUN.get();
    let due = asked.unwrap_or(tick + 1).max(tick + 1);
    let wake = WAKE.load(Relaxed);
    with(|m| {
        if m.len() > 1 << 17 {
            m.clear();
        }
        m.insert((dim, pos), Entry { due, wake, last: tick });
    });
}

/// This run's tick.
pub(crate) fn now() -> u64 {
    RUN.get().0
}

/// Ticks since the block entity last ran (1 when it runs every tick).
pub(crate) fn elapsed() -> u64 {
    RUN.get().1
}

/// The device next needs a run at `tick`.
pub(crate) fn request(tick: u64) {
    let (now, elapsed, asked) = RUN.get();
    RUN.set((now, elapsed, Some(asked.map_or(tick, |a| a.min(tick)))));
}

/// The device needs the next tick.
pub(crate) fn every_tick() {
    request(now() + 1);
}

/// One block entity runs on its next tick.
pub(crate) fn wake(dim: &'static str, pos: Pos) {
    with(|m| {
        if let Some(e) = m.get_mut(&(dim, pos)) {
            e.due = 0;
        }
    });
}

/// A newly loaded block entity starts its own schedule.
pub(crate) fn forget(dim: &'static str, pos: Pos) {
    if let Some(m) = SCHED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&(dim, pos));
    }
}

/// A stopped server has no live block entities.
pub(crate) fn forget_all() {
    *SCHED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Every block entity runs on its next tick.
pub(crate) fn wake_all() {
    WAKE.fetch_add(1, Relaxed);
}

/// How long a device that may sleep and asks for nothing sooner sleeps (a network change, about once a second,
/// wakes it anyway).
pub(crate) const IDLE: u64 = 20;

/// The devices that may sleep (the others run every tick). The buses and the interface ask for their own next tick;
/// the rest have nothing a tick of theirs does that isn't woken for: the terminals (their insert slot, and the
/// encoder's, only work with the screen open, which keeps them awake), the panels, the anchor, the quartz fiber and
/// the toggle buses (their looks follow the network; a toggle's redstone is a neighbour change), the formation plane
/// (its placing runs from the network's inserts; a refund wakes it), the drive (its cells' lights: a write into one
/// wakes it), (energy cells don't tick at all: `net::untickable_store`).
pub(crate) fn schedules(block: &str) -> bool {
    matches!(
        crate::api::hosts::base_of(block),
        "ae2:import_bus"
            | "ae2:export_bus"
            | "ae2:storage_bus"
            | "ae2:interface"
            | "ae2:cable_interface"
            | "ae2:formation_plane"
            | "ae2:terminal"
            | "ae2:crafting_terminal"
            | "ae2:pattern_encoding_terminal"
            | "ae2:pattern_access_terminal"
            | "ae2:monitor"
            | "ae2:semi_dark_monitor"
            | "ae2:dark_monitor"
            | "ae2:cable_anchor"
            | "ae2:quartz_fiber"
            | "ae2:toggle_bus"
            | "ae2:inverted_toggle_bus"
            | "ae2:drive"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeps_until_asked_and_wakes() {
        let dim = "test:ticks";
        let pos = [1, 2, 3];
        assert!(!sleeping(dim, pos, 10));
        request(15);
        ran(dim, pos);
        assert!(sleeping(dim, pos, 11));
        assert!(sleeping(dim, pos, 14));
        assert!(!sleeping(dim, pos, 15));
        assert_eq!(elapsed(), 5);
        // Nothing asked: the next tick.
        ran(dim, pos);
        assert!(!sleeping(dim, pos, 16));
        request(40);
        ran(dim, pos);
        assert!(sleeping(dim, pos, 17));
        wake(dim, pos);
        assert!(!sleeping(dim, pos, 17));
        request(40);
        ran(dim, pos);
        wake_all();
        assert!(!sleeping(dim, pos, 18));
        request(40);
        ran(dim, pos);
        // A restarted world's clock begins before the previous run.
        assert!(!sleeping(dim, pos, 1));
        assert_eq!(elapsed(), 1);
        request(30);
        ran(dim, pos);
        forget(dim, pos);
        assert!(!sleeping(dim, pos, 2));
        assert_eq!(elapsed(), 1);
    }
}
