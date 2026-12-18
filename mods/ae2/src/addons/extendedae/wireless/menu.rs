//! The menus on the server (`ContainerWirelessConnector`, `ContainerWirelessHub`): cards, disconnect, view sync.

use super::locator;
use super::logic::{self, CARD_SLOTS, CHANNELS, ENERGY_CARD, Kind, Status};
use super::wire::{NET_VIEW, PortView, View, disconnected_port, encode};
use crate::api::channels_in_use;
use crate::api::menu::rate_ok;
use crate::api::storage::grid_status;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The view sent to each viewer, with the window it was sent for.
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

pub(super) struct Menu(pub(super) Kind);

#[mod_api::sunrise_part]
impl MenuPart for Menu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if disconnected_port(self.0, event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let Some(port) = disconnected_port(self.0, event.context.id) else { return };
        if !rate_ok(event.context.player) {
            return;
        }
        let key = self.0.freq_key(port);
        // The block's next tick lets the frequency and its link go.
        let Some(handle) = event.subject.with_view(|mut v| {
            v.set_nbt(key, Some(Tag::Long(0)));
            v.handle()
        }) else {
            return;
        };
        let _ = handle.set_changed(event.subject.host());
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.menu != self.0.menu() || event.slot >= CARD_SLOTS {
            return;
        }
        event.may_place &= event.stack.item().id(host) == Some(ENERGY_CARD);
        event.max_stack = event.max_stack.min(1);
    }
}

/// The connector or hub the player has open, as its window id and view.
fn open_view(host: &dyn ServerHost, player: &PlayerRef) -> Option<(i32, String)> {
    let menu = player.container_menu(host)?;
    let kind = Kind::of_menu(menu.kind(host)?.as_deref()?)?;
    let MenuSlotBacking::BlockEntity { level, pos, .. } = menu.slot_backing(host, 0)? else { return None };
    let nbt = host.block_entity(level, pos)?.data(host)?;
    let now = level.game_time(host)?;
    let dimension = host.dimension();
    let powered = grid_status(host, pos).is_some_and(|s| s.online);
    let freqs = logic::read_freqs(&nbt, kind);
    let (power, partners) = locator::with(|l| {
        let partners: Vec<_> = (0..freqs.len()).map(|port| l.partner(dimension, pos, port, now)).collect();
        (l.power(dimension, pos), partners)
    });
    let ports = freqs
        .iter()
        .zip(partners)
        .map(|(&freq, partner)| {
            let remote = partner.and_then(|at| Some((at, level.block(host, at)?.id(host)?.to_owned())));
            PortView { status: Status::of(freq, remote.is_some(), powered), remote }
        })
        .collect();
    let view = View {
        power: power.unwrap_or_else(|| logic::idle_power([], 0)),
        used: channels_in_use(host, pos).unwrap_or(0),
        max: CHANNELS,
        ports,
    };
    Some((menu.container_id(host)?, encode(&view)))
}

/// Called for every player each tick: a screen is sent its view when it opens and when it changes.
pub(super) fn sync_viewers(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else { return };
    let current = open_view(&*host, &player);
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
    let _ = player.send_payload(host, &PayloadId(NET_VIEW.to_owned()), PayloadBytes(text.into_bytes()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logout_forgets_what_that_player_was_sent() {
        const LEFT: u128 = 0x1F00_0001;
        const STAYED: u128 = 0x1F00_0002;
        seed_sent(LEFT);
        seed_sent(STAYED);
        player_logout(LEFT);
        assert!(!has_sent(LEFT));
        assert!(has_sent(STAYED));
        player_logout(STAYED);
        assert!(!has_sent(STAYED));
    }
}
