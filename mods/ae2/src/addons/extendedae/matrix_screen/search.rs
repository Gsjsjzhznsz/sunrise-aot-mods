//! GuiAssemblerMatrix's search: which pattern core slots a search matches, and the rows the cores take.

use crate::api::AeKey;
use crate::api::menu::MatrixView;

/// Slots per screen row.
pub(super) const COLUMNS: usize = 9;
pub(super) const MATCH_FILL: u32 = 0x8A00_FF00;
pub(super) const DIM_FILL: u32 = 0x6A00_0000;

/// A screen row: a pattern core's index and the row's first slot.
pub(super) type Row = (usize, usize);

/// Every core's rows of nine slots, in the server's core order.
pub(super) fn rows(view: &MatrixView) -> Vec<Row> {
    let per_core = |core: usize| (0..view.cores[core].slots.len()).step_by(COLUMNS).map(move |offset| (core, offset));
    (0..view.cores.len()).flat_map(per_core).collect()
}

/// The names of a pattern's outputs; None for a key that is no pattern.
pub(super) type OutputNames<'a> = dyn Fn(&AeKey) -> Option<Vec<String>> + 'a;

/// By core, then slot: whether the pattern there outputs something every word of `search` is inside of. Empty without
/// a search.
pub(super) fn matches(view: &MatrixView, search: &str, outputs: &OutputNames<'_>) -> Vec<Vec<bool>> {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let hit = |key: &AeKey| {
        outputs(key).is_some_and(|names| {
            let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
            words.iter().all(|w| names.iter().any(|n| n.contains(w.as_str())))
        })
    };
    view.cores.iter().map(|core| core.slots.iter().map(|slot| slot.as_ref().is_some_and(hit)).collect()).collect()
}

/// The fill a search puts behind a slot: green for a match, dark for the rest; none without a search.
pub(super) fn fill(hits: &[Vec<bool>], core: usize, slot: usize) -> Option<u32> {
    if hits.is_empty() {
        return None;
    }
    let hit = hits.get(core).and_then(|c| c.get(slot)).copied().unwrap_or(false);
    Some(if hit { MATCH_FILL } else { DIM_FILL })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::api::menu::PatternProviderView;

    pub(in crate::addons::extendedae::matrix_screen) fn core(slots: Vec<Option<AeKey>>) -> PatternProviderView {
        PatternProviderView {
            group: "extendedae:assembler_matrix_pattern".into(),
            machines: Vec::new(),
            sort: 0,
            pos: [0; 3],
            side: None,
            slots,
        }
    }

    pub(in crate::addons::extendedae::matrix_screen) fn view(cores: Vec<PatternProviderView>) -> MatrixView {
        MatrixView { cores, running: 0, shown: true }
    }

    fn pattern(id: &str) -> Option<AeKey> {
        Some(AeKey::item(id, "", 0, 0))
    }

    fn outputs(key: &AeKey) -> Option<Vec<String>> {
        match key.id() {
            "p:planks" => Some(vec!["Oak Planks".to_owned(), "Stick".to_owned()]),
            "p:torch" => Some(vec!["Torch".to_owned()]),
            _ => None,
        }
    }

    #[test]
    fn a_core_of_36_slots_takes_four_rows_in_core_order() {
        let v = view(vec![core(vec![None; 36]), core(vec![None; 9]), core(vec![None; 10])]);
        assert_eq!(
            rows(&v),
            [(0, 0), (0, 9), (0, 18), (0, 27), (1, 0), (2, 0), (2, 9)]
        );
        assert!(rows(&view(Vec::new())).is_empty());
    }

    #[test]
    fn a_search_matches_pattern_outputs_only() {
        let v = view(vec![core(vec![pattern("p:planks"), pattern("p:torch"), pattern("p:unknown"), None])]);
        let hits = matches(&v, "oak", &outputs);
        assert_eq!(hits, [vec![true, false, false, false]]);
        assert_eq!([0, 1, 2, 3].map(|s| fill(&hits, 0, s)), [Some(MATCH_FILL), Some(DIM_FILL), Some(DIM_FILL), Some(DIM_FILL)]);
        assert_eq!(matches(&v, "  STICK ", &outputs), hits);
        assert_eq!(matches(&v, "oak torch", &outputs), [vec![false; 4]]);
        assert_eq!(matches(&v, "oak plank", &outputs), hits);
    }

    #[test]
    fn no_search_fills_nothing() {
        let v = view(vec![core(vec![pattern("p:planks")])]);
        assert!(matches(&v, "", &outputs).is_empty());
        assert!(matches(&v, "   ", &outputs).is_empty());
        assert_eq!(fill(&[], 0, 0), None);
    }

    #[test]
    fn a_slot_past_the_hits_is_dim() {
        assert_eq!(fill(&[vec![true]], 0, 5), Some(DIM_FILL));
        assert_eq!(fill(&[vec![true]], 3, 0), Some(DIM_FILL));
    }
}
