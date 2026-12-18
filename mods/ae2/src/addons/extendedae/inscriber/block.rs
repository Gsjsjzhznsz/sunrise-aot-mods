//! The inscriber's block (`BlockExInscriber`) and its block entity's tick (`TileExInscriber.tickingRequest`).

use super::host::{self, Snapshot, held_fe, js, snapshot, threads_of};
use super::logic::{self, AE_PER_STEP, INTERNAL_MAX, Part, SLOTS, Settings, THREADS};
use super::render;
use crate::addons::extendedae::machine_kit::eject::{item_slot_to, remainder, spread};
use crate::addons::extendedae::machine_kit::interact::{handled, open_menu, sneaking};
use crate::addons::extendedae::machine_kit::node::{self, Sides};
use crate::addons::extendedae::machine_kit::{orient, power};
use crate::api::Pos;
use crate::api::machines::{InscriberResult, inscriber_recipe, inscriber_speed};
use crate::api::storage::{ae_per_fe, power_usage_multiplier};
use mod_api::*;

pub(super) struct ExInscriber;

#[mod_api::sunrise_part]
impl BlockPart for ExInscriber {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        Some(orient::placement_full(level, event))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(handled(open_menu(host, event.click)))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(handled(open_menu(host, event.click)))
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        node::remove(host, event.pos);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ExInscriber {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(host::update_tag(event.entity.nbt()))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::submit(host, event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, handle, snap)) = event.subject.with_view(|v| (v.position(), v.handle(), snapshot(&v))) else { return };
        tick(&mut event.subject, pos, handle, snap);
    }
}

/// Whether the output slot takes `result` whole.
fn room(host: &dyn Host, result: &ItemStack, out: Option<&ItemStack>) -> bool {
    out.is_none_or(|o| o.is_stackable_with(result) && o.count() + result.count() <= host.max_stack_size(o.item()).unwrap_or(64).max(1))
}

/// How many speed cards the card slots hold.
fn speed_cards(host: &dyn Host, items: &[Option<ItemStack>]) -> usize {
    items[logic::CARD_FROM..].iter().flatten().filter(|s| host::id_of(host, s).as_deref() == Some(logic::SPEED_CARD)).map(|s| s.count() as usize).sum()
}

/// `InscriberThread`'s craft: the middle (and with a press recipe both presses) lose one, the result joins the output.
fn craft(items: &mut [Option<ItemStack>], dirty: &mut [bool; SLOTS], thread: usize, job: InscriberResult) {
    let used: &[Part] = if job.press { &[Part::Top, Part::Middle, Part::Bottom] } else { &[Part::Middle] };
    for part in used {
        let i = logic::slot(thread, *part);
        items[i] = items[i].as_ref().and_then(|s| remainder(s, 1));
        dirty[i] = true;
    }
    let out = logic::slot(thread, Part::Output);
    items[out] = match items[out].take() {
        Some(mut held) => {
            let total = held.count() + job.result.count();
            let _ = held.set_count(total);
            Some(held)
        }
        None => Some(job.result),
    };
    dirty[out] = true;
}

fn tick(scope: &mut BlockEntityScope<'_>, pos: Pos, handle: BlockEntityRef, snap: Snapshot) {
    let host = scope.host();
    node::report(host, pos, Sides::NotFront, 0.0, true);

    let settings = Settings::from_nbt(&snap.nbt);
    let before = threads_of(&snap.nbt);
    let mut threads = before;
    let mut items = snap.items.clone();
    let mut dirty = [false; SLOTS];
    let mut buffer = power::read(&snap.nbt, INTERNAL_MAX);
    let held = held_fe(&snap.nbt);
    let fe_left = logic::fe_into_buffer(held, &mut buffer, ae_per_fe());
    let speed = inscriber_speed(speed_cards(&*host, &items));
    let mult = power_usage_multiplier();
    {
        let host: &dyn Host = &*host;
        let mut grid = power::NetGrid { host, pos };
        for (t, thread) in threads.iter_mut().enumerate() {
            let stack = |part: Part| items[logic::slot(t, part)].as_ref();
            let job = stack(Part::Middle).and_then(|middle| inscriber_recipe(host, stack(Part::Top), middle, stack(Part::Bottom)));
            let can_work = job.as_ref().is_some_and(|j| room(host, &j.result, stack(Part::Output)));
            let want = AE_PER_STEP * f64::from(speed);
            let pay = || {
                let all_there = |got: f64| got >= want - 0.01;
                all_there(power::draw(&mut buffer, want, mult, &mut grid, false)) && all_there(power::draw(&mut buffer, want, mult, &mut grid, true))
            };
            if thread.tick(can_work, speed, pay)
                && can_work
                && let Some(job) = job
            {
                craft(&mut items, &mut dirty, t, job);
            }
        }
    }

    let look = host::look_of(&*host, &items, &threads);
    let data = logic::data_slots(&threads, &settings);
    let (changed, looked) = scope
        .with_view(|mut v| {
            let mut changed = false;
            for (slot, _) in dirty.iter().enumerate().filter(|(_, d)| **d) {
                changed |= v.set_item_slot(slot as u32, items[slot].clone()).unwrap_or(false);
            }
            changed |= threads != before && host::write_threads(&mut v, &threads);
            if (buffer - power::read(v.nbt(), INTERNAL_MAX)).abs() > f64::EPSILON {
                let mut tmp = Compound::new();
                power::write(&mut tmp, buffer);
                changed |= tmp.iter().fold(false, |c, (k, t)| c | v.set_nbt(k.clone(), Some(t.clone())));
            }
            if fe_left != held {
                changed |= v.set_nbt(js("energy"), Some(Tag::Int(fe_left)));
            }
            let looked = host::write_look(&mut v, &look);
            v.set_data_slots(&data);
            (changed || looked, looked)
        })
        .unwrap_or((false, false));
    let host = scope.host();
    if changed {
        let _ = handle.set_changed(host);
    }
    if looked {
        let _ = handle.sync(host);
    }

    if settings.auto_export {
        export(scope, pos, &settings);
    }
}

/// The sides auto-export tries: all, but with separate sides not those that reach the presses.
fn export_sides(settings: &Settings) -> Vec<Direction> {
    Direction::ALL.into_iter().filter(|d| !(settings.separate_sides && matches!(d, Direction::Up | Direction::Down))).collect()
}

/// `pushOutResult`: each thread's output into what is beside it, each move one transaction with the slot.
fn export(scope: &mut BlockEntityScope<'_>, pos: Pos, settings: &Settings) {
    let sides = export_sides(settings);
    for t in 0..THREADS {
        let slot = logic::slot(t, Part::Output) as u32;
        let Some(count) = scope.with_view(|v| v.item_slot(slot).and_then(|s| s.to_owned()).map(|s| s.count())).flatten() else { continue };
        spread(&sides, count, &mut |side, n| item_slot_to(scope, pos, slot, side, n));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_export_leaves_the_presses_alone_with_separate_sides() {
        let all = export_sides(&Settings::default());
        assert_eq!(all, Direction::ALL.to_vec());
        let separate = export_sides(&Settings { separate_sides: true, ..Settings::default() });
        assert_eq!(separate, [Direction::North, Direction::South, Direction::West, Direction::East]);
    }
}
