//! `ContainerCaner` on the server: the mode button, a container clicked on the tank, and the tank each viewer is sent.

use super::handlers::{plain_fluid, resource_of};
use super::logic::{self, STUFF, Tank};
use super::wire::{self, BTN_MODE, BTN_TANK, CANER_MENU};
use crate::api::menu::rate_ok;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The tank sent to each viewer, with the window it was sent for.
static SENT: Mutex<Option<HashMap<u128, (i32, String)>>> = Mutex::new(None);

fn sent() -> MutexGuard<'static, Option<HashMap<u128, (i32, String)>>> {
    SENT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn forget() {
    *sent() = None;
}

pub(super) fn player_logout(player: u128) {
    if let Some(map) = sent().as_mut() {
        map.remove(&player);
    }
}

#[cfg(test)]
pub(crate) fn seed_sent(player: u128) {
    sent().get_or_insert_with(HashMap::new).insert(player, (1, String::new()));
}

#[cfg(test)]
pub(crate) fn has_sent(player: u128) -> bool {
    sent().as_ref().is_some_and(|map| map.contains_key(&player))
}

/// What a tank click leaves: the tank, the cursor, and a container split off a stack.
struct Exchange {
    tank: Tank,
    cursor: Option<ItemStack>,
    spare: Option<ItemStack>,
}

/// AEBaseMenu's `EMPTY_ITEM` for a filled container on the cursor, `FILL_ITEM` for an empty one.
fn exchange(host: &mut dyn ServerHost, carried: ItemStack, tank: &Tank) -> Option<Exchange> {
    let result = host.scratch_slots(carried, |host, tx, copy| {
        let one = ItemPlace::OneByOne(Box::new(copy.clone()));
        let item = one.capability(host, &ITEM_FLUIDS).ok_or(())?;
        if let Some(contained) = fluid_util::first_stack_contained(host, &one) {
            let resource = FluidResource::of(&contained);
            let fluid = plain_fluid(&*host, &resource).ok_or(())?;
            let room = logic::room(tank, &fluid);
            let ask = i64::from(contained.amount).min(room) as u32;
            let out = item.extract(host, tx, &resource, ask).map_err(|_| ())?;
            if out == 0 || i64::from(out) > room {
                return Err(());
            }
            return Ok(logic::filled(tank, &fluid, i64::from(out)));
        }
        let (fluid, held) = tank.as_ref().ok_or(())?;
        let resource = resource_of(&*host, fluid.id()).ok_or(())?;
        let offer = (*held).clamp(0, i64::from(u32::MAX)) as u32;
        let went = item.insert(host, tx, &resource, offer).map_err(|_| ())?.min(offer);
        if went == 0 {
            return Err(());
        }
        Ok(logic::drained(tank, i64::from(went)))
    });
    let (tank, (first, second)) = result.ok()?;
    Some(match first {
        Some(first) => Exchange { tank, cursor: Some(first), spare: second },
        None => Exchange { tank, cursor: second, spare: None },
    })
}

fn give(host: &mut dyn ServerHost, player: u128, stack: &ItemStack) -> bool {
    host.transaction(|host, tx| {
        let place = ItemPlace::PlayerSlot { player, slot: 0 };
        let went = place.insert(host, tx, &ItemResource::of(stack), stack.count()).map_err(|_| ())?;
        (went == stack.count()).then_some(()).ok_or(())
    })
    .is_ok()
}

pub(super) struct Menu;

#[mod_api::sunrise_part]
impl MenuPart for Menu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if [BTN_MODE, BTN_TANK].contains(&event.id) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        if !rate_ok(player) {
            return;
        }
        let Some((nbt, handle)) = event.subject.with_view(|v| (v.nbt().clone(), v.handle())) else { return };
        let (key, value) = match id {
            BTN_MODE => logic::mode_entry(logic::read_mode(&nbt).toggled()),
            BTN_TANK => {
                let Some(carried) = event.carried.clone() else { return };
                let host = event.subject.host();
                let Some(done) = exchange(host, carried, &logic::read_tank(&nbt)) else { return };
                if done.spare.as_ref().is_some_and(|spare| !give(host, player, spare)) {
                    return;
                }
                *event.carried = done.cursor;
                (JavaString::from(STUFF), logic::tank_tag(&done.tank))
            }
            _ => return,
        };
        event.subject.with_view(|mut v| v.set_nbt(key, Some(value)));
        let _ = handle.set_changed(event.subject.host());
    }

    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main && event.menu == CANER_MENU {
            event.max_stack = event.max_stack.min(1);
        }
    }
}

/// The caner the player has open: its window and its tank as sent.
fn open_tank(host: &dyn ServerHost, player: &PlayerRef) -> Option<(i32, String)> {
    let menu = player.container_menu(host)?;
    if menu.kind(host)?.as_deref() != Some(CANER_MENU) {
        return None;
    }
    let MenuSlotBacking::BlockEntity { level, pos, .. } = menu.slot_backing(host, 0)? else { return None };
    let nbt = host.block_entity(level, pos)?.data(host)?;
    Some((menu.container_id(host)?, wire::encode_tank(&logic::read_tank(&nbt))))
}

/// Called for every player each tick: a screen is sent the tank when it opens and when it changes.
pub(super) fn sync_viewers(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else { return };
    let current = open_tank(&*host, &player);
    let mut sent = sent();
    let map = sent.get_or_insert_with(HashMap::new);
    let Some((window, text)) = current else {
        map.remove(&uuid);
        return;
    };
    if map.get(&uuid).is_some_and(|(w, t)| *w == window && *t == text) {
        return;
    }
    map.insert(uuid, (window, text.clone()));
    drop(sent);
    wire::send_tank(host, uuid, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logout_forgets_what_that_player_was_sent() {
        const LEFT: u128 = 0xCA00_0001;
        const STAYED: u128 = 0xCA00_0002;
        seed_sent(LEFT);
        seed_sent(STAYED);
        player_logout(LEFT);
        assert!(!has_sent(LEFT));
        assert!(has_sent(STAYED));
        player_logout(STAYED);
        assert!(!has_sent(STAYED));
    }
}
