//! The grid's slots as the modes use them, apart from the host so they can be tested.

use mod_api::ItemStack;

/// A stack a mode takes items from.
pub(super) trait Stack: Sized {
    fn count(&self) -> u32;
    /// The stack without `n` of its items; None when none are left.
    fn without(self, n: u32) -> Option<Self>;
}

impl Stack for ItemStack {
    fn count(&self) -> u32 {
        ItemStack::count(self)
    }

    fn without(self, n: u32) -> Option<Self> {
        self.shrink(n)
    }
}

/// The stack in grid slot number `n` (1..=9).
pub(super) fn at<S>(grid: &[Option<S>], n: usize) -> Option<&S> {
    grid.get(n.checked_sub(1)?)?.as_ref()
}

/// Takes one item from each of the numbered slots that holds one.
pub(super) fn take_one<S: Stack>(grid: &mut [Option<S>], numbers: &[usize]) {
    for &n in numbers {
        if let Some(slot) = n.checked_sub(1).and_then(|i| grid.get_mut(i)) {
            *slot = slot.take().and_then(|s| s.without(1));
        }
    }
}

/// Empties slot number `n`.
pub(super) fn clear<S>(grid: &mut [Option<S>], n: usize) {
    if let Some(slot) = n.checked_sub(1).and_then(|i| grid.get_mut(i)) {
        *slot = None;
    }
}

/// Takes `n` items from slot number `slot`; the whole stack when it holds no more than `n` (or `n` is 0).
pub(super) fn take_up_to<S: Stack>(grid: &mut [Option<S>], slot: usize, n: u32) {
    let Some(cell) = slot.checked_sub(1).and_then(|i| grid.get_mut(i)) else { return };
    *cell = match cell.take() {
        Some(s) if n > 0 && s.count() > n => s.without(n),
        _ => None,
    };
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    pub(crate) struct Fake(pub(crate) &'static str, pub(crate) u32);

    impl Stack for Fake {
        fn count(&self) -> u32 {
            self.1
        }

        fn without(self, n: u32) -> Option<Self> {
            self.1.checked_sub(n).filter(|c| *c > 0).map(|c| Self(self.0, c))
        }
    }

    pub(crate) fn grid(cells: &[(usize, Fake)]) -> Vec<Option<Fake>> {
        let mut grid = vec![None; 9];
        for (n, stack) in cells {
            grid[n - 1] = Some(stack.clone());
        }
        grid
    }

    #[test]
    fn numbers_are_one_based() {
        let g = grid(&[(1, Fake("a", 2)), (9, Fake("z", 1))]);
        assert_eq!(at(&g, 1), Some(&Fake("a", 2)));
        assert_eq!(at(&g, 9), Some(&Fake("z", 1)));
        assert_eq!(at(&g, 0), None);
        assert_eq!(at(&g, 10), None);
        assert_eq!(at(&g, 2), None);
    }

    #[test]
    fn take_one_leaves_the_rest_and_skips_empty_slots() {
        let mut g = grid(&[(1, Fake("template", 1)), (2, Fake("base", 5)), (3, Fake("addition", 2))]);
        take_one(&mut g, &[1, 2, 3, 4, 0, 99]);
        assert_eq!(g, grid(&[(2, Fake("base", 4)), (3, Fake("addition", 1))]));
    }

    #[test]
    fn take_up_to_takes_the_whole_stack_when_it_holds_no_more() {
        let mut g = grid(&[(1, Fake("a", 3)), (2, Fake("b", 7))]);
        take_up_to(&mut g, 2, 3);
        assert_eq!(g[1], Some(Fake("b", 4)));
        take_up_to(&mut g, 2, 4);
        assert_eq!(g[1], None);
        take_up_to(&mut g, 1, 0);
        assert_eq!(g[0], None);
        take_up_to(&mut g, 0, 1);
        take_up_to(&mut g, 10, 1);
    }

    #[test]
    fn clear_empties_a_slot() {
        let mut g = grid(&[(1, Fake("a", 3))]);
        clear(&mut g, 2);
        assert!(g[0].is_some());
        clear(&mut g, 1);
        assert!(g[0].is_none());
    }
}
