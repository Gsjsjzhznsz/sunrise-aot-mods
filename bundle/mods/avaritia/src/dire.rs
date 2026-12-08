//! `BlockDireCrafting`, `TileEntityDireCrafting`, `ContainerExtremeCrafting` and `InventoryDireCrafting`: the Dire
//! (Extreme) Crafting Table, on the server.
//!
//! - Its slots are the block entity's own (`block_container`), as in Java: slot 0 the result, 1 to 81 the 9x9 grid
//!   (row-major). They are saved with the block; hoppers reach none of them (`getAccessibleSlotsFromSide` is empty).
//! - The menu (`avaritia:dire_crafting`) shows them, then the player's 27 main slots (82 to 108) and hotbar (109 to
//!   117), as `ContainerExtremeCrafting` adds them. `menu_slot_changed` sets the result from the grid
//!   (`onCraftMatrixChanged`, the repair rule included); `menu_slot_take` uses one of each grid stack per craft taken
//!   and hands out their containers (`SlotCrafting.onPickupFromSlot`); `menu_quick_move` is `transferStackInSlot`.
//! - Breaking it drops the grid but not the result (`breakBlock` drops slots 1 to 81).

use crate::crafting::{self, CELLS, RecipeData, Shape};
use mod_api::serde_json::Value;
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) const BLOCK: &str = "avaritia:dire_crafting";
pub(crate) const MENU: &str = "avaritia:dire_crafting";
/// The recipe type of the `avaritia:extreme_shaped` / `avaritia:extreme_shapeless` serializers.
pub(crate) const RECIPE_TYPE: &str = "avaritia:extreme_crafting";
pub(crate) const RESULT: usize = 0;
pub(crate) const SLOTS: usize = 1 + CELLS;
/// The menu's player slots: the main inventory's 27 (Inventory slots 9 to 35), then the hotbar's 9 (0 to 8).
pub(crate) const PLAYER_MAIN: usize = SLOTS;
pub(crate) const HOTBAR: usize = PLAYER_MAIN + 27;
pub(crate) const MENU_END: usize = HOTBAR + 9;
/// The player's main inventory, by `Inventory` numbers (0 to 8 the hotbar).
const INVENTORY: usize = 36;

/// `TileEntityDireCrafting`'s inventory: 82 slots, none reachable from a side.
pub(crate) fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
        ..Default::default()
    }
}

// ---- The recipes, resolved against the game once per load of the recipe table.

struct Compiled {
    shape: Shape,
    ingredients: Vec<Option<Ingredient>>,
    result: ItemStack,
}

struct Table {
    /// The recipe list these were compiled from (compared by content: see [`same_recipes`]).
    source: Arc<[Recipe]>,
    recipes: Vec<Compiled>,
}

thread_local! {
    /// The server thread's compiled recipes.
    static TABLE: RefCell<Option<Table>> = const { RefCell::new(None) };
}

pub(crate) fn ingredient(host: &dyn Host, json: &Value) -> Option<Ingredient> {
    host.recipe_ingredient(&json.to_string()).ok().flatten()
}

pub(crate) fn has_members(host: &dyn Host, tag: &str) -> bool {
    ingredient(host, &Value::String(format!("#{tag}")))
        .and_then(|i| i.item_keys(host).ok())
        .is_some_and(|k| !k.is_empty())
}

fn compile(host: &dyn Host, recipe: &Recipe) -> Option<Compiled> {
    let cfg = crate::config::current();
    let data: RecipeData = crafting::parse(recipe.json.as_ref())
        .ok()?
        .keep_entries(|tag| crate::config::material_enabled(cfg, tag) && has_members(host, tag));
    let result = host.recipe_result(&data.result.to_string()).ok().flatten()?;
    let ingredients = data.ingredients.iter().map(|j| ingredient(host, j)).collect();
    Some(Compiled { shape: data.shape, ingredients, result })
}

/// Whether two listings hold the same recipes. `recipes_of_type` hands out a new `Arc` on every call, so the
/// pointer alone would recompile the table (and re-resolve every ingredient) on each slot change.
fn same_recipes(a: &Arc<[Recipe]>, b: &Arc<[Recipe]>) -> bool {
    Arc::ptr_eq(a, b)
        || (a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.id == b.id && (Arc::ptr_eq(&a.json, &b.json) || a.json == b.json)))
}

