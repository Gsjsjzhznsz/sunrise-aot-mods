// SPDX-License-Identifier: GPL-3.0-or-later
//! Upgrade items and the in-place upgrade state machine.
//!
//! Resolution is pure: the game layer snapshots the chest, asks this module
//! whether the transition is legal, and only then writes anything.

use crate::tiers::ChestTier;

/// Where an upgrade item may be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeTarget {
    /// A single vanilla `minecraft:chest` (a double chest is refused by the game layer).
    VanillaWood,
    /// One of this mod's chests.
    IronChest(ChestTier),
}

/// One upgrade item row.
#[derive(Clone, Copy, Debug)]
pub struct ChestUpgrade {
    /// Item path (`iron_to_gold`).
    pub id: &'static str,
    /// Fully qualified item id (`ironchest:iron_to_gold`).
    pub item_id: &'static str,
    /// English display name.
    pub display_name: &'static str,
    /// The chest the item may be used on.
    pub source: UpgradeTarget,
    /// The resulting tier.
    pub target: ChestTier,
    /// Texture stem below `ironchest:item/`.
    pub texture: &'static str,
    /// Recipe material for the item (canonical item id).
    pub material: &'static str,
}

/// Why an upgrade was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeError {
    /// The upgrade item does not apply to this kind of chest.
    WrongSource,
    /// The chest is already the upgrade's target (or beyond it).
    AlreadyAtLeast,
    /// The target is smaller than the source; never shrink a chest in place.
    WouldShrink,
}

const fn up(
    id: &'static str,
    item_id: &'static str,
    display_name: &'static str,
    source: UpgradeTarget,
    target: ChestTier,
    material: &'static str,
) -> ChestUpgrade {
    ChestUpgrade {
        id,
        item_id,
        display_name,
        source,
        target,
        texture: id,
        material,
    }
}

/// The nine canonical upgrade items.
pub const ALL_UPGRADES: [ChestUpgrade; 9] = [
    up(
        "wood_to_copper",
        "ironchest:wood_to_copper",
        "Wood to Copper Chest Upgrade",
        UpgradeTarget::VanillaWood,
        ChestTier::Copper,
        "minecraft:copper_ingot",
    ),
    up(
        "wood_to_iron",
        "ironchest:wood_to_iron",
        "Wood to Iron Chest Upgrade",
        UpgradeTarget::VanillaWood,
        ChestTier::Iron,
        "minecraft:iron_ingot",
    ),
    up(
        "copper_to_iron",
        "ironchest:copper_to_iron",
        "Copper to Iron Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Copper),
        ChestTier::Iron,
        "minecraft:iron_ingot",
    ),
    up(
        "copper_to_silver",
        "ironchest:copper_to_silver",
        "Copper to Silver Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Copper),
        ChestTier::Silver,
        "minecraft:quartz",
    ),
    up(
        "iron_to_gold",
        "ironchest:iron_to_gold",
        "Iron to Gold Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Iron),
        ChestTier::Gold,
        "minecraft:gold_ingot",
    ),
    up(
        "silver_to_gold",
        "ironchest:silver_to_gold",
        "Silver to Gold Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Silver),
        ChestTier::Gold,
        "minecraft:gold_ingot",
    ),
    up(
        "gold_to_diamond",
        "ironchest:gold_to_diamond",
        "Gold to Diamond Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Gold),
        ChestTier::Diamond,
        "minecraft:diamond",
    ),
    up(
        "diamond_to_crystal",
        "ironchest:diamond_to_crystal",
        "Diamond to Crystal Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Diamond),
        ChestTier::Crystal,
        "minecraft:glass",
    ),
    up(
        "diamond_to_obsidian",
        "ironchest:diamond_to_obsidian",
        "Diamond to Obsidian Chest Upgrade",
        UpgradeTarget::IronChest(ChestTier::Diamond),
        ChestTier::Obsidian,
        "minecraft:obsidian",
    ),
];

