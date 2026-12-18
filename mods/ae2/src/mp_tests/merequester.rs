//! Mounted in `merequester::ui`: a screen payload acts only through its sender's own session.

use super::*;
use crate::addons::merequester::block::mp_tests::seed;
use crate::mp_tests::support::{OVERWORLD, StubHost, deliver, isolated};

const PAYLOADS: [&str; 3] = ["toggle 0", "submit 0 1 1", "submit 0 0 1"];

fn requester(pos: Pos) -> RequesterState {
    seed(OVERWORLD, pos);
    assert!(block::mutate_state(OVERWORLD, pos, |state| {
        state.set_slot_key(0, Some(AeKey::item("minecraft:iron_ingot", "", 0, 0)), 8);
        state.set_slot_amount(0, 64);
    }));
    state_at(pos)
}

fn state_at(pos: Pos) -> RequesterState {
    block::snapshot(OVERWORLD, pos).expect("a seeded requester")
}

fn view(player: u128, pos: Pos) {
    with_sessions(|s| s.insert(player, Session { dimension: OVERWORLD.into(), pos, window: Some(1), prev_window: None }));
}

fn viewers() -> Vec<(u128, Pos)> {
    let mut all: Vec<_> = with_sessions(|s| s.iter().map(|(p, session)| (*p, session.pos)).collect());
    all.sort_unstable();
    all
}

#[test]
fn a_player_without_a_session_changes_nothing() {
    isolated(module_path!(), "a_player_without_a_session_changes_nothing", || {
        let (viewer, stranger) = (0xa, 0xb);
        let pos = [1, 64, 1];
        let before = requester(pos);
        view(viewer, pos);
        let mut host = StubHost::new(OVERWORLD);
        host.stand(viewer, [1.5, 64.5, 1.5]);
        host.stand(stranger, [1.5, 64.5, 1.5]);

        for payload in PAYLOADS {
            deliver(&FromClient, &mut host, stranger, payload.as_bytes());
            assert_eq!(state_at(pos), before, "{payload}");
        }
        assert_eq!(viewers(), [(viewer, pos)]);
        assert!(host.take_looked_up().is_empty(), "nothing was synced to anyone");

        for payload in PAYLOADS {
            let before = state_at(pos);
            deliver(&FromClient, &mut host, viewer, payload.as_bytes());
            assert_ne!(state_at(pos), before, "{payload} does change the requester for its viewer");
        }
    });
}

#[test]
fn a_viewer_changes_and_syncs_only_their_own_requester() {
    isolated(module_path!(), "a_viewer_changes_and_syncs_only_their_own_requester", || {
        let (a, b) = (0xa, 0xb);
        let (at_a, at_b) = ([1, 64, 1], [9, 64, 9]);
        let (before_a, before_b) = (requester(at_a), requester(at_b));
        view(a, at_a);
        view(b, at_b);
        let mut host = StubHost::new(OVERWORLD);

        deliver(&FromClient, &mut host, a, b"toggle 0");
        assert_ne!(state_at(at_a), before_a);
        assert_eq!(state_at(at_b), before_b);
        assert_eq!(host.take_looked_up(), [a]);
    });
}

#[test]
fn another_players_logout_keeps_a_session() {
    isolated(module_path!(), "another_players_logout_keeps_a_session", || {
        let (leaving, staying) = (0xa, 0xb);
        let pos = [1, 64, 1];
        let before = requester(pos);
        view(leaving, pos);
        view(staying, pos);
        crate::addons::player_logout(leaving);

        let mut host = StubHost::new(OVERWORLD);
        deliver(&FromClient, &mut host, staying, b"toggle 0");
        assert_ne!(state_at(pos), before);
        assert!(viewers().contains(&(staying, pos)));
    });
}
