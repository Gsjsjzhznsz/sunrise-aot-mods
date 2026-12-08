//! The partition rules of the three storage buses (`TagPriorityList`, `ModPriorityList`, `PreciseFilter`/`PreciseInventory`).

use crate::addons::extendedae::filter::{ModList, TagList};
use crate::api::AeKey;
use crate::api::hosts::KeyRule;
use mod_api::Host;
use std::collections::HashMap;

pub(super) struct TagRule(pub(super) TagList);

impl KeyRule for TagRule {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn allows(&self, host: &dyn Host, key: &AeKey) -> bool {
        self.0.listed(host, key)
    }

    fn prefers(&self, host: &dyn Host, key: &AeKey) -> bool {
        !self.0.is_empty() && self.0.listed(host, key)
    }
}

pub(super) struct ModRule(pub(super) ModList);

impl KeyRule for ModRule {
    // Upstream's blank `modid` splits to {""}: a list that is not empty and names no mod.
    fn is_empty(&self) -> bool {
        false
    }

    fn allows(&self, _host: &dyn Host, key: &AeKey) -> bool {
        self.0.listed(key)
    }

    fn prefers(&self, _host: &dyn Host, key: &AeKey) -> bool {
        self.0.listed(key)
    }
}

/// Upstream `StorageMode`, in its saved order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StorageMode {
    Default,
    GreaterEqual,
    Greater,
    Equal,
    Less,
    LessEqual,
}

impl StorageMode {
    pub(super) const ALL: [Self; 6] = [Self::Default, Self::GreaterEqual, Self::Greater, Self::Equal, Self::Less, Self::LessEqual];

    /// The `storageMode` setting; unset is `Default`.
    pub(super) fn read(setting: Option<&str>) -> Self {
        setting.and_then(|s| s.parse::<usize>().ok()).and_then(|i| Self::ALL.get(i).copied()).unwrap_or(Self::Default)
    }

    pub(super) fn step(self, back: bool) -> Self {
        let n = Self::ALL.len();
        Self::ALL[(self as usize + if back { n - 1 } else { 1 }) % n]
    }

    fn test(self, stored: i64, wanted: i64) -> bool {
        match self {
            Self::Default => true,
            Self::GreaterEqual => stored >= wanted,
            Self::Greater => stored > wanted,
            Self::Equal => stored == wanted,
            Self::Less => stored < wanted,
            Self::LessEqual => stored <= wanted,
        }
    }
}

pub(super) struct PreciseRule {
    amounts: HashMap<AeKey, i64>,
    mode: StorageMode,
}

impl PreciseRule {
    /// Cells naming the same key add up, as upstream's `KeyCounter`.
    pub(super) fn new(cells: impl IntoIterator<Item = (AeKey, i64)>, mode: StorageMode) -> Self {
        let mut amounts = HashMap::new();
        for (key, amount) in cells.into_iter().filter(|(_, amount)| *amount > 0) {
            let total: &mut i64 = amounts.entry(key).or_default();
            *total = total.saturating_add(amount);
        }
        Self { amounts, mode }
    }

    fn wanted(&self, key: &AeKey) -> i64 {
        self.amounts.get(key).copied().unwrap_or(0)
    }
}

impl KeyRule for PreciseRule {
    fn is_empty(&self) -> bool {
        self.amounts.is_empty()
    }

    fn allows(&self, _host: &dyn Host, key: &AeKey) -> bool {
        self.wanted(key) > 0
    }

    fn prefers(&self, _host: &dyn Host, key: &AeKey) -> bool {
        self.wanted(key) > 0
    }

    fn insert_cap(&self, key: &AeKey, stored: i64) -> i64 {
        self.wanted(key).saturating_sub(stored).max(0)
    }

