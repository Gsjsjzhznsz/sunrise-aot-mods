//! The Blood Altar in the world: BlockAltar and TileAltar. Its block entity keeps BloodAltar's fields under
//! `bloodAltar` (TileAltar.serialize) and its one slot; it ticks on the server (`tick`), takes and gives the item on
//! a right click (BlockAltar.use with Utils.insertItemToTile), gives a comparator its blood or orb level
//! (getAnalogOutputSignal) and a redstone pulse when it finishes a craft over a lamp (getSignal).
//!
//! `AltarAt` is the altar's `AltarWorld`: its slot, the altar recipes, the structure around it, the soul network.

use crate::altar::{Altar, AltarRecipe, AltarWorld, Held, Puff};
use crate::network::{Ticket, with_networks};
use crate::orbs::{self, Binding};
use crate::tiers::{self, Cell, Component, Rune, Tier, Upgrades};
use crate::util::*;
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

pub const ALTAR: &str = "bloodmagic:altar";

/// The altar's saved fields, in the block entity's compound (TileAltar's `bloodAltar` tag).
pub fn altar_of(nbt: &Compound) -> Altar {
    match nbt.get(&java("bloodAltar")) {
        Some(Tag::Compound(tag)) => Altar::read(tag),
        _ => Altar::default(),
    }
}

pub fn store(nbt: &mut Compound, altar: &Altar) {
    let mut tag = Compound::new();
    altar.write(&mut tag);
    nbt.insert(java("bloodAltar"), Tag::Compound(tag));
}

