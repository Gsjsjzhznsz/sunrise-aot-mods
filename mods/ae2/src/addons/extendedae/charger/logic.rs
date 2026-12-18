//! `TileExCharger`'s rules on what each slot holds: `doWork`, `activate` and its inventory filter.

use crate::addons::extendedae::machine_kit::power::{self, Grid};

pub(super) const SLOTS: usize = 4;
pub(super) const BUFFER: f64 = 3200.0;
/// The ticks one run covers: AE2's default `TickRates.Charger`.
pub(super) const RATE: i64 = 10;
const THRESHOLD: f64 = BUFFER - 1.0;
const REFILL: f64 = 800.0;

/// What a slot (or the hand) holds, as the charger sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Held {
    Empty,
    Powered { stored: f64, max: f64, rate: f64 },
    /// A charger recipe's input.
    Raw,
    Other,
}

impl Held {
    /// The inventory filter's `allowInsert`.
    pub(super) fn accepted(self) -> bool {
        matches!(self, Self::Powered { .. } | Self::Raw)
    }

    /// Whether automation may take it out: nothing is left for the charger to do with it.
    pub(super) fn done(self) -> bool {
        match self {
            Self::Powered { stored, max, .. } => stored >= max,
            Self::Other => true,
            Self::Empty | Self::Raw => false,
        }
    }
}

/// What a run did to a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Change {
    /// A powered item now holds this much AE.
    Charge(f64),
    /// A recipe input became its result.
    Transform,
}

struct BufferOnly;

impl Grid for BufferOnly {
    fn extract(&mut self, _: f64, _: bool) -> f64 {
        0.0
    }
}

/// One run over the four slots; the grid refills the buffer after each of them, as upstream does.
pub(super) fn run(
    held: [Held; SLOTS],
    buffer: &mut f64,
    charge_rate: f64,
    mult: f64,
    grid: &mut dyn Grid,
    roll: &mut dyn FnMut() -> f32,
) -> [Option<Change>; SLOTS] {
    let mut changes = [None; SLOTS];
    for (slot, change) in held.into_iter().zip(&mut changes) {
        match slot {
            Held::Powered { stored, max, rate } if stored < max => {
                let want = rate * RATE as f64 * charge_rate;
                let mut got = power::draw(buffer, want, mult, &mut BufferOnly, true);
                let missing = (want - got).min(max - stored);
                if missing > 0.0 {
                    got += grid.extract(missing, true);
                }
                if got > 0.0 {
                    power::inject(buffer, BUFFER, stored + got - max);
                    *change = Some(Change::Charge((stored + got).min(max)));
                }
            }
            Held::Raw if *buffer > THRESHOLD && roll() > 0.8 => {
                power::draw(buffer, BUFFER, mult, &mut BufferOnly, true);
                *change = Some(Change::Transform);
            }
            _ => {}
        }
        if *buffer < THRESHOLD {
            let got = grid.extract(REFILL.min(BUFFER - *buffer), true);
            power::inject(buffer, BUFFER, got);
        }
    }
    changes
}

/// What a use of the block does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    Insert(usize),
    Eject(usize),
    Nothing,
}

