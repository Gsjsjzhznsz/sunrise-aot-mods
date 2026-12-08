//! Avaritia's integration with the JEI built into this Sunrise build (`.sunrise/sdk/api/builtin/jei`, mod id `jei`,
//! 26.3.0), as a native JEI addon has it. A required dependency in `sunrise-mod.toml`, so JEI loads with Avaritia.
//!
//! Release builds do not link it: the sunrise-mods registry scanner refuses a path dependency on `builtin/jei`. The
//! plugin below, and the helpers only it uses, compile only with `cfg(avaritia_builtin_jei)` (Cargo.toml says how to
//! turn it on). The card layout above the plugin is shared with JEI-Sunrise's cards (`jei_cards.rs`) and is built
//! for tests and for that route.
//!
//! - Categories. Xtreme Crafting (`avaritia:extreme_crafting`) and Xtreme Shapeless (`avaritia:extreme_shapeless`),
//!   from `compat/nei`'s two handlers: a 9x9 grid, an arrow and the result, from JEI's vanilla crafting card
//!   (`vanilla.rs`: a slot for every cell, on an 18-pixel pitch from the card's corner, then the arrow and the
//!   result), with the arrow and the result under the grid rather than beside it so the card stays 162 wide and
//!   clear of the ingredient list (see [`EXTREME_SIZE`]). Neutronium
//!   Compressor (`avaritia:compressor`), from `CompressionHandler`: the input, an arrow filling over 48 ticks (NEI's
//!   `drawProgressBar`), the singularity, and the cost under the arrow, laid out as JEI's cooking categories are.
//!   JEI draws the cards, the slot backgrounds, the items, the hover and the tooltips; `draw` adds only the arrows and
//!   the cost text, in card space no slot covers.
//! - The Dire Crafting Table and the compressor are the categories' workstations; their screens' arrows open them.
//! - The recipes are the ones in force (`recipes_of_type`: load conditions held, so a config-gated recipe shows only
//!   when it loaded; the server sends its own, see `datapack_sync` in `lib.rs`), with the server's costs and material
//!   switches (`panel_sync`). A catalyst's optional entries are kept as the table keeps them
//!   (`RecipeData::keep_entries`), and a recipe with an ingredient nothing fills (an empty tag) is left out, as NEI
//!   left it out. A tag ingredient's slot cycles through all its members.
//! - "+" on an extreme card over an open Dire Crafting Table moves the recipe from the inventory into the grid
//!   (`transfer.rs`): on Avaritia's `avaritia:dire_transfer` payload, because the built-in recipe screen replaces the
//!   table's screen and the game's `transfer_recipe_id` then refuses; the table's `menu_transfer` part answers the
//!   game's route too, for the check and for a JEI that keeps the container screen. The compressor's input has no "+": the
//!   machine takes its thousands of blocks over time through its slot, not as one placement.
//! - Fractured Ore is one ingredient-list entry per ore (a subtype interpreter on its `custom_data` `ore`, and one
//!   extra stack per `#c:ores` item); lookups still treat them as one item (see [`fractured_subtype_in`]). The other
//!   items (the singularities, the Matter Cluster, the Infinity Catalyst) carry their identity in their ids, and a
//!   cluster's contents are its load, not a kind.
//! - Short information pages (JEI's `jei:information`) for the Neutron Collector, the Matter Cluster, the Endest
//!   Pearl's Gaping Void and the Matter Cluster Decompressor.
//!
//! The positions and the card building are worked out without the game below, for `cargo test`.

// The arrows, click areas, transfer cell mapping, frames and subtype context below serve only the built-in JEI's
// plugin, and compile only with it (`cfg(avaritia_builtin_jei)`), their tests too.

use crate::crafting::{RecipeData, SIDE};
use crate::transfer::{Target, targets};
use mod_api::serde_json::Value;

/// JEI category ids. NEI's handlers had none; these are the recipe types' own where there is one.
pub(crate) const EXTREME: &str = "avaritia:extreme_crafting";
#[cfg(avaritia_builtin_jei)]
pub(crate) const EXTREME_SHAPELESS: &str = "avaritia:extreme_shapeless";
pub(crate) const COMPRESSION: &str = "avaritia:compressor";

/// A JEI slot is the 18-pixel frame at its (x, y); the item sits one pixel inside.
pub(crate) const SLOT: i32 = 18;
/// The arrow `draw` paints: 24 by 16, as the furnace's and NEI's.
#[cfg(avaritia_builtin_jei)]
pub(crate) const ARROW_SIZE: [i32; 2] = [24, 16];

// ---- Xtreme Crafting: vanilla's crafting card for a 9x9 grid.

/// The grid's side in pixels.
const GRID: i32 = SIDE as i32 * SLOT;
/// Vanilla's card is the grid, the arrow and the result in one row (116 by 54 for the 3x3: 41 from the grid to the
/// result, 3 of margin). Here that row would make the card 224 wide, and the built-in JEI lays its ingredient list out
/// as if every card were 140 wide (`gui.rs` `compute_layouts`), so on the usual GUI sizes (427 to 534 wide) a card
/// wider than 180 runs under the list and the result is hidden. So the row turns: the grid fills the card's width and
/// the arrow and the result sit under it, centred, four pixels down (vanilla's gap from grid to arrow, less the
/// arrow's own margin). JEI's "+" keeps the bottom-right corner (see the tests).
pub(crate) const EXTREME_SIZE: [i32; 2] = [GRID, GRID + 4 + SLOT];
pub(crate) const EXTREME_RESULT: [i32; 2] = [(GRID - SLOT) / 2, GRID + 4];
/// The arrow, left of the result and pointing at it, on its row.
#[cfg(avaritia_builtin_jei)]
pub(crate) const EXTREME_ARROW: [i32; 2] = [EXTREME_RESULT[0] - 4 - ARROW_SIZE[0], GRID + 5];

/// The slot frame of grid cell (col, row).
pub(crate) const fn extreme_cell(col: usize, row: usize) -> [i32; 2] {
    [col as i32 * SLOT, row as i32 * SLOT]
}

