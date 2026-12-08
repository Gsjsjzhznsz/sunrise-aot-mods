//! GuiExPatternTerminal.refreshList: which providers the two searches list, the rows they take and the slot fills.

use crate::api::AeKey;
use crate::api::menu::PatternProviderView;

pub(super) const COLUMNS: usize = 9;
const MATCH_FILL: u32 = 0x8A00_FF00;
const DIM_FILL: u32 = 0x6A00_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    /// A group's header: its first provider and how many providers it lists.
    Header(usize, usize),
    /// Up to nine of a provider's slots: its index in the server's list and the row's first slot.
    Slots(usize, usize),
}

#[derive(Default)]
pub(super) struct Listing {
    pub rows: Vec<Row>,
    /// By provider index, then slot: the colour a search puts behind the slot.
    fills: Vec<Vec<Option<u32>>>,
}

impl Listing {
    pub fn fill(&self, provider: usize, slot: usize) -> Option<u32> {
        self.fills.get(provider)?.get(slot).copied().flatten()
    }
}

/// FCUtil.tokenize.
pub(super) fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase().split(' ').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect()
}

/// FCUtil.compareTokens: every filter token inside a target token of its own, in order.
fn compare_tokens(filter: &[String], target: &[String]) -> bool {
    let mut left = target.iter();
    filter.iter().all(|f| left.any(|t| t.contains(f.as_str())))
}

/// The names of a pattern's inputs and outputs; None for a key that is no pattern.
pub(super) type IoNames<'a> = dyn Fn(&AeKey) -> Option<(Vec<String>, Vec<String>)> + 'a;