/// `activate`: an accepted held item goes into the first empty slot, else the first filled slot comes out.
pub(super) fn activate(filled: [bool; SLOTS], held_accepted: bool) -> Use {
    if held_accepted && let Some(slot) = filled.iter().position(|f| !f) {
        return Use::Insert(slot);
    }
    filled.iter().position(|f| *f).map_or(Use::Nothing, Use::Eject)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Cell {
        stored: f64,
        asked: Vec<f64>,
    }

    impl Grid for Cell {
        fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
            self.asked.push(ae);
            let got = ae.min(self.stored);
            if modulate {
                self.stored -= got;
            }
            got
        }
    }

    fn cell(stored: f64) -> Cell {
        Cell { stored, asked: Vec::new() }
    }

    fn powered(stored: f64) -> Held {
        Held::Powered { stored, max: 20_000.0, rate: 80.0 }
    }

    fn never() -> f32 {
        panic!("no roll expected")
    }

    #[test]
    fn every_slot_charges_at_its_own_rate_from_the_buffer_first() {
        let held = [powered(0.0), Held::Powered { stored: 100.0, max: 20_000.0, rate: 32.0 }, Held::Empty, powered(20_000.0)];
        let (mut buffer, mut grid) = (3200.0, cell(0.0));
        let changes = run(held, &mut buffer, 1.0, 1.0, &mut grid, &mut never);
        assert_eq!(changes, [Some(Change::Charge(800.0)), Some(Change::Charge(420.0)), None, None]);
        assert_eq!(buffer, 3200.0 - 800.0 - 320.0);
    }

    #[test]
    fn the_grid_pays_what_the_buffer_lacks() {
        let held = [powered(0.0), Held::Empty, Held::Empty, Held::Empty];
        let (mut buffer, mut grid) = (300.0, cell(100_000.0));
        let changes = run(held, &mut buffer, 1.0, 1.0, &mut grid, &mut never);
        assert_eq!(changes[0], Some(Change::Charge(800.0)));
        assert_eq!(grid.asked[0], 500.0);
    }

    #[test]
    fn the_charge_rate_and_power_multiplier_scale_the_draw() {
        let held = [powered(0.0), Held::Empty, Held::Empty, Held::Empty];
        let (mut buffer, mut grid) = (3200.0, cell(0.0));
        let changes = run(held, &mut buffer, 2.0, 2.0, &mut grid, &mut never);
        assert_eq!(changes[0], Some(Change::Charge(1600.0)));
        assert_eq!(buffer, 0.0);
    }

    #[test]
    fn what_a_nearly_full_item_cannot_hold_goes_back_to_the_buffer() {
        let held = [powered(19_900.0), Held::Empty, Held::Empty, Held::Empty];
        let (mut buffer, mut grid) = (3200.0, cell(0.0));
        let changes = run(held, &mut buffer, 1.0, 1.0, &mut grid, &mut never);
        assert_eq!(changes[0], Some(Change::Charge(20_000.0)));
        assert_eq!(buffer, 3100.0);
    }

    #[test]
    fn the_buffer_refills_up_to_800_after_every_slot() {
        let (mut buffer, mut grid) = (0.0, cell(100_000.0));
        run([Held::Empty; SLOTS], &mut buffer, 1.0, 1.0, &mut grid, &mut never);
        assert_eq!(grid.asked, [800.0, 800.0, 800.0, 800.0]);
        assert_eq!(buffer, 3200.0);
        run([Held::Empty; SLOTS], &mut buffer, 1.0, 1.0, &mut grid, &mut never);
        assert_eq!(grid.asked.len(), 4);
    }

    #[test]
    fn a_recipe_needs_a_buffer_above_3199() {
        let (mut buffer, mut grid) = (3199.0, cell(0.0));
        let changes = run([Held::Raw; SLOTS], &mut buffer, 1.0, 1.0, &mut grid, &mut never);
        assert_eq!(changes, [None; SLOTS]);
        assert_eq!(buffer, 3199.0);
    }

    #[test]
    fn a_recipe_costs_the_whole_buffer() {
        let (mut buffer, mut grid) = (3200.0, cell(0.0));
        let changes = run([Held::Raw; SLOTS], &mut buffer, 1.0, 1.0, &mut grid, &mut || 0.9);
        assert_eq!(changes, [Some(Change::Transform), None, None, None]);
        assert_eq!(buffer, 0.0);
    }

    #[test]
    fn a_recipe_turns_one_run_in_five() {
        let (mut buffer, mut grid) = (3200.0, cell(0.0));
        let mut rolls = [0.1, 0.8, 0.81, 0.0].into_iter();
        let changes = run([Held::Raw; SLOTS], &mut buffer, 1.0, 1.0, &mut grid, &mut || rolls.next().unwrap());
        assert_eq!(changes, [None, None, Some(Change::Transform), None]);
    }

    #[test]
    fn only_powered_items_and_recipe_inputs_go_in() {
        assert!(powered(0.0).accepted() && powered(20_000.0).accepted() && Held::Raw.accepted());
        assert!(!Held::Other.accepted() && !Held::Empty.accepted());
    }

    #[test]
    fn only_finished_items_come_out() {
        assert!(powered(20_000.0).done() && Held::Other.done());
        assert!(!powered(19_999.0).done() && !Held::Raw.done() && !Held::Empty.done());
    }

    #[test]
    fn activate_fills_the_first_empty_slot_first() {
        assert_eq!(activate([false; SLOTS], true), Use::Insert(0));
        assert_eq!(activate([true, false, true, false], true), Use::Insert(1));
    }

    #[test]
    fn activate_ejects_the_first_filled_slot_when_nothing_goes_in() {
        assert_eq!(activate([false, false, true, true], false), Use::Eject(2));
        assert_eq!(activate([true; SLOTS], true), Use::Eject(0));
        assert_eq!(activate([false; SLOTS], false), Use::Nothing);
    }
}
