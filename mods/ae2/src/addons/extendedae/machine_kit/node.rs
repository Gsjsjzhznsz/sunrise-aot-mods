//! Grid device nodes with a side mask relative to the block's `facing` and `spin`.

use super::orient::{facing_at, spin_at, top};
use crate::api::Pos;
use crate::api::device::{DeviceNode, remove_device_node, report_device_node};
use mod_api::{Direction, ServerHost};

/// Every side.
pub(crate) const ALL: u8 = 0b11_1111;

/// The node-mask bit of one side (Direction's 3D order: down, up, north, south, west, east).
pub(crate) const fn bit(d: Direction) -> u8 {
    1 << match d {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

/// The mask of the listed sides.
pub(crate) fn mask(sides: &[Direction]) -> u8 {
    sides.iter().fold(0, |m, d| m | bit(*d))
}

/// Every side but the listed ones.
pub(crate) fn except(sides: &[Direction]) -> u8 {
    ALL & !mask(sides)
}

/// Which sides a machine's node connects on, relative to its orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sides {
    All,
    /// Not its front (the inscriber, the charger).
    NotFront,
    /// Its back only (the crystal fixer).
    BackOnly,
    /// Neither front nor back (the circuit cutter).
    NotFrontOrBack,
    /// Its own top and bottom, which its spin turns (the caner).
    TopAndBottom,
}

impl Sides {
    pub(crate) fn mask(self, facing: Direction, spin: u8) -> u8 {
        match self {
            Self::All => ALL,
            Self::NotFront => except(&[facing]),
            Self::BackOnly => bit(facing.opposite()),
            Self::NotFrontOrBack => except(&[facing, facing.opposite()]),
            Self::TopAndBottom => {
                let up = top(facing, spin);
                mask(&[up, up.opposite()])
            }
        }
    }
}

/// Reports the device node at `pos` for this tick, its sides read off the block's `facing` and `spin`.
pub(crate) fn report(host: &mut dyn ServerHost, pos: Pos, sides: Sides, idle_power: f64, requires_channel: bool) {
    let (facing, spin) = host
        .level(host.dimension())
        .map_or((Direction::North, 0), |level| (facing_at(&*host, level, pos), spin_at(&*host, level, pos)));
    let node = DeviceNode::new(sides.mask(facing, spin), idle_power);
    report_device_node(host, pos, if requires_channel { node } else { node.without_channel() });
}

/// The block is gone: its node leaves the grid at once.
pub(crate) fn remove(host: &mut dyn ServerHost, pos: Pos) {
    remove_device_node(host, pos);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_follow_directions_3d_order() {
        assert_eq!(Direction::ALL.map(bit), [1, 2, 4, 8, 16, 32]);
    }

    #[test]
    fn not_front_drops_only_the_facing_side() {
        for f in Direction::ALL {
            for spin in 0..4 {
                assert_eq!(Sides::NotFront.mask(f, spin), ALL & !bit(f), "{f:?} {spin}");
            }
        }
        assert_eq!(Sides::NotFront.mask(Direction::North, 0), 0b11_1011);
    }

    #[test]
    fn back_only_is_the_opposite_of_the_facing_side() {
        for f in Direction::ALL {
            for spin in 0..4 {
                assert_eq!(Sides::BackOnly.mask(f, spin), bit(f.opposite()), "{f:?} {spin}");
            }
        }
        assert_eq!(Sides::BackOnly.mask(Direction::East, 0), bit(Direction::West));
    }

    #[test]
    fn not_front_or_back_keeps_the_four_sides_round_the_axis() {
        for f in Direction::ALL {
            for spin in 0..4 {
                let m = Sides::NotFrontOrBack.mask(f, spin);
                assert_eq!(m.count_ones(), 4, "{f:?} {spin}");
                assert_eq!(m & (bit(f) | bit(f.opposite())), 0);
            }
        }
        assert_eq!(Sides::NotFrontOrBack.mask(Direction::Up, 0), mask(&[Direction::North, Direction::South, Direction::West, Direction::East]));
    }

    #[test]
    fn top_and_bottom_follow_the_facing_and_spin() {
        let vertical = mask(&[Direction::Up, Direction::Down]);
        let east_west = mask(&[Direction::West, Direction::East]);
        let north_south = mask(&[Direction::North, Direction::South]);
        assert_eq!(Sides::TopAndBottom.mask(Direction::North, 0), vertical);
        assert_eq!(Sides::TopAndBottom.mask(Direction::North, 1), east_west);
        assert_eq!(Sides::TopAndBottom.mask(Direction::North, 2), vertical);
        assert_eq!(Sides::TopAndBottom.mask(Direction::East, 1), north_south);
        assert_eq!(Sides::TopAndBottom.mask(Direction::Up, 0), north_south);
        assert_eq!(Sides::TopAndBottom.mask(Direction::Down, 1), east_west);
        for f in Direction::ALL {
            for spin in 0..4 {
                let m = Sides::TopAndBottom.mask(f, spin);
                assert_eq!(m.count_ones(), 2, "{f:?} {spin}");
                assert_eq!(m & (bit(f) | bit(f.opposite())), 0, "{f:?} {spin}");
                assert_eq!(Sides::All.mask(f, spin), ALL);
            }
        }
    }
}
