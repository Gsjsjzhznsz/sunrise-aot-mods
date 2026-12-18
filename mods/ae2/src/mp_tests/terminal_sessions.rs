//! Core terminal records and message budgets are per player.

use super::support::{NETHER, OVERWORLD, StubHost};
use crate::api::Pos;
use crate::storage::{closed, opened, opened_remote, rate_ok, viewer_for_button};

const TERMINAL: &str = "ae2:terminal";
const CHEST: &str = "ae2:chest";

fn centre(pos: Pos) -> [f64; 3] {
    pos.map(|c| f64::from(c) + 0.5)
}

fn record(pos: Pos, block: &str, chest: bool) -> Option<(Pos, String, bool)> {
    Some((pos, block.to_owned(), chest))
}

#[test]
fn two_players_records_do_not_cross() {
    let (a, b, nobody) = (0x6d70_0101, 0x6d70_0102, 0x6d70_0103);
    let (at_a, at_b) = ([0, 64, 0], [100, 64, 0]);
    let mut host = StubHost::new(OVERWORLD);
    host.stand(a, centre(at_a));
    host.stand(b, centre(at_b));
    host.stand(nobody, centre(at_a));
    opened(a, Some(1), OVERWORLD, at_a, TERMINAL, false);
    opened(b, Some(1), OVERWORLD, at_b, CHEST, true);

    assert_eq!(viewer_for_button(&host, a), record(at_a, TERMINAL, false));
    assert_eq!(viewer_for_button(&host, b), record(at_b, CHEST, true));
    assert_eq!(viewer_for_button(&host, nobody), None, "standing at a terminal someone else opened");

    host.stand(b, centre(at_a));
    assert_eq!(viewer_for_button(&host, b), None, "A's terminal is no reach for B's record");

    host.stand(b, centre(at_b));
    closed(a);
    assert_eq!(viewer_for_button(&host, a), None);
    assert_eq!(viewer_for_button(&host, b), record(at_b, CHEST, true));
    closed(b);
}

#[test]
fn a_record_answers_only_in_its_own_dimension() {
    let (a, b) = (0x6d70_0201, 0x6d70_0202);
    let pos = [8, 70, -8];
    opened(a, Some(1), OVERWORLD, pos, TERMINAL, false);
    opened(b, Some(1), NETHER, pos, TERMINAL, false);
    let mut host = StubHost::new(OVERWORLD);
    host.stand(a, centre(pos));
    host.stand(b, centre(pos));

    assert_eq!(viewer_for_button(&host, a), record(pos, TERMINAL, false));
    assert_eq!(viewer_for_button(&host, b), None);
    host.dimension = NETHER;
    assert_eq!(viewer_for_button(&host, a), None);
    assert_eq!(viewer_for_button(&host, b), record(pos, TERMINAL, false));
    closed(a);
    closed(b);
}

#[test]
fn reach_ends_past_eight_blocks_from_the_blocks_centre() {
    let player = 0x6d70_0301;
    let pos = [-20, 64, 31];
    opened(player, Some(1), OVERWORLD, pos, TERMINAL, false);
    let mut host = StubHost::new(OVERWORLD);
    for axis in 0..3 {
        for sign in [-1.0, 1.0] {
            let mut at = centre(pos);
            at[axis] += sign * 8.0;
            host.stand(player, at);
            assert_eq!(viewer_for_button(&host, player), record(pos, TERMINAL, false), "8.00 on axis {axis}, {sign}");
            at[axis] += sign * 0.01;
            host.stand(player, at);
            assert_eq!(viewer_for_button(&host, player), None, "8.01 on axis {axis}, {sign}");
        }
    }
    let [x, y, z] = centre(pos);
    host.stand(player, [x + 5.0, y + 5.0, z + 5.0]);
    assert_eq!(viewer_for_button(&host, player), None, "reach is a distance, not a box");
    closed(player);
}

#[test]
fn a_wireless_record_without_its_session_answers_nothing() {
    let player = 0x6d70_0401;
    let pos = [0, 64, 0];
    let mut host = StubHost::new(OVERWORLD);
    host.stand(player, centre(pos));
    opened_remote(player, OVERWORLD, pos, TERMINAL);
    assert_eq!(viewer_for_button(&host, player), None);
    closed(player);
}

fn spend(player: u128) -> u32 {
    let allowed = (0..10_000).take_while(|_| rate_ok(player)).count();
    u32::try_from(allowed).unwrap()
}

#[test]
fn one_players_spent_budget_does_not_throttle_another() {
    let (a, b) = (0x6d70_0501, 0x6d70_0502);
    let budget = spend(a);
    assert!((1..10_000).contains(&budget), "A is throttled after {budget}");
    assert_eq!(spend(b), budget, "B still has a whole budget");
}
