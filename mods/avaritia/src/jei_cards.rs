//! Avaritia's cards for JEI-Sunrise (Joeypc6/JEI-Sunrise, MIT, mod id `jei` 0.5.x), the installable JEI that
//! replaces the built-in one Sunrise dropped after Dev 814d486. Which route says what:
//!
//! - **Files** (`assets/avaritia/jei/`, written by `tools/make_content.py`, which `--check` validates against
//!   JEI-Sunrise's reader): the Xtreme Crafting and Neutronium Compressor categories (title, icon, catalysts: the
//!   Dire Crafting Table and the compressor) and the four information pages. The built-in JEI ignores them.
//! - **Rust** (`jei_sunrise.rs`, through `jei::api`, compiled only when the build links JEI-Sunrise): the cards,
//!   worked out here at each index build from the recipes in force and the server's config (`panel_sync`): material
//!   switches on catalyst entries, the compressor's cost after the server's modifier and multiplier. Shaped and
//!   shapeless extreme recipes share one category, the shapeless ones with JEI's shapeless marker (the audit's "one
//!   native category"). Also the Fractured Ore entries (a subtype on `minecraft:custom_data`, one extra stack per
//!   ore), and "+" into the Dire Crafting Table (`register_transfer`: the game's viewer transfer, answered by the
//!   table's `menu_transfer` part in `dire.rs`, the built-in route's server half) with its client dry run.
//! - **Not expressible** at JEI-Sunrise 0.5.8: click areas on the machines' screens (its `clickable.rs` has a fixed
//!   vanilla table and no API); the compressor's 48-tick arrow fill (`animated` takes a sprite; the card draws JEI's
//!   static arrow, as the audit prefers).
//!
//! Everything here but the host reads is pure, for `cargo test`; the module is built for tests and for the JEI-Sunrise
//! build only.

use crate::crafting::Stack;
use crate::panel::{COMPRESSOR_INPUT, COMPRESSOR_OUTPUT, COMPRESSOR_SIZE, COMPRESSOR_COST_Y, Card, EXTREME_RESULT, EXTREME_SIZE, SLOT};
use crate::transfer::{Plan as Move, Target, plan};
use mod_api::serde_json::{self, Value};

/// JEI-Sunrise draws a shapeless card's marker and word from 4 pixels above the card's top, 9 high: the grid starts
/// this far down so the marker clears the top row's frames.
pub(crate) const TOP: f32 = 6.0;
/// JEI-Sunrise's recipe arrow, 22 by 15, drawn one pixel right of where a card puts it (`window.rs` `recipe_arrow`).
pub(crate) const ARROW: [f32; 2] = [22.0, 15.0];

/// One card as JEI-Sunrise's `RecipeDef` takes it: positions are where the item sits (JEI-Sunrise frames a slot one
/// pixel out), item specs are ids with an optional components JSON (`id{...}`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardDef {
    pub id: String,
    pub size: [f32; 2],
    pub shapeless: bool,
    /// Every input slot: where, and the specs it cycles through; none for an empty cell's bare frame.
    pub inputs: Vec<([f32; 2], Vec<String>)>,
    pub output: ([f32; 2], String, u32),
    /// Where `RecipeDef::arrow` is given (JEI-Sunrise draws it one pixel right of this).
    pub arrow: [f32; 2],
    /// A line centred on its x: the compressor's cost.
    pub centered: Option<([f32; 2], String)>,
}

/// The item position for the built-in card's slot frame at `frame`, `dy` lower.
fn item_at(frame: [i32; 2], dy: f32) -> [f32; 2] {
    [frame[0] as f32 + 1.0, frame[1] as f32 + 1.0 + dy]
}

