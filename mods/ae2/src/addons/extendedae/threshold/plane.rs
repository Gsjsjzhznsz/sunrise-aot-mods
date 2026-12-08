//! The Active Formation Plane's picks (upstream `PartActiveFormationPlane.doWork`); the core places the first that fits.

use super::{FUZZY_CARD, INVERTER_CARD};
use crate::api::hosts::{BusLogic, ExportStep, PartView};
use crate::api::{AeKey, FuzzyMode};
use mod_api::Host;

const CELLS: usize = 63;

pub(super) struct PlaneLogic;

pub(super) static LOGIC: PlaneLogic = PlaneLogic;

fn matches(cell: &AeKey, key: &AeKey, fuzzy: Option<FuzzyMode>) -> bool {
    match fuzzy {
        Some(mode) => cell.fuzzy_equals(key, mode),
        None => cell == key,
    }
}

/// The filter's keys in cell order, their stored fuzzy matches, or with an inverter every stored key not listed.
fn steps(filter: &[AeKey], fuzzy: Option<FuzzyMode>, inverted: bool, network: &[(AeKey, i64)]) -> Vec<ExportStep> {
    let stored = || network.iter().map(|(key, _)| key);
    let step = |key: &AeKey| ExportStep::Key(key.clone());
    if inverted {
        return stored().filter(|key| !filter.iter().any(|cell| matches(cell, key, fuzzy))).map(step).collect();
    }
    match fuzzy {
        None => filter.iter().map(step).collect(),
        Some(_) => filter.iter().flat_map(|cell| stored().filter(move |key| matches(cell, key, fuzzy)).map(step)).collect(),
    }
}

impl BusLogic for PlaneLogic {
    fn config_cells(&self, capacity: usize) -> Option<(usize, usize)> {
        Some((CELLS, (18 + 9 * capacity).min(CELLS)))
    }

    // The API asks without the part, so this cannot narrow to the fuzzy and inverter cards.
    fn wants_network(&self) -> bool {
        true
    }

    fn export_steps(&self, _host: &dyn Host, part: &PartView<'_>, network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        let filter: Vec<AeKey> = part.config().into_iter().flatten().map(|(key, _)| key).collect();
        let fuzzy = (part.cards(FUZZY_CARD) > 0).then(|| FuzzyMode::VALUES[part.flag("fuzzy").clamp(0, 4) as usize]);
        Some(steps(&filter, fuzzy, part.cards(INVERTER_CARD) > 0, network))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn pick(damage: i32) -> AeKey {
        AeKey::item("minecraft:iron_pickaxe", "", damage, 250)
    }

    fn keys(steps: Vec<ExportStep>) -> Vec<AeKey> {
        steps
            .into_iter()
            .map(|s| match s {
                ExportStep::Key(key) => key,
                other => panic!("the plane only takes whole keys, got {other:?}"),
            })
            .collect()
    }

    #[test]
    fn whitelist_walks_the_cells_whatever_is_stored() {
        let filter = [item("minecraft:cobblestone"), item("minecraft:dirt")];
        assert_eq!(keys(steps(&filter, None, false, &[])), filter);
        let network = [(item("minecraft:stone"), 5)];
        assert_eq!(keys(steps(&filter, None, false, &network)), filter);
        assert!(steps(&[], None, false, &network).is_empty());
    }

    #[test]
    fn fuzzy_takes_the_stored_matches_of_each_cell_in_turn() {
        let network = [(pick(200), 1), (item("minecraft:dirt"), 4), (pick(0), 1)];
        let filter = [item("minecraft:dirt"), pick(0)];
        assert_eq!(
            keys(steps(&filter, Some(FuzzyMode::IgnoreAll), false, &network)),
            [item("minecraft:dirt"), pick(200), pick(0)]
        );
        assert_eq!(
            keys(steps(&filter, Some(FuzzyMode::Percent50), false, &network)),
            [item("minecraft:dirt"), pick(0)]
        );
        assert!(steps(&[item("minecraft:stone")], Some(FuzzyMode::IgnoreAll), false, &network).is_empty());
    }

    #[test]
    fn inverter_takes_every_stored_key_not_listed() {
        let network = [(item("minecraft:cobblestone"), 9), (item("minecraft:dirt"), 4), (pick(200), 1)];
        let filter = [item("minecraft:cobblestone"), pick(0)];
        assert_eq!(keys(steps(&filter, None, true, &network)), [item("minecraft:dirt"), pick(200)]);
        assert_eq!(keys(steps(&filter, Some(FuzzyMode::IgnoreAll), true, &network)), [item("minecraft:dirt")]);
        assert_eq!(keys(steps(&[], None, true, &network)).len(), 3);
    }

    #[test]
    fn capacity_cards_open_nine_cells_each() {
        assert_eq!(LOGIC.config_cells(0), Some((63, 18)));
        assert_eq!(LOGIC.config_cells(2), Some((63, 36)));
        assert_eq!(LOGIC.config_cells(5), Some((63, 63)));
        assert!(LOGIC.wants_network());
        assert!(!LOGIC.config_amounts());
    }
}
