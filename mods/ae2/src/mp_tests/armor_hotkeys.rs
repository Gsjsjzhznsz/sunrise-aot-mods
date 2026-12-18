//! Mounted in `advanced_ae::armor::hotkeys`: what a client may queue, and that each player has their own queue.

use super::*;
use crate::mp_tests::support::{OVERWORLD, StubHost, deliver, isolated};

fn queued(player: u128) -> Vec<Vec<u8>> {
    INBOX.lock().unwrap().iter().filter(|(p, _)| *p == player).map(|(_, bytes)| bytes.clone()).collect()
}

fn send(player: u128, bytes: &[u8]) {
    deliver(&FromClient, &mut StubHost::new(OVERWORLD), player, bytes);
}

/// Distinct messages, so order and which ones were dropped both show.
fn message(n: usize) -> Vec<u8> {
    encode_action(HotkeyAction::PickCraft, Some([n as i32, 64, 0]))
}

#[test]
fn only_an_empty_tail_or_pick_crafts_target_decodes() {
    for action in HotkeyAction::ALL {
        for tail in 0..=64 {
            let mut bytes = vec![action as u8];
            bytes.resize(1 + tail, 0);
            let valid = tail == 0 || (tail == 12 && action == HotkeyAction::PickCraft);
            assert_eq!(decode_action(&bytes).is_some(), valid, "{action:?} with a {tail}-byte tail");
        }
    }
    for unknown in HotkeyAction::ALL.len()..=255 {
        assert_eq!(decode_action(&[unknown as u8]), None, "{unknown}");
    }
}

#[test]
fn oversized_and_bad_payloads_are_never_queued() {
    isolated(module_path!(), "oversized_and_bad_payloads_are_never_queued", || {
        let player = 0xa;
        let mut oversized = message(0);
        oversized.push(0);
        assert_eq!(oversized.len(), 14);
        let bad: [&[u8]; 6] = [&oversized, &[0; 4096], &[], &[255], &[0, 1], &message(0)[..12]];
        for bytes in bad {
            send(player, bytes);
        }
        assert!(queued(player).is_empty());
        send(player, &message(0));
        assert_eq!(queued(player), [message(0)], "a 13-byte message is the longest accepted");
    });
}

#[test]
fn the_inbox_keeps_eight_per_player_and_players_apart() {
    isolated(module_path!(), "the_inbox_keeps_eight_per_player_and_players_apart", || {
        let (a, b) = (0xa, 0xb);
        let first = |from: usize, count: usize| (from..from + count).map(message).collect::<Vec<_>>();
        for n in 0..20 {
            send(a, &message(n));
        }
        assert_eq!(queued(a), first(0, 8));

        for n in 100..120 {
            send(b, &message(n));
        }
        assert_eq!(queued(b), first(100, 8), "A's full queue costs B nothing");
        assert_eq!(queued(a), first(0, 8));

        assert_eq!(take_inbox(a), first(0, 4));
        assert_eq!(queued(b), first(100, 8));
        for n in 20..40 {
            send(a, &message(n));
        }
        assert_eq!(queued(a), [first(4, 4), first(20, 4)].concat());
    });
}

#[test]
fn another_players_logout_keeps_a_queue() {
    isolated(module_path!(), "another_players_logout_keeps_a_queue", || {
        let (leaving, staying) = (0xa, 0xb);
        send(leaving, &message(1));
        send(staying, &message(2));
        crate::addons::player_logout(leaving);
        assert_eq!(queued(staying), [message(2)]);
    });
}
