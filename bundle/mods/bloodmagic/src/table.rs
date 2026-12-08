//! The Alchemy Table (milestone 2): BlockAlchemyTable, ItemBlockAlchemyTable, TileAlchemyTable, ContainerAlchemyTable,
//! ScreenAlchemyTable and RecipeAlchemyTable with BloodMagicRecipeRegistrar.getAlchemyTable.
//!
//! - Two blocks: the item places the table and, on the side the player faces, its invisible half (`invisible=true`,
//!   the "slave", which keeps the table's position as Java's `connectedPos`). Either half opens the table's menu.
//!   When one half goes, the other goes too (`update_shape`); only the visible half drops the item (its loot table),
//!   so a table breaks into one item whichever half is broken. In Java, breaking the invisible half could leave the
//!   other standing alone (BlockAlchemyTable.onNeighborChange only hears comparator updates).
//! - Eight slots: six inputs, the orb (6) and the output (7). The tick finds the shapeless recipe the inputs make,
//!   checks the orb's tier and its owner's LP when it starts, counts to the recipe's ticks, then takes the LP, puts the
//!   output in and uses up the inputs (a bucket gives back its bucket, a tool loses a point of durability).
//! - The side settings (TileAlchemyTable.allowedDirections): per slot, the faces hoppers and pipes reach it from,
//!   set on the screen (pick a slot with an empty hand, then the D U N S W E buttons) and kept under Java's keys;
//!   hoppers and pipes go through `TableItems`, which answers for either half as the table.
//! - The screen draws Java's texture: the progress bar, the orb and LP warnings with their tooltips, the picked slot
//!   and its faces. Progress, the warnings and the side settings reach it as the menu's data slots (Java syncs the
//!   tile instead); the picked slot is the client's own, as in Java.
//!
//! Not ported yet: the potion flask recipes (alchemy flasks are a later milestone), the filter-merge recipes, the
//! IAlchemyItems of later milestones (the Water and Lava sigils are kept as Java keeps them), BloodMagicCraftedEvent, Unbreaking on a tool input, and Java's shift-click routing (an orb goes to the orb
//! slot; here the game's default quick move puts it in the first input slot that takes it).

use crate::orbs::{self, Binding};
use crate::util::*;
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const TABLE: &str = "bloodmagic:alchemytable";
pub const MENU: &str = "bloodmagic:alchemytable";
pub const ORB_SLOT: usize = 6;
pub const OUTPUT_SLOT: usize = 7;
pub const SLOTS: usize = 8;
/// The menu's data slots: burn time, ticks required, the orb and LP warnings, then each slot's faces as six bits.
pub const DATA_SLOTS: usize = 4 + SLOTS;