/// `ExtremeCraftingManager.findMatchingRecipe` for the grid's stacks: the repair rule, then the recipes.
pub(crate) fn find(host: &dyn Host, grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    if grid.iter().all(Option::is_none) {
        return None;
    }
    if let Some((stack, damage)) = crafting::repair(grid, |s| host.max_damage(s.item()).unwrap_or(0)) {
        // `new ItemStack(item, 1, damage)`: the item alone, its components left behind.
        let mut repaired = ItemStack::of(stack.item());
        if damage > 0 {
            repaired.set_damage(damage);
        }
        return Some(repaired);
    }
    let source = host.recipes_of_type(RECIPE_TYPE);
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        if t.as_ref().is_none_or(|t| !same_recipes(&t.source, &source)) {
            let recipes = source.iter().filter_map(|r| compile(host, r)).collect();
            *t = Some(Table { source: source.clone(), recipes });
        }
        let table = t.as_ref()?;
        let hit = crafting::find(&table.recipes, grid, |r| &r.shape, |r, i, s| {
            r.ingredients.get(i).and_then(Option::as_ref).is_some_and(|ing| ing.test(host, s))
        })?;
        Some(hit.result.clone())
    })
}

// ---- The menu.

/// `onCraftMatrixChanged`: the result follows the grid.
pub(crate) fn slots_changed(host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
    if event.menu != MENU {
        return;
    }
    let grid: Vec<Option<ItemStack>> = (1..SLOTS).map(|i| event.context.slot(MenuContainer::Main, i)).collect();
    let result = find(&*host, &grid);
    if event.context.slot(MenuContainer::Main, RESULT) != result {
        event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, RESULT, result));
    }
}

// ---- Taking the result and shift-clicking.

/// The Inventory slot of player menu slot `slot` (82 and on).
pub(crate) fn inventory_slot(slot: usize) -> usize {
    if slot < HOTBAR { slot - PLAYER_MAIN + 9 } else { slot - HOTBAR }
}

/// `transferStackInSlot` (ContainerExtremeCrafting.java:90-130): where a shift-click on menu slot `slot` sends its
/// stack, as Inventory slots in `mergeItemStack`'s order, or `None` for a slot the Java menu does not have.
/// - the result (0): slots 82 to 117, backwards (`mergeItemStack(itemstack1, 82, 118, true)`): the hotbar from its
///   right end, then the main inventory from its bottom right;
/// - the main inventory (82 to 108): the hotbar (109 to 117);
/// - the hotbar (109 to 117): the main inventory (82 to 108);
/// - the grid (1 to 81): slots 82 to 117, forwards.
pub(crate) fn quick_move_order(slot: usize) -> Option<Vec<usize>> {
    let (range, backwards) = match slot {
        RESULT => (PLAYER_MAIN..MENU_END, true),
        s if s < PLAYER_MAIN => (PLAYER_MAIN..MENU_END, false),
        s if s < HOTBAR => (HOTBAR..MENU_END, false),
        s if s < MENU_END => (PLAYER_MAIN..HOTBAR, false),
        _ => return None,
    };
    let order: Vec<usize> = range.map(inventory_slot).collect();
    Some(if backwards { order.into_iter().rev().collect() } else { order })
}

fn max_stack(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64)
}

/// The grid, cells 0 to 80 (block entity slots 1 to 81).
fn read_grid(scope: &mut BlockEntityScope<'_>) -> Option<Vec<Option<ItemStack>>> {
    scope.with_view(|entity| (1..SLOTS as u32).map(|slot| entity.item_slot(slot).and_then(|s| s.to_owned())).collect())
}

fn write_grid(scope: &mut BlockEntityScope<'_>, before: &[Option<ItemStack>], after: &[Option<ItemStack>]) -> Result<(), ()> {
    scope
        .with_view(|mut entity| {
            for (cell, (old, new)) in before.iter().zip(after).enumerate() {
                if old != new {
                    entity.set_item_slot(cell as u32 + 1, new.clone()).map_err(|_| ())?;
                }
            }
            Ok(())
        })
        .unwrap_or(Err(()))
}

