//! What changed in the player's inventory. No game calls: items are numbers here.
use std::collections::HashMap;

/// Tells what was picked up from what was only moved around.
#[derive(Default)]
pub struct Pack {
    had: HashMap<usize, u32>,
    /// Ticks to keep quiet: the inventory arrives in pieces after joining, respawning or changing dimension.
    wait: u32,
}
impl Pack {
    pub fn hush(&mut self, ticks: u32) {
        self.wait = self.wait.max(ticks);
    }
    /// What there is more of than a tick ago. `quiet` while a screen is open, where things only move.
    pub fn see(&mut self, now: HashMap<usize, u32>, quiet: bool) -> Vec<(usize, u32)> {
        if quiet {
            // What was on the cursor comes back a moment after the screen closes.
            self.hush(4);
        }
        let mut more: Vec<(usize, u32)> = now.iter().filter_map(|(k, n)| Some((*k, n.checked_sub(self.had.get(k).copied().unwrap_or(0)).filter(|n| *n > 0)?))).collect();
        // One pickup is a kind or two; more at once is the game handing over the inventory after joining or respawning.
        if self.wait > 0 || more.len() > 4 {
            more.clear();
        }
        more.sort_unstable();
        self.wait = self.wait.saturating_sub(1);
        self.had = now;
        more
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bag(items: &[(usize, u32)]) -> HashMap<usize, u32> {
        items.iter().copied().collect()
    }
    #[test]
    fn only_more_counts() {
        let mut p = Pack::default();
        p.see(bag(&[(1, 10)]), false);
        assert_eq!(p.see(bag(&[(1, 14), (2, 1)]), false), [(1, 4), (2, 1)]);
        assert_eq!(p.see(bag(&[(1, 3), (2, 1)]), false), [], "used or dropped");
        assert_eq!(p.see(bag(&[(1, 4)]), false), [(1, 1)]);
    }
    #[test]
    fn a_chest_is_not_a_pickup() {
        let mut p = Pack::default();
        p.see(bag(&[]), false);
        assert_eq!(p.see(bag(&[(1, 64)]), true), []);
        assert_eq!(p.see(bag(&[(1, 64), (2, 5)]), false), [], "the cursor put something back");
        (0..4).for_each(|_| _ = p.see(bag(&[(1, 64), (2, 5)]), false));
        assert_eq!(p.see(bag(&[(1, 65), (2, 5)]), false), [(1, 1)]);
    }
    #[test]
    fn joining_is_not_a_pickup() {
        let mut p = Pack::default();
        p.hush(40);
        (0..30).for_each(|_| _ = p.see(bag(&[]), false));
        assert_eq!(p.see(bag(&[(1, 64)]), false), []);
        // Even long after the wait, the whole inventory arriving at once is no pickup.
        let mut p = Pack::default();
        (0..50).for_each(|_| _ = p.see(bag(&[]), false));
        let bag: HashMap<usize, u32> = (0..12).map(|i| (i, 64)).collect();
        assert_eq!(p.see(bag.clone(), false), []);
        let mut more = bag;
        more.insert(99, 3);
        assert_eq!(p.see(more, false), [(99, 3)]);
    }
}