    // Upstream `PreciseInventory.extract`: outside `Default` an unconfigured key never comes out.
    fn shows(&self, key: &AeKey, stored: i64) -> bool {
        let wanted = self.wanted(key);
        self.mode == StorageMode::Default || (wanted > 0 && self.mode.test(stored, wanted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Stub;
    impl Host for Stub {}
    mod_api::impl_host_areas!(Stub);

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    #[test]
    fn tag_rule_follows_its_list() {
        let host = Stub;
        let iron = item("minecraft:iron_ingot");
        let blank = TagRule(TagList::new("", " "));
        assert!(blank.is_empty());
        assert!(blank.allows(&host, &iron));
        assert!(!blank.prefers(&host, &iron));
        let (water, lava) = (AeKey::fluid("minecraft:water", ""), AeKey::fluid("minecraft:lava", ""));
        let set = TagRule(TagList::new("minecraft:wat*", ""));
        assert!(!set.is_empty());
        assert!(set.allows(&host, &water) && set.prefers(&host, &water));
        assert!(!set.allows(&host, &lava) && !set.prefers(&host, &lava));
        let black = TagRule(TagList::new("", "minecraft:wat*"));
        assert!(!black.allows(&host, &water) && black.allows(&host, &lava));
        assert_eq!(set.insert_cap(&iron, 64), i64::MAX);
        assert!(set.shows(&iron, 64));
    }

    #[test]
    fn mod_rule_lists_by_mod_id_and_blank_takes_nothing() {
        let host = Stub;
        let (crystal, stone) = (item("ae2:certus_quartz_crystal"), item("minecraft:stone"));
        let rule = ModRule(ModList::new("ae2"));
        assert!(rule.allows(&host, &crystal) && rule.prefers(&host, &crystal));
        assert!(!rule.allows(&host, &stone) && !rule.prefers(&host, &stone));
        let blank = ModRule(ModList::new(""));
        assert!(!blank.is_empty());
        assert!(!blank.allows(&host, &crystal) && !blank.allows(&host, &stone));
    }

    #[test]
    fn precise_rule_lists_configured_keys_and_caps_inserts() {
        let host = Stub;
        let (iron, gold) = (item("minecraft:iron_ingot"), item("minecraft:gold_ingot"));
        let rule = PreciseRule::new([(iron.clone(), 7), (iron.clone(), 3), (gold.clone(), 0)], StorageMode::Default);
        assert!(!rule.is_empty());
        assert!(rule.allows(&host, &iron) && rule.prefers(&host, &iron));
        assert!(!rule.allows(&host, &gold) && !rule.prefers(&host, &gold));
        assert_eq!([0, 4, 10, 64].map(|stored| rule.insert_cap(&iron, stored)), [10, 6, 0, 0]);
        assert_eq!(rule.insert_cap(&gold, 0), 0);
        let empty = PreciseRule::new([], StorageMode::Default);
        assert!(empty.is_empty());
        assert_eq!(empty.insert_cap(&iron, 0), 0);
        assert!(empty.shows(&iron, 5));
    }

    #[test]
    fn every_storage_mode_compares_stored_with_the_config_amount() {
        let (iron, gold) = (item("minecraft:iron_ingot"), item("minecraft:gold_ingot"));
        let table = [
            (StorageMode::Default, [true, true, true]),
            (StorageMode::GreaterEqual, [false, true, true]),
            (StorageMode::Greater, [false, false, true]),
            (StorageMode::Equal, [false, true, false]),
            (StorageMode::Less, [true, false, false]),
            (StorageMode::LessEqual, [true, true, false]),
        ];
        assert_eq!(table.map(|(mode, _)| mode), StorageMode::ALL);
        for (mode, want) in table {
            let rule = PreciseRule::new([(iron.clone(), 10)], mode);
            assert_eq!([9, 10, 11].map(|stored| rule.shows(&iron, stored)), want, "{mode:?}");
            assert_eq!(rule.shows(&gold, 5), mode == StorageMode::Default, "{mode:?}");
        }
    }

    #[test]
    fn mode_setting_reads_and_cycles() {
        assert_eq!(StorageMode::read(None), StorageMode::Default);
        for (i, mode) in StorageMode::ALL.into_iter().enumerate() {
            assert_eq!(StorageMode::read(Some(&i.to_string())), mode);
        }
        assert_eq!(StorageMode::read(Some("6")), StorageMode::Default);
        assert_eq!(StorageMode::LessEqual.step(false), StorageMode::Default);
        assert_eq!(StorageMode::Default.step(true), StorageMode::LessEqual);
    }
}