/// The arrow left of the result on the extreme card (four pixels clear of its frame), and between the compressor's
/// slots: given as `RecipeDef::arrow` takes it.
pub(crate) const EXTREME_ARROW: [f32; 2] = [EXTREME_RESULT[0] as f32 - 4.0 - ARROW[0] - 1.0, EXTREME_RESULT[1] as f32 + 1.0 + TOP];
pub(crate) const COMPRESSOR_ARROW: [f32; 2] =
    [((COMPRESSOR_INPUT[0] + SLOT + COMPRESSOR_OUTPUT[0]) as f32 - ARROW[0]) / 2.0 - 1.0, COMPRESSOR_INPUT[1] as f32 + 1.0];

/// An extreme or compressor card (`panel::extreme_card`, `panel::compressor_card`, built from specs) as JEI-Sunrise's.
/// The extreme card is the built-in's (grid, then the arrow and result under it), `TOP` lower; each of the 81 cells
/// is a slot, an empty one a bare frame. The compressor's is the built-in's, its cost centred under the arrow.
pub(crate) fn card_def(id: &str, card: &Card<String>, count: u32) -> CardDef {
    let (dy, size) = if card.full_grid() {
        (TOP, [EXTREME_SIZE[0] as f32, EXTREME_SIZE[1] as f32 + TOP])
    } else {
        (0.0, [COMPRESSOR_SIZE[0] as f32, COMPRESSOR_SIZE[1] as f32])
    };
    let inputs =
        card.slot_list().into_iter().map(|(at, held)| (item_at(at, dy), held.map(|k| card.inputs[k].1.clone()).unwrap_or_default())).collect();
    let centered = card.cost.map(|c| ([COMPRESSOR_ARROW[0] + 1.0 + ARROW[0] / 2.0, COMPRESSOR_COST_Y as f32], crate::panel::cost_text(c)));
    CardDef {
        id: id.to_owned(),
        size,
        shapeless: card.shapeless,
        inputs,
        output: (item_at(card.output.0, dy), card.output.1.clone(), count.max(1)),
        arrow: if card.full_grid() { EXTREME_ARROW } else { COMPRESSOR_ARROW },
        centered,
    }
}

/// A recipe file's result (`{"id", "count", "components"}`, or a bare id) as a spec and count: the components, when
/// it has any, as JEI-Sunrise's spec suffix, so the card shows the Infinity Pickaxe with its Fortune.
pub(crate) fn result_spec(result: &Value) -> Option<(String, u32)> {
    if let Some(id) = result.as_str() {
        return Some((id.to_owned(), 1));
    }
    let id = result.get("id")?.as_str()?;
    let count = result.get("count").and_then(Value::as_u64).map_or(1, |n| u32::try_from(n).unwrap_or(1));
    let spec = match result.get("components").and_then(Value::as_object).filter(|c| !c.is_empty()) {
        Some(c) => format!("{id}{}", Value::Object(c.clone())),
        None => id.to_owned(),
    };
    Some((spec, count.max(1)))
}

/// A Fractured Ore's components in the game's JSON form (`ExtraStack::components`): `custom_data` naming its ore, as
/// `fractured::make_ore_custom_data` writes it.
pub(crate) fn fractured_components(ore: &str) -> String {
    serde_json::json!({ "minecraft:custom_data": { crate::fractured::ORE_KEY: ore } }).to_string()
}

/// The component JEI-Sunrise tells Fractured Ores apart by (`register_subtype`).
pub(crate) const FRACTURED_SUBTYPE: &str = "minecraft:custom_data";

/// The client's dry run of "+" into the open Dire Crafting Table: the cells JEI gives (the recipe's own cell
/// numbers, each with the items it takes), the table's 81 grid stacks and the player's inventory in the menu. As the
/// server's `transfer::plan`: the grid goes back to the inventory first, then one matching item per cell.
pub(crate) fn dry_run<S: Stack, K: PartialEq>(
    cells: &[(u32, Vec<K>)],
    grid: &[Option<S>],
    inventory: &[Option<S>],
    key: &dyn Fn(&S) -> K,
    max: &dyn Fn(&S) -> u32,
) -> Move<S> {
    let targets: Vec<Target> = cells.iter().enumerate().map(|(i, (cell, _))| Target { cell: *cell, grid: i, ingredient: i }).collect();
    let order: Vec<usize> = (0..inventory.len()).collect();
    let mut grid = grid.to_vec();
    grid.resize(grid.len().max(cells.len()), None);
    plan(&targets, &grid, inventory, &order, &|i, s| cells[i].1.contains(&key(s)), max, false)
}