/// What both sides of a hook can't keep on the block entity: the comparator answers (worked out each tick, read
/// by `analog_output`) and the altars giving their one-tick redstone pulse (TileAltar.isOutputOn, not saved).
#[derive(Default)]
struct Shared {
    comparator: HashMap<(String, Pos), i32>,
    output: HashSet<(String, Pos)>,
    /// BloodAltar.recipe: the running recipe, kept in memory only (after a load the altar finds it again).
    recipes: HashMap<(String, Pos), AltarRecipe>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn with_shared<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

pub fn forget_world() {
    *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn comparator(dimension: &str, pos: Pos) -> i32 {
    with_shared(|s| s.comparator.get(&(dimension.to_owned(), pos)).copied()).unwrap_or(0)
}

pub fn powered(dimension: &str, pos: Pos) -> bool {
    with_shared(|s| s.output.contains(&(dimension.to_owned(), pos)))
}

// ---- The altar recipes (RecipeBloodAltar), read once per data load.

type Recipes = Arc<Vec<(Ingredient, Option<ItemStack>, AltarRecipe)>>;

static RECIPES: Mutex<Option<Recipes>> = Mutex::new(None);

pub fn forget_recipes() {
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn recipes(host: &dyn Host) -> Recipes {
    let mut guard = RECIPES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let mut list = Vec::new();
    for r in host.recipes_of_type("bloodmagic:altar").iter() {
        let Some(input) = r.json.get("input") else { continue };
        let Ok(Some(ingredient)) = host.recipe_ingredient(&input.to_string()) else { continue };
        let number = |key: &str| r.json.get(key).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let output = r.json.get("output").and_then(|o| {
            let id = o.get("id")?.as_str()?;
            let count = o.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
            ItemStack::new(item_key(host, id)?, count)
        });
        let recipe = AltarRecipe {
            minimum_tier: number("upgradeLevel"),
            syphon: number("altarSyphon"),
            consume_rate: number("consumptionRate"),
            drain_rate: number("drainRate"),
            output,
        };
        list.push((ingredient, recipe.output.clone(), recipe));
    }
    let list = Arc::new(list);
    // Outside a world there are none yet: not kept, so the first look in one reads them.
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

/// BloodMagicRecipeRegistrar.getBloodAltar: the first recipe whose input takes the stack.
pub fn recipe_for(host: &dyn Host, stack: &ItemStack) -> Option<AltarRecipe> {
    recipes(host).iter().find(|(ingredient, _, _)| ingredient.test(host, stack)).map(|(_, _, r)| r.clone())
}

/// What an altar holds.
pub fn held(host: &dyn Host, stack: Option<&ItemStack>) -> Held {
    let Some(stack) = stack else { return Held::Empty };
    let count = stack.count() as i32;
    if let Some(recipe) = recipe_for(host, stack) {
        return Held::Recipe(recipe, count);
    }
    if let Some(orb) = orbs::orb(&id_of(host, stack.item())) {
        return Held::Orb { fill_rate: orb.fill_rate, capacity: orb.capacity, owner: Binding::of(stack).map(|b| b.owner) };
    }
    Held::Other(count)
}

// ---- The structure.

/// BloodMagicAPI.getComponentStates: the states that count for each component, looked up once.
fn component_states(host: &dyn Host, component: Component) -> Vec<BlockState> {
    static STATES: Mutex<Option<HashMap<Component, Vec<BlockState>>>> = Mutex::new(None);
    let mut guard = STATES.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    map.entry(component)
        .or_insert_with(|| tiers::component_blocks(component).into_iter().filter_map(|id| host.block_state_id(id)).collect())
        .clone()
}

/// `!isAir() && !liquid()` turned around: air, or a liquid's own block (water, lava, a mod fluid's), not a
/// waterlogged one.
fn air_or_liquid(host: &dyn Host, state: BlockState) -> bool {
    let states = host.block_states();
    if states.is_air(state).unwrap_or(false) {
        return true;
    }
    match state.fluid_state(&states) {
        Some(fluid) if !fluid.is_empty() => host.fluid_states().legacy_block(fluid) == Some(state),
        _ => false,
    }
}

/// AltarUtil.getTier and getUpgrades around the altar at `pos`.
pub fn structure(host: &dyn Host, level: LevelRef, pos: Pos) -> (Tier, Upgrades) {
    let tier = tiers::tier_of(|off, component| cell(host, level, offset(pos, off), component));
    let upgrades = tiers::upgrades_of(tier, |off| rune_at(host, level, offset(pos, off)));
    (tier, upgrades)
}

fn cell(host: &dyn Host, level: LevelRef, at: Pos, component: Component) -> Cell {
    let Some(state) = level.block_state(host, at) else { return Cell::AirOrLiquid };
    if component == Component::NotAir {
        return if air_or_liquid(host, state) { Cell::AirOrLiquid } else { Cell::Other };
    }
    if component_states(host, component).contains(&state) {
        Cell::Matches
    } else if air_or_liquid(host, state) {
        Cell::AirOrLiquid
    } else {
        Cell::Other
    }
}

/// BlockBloodRune.getBloodRune and getRuneCount.
fn rune_at(host: &dyn Host, level: LevelRef, at: Pos) -> Option<(Rune, i32)> {
    let id = block_id(host, level, at)?;
    tiers::RUNE_BLOCKS.iter().find(|(r, _, _)| *r == id).map(|(_, rune, count)| (*rune, *count))
}

// ---- The altar's world.

/// An altar at `pos`, with its fields (saved compound and slot) on loan.
pub struct AltarAt<'a> {
    pub host: &'a mut dyn ServerHost,
    pub level: LevelRef,
    pub pos: Pos,
    pub dimension: String,
    pub fields: &'a mut ModBlockEntityFields,
    /// World.sendBlockUpdated was asked for: the client's copy is sent after the fields are written back.
    pub sync: bool,
}

impl AltarAt<'_> {
    fn state(&self) -> Option<BlockState> {
        self.level.block_state(&*self.host, self.pos)
    }

    fn top(&self) -> [f64; 3] {
        [f64::from(self.pos[0]) + 0.5, f64::from(self.pos[1]) + 1.0, f64::from(self.pos[2]) + 0.5]
    }

    fn slot(&self) -> Option<&ItemStack> {
        self.fields.items.first().and_then(|s| s.as_ref())
    }
}

impl AltarWorld for AltarAt<'_> {
    fn held(&mut self) -> Held {
        held(&*self.host, self.slot())
    }

    fn structure(&mut self) -> (Tier, Upgrades) {
        structure(&*self.host, self.level, self.pos)
    }

    fn finish(&mut self, recipe: &AltarRecipe, count: i32) {
        // copyStackWithSize(recipe.getOutput(), stackSize); BloodMagicCraftedEvent.Altar changes nothing here.
        let out = recipe.output.clone().and_then(|mut s| s.set_count(count.max(1) as u32).ok().map(|_| s));
        if let Some(slot) = self.fields.items.first_mut() {
            *slot = out;
        }
    }

    fn lamp_below(&mut self) -> bool {
        block_id(&*self.host, self.level, offset(self.pos, [0, -1, 0])).as_deref() == Some("minecraft:redstone_lamp")
    }

    fn network_add(&mut self, owner: u128, amount: i32, maximum: i32) -> i32 {
        let ticket = Ticket::new(format!("block|{}|{}", self.dimension, block_pos_long(self.pos)), amount);
        with_networks(|n| n.get(owner).add(ticket, maximum))
    }

    fn network_essence(&mut self, owner: u128) -> i32 {
        with_networks(|n| n.essence(owner))
    }

    fn particles(&mut self, puff: Puff) {
        let Some(keys) = crate::keys() else { return };
        let (options, spread, speed, count) = match puff {
            Puff::Crafting => (ParticleOptions::dust(keys.dust, [1.0, 0.0, 0.0], 1.0), [0.2, 0.0, 0.2], 0.0, 1),
            Puff::Smoke => (ParticleOptions::simple(keys.large_smoke), [0.1, 0.0, 0.1], 0.0, 1),
            Puff::Done => (ParticleOptions::dust(keys.dust, [1.0, 0.0, 0.0], 1.0), [0.3, 0.0, 0.3], 0.0, 40),
            Puff::Orb => (ParticleOptions::simple(keys.witch), [0.0, 0.0, 0.0], 0.001, 1),
        };
        let at = self.top();
        self.level.send_particles(self.host, &options, None, at, spread, speed, count);
    }

    fn block_updated(&mut self) {
        // World.sendBlockUpdated: the client's copy (its blood and item, for RenderAltar) is sent once the
        // fields are written back.
        self.sync = true;
    }

    fn neighbors_changed(&mut self) {
        // onNeighborChange of the six neighbours: the comparators reading the altar look again.
        if let Some(state) = self.state() {
            let _ = self.level.update_neighbors(self.host, self.pos, state, NeighbourUpdate::OutputSignal);
        }
    }

    fn set_output(&mut self, on: bool) {
        let key = (self.dimension.clone(), self.pos);
        with_shared(|s| if on { s.output.insert(key) } else { s.output.remove(&key) });
        if let Some(state) = self.state() {
            let _ = self.level.update_neighbors(self.host, self.pos, state, NeighbourUpdate::Neighbours);
        }
    }

    fn output(&mut self) -> bool {
        powered(&self.dimension, self.pos)
    }
}

/// BlockPos.asLong.
pub fn block_pos_long(pos: Pos) -> i64 {
    ((i64::from(pos[0]) & 0x3FF_FFFF) << 38) | ((i64::from(pos[2]) & 0x3FF_FFFF) << 12) | (i64::from(pos[1]) & 0xFFF)
}

/// TileAltar.tick: BloodAltar.update, then the comparator's answer for this tick.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut ModBlockEntityFields) {
    if fields.items.is_empty() {
        fields.items.push(None);
    }
    let dimension = host.dimension().to_owned();
    let mut altar = altar_of(&fields.nbt);
    let mut world = AltarAt { host, level, pos, dimension: dimension.clone(), fields, sync: false };
    let key = (dimension.clone(), pos);
    altar.recipe = with_shared(|s| s.recipes.get(&key).cloned());
    altar.update(&mut world);
    keep_recipe(key, &altar);
    let signal = analog(&mut world, &altar);
    store(&mut world.fields.nbt, &altar);
    // The item on the altar, for the client to draw: a change (a right click, a hopper, a craft) is sent.
    let item = render_item(&*world.host, world.slot());
    if world.fields.nbt.get(&java(RENDER_ITEM)) != Some(&item) {
        world.fields.nbt.insert(java(RENDER_ITEM), item);
        world.sync = true;
    }
    if world.sync
        && let Some(entity) = world.host.block_entity(level, pos)
    {
        let _ = entity.sync(world.host);
    }
    with_shared(|s| s.comparator.insert((dimension, pos), signal));
}

