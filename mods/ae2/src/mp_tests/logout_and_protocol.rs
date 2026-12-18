//! The addon logout hook and the payload protocol id; addon tables are checked beside their own state.

use super::support::OVERWORLD;
use crate::storage::{closed, opened, viewer_host};

#[test]
fn addon_logout_is_safe_for_unknown_and_repeated_players_and_spares_core_records() {
    let (leaving, staying) = (0x6d70_0601, 0x6d70_0602);
    opened(staying, Some(1), OVERWORLD, [0, 64, 0], "ae2:terminal", false);
    let before = viewer_host(staying);
    for player in [leaving, leaving, 0, u128::MAX] {
        crate::addons::player_logout(player);
    }
    assert!(before.is_some());
    assert_eq!(viewer_host(staying), before);
    closed(staying);
}

#[test]
fn the_payload_protocol_is_the_multiplayer_one() {
    assert_eq!(crate::PROTOCOL, "ae2-mp-1");
    assert_ne!(crate::PROTOCOL, "ae2-eae2-1");
    assert_eq!(crate::api::menu::PROTOCOL, crate::PROTOCOL, "addons register under the same id");
}
