//! `ExChargerTESR`: the four items side by side in the block's middle, turned with the block.

use super::block::VIEW;
use super::logic::SLOTS;
use crate::addons::extendedae::machine_kit::orient;
use mod_api::*;

/// Each slot's place across the block.
const X: [f32; SLOTS] = [0.27, 0.4, 0.6, 0.73];
const Y: f32 = 0.375;
const SCALE: f32 = 0.5;

/// The turns (axis, degrees about the middle) that carry a north-facing, unspun model to `facing` and `spin`.
fn turns(facing: Direction, spin: u8) -> impl Iterator<Item = ([f32; 3], f32)> {
    let front = match facing {
        Direction::North => None,
        Direction::South => Some(([0.0, 1.0, 0.0], 180.0)),
        Direction::East => Some(([0.0, 1.0, 0.0], -90.0)),
        Direction::West => Some(([0.0, 1.0, 0.0], 90.0)),
        Direction::Up => Some(([1.0, 0.0, 0.0], 90.0)),
        Direction::Down => Some(([1.0, 0.0, 0.0], -90.0)),
    };
    let roll = (spin % 4 != 0).then(|| ([0.0, 0.0, 1.0], -90.0 * f32::from(spin % 4)));
    front.into_iter().chain(roll)
}

pub(super) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(Tag::List(view)) = event.entity.nbt().get(&JavaString::from(VIEW)) else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let facing = orient::facing_at(host, level, event.pos);
    let spin = orient::spin_at(host, level, event.pos);
    let draw = &mut *event.draw;
    for (x, tag) in X.into_iter().zip(view) {
        let Tag::String(id) = tag else { continue };
        let Some(key) = Identifier::parse(&id.to_string_lossy()).ok().and_then(|id| host.item_key(&id)) else { continue };
        let Some(stack) = ItemStack::new(key, 1) else { continue };
        draw.push();
        for (axis, degrees) in turns(facing, spin) {
            draw.rotate_about(axis, degrees, [0.5, 0.5, 0.5]);
        }
        draw.translate([x, Y, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.0, 0.0, 0.0]);
        draw.scale([SCALE, SCALE, SCALE]);
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_north_facing_unspun_block_is_not_turned() {
        assert_eq!(turns(Direction::North, 0).count(), 0);
    }

    #[test]
    fn the_spin_rolls_after_the_front_is_turned() {
        let got: Vec<_> = turns(Direction::East, 3).collect();
        assert_eq!(got, vec![([0.0, 1.0, 0.0], -90.0), ([0.0, 0.0, 1.0], -270.0)]);
    }
}
