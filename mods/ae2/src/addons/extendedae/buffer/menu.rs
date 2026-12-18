//! The menu on the server: slot clicks as buttons, cursor containers filled and emptied, shift-clicks out.

use super::handler::{Resource, capacity, fluid_what, item_stack, item_what};
use super::slots::{self, FLUID_CAPACITY, Kind, SLOTS, Stored};
use crate::addons::extendedae::machine_kit::eject::remainder;
use crate::api::menu::rate_ok;
use mod_api::*;

const RIGHT: i32 = 1 << 6;
const SHIFT: i32 = 1 << 7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Press {
    pub(super) slot: usize,
    pub(super) right: bool,
    pub(super) shift: bool,
}

impl Press {
    pub(super) fn id(self) -> i32 {
        self.slot as i32 | if self.right { RIGHT } else { 0 } | if self.shift { SHIFT } else { 0 }
    }

    fn of(id: i32) -> Option<Self> {
        let slot = usize::try_from(id & !(RIGHT | SHIFT)).ok().filter(|s| *s < SLOTS)?;
        (id >= 0).then_some(Self { slot, right: id & RIGHT != 0, shift: id & SHIFT != 0 })
    }
}

/// What a container did to a slot: the fluid moved, whether it left the slot, and the container afterwards.
struct Exchange {
    fluid: FluidResource,
    filled: bool,
    container: Option<ItemStack>,
}

/// Runs `f` on a copy of one of `stack` through its `ITEM_FLUIDS`; nothing changes when it answers None.
fn with_container<T>(
    host: &mut dyn ServerHost,
    stack: &ItemStack,
    f: impl FnOnce(&mut dyn ServerHost, &TransactionContext, &dyn ResourceHandler<FluidResource>) -> Option<T>,
) -> Option<(T, Option<ItemStack>)> {
    let mut one = stack.clone();
    one.set_count(1).ok()?;
    host.scratch_stack(one, |host, tx, place| {
        let handler = place.capability(host, &ITEM_FLUIDS).ok_or(())?;
        f(host, tx, &*handler).ok_or(())
    })
    .ok()
}

/// The slot's fluid into the container, as much as it takes.
fn fill_container(host: &mut dyn ServerHost, stack: &ItemStack, slot: &mut Option<Stored>) -> Option<Exchange> {
    let held = slot.clone().filter(|s| s.what.kind == Kind::Fluid)?;
    let fluid = FluidResource::of_what(&held.what)?;
    let (moved, container) = with_container(host, stack, |host, tx, h| {
        h.insert(host, tx, &fluid, held.amount).ok().filter(|n| *n > 0)
    })?;
    slots::extract(slot, &held.what, moved);
    Some(Exchange { fluid, filled: true, container })
}

/// The container's fluid into an empty slot or one holding the same fluid.
fn empty_container(host: &mut dyn ServerHost, stack: &ItemStack, slot: &mut Option<Stored>) -> Option<Exchange> {
    let before = slot.clone();
    let ((what, fluid, moved), container) = with_container(host, stack, |host, tx, h| {
        let (fluid, amount) = (0..h.size(host)).find_map(|i| h.resource(host, i).map(|r| (r, h.amount(host, i))).filter(|(_, n)| *n > 0))?;
        let what = fluid_what(&*host, &fluid.to_stack(1))?;
        let room = match &before {
            None => FLUID_CAPACITY,
            Some(s) if s.what == what => FLUID_CAPACITY.saturating_sub(s.amount),
            Some(_) => 0,
        };
        let moved = h.extract(host, tx, &fluid, amount.min(room)).ok().filter(|n| *n > 0)?;
        Some((what, fluid, moved))
    })?;
    slots::insert(slot, &what, moved, FLUID_CAPACITY);
    Some(Exchange { fluid, filled: false, container })
}

/// A fluid slot takes any click with a container; an empty slot empties one only on a right click.
fn exchange(host: &mut dyn ServerHost, stack: &ItemStack, slot: &mut Option<Stored>, right: bool) -> Option<Exchange> {
    match slot.as_ref().map(|s| s.what.kind) {
        Some(Kind::Fluid) => fill_container(host, stack, slot).or_else(|| empty_container(host, stack, slot)),
        None if right => empty_container(host, stack, slot),
        _ => None,
    }
}

