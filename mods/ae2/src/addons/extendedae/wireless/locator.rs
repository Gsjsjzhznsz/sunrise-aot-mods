//! `WirelessConnect`'s per-level locator and `FreqGenerator`: which loaded end holds each side of a frequency.

use super::logic::in_range;
use crate::api::Pos;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::sync::{LazyLock, Mutex};

/// An end that has not ticked for this long is gone, as its reported grid node is.
const STALE_TICKS: i64 = 40;

type Level = &'static str;

struct End {
    /// The frequency or its negation: the other end holds the opposite one.
    side: i64,
    seen: i64,
}

/// What a block's last tick left: the positions it links to and its idle draw.
#[derive(Default)]
struct Block {
    linked: Vec<Pos>,
    power: f64,
}

#[derive(Default)]
pub(super) struct Locator {
    sides: HashMap<(Level, i64), (Pos, usize)>,
    ends: HashMap<(Level, Pos, usize), End>,
    blocks: HashMap<(Level, Pos), Block>,
}

impl Locator {
    /// Holds `-freq` for this end if free, else `+freq`, and keeps it while called; a frequency of 0 lets go.
    pub(super) fn claim(&mut self, level: Level, pos: Pos, port: usize, freq: i64, now: i64) {
        let key = (level, pos, port);
        if let Some(end) = self.ends.get_mut(&key) {
            if freq != 0 && (end.side == freq || end.side == freq.wrapping_neg()) {
                end.seen = now;
                return;
            }
            let side = end.side;
            self.ends.remove(&key);
            self.sides.remove(&(level, side));
        }
        if freq == 0 {
            return;
        }
        for side in [freq.wrapping_neg(), freq] {
            if let Some(&(holder, n)) = self.sides.get(&(level, side)) {
                if self.ends.get(&(level, holder, n)).is_some_and(|e| now - e.seen <= STALE_TICKS) {
                    continue;
                }
                self.ends.remove(&(level, holder, n));
            }
            self.sides.insert((level, side), (pos, port));
            self.ends.insert(key, End { side, seen: now });
            return;
        }
    }

    /// The position this end links to: the live holder of the other side, in this level and in range.
    pub(super) fn partner(&self, level: Level, pos: Pos, port: usize, now: i64) -> Option<Pos> {
        let side = self.ends.get(&(level, pos, port))?.side.wrapping_neg();
        let &(other, n) = self.sides.get(&(level, side))?;
        let live = self.ends.get(&(level, other, n)).is_some_and(|e| now - e.seen <= STALE_TICKS);
        (live && other != pos && in_range(pos, other)).then_some(other)
    }

    /// The block at `pos` holding `freqs` is gone; a removal names no level, and a frequency is one pair's own.
    pub(super) fn release(&mut self, pos: Pos, freqs: &[i64]) {
        let sides = &mut self.sides;
        self.ends.retain(|&(level, at, _), end| {
            let gone = at == pos && freqs.iter().any(|f| end.side.unsigned_abs() == f.unsigned_abs());
            if gone {
                sides.remove(&(level, end.side));
            }
            !gone
        });
    }

    /// Records the block's links and draw; the positions it linked to before and no longer does.
    pub(super) fn publish(&mut self, level: Level, pos: Pos, linked: &[Pos], power: f64) -> Vec<Pos> {
        let was = self.blocks.insert((level, pos), Block { linked: linked.to_vec(), power });
        was.map(|b| b.linked.into_iter().filter(|p| !linked.contains(p)).collect()).unwrap_or_default()
    }

    /// Drops the block's record; the positions it linked to.
    pub(super) fn forget_block(&mut self, level: Level, pos: Pos) -> Vec<Pos> {
        self.blocks.remove(&(level, pos)).map(|b| b.linked).unwrap_or_default()
    }

    /// The draw the block's last tick reported.
    pub(super) fn power(&self, level: Level, pos: Pos) -> Option<f64> {
        self.blocks.get(&(level, pos)).map(|b| b.power)
    }
}

static LOCATOR: LazyLock<Mutex<Locator>> = LazyLock::new(Mutex::default);