pub(super) fn listing(
    records: &[PatternProviderView],
    out_search: &str,
    in_search: &str,
    name_of: &dyn Fn(&str) -> String,
    io_of: &IoNames<'_>,
) -> Listing {
    let (out, input) = (tokenize(out_search), tokenize(in_search));
    let searching = !out.is_empty() || !input.is_empty();
    let any = |tokens: &[String], names: &[String]| {
        tokens.is_empty() || names.iter().any(|n| compare_tokens(tokens, &tokenize(n)))
    };
    let mut fills = vec![Vec::new(); records.len()];
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, record) in records.iter().enumerate() {
        let name = name_of(&record.group).to_lowercase();
        if searching {
            let matched: Vec<bool> = record
                .slots
                .iter()
                .map(|slot| {
                    slot.as_ref().and_then(io_of).is_some_and(|(ins, outs)| any(&out, &outs) && any(&input, &ins))
                })
                .collect();
            let tokens = tokenize(&name);
            let by_name = compare_tokens(&out, &tokens) && compare_tokens(&input, &tokens);
            if !by_name && !matched.contains(&true) {
                continue;
            }
            let other = (!by_name).then_some(DIM_FILL);
            fills[i] = matched.into_iter().map(|m| if m { Some(MATCH_FILL) } else { other }).collect();
        }
        let same = |g: &&mut (String, Vec<usize>)| {
            records[g.1[0]].group == record.group && records[g.1[0]].machines == record.machines
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.1.push(i),
            None => groups.push((name, vec![i])),
        }
    }
    let word = |i: usize| (&records[i].group, &records[i].machines);
    groups.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| word(a.1[0]).cmp(&word(b.1[0]))));
    let mut rows = Vec::new();
    for (_, mut members) in groups {
        members.sort_by_key(|&i| (records[i].sort, i));
        rows.push(Row::Header(members[0], members.len()));
        for i in members {
            rows.extend((0..records[i].slots.len()).step_by(COLUMNS).map(|offset| Row::Slots(i, offset)));
        }
    }
    Listing { rows, fills }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::addons::extendedae::pattern_access) fn record(group: &str, sort: i64, slots: Vec<Option<AeKey>>) -> PatternProviderView {
        PatternProviderView { group: group.into(), machines: Vec::new(), sort, pos: [0; 3], side: None, slots }
    }

    fn pattern(id: &str) -> Option<AeKey> {
        Some(AeKey::item(id, "", 0, 0))
    }

    fn words(text: &[&str]) -> Vec<String> {
        text.iter().map(|w| (*w).to_owned()).collect()
    }

    fn name(group: &str) -> String {
        group.trim_start_matches("minecraft:").replace('_', " ")
    }

    fn io(key: &AeKey) -> Option<(Vec<String>, Vec<String>)> {
        match key.id() {
            "p:planks" => Some((words(&["Oak Log"]), words(&["Oak Planks"]))),
            "p:ingot" => Some((words(&["Raw Iron"]), words(&["Iron Ingot"]))),
            _ => None,
        }
    }

    fn search(records: &[PatternProviderView], out: &str, input: &str) -> Listing {
        listing(records, out, input, &name, &io)
    }

    #[test]
    fn filter_tokens_match_substrings_in_order() {
        let target = words(&["iron", "ingot"]);
        assert!(compare_tokens(&words(&["ir", "in"]), &target));
        assert!(!compare_tokens(&words(&["in", "ir"]), &target));
        assert!(!compare_tokens(&words(&["i", "i", "i"]), &target));
        assert!(compare_tokens(&words(&["ingot"]), &target));
        assert!(compare_tokens(&[], &[]));
        assert_eq!(tokenize("  Iron   INGOT "), words(&["iron", "ingot"]));
        assert!(tokenize("   ").is_empty());
    }

    #[test]
    fn a_36_slot_provider_takes_four_rows() {
        let rows = search(&[record("a", 0, vec![None; 36])], "", "").rows;
        assert_eq!(rows, [Row::Header(0, 1), Row::Slots(0, 0), Row::Slots(0, 9), Row::Slots(0, 18), Row::Slots(0, 27)]);
        assert_eq!(search(&[record("a", 0, vec![None; 9])], "", "").rows, [Row::Header(0, 1), Row::Slots(0, 0)]);
    }

    #[test]
    fn groups_sort_by_name_and_providers_by_sort_value() {
        let records = [
            record("minecraft:smoker", 5, vec![None]),
            record("minecraft:furnace", 9, vec![None]),
            record("minecraft:furnace", 2, vec![None]),
        ];
        let listed = search(&records, "", "");
        assert_eq!(listed.rows, [Row::Header(2, 2), Row::Slots(2, 0), Row::Slots(1, 0), Row::Header(0, 1), Row::Slots(0, 0)]);
        assert_eq!(listed.fill(0, 0), None);
    }

    #[test]
    fn a_pattern_match_is_green_and_the_rest_of_its_provider_dim() {
        let records = [
            record("minecraft:furnace", 0, vec![pattern("p:planks"), pattern("p:ingot"), None]),
            record("minecraft:smoker", 1, vec![pattern("p:ingot")]),
        ];
        let listed = search(&records, "oak", "");
        assert_eq!(listed.rows, [Row::Header(0, 1), Row::Slots(0, 0)]);
        assert_eq!([0, 1, 2].map(|s| listed.fill(0, s)), [Some(MATCH_FILL), Some(DIM_FILL), Some(DIM_FILL)]);
        assert_eq!(search(&records, "oak", "log").rows, listed.rows);
        assert_eq!(search(&records, "", "log").rows, listed.rows);
        assert!(search(&records, "oak", "iron").rows.is_empty());
        assert!(search(&records, "zzz", "").rows.is_empty());
    }

    #[test]
    fn a_group_name_match_lists_the_provider_without_dimming() {
        let records = [record("minecraft:blast_furnace", 0, vec![pattern("p:ingot"), pattern("p:planks")])];
        let listed = search(&records, "blast", "");
        assert_eq!(listed.rows.len(), 2);
        assert_eq!([0, 1].map(|s| listed.fill(0, s)), [None, None]);
        let both = search(&records, "iron", "fur");
        assert!(both.rows.is_empty(), "the name must match both boxes");
        assert_eq!(search(&records, "furnace", "fur").rows.len(), 2);
        let named = search(&[record("minecraft:iron_block", 0, vec![pattern("p:ingot"), None])], "iron", "");
        assert_eq!([0, 1].map(|s| named.fill(0, s)), [Some(MATCH_FILL), None]);
    }
}
