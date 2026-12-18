//! Pure altar and pedestal rules: clicks, the tick step, the comparator and the item particle (`ma-3-rust-altar`).
use crate::altar_wire::{CRAFT_TICKS, Cells, MAX_INGREDIENTS, SLOT_INPUT, SLOT_OUTPUT};

/// What a right-click on the altar or a pedestal does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Click {
    Insert,
    Extract(u32),
    Pass,
    Nothing,
}

/// The altar's saved state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AltarState {
    pub progress: i32,
    pub active: bool,
    pub recipe_id: Option<String>,
}

/// What one server tick of the altar does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Reset,
    Idle,
    Advance,
    Craft,
}

/// A pedestal right-click (`InfusionPedestalBlock.useItemOn`): fill an empty slot, else empty a full one.
pub(crate) fn pedestal_click(slot_full: bool, hand_empty: bool) -> Click {
    if !slot_full && !hand_empty {
        Click::Insert
    } else if slot_full {
        Click::Extract(0)
    } else {
        Click::Nothing
    }
}

/// An altar right-click (`InfusionAltarBlock.useItemOn`): output first; the wand passes only when the input is full.
pub(crate) fn altar_click(
    output_full: bool,
    input_full: bool,
    hand_empty: bool,
    hand_is_wand: bool,
) -> Click {
    if output_full {
        Click::Extract(SLOT_OUTPUT)
    } else if !input_full && !hand_empty {
        Click::Insert
    } else if input_full && hand_is_wand {
        Click::Pass
    } else if input_full {
        Click::Extract(SLOT_INPUT)
    } else {
        Click::Nothing
    }
}

/// One altar tick from its state, its input, its redstone and the matched recipe id (`InfusionAltarTileEntity.tick`).
pub(crate) fn step(
    state: AltarState,
    input_full: bool,
    powered: bool,
    matched: Option<&str>,
) -> (AltarState, Step) {
    if !input_full {
        return (AltarState::default(), Step::Reset);
    }
    let recipe_id = matched.map(str::to_owned);
    let active = state.active || powered;
    if !active {
        let idle = AltarState {
            progress: 0,
            active,
            recipe_id,
        };
        return (idle, Step::Idle);
    }
    if recipe_id.is_none() {
        return (AltarState::default(), Step::Reset);
    }
    let progress = state.progress + 1;
    if progress >= CRAFT_TICKS {
        return (AltarState::default(), Step::Craft);
    }
    let advanced = AltarState {
        progress,
        active,
        recipe_id,
    };
    (advanced, Step::Advance)
}

/// The comparator signal over the block's slots: capacity 1 makes any filled slot read full.
pub(crate) fn comparator(filled: &[bool]) -> i32 {
    if filled.iter().any(|&full| full) {
        15
    } else {
        0
    }
}

/// The item particle's position and velocity for a pedestal, from three random draws.
pub(crate) fn item_particle(ped: [i32; 3], altar: [i32; 3], r: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let [px, py, pz] = ped.map(f64::from);
    let at = [
        px + 0.4 + 0.2 * r[0],
        py + 1.2 + 0.2 * r[1],
        pz + 0.4 + 0.2 * r[2],
    ];
    let velocity = [
        f64::from(altar[0] - ped[0]),
        0.25,
        f64::from(altar[2] - ped[2]),
    ];
    (at, velocity)
}

/// The offset indexes that count as pedestals (`getPedestals`): none when any offset is unloaded, else those present.
pub(crate) fn present_pedestals(
    loaded: [bool; MAX_INGREDIENTS],
    is_pedestal: [bool; MAX_INGREDIENTS],
) -> Vec<usize> {
    if loaded.contains(&false) {
        return Vec::new();
    }
    (0..MAX_INGREDIENTS).filter(|&k| is_pedestal[k]).collect()
}