fn sound(host: &mut dyn ServerHost, player: u128, done: &Exchange) {
    let Some(key) = done.fluid.fluid().key() else { return };
    let sound = {
        let states = host.block_states();
        if done.filled { key.pickup_sound(&states) } else { key.empty_sound(&states) }
    };
    if let (Some(sound), Some(p)) = (sound, host.player(player)) {
        let _ = p.play_sound(host, sound, SoundSource::Players, 1.0, 1.0);
    }
}

/// One of the cursor's containers became `container`: onto the cursor if it emptied, else into the inventory.
fn put_container(host: &mut dyn ServerHost, player: u128, carried: &mut Option<ItemStack>, container: Option<ItemStack>) {
    *carried = carried.take().and_then(|s| remainder(&s, 1));
    let Some(container) = container else { return };
    if carried.is_none() {
        *carried = Some(container);
    } else if let Some(p) = host.player(player) {
        let _ = p.give_stack(host, container);
    }
}

/// `quickMoveStack` out of the buffer: matching stacks first, then empty ones, hotbar before the main rows.
fn give(host: &mut dyn ServerHost, player: u128, slot: &mut Option<Stored>) -> bool {
    let Some(held) = slot.clone().filter(|s| s.what.kind == Kind::Item) else { return false };
    let Some(stack) = item_stack(&held.what, held.amount) else { return false };
    let resource = ItemResource::of(&stack);
    let moved = host.transaction(|host, tx| {
        let mut done = 0;
        for matching in [true, false] {
            for inventory in (0..9).rev().chain((9..36).rev()) {
                let place = ItemPlace::PlayerSlot { player, slot: inventory };
                let there = place.resource(host);
                if done < held.amount && there.as_ref().map_or(!matching, |r| matching && *r == resource) {
                    done += place.insert(host, tx, &resource, held.amount - done).map_err(|_| ())?;
                }
            }
        }
        Ok::<u32, ()>(done)
    });
    let moved = moved.unwrap_or(0);
    slots::extract(slot, &held.what, moved);
    moved > 0
}

/// A click on the slot with the cursor's stack; whether the slot changed.
fn press(host: &mut dyn ServerHost, player: u128, press: Press, slot: &mut Option<Stored>, carried: &mut Option<ItemStack>) -> bool {
    if press.shift {
        return give(host, player, slot);
    }
    if let Some(stack) = carried.clone()
        && let Some(done) = exchange(host, &stack, slot, press.right)
    {
        put_container(host, player, carried, done.container.clone());
        sound(host, player, &done);
        return true;
    }
    let mut cursor = match carried {
        Some(stack) => match item_what(&*host, stack) {
            Some(what) => Some(Stored { what, amount: stack.count() }),
            None => return false,
        },
        None => None,
    };
    let limit = |what: &slots::What| capacity(&*host, what);
    if !slots::click(slot, &mut cursor, press.right, &limit) {
        return false;
    }
    *carried = cursor.and_then(|c| item_stack(&c.what, c.amount));
    true
}

pub(super) struct Clicks;

#[mod_api::sunrise_part]
impl MenuPart for Clicks {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if Press::of(event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, Some(pressed)) = (event.context.player, Press::of(event.context.id)) else { return };
        if !rate_ok(player) {
            return;
        }
        let Some((mut all, handle)) = event.subject.with_view(|v| (slots::read(v.nbt()), v.handle())) else { return };
        let host = event.subject.host();
        if !press(host, player, pressed, &mut all[pressed.slot], event.carried) {
            return;
        }
        event.subject.with_view(|mut v| v.set_nbt(JavaString::from(slots::KEY), Some(slots::write(&all))));
        let host = event.subject.host();
        let _ = handle.set_changed(host);
        let _ = handle.sync(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_ids_round_trip() {
        for slot in [0, 17, 35] {
            for (right, shift) in [(false, false), (true, false), (false, true), (true, true)] {
                let p = Press { slot, right, shift };
                assert_eq!(Press::of(p.id()), Some(p));
            }
        }
        assert_eq!(Press::of(36), None);
        assert_eq!(Press::of(-1), None);
        assert_eq!(Press::of(256), None);
    }
}