/// The player's main inventory, and which of its slots hold a stack the API cannot carry (left alone).
pub(crate) fn read_inventory(host: &dyn Host, player: PlayerRef) -> Option<(Vec<Option<ItemStack>>, Vec<bool>)> {
    player.with_inventory(host, |view| {
        (0..INVENTORY as u32)
            .map(|slot| match view.get(slot) {
                None => (None, false),
                Some(stack) => match stack.project() {
                    Some(stack) => (Some(stack), false),
                    None => (None, true),
                },
            })
            .unzip()
    })
}

pub(crate) fn write_inventory(host: &mut dyn ServerHost, player: PlayerRef, before: &[Option<ItemStack>], after: &[Option<ItemStack>]) -> Result<(), ()> {
    for (slot, (old, new)) in before.iter().zip(after).enumerate() {
        if old != new {
            player.set_inventory_slot(host, slot as u32, new.clone()).map_err(|_| ())?;
        }
    }
    Ok(())
}

/// `dropPlayerItemWithRandomChoice(container, false)`.
fn drop_all(host: &mut dyn ServerHost, player: PlayerRef, drops: Vec<ItemStack>) {
    for stack in drops {
        let _ = player.drop_stack(host, stack, false);
    }
}

thread_local! {
    /// The player whose shift-click on the result already used the grid: the `menu_slot_take` that follows it
    /// must not use it again.
    static CRAFTED_BY_QUICK_MOVE: Cell<Option<u128>> = const { Cell::new(None) };
}

/// AchievementTrigger.java moves the catalyst achievement on a completed craft.
pub(crate) fn award_catalyst(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    let item = Identifier::parse("avaritia:infinity_catalyst").expect("valid catalyst identifier");
    if host.item_key(&item) == Some(stack.item()) {
        let advancement = Identifier::parse("avaritia:catalyst").expect("valid advancement identifier");
        let _ = player.award_advancement(host, &advancement, Some("has"));
    }
}

/// `SlotCrafting.onPickupFromSlot` (with `InventoryDireCrafting.decrStackSize`): each craft taken uses one of every
/// grid stack, and their containers go to the player (see [`crafting::use_grid`]).
pub(crate) fn result_taken(event: &mut MenuSlotTakeEvent<'_>) {
    if event.menu != MENU || event.slot != RESULT {
        return;
    }
    if CRAFTED_BY_QUICK_MOVE.take() == Some(event.player) {
        return;
    }
    let uuid = event.player;
    let taken = event.taken;
    let _ = event.subject.transaction(|scope, _| -> Result<(), ()> {
        let before = read_grid(scope).ok_or(())?;
        let host = scope.host();
        let player = host.player(uuid).ok_or(())?;
        let (inventory, blocked) = read_inventory(&*host, player).ok_or(())?;
        let order: Vec<usize> = (0..INVENTORY).filter(|&s| !blocked[s]).collect();
        let (mut grid, mut after) = (before.clone(), inventory.clone());
        let drops = {
            let h: &dyn Host = &*host;
            crafting::use_grid(&mut grid, &mut after, &order, &|s| h.item_crafting_remainder(s), &|s| max_stack(h, s))
        };
        write_inventory(host, player, &inventory, &after)?;
        drop_all(host, player, drops);
        write_grid(scope, &before, &grid)?;
        award_catalyst(scope.host(), player, taken);
        Ok(())
    });
}

