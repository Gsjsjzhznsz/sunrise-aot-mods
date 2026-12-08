//! A recipe viewer's "+" into the Dire Crafting Table (JEI's `IRecipeTransferHandler`, the server half of the built-in
//! JEI's vanilla crafting transfer): the grid's stacks go back to the player's inventory, then one item of each
//! ingredient goes from the inventory into its cell, the shaped pattern from the grid's top-left cell as written and a
//! shapeless recipe's entries in order, nine to a row (where the recipe card shows them). With Shift ("max") the cells
//! are topped up a set at a time while every cell still has room and the inventory a matching stack.
//!
//! The answer names the recipe's cells nothing fills, in `RecipeTransferCheck`'s cell order: `col + row * width` of the
//! pattern for a shaped recipe, the entry's place for a shapeless one ([`targets`]). The JEI card keeps the same ids per
//! slot (`panel::Card::cells`), so a missing cell maps back onto the card's slot.
//!
//! Pure: the game's stacks, `Ingredient::test` and the stack limit come in as values and closures, for `cargo test`.

use crate::crafting::{Shape, Stack, SIDE, add_to_inventory};

/// One cell the recipe fills: its id in the transfer check's cell order, the grid cell (0 to 80, row-major) and the
/// recipe's ingredient index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub cell: u32,
    pub grid: usize,
    pub ingredient: usize,
}

/// The cells a recipe fills, in the order the card lists its input slots.
pub(crate) fn targets(shape: &Shape) -> Vec<Target> {
    match shape {
        Shape::Shaped { width, height, cells } => {
            let mut out = Vec::new();
            for row in 0..(*height).min(SIDE) {
                for col in 0..(*width).min(SIDE) {
                    if let Some(Some(i)) = cells.get(col + row * width) {
                        out.push(Target { cell: (col + row * width) as u32, grid: col + row * SIDE, ingredient: *i });
                    }
                }
            }
            out
        }
        Shape::Shapeless(order) => order
            .iter()
            .take(SIDE * SIDE)
            .enumerate()
            .map(|(n, &i)| Target { cell: n as u32, grid: n, ingredient: i })
            .collect(),
    }
}

/// What a transfer does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan<S> {
    /// The grid and the inventory after the move.
    Moves { grid: Vec<Option<S>>, inventory: Vec<Option<S>> },
    /// The cells (transfer check ids, ascending) that nothing in the inventory or the grid fills.
    Missing(Vec<u32>),
    /// The grid's stacks don't fit back into the inventory.
    NoRoom,
}

/// At most this many sets with Shift (a stack's limit caps it before this does).
pub(crate) const MAX_SETS: u32 = 64;

/// Plan a transfer of the recipe whose cells are `targets` into `grid` (81 cells), from `inventory`, using the slots
/// in `order` (the main inventory's slots the API can carry). `test(ingredient, stack)` is `Ingredient::test`;
/// `max(stack)` the stack's limit. Nothing is changed: the caller writes the answer back.
pub(crate) fn plan<S: Stack>(
    targets: &[Target],
    grid: &[Option<S>],
    inventory: &[Option<S>],
    order: &[usize],
    test: &dyn Fn(usize, &S) -> bool,
    max: &dyn Fn(&S) -> u32,
    max_sets: bool,
) -> Plan<S> {
    // 1. The grid goes back to the inventory, so what it held counts as the player's.
    let mut inv = inventory.to_vec();
    for stack in grid.iter().flatten() {
        if add_to_inventory(&mut inv, order, stack, max(stack)) > 0 {
            return Plan::NoRoom;
        }
    }
    // 2. One of each ingredient, first match in inventory order.
    let mut out: Vec<Option<S>> = vec![None; grid.len()];
    let mut missing = Vec::new();
    for t in targets {
        let found = order.iter().copied().find(|&k| inv[k].as_ref().is_some_and(|s| test(t.ingredient, s)));
        match found {
            Some(k) => out[t.grid] = Some(take_one(&mut inv[k])),
            None => missing.push(t.cell),
        }
    }
    if !missing.is_empty() {
        missing.sort_unstable();
        missing.dedup();
        return Plan::Missing(missing);
    }
    // 3. Shift: more sets, whole sets only, of the same stacks.
    if max_sets {
        for _ in 1..MAX_SETS {
            let (mut g, mut i) = (out.clone(), inv.clone());
            let all = targets.iter().all(|t| {
                let Some(placed) = g[t.grid].clone() else { return false };
                if placed.count() >= max(&placed) {
                    return false;
                }
                let Some(k) = order.iter().copied().find(|&k| i[k].as_ref().is_some_and(|s| s.stacks_with(&placed))) else {
                    return false;
                };
                take_one(&mut i[k]);
                g[t.grid] = Some(placed.with_count(placed.count() + 1));
                true
            });
            if !all {
                break;
            }
            (out, inv) = (g, i);
        }
    }
    Plan::Moves { grid: out, inventory: inv }
}

