//! The Infusion Altar contract every MA-3 module shares: pedestal offsets, timings, saved keys and slot numbers.

/// The pedestal positions relative to the altar, in upstream order, which is the recipe slot order.
pub(crate) const PEDESTAL_OFFSETS: [[i32; 3]; 8] = [
    [3, 0, 0],
    [0, 0, 3],
    [-3, 0, 0],
    [0, 0, -3],
    [2, 0, 2],
    [2, 0, -2],
    [-2, 0, 2],
    [-2, 0, -2],
];
/// Active ticks a craft takes; it lands on the tick whose increment reaches this.
pub(crate) const CRAFT_TICKS: i32 = 100;
/// The most pedestal ingredients an infusion recipe may name.
pub(crate) const MAX_INGREDIENTS: usize = 8;

/// Saved mod NBT key (upstream name): the craft progress.
pub(crate) const KEY_PROGRESS: &str = "progress";
/// Saved mod NBT key (upstream name): the activation latch.
pub(crate) const KEY_ACTIVE: &str = "active";
/// Saved mod NBT key (upstream name): the matched recipe id, absent when none.
pub(crate) const KEY_RECIPE_ID: &str = "recipe_id";

/// Client update tag: the stack to draw (pedestal slot 0; altar output, else input).
pub(crate) const TAG_DISPLAY: &str = "display";
/// Client update tag: the altar's matched recipe result, for the HUD.
pub(crate) const TAG_RESULT: &str = "result";

/// The altar's input slot.
pub(crate) const SLOT_INPUT: u32 = 0;
/// The altar's output slot.
pub(crate) const SLOT_OUTPUT: u32 = 1;

/// The cells handed to matching: [altar input, then each *present* pedestal in offset order]; trailing None.
pub(crate) type Cells<T> = [Option<T>; 9];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_eight_distinct_offsets_and_none_is_the_origin() {
        assert_eq!(PEDESTAL_OFFSETS.len(), MAX_INGREDIENTS);
        for (i, a) in PEDESTAL_OFFSETS.iter().enumerate() {
            assert_ne!(*a, [0, 0, 0]);
            for b in &PEDESTAL_OFFSETS[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn cardinals_sit_at_three_and_diagonals_at_two_two() {
        let (cardinal, diagonal) = PEDESTAL_OFFSETS.split_at(4);
        for [x, y, z] in cardinal {
            assert_eq!(*y, 0);
            assert_eq!(x.abs() + z.abs(), 3);
            assert!(*x == 0 || *z == 0);
        }
        for [x, y, z] in diagonal {
            assert_eq!(*y, 0);
            assert_eq!((x.abs(), z.abs()), (2, 2));
        }
        let mut signs: Vec<_> = diagonal
            .iter()
            .map(|[x, _, z]| (x.signum(), z.signum()))
            .collect();
        signs.sort_unstable();
        signs.dedup();
        assert_eq!(signs.len(), 4);
    }

    #[test]
    fn the_cells_hold_the_input_and_every_pedestal() {
        let cells: Cells<u8> = Default::default();
        assert_eq!(cells.len(), 1 + MAX_INGREDIENTS);
        assert_ne!(SLOT_INPUT, SLOT_OUTPUT);
        assert_eq!(CRAFT_TICKS, 100);
    }

    #[test]
    fn the_keys_are_the_upstream_names() {
        assert_eq!(
            [KEY_PROGRESS, KEY_ACTIVE, KEY_RECIPE_ID],
            ["progress", "active", "recipe_id"]
        );
        assert_eq!([TAG_DISPLAY, TAG_RESULT], ["display", "result"]);
    }
}
