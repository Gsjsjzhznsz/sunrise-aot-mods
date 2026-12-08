// SPDX-License-Identifier: GPL-3.0-or-later
//! Crystal chest display sampling and dirty-checked sync.
//!
//! The top eight items are a deterministic function of the slots, so the game
//! layer can compare summaries and only send a block-entity update when the
//! visible contents actually changed.

use crate::inventory::Stack;

/// One floating item shown inside a crystal chest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDisplay {
    /// Backing slot index, which makes the ordering stable.
    pub slot: usize,
    pub item: String,
    pub count: u32,
}

/// The first eight non-empty slots, in slot order.
pub fn top_8_summary(slots: &[Option<Stack>]) -> Vec<ItemDisplay> {
    slots
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| {
            stack.as_ref().map(|stack| ItemDisplay {
                slot,
                item: stack.item.clone(),
                count: stack.count,
            })
        })
        .take(8)
        .collect()
}

/// Debounced dirty detector for the crystal display.
#[derive(Clone, Debug, Default)]
pub struct TopItemsTracker {
    last: Vec<ItemDisplay>,
    initialized: bool,
    next_allowed_tick: u64,
}

impl TopItemsTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The summary most recently accepted for sending.
    pub fn last(&self) -> &[ItemDisplay] {
        &self.last
    }

    /// Observe the live summary. Returns true when a sync should be sent now.
    ///
    /// A change during the debounce window is remembered (the previous summary
    /// is kept), so it still sends once the window opens.
    pub fn observe(&mut self, summary: &[ItemDisplay], tick: u64, debounce_ticks: u64) -> bool {
        if !self.initialized {
            self.initialized = true;
            self.last = summary.to_vec();
            self.next_allowed_tick = tick.saturating_add(debounce_ticks);
            return true;
        }
        if summary == self.last.as_slice() {
            return false;
        }
        if tick < self.next_allowed_tick {
            return false;
        }
        self.last = summary.to_vec();
        self.next_allowed_tick = tick.saturating_add(debounce_ticks);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(entries: &[(usize, &str, u32)], len: usize) -> Vec<Option<Stack>> {
        let mut out = vec![None; len];
        for &(slot, item, count) in entries {
            out[slot] = Some(Stack::new(item, count));
        }
        out
    }

    #[test]
    fn summary_is_deterministic_and_capped_at_eight() {
        let mut entries: Vec<(usize, &str, u32)> = (0..12)
            .map(|i| {
                (
                    i,
                    if i % 2 == 0 {
                        "minecraft:stone"
                    } else {
                        "minecraft:dirt"
                    },
                    (i as u32) + 1,
                )
            })
            .collect();
        entries.reverse(); // insertion order must not matter
        let s = slots(&entries, 12);
        let summary = top_8_summary(&s);
        assert_eq!(summary.len(), 8);
        assert_eq!(summary[0].slot, 0);
        assert_eq!(summary[7].slot, 7);
        assert!(summary.windows(2).all(|w| w[0].slot < w[1].slot));
    }

    #[test]
    fn summary_tracks_counts() {
        let a = top_8_summary(&slots(&[(0, "minecraft:stone", 1)], 9));
        let b = top_8_summary(&slots(&[(0, "minecraft:stone", 2)], 9));
        assert_ne!(a, b);
        assert_eq!(a[0].count, 1);
        assert_eq!(b[0].count, 2);
    }

    #[test]
    fn tracker_debounces_churn_and_reports_the_latest_state() {
        let mut tracker = TopItemsTracker::new();
        let a = top_8_summary(&slots(&[(0, "minecraft:stone", 1)], 9));
        let b = top_8_summary(&slots(&[(0, "minecraft:stone", 2)], 9));
        let c = top_8_summary(&slots(&[(0, "minecraft:stone", 3)], 9));

        assert!(tracker.observe(&a, 100, 5));
        assert!(!tracker.observe(&a, 101, 5));
        assert!(!tracker.observe(&b, 101, 5));
        assert!(!tracker.observe(&c, 102, 5));
        assert_eq!(tracker.last(), a.as_slice());
        assert!(!tracker.observe(&c, 104, 5));
        assert!(tracker.observe(&c, 105, 5));
        assert_eq!(tracker.last(), c.as_slice());
    }

    #[test]
    fn reverting_to_the_previous_summary_is_dirty_again() {
        let mut tracker = TopItemsTracker::new();
        let a = top_8_summary(&slots(&[(0, "minecraft:stone", 1)], 9));
        let b = top_8_summary(&slots(&[(0, "minecraft:stone", 2)], 9));
        assert!(tracker.observe(&a, 0, 5));
        assert!(tracker.observe(&b, 5, 5));
        assert!(tracker.observe(&a, 10, 5));
    }
}