/// The client's copy of the altar's slot (the client's block entity has no item slots).
const RENDER_ITEM: &str = "renderItem";

fn render_item(host: &dyn Host, stack: Option<&ItemStack>) -> Tag {
    Tag::Compound(stack.and_then(|s| s.to_nbt(host)).unwrap_or_default())
}

/// TileBase.getUpdateTag: the altar's state and the item it holds.
pub fn update_tag(nbt: &Compound) -> Compound {
    let mut tag = Compound::new();
    for key in ["bloodAltar", RENDER_ITEM] {
        if let Some(v) = nbt.get(&java(key)) {
            tag.insert(java(key), v.clone());
        }
    }
    tag
}

const MIN_HEIGHT: f32 = 0.499;
const MAX_HEIGHT: f32 = 0.745;

/// RenderAltar.render: the item turning half size above the altar, and the blood in its basin as high as it is
/// full (a still fluid box from 0.1 to 0.9 across, 0.499 up to 0.745 when full).
pub fn submit(host: &dyn ClientHost, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let altar = altar_of(nbt);
    if let Some(Tag::Compound(c)) = nbt.get(&java(RENDER_ITEM))
        && !c.is_empty()
        && let Some(stack) = ItemStack::from_nbt(host, c)
    {
        // (float) (720.0 * (System.currentTimeMillis() & 0x3FFFL) / 0x3FFFL)
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let rotation = (720.0 * (ms & 0x3FFF) as f64 / 0x3FFF as f64) as f32;
        draw.push();
        draw.translate([0.5, 1.0, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], rotation, [0.0; 3]);
        draw.scale([0.5; 3]);
        draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    let level = if altar.capacity > 0 { altar.fluid as f32 / altar.capacity as f32 } else { 0.0 };
    let Some(key) = host.fluid_key("bloodmagic:life_essence_fluid") else { return };
    let top = (MAX_HEIGHT - MIN_HEIGHT) * level + MIN_HEIGHT;
    draw.fluid_box(&FluidStack::new(key, 1000), [0.1, MIN_HEIGHT, 0.1, 0.9, top, 0.9], FluidBoxOptions::new(true, 0.0));
}

fn keep_recipe(key: (String, Pos), altar: &Altar) {
    with_shared(|s| match &altar.recipe {
        Some(r) => {
            s.recipes.insert(key, r.clone());
        }
        None => {
            s.recipes.remove(&key);
        }
    });
}

/// BlockAltar.getAnalogOutputSignal: the redstone mode from the block below (bloodstone: the orb's network; a
/// redstone lamp: none), then getAnalogSignalStrength.
fn analog(world: &mut AltarAt<'_>, altar: &Altar) -> i32 {
    let below = offset(world.pos, [0, -1, 0]);
    let mode = match world.level.block(&*world.host, below).and_then(|block| block.id(&*world.host)) {
        Some("bloodmagic:largebloodstonebrick" | "bloodmagic:bloodstonebrick") => 1,
        Some("minecraft:redstone_lamp") => 2,
        _ => 0,
    };
    if mode != 1 {
        return altar.analog_signal(mode, None);
    }
    let orb = match world.held() {
        Held::Orb { capacity, owner: Some(owner), .. } => Some((world.network_essence(owner), capacity)),
        _ => None,
    };
    altar.analog_signal(mode, orb)
}

/// An altar outside its own tick (a dagger, a sigil): its fields copied out of the block entity, `f` run on them,
/// and what changed written back.
pub fn with_altar<T>(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, f: impl FnOnce(&mut Altar, &mut AltarAt<'_>) -> T) -> Option<T> {
    if block_id(&*host, level, pos).as_deref() != Some(ALTAR) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    let nbt = entity.data(&*host)?;
    let item = entity.item_slot(&*host, 0).ok().flatten();
    let mut fields = ModBlockEntityFields { nbt, items: vec![item.clone()], data: Vec::new() };
    let mut altar = altar_of(&fields.nbt);
    let dimension = host.dimension().to_owned();
    let key = (dimension.clone(), pos);
    altar.recipe = with_shared(|s| s.recipes.get(&key).cloned());
    let (out, sync) = {
        let mut world = AltarAt { host: &mut *host, level, pos, dimension, fields: &mut fields, sync: false };
        let out = f(&mut altar, &mut world);
        (out, world.sync)
    };
    keep_recipe(key, &altar);
    let mut tag = Compound::new();
    store(&mut tag, &altar);
    let changed_item = fields.items[0] != item;
    if changed_item {
        tag.insert(java(RENDER_ITEM), render_item(&*host, fields.items[0].as_ref()));
    }
    let _ = entity.merge_data(host, tag);
    if changed_item {
        let stack = fields.items[0].clone();
        let _ = host.transaction(|host, tx| match entity.set_item_slot(host, tx, 0, stack) {
            Ok(true) => Ok(()),
            _ => Err(()),
        });
    }
    if sync || changed_item {
        let _ = entity.sync(host);
    }
    Some(out)
}

/// The altar's saved state at `pos`, if an altar is there.
pub fn read_altar(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Altar> {
    if block_id(host, level, pos).as_deref() != Some(ALTAR) {
        return None;
    }
    let entity = host.block_entity(level, pos)?;
    Some(altar_of(&entity.data(host)?))
}

/// IBloodAltar.checkTier, from outside the altar.
pub fn check_tier_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    with_altar(host, level, pos, |altar, world| altar.check_tier(world));
}

/// PlayerSacrificeHelper.findAndFillAltar: the first altar in -2..2, -2..1, -2..2 around `pos` (x, then y, then z)
/// takes the LP and starts a cycle.
pub fn find_and_fill_altar(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, amount: i32, is_sacrifice: bool) -> bool {
    for x in -2..=2 {
        for y in -2..=1 {
            for z in -2..=2 {
                let at = offset(pos, [x, y, z]);
                if block_id(&*host, level, at).as_deref() == Some(ALTAR) && host.block_entity(level, at).is_some() {
                    let done = with_altar(host, level, at, |altar, world| {
                        altar.sacrificial_dagger_call(amount, is_sacrifice);
                        altar.start_cycle(world);
                    });
                    return done.is_some();
                }
            }
        }
    }
    false
}

/// The slot of the player's main hand, as an inventory slot: a write changes that stack itself, a creative
/// player's too (Java's `getMainHandItem().shrink(1)` takes from a creative player as well).
fn main_hand_slot(host: &dyn Host, player: u128) -> ItemPlace {
    let slot = host.player(player).and_then(|p| p.selected_slot(host)).unwrap_or(0) as i32;
    ItemPlace::PlayerSlot { player, slot }
}

/// BlockAltar.use with an item in hand (useItemOn): a Divination Sigil reads the altar (IAltarReader); anything
/// else goes in, one item, if the slot is empty (Utils.insertItemToTile), and the altar starts a cycle.
pub fn use_with_item(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    if p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return InteractionResult::Fail;
    }
    let main = orbs::held(host, click.player, Hand::Main);
    if let Some(stack) = main.as_ref()
        && id_of(&*host, stack.item()) == "bloodmagic:divinationsigil"
    {
        crate::sigils::divination(host, p, stack);
        return InteractionResult::Success;
    }
    insert_or_take(host, click.player, level, click.pos, main);
    InteractionResult::Success
}

/// BlockAltar.use with an empty hand (useWithoutItem): the altar's item comes out.
pub fn use_without_item(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    if p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return InteractionResult::Fail;
    }
    let main = orbs::held(host, click.player, Hand::Main);
    insert_or_take(host, click.player, level, click.pos, main);
    InteractionResult::Success
}