/// `ContainerExtremeCrafting.transferStackInSlot`, as `slotClick` repeats it. Every destination is the player's
/// inventory; a shift-click on the result crafts again and again while the result is the same item and fits
/// ([`crafting::craft_all`]).
pub(crate) fn quick_move(event: &mut MenuQuickMoveEvent<'_>) -> Flow {
    CRAFTED_BY_QUICK_MOVE.set(None);
    if event.container_slots != SLOTS {
        return Flow::Continue;
    }
    let (Some(stack), Some(order)) = (event.stack.clone(), quick_move_order(event.slot)) else { return Flow::Continue };
    let Some(player) = event.subject.host().players().acting_player() else { return Flow::Continue };
    let slot = event.slot;
    let moved = event.subject.transaction(|scope, _| -> Result<Option<Option<ItemStack>>, ()> {
        let grid_before = if slot == RESULT { read_grid(scope).ok_or(())? } else { Vec::new() };
        let host = scope.host();
        let (inventory, blocked) = read_inventory(&*host, player).ok_or(())?;
        let order: Vec<usize> = order.into_iter().filter(|&s| !blocked[s]).collect();
        let mut after = inventory.clone();
        if slot != RESULT {
            let left = crafting::merge(&mut after, &order, &stack, stack.count(), max_stack(&*host, &stack));
            if left == stack.count() {
                return Ok(None);
            }
            write_inventory(host, player, &inventory, &after)?;
            return Ok(Some((left > 0).then(|| crafting::Stack::with_count(&stack, left))));
        }
        let add_order: Vec<usize> = (0..INVENTORY).filter(|&s| !blocked[s]).collect();
        let mut grid = grid_before.clone();
        let done = {
            let h: &dyn Host = &*host;
            crafting::craft_all(
                &stack,
                &mut grid,
                &mut after,
                &order,
                &add_order,
                &|g| find(h, g),
                &|s| h.item_crafting_remainder(s),
                &|s| max_stack(h, s),
            )
        };
        if done.crafts == 0 {
            return Ok(None);
        }
        write_inventory(host, player, &inventory, &after)?;
        drop_all(host, player, done.drops);
        write_grid(scope, &grid_before, &grid)?;
        award_catalyst(scope.host(), player, &stack);
        // The result slot empties; the grid's change sets the next result (`menu_slot_changed`).
        Ok(Some(None))
    });
    // Otherwise nothing fitted (Java's `return null`), or a write was refused and rolled back: the slot keeps its
    // stack.
    if let Ok(Some(left)) = moved {
        *event.stack = left;
        if slot == RESULT {
            CRAFTED_BY_QUICK_MOVE.set(Some(player.uuid()));
        }
    }
    Flow::Cancel
}

// ---- A recipe viewer's "+" (JEI's recipe transfer; the plan is `transfer.rs`).

/// What a transfer did or would do, and the recipe's cells nothing fills.
fn transfer_into(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    entity: BlockEntityRef,
    recipe: &str,
    max: bool,
    dry_run: bool,
) -> (RecipeTransferResult, Vec<u32>) {
    let source = host.recipes_of_type(RECIPE_TYPE);
    let Some(compiled) = source.iter().find(|r| r.id == recipe).and_then(|r| compile(&*host, r)) else {
        return (RecipeTransferResult::NotIntoMenu, Vec::new());
    };
    let grid: Vec<Option<ItemStack>> = (1..SLOTS as u32).map(|s| entity.item_slot(&*host, s).ok().flatten()).collect();
    let Some((inventory, blocked)) = read_inventory(&*host, player) else { return (RecipeTransferResult::NotIntoMenu, Vec::new()) };
    let order: Vec<usize> = (0..INVENTORY).filter(|&s| !blocked[s]).collect();
    let targets = crate::transfer::targets(&compiled.shape);
    let plan = {
        let h: &dyn Host = &*host;
        let test = |i: usize, s: &ItemStack| compiled.ingredients.get(i).and_then(Option::as_ref).is_some_and(|ing| ing.test(h, s));
        crate::transfer::plan(&targets, &grid, &inventory, &order, &test, &|s| max_stack(h, s), max)
    };
    let (new_grid, new_inventory) = match plan {
        crate::transfer::Plan::NoRoom => return (RecipeTransferResult::NoRoom, Vec::new()),
        crate::transfer::Plan::Missing(cells) => return (RecipeTransferResult::Missing, cells),
        crate::transfer::Plan::Moves { grid, inventory } => (grid, inventory),
    };
    if dry_run {
        return (RecipeTransferResult::Moves, Vec::new());
    }
    let result = find(&*host, &new_grid);
    let written = host.transaction(|host, tx| -> Result<(), ()> {
        write_inventory(host, player, &inventory, &new_inventory)?;
        for (cell, (old, new)) in grid.iter().zip(&new_grid).enumerate() {
            if old != new {
                entity.set_item_slot(host, tx, cell as u32 + 1, new.clone()).map_err(|_| ())?;
            }
        }
        entity.set_item_slot(host, tx, RESULT as u32, result.clone()).map_err(|_| ())?;
        Ok(())
    });
    if written.is_err() {
        return (RecipeTransferResult::NotIntoMenu, Vec::new());
    }
    let _ = entity.set_changed(host);
    (RecipeTransferResult::Moves, Vec::new())
}

