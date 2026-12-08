use crate::addons::merequester::{
    REQUESTER_TERMINAL_PART, block,
    logic::{RequestSlot, RequesterState},
    ui,
};
use crate::api::device::{device_status, node_block, same_grid};
use crate::api::hosts::{HostKind, HostSpec, register_host, register_part_use};
use crate::api::{AeKey, Pos};
use mod_api::{Host, Registrar, RegistrationContext, ServerHost};
use std::collections::BTreeMap;

/// Menu id of the terminal screen (same string as the part item; different registry).
pub(crate) const TERMINAL_MENU: &str = "merequester:requester_terminal";
/// The most requesters one view lists (AE2's access terminal: 1023).
pub(crate) const MAX_REQUESTERS: usize = 1023;
/// The longest requester name sent (chars).
pub(crate) const MAX_NAME_CHARS: usize = 64;

/// One requester as a view lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub pos: Pos,
    /// Sanitized anvil name; None: the client shows `block.merequester.requester`.
    pub name: Option<String>,
    pub sort: i64,
    pub slots: Vec<RequestSlot>,
}

/// An edit a terminal sends for one slot of one listed requester.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RemoteEdit {
    Toggle { slot: usize },
    /// Some: the cursor's key (default batch as `ui::apply_slot_key`); None: clear the slot.
    SetKey { slot: usize, key: Option<AeKey> },
    Submit { slot: usize, amount: i64, batch: i64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditRefused {
    /// The terminal is not active on a grid.
    TerminalOffline,
    /// The target is not an active requester on the terminal's grid (or its state is gone).
    NotListed,
    BadSlot,
    /// The slot is `LINK` or `EXPORT` (`ui::can_edit_slot`).
    Locked,
}

/// A list row (upstream `lines`): a name header, or one slot of a requester given by its index in the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Header(String),
    Request { requester: usize, slot: usize },
}

/// Registers the part and its use; a conflict is a programming error.
pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    register_host(r, HostSpec::new(REQUESTER_TERMINAL_PART, HostKind::TerminalPart)).expect("register requester terminal part");
    register_part_use(REQUESTER_TERMINAL_PART, on_use).expect("register requester terminal use");
}

fn on_use(host: &mut dyn ServerHost, player: u128, node: Pos, anchor: Pos) -> bool {
    ui::terminal::open(host, player, node, anchor)
}

pub(crate) fn sort_value(p: Pos) -> i64 {
    (i64::from(p[2]) << 24) ^ (i64::from(p[0]) << 8) ^ i64::from(p[1])
}

