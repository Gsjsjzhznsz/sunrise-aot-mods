//! The tools that are storage cells (IBasicCellItem): the matter cannon (MatterCannonItem: one type of ammo, 512 bytes,
//! 8 a type) and the colour applicator (ColorApplicatorItem: 27 types of paint, 2048 bytes, 32 a type). They go in a
//! drive or an ME chest to be filled (and their tooltip shows bytes and types as a cell's), each keeping out what it
//! can't use (`isBlackListed`); their cards go on in the cell workbench (`Upgrades.add` for each, InitUpgrades).
//!
//! The matter cannon's ammo and weights are only the loaded `ae2:matter_cannon` recipes (AE2's own are
//! `data/ae2/recipe/matter_cannon/`), so a data pack adds, overrides and removes them. Which items a cell takes is
//! decided from recipes and item tags, so the answer is kept per item id, worked out on the server (`refresh`) and read
//! where a cell is mounted (`cells::cell_inventory`, which has no host).

use crate::core::{CellType, KeyType};
use mod_api::serde_json::Value;
use mod_api::*;
use std::collections::HashMap;
use std::sync::RwLock;

pub(crate) const CANNON: &str = "ae2:matter_cannon";
pub(crate) const APPLICATOR: &str = "ae2:color_applicator";

/// The cell each tool is (IBasicCellItem's bytes, bytes a type, types, idle drain 0.5).
pub(crate) fn cell_type(item: &str) -> Option<CellType> {
    let (total_bytes, bytes_per_type, total_types) = match item {
        CANNON => (512, 8, 1),
        // StorageTier.SIZE_4K.bytes() / 2 and / 128.
        APPLICATOR => (2048, 32, 27),
        _ => return None,
    };
    Some(CellType {
        key_type: KeyType::Items,
        total_bytes,
        bytes_per_type,
        total_types,
        idle_drain: 0.5,
        storable_in_storage_cell: true,
    })
}

// ---- What each takes (kept per item id)

#[derive(Default)]
struct Known {
    /// An item's AE colour for the applicator (`ColorApplicatorItem.getColorFromItem`), from the `c:dyes/<colour>` tags.
    dye_tags: HashMap<String, usize>,
    /// Item id -> weight, from the loaded `ae2:matter_cannon` recipes.
    ammo: HashMap<String, f32>,
}

static KNOWN: RwLock<Option<Known>> = RwLock::new(None);

/// Whether the tables must be made (again): at the start and after each tag update, which every `/reload` ends with.
pub(crate) static STALE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn refresh_if_stale(host: &dyn Host) {
    if STALE.swap(false, std::sync::atomic::Ordering::Relaxed) {
        refresh(host);
    }
}

/// Works out the ammo and dye tables with the server's tags and recipes.
pub(crate) fn refresh(host: &dyn Host) {
    crate::cells::ids(host);
    let tags = host.tags();
    let tagged = |tag: &str| -> Vec<String> {
        let Some(key) = Identifier::parse(tag).ok().and_then(|id| tags.key(&id)) else {
            return Vec::new();
        };
        tag_items(tags.items(key.typed::<ItemKey>()))
            .into_iter()
            .map(|item| crate::cells::key_id(item).to_owned())
            .collect()
    };
    let ammo = ammo_table(&host.recipes_of_type(CANNON), tagged);
    let mut dye_tags = HashMap::new();
    for (c, name) in crate::paint::COLORS.iter().enumerate().take(16) {
        for item in tagged(&format!("c:dyes/{name}")) {
            dye_tags.entry(item).or_insert(c);
        }
    }
    let mut g = KNOWN.write().unwrap_or_else(|e| e.into_inner());
    *g = Some(Known { dye_tags, ammo });
}

/// MatterCannonAmmo recipes to item weights; the first recipe naming an item wins (MatterCannonItem.getPenetration).
fn ammo_table(recipes: &[Recipe], tagged: impl Fn(&str) -> Vec<String>) -> HashMap<String, f32> {
    let mut table = HashMap::new();
    for recipe in recipes {
        let weight = recipe.json.get("weight").and_then(Value::as_f64);
        let items = recipe.json.get("ammo").and_then(|a| ammo_items(a, &tagged));
        let (Some(weight), Some(items)) = (weight, items) else {
            eprintln!(
                "[AE2] Skipped matter cannon recipe {}: bad `ammo` or `weight`",
                recipe.id
            );
            continue;
        };
        for item in items {
            table.entry(item).or_insert(weight as f32);
        }
    }
    table
}