/// `menu_transfer`: the game's own route for a viewer's "+" (`transfer_recipe_id` / `transfer_recipe_check`), with
/// the table's menu open: the recipe `event.recipe` (an `avaritia:extreme_crafting` recipe's id) from the player's
/// main inventory into the grid, the grid's stacks back to the inventory first. A dry run only answers, naming the
/// cells nothing fills. The result slot follows the new grid.
pub(crate) fn transfer(host: &mut dyn ServerHost, event: &mut MenuTransferEvent<'_>) -> Option<RecipeTransferResult> {
    if event.menu != MENU {
        return None;
    }
    let (Some(player), Some(pos)) = (host.player(event.player), event.pos) else { return Some(RecipeTransferResult::NotIntoMenu) };
    let Some(entity) = player.entity().level(&*host).and_then(|level| host.block_entity(level, pos)) else {
        return Some(RecipeTransferResult::NotIntoMenu);
    };
    let (answer, missing) = transfer_into(host, player, entity, event.recipe, event.max, event.dry_run);
    if event.dry_run {
        event.missing_cells.extend(missing);
    }
    Some(answer)
}

thread_local! {
    /// The table each player last opened (server thread): the built-in JEI's recipe screen replaces the table's
    /// screen, so its "+" comes back on Avaritia's own payload ([`transfer_request`]) and names no table.
    static LAST_OPENED: RefCell<HashMap<u128, ([i32; 3], BlockEntityRef)>> = RefCell::new(HashMap::new());
}

/// `Container.canInteractWith` / 26.3's `stillValid`: within 8 blocks of the block's centre.
pub(crate) fn in_reach(eye: [f64; 3], pos: [i32; 3]) -> bool {
    let d: f64 = (0..3).map(|i| (eye[i] - (f64::from(pos[i]) + 0.5)).powi(2)).sum();
    d <= 64.0
}

/// Avaritia's `avaritia:dire_transfer` payload, the "+" on an Xtreme card: into the table the player last opened,
/// while it is still there and in reach; its menu then opens again, as the recipe screen closes, so the player is back
/// at the table with the recipe laid out. A transfer that cannot be made still reopens the menu and moves nothing.
pub(crate) fn transfer_request(host: &mut dyn ServerHost, player: PlayerRef, recipe: &str, max: bool) {
    let Some((pos, entity)) = LAST_OPENED.with(|o| o.borrow().get(&player.uuid()).copied()) else { return };
    let Some(eye) = player.entity().eye_position(&*host) else { return };
    let Some(level) = player.entity().level(&*host) else { return };
    if !in_reach(eye, pos) || host.block_entity(level, pos) != Some(entity) || entity.item_slot(&*host, 0).is_err() {
        return;
    }
    let _ = transfer_into(host, player, entity, recipe, max, false);
    let _ = player.open_menu(host, entity);
}

/// The typed payload: the recipe's id and Shift.
#[derive(Clone, Debug, PartialEq, Wire)]
pub(crate) struct TransferRequest {
    pub recipe: String,
    pub max: bool,
}

pub(crate) const TRANSFER_CHANNEL: &str = "avaritia:dire_transfer";

static TRANSFER_TOKEN: std::sync::OnceLock<ToServer<TransferRequest>> = std::sync::OnceLock::new();