// ---- The host reads: the recipes in force and the open table, for `jei_sunrise.rs`.

use mod_api::*;

fn ids(host: &dyn Host, json: &Value) -> Option<Vec<String>> {
    let keys = crate::dire::ingredient(host, json)?.item_keys(host).ok()?;
    Some(keys.iter().filter_map(|k| k.id(host).map(str::to_owned)).collect())
}

/// The category id (`panel::EXTREME` or `panel::COMPRESSION`) and card of every extreme and compressor recipe in
/// force, under the server's config: as the built-in plugin's `extreme` and `compression`, one extreme category.
pub(crate) fn cards(host: &dyn Host) -> Vec<(&'static str, CardDef)> {
    let cfg = crate::panel_sync::client_config();
    let mut out = Vec::new();
    for recipe in host.recipes_of_type(crate::dire::RECIPE_TYPE).iter() {
        let Ok(data) = crate::crafting::parse(recipe.json.as_ref()) else { continue };
        let data = data.keep_entries(|tag| crate::config::material_enabled(&cfg, tag) && crate::dire::has_members(host, tag));
        // The recipe's result must be one the game makes (as the built-in's `recipe_result`).
        if host.recipe_result(&data.result.to_string()).ok().flatten().is_none() {
            continue;
        }
        let Some((spec, count)) = result_spec(&data.result) else { continue };
        let Some(card) = crate::panel::extreme_card(&data, spec, |j| ids(host, j)) else { continue };
        out.push((crate::panel::EXTREME, card_def(&recipe.id, &card, count)));
    }
    for recipe in host.recipes_of_type(crate::compressor::RECIPE_TYPE).iter() {
        let Some((ingredient, cost, result)) = crate::compressor::parse(recipe.json.as_ref()) else { continue };
        let cost = u32::try_from(cfg.compressor_cost(cost)).unwrap_or(1).max(1);
        if host.recipe_result(&result.to_string()).ok().flatten().is_none() {
            continue;
        }
        let Some((spec, count)) = result_spec(result) else { continue };
        let Some(card) = crate::panel::compressor_card(ids(host, ingredient).unwrap_or_default(), spec, cost) else { continue };
        out.push((crate::panel::COMPRESSION, card_def(&recipe.id, &card, count)));
    }
    out
}

/// One Fractured Ore per ore it can stand for: (item, components).
pub(crate) fn fractured_entries(host: &dyn Host) -> Vec<(&'static str, String)> {
    crate::panel::fractured_ore_ids(host).iter().map(|ore| (crate::fractured::ITEM, fractured_components(ore))).collect()
}