impl ChestUpgrade {
    /// Resolve the resulting tier, refusing illegal or lossy transitions.
    pub fn resolve(self, source: UpgradeTarget) -> Result<ChestTier, UpgradeError> {
        if source != self.source {
            return Err(UpgradeError::WrongSource);
        }
        if let UpgradeTarget::IronChest(current) = source
            && current.slots() > self.target.slots()
        {
            return Err(UpgradeError::WouldShrink);
        }
        Ok(self.target)
    }

    /// Whether this item can be applied to a chest of `source` right now.
    pub fn can_apply_to(self, source: UpgradeTarget) -> bool {
        self.resolve(source).is_ok()
    }
}

/// Find an upgrade item by its bare id, item id or texture stem.
pub fn upgrade_by_id(id: &str) -> Option<ChestUpgrade> {
    ALL_UPGRADES.into_iter().find(|upgrade| {
        upgrade.id == id
            || upgrade.item_id == id
            || upgrade.texture == id
            || upgrade.item_id.split_once(':').map(|(_, path)| path) == Some(id)
    })
}

/// The upgrades whose source is `tier`.
pub fn upgrades_from(tier: ChestTier) -> impl Iterator<Item = ChestUpgrade> {
    ALL_UPGRADES
        .into_iter()
        .filter(move |upgrade| upgrade.source == UpgradeTarget::IronChest(tier))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_upgrade_has_a_unique_item() {
        let mut ids: Vec<_> = ALL_UPGRADES.iter().map(|u| u.item_id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ALL_UPGRADES.len());
    }

    #[test]
    fn valid_transitions_resolve() {
        for upgrade in ALL_UPGRADES {
            assert_eq!(
                upgrade.resolve(upgrade.source),
                Ok(upgrade.target),
                "{upgrade:?}"
            );
            assert!(upgrade.can_apply_to(upgrade.source));
        }
    }

    #[test]
    fn every_iron_chest_upgrade_grows_or_keeps_capacity() {
        for upgrade in ALL_UPGRADES {
            if let UpgradeTarget::IronChest(source) = upgrade.source {
                assert!(upgrade.target.slots() >= source.slots(), "{upgrade:?}");
            }
        }
    }

    #[test]
    fn wrong_source_is_refused() {
        let upgrade = upgrade_by_id("iron_to_gold").unwrap();
        assert_eq!(
            upgrade.resolve(UpgradeTarget::IronChest(ChestTier::Copper)),
            Err(UpgradeError::WrongSource)
        );
        assert_eq!(
            upgrade.resolve(UpgradeTarget::VanillaWood),
            Err(UpgradeError::WrongSource)
        );
    }

    #[test]
    fn wood_upgrades_only_target_vanilla_chests() {
        for id in ["wood_to_copper", "wood_to_iron"] {
            let upgrade = upgrade_by_id(id).unwrap();
            assert!(upgrade.can_apply_to(UpgradeTarget::VanillaWood));
            assert!(!upgrade.can_apply_to(UpgradeTarget::IronChest(ChestTier::Iron)));
        }
    }

    #[test]
    fn lookup_accepts_namespaced_ids() {
        assert_eq!(
            upgrade_by_id("gold_to_diamond").unwrap().target,
            ChestTier::Diamond
        );
        assert_eq!(
            upgrade_by_id("ironchest:gold_to_diamond").unwrap().target,
            ChestTier::Diamond
        );
        assert!(upgrade_by_id("netherite").is_none());
    }

    #[test]
    fn upgrades_from_reports_exact_sources() {
        let iron: Vec<_> = upgrades_from(ChestTier::Iron).map(|u| u.id).collect();
        assert_eq!(iron, ["iron_to_gold"]);
        let diamond: Vec<_> = upgrades_from(ChestTier::Diamond).map(|u| u.id).collect();
        assert_eq!(diamond, ["diamond_to_crystal", "diamond_to_obsidian"]);
        assert_eq!(upgrades_from(ChestTier::Dirt).count(), 0);
    }
}