/// Take one item from the slot, which holds a stack: the one item taken.
fn take_one<S: Stack>(slot: &mut Option<S>) -> S {
    let s = slot.take().expect("a stack to take from");
    if s.count() > 1 {
        *slot = Some(s.with_count(s.count() - 1));
    }
    s.with_count(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct T(&'static str, u32);

    impl Stack for T {
        fn count(&self) -> u32 {
            self.1
        }
        fn with_count(&self, n: u32) -> Self {
            assert!(n > 0);
            T(self.0, n)
        }
        fn same_item(&self, o: &Self) -> bool {
            self.0 == o.0
        }
        fn stacks_with(&self, o: &Self) -> bool {
            self.0 == o.0
        }
        fn damage(&self) -> u32 {
            0
        }
    }

    fn inv(stacks: &[(usize, T)]) -> Vec<Option<T>> {
        let mut v = vec![None; 36];
        for (k, s) in stacks {
            v[*k] = Some(s.clone());
        }
        v
    }

    const ORDER: [usize; 36] = {
        let mut o = [0; 36];
        let mut i = 0;
        while i < 36 {
            o[i] = i;
            i += 1;
        }
        o
    };

    /// Ingredient `i` takes the item named `names[i]`.
    fn by_name(names: &'static [&'static str]) -> impl Fn(usize, &T) -> bool {
        move |i, s| names[i] == s.0
    }

    #[test]
    fn shaped_targets_start_at_the_top_left_and_skip_empty_cells() {
        // "A.", ".B": ids are the pattern's (col + row * width), grid cells the 9-wide grid's.
        let shape = Shape::Shaped { width: 2, height: 2, cells: vec![Some(0), None, None, Some(1)] };
        assert_eq!(
            targets(&shape),
            vec![Target { cell: 0, grid: 0, ingredient: 0 }, Target { cell: 3, grid: 10, ingredient: 1 }]
        );
        // A full-width row: the last cell of row 1 is grid cell 17.
        let shape = Shape::Shaped { width: 9, height: 2, cells: vec![Some(0); 18] };
        let t = targets(&shape);
        assert_eq!(t.len(), 18);
        assert_eq!(t[17], Target { cell: 17, grid: 17, ingredient: 0 });
    }

    #[test]
    fn shapeless_targets_fill_rows_of_nine_in_entry_order() {
        let t = targets(&Shape::Shapeless(vec![4, 2, 0, 1, 3, 5, 6, 7, 8, 9, 10]));
        assert_eq!(t.len(), 11);
        assert_eq!(t[0], Target { cell: 0, grid: 0, ingredient: 4 });
        assert_eq!(t[9], Target { cell: 9, grid: 9, ingredient: 9 });
        assert_eq!(t[10].grid, 10);
    }

    #[test]
    fn one_set_moves_from_the_inventory_into_the_pattern() {
        let shape = Shape::Shaped { width: 2, height: 1, cells: vec![Some(0), Some(1)] };
        let grid = vec![None; 81];
        let inventory = inv(&[(3, T("stone", 5)), (7, T("dirt", 1))]);
        let p = plan(&targets(&shape), &grid, &inventory, &ORDER, &by_name(&["stone", "dirt"]), &|_| 64, false);
        let Plan::Moves { grid, inventory } = p else { panic!("{p:?}") };
        assert_eq!(grid[0], Some(T("stone", 1)));
        assert_eq!(grid[1], Some(T("dirt", 1)));
        assert_eq!(grid.iter().flatten().count(), 2);
        assert_eq!(inventory[3], Some(T("stone", 4)));
        assert_eq!(inventory[7], None);
    }

    #[test]
    fn the_grid_goes_back_first_and_counts_as_the_players() {
        // The only stone is in the grid, in the wrong cell: it goes back to the inventory, then into cell 0.
        let shape = Shape::Shaped { width: 1, height: 1, cells: vec![Some(0)] };
        let mut grid = vec![None; 81];
        grid[40] = Some(T("stone", 1));
        let p = plan(&targets(&shape), &grid, &inv(&[]), &ORDER, &by_name(&["stone"]), &|_| 64, false);
        let Plan::Moves { grid, inventory } = p else { panic!("{p:?}") };
        assert_eq!(grid[0], Some(T("stone", 1)));
        assert_eq!(grid[40], None);
        assert!(inventory.iter().all(Option::is_none));
    }

    #[test]
    fn missing_cells_are_named_and_nothing_moves() {
        let shape = Shape::Shaped { width: 3, height: 1, cells: vec![Some(0), Some(1), Some(1)] };
        let p = plan(&targets(&shape), &vec![None; 81], &inv(&[(0, T("stone", 1))]), &ORDER, &by_name(&["stone", "gold"]), &|_| 64, false);
        assert_eq!(p, Plan::Missing(vec![1, 2]));
        // One stone for two stone cells: the second is missing.
        let shape = Shape::Shapeless(vec![0, 0]);
        let p = plan(&targets(&shape), &vec![None; 81], &inv(&[(0, T("stone", 1))]), &ORDER, &by_name(&["stone"]), &|_| 64, false);
        assert_eq!(p, Plan::Missing(vec![1]));
    }

    #[test]
    fn a_full_inventory_cannot_take_the_grid_back() {
        let shape = Shape::Shapeless(vec![0]);
        let full: Vec<Option<T>> = (0..36).map(|_| Some(T("dirt", 64))).collect();
        let mut grid = vec![None; 81];
        grid[5] = Some(T("gold", 1));
        let p = plan(&targets(&shape), &grid, &full, &ORDER, &by_name(&["dirt"]), &|_| 64, false);
        assert_eq!(p, Plan::NoRoom);
    }

    #[test]
    fn shift_moves_whole_sets_up_to_the_stack_limit() {
        // Two cells of stone and one of dirt; 9 stone and 3 dirt make 3 sets (stone runs out at 4.5).
        let shape = Shape::Shapeless(vec![0, 0, 1]);
        let inventory = inv(&[(0, T("stone", 9)), (1, T("dirt", 3))]);
        let p = plan(&targets(&shape), &vec![None; 81], &inventory, &ORDER, &by_name(&["stone", "dirt"]), &|_| 64, true);
        let Plan::Moves { grid, inventory } = p else { panic!("{p:?}") };
        assert_eq!((grid[0].clone(), grid[1].clone(), grid[2].clone()), (Some(T("stone", 3)), Some(T("stone", 3)), Some(T("dirt", 3))));
        assert_eq!(inventory[0], Some(T("stone", 3)));
        assert_eq!(inventory[1], None);
        // A limit of 2 stops at 2 sets.
        let inventory = inv(&[(0, T("stone", 9)), (1, T("dirt", 3))]);
        let p = plan(&targets(&shape), &vec![None; 81], &inventory, &ORDER, &by_name(&["stone", "dirt"]), &|_| 2, true);
        let Plan::Moves { grid, .. } = p else { panic!("{p:?}") };
        assert_eq!(grid[2], Some(T("dirt", 2)));
    }

    #[test]
    fn blocked_slots_are_left_alone() {
        // Slot 0 is not in the order (a stack the API cannot carry): its stone is not used.
        let shape = Shape::Shapeless(vec![0]);
        let order: Vec<usize> = (1..36).collect();
        let p = plan(&targets(&shape), &vec![None; 81], &inv(&[(0, T("stone", 1))]), &order, &by_name(&["stone"]), &|_| 64, false);
        assert_eq!(p, Plan::Missing(vec![0]));
    }
}
