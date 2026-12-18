//! The cutter's block (`BlockCircuitCutter`) and its block entity's tick (`TileCircuitCutter`).

use super::host::{self, bench_of, snapshot};
use super::logic::{self, State};
use super::recipe;
use crate::addons::extendedae::CIRCUIT_CUTTER;
use crate::addons::extendedae::machine_kit::power::NetGrid;
use crate::addons::extendedae::machine_kit::{eject, interact, node, orient};
use crate::api::Pos;
use crate::api::device::device_status;
use crate::api::storage::power_usage_multiplier;
use mod_api::*;

pub(super) struct Cutter;

/// `FluidUtil.interactWithFluidHandler`: a bucket (or any fluid container) in hand against the tank.
fn bucket(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    if click.stack.is_none() {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    let Some(level) = player.level(&*host) else { return false };
    let side = Direction::ALL.into_iter().find(|d| d.normal() == click.hit.face);
    if !fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side) {
        return false;
    }
    if let Some(be) = host.block_entity(level, click.pos) {
        let _ = be.sync(host);
    }
    true
}

#[mod_api::sunrise_part]
impl BlockPart for Cutter {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        Some(orient::placement_full(level, event))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if interact::sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(interact::handled(interact::open_menu(host, event.click)))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if interact::sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        if bucket(host, event.click) {
            return Some(InteractionResult::SuccessServer);
        }
        Some(interact::handled(interact::open_menu(host, event.click)))
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        node::remove(host, event.pos);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Cutter {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, handle, snap)) = event.subject.with_view(|v| (v.position(), v.handle(), snapshot(&v))) else { return };
        tick(&mut event.subject, pos, handle, snap);
    }
}

fn tick(scope: &mut BlockEntityScope<'_>, pos: Pos, handle: BlockEntityRef, snap: host::Snapshot) {
    let host = scope.host();
    let Some(level) = host.level(host.dimension()) else { return };
    node::report(host, pos, node::Sides::NotFrontOrBack, 0.0, false);

    let mut state = State::from_nbt(&snap.nbt);
    let mut bench = bench_of(&*host, &snap);

    // Upstream works from the grid's tick manager: a cutter off any grid never ticks.
    if device_status(&*host, pos).is_some() {
        let all = recipe::all(&*host);
        let mult = power_usage_multiplier();
        let limit = |id: &str| host::max_stack(&*host, id);
        let mut grid = NetGrid { host: &*host, pos };
        logic::work_tick(&mut state, &mut bench, &all, mult, &limit, &mut grid);
    }

    let slot_writes = host::slot_changes(&*host, &snap.items, &bench);
    let want = if state.working { "true" } else { "false" };
    if level.block_property(&*host, pos, "working") != Some(want) {
        let _ = level.set_block_property(host, pos, "working", want, BlockUpdateFlags::from_bits_retain(3));
    }

    let data = logic::data_slots(&state, &bench.tank);
    let changed = scope
        .with_view(|mut v| {
            let mut changed = false;
            for (slot, stack) in slot_writes {
                changed |= v.set_item_slot(slot as u32, stack).unwrap_or(false);
            }
            changed |= host::write_state(&mut v, &state);
            changed |= host::write_tank(&mut v, &bench.tank);
            v.set_data_slots(&data);
            changed
        })
        .unwrap_or(false);
    if changed {
        let host = scope.host();
        let _ = handle.set_changed(host);
    }

    if state.auto_export {
        eject::item_slot(scope, pos, super::OUTPUT as u32, Some(CIRCUIT_CUTTER));
    }
}
