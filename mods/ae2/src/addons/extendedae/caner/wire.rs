//! What the caner's server menu and client screen share: ids, buttons and the tank payload.

use super::logic::Tank;
use crate::api::storage::{key_from_string, key_to_string};
use mod_api::{PayloadBytes, PayloadId, ServerHost};

pub(super) const CANER_MENU: &str = "extendedae:caner";
/// Server to client: the open caner's tank (a data slot is a short, a pushed amount may not fit one).
pub(super) const NET_CANER: &str = "extendedae:caner";

pub(super) const BTN_MODE: i32 = 1;
/// A click on the tank with the carried item.
pub(super) const BTN_TANK: i32 = 2;

/// `"<amount>\n<key>"`, empty for an empty tank.
pub(super) fn encode_tank(tank: &Tank) -> String {
    tank.as_ref().map(|(key, amount)| format!("{amount}\n{}", key_to_string(key))).unwrap_or_default()
}

/// None for a malformed payload.
pub(super) fn decode_tank(text: &str) -> Option<Tank> {
    if text.is_empty() {
        return Some(None);
    }
    let (amount, key) = text.split_once('\n')?;
    Some(Some((key_from_string(key)?, amount.parse().ok()?)))
}

pub(super) fn send_tank(host: &mut dyn ServerHost, player: u128, text: String) {
    if let Some(target) = host.player(player) {
        let _ = target.send_payload(host, &PayloadId(NET_CANER.to_owned()), PayloadBytes(text.into_bytes()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::AeKey;

    #[test]
    fn the_tank_payload_round_trips() {
        for tank in [None, Some((AeKey::fluid("minecraft:water", ""), 64_000))] {
            assert_eq!(decode_tank(&encode_tank(&tank)), Some(tank));
        }
        assert_eq!(decode_tank("no newline"), None);
        assert_eq!(decode_tank("x\n~minecraft:water|0|0|"), None);
    }
}