/// The matching cells: the altar input, then each present pedestal's slot in offset order.
pub(crate) fn cells<T>(
    input: Option<T>,
    pedestals: impl IntoIterator<Item = Option<T>>,
) -> Cells<T> {
    let mut cells: Cells<T> = Default::default();
    cells[0] = input;
    for (cell, slot) in cells[1..].iter_mut().zip(pedestals) {
        *cell = slot;
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "ma3probe:seedlike";

    fn state(progress: i32, active: bool, recipe: Option<&str>) -> AltarState {
        AltarState {
            progress,
            active,
            recipe_id: recipe.map(str::to_owned),
        }
    }

    #[test]
    fn the_pedestal_click_table() {
        assert_eq!(pedestal_click(false, false), Click::Insert);
        assert_eq!(pedestal_click(true, false), Click::Extract(0));
        assert_eq!(pedestal_click(true, true), Click::Extract(0));
        assert_eq!(pedestal_click(false, true), Click::Nothing);
    }

    #[test]
    fn the_altar_click_takes_the_output_first_whatever_is_held() {
        for input_full in [false, true] {
            for hand_empty in [false, true] {
                for wand in [false, true] {
                    assert_eq!(
                        altar_click(true, input_full, hand_empty, wand),
                        Click::Extract(SLOT_OUTPUT)
                    );
                }
            }
        }
    }

    #[test]
    fn the_altar_click_fills_an_empty_input_from_any_hand_item_the_wand_included() {
        assert_eq!(altar_click(false, false, false, false), Click::Insert);
        assert_eq!(altar_click(false, false, false, true), Click::Insert);
        assert_eq!(altar_click(false, false, true, false), Click::Nothing);
    }

    #[test]
    fn the_wand_passes_only_on_a_full_input_and_anything_else_takes_the_input_back() {
        assert_eq!(altar_click(false, true, false, true), Click::Pass);
        assert_eq!(
            altar_click(false, true, false, false),
            Click::Extract(SLOT_INPUT)
        );
        assert_eq!(
            altar_click(false, true, true, false),
            Click::Extract(SLOT_INPUT)
        );
    }

    #[test]
    fn the_latch_holds_after_the_power_goes() {
        let (powered, step_kind) = step(AltarState::default(), true, true, Some(ID));
        assert_eq!(step_kind, Step::Advance);
        assert_eq!(powered, state(1, true, Some(ID)));
        let (unpowered, step_kind) = step(powered, true, false, Some(ID));
        assert_eq!(step_kind, Step::Advance);
        assert_eq!(unpowered, state(2, true, Some(ID)));
    }

    #[test]
    fn a_missing_recipe_clears_the_latch() {
        let (after, step_kind) = step(state(40, true, Some(ID)), true, false, None);
        assert_eq!(step_kind, Step::Reset);
        assert_eq!(after, AltarState::default());
        let (powered, step_kind) = step(AltarState::default(), true, true, None);
        assert_eq!(step_kind, Step::Reset);
        assert_eq!(powered, AltarState::default());
    }

    #[test]
    fn the_craft_lands_on_the_hundredth_active_tick_not_the_ninety_ninth() {
        let mut current = AltarState::default();
        for tick in 1..CRAFT_TICKS {
            let (next, step_kind) = step(current, true, tick == 1, Some(ID));
            assert_eq!(step_kind, Step::Advance, "tick {tick}");
            assert_eq!(next.progress, tick);
            current = next;
        }
        assert_eq!(current.progress, 99);
        let (after, step_kind) = step(current, true, false, Some(ID));
        assert_eq!(step_kind, Step::Craft);
        assert_eq!(after, AltarState::default());
    }

    #[test]
    fn an_empty_input_resets_mid_craft() {
        let (after, step_kind) = step(state(57, true, Some(ID)), false, true, Some(ID));
        assert_eq!(step_kind, Step::Reset);
        assert_eq!(after, AltarState::default());
    }

    #[test]
    fn inactive_keeps_the_recipe_id_but_zeroes_progress() {
        let (after, step_kind) = step(state(12, false, None), true, false, Some(ID));
        assert_eq!(step_kind, Step::Idle);
        assert_eq!(after, state(0, false, Some(ID)));
        let (unmatched, step_kind) = step(state(0, false, Some(ID)), true, false, None);
        assert_eq!(step_kind, Step::Idle);
        assert_eq!(unmatched, state(0, false, None));
    }

    #[test]
    fn the_comparator_reads_zero_empty_and_fifteen_with_any_item() {
        assert_eq!(comparator(&[]), 0);
        assert_eq!(comparator(&[false, false]), 0);
        assert_eq!(comparator(&[true]), 15);
        assert_eq!(comparator(&[false, true]), 15);
        assert_eq!(comparator(&[true, true]), 15);
    }

    #[test]
    fn the_item_particle_spans_the_pedestal_top_and_flies_at_the_altar() {
        let altar = [10, 64, -5];
        let ped = [13, 64, -5];
        let close = |got: [f64; 3], want: [f64; 3]| {
            for (g, w) in got.into_iter().zip(want) {
                assert!((g - w).abs() < 1e-12, "{got:?} vs {want:?}");
            }
        };
        let (low, velocity) = item_particle(ped, altar, [0.0; 3]);
        close(low, [13.4, 65.2, -4.6]);
        assert_eq!(velocity, [-3.0, 0.25, 0.0]);
        let (high, velocity) = item_particle(ped, altar, [1.0; 3]);
        close(high, [13.6, 65.4, -4.4]);
        assert_eq!(velocity, [-3.0, 0.25, 0.0]);
        let (_, diagonal) = item_particle([8, 64, -7], altar, [0.5; 3]);
        assert_eq!(diagonal, [2.0, 0.25, 2.0]);
    }

    #[test]
    fn any_unloaded_offset_means_no_pedestals_and_missing_ones_are_skipped() {
        let all = [true; MAX_INGREDIENTS];
        assert_eq!(present_pedestals(all, all), (0..8).collect::<Vec<_>>());
        let mut unloaded = all;
        unloaded[6] = false;
        assert!(present_pedestals(unloaded, all).is_empty());
        let mut gaps = all;
        gaps[1] = false;
        gaps[4] = false;
        assert_eq!(present_pedestals(all, gaps), vec![0, 2, 3, 5, 6, 7]);
    }

    #[test]
    fn later_pedestals_move_up_a_cell_and_empty_slots_stay_in_place() {
        let cells = cells(Some('i'), [Some('a'), None, Some('c')]);
        assert_eq!(
            cells,
            [
                Some('i'),
                Some('a'),
                None,
                Some('c'),
                None,
                None,
                None,
                None,
                None
            ]
        );
        let full = super::cells(None, (0..20).map(Some));
        assert_eq!(full[0], None);
        assert_eq!(full[8], Some(7));
    }
}
