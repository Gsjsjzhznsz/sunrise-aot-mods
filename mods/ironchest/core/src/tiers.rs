// SPDX-License-Identifier: GPL-3.0-or-later
//! The canonical IronChest tier table.
//!
//! One `const` table drives block registration, menus, assets, recipes and
//! upgrade validation. Adding a tier is a row, never a new type.

/// The eight canonical tiers, in the order they appear in the creative tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChestTier {
    Copper,
    Iron,
    Silver,
    Gold,
    Diamond,
    Crystal,
    Obsidian,
    Dirt,
}

impl ChestTier {
    /// Stable path segment (`copper`, `dirt`, ...).
    pub const fn id(self) -> &'static str {
        self.spec().id
    }

    /// The fully qualified block id.
    pub const fn block_id(self) -> &'static str {
        self.spec().block_id
    }

    /// The fully qualified item id of the placeable chest item.
    pub const fn item_id(self) -> &'static str {
        self.spec().item_id
    }

    /// The tier's data row.
    pub const fn spec(self) -> &'static TierSpec {
        &TIERS[self as usize]
    }

    /// Number of storage slots (`rows * cols`).
    pub const fn slots(self) -> usize {
        self.spec().slots()
    }

    pub const fn rows(self) -> usize {
        self.spec().rows
    }

    pub const fn cols(self) -> usize {
        self.spec().cols
    }

    /// Whether an item with this canonical id may enter the chest.
    pub fn accepts_item(self, item_id: &str) -> bool {
        match self.spec().allowed_item {
            None => true,
            Some(allowed) => allowed == item_id,
        }
    }
}

/// One row of the tier table. All sizes are compile-time facts.
#[derive(Clone, Copy, Debug)]
pub struct TierSpec {
    /// Stable path segment.
    pub id: &'static str,
    /// Block id, `ironchest:<id>_chest` (dirt uses `dirt_chest`).
    pub block_id: &'static str,
    /// Block item id (identical to the block id).
    pub item_id: &'static str,
    /// English display name.
    pub display_name: &'static str,
    /// Storage grid rows.
    pub rows: usize,
    /// Storage grid columns.
    pub cols: usize,
    /// Blast resistance in vanilla units (obsidian chest is explosion proof).
    pub explosion_resistance: f32,
    /// Crystal-style transparent body.
    pub transparent: bool,
    /// Render the top eight items through the lid.
    pub render_top_items: bool,
    /// If set, the only item id that may enter.
    pub allowed_item: Option<&'static str>,
    /// Texture stem below `ironchest:block/`.
    pub texture: &'static str,
    /// Base recipe material (a vanilla item id) where a direct recipe exists.
    pub direct_material: Option<&'static str>,
    /// Tiers directly upgradeable into this one using an upgrade item.
    pub upgrade_sources: &'static [ChestTier],
}

impl TierSpec {
    /// Storage capacity in slots.
    pub const fn slots(&self) -> usize {
        self.rows * self.cols
    }

    /// Whether this row is the single-slot dirt chest.
    pub const fn is_dirt(&self) -> bool {
        self.rows == 1 && self.cols == 1
    }
}

/// The one table. Order is the enum discriminant order.
pub const TIERS: [TierSpec; 8] = [
    TierSpec {
        id: "copper",
        block_id: "ironchest:copper_chest",
        item_id: "ironchest:copper_chest",
        display_name: "Copper Chest",
        rows: 5,
        cols: 9,
        explosion_resistance: 3.0,
        transparent: false,
        render_top_items: false,
        allowed_item: None,
        texture: "copper_chest",
        direct_material: Some("minecraft:copper_ingot"),
        upgrade_sources: &[],
    },
    TierSpec {
        id: "iron",
        block_id: "ironchest:iron_chest",
        item_id: "ironchest:iron_chest",
        display_name: "Iron Chest",
        rows: 6,
        cols: 9,
        explosion_resistance: 3.0,
        transparent: false,
        render_top_items: false,
        allowed_item: None,
        texture: "iron_chest",
        direct_material: Some("minecraft:iron_ingot"),
        upgrade_sources: &[ChestTier::Copper],
    },
    TierSpec {
        id: "silver",
        block_id: "ironchest:silver_chest",
        item_id: "ironchest:silver_chest",
        display_name: "Silver Chest",
        rows: 8,
        cols: 9,
        explosion_resistance: 3.0,
        transparent: false,
        render_top_items: false,
        allowed_item: None,
        texture: "silver_chest",
        direct_material: Some("minecraft:iron_ingot"),
        upgrade_sources: &[ChestTier::Copper],
    },
    TierSpec {
        id: "gold",
        block_id: "ironchest:gold_chest",
        item_id: "ironchest:gold_chest",
        display_name: "Gold Chest",
        rows: 9,
        cols: 9,
        explosion_resistance: 3.0,
        transparent: false,
        render_top_items: false,
        allowed_item: None,
        texture: "gold_chest",
        direct_material: Some("minecraft:gold_ingot"),
        upgrade_sources: &[ChestTier::Iron, ChestTier::Silver],
    },
    TierSpec {
        id: "diamond",
        block_id: "ironchest:diamond_chest",
        item_id: "ironchest:diamond_chest",
        display_name: "Diamond Chest",
        rows: 9,
        cols: 12,
        explosion_resistance: 3.0,
        transparent: false,
        render_top_items: false,
        allowed_item: None,
        texture: "diamond_chest",
        direct_material: Some("minecraft:diamond"),
        upgrade_sources: &[ChestTier::Gold],
    },
    TierSpec {
        id: "crystal",
        block_id: "ironchest:crystal_chest",
        item_id: "ironchest:crystal_chest",
        display_name: "Crystal Chest",
        rows: 9,
        cols: 12,
        explosion_resistance: 3.0,
        transparent: true,
        render_top_items: true,
        allowed_item: None,
        texture: "crystal_chest",
        direct_material: Some("minecraft:glass"),
        upgrade_sources: &[ChestTier::Diamond],
    },
    TierSpec {
        id: "obsidian",
        block_id: "ironchest:obsidian_chest",
        item_id: "ironchest:obsidian_chest",
        display_name: "Obsidian Chest",
        rows: 9,
        cols: 12,
        explosion_resistance: 1200.0,
        transparent: false,
        render_top_items: false,
        allowed_item: None,
        texture: "obsidian_chest",
        direct_material: Some("minecraft:obsidian"),
        upgrade_sources: &[ChestTier::Diamond],
    },
    TierSpec {
        id: "dirt",
        block_id: "ironchest:dirt_chest",
        item_id: "ironchest:dirt_chest",
        display_name: "DirtChest 9000",
        rows: 1,
        cols: 1,
        explosion_resistance: 3.0,
        transparent: false,
        render_top_items: false,
        allowed_item: Some("minecraft:dirt"),
        texture: "dirt_chest",
        direct_material: Some("minecraft:dirt"),
        upgrade_sources: &[],
    },
];

