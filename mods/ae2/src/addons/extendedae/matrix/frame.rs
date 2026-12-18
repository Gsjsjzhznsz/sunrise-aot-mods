//! The frame's `shape` (`BlockAssemblerMatrixFrame.getShapeType`): a column when frames continue it on exactly one axis.

use super::FRAME;
use crate::api::Pos;
use mod_api::*;

const SHAPE: &str = "shape";

/// The `shape` values: a lone block, then a column along x, y and z.
pub(super) const SHAPES: [&str; 4] = ["block", "column_x", "column_y", "column_z"];

pub(super) struct Frame;

fn shape(pos: Pos, is_frame: impl Fn(Pos) -> bool) -> &'static str {
    let through = [0, 1, 2].map(|axis| {
        [-1, 1].into_iter().all(|step| {
            let mut side = pos;
            side[axis] += step;
            is_frame(side)
        })
    });
    let [block, x, y, z] = SHAPES;
    match through {
        [true, false, false] => x,
        [false, true, false] => y,
        [false, false, true] => z,
        _ => block,
    }
}

fn shape_in(level: &dyn LevelHost, pos: Pos) -> &'static str {
    shape(pos, |side| level.block_state(side).and_then(|state| level.state_block(state)) == Some(FRAME))
}

#[mod_api::sunrise_part]
impl BlockPart for Frame {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        let pos = event.context.pos;
        let shape = shape_in(level, [pos.x, pos.y, pos.z]);
        Some(Some(level.state_with_property(event.state, SHAPE, shape)?))
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let shape = shape_in(&*level, pos);
        level.set_block_property(pos, SHAPE, shape, BlockUpdateFlags::CLIENTS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Pos = [4, 70, -9];

    fn with_frames(offsets: &[[i32; 3]]) -> &'static str {
        shape(AT, |p| offsets.contains(&[p[0] - AT[0], p[1] - AT[1], p[2] - AT[2]]))
    }

    const X: [[i32; 3]; 2] = [[-1, 0, 0], [1, 0, 0]];
    const Y: [[i32; 3]; 2] = [[0, -1, 0], [0, 1, 0]];
    const Z: [[i32; 3]; 2] = [[0, 0, -1], [0, 0, 1]];

    #[test]
    fn frames_on_both_sides_of_one_axis_make_a_column() {
        assert_eq!(with_frames(&X), "column_x");
        assert_eq!(with_frames(&Y), "column_y");
        assert_eq!(with_frames(&Z), "column_z");
        assert_eq!(with_frames(&[X[0], X[1], Y[0], Z[1]]), "column_x", "one-sided neighbours do not count");
    }

    #[test]
    fn corners_and_ends_are_blocks() {
        assert_eq!(with_frames(&[]), "block");
        assert_eq!(with_frames(&[X[1], Y[1], Z[1]]), "block");
        assert_eq!(with_frames(&[X[0]]), "block");
    }

    #[test]
    fn two_or_three_through_axes_are_blocks() {
        for pair in [[X, Y], [X, Z], [Y, Z]] {
            assert_eq!(with_frames(pair.as_flattened()), "block");
        }
        assert_eq!(with_frames([X, Y, Z].as_flattened()), "block");
    }
}