/// The slot frame's edge colours, painted over a cell's background: the top and left edges dark, the bottom and right
/// edges light, so a cell reads as a recessed 18-pixel square and the 81 of the grid as separate slots.
#[cfg(avaritia_builtin_jei)]
pub(crate) const FRAME_DARK: u32 = 0xB0101014;
#[cfg(avaritia_builtin_jei)]
pub(crate) const FRAME_LIGHT: u32 = 0x40FFFFFF;

/// The four edges of the 18 by 18 slot frame at `at` as (x, y, width, height, colour): top and left, then bottom and
/// right, the corners belonging to the dark edges.
#[cfg(avaritia_builtin_jei)]
pub(crate) const fn frame_edges(at: [i32; 2]) -> [([i32; 4], u32); 4] {
    let [x, y] = at;
    [
        ([x, y, SLOT, 1], FRAME_DARK),
        ([x, y + 1, 1, SLOT - 1], FRAME_DARK),
        ([x + 1, y + SLOT - 1, SLOT - 1, 1], FRAME_LIGHT),
        ([x + SLOT - 1, y + 1, 1, SLOT - 2], FRAME_LIGHT),
    ]
}

/// The frames the category's `draw` paints: all 81 grid cells, row-major, whether or not they hold an ingredient.
/// The cell under the mouse (`mouse`, card pixels) is left out, for JEI's hover highlight to show whole. These are
/// painted pixels only: the cells' JEI slots are what take hover, tooltips, R/U and "+".
#[cfg(avaritia_builtin_jei)]
pub(crate) fn grid_frames(mouse: [f32; 2]) -> Vec<([i32; 4], u32)> {
    (0..SIDE * SIDE)
        .map(|n| extreme_cell(n % SIDE, n / SIDE))
        .filter(|at| {
            let (x, y) = (at[0] as f32, at[1] as f32);
            !(mouse[0] >= x && mouse[0] < x + SLOT as f32 && mouse[1] >= y && mouse[1] < y + SLOT as f32)
        })
        .flat_map(frame_edges)
        .collect()
}

/// The frame of a transfer target's grid cell.
fn target_frame(t: &Target) -> [i32; 2] {
    extreme_cell(t.grid % SIDE, t.grid / SIDE)
}

// ---- Neutronium Compressor: a cooking card.

/// Input, arrow and output in one row, the cost under the arrow.
pub(crate) const COMPRESSOR_SIZE: [i32; 2] = [82, 36];
pub(crate) const COMPRESSOR_INPUT: [i32; 2] = [0, 4];
pub(crate) const COMPRESSOR_OUTPUT: [i32; 2] = [60, 4];
#[cfg(avaritia_builtin_jei)]
pub(crate) const COMPRESSOR_ARROW: [i32; 2] = [(SLOT + 60 - ARROW_SIZE[0]) / 2, 5];
/// The cost's text baseline row: under both slots.
pub(crate) const COMPRESSOR_COST_Y: i32 = 4 + SLOT + 4;
/// `drawProgressBar(..., 48, 0)`: the arrow fills left to right over 48 ticks.
#[cfg(avaritia_builtin_jei)]
pub(crate) const COMPRESSOR_ARROW_TICKS: i64 = 48;

/// The arrow's width `ticks` into the cycle: `(int) (w * ((cycleticks % ticks) / (float) ticks))`.
#[cfg(avaritia_builtin_jei)]
pub(crate) fn compressor_arrow_width(ticks: i64) -> i32 {
    let w = i64::from(ARROW_SIZE[0]);
    (w * ticks.rem_euclid(COMPRESSOR_ARROW_TICKS) / COMPRESSOR_ARROW_TICKS) as i32
}

/// The arrow as runs of pixels, column by column: (x, y, height). A 4-pixel shaft over x 0 to 14, then a head
/// narrowing from the full 16 pixels to 2, as the furnace arrow's outline.
#[cfg(avaritia_builtin_jei)]
pub(crate) fn arrow_columns() -> Vec<(i32, i32, i32)> {
    let mut out: Vec<(i32, i32, i32)> = (0..15).map(|x| (x, 6, 4)).collect();
    out.extend((0..8).map(|i| (15 + i, i, ARROW_SIZE[1] - 2 * i)));
    out
}

// ---- The screens' areas that open the categories.

/// NEI offsets a handler's transfer rects by the GUI's recipe offset, (5, 11) unless a mod registers another (Avaritia
/// registers none): card (x, y) is GUI (x + 5, y + 11).
#[cfg(avaritia_builtin_jei)]
pub(crate) const GUI_OFFSET: [i32; 2] = [5, 11];
/// `new Rectangle(166, 74, 24, 18)` in both extreme handlers, on `GUIExtremeCrafting`.
#[cfg(avaritia_builtin_jei)]
pub(crate) const DIRE_CLICK: [i32; 4] = [166 + GUI_OFFSET[0], 74 + GUI_OFFSET[1], 24, 18];
/// `new Rectangle(74, 23, 24, 18)` in `CompressionHandler`, on `GUICompressor`.
#[cfg(avaritia_builtin_jei)]
pub(crate) const COMPRESSOR_CLICK: [i32; 4] = [74 + GUI_OFFSET[0], 23 + GUI_OFFSET[1], 24, 18];

// ---- What a card holds, built without the game.

/// One recipe card: each input slot's frame and the stacks it cycles through, the transfer check's cell id of each
/// input slot (same order), the result, and the compressor's cost.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Card<S> {
    pub shapeless: bool,
    pub inputs: Vec<([i32; 2], Vec<S>)>,
    pub cells: Vec<u32>,
    pub output: ([i32; 2], S),
    pub cost: Option<u32>,
}

impl<S> Card<S> {
    /// An extreme card: JEI gets a slot for every grid cell, as its vanilla crafting card has one for each of its 9.
    pub(crate) fn full_grid(&self) -> bool {
        self.cost.is_none()
    }