/// The dry run against the Dire Crafting Table the local player has open; None when no such menu is open or JEI
/// gave no cells.
pub(crate) fn dire_dry_run(host: &dyn ClientHost, cells: &[(u32, Vec<ItemKey>)]) -> Option<Move<ItemStack>> {
    if cells.is_empty() {
        return None;
    }
    let menu = host.local_player()?.container_menu(host)?;
    if menu.kind(host)?.as_deref() != Some(crate::dire::MENU) {
        return None;
    }
    let slot = |i: usize| menu.slot(host, i).flatten();
    let grid: Vec<Option<ItemStack>> = (crate::dire::RESULT + 1..crate::dire::SLOTS).map(slot).collect();
    let inventory: Vec<Option<ItemStack>> = (crate::dire::PLAYER_MAIN..crate::dire::MENU_END).map(slot).collect();
    Some(dry_run(cells, &grid, &inventory, &|s: &ItemStack| s.item(), &|s: &ItemStack| host.max_stack_size(s.item()).unwrap_or(64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::parse;
    use crate::panel::{EXTREME, COMPRESSION, compressor_card, extreme_card, extreme_cell};
    use mod_api::serde_json::json;

    fn rect(at: [f32; 2], size: [f32; 2]) -> [f32; 4] {
        [at[0], at[1], size[0], size[1]]
    }

    fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
        a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
    }

    fn inside(a: [f32; 4], size: [f32; 2]) -> bool {
        a[0] >= 0.0 && a[1] >= 0.0 && a[0] + a[2] <= size[0] && a[1] + a[3] <= size[1]
    }

    /// The frame JEI-Sunrise draws round an item at `at`: one pixel out, 18 square.
    fn frame(at: [f32; 2]) -> [f32; 4] {
        [at[0] - 1.0, at[1] - 1.0, 18.0, 18.0]
    }

    /// Where JEI-Sunrise draws the arrow given at `at`.
    fn arrow(at: [f32; 2]) -> [f32; 4] {
        rect([at[0] + 1.0, at[1]], ARROW)
    }

    fn shaped() -> Card<String> {
        let data = parse(&json!({
            "type": "avaritia:extreme_shaped",
            "pattern": ["A ", " B"],
            "key": {"A": "minecraft:stone", "B": ["minecraft:dirt", "minecraft:sand"]},
            "result": {"id": "avaritia:infinity_pickaxe", "components": {"minecraft:enchantments": {"minecraft:fortune": 10}}}
        }))
        .unwrap();
        let (spec, _) = result_spec(&data.result).unwrap();
        extreme_card(&data, spec, |j| Some(j.as_array().map_or_else(|| vec![j.as_str().unwrap().to_owned()], |a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect()))).unwrap()
    }

    #[test]
    fn the_extreme_card_is_the_built_ins_grid_moved_down_for_the_shapeless_marker() {
        let def = card_def("avaritia:extreme/x", &shaped(), 1);
        assert_eq!(def.size, [162.0, 190.0]);
        assert_eq!(def.inputs.len(), 81);
        assert_eq!(def.inputs[0], ([1.0, 7.0], vec!["minecraft:stone".to_owned()]));
        assert_eq!(def.inputs[1], ([19.0, 7.0], vec![]));
        assert_eq!(def.inputs[10].1, vec!["minecraft:dirt".to_owned(), "minecraft:sand".to_owned()]);
        assert_eq!(def.inputs[80].0, [145.0, 151.0]);
        assert_eq!(def.output.0, [73.0, 173.0]);
        assert!(!def.shapeless && def.centered.is_none());
        // Each cell's frame is the built-in card's, TOP lower.
        for (n, (at, _)) in def.inputs.iter().enumerate() {
            let c = extreme_cell(n % 9, n / 9);
            assert_eq!(frame(*at)[..2], [c[0] as f32, c[1] as f32 + TOP]);
        }
    }

    #[test]
    fn nothing_overlaps_on_the_extreme_card_and_the_marker_clears_the_grid() {
        let def = card_def("x", &shaped(), 1);
        let arrow = arrow(def.arrow);
        let mut frames: Vec<[f32; 4]> = def.inputs.iter().map(|(at, _)| frame(*at)).collect();
        frames.push(frame(def.output.0));
        for f in &frames {
            assert!(inside(*f, def.size), "{f:?}");
            assert!(!overlaps(*f, arrow), "{f:?} under the arrow");
        }
        assert!(inside(arrow, def.size));
        // The arrow ends 4 pixels left of the result's frame, centred on its row.
        assert_eq!(arrow[0] + arrow[2], frame(def.output.0)[0] - 4.0);
        assert!(arrow[1] > frame(def.output.0)[1] && arrow[1] + arrow[3] < frame(def.output.0)[1] + 18.0);
        // The shapeless word and marker: from 4 pixels above the card, 9 high.
        let marker = [0.0, -4.0, def.size[0] + 3.0, 9.0];
        assert!(frames.iter().all(|f| !overlaps(*f, marker)));
    }

    #[test]
    fn shaped_and_shapeless_share_one_category_with_the_marker_on_shapeless_cards() {
        let data = parse(&json!({"type": "avaritia:extreme_shapeless", "ingredients": ["minecraft:stone", "minecraft:dirt"], "result": {"id": "minecraft:stone", "count": 2}})).unwrap();
        let (spec, count) = result_spec(&data.result).unwrap();
        let card = extreme_card(&data, spec, |j| Some(vec![j.as_str().unwrap().to_owned()])).unwrap();
        let def = card_def("avaritia:s", &card, count);
        assert!(def.shapeless);
        assert_eq!(def.output.1, "minecraft:stone");
        assert_eq!(def.output.2, 2);
        assert_eq!(def.inputs[1].1, vec!["minecraft:dirt".to_owned()]);
        assert_eq!(def.arrow, EXTREME_ARROW);
        // Both go to the one Xtreme Crafting category (`cards`); the built-in's second id is not used here.
        assert_eq!(EXTREME, "avaritia:extreme_crafting");
    }

    #[test]
    fn the_compressor_card_keeps_its_cost_under_the_arrow() {
        let card = compressor_card(vec!["minecraft:iron_block".to_owned()], "avaritia:iron_singularity".to_owned(), 7296).unwrap();
        let def = card_def("avaritia:compressor/iron", &card, 1);
        assert_eq!(def.size, [82.0, 36.0]);
        assert_eq!(def.inputs, vec![([1.0, 5.0], vec!["minecraft:iron_block".to_owned()])]);
        assert_eq!(def.output, ([61.0, 5.0], "avaritia:iron_singularity".to_owned(), 1));
        let (at, text) = def.centered.clone().unwrap();
        assert_eq!(text, "x7296");
        let arrow = arrow(def.arrow);
        let (input, output) = (frame(def.inputs[0].0), frame(def.output.0));
        // The arrow centred between the slots, the cost centred under it.
        assert_eq!(arrow[0] - (input[0] + 18.0), output[0] - (arrow[0] + arrow[2]));
        assert_eq!(at[0], arrow[0] + arrow[2] / 2.0);
        let w = 6.0 * text.len() as f32;
        let cost = [at[0] - w / 2.0, at[1], w, 9.0];
        for r in [input, output, arrow, cost] {
            assert!(inside(r, def.size), "{r:?}");
        }
        for (a, b) in [(input, arrow), (output, arrow), (input, cost), (output, cost), (arrow, cost)] {
            assert!(!overlaps(a, b), "{a:?} {b:?}");
        }
        assert!(!def.shapeless);
        assert_eq!(COMPRESSION, "avaritia:compressor");
    }

    #[test]
    fn result_specs_carry_components_and_counts() {
        assert_eq!(result_spec(&json!("minecraft:stone")), Some(("minecraft:stone".to_owned(), 1)));
        assert_eq!(result_spec(&json!({"id": "a:b", "count": 4})), Some(("a:b".to_owned(), 4)));
        assert_eq!(result_spec(&json!({"id": "a:b", "components": {}})), Some(("a:b".to_owned(), 1)));
        assert_eq!(
            result_spec(&json!({"id": "avaritia:infinity_pickaxe", "components": {"minecraft:enchantments": {"minecraft:fortune": 10}}})),
            Some((r#"avaritia:infinity_pickaxe{"minecraft:enchantments":{"minecraft:fortune":10}}"#.to_owned(), 1))
        );
        assert_eq!(result_spec(&json!({"count": 1})), None);
        assert_eq!(shaped().output.1, r#"avaritia:infinity_pickaxe{"minecraft:enchantments":{"minecraft:fortune":10}}"#);
    }

    #[test]
    fn fractured_ore_entries_name_their_ore_as_the_item_stores_it() {
        let json = fractured_components("minecraft:iron_ore");
        assert_eq!(json, r#"{"minecraft:custom_data":{"ore":"minecraft:iron_ore"}}"#);
        // The same value the item's custom_data holds (`make_ore_custom_data`), read back by the subtype reader.
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v[FRACTURED_SUBTYPE][crate::fractured::ORE_KEY], "minecraft:iron_ore");
        let stored = crate::fractured::make_ore_custom_data("minecraft:iron_ore");
        assert_eq!(crate::fractured::extract_ore_id(&stored).as_deref(), Some("minecraft:iron_ore"));
    }

    /// The files `tools/make_content.py` writes name the categories the cards go to, and the built-in's information
    /// pages; the cards come from Rust, so the files carry no slots.
    #[test]
    fn the_jei_files_match_the_rust() {
        let extreme: Value = serde_json::from_str(include_str!("../assets/avaritia/jei/categories/extreme_crafting.json")).unwrap();
        let compressor: Value = serde_json::from_str(include_str!("../assets/avaritia/jei/categories/compressor.json")).unwrap();
        assert_eq!(extreme["id"], EXTREME);
        assert_eq!(extreme["catalysts"], json!([crate::dire::BLOCK]));
        assert_eq!(compressor["id"], COMPRESSION);
        assert_eq!(compressor["catalysts"], json!([crate::compressor::BLOCK]));
        for v in [&extreme, &compressor] {
            assert!(v.get("slots").is_none() && v.get("recipe_type").is_none());
        }
        let info = [
            include_str!("../assets/avaritia/jei/info/neutron_collector.json"),
            include_str!("../assets/avaritia/jei/info/matter_cluster.json"),
            include_str!("../assets/avaritia/jei/info/endest_pearl.json"),
            include_str!("../assets/avaritia/jei/info/cluster_opener.json"),
        ];
        for (file, id) in info.iter().zip(crate::panel::INFO) {
            let v: Value = serde_json::from_str(file).unwrap();
            assert_eq!(v, json!({"items": [id], "text": [crate::panel::info_key(id)]}));
        }
    }

    /// A test stack: item, count.
    #[derive(Clone, Debug, PartialEq)]
    struct T(u8, u32);

    impl Stack for T {
        fn count(&self) -> u32 {
            self.1
        }
        fn with_count(&self, n: u32) -> Self {
            T(self.0, n)
        }
        fn same_item(&self, o: &Self) -> bool {
            self.0 == o.0
        }
        fn stacks_with(&self, o: &Self) -> bool {
            self.0 == o.0
        }
        fn damage(&self) -> u32 {
            0
        }
    }

    fn run(cells: &[(u32, Vec<u8>)], grid: &[Option<T>], inv: &[Option<T>]) -> Move<T> {
        dry_run(cells, grid, inv, &|s: &T| s.0, &|_| 64)
    }

    #[test]
    fn the_dry_run_names_the_cells_nothing_fills() {
        let grid = vec![None; 81];
        // Cells 0 and 3 take item 1 (or 2), cell 4 takes item 3: one 1 in the inventory, no 3.
        let cells = vec![(0, vec![1, 2]), (3, vec![1, 2]), (4, vec![3])];
        assert_eq!(run(&cells, &grid, &[Some(T(1, 1))]), Move::Missing(vec![3, 4]));
        // An alternative fills the second cell; the grid's own stack counts as the player's.
        let mut g = grid.clone();
        g[40] = Some(T(3, 1));
        assert!(matches!(run(&cells, &g, &[Some(T(1, 1)), Some(T(2, 5)), None]), Move::Moves { .. }));
        // Nothing fits back into a full inventory: no room.
        assert_eq!(run(&cells, &g, &[Some(T(9, 64))]), Move::NoRoom);
        // No cells, nothing missing.
        assert!(matches!(run(&[], &grid, &[]), Move::Moves { .. }));
    }
}