pub(crate) fn sanitize_name(raw: &str) -> Option<String> {
    let spaced: String = raw.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let name: String = spaced.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

pub(crate) fn terminal_active(host: &dyn Host, node: Pos) -> bool {
    device_status(host, node).is_some_and(|s| s.active)
}

pub(crate) fn is_terminal_at(host: &dyn Host, node: Pos) -> bool {
    node_block(host, node).as_deref() == Some(REQUESTER_TERMINAL_PART)
}

pub(crate) fn listable(host: &dyn Host, node: Pos, target: Pos) -> bool {
    block::snapshot(host.dimension(), target).is_some()
        && same_grid(host, node, target)
        && device_status(host, target).is_some_and(|s| s.active)
}

pub(crate) fn list(host: &dyn Host, node: Pos) -> Option<Vec<Listed>> {
    if !terminal_active(host, node) {
        return None;
    }
    let dimension = host.dimension();
    let mut out: Vec<Listed> = block::requesters_in(dimension)
        .into_iter()
        .filter(|&pos| listable(host, node, pos))
        .filter_map(|pos| {
            let state = block::snapshot(dimension, pos)?;
            let name = block::display_name(dimension, pos).and_then(|n| sanitize_name(&n));
            Some(Listed { pos, name, sort: sort_value(pos), slots: state.slots })
        })
        .collect();
    out.sort_by_key(|l| (l.sort, l.pos));
    out.truncate(MAX_REQUESTERS);
    Some(out)
}

pub(crate) fn apply_edit(host: &mut dyn ServerHost, node: Pos, target: Pos, edit: RemoteEdit) -> Result<(), EditRefused> {
    if !terminal_active(&*host, node) {
        return Err(EditRefused::TerminalOffline);
    }
    if !listable(&*host, node, target) {
        return Err(EditRefused::NotListed);
    }
    let mut result = Ok(());
    let found = block::mutate_state(host.dimension(), target, |state| result = apply_edit_to_state(state, &edit));
    if found { result } else { Err(EditRefused::NotListed) }
}

pub(crate) fn apply_edit_to_state(state: &mut RequesterState, edit: &RemoteEdit) -> Result<(), EditRefused> {
    let slot = match edit {
        RemoteEdit::Toggle { slot } | RemoteEdit::SetKey { slot, .. } | RemoteEdit::Submit { slot, .. } => *slot,
    };
    if slot >= state.slots.len() {
        return Err(EditRefused::BadSlot);
    }
    if !ui::can_edit_slot(state, slot) {
        return Err(EditRefused::Locked);
    }
    match edit {
        RemoteEdit::Toggle { .. } => {
            let next = !state.slots[slot].enabled;
            state.set_slot_enabled(slot, next);
        }
        RemoteEdit::SetKey { key, .. } => ui::apply_slot_key(state, slot, key.clone()),
        RemoteEdit::Submit { amount, batch, .. } => ui::apply_submit(state, slot, *amount, *batch),
    }
    Ok(())
}

pub(crate) fn matches_query(name: &str, key_names: &[String], query: &str) -> bool {
    query.is_empty() || name.contains(query) || key_names.iter().any(|k| k.contains(query))
}

pub(crate) fn build_lines(display: &[(String, i64, usize)], shown: &[bool]) -> Vec<Line> {
    let mut groups: BTreeMap<&str, Vec<(i64, usize)>> = BTreeMap::new();
    for (i, (name, sort, _)) in display.iter().enumerate() {
        if shown.get(i).copied().unwrap_or(false) {
            groups.entry(name.as_str()).or_default().push((*sort, i));
        }
    }
    let mut lines = Vec::new();
    for (name, mut members) in groups {
        members.sort_unstable();
        lines.push(Line::Header(name.to_owned()));
        for (_, requester) in members {
            lines.extend((0..display[requester].2).map(|slot| Line::Request { requester, slot }));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::merequester::logic::RequestStatus;

    fn planks() -> AeKey {
        AeKey::item("minecraft:oak_planks", "", 0, 0)
    }

    #[test]
    fn sort_value_matches_upstream() {
        assert_eq!(sort_value([1, 2, 3]), 50_331_906);
        assert_eq!(sort_value([-1, 64, 5]), -83_886_272);
        assert_eq!(sort_value([100, -5, -7]), 117_414_907);
    }

    #[test]
    fn sanitize_name_cleans_and_bounds() {
        assert_eq!(sanitize_name("  Iron\nBars\t"), Some("Iron Bars".into()));
        assert_eq!(sanitize_name("a\u{7}b"), Some("a b".into()));
        assert_eq!(sanitize_name(" \n\t "), None);
        assert_eq!(sanitize_name(""), None);
        let long = "x".repeat(MAX_NAME_CHARS + 20);
        assert_eq!(sanitize_name(&long).map(|n| n.chars().count()), Some(MAX_NAME_CHARS));
        let wide = "é".repeat(MAX_NAME_CHARS + 1);
        assert_eq!(sanitize_name(&wide), Some("é".repeat(MAX_NAME_CHARS)));
    }

    #[test]
    fn toggle_flips_enabled() {
        let mut state = RequesterState::new(2);
        apply_edit_to_state(&mut state, &RemoteEdit::Toggle { slot: 1 }).unwrap();
        assert!(!state.slots[1].enabled);
        assert!(state.slots[0].enabled);
        apply_edit_to_state(&mut state, &RemoteEdit::Toggle { slot: 1 }).unwrap();
        assert!(state.slots[1].enabled);
    }

    #[test]
    fn set_key_sets_and_clears() {
        let mut state = RequesterState::new(2);
        apply_edit_to_state(&mut state, &RemoteEdit::SetKey { slot: 0, key: Some(planks()) }).unwrap();
        assert_eq!(state.slots[0].key, Some(planks()));
        assert_eq!(state.slots[0].batch, 1);
        apply_edit_to_state(&mut state, &RemoteEdit::SetKey { slot: 0, key: None }).unwrap();
        assert_eq!(state.slots[0].key, None);
    }

    #[test]
    fn submit_sets_amount_and_batch_or_resets() {
        let mut state = RequesterState::new(1);
        apply_edit_to_state(&mut state, &RemoteEdit::SetKey { slot: 0, key: Some(planks()) }).unwrap();
        apply_edit_to_state(&mut state, &RemoteEdit::Submit { slot: 0, amount: 64, batch: 8 }).unwrap();
        assert_eq!((state.slots[0].amount, state.slots[0].batch), (64, 8));
        apply_edit_to_state(&mut state, &RemoteEdit::Submit { slot: 0, amount: 32, batch: -5 }).unwrap();
        assert_eq!((state.slots[0].amount, state.slots[0].batch), (32, 1));
        apply_edit_to_state(&mut state, &RemoteEdit::Submit { slot: 0, amount: 0, batch: 8 }).unwrap();
        assert_eq!(state.slots[0], RequestSlot::default());
    }

    #[test]
    fn edits_past_the_slots_are_bad_slot() {
        let mut state = RequesterState::new(2);
        let edits = [
            RemoteEdit::Toggle { slot: 2 },
            RemoteEdit::SetKey { slot: 9, key: None },
            RemoteEdit::Submit { slot: 2, amount: 1, batch: 1 },
        ];
        for edit in edits {
            assert_eq!(apply_edit_to_state(&mut state, &edit), Err(EditRefused::BadSlot));
        }
        assert_eq!(state, RequesterState::new(2));
    }

    #[test]
    fn link_and_export_slots_are_locked() {
        for status in [RequestStatus::Link, RequestStatus::Export] {
            let mut state = RequesterState::new(1);
            state.slots[0].key = Some(planks());
            state.slots[0].amount = 16;
            state.slots[0].status = status;
            let before = state.clone();
            let edits = [
                RemoteEdit::Toggle { slot: 0 },
                RemoteEdit::SetKey { slot: 0, key: None },
                RemoteEdit::Submit { slot: 0, amount: 1, batch: 1 },
            ];
            for edit in edits {
                assert_eq!(apply_edit_to_state(&mut state, &edit), Err(EditRefused::Locked), "{status:?} {edit:?}");
            }
            assert_eq!(state, before);
        }
    }

    #[test]
    fn query_matches_name_or_keys() {
        let keys = vec!["oak planks".to_owned(), "water".to_owned()];
        assert!(matches_query("iron bars", &keys, ""));
        assert!(matches_query("iron bars", &keys, "bars"));
        assert!(matches_query("iron bars", &keys, "plank"));
        assert!(matches_query("iron bars", &[], ""));
        assert!(!matches_query("iron bars", &keys, "gold"));
        assert!(!matches_query("iron bars", &[], "plank"));
    }

    fn display(rows: &[(&str, i64, usize)]) -> Vec<(String, i64, usize)> {
        rows.iter().map(|&(n, s, c)| (n.to_owned(), s, c)).collect()
    }

    fn req(requester: usize, slot: usize) -> Line {
        Line::Request { requester, slot }
    }

    fn head(name: &str) -> Line {
        Line::Header(name.to_owned())
    }

    #[test]
    fn lines_sort_names_and_group_requesters() {
        let d = display(&[("b", 1, 2), ("a", 5, 1)]);
        assert_eq!(build_lines(&d, &[true, true]), vec![head("a"), req(1, 0), head("b"), req(0, 0), req(0, 1)]);
    }

    #[test]
    fn lines_merge_one_name_by_sort_then_index() {
        let d = display(&[("n", 9, 1), ("n", 2, 2), ("n", 2, 1)]);
        assert_eq!(
            build_lines(&d, &[true, true, true]),
            vec![head("n"), req(1, 0), req(1, 1), req(2, 0), req(0, 0)]
        );
    }

    #[test]
    fn lines_skip_filtered_requesters_and_empty_headers() {
        let d = display(&[("a", 1, 2), ("b", 2, 1), ("a", 3, 1)]);
        assert_eq!(build_lines(&d, &[false, true, true]), vec![head("a"), req(2, 0), head("b"), req(1, 0)]);
        assert_eq!(build_lines(&d, &[false, false, false]), Vec::<Line>::new());
        assert_eq!(build_lines(&d, &[]), Vec::<Line>::new());
    }

    #[test]
    fn lines_of_nothing_are_empty() {
        assert!(build_lines(&[], &[]).is_empty());
    }
}
