//! Ejecting into the neighbours (`FCUtil.ejectInv`): each move is one transaction with the machine's own slot.

use crate::api::Pos;
use mod_api::{BlockEntityScope, Direction, FLUIDS, FluidResource, FluidStack, ITEMS, ItemResource, ItemStack};

fn neighbour(pos: Pos, side: Direction) -> Pos {
    let n = side.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

/// The sides to try, in `Direction::ALL` order, without those whose neighbour is block `skip`.
pub(crate) fn targets(skip: Option<&str>, block_at: &dyn Fn(Direction) -> Option<String>) -> Vec<Direction> {
    Direction::ALL.into_iter().filter(|side| skip.is_none_or(|id| block_at(*side).as_deref() != Some(id))).collect()
}

/// Offers `count` through `sides` in turn until all are taken; what `offer` took in total.
pub(crate) fn spread(sides: &[Direction], count: u32, offer: &mut dyn FnMut(Direction, u32) -> u32) -> u32 {
    let mut moved = 0;
    for side in sides {
        if moved >= count {
            break;
        }
        moved += offer(*side, count - moved).min(count - moved);
    }
    moved
}

/// Moves up to `count` of the stack in item slot `slot` into the neighbour on `side` (one transaction with the
/// slot); what moved.
pub(crate) fn item_slot_to(scope: &mut BlockEntityScope<'_>, pos: Pos, slot: u32, side: Direction, count: u32) -> u32 {
    let target = neighbour(pos, side);
    let moved = scope.transaction(|scope, tx| {
        let level = {
            let host = scope.host();
            host.level(host.dimension()).ok_or(())?
        };
        let handler = level.capability(scope.host(), &ITEMS, target, Some(side.opposite())).ok_or(())?;
        let stack = scope.with_view(|v| v.item_slot(slot).and_then(|s| s.to_owned())).flatten().ok_or(())?;
        let n = count.min(stack.count());
        let went = handler.insert(scope.host(), tx, &ItemResource::of(&stack), n).map_err(|_| ())?.min(n);
        if went == 0 {
            return Err(());
        }
        scope.with_view(|mut v| v.set_item_slot(slot, remainder(&stack, went))).ok_or(())?.map_err(|_| ())?;
        Ok::<u32, ()>(went)
    });
    moved.unwrap_or(0)
}

/// Ejects item slot `slot` into every neighbour but a block `skip` (the cutter does not feed another cutter); what
/// moved.
pub(crate) fn item_slot(scope: &mut BlockEntityScope<'_>, pos: Pos, slot: u32, skip: Option<&str>) -> u32 {
    let Some(stack) = scope.with_view(|v| v.item_slot(slot).and_then(|s| s.to_owned())).flatten() else { return 0 };
    let sides = {
        let host = scope.host();
        let Some(level) = host.level(host.dimension()) else { return 0 };
        let host: &dyn mod_api::Host = &*host;
        targets(skip, &|side| level.block(host, neighbour(pos, side)).and_then(|b| b.id(host).map(str::to_owned)))
    };
    spread(&sides, stack.count(), &mut |side, n| item_slot_to(scope, pos, slot, side, n))
}

/// Inserts `amount` mB of fluid `id` into the neighbour on `side` (one transaction); what went in. The caller takes
/// that much out of its own tank.
pub(crate) fn fluid_to(scope: &mut BlockEntityScope<'_>, pos: Pos, side: Direction, id: &str, amount: u32) -> u32 {
    let target = neighbour(pos, side);
    let moved = scope.transaction(|scope, tx| {
        let (level, key) = {
            let host = scope.host();
            (host.level(host.dimension()).ok_or(())?, host.fluid_key(id).ok_or(())?)
        };
        let handler = level.capability(scope.host(), &FLUIDS, target, Some(side.opposite())).ok_or(())?;
        let stack = FluidStack::new(key, amount);
        handler.insert(scope.host(), tx, &FluidResource::of(&stack), amount).map_err(|_| ()).map(|n| n.min(amount))
    });
    moved.unwrap_or(0)
}

/// `stack` after `went` of it moved away; None when none is left.
pub(crate) fn remainder(stack: &ItemStack, went: u32) -> Option<ItemStack> {
    let left = stack.count().checked_sub(went).filter(|n| *n > 0)?;
    let mut out = stack.clone();
    out.set_count(left).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(at: &[(Direction, &str)]) -> impl Fn(Direction) -> Option<String> {
        let at: Vec<(Direction, String)> = at.iter().map(|(d, b)| (*d, (*b).to_owned())).collect();
        move |side| at.iter().find(|(d, _)| *d == side).map(|(_, b)| b.clone())
    }

    #[test]
    fn every_side_is_a_target_without_a_skip() {
        assert_eq!(targets(None, &blocks(&[])), Direction::ALL.to_vec());
    }

    #[test]
    fn a_neighbour_of_the_skipped_block_is_left_out() {
        let at = blocks(&[(Direction::East, "extendedae:circuit_cutter"), (Direction::Up, "minecraft:hopper"), (Direction::West, "extendedae:circuit_cutter")]);
        let got = targets(Some("extendedae:circuit_cutter"), &at);
        assert_eq!(got, vec![Direction::Down, Direction::Up, Direction::North, Direction::South]);
    }

    #[test]
    fn an_unloaded_neighbour_is_not_the_skipped_block() {
        assert_eq!(targets(Some("extendedae:circuit_cutter"), &blocks(&[])).len(), 6);
    }

    #[test]
    fn spread_offers_the_rest_to_each_side_in_turn() {
        let mut room = [3, 0, 10, 10, 10, 10];
        let mut offered = Vec::new();
        let moved = spread(&Direction::ALL, 15, &mut |side, n| {
            let i = Direction::ALL.iter().position(|d| *d == side).unwrap();
            offered.push((i, n));
            let took = n.min(room[i]);
            room[i] -= took;
            took
        });
        assert_eq!(moved, 15);
        assert_eq!(offered, vec![(0, 15), (1, 12), (2, 12), (3, 2)]);
    }

    #[test]
    fn spread_stops_when_the_sides_run_out() {
        assert_eq!(spread(&[Direction::Up, Direction::Down], 100, &mut |_, n| n.min(7)), 14);
        assert_eq!(spread(&[], 5, &mut |_, n| n), 0);
    }

    #[test]
    fn spread_never_counts_more_than_it_offered() {
        assert_eq!(spread(&[Direction::Up], 4, &mut |_, _| 99), 4);
    }
}
