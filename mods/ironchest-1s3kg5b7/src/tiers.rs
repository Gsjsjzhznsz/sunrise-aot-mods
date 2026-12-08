//! `IronChestType`, `ChestChangerType` and `GUIChest.GUI`: the chest tiers, the upgrades and each tier's screen.

/// One chest tier (`IronChestType`), with its screen (`GUIChest.GUI`).
#[derive(Debug, PartialEq)]
pub(crate) struct Tier {
    /// The Java enum name (also what the upgrade blocklist names).
    pub name: &'static str,
    /// The block, item and menu id.
    pub block: &'static str,
    /// Slots (`size`) and slots per row (`rowLength`).
    pub size: usize,
    pub row: usize,
    /// The chest model's texture (`textures/model/<x>.png`), as a block-atlas sprite.
    pub sprite: &'static str,
    /// The screen's texture and size (`GUIChest.ResourceList`, `xSize`, `ySize`).
    pub gui: &'static str,
    pub gui_w: f32,
    pub gui_h: f32,
}

macro_rules! tier {
    ($name:literal, $block:literal, $size:literal, $row:literal, $model:literal, $gui:literal, $w:literal, $h:literal) => {
        Tier {
            name: $name,
            block: concat!("ironchest:", $block),
            size: $size,
            row: $row,
            sprite: concat!("ironchest:block/chest/", $model),
            gui: concat!("ironchest:gui/", $gui),
            gui_w: $w,
            gui_h: $h,
        }
    };
}

/// The tiers in the Java mod's ordinal order.
pub(crate) const TIERS: [Tier; 11] = [
    tier!("IRON", "iron_chest", 54, 9, "ironchest", "ironcontainer", 184.0, 202.0),
    tier!("GOLD", "gold_chest", 81, 9, "goldchest", "goldcontainer", 184.0, 256.0),
    tier!("DIAMOND", "diamond_chest", 108, 12, "diamondchest", "diamondcontainer", 238.0, 256.0),
    tier!("COPPER", "copperchest", 45, 9, "copperchest", "coppercontainer", 184.0, 184.0),
    tier!("STEEL", "steel_chest", 72, 9, "silverchest", "silvercontainer", 184.0, 238.0),
    tier!("CRYSTAL", "crystal_chest", 108, 12, "crystalchest", "diamondcontainer", 238.0, 256.0),
    tier!("OBSIDIAN", "obsidian_chest", 108, 12, "obsidianchest", "diamondcontainer", 238.0, 256.0),
    tier!("DIRTCHEST9000", "dirt_chest", 1, 1, "dirtchest", "dirtcontainer", 184.0, 184.0),
    tier!("NETHERITE", "netherite_chest", 135, 15, "netheritechest", "netheritecontainer", 292.0, 256.0),
    tier!("DARKSTEEL", "dark_steel_chest", 135, 15, "darksteelchest", "netheritecontainer", 292.0, 256.0),
    tier!("SILVER", "silver_chest", 72, 9, "silverchest", "silvercontainer", 184.0, 238.0),
];

#[cfg(test)]
pub(crate) const CRYSTAL: usize = 5;
pub(crate) const DIRT: usize = 7;

/// The tier of block `id`.
pub(crate) fn tier_of(id: &str) -> Option<usize> {
    TIERS.iter().position(|t| t.block == id)
}

impl Tier {
    /// `IronChestType.isTransparent`: the crystal chest shows its contents.
    pub fn transparent(&self) -> bool {
        self.name == "CRYSTAL"
    }

    /// `getRowCount`.
    #[cfg(test)]
    pub fn rows(&self) -> usize {
        self.size / self.row
    }

    /// `ContainerIronChest.layoutContainer`: where each of the chest's slots is on its screen.
    pub fn slot_positions(&self) -> Vec<[f32; 2]> {
        if self.name == "DIRTCHEST9000" {
            return vec![[12.0 + 4.0 * 18.0, 8.0 + 2.0 * 18.0]];
        }
        (0..self.size).map(|i| [12.0 + (i % self.row) as f32 * 18.0, 8.0 + (i / self.row) as f32 * 18.0]).collect()
    }

    /// The player inventory's first row: `leftCol` and `ySize - 4 * 18 - 10` (the hotbar is 58 below it).
    pub fn inventory_at(&self) -> [f32; 2] {
        [((self.gui_w as i32 - 162) / 2 + 1) as f32, self.gui_h - 82.0]
    }
}

/// The wooden chest an upgrade starts from (`IronChestType.WOOD`): vanilla's chests (`TileEntityChest`, which the
/// trapped chest is too in 1.7).
pub(crate) const WOOD: usize = usize::MAX;

/// `ChestChangerType`: (item id, source tier, target tier).
pub(crate) const UPGRADES: [(&str, usize, usize); 17] = [
    ("ironchest:iron_gold_upgrade", 0, 1),
    ("ironchest:gold_diamond_upgrade", 1, 2),
    ("ironchest:copper_silver_upgrade", 3, 10),
    ("ironchest:silver_gold_upgrade", 10, 1),
    ("ironchest:copper_steel_upgrade", 3, 4),
    ("ironchest:steel_gold_upgrade", 4, 1),
    ("ironchest:copper_iron_upgrade", 3, 0),
    ("ironchest:diamond_crystal_upgrade", 2, 5),
    ("ironchest:wood_iron_upgrade", WOOD, 0),
    ("ironchest:wood_copper_upgrade", WOOD, 3),
    ("ironchest:diamond_obsidian_upgrade", 2, 6),
    ("ironchest:obsidian_netherite_upgrade", 6, 8),
    ("ironchest:diamond_dark_steel_upgrade", 2, 9),
    ("ironchest:crystal_dark_steel_upgrade", 5, 9),
    ("ironchest:obsidian_dark_steel_upgrade", 6, 9),
    ("ironchest:iron_steel_upgrade", 0, 4),
    ("ironchest:iron_silver_upgrade", 0, 10),
];

pub(crate) fn upgrade_of(item: &str) -> Option<(usize, usize)> {
    UPGRADES.iter().find(|u| u.0 == item).map(|u| (u.1, u.2))
}

/// Vanilla's chests an upgrade from wood takes.
pub(crate) fn is_wooden_chest(block: &str) -> bool {
    matches!(block, "minecraft:chest" | "minecraft:trapped_chest")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_fill_each_screen_as_the_java_container() {
        for t in &TIERS {
            let slots = t.slot_positions();
            assert_eq!(slots.len(), t.size);
            assert_eq!(t.rows() * t.row, t.size);
            let last = slots.last().unwrap();
            // Every slot inside the screen and above the player's inventory.
            assert!(last[0] + 18.0 <= t.gui_w, "{}", t.name);
            assert!(last[1] + 18.0 <= t.inventory_at()[1], "{}", t.name);
        }
        assert_eq!(TIERS[0].inventory_at(), [12.0, 120.0]);
        assert_eq!(TIERS[8].inventory_at(), [66.0, 174.0]);
    }

    #[test]
    fn upgrades_name_real_tiers() {
        for (_, from, to) in UPGRADES {
            assert!(from == WOOD || from < TIERS.len());
            assert!(to < TIERS.len());
        }
        assert_eq!(upgrade_of("ironchest:wood_iron_upgrade"), Some((WOOD, 0)));
        assert_eq!(tier_of("ironchest:crystal_chest"), Some(CRYSTAL));
        assert_eq!(tier_of("ironchest:dirt_chest"), Some(DIRT));
    }
}
