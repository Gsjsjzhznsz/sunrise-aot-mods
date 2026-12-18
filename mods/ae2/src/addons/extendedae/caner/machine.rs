//! The caner's block, its tick (`TileCaner.tickingRequest`) and its `ICraftingMachine` side.

use super::handlers::{plain_fluid, resource_of};
use super::logic::{self, Mode, POWER_MAX, POWER_USAGE, STUFF, Tank};
use crate::addons::extendedae::machine_kit::{eject, interact, node, orient, power};
use crate::api::hosts::{CraftingMachine, PushedPattern};
use crate::api::storage::{key_of_stack, power_usage_multiplier, stack_of_key};
use crate::api::{AeKey, Pos};
use mod_api::*;

pub(super) struct Caner {
    pub(super) water: FluidKey,
}

/// `extractAEPower` on a powered block entity pays from its own buffer only.
struct NoGrid;

impl power::Grid for NoGrid {
    fn extract(&mut self, _ae: f64, _modulate: bool) -> f64 {
        0.0
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Caner {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        let state = orient::placement_full(level, event)?;
        let water = event.fluid.source && event.fluid.fluid == self.water;
        Some(Some(level.state_with_property(state, "waterlogged", if water { "true" } else { "false" })?))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if interact::sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(interact::handled(interact::open_menu(host, event.click)))
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        node::remove(host, event.pos);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Caner {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick(&mut event.subject);
    }
}

fn tick(scope: &mut BlockEntityScope<'_>) {
    let Some((pos, handle, nbt)) = scope.with_view(|v| (v.position(), v.handle(), v.nbt().clone())) else { return };
    let host = scope.host();
    let Some(level) = host.level(host.dimension()) else { return };
    node::report(host, pos, node::Sides::TopAndBottom, 0.0, false);

    let before = power::read(&nbt, POWER_MAX);
    let mut buffer = before;
    if buffer < POWER_MAX {
        let mut grid = power::NetGrid { host: &*host, pos };
        let got = power::Grid::extract(&mut grid, POWER_USAGE.min(POWER_MAX - buffer), true);
        power::inject(&mut buffer, POWER_MAX, got);
    }
    let mode = logic::read_mode(&nbt);
    let worked = buffer >= POWER_USAGE
        && match mode {
            Mode::Fill => fill(scope, level, pos),
            Mode::Empty => empty(scope, level, pos),
        };
    if worked {
        power::draw(&mut buffer, POWER_USAGE, power_usage_multiplier(), &mut NoGrid, true);
    }
    eject_done(scope, pos);

    let changed = scope
        .with_view(|mut v| {
            v.set_data_slots(&[i32::from(mode.ordinal())]);
            let mut saved = Compound::new();
            power::write(&mut saved, buffer);
            let mut changed = worked;
            if buffer != before {
                for (k, t) in saved.iter() {
                    changed |= v.set_nbt(k.clone(), Some(t.clone()));
                }
            }
            changed
        })
        .unwrap_or(false);
    if changed {
        let _ = handle.set_changed(scope.host());
    }
}

/// The one container slot as the item capabilities reach it.
fn slot(level: LevelRef, pos: Pos) -> ItemPlace {
    ItemPlace::BlockEntity { level, pos, side: None, slot: 0 }
}

fn tank_of(scope: &mut BlockEntityScope<'_>) -> Tank {
    scope.with_view(|v| logic::read_tank(v.nbt())).flatten()
}

fn set_tank(scope: &mut BlockEntityScope<'_>, tank: &Tank) -> Result<(), ()> {
    scope.with_view(|mut v| v.set_nbt(JavaString::from(STUFF), Some(logic::tank_tag(tank)))).map(|_| ()).ok_or(())
}

/// `fill`: as much of the tank as the container takes, in one transaction with both.
fn fill(scope: &mut BlockEntityScope<'_>, level: LevelRef, pos: Pos) -> bool {
    scope
        .transaction(|scope, tx| {
            let tank = tank_of(scope);
            let (fluid, held) = tank.as_ref().ok_or(())?;
            let item = slot(level, pos).capability(scope.host(), &ITEM_FLUIDS).ok_or(())?;
            let resource = resource_of(&*scope.host(), fluid.id()).ok_or(())?;
            let offer = (*held).clamp(0, i64::from(u32::MAX)) as u32;
            let went = item.insert(scope.host(), tx, &resource, offer).map_err(|_| ())?.min(offer);
            if went == 0 {
                return Err(());
            }
            set_tank(scope, &logic::drained(&tank, i64::from(went)))
        })
        .is_ok()
}

/// `empty`: the container's first fluid into the tank, only when all that comes out fits.
fn empty(scope: &mut BlockEntityScope<'_>, level: LevelRef, pos: Pos) -> bool {
    scope
        .transaction(|scope, tx| {
            let place = slot(level, pos);
            let contained = fluid_util::first_stack_contained(scope.host(), &place).ok_or(())?;
            let resource = FluidResource::of(&contained);
            let fluid = plain_fluid(&*scope.host(), &resource).ok_or(())?;
            let tank = tank_of(scope);
            let room = logic::room(&tank, &fluid);
            if room == 0 {
                return Err(());
            }
            let item = place.capability(scope.host(), &ITEM_FLUIDS).ok_or(())?;
            let out = item.extract(scope.host(), tx, &resource, contained.amount).map_err(|_| ())?;
            if out == 0 || i64::from(out) > room {
                return Err(());
            }
            set_tank(scope, &logic::filled(&tank, &fluid, i64::from(out)))
        })
        .is_ok()
}

fn held_key(host: &dyn Host, stack: &ItemStack) -> (AeKey, u32) {
    (key_of_stack(host, stack), stack.count())
}

/// `isDone` then `eject`: the container and what is left in the tank back toward the pattern's provider.
fn eject_done(scope: &mut BlockEntityScope<'_>, pos: Pos) {
    let Some((nbt, stack)) = scope.with_view(|v| (v.nbt().clone(), v.item_slot(0).and_then(|s| s.to_owned()))) else { return };
    let Some(side) = logic::read_eject_side(&nbt) else { return };
    let item_count = if let Some(stack) = &stack {
        let (key, count) = held_key(&*scope.host(), stack);
        if !logic::is_done(logic::read_target(&nbt).as_ref(), Some((&key, count))) {
            return;
        }
        count
    } else if logic::read_tank(&nbt).is_some() {
        0
    } else {
        return;
    };
    let host = scope.host();
    let Some(level) = host.level(host.dimension()) else { return };
    let n = side.normal();
    let neighbour = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    // `InternalInventory.wrapExternal` finding none leaves the tank where it is too.
    if level.capability(host, &ITEMS, neighbour, Some(side.opposite())).is_none() {
        return;
    }
    let item_went = item_count == 0 || eject::item_slot_to(scope, pos, 0, side, item_count) == item_count;
    let mut all_fluid_went = true;
    if let Some((fluid, held)) = logic::read_tank(&nbt) {
        let offer = held.clamp(0, i64::from(u32::MAX)) as u32;
        let went = i64::from(eject::fluid_to(scope, pos, side, fluid.id(), offer));
        all_fluid_went = went == held;
        if went > 0 {
            let _ = set_tank(scope, &logic::drained(&Some((fluid, held)), went));
        }
    }
    let handle = scope.with_view(|mut v| {
        if item_went && all_fluid_went {
            for (k, t) in logic::cleared_job() {
                v.set_nbt(k, Some(t));
            }
        }
        v.handle()
    });
    if let Some(handle) = handle {
        let _ = handle.set_changed(scope.host());
    }
}

/// The entity at `pos` when both its slots are empty, with its mode.
fn idle(host: &dyn Host, pos: Pos) -> Option<(BlockEntityRef, Mode)> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, pos)?;
    let nbt = entity.data(host)?;
    let free = logic::read_tank(&nbt).is_none() && matches!(entity.item_slot(host, 0), Ok(None));
    free.then(|| (entity, logic::read_mode(&nbt)))
}

pub(super) struct Machine;

impl CraftingMachine for Machine {
    fn accepts(&self, host: &dyn Host, pos: Pos) -> bool {
        idle(host, pos).is_some()
    }

    fn push(&self, host: &mut dyn ServerHost, pos: Pos, pattern: &PushedPattern<'_>, from: Direction) -> bool {
        let Some((entity, mode)) = idle(&*host, pos) else { return false };
        let Some(job) = logic::plan(mode, pattern.inputs, pattern.outputs) else { return false };
        let Some(stack) = stack_of_key(&*host, &job.container, 1) else { return false };
        if job.tank.as_ref().is_some_and(|(fluid, _)| resource_of(&*host, fluid.id()).is_none()) {
            return false;
        }
        host.transaction(|host, tx| {
            let put = entity.set_item_slot(host, tx, 0, Some(stack)).map_err(|_| ())?;
            let wrote = entity.merge_data_quiet(host, job.data(from)).map_err(|_| ())?;
            (put && wrote).then_some(()).ok_or(())
        })
        .is_ok()
    }
}