    /// The JEI input slots in `set_card`'s order: (frame, index into `inputs` of what the slot holds). An extreme
    /// card has all 81 cells, row-major, empty ones holding nothing; the compressor's its one input.
    pub(crate) fn slot_list(&self) -> Vec<([i32; 2], Option<usize>)> {
        if !self.full_grid() {
            return self.inputs.iter().enumerate().map(|(k, (at, _))| (*at, Some(k))).collect();
        }
        (0..SIDE * SIDE)
            .map(|n| {
                let at = extreme_cell(n % SIDE, n / SIDE);
                (at, self.inputs.iter().position(|(a, _)| *a == at))
            })
            .collect()
    }

    #[cfg(avaritia_builtin_jei)]
    /// JEI's slot indices for the transfer check's missing cells (input slots come first, in [`Card::slot_list`]'s
    /// order). A cell the card has no slot for is dropped.
    pub(crate) fn slots_of_cells(&self, cells: &[u32]) -> Vec<usize> {
        let list = self.slot_list();
        let mut out: Vec<usize> = cells
            .iter()
            .filter_map(|c| self.cells.iter().position(|x| x == c))
            .filter_map(|k| list.iter().position(|(_, held)| *held == Some(k)))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// An extreme recipe's card. `resolve` gives the stacks an ingredient's JSON stands for; a recipe with an ingredient
/// that gives none is left out (`forgeExtremeShapedRecipe` / `forgeExtremeShapelessRecipe` return `null` for an
/// empty ore list).
pub(crate) fn extreme_card<S: Clone>(data: &RecipeData, result: S, resolve: impl Fn(&Value) -> Option<Vec<S>>) -> Option<Card<S>> {
    let mut resolved: Vec<Option<Vec<S>>> = vec![None; data.ingredients.len()];
    let (mut inputs, mut cells) = (Vec::new(), Vec::new());
    for t in targets(&data.shape) {
        let i = t.ingredient;
        if resolved[i].is_none() {
            resolved[i] = Some(resolve(&data.ingredients[i]).filter(|s| !s.is_empty())?);
        }
        inputs.push((target_frame(&t), resolved[i].clone()?));
        cells.push(t.cell);
    }
    Some(Card {
        shapeless: matches!(data.shape, crate::crafting::Shape::Shapeless(_)),
        inputs,
        cells,
        output: (EXTREME_RESULT, result),
        cost: None,
    })
}

/// A compressor recipe's card: the input's stacks, the singularity and the cost (`getPrice`, after the config's
/// modifier and multiplier). None when the ingredient gives no stacks (`safeOre`).
pub(crate) fn compressor_card<S>(inputs: Vec<S>, result: S, cost: u32) -> Option<Card<S>> {
    if inputs.is_empty() {
        return None;
    }
    Some(Card {
        shapeless: false,
        inputs: vec![(COMPRESSOR_INPUT, inputs)],
        cells: vec![0],
        output: (COMPRESSOR_OUTPUT, result),
        cost: Some(cost),
    })
}

/// The cost under the compressor's arrow: `x7296`.
pub(crate) fn cost_text(cost: u32) -> String {
    format!("x{cost}")
}

/// The Fractured Ore subtype: the ore its `custom_data` names, or none for the bare item.
#[cfg(avaritia_builtin_jei)]
pub(crate) fn fractured_subtype(custom_data: Option<&mod_api::Compound>) -> Option<String> {
    crate::fractured::extract_ore_id(custom_data?)
}

/// The subtype as JEI asks for it: in the ingredient list and bookmarks (`UidContext::Ingredient`) each ore is its own
/// entry; in recipe lookups (`UidContext::Recipe`) every Fractured Ore is one, because the smelting recipes' input is
/// the `avaritia:fractured_ore` ingredient kind, which JEI sees as the bare item, and R/U on Fractured Iron Ore must
/// still find them.
#[cfg(avaritia_builtin_jei)]
pub(crate) fn fractured_subtype_in(ingredient_list: bool, custom_data: Option<&mod_api::Compound>) -> Option<String> {
    if ingredient_list { fractured_subtype(custom_data) } else { None }
}

/// The information pages: item and translation key (`jei.avaritia.info.<path>`).
pub(crate) const INFO: [&str; 4] = [
    "avaritia:neutron_collector",
    "avaritia:matter_cluster",
    "avaritia:endest_pearl",
    "avaritia:cluster_opener",
];

pub(crate) fn info_key(item: &str) -> String {
    format!("jei.avaritia.info.{}", item.split_once(':').map_or(item, |(_, p)| p))
}

/// The ores a Fractured Ore can stand for, one ingredient-list entry each: the `#c:ores` items, sorted, less
/// `oreberry` ones (`brushUpUncomfortablyAgainstTheOreDictionary`). Both JEIs list these (`jei_cards.rs`).
pub(crate) fn fractured_ore_ids(host: &dyn mod_api::Host) -> Vec<String> {
    let ores = crate::dire::ingredient(host, &Value::String("#c:ores".into())).and_then(|i| i.item_keys(host).ok());
    let mut ids: Vec<String> = ores
        .unwrap_or_default()
        .iter()
        .filter_map(|k| k.id(host).map(str::to_owned))
        .filter(|id| crate::fractured::is_fracturable_ore_id(id))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

// ---- The built-in JEI's plugin (Sunrise Dev 814d486 and older). A build that links JEI-Sunrise as `jei` has no
// `jei::JeiPlugin`; `jei_cards.rs` and `jei_sunrise.rs` are that one's.

#[cfg(avaritia_builtin_jei)]
mod jei_plugin {
    use super::*;
    use crate::gear::CustomData;
    use jei::vanilla::SimpleRecipeData;
    use jei::{
        CatalystRegistration, CategoryRegistration, ExtraIngredientRegistration, FocusGroup, GuiHandlerRegistration,
        JeiPlugin, RecipeCategory, RecipeLayoutBuilder, RecipeRegistration, RecipeSlot, RecipeTransferError,
        RecipeTransferHandler, RecipeTypeId, Rect2i, RegisteredRecipe, SubtypeInterpreter, SubtypeRegistration,
        TransferRegistration, TypedIngredient, UidContext, recipe_types,
    };
    use mod_api::*;
    use std::sync::Arc;

    /// What the plugin needs from the game, resolved when JEI asks for plugins.
    pub(crate) struct Plugin {
        pub dire: Option<ItemKey>,
        pub compressor: Option<ItemKey>,
        /// One Fractured Ore per `#c:ores` item it can stand for.
        pub fractured: Vec<ItemStack>,
    }

    fn key(host: &dyn Host, id: &str) -> Option<ItemKey> {
        host.item_key(&Identifier::parse(id).ok()?)
    }

    fn fractured_stacks(host: &dyn Host) -> Vec<ItemStack> {
        let Some(fractured) = key(host, crate::fractured::ITEM) else { return Vec::new() };
        fractured_ore_ids(host)
            .iter()
            .map(|id| {
                let mut stack = ItemStack::of(fractured);
                let _ = stack.set(&CustomData, crate::fractured::make_ore_custom_data(id));
                stack
            })
            .collect()
    }

    pub(crate) fn plugin(host: &dyn Host) -> Plugin {
        Plugin { dire: key(host, crate::dire::BLOCK), compressor: key(host, crate::compressor::BLOCK), fractured: fractured_stacks(host) }
    }

    fn stacks(host: &dyn Host, json: &Value) -> Option<Vec<ItemStack>> {
        let keys = crate::dire::ingredient(host, json)?.item_keys(host).ok()?;
        Some(keys.iter().map(|&k| ItemStack::of(k)).collect())
    }

    /// `ExtremeCraftingManager.getRecipeList()` as cards, by category.
    fn extreme(host: &dyn Host, cfg: &crate::config::Config) -> (Vec<RegisteredRecipe>, Vec<RegisteredRecipe>) {
        let (mut shaped, mut shapeless) = (Vec::new(), Vec::new());
        for recipe in host.recipes_of_type(crate::dire::RECIPE_TYPE).iter() {
            let Ok(data) = crate::crafting::parse(recipe.json.as_ref()) else { continue };
            let data = data.keep_entries(|tag| crate::config::material_enabled(cfg, tag) && crate::dire::has_members(host, tag));
            let Some(result) = host.recipe_result(&data.result.to_string()).ok().flatten() else { continue };
            let Some(card) = extreme_card(&data, result, |j| stacks(host, j)) else { continue };
            let list = if card.shapeless { &mut shapeless } else { &mut shaped };
            list.push(RegisteredRecipe::new(Some(recipe.id.clone()), card));
        }
        (shaped, shapeless)
    }

    /// `CompressorManager.getRecipes()` as cards, with the cost the compressor asks (`getPrice`).
    fn compression(host: &dyn Host, cfg: &crate::config::Config) -> Vec<RegisteredRecipe> {
        let mut out = Vec::new();
        for recipe in host.recipes_of_type(crate::compressor::RECIPE_TYPE).iter() {
            let Some((ingredient, cost, result)) = crate::compressor::parse(recipe.json.as_ref()) else { continue };
            let cost = u32::try_from(cfg.compressor_cost(cost)).unwrap_or(1).max(1);
            let Some(result) = host.recipe_result(&result.to_string()).ok().flatten() else { continue };
            let Some(card) = compressor_card(stacks(host, ingredient).unwrap_or_default(), result, cost) else { continue };
            out.push(RegisteredRecipe::new(Some(recipe.id.clone()), card));
        }
        out
    }

    /// JEI's information pages. The built-in information category draws its note's plain text, so the note is
    /// translated here, once per rebuild.
    fn info(host: &dyn ClientHost) -> Vec<RegisteredRecipe> {
        INFO.iter()
            .filter_map(|&id| {
                let item = key(host, id)?;
                let note = host.text_string(&Text::translate(info_key(id), vec![]));
                let page = format!("avaritia:info/{}", id.split_once(':').map_or(id, |(_, p)| p));
                Some(RegisteredRecipe::new(
                    Some(page.clone()),
                    SimpleRecipeData {
                        id: Some(page),
                        inputs: vec![vec![ItemStack::of(item)]],
                        outputs: Vec::new(),
                        shapeless: false,
                        width: 1,
                        height: 1,
                        experience: None,
                        cooking_time: None,
                        note: Some(Text::literal(note)),
                    },
                ))
            })
            .collect()
    }

    impl JeiPlugin for Plugin {
        fn plugin_uid(&self) -> String {
            "avaritia:jei".to_owned()
        }

        fn register_item_subtypes(&self, reg: &mut SubtypeRegistration<'_>) {
            reg.register_item_subtype(crate::fractured::ITEM, Arc::new(FracturedSubtypes));
        }

        fn register_extra_ingredients(&self, reg: &mut ExtraIngredientRegistration) {
            reg.add_extra_item_stacks(self.fractured.iter().cloned());
        }

        fn register_categories(&self, reg: &mut CategoryRegistration) {
            reg.add_category(Arc::new(Extreme { id: EXTREME, title: "crafting.extreme" }));
            reg.add_category(Arc::new(Extreme { id: EXTREME_SHAPELESS, title: "crafting.extreme.shapeless" }));
            reg.add_category(Arc::new(Compression));
        }

        fn register_recipes(&self, host: &dyn ClientHost, reg: &mut RecipeRegistration) {
            let cfg = crate::panel_sync::client_config();
            let (shaped, shapeless) = extreme(host, &cfg);
            reg.add_registered_recipes(RecipeTypeId::new(EXTREME), shaped);
            reg.add_registered_recipes(RecipeTypeId::new(EXTREME_SHAPELESS), shapeless);
            reg.add_registered_recipes(RecipeTypeId::new(COMPRESSION), compression(host, &cfg));
            reg.add_registered_recipes(recipe_types::id(recipe_types::INFORMATION), info(host));
        }

        fn register_recipe_catalysts(&self, reg: &mut CatalystRegistration) {
            if let Some(dire) = self.dire {
                reg.add_item_catalyst(RecipeTypeId::new(EXTREME), ItemStack::of(dire));
                reg.add_item_catalyst(RecipeTypeId::new(EXTREME_SHAPELESS), ItemStack::of(dire));
            }
            if let Some(compressor) = self.compressor {
                reg.add_item_catalyst(RecipeTypeId::new(COMPRESSION), ItemStack::of(compressor));
            }
        }

        fn register_recipe_transfer_handlers(&self, reg: &mut TransferRegistration) {
            reg.add_transfer_handler(Arc::new(DireTransfer { id: EXTREME }));
            reg.add_transfer_handler(Arc::new(DireTransfer { id: EXTREME_SHAPELESS }));
        }

        fn register_gui_handlers(&self, reg: &mut GuiHandlerRegistration) {
            let rect = |r: [i32; 4]| Rect2i::new(r[0], r[1], r[2], r[3]);
            reg.add_recipe_click_area(
                crate::dire::MENU,
                rect(DIRE_CLICK),
                vec![RecipeTypeId::new(EXTREME), RecipeTypeId::new(EXTREME_SHAPELESS)],
            );
            reg.add_recipe_click_area(crate::compressor::MENU, rect(COMPRESSOR_CLICK), vec![RecipeTypeId::new(COMPRESSION)]);
        }
    }

    /// Fractured Ores differ by the ore their `custom_data` names, in the ingredient list and in lookups.
    struct FracturedSubtypes;

    impl SubtypeInterpreter for FracturedSubtypes {
        fn subtype_uid(&self, ingredient: &TypedIngredient, context: UidContext) -> Option<String> {
            fractured_subtype_in(context == UidContext::Ingredient, ingredient.as_item()?.get(&CustomData).as_ref())
        }
    }

    /// "+" over an open Dire Crafting Table. The check is the game's route (`transfer_recipe_check`, which the server
    /// hands to the table's `menu_transfer` part); the move goes on Avaritia's payload (see `transfer`).
    struct DireTransfer {
        id: &'static str,
    }

    impl RecipeTransferHandler for DireTransfer {
        fn menu_type(&self) -> Option<&str> {
            Some(crate::dire::MENU)
        }

        fn recipe_type(&self) -> RecipeTypeId {
            RecipeTypeId::new(self.id)
        }

        fn check_transfer(&self, host: &mut dyn ClientHost, recipe: &RegisteredRecipe, _slots: &[RecipeSlot]) -> Result<(), RecipeTransferError> {
            let Some(id) = recipe.id.as_deref() else { return Err(RecipeTransferError::Internal) };
            let Some(check) = host.transfer_recipe_check(id) else { return Err(RecipeTransferError::Internal) };
            match check.result {
                RecipeTransferResult::Moves => Ok(()),
                RecipeTransferResult::Missing => Err(RecipeTransferError::MissingSlots {
                    message: Box::new(Text::translate("jei.tooltip.error.recipe.transfer.missing", vec![])),
                    missing_slot_indices: recipe
                        .downcast_ref::<Card<ItemStack>>()
                        .map(|card| card.slots_of_cells(&check.missing_cells))
                        .unwrap_or_default(),
                }),
                RecipeTransferResult::NoRoom => Err(RecipeTransferError::UserFacing(Box::new(Text::translate(
                    "jei.tooltip.error.recipe.transfer.inventory.full",
                    vec![],
                )))),
                _ => Err(RecipeTransferError::Internal),
            }
        }

        /// The built-in JEI's recipe screen replaces the table's screen, and `transfer_recipe_id` refuses with no
        /// container screen open (the built-in's own vanilla "+" fails the same way at this pin), so the transfer goes
        /// on Avaritia's payload to the table the player last opened, which reopens its menu.
        fn transfer(&self, host: &mut dyn ClientHost, recipe: &RegisteredRecipe, _slots: &[RecipeSlot], max: bool) -> Result<(), RecipeTransferError> {
            let Some(id) = recipe.id.as_deref() else { return Err(RecipeTransferError::Internal) };
            if crate::dire::send_transfer(host, id, max) { Ok(()) } else { Err(RecipeTransferError::Internal) }
        }
    }

    fn set_card(builder: &mut RecipeLayoutBuilder, recipe: &RegisteredRecipe) {
        let Some(card) = recipe.downcast_ref::<Card<ItemStack>>() else { return };
        if card.shapeless {
            builder.set_shapeless();
        }
        for ([x, y], held) in card.slot_list() {
            let slot = builder.add_input_slot(x, y);
            if let Some(k) = held {
                slot.add_item_stacks(card.inputs[k].1.iter().cloned());
            }
        }
        let [x, y] = card.output.0;
        builder.add_output_slot(x, y).add_item_stack(card.output.1.clone());
    }

    /// Arrow colours on JEI's dark card: the outline JEI's muted text uses, and the fill.
    const ARROW_BACK: u32 = 0xFF55555E;
    const ARROW_FILL: u32 = 0xFFD0D0D8;
    const COST_TEXT: u32 = 0xFFAAAAAA;

    /// The arrow at `at` (card pixels), its first `fill` pixels in `color`.
    fn draw_arrow(draw: &mut dyn DrawContext, origin: [f32; 2], at: [i32; 2], fill: i32, color: u32) {
        for (x, y, h) in arrow_columns() {
            if x < fill {
                draw.fill([origin[0] + (at[0] + x) as f32, origin[1] + (at[1] + y) as f32, 1.0, h as f32], color);
            }
        }
    }

    struct Extreme {
        id: &'static str,
        title: &'static str,
    }

    impl RecipeCategory for Extreme {
        fn recipe_type(&self) -> RecipeTypeId {
            RecipeTypeId::new(self.id)
        }
        fn title(&self) -> Text {
            Text::translate(self.title, vec![])
        }
        fn width(&self) -> i32 {
            EXTREME_SIZE[0]
        }
        fn height(&self) -> i32 {
            EXTREME_SIZE[1]
        }
        fn set_recipe(&self, builder: &mut RecipeLayoutBuilder, recipe: &RegisteredRecipe, _focuses: &FocusGroup) {
            set_card(builder, recipe);
        }
        fn draw(&self, _recipe: &RegisteredRecipe, _slots: &[RecipeSlot], draw: &mut dyn DrawContext, origin: [f32; 2], mouse: [f32; 2], _gui_ticks: i32) {
            // The built-in JEI fills a slot flat, so cells side by side run together; frame all 81, the empty ones too.
            for ([x, y, w, h], color) in grid_frames(mouse) {
                draw.fill([origin[0] + x as f32, origin[1] + y as f32, w as f32, h as f32], color);
            }
            draw_arrow(draw, origin, EXTREME_ARROW, ARROW_SIZE[0], ARROW_BACK);
        }
    }

    struct Compression;

    impl RecipeCategory for Compression {
        fn recipe_type(&self) -> RecipeTypeId {
            RecipeTypeId::new(COMPRESSION)
        }
        fn title(&self) -> Text {
            Text::translate("crafting.extreme_compression", vec![])
        }
        fn width(&self) -> i32 {
            COMPRESSOR_SIZE[0]
        }
        fn height(&self) -> i32 {
            COMPRESSOR_SIZE[1]
        }
        fn set_recipe(&self, builder: &mut RecipeLayoutBuilder, recipe: &RegisteredRecipe, _focuses: &FocusGroup) {
            set_card(builder, recipe);
        }
        fn draw(&self, recipe: &RegisteredRecipe, _slots: &[RecipeSlot], draw: &mut dyn DrawContext, origin: [f32; 2], _mouse: [f32; 2], gui_ticks: i32) {
            draw_arrow(draw, origin, COMPRESSOR_ARROW, ARROW_SIZE[0], ARROW_BACK);
            draw_arrow(draw, origin, COMPRESSOR_ARROW, compressor_arrow_width(i64::from(gui_ticks)), ARROW_FILL);
            if let Some(cost) = recipe.downcast_ref::<Card<ItemStack>>().and_then(|c| c.cost) {
                let text = cost_text(cost);
                // Centred under the arrow; the font is 6 pixels a digit, counting the gap.
                let x = COMPRESSOR_ARROW[0] + ARROW_SIZE[0] / 2 - text.len() as i32 * 3;
                draw.text(&text, [origin[0] + x as f32, origin[1] + COMPRESSOR_COST_Y as f32], COST_TEXT, false);
            }
        }
    }
}

#[cfg(avaritia_builtin_jei)]
pub(crate) use jei_plugin::plugin;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::{Shape, parse};
    use mod_api::serde_json::json;

    #[cfg(avaritia_builtin_jei)]
    /// JEI's "+" button: 13 by 13, two pixels in from the card's bottom-right corner (`gui.rs`, the recipe cards).
    fn transfer_button(card: [i32; 2]) -> [i32; 4] {
        [card[0] - 15, card[1] - 15, 13, 13]
    }

    #[cfg(avaritia_builtin_jei)]
    fn rect(at: [i32; 2], size: [i32; 2]) -> [i32; 4] {
        [at[0], at[1], size[0], size[1]]
    }

    #[cfg(avaritia_builtin_jei)]
    fn overlaps(a: [i32; 4], b: [i32; 4]) -> bool {
        a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
    }

    #[cfg(avaritia_builtin_jei)]
    fn inside(a: [i32; 4], size: [i32; 2]) -> bool {
        a[0] >= 0 && a[1] >= 0 && a[0] + a[2] <= size[0] && a[1] + a[3] <= size[1]
    }

    #[test]
    fn the_extreme_card_is_the_grid_with_the_arrow_and_result_under_it() {
        assert_eq!(EXTREME_SIZE, [162, 184]);
        assert_eq!(EXTREME_RESULT, [72, 166]);
        assert_eq!(extreme_cell(0, 0), [0, 0]);
        assert_eq!(extreme_cell(8, 8), [144, 144]);
        #[cfg(avaritia_builtin_jei)]
        assert_eq!(EXTREME_ARROW, [44, 167]);
    }

    #[test]
    fn the_extreme_card_clears_the_ingredient_list() {
        // The built-in JEI puts its ingredient list 2 pixels right of a 176-wide recipe panel centred on the screen
        // (it lays out for a 140 x 64 card); our card is centred the same way. At every common GUI width the card
        // ends left of the list.
        for screen_w in [427, 480, 534, 640, 960] {
            let list_left = (screen_w + 176) / 2 + 2;
            let card_right = (screen_w - EXTREME_SIZE[0]) / 2 + EXTREME_SIZE[0];
            assert!(card_right < list_left, "{screen_w}: card to {card_right}, list from {list_left}");
        }
        // The compressor's too.
        assert!((480 + COMPRESSOR_SIZE[0]) / 2 < (480 + 176) / 2);
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn nothing_drawn_or_slotted_overlaps_on_the_extreme_card() {
        let result = rect(EXTREME_RESULT, [SLOT, SLOT]);
        let arrow = rect(EXTREME_ARROW, ARROW_SIZE);
        let plus = transfer_button(EXTREME_SIZE);
        let mut slots: Vec<[i32; 4]> = (0..81).map(|n| rect(extreme_cell(n % 9, n / 9), [SLOT, SLOT])).collect();
        slots.push(result);
        for s in &slots {
            assert!(inside(*s, EXTREME_SIZE), "{s:?}");
            assert!(!overlaps(*s, arrow), "{s:?} under the arrow");
            assert!(!overlaps(*s, plus), "{s:?} under the + button");
        }
        assert!(inside(arrow, EXTREME_SIZE) && inside(plus, EXTREME_SIZE));
        assert!(!overlaps(arrow, plus));
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn nothing_drawn_or_slotted_overlaps_on_the_compressor_card() {
        let input = rect(COMPRESSOR_INPUT, [SLOT, SLOT]);
        let output = rect(COMPRESSOR_OUTPUT, [SLOT, SLOT]);
        let arrow = rect(COMPRESSOR_ARROW, ARROW_SIZE);
        // The widest cost (a 6-digit count, "x" included) under the arrow, 8 pixels high.
        let w = cost_text(999_999).len() as i32 * 6;
        let cost = [COMPRESSOR_ARROW[0] + ARROW_SIZE[0] / 2 - w / 2, COMPRESSOR_COST_Y, w, 8];
        for r in [input, output, arrow, cost] {
            assert!(inside(r, COMPRESSOR_SIZE), "{r:?}");
        }
        for (a, b) in [(input, arrow), (output, arrow), (input, cost), (output, cost), (arrow, cost), (input, output)] {
            assert!(!overlaps(a, b), "{a:?} {b:?}");
        }
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn the_arrow_is_24_by_16() {
        let cols = arrow_columns();
        assert_eq!(cols.len(), 23);
        assert!(cols.iter().all(|&(x, y, h)| x < ARROW_SIZE[0] && y >= 0 && y + h <= ARROW_SIZE[1] && h > 0));
        assert_eq!(cols[15], (15, 0, 16));
    }

    #[test]
    fn a_shaped_pattern_starts_at_the_top_left_and_skips_empty_cells() {
        let data = parse(&json!({
            "type": "avaritia:extreme_shaped",
            "pattern": ["A ", " B"],
            "key": {"A": "minecraft:stone", "B": "minecraft:dirt"},
            "result": {"id": "minecraft:stone"}
        }))
        .unwrap();
        let card = extreme_card(&data, String::new(), |j| Some(vec![j.as_str().unwrap().to_owned()])).unwrap();
        let at: Vec<_> = card.inputs.iter().map(|(a, s)| (*a, s[0].as_str())).collect();
        assert_eq!(at, vec![(extreme_cell(0, 0), "minecraft:stone"), (extreme_cell(1, 1), "minecraft:dirt")]);
        // The transfer check's ids: the pattern's col + row * width.
        assert_eq!(card.cells, vec![0, 3]);
    }

    #[test]
    fn shapeless_entries_fill_rows_of_nine() {
        let shape = Shape::Shapeless((0..12).collect());
        let frames: Vec<_> = targets(&shape).iter().map(target_frame).collect();
        assert_eq!(frames[8], extreme_cell(8, 0));
        assert_eq!(frames[9], extreme_cell(0, 1));
        assert_eq!(frames[11], extreme_cell(2, 1));
    }

    #[test]
    fn an_extreme_card_has_a_slot_for_every_grid_cell() {
        let data = parse(&json!({
            "type": "avaritia:extreme_shaped",
            "pattern": ["A ", " B"],
            "key": {"A": "minecraft:stone", "B": "minecraft:dirt"},
            "result": {"id": "minecraft:stone"}
        }))
        .unwrap();
        let card = extreme_card(&data, String::new(), |j| Some(vec![j.as_str().unwrap().to_owned()])).unwrap();
        let list = card.slot_list();
        assert_eq!(list.len(), 81);
        assert_eq!(list[0], (extreme_cell(0, 0), Some(0)));
        assert_eq!(list[1], (extreme_cell(1, 0), None));
        assert_eq!(list[10], (extreme_cell(1, 1), Some(1)));
        assert_eq!(list[80], (extreme_cell(8, 8), None));
        // The compressor's card has its one input.
        let card = compressor_card(vec![1], 2, 3).unwrap();
        assert_eq!(card.slot_list(), vec![(COMPRESSOR_INPUT, Some(0))]);
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn every_one_of_the_81_cells_is_framed_whether_or_not_it_holds_an_ingredient() {
        let edges = grid_frames([-1.0, -1.0]);
        assert_eq!(edges.len(), 81 * 4);
        for n in 0..81usize {
            let at = extreme_cell(n % 9, n / 9);
            assert_eq!(edges[n * 4..n * 4 + 4], frame_edges(at), "cell {n}");
        }
        // Each frame is the 18 x 18 square at its cell: edges inside it, the top edge and the bottom one 17 apart.
        for at in [extreme_cell(0, 0), extreme_cell(8, 8), extreme_cell(3, 5)] {
            let e = frame_edges(at);
            for ([x, y, w, h], _) in e {
                assert!(x >= at[0] && y >= at[1] && x + w <= at[0] + SLOT && y + h <= at[1] + SLOT);
            }
            assert_eq!(e[0].0, [at[0], at[1], 18, 1]);
            assert_eq!(e[2].0[1] - e[0].0[1], 17);
            assert_eq!(e[3].0[0] - e[1].0[0], 17);
        }
        // Painted pixels stay inside the grid, clear of the arrow and the result under it.
        for ([x, y, w, h], _) in &edges {
            assert!(*x >= 0 && *y >= 0 && x + w <= GRID && y + h <= GRID);
        }
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn the_frame_under_the_mouse_is_left_to_jeis_hover() {
        let edges = grid_frames([20.0, 40.0]);
        assert_eq!(edges.len(), 80 * 4);
        let at = extreme_cell(1, 2);
        assert!(frame_edges(at).iter().all(|e| !edges.contains(e)));
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn missing_cells_map_onto_the_cards_slots() {
        // A 2-wide pattern "A.", ".B", "C.": cells 0, 3 and 4 sit in grid cells 0, 10 and 18, JEI's slots 0, 10, 18.
        let data = parse(&json!({
            "type": "avaritia:extreme_shaped",
            "pattern": ["A ", " B", "C "],
            "key": {"A": "minecraft:stone", "B": "minecraft:dirt", "C": "minecraft:sand"},
            "result": {"id": "minecraft:stone"}
        }))
        .unwrap();
        let card = extreme_card(&data, String::new(), |j| Some(vec![j.as_str().unwrap().to_owned()])).unwrap();
        assert_eq!(card.cells, vec![0, 3, 4]);
        assert_eq!(card.slots_of_cells(&[4, 0]), vec![0, 18]);
        assert_eq!(card.slots_of_cells(&[1, 255]), Vec::<usize>::new());
        assert_eq!(card.slots_of_cells(&[3, 3]), vec![10]);
        // Shapeless: entry n is grid cell n.
        let card = extreme_card(
            &parse(&json!({"type": "avaritia:extreme_shapeless", "ingredients": ["minecraft:stone", "minecraft:dirt"], "result": {"id": "minecraft:stone"}})).unwrap(),
            String::new(),
            |j| Some(vec![j.as_str().unwrap().to_owned()]),
        )
        .unwrap();
        assert_eq!(card.slots_of_cells(&[1]), vec![1]);
        // The compressor's one input is slot 0.
        assert_eq!(compressor_card(vec![1], 2, 3).unwrap().slots_of_cells(&[0]), vec![0]);
    }

    #[test]
    fn a_kept_out_catalyst_entry_leaves_no_slot() {
        let data = parse(&json!({
            "type": "avaritia:extreme_shapeless",
            "ingredients": ["minecraft:diamond", {"ingredient": "#c:ingots/tin", "only_if_tag_has_members": "c:ingots/tin"}, "minecraft:emerald"],
            "result": {"id": "avaritia:infinity_catalyst"}
        }))
        .unwrap()
        .keep_entries(|_| false);
        let card = extreme_card(&data, "catalyst".to_owned(), |j| Some(vec![j.as_str().unwrap_or("?").to_owned()])).unwrap();
        assert!(card.shapeless);
        let shown: Vec<_> = card.inputs.iter().map(|(at, s)| (*at, s[0].as_str())).collect();
        assert_eq!(shown, vec![(extreme_cell(0, 0), "minecraft:diamond"), (extreme_cell(1, 0), "minecraft:emerald")]);
        assert_eq!(card.cells, vec![0, 1]);
        assert_eq!(card.output, (EXTREME_RESULT, "catalyst".to_owned()));
    }

    #[test]
    fn an_ingredient_nothing_fills_leaves_the_recipe_out() {
        let data = parse(&json!({
            "type": "avaritia:extreme_shaped",
            "pattern": ["AB"],
            "key": {"A": "minecraft:stone", "B": "#c:ingots/nothing"},
            "result": {"id": "minecraft:stone"}
        }))
        .unwrap();
        let resolve = |j: &Value| match j.as_str() {
            Some(s) if s.starts_with('#') => Some(Vec::new()),
            Some(s) => Some(vec![s.to_owned()]),
            None => None,
        };
        assert_eq!(extreme_card(&data, "r".to_owned(), resolve), None);
        assert_eq!(extreme_card(&data, "r".to_owned(), |_| None::<Vec<String>>), None);
    }

    #[test]
    fn a_tag_ingredient_slot_holds_every_member() {
        let data = parse(&json!({
            "type": "avaritia:extreme_shaped",
            "pattern": ["AA", " A"],
            "key": {"A": ["minecraft:stone", "minecraft:dirt"]},
            "result": {"id": "minecraft:stone"}
        }))
        .unwrap();
        let card = extreme_card(&data, 0, |j| Some((0..j.as_array().map_or(0, Vec::len)).collect())).unwrap();
        assert!(!card.shapeless);
        let at: Vec<_> = card.inputs.iter().map(|(a, s)| (*a, s.len())).collect();
        assert_eq!(at, vec![(extreme_cell(0, 0), 2), (extreme_cell(1, 0), 2), (extreme_cell(1, 1), 2)]);
    }

    #[test]
    fn the_compressor_card_holds_its_cost() {
        assert_eq!(compressor_card(Vec::<u8>::new(), 1, 7296), None);
        let card = compressor_card(vec![7], 9, 7296).unwrap();
        assert_eq!(card.inputs, vec![(COMPRESSOR_INPUT, vec![7])]);
        assert_eq!(card.output, (COMPRESSOR_OUTPUT, 9));
        assert_eq!(card.cost, Some(7296));
        assert_eq!(cost_text(7296), "x7296");
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn the_compressor_arrow_fills_over_48_ticks() {
        assert_eq!(compressor_arrow_width(0), 0);
        assert_eq!(compressor_arrow_width(24), 12);
        assert_eq!(compressor_arrow_width(47), 23);
        assert_eq!(compressor_arrow_width(48), 0);
        assert_eq!(compressor_arrow_width(-1), 23);
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn click_areas_are_nei_transfer_rects_moved_onto_the_screens() {
        assert_eq!(DIRE_CLICK, [171, 85, 24, 18]);
        assert!(DIRE_CLICK[0] < 210 && DIRE_CLICK[1] <= 80 + 16 && DIRE_CLICK[1] + DIRE_CLICK[3] >= 80);
        assert_eq!(COMPRESSOR_CLICK, [79, 34, 24, 18]);
        assert!(COMPRESSOR_CLICK[1] < 26 + 16);
    }

    #[test]
    #[cfg(avaritia_builtin_jei)]
    fn fractured_ore_subtypes_are_the_stored_ore() {
        let iron = crate::fractured::make_ore_custom_data("minecraft:iron_ore");
        let gold = crate::fractured::make_ore_custom_data("minecraft:gold_ore");
        assert_eq!(fractured_subtype(Some(&iron)).as_deref(), Some("minecraft:iron_ore"));
        assert_ne!(fractured_subtype(Some(&iron)), fractured_subtype(Some(&gold)));
        // The bare item, and an empty ore, are the default subtype.
        assert_eq!(fractured_subtype(None), None);
        assert_eq!(fractured_subtype(Some(&crate::fractured::make_ore_custom_data(""))), None);
        assert_eq!(fractured_subtype(Some(&mod_api::Compound::new())), None);
        // Lookups group them all, so the smelting recipes (input: the bare item) are found from any of them.
        assert_eq!(fractured_subtype_in(true, Some(&iron)).as_deref(), Some("minecraft:iron_ore"));
        assert_eq!(fractured_subtype_in(false, Some(&iron)), None);
    }

    #[test]
    fn information_pages_have_their_keys() {
        assert_eq!(info_key("avaritia:neutron_collector"), "jei.avaritia.info.neutron_collector");
        assert_eq!(INFO.len(), 4);
    }
}