pub(crate) fn register_transfer(registrar: &mut dyn Registrar) {
    let token = registrar.payload_handlers().registrar("1").play_to_server_typed::<TransferRequest>(
        PayloadId(TRANSFER_CHANNEL.into()),
        |msg, ctx| {
            let player = ctx.player().map_err(|e| format!("{e:?}"))?;
            let host = ctx.server_host().map_err(|e| format!("{e:?}"))?;
            transfer_request(host, player, &msg.recipe, msg.max);
            Ok(())
        },
    );
    let _ = TRANSFER_TOKEN.set(token);
}

/// The client half: ask the server for a transfer into the table last opened. False when the payload isn't
/// registered or the send was refused.
#[cfg(avaritia_builtin_jei)] // the built-in JEI's "+" only (`panel.rs`); the server half above stays registered
pub(crate) fn send_transfer(host: &mut dyn ClientHost, recipe: &str, max: bool) -> bool {
    TRANSFER_TOKEN.get().is_some_and(|t| t.send(host, &TransferRequest { recipe: recipe.to_owned(), max }).is_ok())
}

/// `onBlockActivated`: the table's menu opens.
pub(crate) fn open(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let player = host.player(click.player)?;
    let entity = host.block_entity(level, click.pos)?;
    if player.open_menu(host, entity) == Ok(true) {
        LAST_OPENED.with(|o| o.borrow_mut().insert(click.player, (click.pos, entity)));
    }
    Some(InteractionResult::SuccessServer)
}

/// `breakBlock`: the grid scatters (slots 1 to 81, in Java's 10-30 pieces), the result does not.
pub(crate) fn before_removal(level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
    let stacks: Vec<_> = (1..SLOTS as u32).map(|slot| event.entity.copy_item_slot(slot)).collect();
    crate::scatter::scatter(level, event.effects, event.pos, stacks);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reach_is_eight_blocks_from_the_blocks_centre() {
        assert!(in_reach([0.5, 1.6, 2.5], [0, 0, 0]));
        assert!(in_reach([8.5, 0.5, 0.5], [0, 0, 0]));
        assert!(!in_reach([8.6, 0.5, 0.5], [0, 0, 0]));
        assert!(!in_reach([0.5, 100.0, 0.5], [0, 0, 0]));
    }

    #[test]
    fn the_transfer_payload_round_trips() {
        use mod_api::wire::{Reader, Writer};
        let mut w = Writer::new();
        w.put(&TransferRequest { recipe: "avaritia:extreme/neutron_collector".into(), max: true });
        let bytes = w.into_bytes();
        let back: TransferRequest = Reader::decode(&bytes).unwrap();
        assert_eq!(back, TransferRequest { recipe: "avaritia:extreme/neutron_collector".into(), max: true });
    }

    #[test]
    fn the_menu_has_java_s_slot_ranges() {
        assert_eq!((PLAYER_MAIN, HOTBAR, MENU_END), (82, 109, 118));
        assert_eq!(inventory_slot(82), 9);
        assert_eq!(inventory_slot(108), 35);
        assert_eq!(inventory_slot(109), 0);
        assert_eq!(inventory_slot(117), 8);
    }

    #[test]
    fn shift_click_destinations_follow_transfer_stack_in_slot() {
        // The result: 117 down to 82, so the hotbar right to left, then the main inventory from its end.
        let result = quick_move_order(RESULT).unwrap();
        let want: Vec<usize> = (0..9).rev().chain((9..36).rev()).collect();
        assert_eq!(result, want);
        // A grid cell: 82 up to 117, so the main inventory, then the hotbar.
        let grid: Vec<usize> = (9..36).chain(0..9).collect();
        for cell in [1, 41, 81] {
            assert_eq!(quick_move_order(cell).unwrap(), grid);
        }
        // Main inventory -> hotbar, hotbar -> main inventory.
        assert_eq!(quick_move_order(82).unwrap(), (0..9).collect::<Vec<_>>());
        assert_eq!(quick_move_order(108).unwrap(), (0..9).collect::<Vec<_>>());
        assert_eq!(quick_move_order(109).unwrap(), (9..36).collect::<Vec<_>>());
        assert_eq!(quick_move_order(117).unwrap(), (9..36).collect::<Vec<_>>());
        // Past the Java menu.
        assert_eq!(quick_move_order(118), None);
    }
}
