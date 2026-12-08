//! The chamber's menu on the server (`ReactionChamberMenu`): slot rules, buttons and the fluid ids each viewer's
//! screen is sent.

use super::host::{self, id_of};
use super::logic::{self, Edit, State};
use crate::addons::advanced_ae::recipes;
use crate::addons::advanced_ae::wire::{self, REACTION_CHAMBER_MENU, TANK_IN, TANK_OUT};
use crate::api::menu::rate_ok;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// The fluid ids sent to each viewer, with the window they were sent for.
static SENT: Mutex<Option<HashMap<u128, (i32, String)>>> = Mutex::new(None);

pub(super) fn forget() {
    *SENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) struct Chamber;

/// `FluidUtil`'s bucket exchange with the cursor: a filled container empties into the tank (only the input takes
/// fluid), an empty one fills from either tank. None when nothing can move.
fn exchange(host: &dyn Host, carried: &ItemStack, tanks: &mut [logic::Tank; 2], tank: usize) -> Option<ItemStack> {
    let states = host.block_states();
    let key = carried.item();
    if let Some(fluid) = key.bucket_fluid(&states) {
        let id = fluid.id(host)?.to_owned();
        let held = tanks[tank].as_ref().filter(|(f, _)| *f == id).map_or(0, |t| t.1);
        let fits = tanks[tank].as_ref().is_none_or(|(f, _)| *f == id) && held + 1000 <= wire::TANK_MB;
        if tank != TANK_IN || !fits || carried.count() != 1 {
            return None;
        }
        tanks[tank] = Some((id, held + 1000));
        return host::item_key(host, "minecraft:bucket").and_then(|k| ItemStack::new(k, 1));
    }
    if host::id_of(host, carried).as_deref() != Some("minecraft:bucket") {
        return None;
    }
    let (id, held) = tanks[tank].clone()?;
    if held < 1000 || carried.count() != 1 {
        return None;
    }
    let bucket = host.fluid_key(&id)?.bucket(&states)?;
    tanks[tank] = (held > 1000).then(|| (id, held - 1000));
    ItemStack::new(bucket, 1)
}

#[mod_api::sunrise_part]
impl MenuPart for Chamber {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        let side = wire::BTN_SIDE..wire::BTN_SIDE + wire::RELATIVE.len() as i32;
        let known = [wire::BTN_FLUSH_IN, wire::BTN_FLUSH_OUT, wire::BTN_AUTO_EXPORT, wire::BTN_TANK_IN, wire::BTN_TANK_OUT, wire::BTN_CLEAR_SIDES];
        if known.contains(&event.id) || side.contains(&event.id) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        if !rate_ok(player) {
            return;
        }
        let Some((nbt, handle)) = event.subject.with_view(|v| (v.nbt().clone(), v.handle())) else { return };
        let mut state = State::from_nbt(&nbt);
        let mut tanks = host::read_tanks(&nbt);
        let edit = match id {
            wire::BTN_TANK_IN | wire::BTN_TANK_OUT => {
                let tank = if id == wire::BTN_TANK_IN { TANK_IN } else { TANK_OUT };
                let host = event.subject.host();
                let Some(held) = event.carried.clone() else { return };
                match exchange(&*host, &held, &mut tanks, tank) {
                    Some(back) => {
                        *event.carried = Some(back);
                        Edit::Tank(tank)
                    }
                    None => Edit::None,
                }
            }
            _ => logic::apply_button(id, &mut state, &mut tanks),
        };
        if edit == Edit::None {
            return;
        }
        let data = host::data_slots(&state, &tanks);
        event.subject.with_view(|mut v| {
            host::write_state(&mut v, &state);
            host::write_tanks(&mut v, &tanks);
            v.set_data_slots(&data);
        });
        let host = event.subject.host();
        let _ = handle.set_changed(host);
        let _ = handle.sync(host);
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.menu != REACTION_CHAMBER_MENU {
            return;
        }
        let item = id_of(host, event.stack).unwrap_or_default();
        let ingredient = || {
            let all = recipes::all(host);
            // A client without the recipes lets it through: the server decides.
            all.is_empty() || recipes::is_ingredient(&all, &item)
        };
        let (place, most) = logic::slot_rule(event.slot, &item, ingredient);
        event.may_place &= place;
        if let Some(most) = most {
            event.max_stack = event.max_stack.min(most);
        }
    }
}

/// The chamber the player has open, and its tanks' fluid ids.
fn open_tanks(host: &dyn ServerHost, player: &PlayerRef) -> Option<(i32, String)> {
    let menu = player.container_menu(host)?;
    if menu.kind(host)?.as_deref() != Some(REACTION_CHAMBER_MENU) {
        return None;
    }
    let MenuSlotBacking::BlockEntity { level, pos, .. } = menu.slot_backing(host, 0)? else { return None };
    let nbt = host.block_entity(level, pos)?.data(host)?;
    let (input, output) = host::tank_ids(&host::read_tanks(&nbt));
    Some((menu.container_id(host)?, wire::encode_tanks(input.as_deref(), output.as_deref())))
}

/// Called for every player each tick: a screen is sent the tanks' fluid ids when it opens and when they change.
pub(super) fn sync_viewers(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else { return };
    let current = open_tanks(&*host, &player);
    let mut sent = SENT.lock().unwrap_or_else(|e| e.into_inner());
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
    let Some((input, output)) = wire::decode_tanks(&text) else { return };
    wire::send_tanks(host, uuid, input.as_deref(), output.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_ids_the_menu_accepts() {
        let side = wire::BTN_SIDE..wire::BTN_SIDE + 6;
        assert!(side.contains(&(wire::BTN_SIDE + 5)));
        assert!(!side.contains(&(wire::BTN_SIDE + 6)));
    }
}
