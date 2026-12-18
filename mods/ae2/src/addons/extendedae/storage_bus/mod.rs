//! The Tag, Mod and Precise Storage Buses (upstream `PartTagStorageBus`, `PartModStorageBus`, `PartPreciseStorageBus`).

mod precise;
mod rules;
mod screen;
mod text;

use super::{MOD_STORAGE_BUS, PRECISE_STORAGE_BUS, TAG_STORAGE_BUS};
use crate::addons::extendedae::filter::{ModList, TagList};
use crate::api::hosts::{BusLogic, HostKind, HostSpec, KeyRule, PartView, register_bus_logic, register_host};
use mod_api::{Host, Registrar, RegistrationContext};
use rules::{ModRule, PreciseRule, StorageMode, TagRule};
use std::sync::Arc;

pub(crate) const TAG_STORAGE_BUS_MENU: &str = "extendedae:tag_storage_bus";
pub(crate) const MOD_STORAGE_BUS_MENU: &str = "extendedae:mod_storage_bus";
pub(crate) const PRECISE_STORAGE_BUS_MENU: &str = "extendedae:precise_storage_bus";

const WHITELIST: &str = "oreExp";
const BLACKLIST: &str = "oreExp2";
const MOD_IDS: &str = "modid";
const STORAGE_MODE: &str = "storageMode";

/// Upgrade slots shown: upstream's 2 for the tag and mod buses, AE2's `UpgradeablePart` 4 for the precise one.
const TEXT_BUS_CARD_SLOTS: usize = 2;
const PRECISE_CARD_SLOTS: usize = 4;

const TEXT_BUS_CARDS: &[(&str, usize)] =
    &[("ae2:inverter_card", 1), ("ae2:void_card", 1), ("ae2:capacity_card", 0), ("ae2:fuzzy_card", 0)];
const PRECISE_CARDS: &[(&str, usize)] =
    &[("ae2:capacity_card", 5), ("ae2:void_card", 1), ("ae2:fuzzy_card", 0), ("ae2:inverter_card", 0)];

struct TagLogic;

impl BusLogic for TagLogic {
    fn settings(&self) -> &'static [&'static str] {
        &[WHITELIST, BLACKLIST]
    }

    fn storage_rule(&self, _host: &dyn Host, part: &PartView<'_>) -> Option<Arc<dyn KeyRule>> {
        let read = |key| part.setting(key).unwrap_or_default();
        Some(Arc::new(TagRule(TagList::new(&read(WHITELIST), &read(BLACKLIST)))))
    }
}

struct ModLogic;

impl BusLogic for ModLogic {
    fn settings(&self) -> &'static [&'static str] {
        &[MOD_IDS]
    }

    fn storage_rule(&self, _host: &dyn Host, part: &PartView<'_>) -> Option<Arc<dyn KeyRule>> {
        Some(Arc::new(ModRule(ModList::new(&part.setting(MOD_IDS).unwrap_or_default()))))
    }
}

struct PreciseLogic;

impl BusLogic for PreciseLogic {
    fn settings(&self) -> &'static [&'static str] {
        &[STORAGE_MODE]
    }

    fn config_cells(&self, capacity: usize) -> Option<(usize, usize)> {
        Some((63, (18 + 9 * capacity).min(63)))
    }

    fn config_amounts(&self) -> bool {
        true
    }

    fn storage_rule(&self, _host: &dyn Host, part: &PartView<'_>) -> Option<Arc<dyn KeyRule>> {
        let mode = StorageMode::read(part.setting(STORAGE_MODE).as_deref());
        Some(Arc::new(PreciseRule::new(part.config().into_iter().flatten(), mode)))
    }
}

fn parts() -> [(HostSpec, &'static dyn BusLogic); 3] {
    let spec = |id, menu, cards| HostSpec::new(id, HostKind::StorageBus).with_menu(menu).with_extra_cards(cards);
    [
        (spec(TAG_STORAGE_BUS, TAG_STORAGE_BUS_MENU, TEXT_BUS_CARDS), &TagLogic),
        (spec(MOD_STORAGE_BUS, MOD_STORAGE_BUS_MENU, TEXT_BUS_CARDS), &ModLogic),
        (spec(PRECISE_STORAGE_BUS, PRECISE_STORAGE_BUS_MENU, PRECISE_CARDS), &PreciseLogic),
    ]
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for (spec, logic) in parts() {
        if let Err(e) = register_host(r, spec) {
            panic!("extendedae: register_host {}: {e:?}", spec.id);
        }
        if let Err(e) = register_bus_logic(spec.id, logic) {
            panic!("extendedae: register_bus_logic {}: {e:?}", spec.id);
        }
    }
    text::register();
    precise::register();
}

pub(crate) fn client_forget() {
    text::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_are_ae2_storage_buses_with_their_own_menus() {
        let got = parts().map(|(s, _)| (s.id, s.kind, s.menu, s.speed));
        assert_eq!(
            got,
            [
                ("extendedae:tag_storage_bus", HostKind::StorageBus, Some("extendedae:tag_storage_bus"), 1),
                ("extendedae:mod_storage_bus", HostKind::StorageBus, Some("extendedae:mod_storage_bus"), 1),
                ("extendedae:precise_storage_bus", HostKind::StorageBus, Some("extendedae:precise_storage_bus"), 1),
            ]
        );
    }

    #[test]
    fn card_tables_are_upstreams() {
        let [tag, mods, precise] = parts().map(|(s, _)| {
            let mut cards = s.extra_cards.to_vec();
            cards.sort_unstable();
            cards
        });
        assert_eq!(tag, [("ae2:capacity_card", 0), ("ae2:fuzzy_card", 0), ("ae2:inverter_card", 1), ("ae2:void_card", 1)]);
        assert_eq!(mods, tag);
        assert_eq!(precise, [("ae2:capacity_card", 5), ("ae2:fuzzy_card", 0), ("ae2:inverter_card", 0), ("ae2:void_card", 1)]);
        assert_eq!((TEXT_BUS_CARD_SLOTS, PRECISE_CARD_SLOTS), (2, 4));
    }

    #[test]
    fn logic_declares_settings_and_config_shape() {
        assert_eq!(TagLogic.settings(), ["oreExp", "oreExp2"]);
        assert_eq!(ModLogic.settings(), ["modid"]);
        assert_eq!(PreciseLogic.settings(), ["storageMode"]);
        for logic in [&TagLogic as &dyn BusLogic, &ModLogic] {
            assert_eq!(logic.config_cells(0), None);
            assert!(!logic.config_amounts());
        }
        assert!(PreciseLogic.config_amounts());
        assert_eq!([0, 1, 5].map(|c| PreciseLogic.config_cells(c)), [Some((63, 18)), Some((63, 27)), Some((63, 63))]);
    }
}