/// Direction.values() order (DOWN, UP, NORTH, SOUTH, WEST, EAST): the 3D data value.
pub fn dir_index(d: Direction) -> usize {
    match d {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

const DIR_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const DIR_STEP: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// Direction.from2DDataValue: south, west, north, east, as 3D data values.
pub fn from_2d(value: i32) -> usize {
    [3, 4, 2, 5][(value & 3) as usize]
}

fn opposite(dir: usize) -> usize {
    dir ^ 1
}

/// TileAlchemyTable's saved fields (serialize / deserialize).
#[derive(Clone, Debug, PartialEq)]
pub struct TableState {
    pub is_slave: bool,
    /// The 3D data value of the direction it was placed facing.
    pub direction: usize,
    pub connected: Pos,
    pub burn_time: i32,
    pub ticks_required: i32,
    pub blocked_slots: [bool; 6],
    /// allowedDirectionsSlot0..5, Orb and Output: by slot, by 3D data value.
    pub allowed: [[bool; 6]; SLOTS],
}

impl Default for TableState {
    fn default() -> Self {
        let input = [false, false, true, true, true, true];
        let mut allowed = [input; SLOTS];
        allowed[ORB_SLOT] = [false, true, false, false, false, false];
        allowed[OUTPUT_SLOT] = [true, false, false, false, false, false];
        Self { is_slave: false, direction: 2, connected: [0; 3], burn_time: 0, ticks_required: 1, blocked_slots: [false; 6], allowed }
    }
}

fn byte_array(nbt: &Compound, key: &str) -> Vec<u8> {
    match nbt.get(&java(key)) {
        Some(Tag::ByteArray(b)) => b.clone(),
        _ => Vec::new(),
    }
}

impl TableState {
    pub fn read(nbt: &Compound) -> Self {
        let mut s = Self {
            is_slave: get_b(nbt, "isSlave"),
            direction: get_i(nbt, "direction").rem_euclid(6) as usize,
            connected: [get_i(nbt, "xCoord"), get_i(nbt, "yCoord"), get_i(nbt, "zCoord")],
            burn_time: get_i(nbt, "burnTime"),
            ticks_required: get_i(nbt, "ticksRequired"),
            ..Self::default()
        };
        for (i, b) in byte_array(nbt, "blockedSlots").into_iter().take(6).enumerate() {
            s.blocked_slots[i] = b != 0;
        }
        for slot in 0..SLOTS {
            for (j, b) in byte_array(nbt, &format!("allowedDirections{slot}")).into_iter().take(6).enumerate() {
                s.allowed[slot][j] = b == 1;
            }
        }
        s
    }

    pub fn write(&self, nbt: &mut Compound) {
        set_b(nbt, "isSlave", self.is_slave);
        set_i(nbt, "direction", self.direction as i32);
        set_i(nbt, "xCoord", self.connected[0]);
        set_i(nbt, "yCoord", self.connected[1]);
        set_i(nbt, "zCoord", self.connected[2]);
        set_i(nbt, "burnTime", self.burn_time);
        set_i(nbt, "ticksRequired", self.ticks_required);
        nbt.insert(java("blockedSlots"), Tag::ByteArray(self.blocked_slots.iter().map(|&b| u8::from(b)).collect()));
        for slot in 0..SLOTS {
            nbt.insert(java(&format!("allowedDirections{slot}")), Tag::ByteArray(self.allowed[slot].iter().map(|&b| u8::from(b)).collect()));
        }
    }

    /// A slot's faces as six bits, by 3D data value (the menu's data slot 4 + slot).
    pub fn faces_bits(&self, slot: usize) -> i32 {
        self.allowed[slot].iter().enumerate().fold(0, |acc, (i, &on)| acc | (i32::from(on) << i))
    }
}

/// RecipeAlchemyTable's numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct TableRecipe<O = ItemStack> {
    pub output: O,
    pub syphon: i32,
    pub ticks: i32,
    pub minimum_tier: i32,
}

/// BloodMagicRecipeRegistrar.getAlchemyTable's match: as many ingredients as inputs, and each input, in order,
/// takes the first ingredient left that tests it.
pub fn matches(ingredients: usize, inputs: usize, test: impl Fn(usize, usize) -> bool) -> bool {
    if inputs == 0 || ingredients != inputs {
        return false;
    }
    let mut left: Vec<usize> = (0..ingredients).collect();
    for input in 0..inputs {
        let Some(at) = left.iter().position(|&ingredient| test(ingredient, input)) else { return false };
        left.remove(at);
    }
    true
}

/// What a tick of the table came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// No recipe it can start: the warnings to show.
    Idle { orb_flag: bool, lp_flag: bool },
    /// A recipe runs (or waits for room in the output slot).
    Working,
    /// The recipe's ticks are done: take its LP and craft.
    Done,
}

/// TileAlchemyTable.tick, for the table recipes: a recipe starts when the orb's tier and its network's LP allow it
/// and goes on while the output has room; the LP is taken at the end (`Done`), where a network short of it stops
/// the craft without crafting.
pub fn step<O>(state: &mut TableState, recipe: Option<&TableRecipe<O>>, tier: i32, lp: i32, can_craft: bool) -> Step {
    if let Some(r) = recipe
        && (state.burn_time > 0 || (tier >= r.minimum_tier && lp >= r.syphon))
    {
        if can_craft {
            state.ticks_required = r.ticks;
            state.burn_time += 1;
            if state.burn_time >= state.ticks_required {
                return Step::Done;
            }
        }
        return Step::Working;
    }
    state.burn_time = 0;
    match recipe {
        Some(r) => {
            let orb_flag = tier < r.minimum_tier;
            Step::Idle { orb_flag, lp_flag: !orb_flag && lp < r.syphon }
        }
        None => Step::Idle { orb_flag: false, lp_flag: false },
    }
}

// ---- The recipes (RecipeAlchemyTable), read once per data load.

struct Recipe {
    inputs: Vec<Ingredient>,
    numbers: TableRecipe,
}

static RECIPES: Mutex<Option<Arc<Vec<Recipe>>>> = Mutex::new(None);

