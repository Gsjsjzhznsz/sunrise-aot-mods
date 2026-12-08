// SPDX-License-Identifier: GPL-3.0-or-later
//! Deterministic data-pack JSON supplied at load through `data_pack_files`.
//!
//! The same JSON is written to `data/` by `tools/gen_assets.py` so it ships
//! with the package and is checked by the asset integrity test.

use ironchest_core::{ALL_TIERS, ALL_UPGRADES, ChestTier, UpgradeTarget};

fn shaped(result: &str, pattern: [&str; 3], key: &[(&str, &str)]) -> String {
    let keys = key
        .iter()
        .map(|(symbol, item)| format!("\"{symbol}\":\"{item}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"type\":\"minecraft:crafting_shaped\",\"category\":\"building\",\"pattern\":[\"{}\",\"{}\",\"{}\"],\"key\":{{{keys}}},\"result\":{{\"id\":\"{result}\",\"count\":1}}}}",
        pattern[0], pattern[1], pattern[2]
    )
}

fn direct_material(tier: ChestTier) -> &'static str {
    match tier {
        ChestTier::Copper => "minecraft:copper_ingot",
        ChestTier::Iron => "minecraft:iron_ingot",
        ChestTier::Silver => "minecraft:quartz",
        ChestTier::Gold => "minecraft:gold_ingot",
        ChestTier::Diamond => "minecraft:diamond",
        ChestTier::Crystal => "minecraft:glass",
        ChestTier::Obsidian => "minecraft:obsidian",
        ChestTier::Dirt => "minecraft:dirt",
    }
}

/// The direct crafting recipe for one chest.
pub fn chest_recipe(tier: ChestTier) -> String {
    let result = tier.item_id();
    match tier {
        ChestTier::Crystal => shaped(
            result,
            ["GGG", "GDG", "GGG"],
            &[("G", "minecraft:glass"), ("D", "ironchest:diamond_chest")],
        ),
        ChestTier::Obsidian => shaped(
            result,
            ["OOO", "ODO", "OOO"],
            &[
                ("O", "minecraft:obsidian"),
                ("D", "ironchest:diamond_chest"),
            ],
        ),
        _ => shaped(
            result,
            ["MMM", "MCM", "MMM"],
            &[("M", direct_material(tier)), ("C", "minecraft:chest")],
        ),
    }
}

/// The crafting recipe for one upgrade item.
pub fn upgrade_recipe(id: &str) -> Option<String> {
    let upgrade = ALL_UPGRADES.into_iter().find(|upgrade| upgrade.id == id)?;
    let center = match upgrade.source {
        UpgradeTarget::VanillaWood => "minecraft:chest".to_owned(),
        UpgradeTarget::IronChest(tier) => tier.item_id().to_owned(),
    };
    Some(shaped(
        upgrade.item_id,
        ["MMM", "MCM", "MMM"],
        &[("M", upgrade.material), ("C", &center)],
    ))
}

/// A drop-self loot table.
pub fn loot_table(tier: ChestTier) -> String {
    format!(
        "{{\"type\":\"minecraft:block\",\"pools\":[{{\"condition\":{{\"type\":\"minecraft:survives_explosion\"}},\"entries\":[{{\"type\":\"minecraft:item\",\"name\":\"{}\"}}],\"rolls\":1}}],\"random_sequence\":\"ironchest:blocks/{}\"}}",
        tier.item_id(),
        tier.spec().texture
    )
}

/// All `(pack path, JSON)` entries the mod contributes at load.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for tier in ALL_TIERS {
        files.push((
            format!("recipe/ironchest:{}_chest", tier.id()),
            chest_recipe(tier).into_bytes(),
        ));
        files.push((
            format!("loot_table/ironchest:blocks/{}", tier.spec().texture),
            loot_table(tier).into_bytes(),
        ));
    }
    for upgrade in ALL_UPGRADES {
        if let Some(recipe) = upgrade_recipe(upgrade.id) {
            files.push((
                format!("recipe/ironchest:{}", upgrade.id),
                recipe.into_bytes(),
            ));
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_files_match_the_packaged_data() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for (pack_path, bytes) in files() {
            let (kind, rest) = pack_path.split_once('/').expect("kind/name");
            let (namespace, path) = rest.split_once(':').expect("namespace:path");
            let file = root
                .join("data")
                .join(namespace)
                .join(kind)
                .join(format!("{path}.json"));
            let packaged = std::fs::read_to_string(&file)
                .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            let runtime: serde_json::Value = serde_json::from_slice(&bytes).expect("runtime JSON");
            let packaged: serde_json::Value =
                serde_json::from_str(&packaged).expect("packaged JSON");
            assert_eq!(runtime, packaged, "{}", file.display());
        }
    }
}