/// Utils.insertItemToTile, then startCycle when an item went in.
fn insert_or_take(host: &mut dyn ServerHost, player: u128, level: LevelRef, pos: Pos, main: Option<ItemStack>) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let slot = entity.item_slot(&*host, 0).ok().flatten();
    match (slot, main) {
        (None, Some(hand)) => {
            let Some(one) = hand.clone().split(1).taken else { return };
            let place = main_hand_slot(&*host, player);
            let resource = ItemResource::of(&hand);
            let inserted = host.transaction(|host, tx| {
                if place.extract(host, tx, &resource, 1) != Ok(1) {
                    return Err(());
                }
                match entity.set_item_slot(host, tx, 0, Some(one)) {
                    Ok(true) => Ok(()),
                    _ => Err(()),
                }
            });
            if inserted.is_ok() {
                with_altar(host, level, pos, |altar, world| altar.start_cycle(world));
            }
        }
        (Some(item), None) => {
            // ItemHandlerHelper.giveItemToPlayer, then clearContent.
            let Some(p) = host.player(player) else { return };
            let cleared = host.transaction(|host, tx| match entity.set_item_slot(host, tx, 0, None) {
                Ok(true) => Ok(()),
                _ => Err(()),
            });
            if cleared.is_ok()
                && let Ok(Some(rest)) = p.give_stack(host, item)
            {
                let _ = p.drop_stack(host, rest, false);
            }
        }
        _ => {}
    }
}