pub fn forget_recipes() {
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn recipes(host: &dyn Host) -> Arc<Vec<Recipe>> {
    let mut guard = RECIPES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let mut list = Vec::new();
    'recipes: for r in host.recipes_of_type("bloodmagic:alchemytable").iter() {
        let Some(serde_json::Value::Array(json)) = r.json.get("input") else { continue };
        let mut inputs = Vec::new();
        for i in json {
            let Ok(Some(ingredient)) = host.recipe_ingredient(&i.to_string()) else { continue 'recipes };
            inputs.push(ingredient);
        }
        // The whole result, components too (the water bottle's potion contents).
        let Some(output) = r.json.get("output").and_then(|o| {
            if o.get("components").is_some() {
                return host.recipe_result(&o.to_string()).ok().flatten();
            }
            let id = o.get("id")?.as_str()?;
            let count = o.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
            ItemStack::new(item_key(host, id)?, count)
        }) else {
            continue;
        };
        let number = |key: &str| r.json.get(key).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let numbers = TableRecipe { output, syphon: number("syphon"), ticks: number("ticks"), minimum_tier: number("upgradeLevel") };
        list.push(Recipe { inputs, numbers });
    }
    let list = Arc::new(list);
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

fn recipe_for(host: &dyn Host, inputs: &[&ItemStack]) -> Option<TableRecipe> {
    recipes(host)
        .iter()
        .find(|r| matches(r.inputs.len(), inputs.len(), |i, j| r.inputs[i].test(host, inputs[j])))
        .map(|r| r.numbers.clone())
}

// ---- The tick.

/// The orb in the orb slot: its tier (getTierOfOrb) and its owner's LP (getContainedLp).
fn orb_of(host: &dyn Host, stack: Option<&ItemStack>) -> Option<(i32, Option<u128>)> {
    let stack = stack?;
    let orb = orbs::orb(&id_of(host, stack.item()))?;
    Some((orb.tier, Binding::of(stack).map(|b| b.owner)))
}

/// canCraft: the output slot is empty, or holds the same item with room for the output.
fn can_craft(host: &dyn Host, current: Option<&ItemStack>, output: &ItemStack) -> bool {
    let Some(current) = current else { return true };
    if !current.is_stackable_with(output) {
        return false;
    }
    let max = host.max_stack_size(current.item()).unwrap_or(64).min(64);
    current.count() + output.count() <= max
}

/// The IAlchemyItems ported: the Water and Lava sigils, which stay as they are (isStackChangedOnUse false).
const KEPT_INPUTS: [&str; 2] = ["bloodmagic:watersigil", "bloodmagic:lavasigil"];

/// consumeInventory: an IAlchemyItem stays; each other input gives back its crafting remainder (a water bucket its
/// bucket), loses a point of durability if it has some (and breaks at its last), or one of it goes.
fn consume_inputs(host: &dyn Host, items: &mut [Option<ItemStack>]) {
    for slot in items.iter_mut().take(6) {
        let Some(stack) = slot.as_mut() else { continue };
        if KEPT_INPUTS.contains(&id_of(host, stack.item()).as_str()) {
            continue;
        }
        if let Some(rest) = host.item_crafting_remainder(stack) {
            *slot = Some(rest);
            continue;
        }
        let max_damage = host.max_damage(stack.item()).unwrap_or(0);
        if max_damage > 0 {
            let damage = stack.damage() + 1;
            if damage >= max_damage {
                *slot = None;
            } else {
                stack.set_damage(damage);
            }
            continue;
        }
        if stack.count() > 1 {
            let _ = stack.set_count(stack.count() - 1);
        } else {
            *slot = None;
        }
    }
}

/// TileAlchemyTable.tick on the server, for the visible half.
pub fn server_tick(host: &mut dyn ServerHost, _level: LevelRef, _pos: Pos, fields: &mut ModBlockEntityFields) {
    cache_states(&*host);
    let mut state = TableState::read(&fields.nbt);
    if state.is_slave {
        return;
    }
    fields.items.resize(SLOTS, None);
    let inputs: Vec<&ItemStack> = fields.items[..6].iter().flatten().collect();
    let recipe = recipe_for(&*host, &inputs);
    let orb = orb_of(&*host, fields.items[ORB_SLOT].as_ref());
    let tier = orb.map_or(0, |o| o.0);
    let owner = orb.and_then(|o| o.1);
    let lp = owner.map_or(0, |owner| crate::network::with_networks(|n| n.get(owner).current_essence));
    let room = recipe.as_ref().is_some_and(|r| can_craft(&*host, fields.items[OUTPUT_SLOT].as_ref(), &r.output));
    let (mut orb_flag, mut lp_flag) = (false, false);
    // A table recipe that can't start lets a flask recipe try (TileAlchemyTable.tick's second branch).
    let table_runs = recipe.as_ref().is_some_and(|r| state.burn_time > 0 || (tier >= r.minimum_tier && lp >= r.syphon));
    if !table_runs
        && let Some(done) = flask_tick(&*host, &mut state, &mut fields.items, tier, lp, owner)
    {
        if done {
            state.burn_time = 0;
        }
        state.write(&mut fields.nbt);
        let mut data = Vec::with_capacity(DATA_SLOTS);
        data.extend([state.burn_time, state.ticks_required, 0, 0]);
        data.extend((0..SLOTS).map(|s| state.faces_bits(s)));
        fields.data = data;
        return;
    }
    match step(&mut state, recipe.as_ref(), tier, lp, room) {
        Step::Idle { orb_flag: o, lp_flag: l } => (orb_flag, lp_flag) = (o, l),
        Step::Working => {}
        Step::Done => {
            let r = recipe.expect("Done comes with a recipe");
            // consumeLp: NetworkHelper.syphonFromContainer with the orb's ticket.
            let paid = r.syphon <= 0
                || owner.is_some_and(|owner| {
                    let stack = fields.items[ORB_SLOT].clone().expect("an orb pays");
                    let ticket = orbs::item_ticket(&*host, stack.item(), owner, r.syphon);
                    crate::network::with_networks(|n| n.get(owner).syphon(ticket)) >= r.syphon
                });
            if paid {
                match fields.items[OUTPUT_SLOT].as_mut() {
                    Some(out) => {
                        let _ = out.set_count(out.count() + r.output.count());
                    }
                    None => fields.items[OUTPUT_SLOT] = Some(r.output.clone()),
                }
                consume_inputs(&*host, &mut fields.items);
            }
            state.burn_time = 0;
        }
    }
    state.write(&mut fields.nbt);
    let mut data = Vec::with_capacity(DATA_SLOTS);
    data.extend([state.burn_time, state.ticks_required, i32::from(orb_flag), i32::from(lp_flag)]);
    data.extend((0..SLOTS).map(|s| state.faces_bits(s)));
    fields.data = data;
}

/// The flask branch: a flask among the inputs and a flask recipe for the rest. None when there's none (the table's
/// idle path runs); Some(true) when it finished (crafted, or stopped short of LP), Some(false) while it works.
fn flask_tick(host: &dyn Host, state: &mut TableState, items: &mut [Option<ItemStack>], tier: i32, lp: i32, owner: Option<u128>) -> Option<bool> {
    let filled: Vec<usize> = (0..6).filter(|&i| items[i].is_some()).collect();
    let flask_at = *filled.iter().find(|&&i| items[i].as_ref().is_some_and(|s| crate::flask::is_flask(&id_of(host, s.item()))))?;
    let flask = items[flask_at].clone()?;
    let others: Vec<&ItemStack> = filled.iter().filter(|&&i| i != flask_at).filter_map(|&i| items[i].as_ref()).collect();
    let craft = crate::flask::craft_for(host, &flask, &others)?;
    if !(state.burn_time > 0 || (tier >= craft.tier && lp >= craft.syphon)) {
        return None;
    }
    if items[OUTPUT_SLOT].is_some() {
        return Some(false);
    }
    state.ticks_required = craft.ticks;
    state.burn_time += 1;
    if state.burn_time < state.ticks_required {
        return Some(false);
    }
    let paid = craft.syphon <= 0
        || owner.is_some_and(|owner| {
            let Some(orb) = items[ORB_SLOT].clone() else { return false };
            let ticket = orbs::item_ticket(host, orb.item(), owner, craft.syphon);
            crate::network::with_networks(|n| n.get(owner).syphon(ticket)) >= craft.syphon
        });
    if paid {
        items[OUTPUT_SLOT] = Some(craft.output);
        // consumeInventory(RecipePotionFlaskBase): the water and lava sigils stay, a remainder is left, else one goes.
        for slot in items.iter_mut().take(6) {
            let Some(stack) = slot.as_mut() else { continue };
            if KEPT_INPUTS.contains(&id_of(host, stack.item()).as_str()) {
                continue;
            }
            if let Some(rest) = host.item_crafting_remainder(stack) {
                *slot = Some(rest);
            } else if stack.count() > 1 {
                let _ = stack.set_count(stack.count() - 1);
            } else {
                *slot = None;
            }
        }
    }
    Some(true)
}

// ---- Placing, using and breaking.

fn state_id(host: &dyn Host, dir: usize, invisible: bool) -> Option<BlockState> {
    host.block_state_id(&format!("{TABLE}[direction={},invisible={invisible}]", DIR_NAMES[dir]))
}

/// The table's eight states (direction and half) and air, looked up once with a full Host: `update_shape` gets
/// only a level, which can't name states.
struct States {
    table: HashMap<BlockState, (usize, bool)>,
    air: BlockState,
}

static STATES: OnceLock<States> = OnceLock::new();

pub fn cache_states(host: &dyn Host) {
    if STATES.get().is_some() {
        return;
    }
    let mut table = HashMap::new();
    for dir in [2, 3, 4, 5] {
        for invisible in [false, true] {
            if let Some(state) = state_id(host, dir, invisible) {
                table.insert(state, (dir, invisible));
            }
        }
    }
    if let (8, Some(air)) = (table.len(), host.block_state_id("minecraft:air")) {
        let _ = STATES.set(States { table, air });
    }
}

/// ItemBlockAlchemyTable.place: the table where the block would go and its invisible half beyond it, on the side
/// the player faces, both turned that way; the item used unless in creative.
pub fn place(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos, face: Pos) -> Option<InteractionResult> {
    cache_states(&*host);
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let states = host.block_states();
    let clicked = level.block_state(&*host, pos)?;
    let at = if states.replaceable(clicked).unwrap_or(false) { pos } else { offset(pos, face) };
    let here = level.block_state(&*host, at)?;
    if !states.replaceable(here).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let yaw = p.entity().rotation(&*host).map_or(0.0, |r| r[0]);
    let dir = from_2d(crate::array::rotation_from_yaw(yaw));
    let slave_pos = offset(at, DIR_STEP[dir]);
    let air = level.block_state(&*host, slave_pos).is_some_and(|s| states.is_air(s).unwrap_or(false));
    if !air {
        return Some(InteractionResult::Fail);
    }
    let (Some(master), Some(slave)) = (state_id(&*host, dir, false), state_id(&*host, dir, true)) else { return None };
    let flags = BlockUpdateFlags::from_bits_retain(3);
    if !matches!(level.set_block(host, slave_pos, slave, flags), Ok(true)) || !matches!(level.set_block(host, at, master, flags), Ok(true)) {
        return Some(InteractionResult::Fail);
    }
    // setInitialTableParameters on both halves.
    for (here, is_slave, other) in [(at, false, slave_pos), (slave_pos, true, at)] {
        if let Some(entity) = host.block_entity(level, here) {
            let state = TableState { is_slave, direction: dir, connected: other, ..TableState::default() };
            let mut tag = Compound::new();
            state.write(&mut tag);
            let _ = entity.merge_data(host, tag);
        }
    }
    // SoundType.STONE's place sound at (volume + 1) / 2 and pitch * 0.8.
    let middle = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
    let _ = level.play_sound(host, "minecraft:block.stone.place", middle, SoundSource::Blocks, 1.0, 0.8, None);
    if !p.has_infinite_materials(&*host).unwrap_or(false)
        && let Some(held) = orbs::held(host, player, hand)
    {
        let place = ItemPlace::PlayerHand { player, hand };
        let resource = ItemResource::of(&held);
        let _ = host.transaction(|host, tx| if place.extract(host, tx, &resource, 1) == Ok(1) { Ok(()) } else { Err(()) });
    }
    Some(InteractionResult::Success)
}

/// BlockAlchemyTable.use on the server: the table's menu, opened on the visible half.
pub fn open(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    let Some(entity) = host.block_entity(level, click.pos) else { return InteractionResult::Fail };
    let state = entity.data(&*host).map(|n| TableState::read(&n)).unwrap_or_default();
    let master = if state.is_slave { host.block_entity(level, state.connected) } else { Some(entity) };
    match master {
        Some(master) => {
            let _ = p.open_menu(host, master);
            InteractionResult::Success
        }
        None => InteractionResult::Fail,
    }
}

/// A half whose other half is gone goes too (BlockAlchemyTable.onNeighborChange): air, with its drops (none for the
/// invisible half).
pub fn update_shape(state: BlockState, direction: Direction, neighbour: BlockState) -> Option<BlockState> {
    let states = STATES.get()?;
    let &(dir, invisible) = states.table.get(&state)?;
    let toward = if invisible { opposite(dir) } else { dir };
    if dir_index(direction) != toward {
        return None;
    }
    if states.table.get(&neighbour) == Some(&(dir, !invisible)) {
        return None;
    }
    Some(states.air)
}

// ---- The menu: side buttons and the slots' rules.

/// AlchemyTableButtonPacket: button `slot * 6 + face` turns that face of that slot on or off.
pub fn menu_button(id: i32, nbt: &Compound) -> Option<Compound> {
    if !(0..(SLOTS * 6) as i32).contains(&id) {
        return None;
    }
    let (slot, face) = (id as usize / 6, id as usize % 6);
    let mut state = TableState::read(nbt);
    state.allowed[slot][face] = !state.allowed[slot][face];
    let mut out = Compound::new();
    out.insert(java(&format!("allowedDirections{slot}")), Tag::ByteArray(state.allowed[slot].iter().map(|&b| u8::from(b)).collect()));
    Some(out)
}

/// SlotOrb and SlotOutput: only an orb in the orb slot, nothing put into the output.
pub fn slot_may_place(host: &dyn Host, slot: usize, stack: &ItemStack) -> bool {
    match slot {
        OUTPUT_SLOT => false,
        ORB_SLOT => orbs::orb(&id_of(host, stack.item())).is_some(),
        _ => true,
    }
}

// ---- Hoppers and pipes: the side settings (WorldlyContainer), through the visible half.

/// The table at `at` (either half): the visible half's handle, its state and slots.
fn read_table(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<(BlockEntityRef, TableState, Vec<Option<ItemStack>>)> {
    let entity = host.block_entity(level, pos)?;
    let state = TableState::read(&entity.data(host)?);
    let entity = if state.is_slave { host.block_entity(level, state.connected)? } else { entity };
    let state = TableState::read(&entity.data(host)?);
    let items = (0..SLOTS as u32).map(|i| entity.item_slot(host, i).ok().flatten()).collect();
    Some((entity, state, items))
}

pub struct TableItems(pub BlockSide);

/// The visible half's handle, its state, its slots and the slots this side reaches.
type Reached = (BlockEntityRef, TableState, Vec<Option<ItemStack>>, Vec<usize>);

impl TableItems {
    /// getSlotsForFace: the slots this side reaches (every slot without a side).
    fn slots(&self, state: &TableState) -> Vec<usize> {
        match self.0.side {
            Some(d) => (0..SLOTS).filter(|&s| state.allowed[s][dir_index(d)]).collect(),
            None => (0..SLOTS).collect(),
        }
    }

    fn read(&self, host: &dyn Host) -> Option<Reached> {
        let (entity, state, items) = read_table(host, self.0.level, self.0.pos)?;
        let slots = self.slots(&state);
        Some((entity, state, items, slots))
    }
}

impl ResourceHandler<ItemResource> for TableItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.read(&*host).map_or(0, |t| t.3.len())
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let (_, _, items, slots) = self.read(&*host)?;
        items[*slots.get(index)?].as_ref().map(ItemResource::of)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let Some((_, _, items, slots)) = self.read(&*host) else { return 0 };
        slots.get(index).and_then(|&s| items[s].as_ref()).map_or(0, |s| s.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        let Some((_, _, _, slots)) = self.read(&*host) else { return 0 };
        let Some(&slot) = slots.get(index) else { return 0 };
        let Some(resource) = resource else { return 64 };
        if !slot_may_place(&*host, slot, resource.as_stack()) {
            return 0;
        }
        host.max_stack_size(resource.item()).unwrap_or(64).min(64)
    }

    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((entity, _, items, slots)) = self.read(&*host) else { return Ok(0) };
        let Some(&slot) = slots.get(index) else { return Ok(0) };
        // canPlaceItemThroughFace: never the output, only orbs in the orb slot, else the side setting (already in
        // `slots`).
        let stack = resource.as_stack();
        if amount == 0 || !slot_may_place(&*host, slot, stack) {
            return Ok(0);
        }
        let limit = host.max_stack_size(stack.item()).unwrap_or(64).min(64);
        let (have, room) = match items[slot].as_ref() {
            Some(h) if !h.is_stackable_with(stack) => return Ok(0),
            Some(h) => (h.count(), limit.saturating_sub(h.count())),
            None => (0, limit),
        };
        let n = room.min(amount);
        let Some(next) = resource.to_stack(have + n).filter(|_| n > 0) else { return Ok(0) };
        Ok(match entity.set_item_slot(host, tx, slot as u32, Some(next)) {
            Ok(true) => n,
            _ => 0,
        })
    }

    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        // canTakeItemThroughFace: the side setting (already in `slots`).
        let Some((entity, _, items, slots)) = self.read(&*host) else { return Ok(0) };
        let Some(&slot) = slots.get(index) else { return Ok(0) };
        let Some(held) = items[slot].as_ref() else { return Ok(0) };
        if !resource.matches(held) || amount == 0 {
            return Ok(0);
        }
        let n = held.count().min(amount);
        let rest = if n == held.count() { None } else { resource.to_stack(held.count() - n) };
        Ok(match entity.set_item_slot(host, tx, slot as u32, rest) {
            Ok(true) => n,
            _ => 0,
        })
    }
}

