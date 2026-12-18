//! ME Wireless Connector and Hub (`WirelessConnect`): dense grid nodes, joined by a grid link per paired frequency.

mod block;
mod highlight;
mod locator;
mod logic;
mod menu;
mod screen;
mod wire;

use crate::api::Pos;
use crate::api::menu::{register_screen_input, register_server_tick, register_world_overlay};
use logic::Kind;
use mod_api::*;

pub(crate) const WIRELESS_CONNECTOR_MENU: &str = "extendedae:wireless_connector";
pub(crate) const WIRELESS_HUB_MENU: &str = "extendedae:wireless_hub";

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for kind in Kind::ALL {
        let ty = r.block_entity_type(kind.block()).blocks(&[kind.block()]).ticker_when(|_, _, _| true).build();
        if let Err(e) = r.block_entity_part(&ty, block::Wireless(kind)) {
            panic!("extendedae: {} block entity: {e}", kind.block());
        }
        let key = r.block_key(kind.block());
        r.block_container(
            &key,
            ModContainer {
                slots: logic::CARD_SLOTS,
                faces: Default::default(),
                inputs: Vec::new(),
                outputs: Vec::new(),
                insert_rules: Vec::new(),
                menu: Some(kind.menu().to_owned()),
            },
        );
        r.menu_part(kind.menu(), menu::Menu(kind));
    }
    register_server_tick(menu::sync_viewers);
    register_screen_input(WIRELESS_CONNECTOR_MENU, highlight::no_key, highlight::no_char, Some(highlight::tick));
    register_world_overlay(highlight::draw);
    screen::register(r);
}

/// Drops the loaded ends and what viewers were sent.
pub(crate) fn forget_all() {
    locator::forget();
    menu::forget();
}

pub(crate) fn client_forget() {
    screen::client_forget();
    highlight::forget();
}

pub(crate) fn player_logout(player: u128) {
    menu::player_logout(player);
}

#[cfg(test)]
pub(crate) use menu::{has_sent, seed_sent};

/// What a setup kit's write did, or would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SetFreq {
    Done,
    /// A hub with all eight ports linked (`OUT_OF_PORT`).
    NoPort,
    /// No loaded connector or hub there (`MISSING`).
    NotWireless,
}

pub(crate) fn is_wireless_block(id: &str) -> bool {
    Kind::of_block(id).is_some()
}

/// A random non-zero frequency unused in this process.
pub(crate) fn new_frequency() -> i64 {
    locator::new_frequency()
}

/// Whether two positions of one level are within `wirelessMaxRange` (else `OUT_OF_RANGE`).
pub(crate) fn in_range(a: Pos, b: Pos) -> bool {
    logic::in_range(a, b)
}

/// What `set_frequency` would answer at `pos`, writing nothing: ask it of both ends before writing either.
pub(crate) fn check_frequency(host: &dyn ServerHost, pos: Pos) -> SetFreq {
    match target(host, pos) {
        Ok(_) => SetFreq::Done,
        Err(refused) => refused,
    }
}

/// A connector takes `freq` in the host's level; a hub gives it to its first unlinked port.
pub(crate) fn set_frequency(host: &mut dyn ServerHost, pos: Pos, freq: i64) -> SetFreq {
    let (entity, kind, port, now) = match target(&*host, pos) {
        Ok(found) => found,
        Err(refused) => return refused,
    };
    let mut data = Compound::new();
    data.insert(kind.freq_key(port), Tag::Long(freq));
    if entity.merge_data(host, data).is_err() {
        return SetFreq::NotWireless;
    }
    locator::mark_used(freq);
    let dimension = host.dimension();
    // Claimed now, so a second write in this tick sees the port as linked.
    locator::with(|l| l.claim(dimension, pos, port, freq, now));
    SetFreq::Done
}

/// The entity, kind and port a write at `pos` goes to, and the level's time.
fn target(host: &dyn ServerHost, pos: Pos) -> Result<(BlockEntityRef, Kind, usize, i64), SetFreq> {
    let dimension = host.dimension();
    let level = host.level(dimension).ok_or(SetFreq::NotWireless)?;
    let kind = level.block(host, pos).and_then(|b| b.id(host)).and_then(Kind::of_block).ok_or(SetFreq::NotWireless)?;
    let entity = host.block_entity(level, pos).ok_or(SetFreq::NotWireless)?;
    let now = level.game_time(host).ok_or(SetFreq::NotWireless)?;
    let port = locator::with(|l| logic::open_port(kind, |port| l.partner(dimension, pos, port, now).is_some()));
    Ok((entity, kind, port.ok_or(SetFreq::NoPort)?, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_connector_and_hub_are_wireless_blocks() {
        assert!(is_wireless_block("extendedae:wireless_connect"));
        assert!(is_wireless_block("extendedae:wireless_hub"));
        assert!(!is_wireless_block("extendedae:wireless_tool"));
        assert!(!is_wireless_block("ae2:wireless_access_point"));
    }
}