/// AE2 15.4's ingredient JSON: `{"item"}`, `{"tag"}` or a list of them.
fn ammo_items(ammo: &Value, tagged: &impl Fn(&str) -> Vec<String>) -> Option<Vec<String>> {
    if let Some(list) = ammo.as_array() {
        let parts: Option<Vec<_>> = list.iter().map(|a| ammo_items(a, tagged)).collect();
        return parts.map(|p| p.concat());
    }
    if let Some(item) = ammo.get("item").and_then(Value::as_str) {
        return Some(vec![item.to_owned()]);
    }
    ammo.get("tag").and_then(Value::as_str).map(tagged)
}

pub(crate) fn forget_all() {
    *KNOWN.write().unwrap_or_else(|e| e.into_inner()) = None;
    STALE.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// MatterCannonItem.getPenetration: the ammo's weight (0 for paint balls and anything else).
pub(crate) fn ammo_weight(item: &str) -> f32 {
    let g = KNOWN.read().unwrap_or_else(|e| e.into_inner());
    g.as_ref()
        .and_then(|k| k.ammo.get(item).copied())
        .unwrap_or(0.0)
}

/// ColorApplicatorItem.getColorFromItem: a snowball is TRANSPARENT, a paint ball its colour, a vanilla dye or anything in
/// a `c:dyes/<colour>` tag that colour.
pub(crate) fn paint_color(item: &str) -> Option<usize> {
    if item == "minecraft:snowball" {
        return Some(crate::paint::TRANSPARENT);
    }
    if let Some((c, _)) = crate::paint::paint_ball(item) {
        return Some(c);
    }
    if let Some(c) = item
        .strip_prefix("minecraft:")
        .and_then(|n| n.strip_suffix("_dye"))
        .and_then(crate::paint::color_index)
        .filter(|c| *c < 16)
    {
        return Some(c);
    }
    let g = KNOWN.read().unwrap_or_else(|e| e.into_inner());
    g.as_ref().and_then(|k| k.dye_tags.get(item).copied())
}

/// `isBlackListed`'s other side: what each tool's cell takes. The cannon: ammo (a weight above 0) or a paint ball; the
/// applicator: anything with a colour.
pub(crate) fn accepts(tool: &str, item: &str) -> bool {
    match tool {
        CANNON => ammo_weight(item) > 0.0 || crate::paint::paint_ball(item).is_some(),
        APPLICATOR => paint_color(item).is_some(),
        _ => true,
    }
}

// ---- Cards (the cell workbench and the item screens)

/// The items the cell workbench takes beside the storage cells and view cells (ICellWorkbenchItem: the portable cells,
/// the matter cannon, the colour applicator; a wireless terminal is no ICellWorkbenchItem, its own screen takes its cards).
pub(crate) fn workbench_takes(item: &str) -> bool {
    item == CANNON || item == APPLICATOR || crate::portable::portable_type(item).is_some()
}

/// The upgrade slots of what the cell workbench holds (each item's `getUpgrades`).
pub(crate) fn upgrade_slots(item: &str) -> Option<usize> {
    match item {
        CANNON => Some(4),
        APPLICATOR => Some(2),
        i if i.starts_with("ae2:portable_item_cell_") => Some(4),
        i if i.starts_with("ae2:portable_fluid_cell_") => Some(3),
        "ae2:wireless_terminal" | "ae2:wireless_crafting_terminal" => Some(2),
        _ => None,
    }
}

/// InitUpgrades: how many of `card` each item takes (0: none). Storage cells: fuzzy (items only), inverter, equal
/// distribution and void, one each.
pub(crate) fn card_limit(item: &str, card: &str) -> usize {
    let one_of = |cards: &[&str]| usize::from(cards.contains(&card));
    match item {
        CANNON => match card {
            "ae2:energy_card" => 2,
            "ae2:speed_card" => 4,
            _ => one_of(&["ae2:fuzzy_card", "ae2:inverter_card", "ae2:void_card"]),
        },
        APPLICATOR => match card {
            "ae2:energy_card" => 2,
            _ => one_of(&["ae2:equal_distribution_card", "ae2:void_card"]),
        },
        "ae2:wireless_terminal" | "ae2:wireless_crafting_terminal" => {
            if card == "ae2:energy_card" {
                2
            } else {
                0
            }
        }
        i if i.starts_with("ae2:portable_item_cell_") => match card {
            "ae2:energy_card" => 2,
            _ => one_of(&[
                "ae2:fuzzy_card",
                "ae2:inverter_card",
                "ae2:equal_distribution_card",
                "ae2:void_card",
            ]),
        },
        i if i.starts_with("ae2:portable_fluid_cell_") => match card {
            "ae2:energy_card" => 2,
            _ => one_of(&[
                "ae2:inverter_card",
                "ae2:equal_distribution_card",
                "ae2:void_card",
            ]),
        },
        "ae2:view_cell" => one_of(&["ae2:fuzzy_card", "ae2:inverter_card"]),
        i => match crate::cells::cell_type(i) {
            Some(t) if t.key_type == KeyType::Fluids => one_of(&[
                "ae2:inverter_card",
                "ae2:equal_distribution_card",
                "ae2:void_card",
            ]),
            Some(_) => one_of(&[
                "ae2:fuzzy_card",
                "ae2:inverter_card",
                "ae2:equal_distribution_card",
                "ae2:void_card",
            ]),
            None => 0,
        },
    }
}

/// The cards from the workbench's slots that go on `item`: in slot order, as many as it has slots, each card no more
/// than the item takes of it.
pub(crate) fn cards_for(item: &str, offered: &[String], slots: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in offered.iter().filter(|c| !c.is_empty()) {
        if out.len() >= slots {
            break;
        }
        let have = out.iter().filter(|x| *x == c).count();
        if have < card_limit(item, c) {
            out.push(c.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn tool_cells() {
        let c = cell_type(CANNON).expect("a cell");
        assert_eq!(
            (c.total_bytes, c.bytes_per_type, c.total_types),
            (512, 8, 1)
        );
        let a = cell_type(APPLICATOR).expect("a cell");
        assert_eq!(
            (a.total_bytes, a.bytes_per_type, a.total_types),
            (2048, 32, 27)
        );
        assert!(cell_type("ae2:charged_staff").is_none());
    }

    fn recipe(id: &str, json: Value) -> Recipe {
        Recipe::new(id, CANNON, std::sync::Arc::new(json))
    }

    fn shipped_in(dir: &std::path::Path, id: &str, out: &mut Vec<Recipe>) {
        for entry in std::fs::read_dir(dir).expect("a recipe folder") {
            let path = entry.expect("an entry").path();
            let id = format!(
                "{id}/{}",
                path.file_stem().expect("a name").to_string_lossy()
            );
            if path.is_dir() {
                shipped_in(&path, &id, out);
            } else {
                let text = std::fs::read_to_string(&path).expect("a recipe file");
                out.push(recipe(
                    &id,
                    mod_api::serde_json::from_str(&text).expect(&id),
                ));
            }
        }
    }

    fn shipped() -> Vec<Recipe> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut out = Vec::new();
        shipped_in(
            &dir.join("data/ae2/recipe/matter_cannon"),
            "ae2:matter_cannon",
            &mut out,
        );
        out
    }

    fn nugget_tags(tag: &str) -> Vec<String> {
        tag.strip_prefix("c:")
            .and_then(|t| t.strip_suffix("_nuggets"))
            .map(|metal| format!("test:{metal}_nugget"))
            .into_iter()
            .collect()
    }

    #[test]
    fn shipped_ammo_recipes() {
        let recipes = shipped();
        assert_eq!(recipes.len(), 68);
        for r in &recipes {
            assert_eq!(r.json["type"], CANNON, "{}", r.id);
            if let Some(tag) = r.json["ammo"].get("tag") {
                let condition = &r.json["fabric:load_conditions"][0];
                assert_eq!(condition["condition"], "fabric:tags_populated", "{}", r.id);
                assert_eq!(condition["values"][0], *tag, "{}", r.id);
            }
        }
        let table = ammo_table(&recipes, nugget_tags);
        assert_eq!(table.len(), recipes.len());
        for (item, weight) in [
            ("ae2:matter_ball", 32.0),
            ("test:copper_nugget", 63.546),
            ("test:gold_nugget", 196.96655),
            ("test:iron_nugget", 55.845),
            ("test:lead_nugget", 207.2),
            ("test:lithium_nugget", 6.941),
            ("test:plutonium_nugget", 244.0),
        ] {
            assert_eq!(table.get(item), Some(&weight), "{item}");
        }
    }

    #[test]
    fn a_pack_overrides_and_removes_ammo() {
        let mut recipes = shipped();
        recipes.retain(|r| r.id != "ae2:matter_cannon/matter_ball");
        let gold = recipes
            .iter_mut()
            .find(|r| r.id == "ae2:matter_cannon/nuggets/gold")
            .expect("AE2's gold recipe");
        *gold = recipe(
            &gold.id,
            json!({"ammo": {"tag": "c:gold_nuggets"}, "weight": 1.5}),
        );
        recipes.push(recipe(
            "pack:stick",
            json!({"ammo": {"item": "minecraft:stick"}, "weight": 5}),
        ));
        let table = ammo_table(&recipes, nugget_tags);
        assert_eq!(table.get("ae2:matter_ball"), None);
        assert_eq!(table.get("test:gold_nugget"), Some(&1.5));
        assert_eq!(table.get("minecraft:stick"), Some(&5.0));
        assert_eq!(table.get("test:iron_nugget"), Some(&55.845));
        assert!(ammo_table(&[], nugget_tags).is_empty());
        assert_eq!(ammo_weight("ae2:matter_ball"), 0.0);
        assert!(!accepts(CANNON, "ae2:matter_ball"));
    }

    #[test]
    fn ammo_recipe_parsing() {
        let list = json!([{"item": "minecraft:stick"}, {"tag": "c:tin_nuggets"}]);
        let recipes = [
            recipe("pack:list", json!({"ammo": list, "weight": 2})),
            recipe(
                "pack:again",
                json!({"ammo": {"item": "minecraft:stick"}, "weight": 9}),
            ),
            recipe(
                "pack:no_weight",
                json!({"ammo": {"item": "minecraft:dirt"}}),
            ),
            recipe("pack:no_ammo", json!({"weight": 3})),
            recipe(
                "pack:half",
                json!({"ammo": [{"item": "minecraft:sand"}, {}], "weight": 3}),
            ),
        ];
        let table = ammo_table(&recipes, nugget_tags);
        assert_eq!(table.len(), 2);
        assert_eq!(table.get("minecraft:stick"), Some(&2.0));
        assert_eq!(table.get("test:tin_nugget"), Some(&2.0));
    }

    #[test]
    fn paint_and_cell_filters() {
        assert!(accepts(CANNON, "ae2:blue_lumen_paint_ball"));
        assert!(!accepts(CANNON, "minecraft:dirt"));
        assert_eq!(paint_color("minecraft:snowball"), Some(16));
        assert_eq!(paint_color("minecraft:light_gray_dye"), Some(8));
        assert_eq!(paint_color("ae2:black_paint_ball"), Some(15));
        assert_eq!(paint_color("minecraft:stick"), None);
        assert!(
            accepts(APPLICATOR, "minecraft:red_dye") && !accepts(APPLICATOR, "ae2:matter_ball")
        );
    }

    #[test]
    fn card_limits() {
        assert_eq!(card_limit(CANNON, "ae2:speed_card"), 4);
        assert_eq!(card_limit(CANNON, "ae2:energy_card"), 2);
        assert_eq!(card_limit(CANNON, "ae2:fuzzy_card"), 1);
        assert_eq!(card_limit(CANNON, "ae2:equal_distribution_card"), 0);
        assert_eq!(card_limit(APPLICATOR, "ae2:void_card"), 1);
        assert_eq!(card_limit(APPLICATOR, "ae2:fuzzy_card"), 0);
        assert_eq!(
            card_limit("ae2:portable_item_cell_4k", "ae2:energy_card"),
            2
        );
        assert_eq!(
            card_limit("ae2:portable_fluid_cell_4k", "ae2:fuzzy_card"),
            0
        );
        assert_eq!(card_limit("ae2:item_storage_cell_1k", "ae2:fuzzy_card"), 1);
        assert_eq!(card_limit("ae2:fluid_storage_cell_1k", "ae2:fuzzy_card"), 0);
        assert_eq!(card_limit("ae2:item_storage_cell_1k", "ae2:speed_card"), 0);
        let offered: Vec<String> = [
            "ae2:speed_card",
            "ae2:speed_card",
            "ae2:fuzzy_card",
            "ae2:fuzzy_card",
            "ae2:energy_card",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            cards_for(CANNON, &offered, 4),
            vec![
                "ae2:speed_card",
                "ae2:speed_card",
                "ae2:fuzzy_card",
                "ae2:energy_card"
            ]
        );
        assert_eq!(cards_for(APPLICATOR, &offered, 2), vec!["ae2:energy_card"]);
        assert!(
            workbench_takes(CANNON)
                && workbench_takes("ae2:portable_fluid_cell_1k")
                && !workbench_takes("ae2:wireless_terminal")
        );
    }
}

/// A tag's members, in order: none for a tag that is missing or not ready yet (as the list read gave none).
fn tag_items(members: TagMembers<ItemKey>) -> Vec<ItemKey> {
    match members {
        TagMembers::Members(keys) => keys,
        _ => Vec::new(),
    }
}