// ---- The screen (ScreenAlchemyTable).

const GUI: &str = "bloodmagic:gui/alchemytable";
/// ContainerAlchemyTable's slot positions.
const SLOT_AT: [[f32; 2]; SLOTS] = [[62.0, 15.0], [80.0, 51.0], [62.0, 87.0], [26.0, 87.0], [8.0, 51.0], [26.0, 15.0], [143.0, 24.0], [44.0, 51.0]];
const BUTTON_LABELS: [&str; 6] = ["D", "U", "N", "S", "W", "E"];

/// The button for face `k` (Direction.from3DDataValue order): two columns, three rows.
fn button_rect(k: usize) -> [f32; 4] {
    [135.0 + (k % 2) as f32 * 18.0, 52.0 + (k / 2) as f32 * 18.0, 14.0, 14.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

pub fn screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.block != Some(TABLE) {
        return None;
    }
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 205.0,
        slots: SLOT_AT.iter().map(|&position| Some(ScreenSlot { position, no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: 123.0,
        title_label: Some([8.0, 5.0]),
        inventory_label: Some([8.0, 111.0]),
        own_background: true,
        ..MenuScreenLayout::default()
    };
    // TileAlchemyTable.activeSlot: the client's own pick.
    let active = Arc::new(Mutex::new(-1i32));
    let (on_draw, on_click) = (active.clone(), active);
    Some(
        MenuScreen::new(layout)
            .with_draw(move |_host, frame, draw| {
                let active = *on_draw.lock().unwrap_or_else(|e| e.into_inner());
                draw_table(draw, frame.origin, &|i| frame.data.get(i).copied(), active);
            })
            .with_click(move |host, frame, right| {
                if right {
                    return None;
                }
                let mut active = on_click.lock().unwrap_or_else(|e| e.into_inner());
                // ContainerAlchemyTable.clicked: an empty table slot clicked picks it, or unpicks it.
                if let Some(slot) = SLOT_AT.iter().position(|&p| inside(frame.at, [p[0], p[1], 16.0, 16.0])) {
                    if host.screen_hovered_stack().is_none() {
                        *active = if *active == slot as i32 { -1 } else { slot as i32 };
                    }
                    return None;
                }
                // DirectionalPress: the picked slot's face turned over, on the server.
                let k = (0..6).find(|&k| inside(frame.at, button_rect(k)))?;
                (*active >= 0).then(|| *active * 6 + k as i32)
            })
            .with_tooltip(|_host, frame, _slot, lines| {
                let o = frame.at;
                if !inside(o, [106.0, 24.0, 18.0, 18.0]) {
                    return;
                }
                let key = if frame.data.get(2).copied().unwrap_or(0) != 0 {
                    "orberror"
                } else if frame.data.get(3).copied().unwrap_or(0) != 0 {
                    "lperror"
                } else {
                    return;
                };
                let title = Text::translate(format!("tooltip.bloodmagic.alchemytable.{key}.title"), Vec::new());
                let text = Text::translate(format!("tooltip.bloodmagic.alchemytable.{key}.text"), Vec::new());
                lines.push((red(title), u32::MAX));
                lines.push((crate::sigils::gray(text), u32::MAX));
            }),
    )
}

fn red(mut text: Text) -> Text {
    text.style.color = Some("red".into());
    text
}

/// renderBg: the panel, the progress bar (90 high), the orb or LP warning, the picked slot and its six faces with
/// their buttons.
fn draw_table(draw: &mut dyn DrawContext, o: [f32; 2], data: &dyn Fn(usize) -> Option<i32>, active: i32) {
    let blit = |draw: &mut dyn DrawContext, x: f32, y: f32, u: f32, v: f32, w: f32, h: f32| {
        if w > 0.0 && h > 0.0 {
            draw.sprite(GUI, [u, v, w, h], [o[0] + x, o[1] + y, w, h], None);
        }
    };
    blit(draw, 0.0, 0.0, 0.0, 0.0, 176.0, 205.0);
    let burn = data(0).unwrap_or(0);
    let required = data(1).unwrap_or(1).max(1);
    let l = (f64::from(burn) / f64::from(required) * 90.0) as i32 as f32;
    blit(draw, 106.0, 14.0 + 90.0 - l, 176.0, 90.0 - l, 18.0, l);
    if data(2).unwrap_or(0) != 0 {
        blit(draw, 106.0, 24.0, 194.0, 55.0, 18.0, 18.0);
    } else if data(3).unwrap_or(0) != 0 {
        blit(draw, 106.0, 24.0, 194.0, 73.0, 18.0, 18.0);
    }
    if (0..SLOTS as i32).contains(&active) {
        let [x, y] = SLOT_AT[active as usize];
        let v = if active as usize == OUTPUT_SLOT { 37.0 } else { 19.0 };
        blit(draw, x, y, 195.0, v, 16.0, 16.0);
        let bits = data(4 + active as usize).unwrap_or(0);
        for k in 0..6 {
            let (x, y) = ((k % 2) as f32 * 18.0 + 133.0, (k / 2) as f32 * 18.0 + 50.0);
            let v = if bits & (1 << k) != 0 { 18.0 } else { 0.0 };
            blit(draw, x, y, 212.0, v, 18.0, 18.0);
        }
    }
    for (k, label) in BUTTON_LABELS.iter().enumerate() {
        let [x, y, w, h] = button_rect(k);
        draw.gui_nine_slice("widget/button", [o[0] + x, o[1] + y, w, h], 0xFFFF_FFFF);
        let tw = draw.text_width(label);
        draw.text(label, [o[0] + x + (w - tw) / 2.0, o[1] + y + 3.0], 0xFFFF_FFFF, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_under_javas_keys() {
        let mut s = TableState { is_slave: true, direction: 5, connected: [1, -2, 3], burn_time: 17, ticks_required: 200, ..TableState::default() };
        s.allowed[3][0] = true;
        s.blocked_slots[2] = true;
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        assert_eq!(get_i(&nbt, "xCoord"), 1);
        assert!(matches!(nbt.get(&java("allowedDirections3")), Some(Tag::ByteArray(b)) if b == &vec![1, 0, 1, 1, 1, 1]));
        assert_eq!(TableState::read(&nbt), s);
    }

    #[test]
    fn default_faces() {
        let s = TableState::default();
        // Inputs from the sides, the orb from above, the output from below.
        assert_eq!(s.faces_bits(0), 0b111100);
        assert_eq!(s.faces_bits(ORB_SLOT), 0b000010);
        assert_eq!(s.faces_bits(OUTPUT_SLOT), 0b000001);
    }

    #[test]
    fn shapeless_matching_takes_each_ingredient_once() {
        // Ingredients: sugar, water, water. Inputs: water, sugar, water.
        let ingredients = ["sugar", "water", "water"];
        let inputs = ["water", "sugar", "water"];
        assert!(matches(3, 3, |i, j| ingredients[i] == inputs[j]));
        // Two sugars can't both take the one sugar ingredient.
        let inputs = ["sugar", "sugar", "water"];
        assert!(!matches(3, 3, |i, j| ingredients[i] == inputs[j]));
        // A different number of inputs never matches, nor no inputs.
        assert!(!matches(3, 2, |_, _| true));
        assert!(!matches(0, 0, |_, _| true));
    }

    fn reagent() -> TableRecipe<()> {
        TableRecipe { output: (), syphon: 300, ticks: 200, minimum_tier: 1 }
    }

    #[test]
    fn a_craft_needs_the_tier_and_the_lp_to_start() {
        let mut s = TableState::default();
        let r = reagent();
        assert_eq!(step(&mut s, Some(&r), 0, 10_000, true), Step::Idle { orb_flag: true, lp_flag: false });
        assert_eq!(step(&mut s, Some(&r), 1, 299, true), Step::Idle { orb_flag: false, lp_flag: true });
        assert_eq!(step(&mut s, None::<&TableRecipe<()>>, 1, 299, true), Step::Idle { orb_flag: false, lp_flag: false });
        assert_eq!(s.burn_time, 0);
    }

    #[test]
    fn a_craft_runs_its_ticks_then_is_done() {
        let mut s = TableState::default();
        let r = reagent();
        let mut working = 0;
        loop {
            // Once started, the LP isn't looked at again until the end.
            let lp = if s.burn_time > 0 { 0 } else { 300 };
            match step(&mut s, Some(&r), 1, lp, true) {
                Step::Working => working += 1,
                Step::Done => break,
                Step::Idle { .. } => panic!("stopped"),
            }
        }
        assert_eq!(working, 199);
        assert_eq!((s.burn_time, s.ticks_required), (200, 200));
    }

    #[test]
    fn a_full_output_waits() {
        let mut s = TableState { burn_time: 50, ..TableState::default() };
        assert_eq!(step(&mut s, Some(&reagent()), 1, 0, false), Step::Working);
        assert_eq!(s.burn_time, 50);
    }

    #[test]
    fn side_buttons_turn_one_face() {
        let nbt = {
            let mut n = Compound::new();
            TableState::default().write(&mut n);
            n
        };
        // Slot 6 (the orb), face 0 (down): on.
        let out = menu_button(6 * 6, &nbt).expect("a button");
        assert!(matches!(out.get(&java("allowedDirections6")), Some(Tag::ByteArray(b)) if b == &vec![1, 1, 0, 0, 0, 0]));
        assert!(menu_button(48, &nbt).is_none());
        assert!(menu_button(-1, &nbt).is_none());
    }

    #[test]
    fn directions() {
        // Direction.from2DDataValue: 0 south, 1 west, 2 north, 3 east.
        assert_eq!([from_2d(0), from_2d(1), from_2d(2), from_2d(3)], [3, 4, 2, 5]);
        assert_eq!(opposite(2), 3);
        assert_eq!(opposite(4), 5);
        assert_eq!(opposite(0), 1);
    }
}