pub(super) fn with<R>(f: impl FnOnce(&mut Locator) -> R) -> R {
    f(&mut LOCATOR.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(super) fn forget() {
    with(|l| *l = Locator::default());
}

static USED: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Mutex::default);

pub(super) fn mark_used(freq: i64) {
    if freq != 0 {
        USED.lock().unwrap_or_else(|e| e.into_inner()).insert(freq);
    }
}

/// A random frequency whose two sides no tool or block in this process has used.
pub(super) fn new_frequency() -> i64 {
    let mut used = USED.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let freq = RandomState::new().hash_one(used.len()) as i64;
        if freq != 0 && freq != i64::MIN && !used.contains(&freq) && !used.contains(&-freq) {
            used.insert(freq);
            return freq;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERWORLD: Level = "minecraft:overworld";
    const NETHER: Level = "minecraft:the_nether";
    const A: Pos = [0, 64, 0];
    const B: Pos = [36, 64, 0];
    const C: Pos = [10, 64, 0];

    fn side(l: &Locator, pos: Pos) -> Option<i64> {
        l.ends.get(&(OVERWORLD, pos, 0)).map(|e| e.side)
    }

    #[test]
    fn the_first_end_takes_the_negative_side_and_the_second_the_positive() {
        let mut l = Locator::default();
        l.claim(OVERWORLD, A, 0, 7, 0);
        assert_eq!(side(&l, A), Some(-7));
        assert_eq!(l.partner(OVERWORLD, A, 0, 0), None);
        l.claim(OVERWORLD, B, 0, 7, 0);
        assert_eq!(side(&l, B), Some(7));
        assert_eq!(l.partner(OVERWORLD, A, 0, 0), Some(B));
        assert_eq!(l.partner(OVERWORLD, B, 0, 0), Some(A));
        l.claim(OVERWORLD, C, 0, 7, 1);
        assert_eq!(side(&l, C), None);
        l.claim(OVERWORLD, A, 0, 7, 1);
        assert_eq!(side(&l, A), Some(-7));
    }

    #[test]
    fn a_freed_side_is_taken_again() {
        let mut l = Locator::default();
        l.claim(OVERWORLD, A, 0, 7, 0);
        l.claim(OVERWORLD, B, 0, 7, 0);
        l.claim(OVERWORLD, A, 0, 0, 1);
        assert_eq!(l.partner(OVERWORLD, B, 0, 1), None);
        l.claim(OVERWORLD, C, 0, 7, 1);
        assert_eq!(side(&l, C), Some(-7));
        assert_eq!(l.partner(OVERWORLD, B, 0, 1), Some(C));
        l.claim(OVERWORLD, B, 0, 9, 2);
        assert_eq!(l.partner(OVERWORLD, C, 0, 2), None);
        assert_eq!(side(&l, B), Some(-9));
    }

    #[test]
    fn ends_in_two_levels_or_out_of_range_do_not_link() {
        let mut l = Locator::default();
        l.claim(OVERWORLD, A, 0, 7, 0);
        l.claim(NETHER, B, 0, 7, 0);
        assert_eq!(l.partner(OVERWORLD, A, 0, 0), None);
        assert_eq!(l.partner(NETHER, B, 0, 0), None);
        let far = [1200, 64, 0];
        l.claim(OVERWORLD, far, 0, 7, 0);
        assert_eq!(l.partner(OVERWORLD, A, 0, 0), None);
        assert_eq!(l.partner(OVERWORLD, far, 0, 0), None);
    }

    #[test]
    fn two_ports_of_one_block_do_not_link_to_each_other() {
        let mut l = Locator::default();
        l.claim(OVERWORLD, A, 0, 7, 0);
        l.claim(OVERWORLD, A, 1, 7, 0);
        assert_eq!(l.partner(OVERWORLD, A, 0, 0), None);
        assert_eq!(l.partner(OVERWORLD, A, 1, 0), None);
    }

    #[test]
    fn an_end_that_stops_ticking_is_gone_and_its_side_free() {
        let mut l = Locator::default();
        l.claim(OVERWORLD, A, 0, 7, 0);
        l.claim(OVERWORLD, B, 0, 7, 0);
        l.claim(OVERWORLD, B, 0, 7, STALE_TICKS);
        assert_eq!(l.partner(OVERWORLD, B, 0, STALE_TICKS), Some(A));
        l.claim(OVERWORLD, B, 0, 7, STALE_TICKS + 1);
        assert_eq!(l.partner(OVERWORLD, B, 0, STALE_TICKS + 1), None);
        l.claim(OVERWORLD, C, 0, 7, STALE_TICKS + 1);
        assert_eq!(side(&l, C), Some(-7));
        assert_eq!(side(&l, A), None);
    }

    #[test]
    fn a_removed_block_leaves_at_once_and_only_it() {
        let mut l = Locator::default();
        l.claim(OVERWORLD, A, 0, 7, 0);
        l.claim(OVERWORLD, B, 0, 7, 0);
        l.claim(NETHER, A, 0, 9, 0);
        l.release(A, &[7]);
        assert_eq!(side(&l, A), None);
        assert_eq!(l.partner(OVERWORLD, B, 0, 0), None);
        assert!(l.ends.contains_key(&(NETHER, A, 0)));
        l.claim(OVERWORLD, C, 0, 7, 0);
        assert_eq!(l.partner(OVERWORLD, B, 0, 0), Some(C));
    }

    #[test]
    fn publishing_names_the_links_that_went() {
        let mut l = Locator::default();
        assert!(l.publish(OVERWORLD, A, &[B, C], 3.0).is_empty());
        assert_eq!(l.power(OVERWORLD, A), Some(3.0));
        assert_eq!(l.publish(OVERWORLD, A, &[C], 2.0), vec![B]);
        assert_eq!(l.forget_block(OVERWORLD, A), vec![C]);
        assert_eq!(l.power(OVERWORLD, A), None);
    }

    #[test]
    fn new_frequencies_are_unused() {
        let mut seen = HashSet::new();
        for _ in 0..200 {
            let freq = new_frequency();
            assert!(freq != 0 && seen.insert(freq));
        }
    }
}
