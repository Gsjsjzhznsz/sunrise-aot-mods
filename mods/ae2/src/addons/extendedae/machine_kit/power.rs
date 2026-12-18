//! The internal AE buffer of a self-contained machine (`internalCurrentPower`) and the draw order: buffer first,
//! then the grid, every amount times AE2's power usage multiplier.

use crate::api::storage::extract_energy;
use crate::api::{Actionable, Pos};
use mod_api::{Compound, Host, JavaString, Tag};

/// The saved key the crank and AE2's machines use.
pub(crate) const KEY: &str = "internalCurrentPower";

/// What a draw asks the grid for.
pub(crate) trait Grid {
    /// Up to `ae` out of the grid, or with `modulate` false what would come.
    fn extract(&mut self, ae: f64, modulate: bool) -> f64;
}

/// The grid of the node at `pos`.
pub(crate) struct NetGrid<'a> {
    pub(crate) host: &'a dyn Host,
    pub(crate) pos: Pos,
}

impl Grid for NetGrid<'_> {
    fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
        extract_energy(self.host, self.pos, ae, if modulate { Actionable::Modulate } else { Actionable::Simulate })
    }
}

/// The buffer saved in `nbt`, within `0..=max`.
pub(crate) fn read(nbt: &Compound, max: f64) -> f64 {
    let stored = match nbt.get(&JavaString::from(KEY)) {
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        Some(Tag::Float(bits)) => f64::from(f32::from_bits(*bits)),
        _ => 0.0,
    };
    if stored.is_finite() { stored.clamp(0.0, max) } else { 0.0 }
}

/// Saves the buffer as the crank and AE2 read it (a Double).
pub(crate) fn write(nbt: &mut Compound, stored: f64) {
    nbt.insert(JavaString::from(KEY), Tag::Double(stored.to_bits()));
}

/// Puts up to `ae` into the buffer, as far as `max` leaves room; what went in.
pub(crate) fn inject(buffer: &mut f64, max: f64, ae: f64) -> f64 {
    if !(ae.is_finite() && ae > 0.0) {
        return 0.0;
    }
    let taken = ae.min((max - *buffer).max(0.0));
    *buffer += taken;
    taken
}

/// `AEBasePoweredBlockEntity.extractAEPower(want, mode, PowerMultiplier.CONFIG)`: `want` config units cost `mult`
/// times as much AE, taken from the buffer first and then the grid. Returns the config units that came. Without
/// `modulate` nothing is taken.
pub(crate) fn draw(buffer: &mut f64, want: f64, mult: f64, grid: &mut dyn Grid, modulate: bool) -> f64 {
    if !(want.is_finite() && want > 0.0 && mult.is_finite() && mult > 0.0) {
        return 0.0;
    }
    let need = want * mult;
    let own = need.min(buffer.max(0.0));
    let from_grid = if own < need { grid.extract(need - own, modulate).clamp(0.0, need - own) } else { 0.0 };
    if modulate {
        *buffer -= own;
    }
    (own + from_grid) / mult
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

    #[test]
    fn the_buffer_pays_before_the_grid() {
        let (mut buffer, mut grid) = (100.0, cell(1000.0));
        assert_eq!(draw(&mut buffer, 60.0, 1.0, &mut grid, true), 60.0);
        assert_eq!((buffer, grid.stored, grid.asked.len()), (40.0, 1000.0, 0));
    }

    #[test]
    fn the_grid_covers_what_the_buffer_lacks() {
        let (mut buffer, mut grid) = (30.0, cell(1000.0));
        assert_eq!(draw(&mut buffer, 100.0, 1.0, &mut grid, true), 100.0);
        assert_eq!((buffer, grid.stored, grid.asked), (0.0, 930.0, vec![70.0]));
    }

    #[test]
    fn the_multiplier_scales_what_is_taken_not_what_is_returned() {
        let (mut buffer, mut grid) = (50.0, cell(1000.0));
        assert_eq!(draw(&mut buffer, 100.0, 2.0, &mut grid, true), 100.0);
        assert_eq!((buffer, grid.stored), (0.0, 850.0));
    }

    #[test]
    fn a_short_grid_returns_a_part() {
        let (mut buffer, mut grid) = (10.0, cell(20.0));
        assert_eq!(draw(&mut buffer, 100.0, 1.0, &mut grid, true), 30.0);
        assert_eq!((buffer, grid.stored), (0.0, 0.0));
    }

    #[test]
    fn a_simulated_draw_takes_nothing() {
        let (mut buffer, mut grid) = (10.0, cell(500.0));
        assert_eq!(draw(&mut buffer, 100.0, 1.0, &mut grid, false), 100.0);
        assert_eq!((buffer, grid.stored), (10.0, 500.0));
    }

    #[test]
    fn nonsense_amounts_draw_nothing() {
        let (mut buffer, mut grid) = (10.0, cell(500.0));
        for (want, mult) in [(0.0, 1.0), (-5.0, 1.0), (f64::NAN, 1.0), (5.0, 0.0), (5.0, f64::INFINITY)] {
            assert_eq!(draw(&mut buffer, want, mult, &mut grid, true), 0.0);
        }
        assert_eq!((buffer, grid.asked.len()), (10.0, 0));
    }

    #[test]
    fn inject_stops_at_the_cap() {
        let mut buffer = 90.0;
        assert_eq!(inject(&mut buffer, 100.0, 25.0), 10.0);
        assert_eq!(buffer, 100.0);
        assert_eq!(inject(&mut buffer, 100.0, 5.0), 0.0);
        assert_eq!(inject(&mut buffer, 100.0, f64::NAN), 0.0);
    }

    #[test]
    fn the_buffer_saves_as_a_double_and_loads_within_its_cap() {
        let mut nbt = Compound::new();
        write(&mut nbt, 1234.5);
        assert!(matches!(nbt.get(&JavaString::from(KEY)), Some(Tag::Double(_))));
        assert_eq!(read(&nbt, 3200.0), 1234.5);
        assert_eq!(read(&nbt, 1000.0), 1000.0);
        write(&mut nbt, f64::NAN);
        assert_eq!(read(&nbt, 3200.0), 0.0);
        assert_eq!(read(&Compound::new(), 3200.0), 0.0);
    }
}
