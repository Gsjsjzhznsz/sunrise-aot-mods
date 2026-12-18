//! The cutter's menu on the server (`ContainerCircuitCutter`): slot rules, the auto-export button and the tank's
//! fluid id each viewer's screen is sent.

use super::logic::{self, State};
use super::{BTN_AUTO_EXPORT, CUTTER_MENU, NET_TANK, host, recipe};
use crate::api::menu::rate_ok;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The fluid id sent to each viewer, with the window it was sent for.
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

/// The tank as the payload names it: its fluid id, or `-` when it is empty.
pub(super) const EMPTY: &str = "-";

pub(super) fn encode_tank(fluid: Option<&str>) -> String {
    fluid.unwrap_or(EMPTY).to_owned()
}

pub(super) fn decode_tank(text: &str) -> Option<String> {
    (text != EMPTY && !text.is_empty()).then(|| text.to_owned())
}

pub(super) struct Menu;

#[mod_api::sunrise_part]
impl MenuPart for Menu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.id == BTN_AUTO_EXPORT { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        if !rate_ok(player) {
            return;
        }
        let Some((nbt, handle)) = event.subject.with_view(|v| (v.nbt().clone(), v.handle())) else { return };
        let mut state = State::from_nbt(&nbt);
        if logic::apply_button(id, &mut state).is_none() {
            return;
        }
        let data = logic::data_slots(&state, &host::read_tank(&nbt));
        event.subject.with_view(|mut v| {
            host::write_state(&mut v, &state);
            v.set_data_slots(&data);
        });
        let host = event.subject.host();
        let _ = handle.set_changed(host);
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.menu != CUTTER_MENU {
            return;
        }
        let item = host::id_of(host, event.stack).unwrap_or_default();
        let ingredient = || {
            let all = recipe::all(host);
            // A client without the recipes lets it through: the server decides.
            all.is_empty() || recipe::is_ingredient(&all, &item)
        };
        let (place, most) = logic::slot_rule(event.slot, &item, ingredient);
        event.may_place &= place;
        if let Some(most) = most {
            event.max_stack = event.max_stack.min(most);
        }
    }
}

/// The cutter the player has open, and its tank's fluid.
fn open_tank(host: &dyn ServerHost, player: &PlayerRef) -> Option<(i32, String)> {
    let menu = player.container_menu(host)?;
    if menu.kind(host)?.as_deref() != Some(CUTTER_MENU) {
        return None;
    }
    let MenuSlotBacking::BlockEntity { level, pos, .. } = menu.slot_backing(host, 0)? else { return None };
    let nbt = host.block_entity(level, pos)?.data(host)?;
    let tank = host::read_tank(&nbt);
    Some((menu.container_id(host)?, encode_tank(tank.as_ref().map(|t| t.0.as_str()))))
}

/// Sends the tank's fluid id to `player` on `NET_TANK`.
fn send_tank(host: &mut dyn ServerHost, player: u128, text: &str) {
    if let Some(target) = host.player(player) {
        let _ = target.send_payload(host, &PayloadId(NET_TANK.to_owned()), PayloadBytes(text.as_bytes().to_vec()));
    }
}

/// Called for every player each tick: a screen is sent the tank's fluid id when it opens and when it changes.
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
    send_tank(host, uuid, &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logout_forgets_what_that_player_was_sent() {
        const LEFT: u128 = 0xC700_0001;
        const STAYED: u128 = 0xC700_0002;
        seed_sent(LEFT);
        seed_sent(STAYED);
        player_logout(LEFT);
        assert!(!has_sent(LEFT));
        assert!(has_sent(STAYED));
        player_logout(STAYED);
        assert!(!has_sent(STAYED));
    }

    #[test]
    fn the_tank_payload_round_trips() {
        assert_eq!(decode_tank(&encode_tank(Some("minecraft:water"))), Some("minecraft:water".to_owned()));
        assert_eq!(decode_tank(&encode_tank(None)), None);
        assert_eq!(decode_tank(""), None);
    }

    #[test]
    fn only_the_auto_export_button_is_known() {
        assert_eq!(BTN_AUTO_EXPORT, 1);
        let mut state = State::default();
        assert!(logic::apply_button(BTN_AUTO_EXPORT, &mut state).is_some());
        assert!(logic::apply_button(BTN_AUTO_EXPORT + 1, &mut state).is_none());
    }
}