// ---- Pipes and tanks (VariableSizeFluidHandler).

/// TileAltar's fluid capability, from every side: one tank showing the altar's blood and capacity; life essence
/// filled goes into the input buffer and what is drained comes from the output buffer (BloodAltar.fill / drain),
/// the buffers the altar moves blood through as its displacement runes allow.
pub struct AltarFluids(pub BlockSide);

const LIFE_ESSENCE: &str = "bloodmagic:life_essence_fluid";

impl AltarFluids {
    fn read(&self, host: &dyn Host) -> Option<(BlockEntityRef, Altar)> {
        if block_id(host, self.0.level, self.0.pos).as_deref() != Some(ALTAR) {
            return None;
        }
        let entity = host.block_entity(self.0.level, self.0.pos)?;
        Some((entity, altar_of(&entity.data(host)?)))
    }

    fn write(host: &mut dyn ServerHost, entity: BlockEntityRef, altar: &Altar) -> bool {
        let mut tag = Compound::new();
        store(&mut tag, altar);
        matches!(entity.merge_data(host, tag), Ok(true))
    }
}

/// isFluidValid: life essence only.
fn is_life_essence(host: &dyn Host, resource: &FluidResource) -> bool {
    host.fluid_key(LIFE_ESSENCE).is_some_and(|k| resource.fluid().key() == Some(k))
}