/// Every tier in creative order.
pub const ALL_TIERS: [ChestTier; 8] = [
    ChestTier::Copper,
    ChestTier::Iron,
    ChestTier::Silver,
    ChestTier::Gold,
    ChestTier::Diamond,
    ChestTier::Crystal,
    ChestTier::Obsidian,
    ChestTier::Dirt,
];

/// Look a tier up by its bare id (`iron`) or block id (`ironchest:iron_chest`).
pub fn tier_by_id(id: &str) -> Option<ChestTier> {
    ALL_TIERS.into_iter().find(|tier| {
        tier.id() == id
            || tier.block_id() == id
            || tier.item_id() == id
            || tier.spec().texture == id
    })
}

/// Look a tier up by a block id that may be namespaced differently.
pub fn tier_by_block_id(block_id: &str) -> Option<ChestTier> {
    let path = block_id.split_once(':').map_or(block_id, |(_, path)| path);
    ALL_TIERS.into_iter().find(|tier| {
        let spec = tier.spec();
        spec.block_id == block_id
            || spec.block_id.split_once(':').map(|(_, p)| p) == Some(path)
            || spec.id == path
            || spec.texture == path
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tier_has_the_required_capacity() {
        let expected = [
            (ChestTier::Copper, 45, 5, 9),
            (ChestTier::Iron, 54, 6, 9),
            (ChestTier::Silver, 72, 8, 9),
            (ChestTier::Gold, 81, 9, 9),
            (ChestTier::Diamond, 108, 9, 12),
            (ChestTier::Crystal, 108, 9, 12),
            (ChestTier::Obsidian, 108, 9, 12),
            (ChestTier::Dirt, 1, 1, 1),
        ];
        for (tier, slots, rows, cols) in expected {
            assert_eq!(tier.slots(), slots, "{tier:?}");
            assert_eq!(tier.rows(), rows, "{tier:?}");
            assert_eq!(tier.cols(), cols, "{tier:?}");
        }
    }

    #[test]
    fn treasure_properties_match_the_spec() {
        assert_eq!(ChestTier::Obsidian.spec().explosion_resistance, 1200.0);
        assert!(ChestTier::Crystal.spec().transparent);
        assert!(ChestTier::Crystal.spec().render_top_items);
        for tier in [
            ChestTier::Copper,
            ChestTier::Iron,
            ChestTier::Silver,
            ChestTier::Gold,
            ChestTier::Diamond,
            ChestTier::Crystal,
            ChestTier::Dirt,
        ] {
            assert_eq!(tier.spec().explosion_resistance, 3.0, "{tier:?}");
        }
    }

    #[test]
    fn dirt_only_accepts_dirt() {
        assert!(ChestTier::Dirt.accepts_item("minecraft:dirt"));
        assert!(!ChestTier::Dirt.accepts_item("minecraft:cobblestone"));
        for tier in ALL_TIERS.into_iter().filter(|t| *t != ChestTier::Dirt) {
            assert!(tier.accepts_item("minecraft:dirt"));
            assert!(tier.accepts_item("minecraft:diamond"));
        }
    }

    #[test]
    fn lookup_accepts_bare_and_namespaced_ids() {
        assert_eq!(tier_by_id("iron"), Some(ChestTier::Iron));
        assert_eq!(tier_by_id("ironchest:iron_chest"), Some(ChestTier::Iron));
        assert_eq!(tier_by_block_id("iron_chest"), Some(ChestTier::Iron));
        assert_eq!(
            tier_by_block_id("ironchest:dirt_chest"),
            Some(ChestTier::Dirt)
        );
        assert_eq!(tier_by_id("mithril"), None);
    }
}