impl ResourceHandler<FluidResource> for AltarFluids {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }

    /// getFluidInTank: the altar's blood.
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let (_, altar) = self.read(&*host)?;
        let key = host.fluid_key(LIFE_ESSENCE)?;
        (index == 0 && altar.fluid > 0).then(|| FluidResource::of(&FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.read(&*host).filter(|_| index == 0).map_or(0, |(_, a)| a.fluid.max(0) as u32)
    }

    /// getTankCapacity: the altar's.
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&FluidResource>) -> u32 {
        if index != 0 || resource.is_some_and(|r| !is_life_essence(&*host, r)) {
            return 0;
        }
        self.read(&*host).map_or(0, |(_, a)| a.capacity.max(0) as u32)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        index == 0 && is_life_essence(&*host, resource)
    }

    /// fill: into the input buffer, up to its capacity. A simulated fill is this one rolled back.
    fn insert_at(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index != 0 || amount == 0 || !is_life_essence(&*host, resource) {
            return Ok(0);
        }
        let Some((entity, mut altar)) = self.read(&*host) else { return Ok(0) };
        let n = altar.fill(amount.min(i32::MAX as u32) as i32, false);
        Ok(if n > 0 && Self::write(host, entity, &altar) { n as u32 } else { 0 })
    }

    /// drain: from the output buffer.
    fn extract_at(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index != 0 || amount == 0 || !is_life_essence(&*host, resource) {
            return Ok(0);
        }
        let Some((entity, mut altar)) = self.read(&*host) else { return Ok(0) };
        let n = altar.drain(amount.min(i32::MAX as u32) as i32, false);
        Ok(if n > 0 && Self::write(host, entity, &altar) { n as u32 } else { 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_pos_as_long() {
        assert_eq!(block_pos_long([0, 0, 0]), 0);
        assert_eq!(block_pos_long([1, 2, 3]), (1 << 38) | (3 << 12) | 2);
        assert_eq!(block_pos_long([-1, -1, -1]), -1);
    }
}
