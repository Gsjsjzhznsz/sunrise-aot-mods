//! The alchemy array (milestone 2): ItemArcaneAshes (draws the array), BlockAlchemyArray and TileAlchemyArray (two
//! slots, the base input and the added input; a right click puts items in and starts the craft), the crafting effect
//! (AlchemyArrayEffectCrafting: after 200 ticks the output drops at the middle and the array is gone), the
//! `bloodmagic:array` recipes (RecipeAlchemyArray, BloodMagicRecipeRegistrar.getAlchemyArray, AlchemyArrayRegistry
//! .getEffect) and the circle the client draws (RenderAlchemyArray with AlchemyArrayRenderer: rising, turning and,
//! from tick 150, shrinking away).
//!
//! What Java keeps in memory stays in memory here: the array's effect (TileAlchemyArray.arrayEffect, not saved) is
//! found again from the recipes after a load. The circle the client draws comes from the recipe that matches the
//! slots, which the client can't look up (26.3 sends no recipes), so the server writes its texture into the block
//! entity's tag (`texture`) and sends it, with the counter, when the array is used (sendBlockUpdated). Between
//! updates the client counts the ticks itself, as Java's client copy of the tile does.
//!
//! The binding array (AlchemyArrayEffectBinding) crafts in 300 ticks with a visual bolt every 50 from 50 to 250
//! where Java's circles then stand; it is drawn as the single circle the other arrays are (Java's five sweeping
//! ones aren't drawn).
//!
//! The effect arrays (AlchemyArrayRegistry.registerBaseArrays, found by their circle) run while their items are
//! there and act on what stands in the array (onEntityCollidedWithBlock: the array's shape, 1 to 15 across and a
//! sixteenth high): movement (up 0.5 + 0.05 a glowstone past one, ahead 1.5 + 0.15 a redstone past one, the way the
//! array faces), updraft (up 1 + 0.1 a glowstone and 0.05 a feather past one), spike (2 cactus damage to the living)
//! and bounce (a fall turned back up, 0.8 as fast for things not living; sneaking only lands softly); each forgets
//! the fall. Day and night wait 100 ticks, keep their items from dropping, then over 100 ticks move the clock to the
//! next morning (a multiple of 24000) or night (13000 past one), strike a visual bolt and go, using one of each
//! item. Not ported: the rotate cooldown (never read).

use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const ARRAY: &str = "bloodmagic:alchemyarray";
/// AlchemyArrayRendererRegistry.DEFAULT_RENDERER's texture, as a block-atlas sprite.
pub const BASE_SPRITE: &str = "bloodmagic:models/alchemyarrays/basearray";
/// AlchemyArrayEffectCrafting's default tick limit.
pub const CRAFTING_TICKS: i32 = 200;
/// AlchemyArrayEffectBinding: 300 ticks, and its circle.
pub const BINDING_TICKS: i32 = 300;
pub const BINDING_SPRITE: &str = "bloodmagic:models/alchemyarrays/bindingarray";

/// TileAlchemyArray's saved fields (serialize / deserialize).
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayState {
    pub is_active: bool,
    pub active_counter: i32,
    /// `rotation`, as Direction.get2DDataValue (south 0, west 1, north 2, east 3).
    pub rotation: i32,
    pub key: String,
    pub do_drop_ingredients: bool,
}

impl Default for ArrayState {
    fn default() -> Self {
        // Direction.from2DDataValue(0) is south; a new array drops its ingredients.
        Self { is_active: false, active_counter: 0, rotation: 0, key: String::new(), do_drop_ingredients: true }
    }
}

impl ArrayState {
    pub fn read(nbt: &Compound) -> Self {
        Self {
            is_active: get_b(nbt, "isActive"),
            active_counter: get_i(nbt, "activeCounter"),
            rotation: get_i(nbt, "direction") & 3,
            key: get_s(nbt, "stringKey"),
            // An array saved before the key existed drops its ingredients.
            do_drop_ingredients: if nbt.contains_key(&java("doDropIngredients")) { get_b(nbt, "doDropIngredients") } else { true },
        }
    }

    pub fn write(&self, nbt: &mut Compound) {
        set_b(nbt, "isActive", self.is_active);
        set_i(nbt, "activeCounter", self.active_counter);
        set_s(nbt, "stringKey", if self.key.is_empty() { "empty" } else { &self.key });
        set_b(nbt, "doDropIngredients", self.do_drop_ingredients);
        set_i(nbt, "direction", self.rotation);
    }

    /// TileAlchemyArray.tick's else branch: the array stops.
    fn reset(&mut self) {
        self.is_active = false;
        self.do_drop_ingredients = true;
        self.active_counter = 0;
        self.key = "empty".to_owned();
    }
}

/// AlchemyArrayEffectCrafting: `output` (an `ItemStack` in the world) after `tick_limit` ticks.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect<O = ItemStack> {
    pub output: O,
    pub tick_limit: i32,
    /// AlchemyArrayEffectBinding: lightning on its sweeping circles while it runs.
    pub binding: bool,
    /// One of the effect arrays (no output).
    pub special: Option<Special>,
}

/// The effect arrays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Special {
    Movement,
    Updraft,
    Spike,
    Bounce,
    /// The clock when it began moving (tick 100).
    Day(Option<i64>),
    Night(Option<i64>),
}

/// The effect arrays' circles.
fn special_of(sprite: &str) -> Option<Special> {
    Some(match sprite.rsplit('/').next()? {
        "movementarray" => Special::Movement,
        "updraftarray" => Special::Updraft,
        "spikearray" => Special::Spike,
        "bouncearray" => Special::Bounce,
        "sunarray" => Special::Day(None),
        "moonarray" => Special::Night(None),
        _ => return None,
    })
}

/// What one attempt to craft came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Attempt<O = ItemStack> {
    /// No recipe takes both slots (attemptCraft returns false).
    NoEffect,
    /// The array runs on.
    Running,
    /// AlchemyArrayEffectCrafting.update returned true: `output` drops, a base and an added input are used up and
    /// the array is gone.
    Finished(O),
}

/// TileAlchemyArray.attemptCraft: the effect (found once, from both slots), the array active, and the effect's
/// update for the counter as it is.
pub fn attempt_craft<O: Clone>(state: &mut ArrayState, effect: &mut Option<Effect<O>>, find: impl FnOnce() -> Option<Effect<O>>) -> Attempt<O> {
    if effect.is_none() {
        *effect = find();
    }
    let Some(e) = effect.as_ref() else { return Attempt::NoEffect };
    state.is_active = true;
    // AlchemyArrayEffectCrafting.update, on the server.
    if state.active_counter >= e.tick_limit {
        return Attempt::Finished(e.output.clone());
    }
    Attempt::Running
}

/// TileAlchemyArray.tick: an active array that still crafts counts a tick; anything else stops it.
pub fn tick<O: Clone>(state: &mut ArrayState, effect: &mut Option<Effect<O>>, find: impl FnOnce() -> Option<Effect<O>>) -> Attempt<O> {
    let attempt = if state.is_active { attempt_craft(state, effect, find) } else { Attempt::NoEffect };
    match attempt {
        Attempt::Running => state.active_counter += 1,
        _ => {
            state.reset();
            *effect = None;
        }
    }
    attempt
}

/// Direction.fromYRot: the horizontal direction a yaw faces, as its 2D data value.
pub fn rotation_from_yaw(yaw: f32) -> i32 {
    ((f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3) as i32
}

/// The block-atlas sprite of a recipe's texture (`bloodmagic:textures/models/alchemyarrays/x.png`).
pub fn sprite_of(texture: &str) -> String {
    let (ns, path) = texture.split_once(':').unwrap_or(("minecraft", texture));
    let path = path.strip_prefix("textures/").unwrap_or(path);
    let path = path.strip_suffix(".png").unwrap_or(path);
    format!("{ns}:{path}")
}

// ---- AlchemyArrayRenderer's motion, by the craft time (the counter plus the partial tick).

pub fn rotation(craft_time: f32) -> f32 {
    let offset = 2.0;
    if craft_time >= offset { (craft_time - offset).powf(1.5) } else { 0.0 }
}

pub fn secondary_rotation(craft_time: f32) -> f32 {
    let offset = 50.0;
    if craft_time >= offset { (craft_time - offset).powf(1.7) * 0.5 } else { 0.0 }
}

pub fn size_modifier(craft_time: f32) -> f32 {
    if (150.0..=250.0).contains(&craft_time) { (200.0 - craft_time) / 50.0 } else { 1.0 }
}

pub fn vertical_offset(craft_time: f32) -> f32 {
    if craft_time >= 5.0 {
        if craft_time <= 40.0 { (-0.4 + 0.4 * f64::from((craft_time - 5.0) / 35.0).powi(3)) as f32 } else { 0.0 }
    } else {
        -0.4
    }
}

// ---- The recipes (RecipeAlchemyArray), read once per data load.

struct Recipe {
    base: Ingredient,
    added: Ingredient,
    output: Option<ItemStack>,
    sprite: String,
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
    for r in host.recipes_of_type("bloodmagic:array").iter() {
        let ingredient = |key: &str| {
            let json = r.json.get(key)?;
            host.recipe_ingredient(&json.to_string()).ok().flatten()
        };
        let (Some(base), Some(added)) = (ingredient("baseinput"), ingredient("addedinput")) else { continue };
        let output = r.json.get("output").and_then(|o| {
            let id = o.get("id")?.as_str()?;
            let count = o.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
            ItemStack::new(item_key(host, id)?, count)
        });
        let sprite = r.json.get("texture").and_then(|t| t.as_str()).map_or_else(|| BASE_SPRITE.to_owned(), sprite_of);
        list.push(Recipe { base, added, output, sprite });
    }
    let list = Arc::new(list);
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

/// BloodMagicRecipeRegistrar.getAlchemyArray: the first recipe whose base input takes `input` and whose added
/// input takes `catalyst` (true), else the first whose base input takes it (false).
fn find_recipe<'a>(host: &dyn Host, list: &'a [Recipe], input: Option<&ItemStack>, catalyst: Option<&ItemStack>) -> Option<(bool, &'a Recipe)> {
    let input = input?;
    let mut partial = None;
    for recipe in list {
        if recipe.base.test(host, input) {
            if catalyst.is_some_and(|c| recipe.added.test(host, c)) {
                return Some((true, recipe));
            }
            partial = partial.or(Some(recipe));
        }
    }
    partial.map(|r| (false, r))
}

/// AlchemyArrayRegistry.getEffect(world, input, catalyst): a crafting effect for a recipe that takes both.
fn effect_for(host: &dyn Host, input: Option<&ItemStack>, catalyst: Option<&ItemStack>) -> Option<Effect> {
    let list = recipes(host);
    let (true, recipe) = find_recipe(host, &list, input, catalyst)? else { return None };
    if let Some(special) = special_of(&recipe.sprite)
        && let Some(nothing) = item_key(host, "minecraft:bedrock").and_then(|k| ItemStack::new(k, 1))
    {
        // update() never finishes these (day and night end on their own, below).
        return Some(Effect { output: nothing, tick_limit: i32::MAX, binding: false, special: Some(special) });
    }
    let output = recipe.output.clone()?;
    let binding = recipe.sprite == BINDING_SPRITE;
    Some(Effect { output, tick_limit: if binding { BINDING_TICKS } else { CRAFTING_TICKS }, binding, special: None })
}

/// AlchemyArrayRendererRegistry.getRenderer(world, input, catalyst): the circle of the recipe matched, fully or by
/// its base input alone, else the base array's.
fn sprite_for(host: &dyn Host, input: Option<&ItemStack>, catalyst: Option<&ItemStack>) -> String {
    let list = recipes(host);
    find_recipe(host, &list, input, catalyst).map_or_else(|| BASE_SPRITE.to_owned(), |(_, r)| r.sprite.clone())
}

// ---- In the world.

/// TileAlchemyArray.arrayEffect, per array: not saved, found again after a load.
static EFFECTS: Mutex<Option<HashMap<(String, Pos), Effect>>> = Mutex::new(None);

fn with_effects<T>(f: impl FnOnce(&mut HashMap<(String, Pos), Effect>) -> T) -> T {
    let mut guard = EFFECTS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

pub fn forget_world() {
    *EFFECTS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The array's state and the circle it shows, written into its tag.
fn store(nbt: &mut Compound, state: &ArrayState, sprite: &str) {
    state.write(nbt);
    set_s(nbt, "texture", sprite);
}

// BindingAlchemyCircleRenderer's circles (for the bolts' places).
const SWEEPS: f32 = 5.0;
const START: f32 = 50.0;
const SWEEP_TIME: f32 = 40.0;
const END: f32 = 300.0;

fn theta2() -> f32 {
    18.0 * std::f32::consts::PI / 180.0
}

fn arc_length() -> f32 {
    (2.0f32 * (2.0 * 2.0) - 2.0 * 2.0 * 2.0 * (2.0 * std::f32::consts::PI * 2.0 / 5.0).cos()).sqrt()
}

/// getAngle.
fn sweep_angle(craft_time: f32) -> f32 {
    let r_dp = craft_time / SWEEP_TIME * arc_length();
    let r_end = (r_dp * r_dp + 2.0 * 2.0 - 2.0 * r_dp * 2.0 * theta2().cos()).sqrt();
    ((2.0 * 2.0 + r_end * r_end - r_dp * r_dp) / (2.0 * r_end * 2.0)).acos()
}

/// getAngleOfCircle.
pub fn binding_angle(circle: i32, craft_time: f32) -> f32 {
    if !(0..=4).contains(&circle) {
        return 0.0;
    }
    let tau = 2.0 * std::f32::consts::PI;
    let mut angle = circle as f32 * tau / 5.0;
    let sweep = (craft_time - START) / SWEEP_TIME;
    if (0.0..SWEEPS).contains(&sweep) {
        let offset = sweep.trunc() * SWEEP_TIME + START;
        angle += tau * 2.0 / 5.0 * sweep.trunc() + sweep_angle(craft_time - offset);
    } else if sweep >= SWEEPS {
        angle += tau * 2.0 / 5.0 * SWEEPS + (craft_time - 5.0 * SWEEP_TIME - START) * tau * 2.0 / 5.0 / SWEEP_TIME;
    }
    angle
}

/// getDistanceOfCircle.
pub fn binding_distance(craft_time: f32) -> f32 {
    let sweep = (craft_time - START) / SWEEP_TIME;
    if (0.0..SWEEPS).contains(&sweep) {
        let offset = sweep.trunc() * SWEEP_TIME + START;
        let angle = sweep_angle(craft_time - offset);
        let theta_prime = std::f32::consts::PI - theta2() - angle;
        return 2.0 * theta2().sin() / theta_prime.sin();
    }
    if sweep >= SWEEPS && craft_time < END {
        return 2.0 - 2.0 * (craft_time - START - SWEEPS * SWEEP_TIME) / (END - START - SWEEPS * SWEEP_TIME);
    }
    if craft_time >= END {
        return 0.0;
    }
    2.0
}

/// TileAlchemyArray.tick on the server.
pub fn server_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let mut state = ArrayState::read(&fields.nbt);
    let key = (host.dimension().to_owned(), pos);
    let mut effect = with_effects(|m| m.get(&key).cloned());
    let (input, catalyst) = (fields.items.first().cloned().flatten(), fields.items.get(1).cloned().flatten());
    // AlchemyArrayEffectBinding.update: a visual bolt every 50 ticks from 50 to 250, where the circle then stands.
    let counter = state.active_counter;
    if state.is_active
        && effect.as_ref().is_some_and(|e| e.binding)
        && (50..=250).contains(&counter)
        && counter % 50 == 0
    {
        let circle = counter / 50 - 1;
        let (distance, angle) = (binding_distance(counter as f32), binding_angle(circle, counter as f32));
        let at = [f64::from(pos[0]) + f64::from(distance) * f64::from(angle.sin()), f64::from(pos[1]), f64::from(pos[2]) - f64::from(distance) * f64::from(angle.cos())];
        let _ = level.strike_lightning(host, at, true);
    }
    // The effect arrays' own work (their update and onEntityCollidedWithBlock).
    if state.is_active
        && let Some(e) = effect.as_mut()
        && let Some(special) = e.special.as_mut()
    {
        let glowstone = input.as_ref().map_or(0, |s| s.count() as i32) - 1;
        let second = catalyst.as_ref().map_or(0, |s| s.count() as i32) - 1;
        let night = matches!(*special, Special::Night(_));
        match special {
            Special::Day(start) | Special::Night(start) => {
                if counter == 100 {
                    *start = level.day_time(&*host);
                    state.do_drop_ingredients = false;
                }
                if counter > 100
                    && let (Some(begun), Some(now)) = (*start, level.day_time(&*host))
                {
                    let target = if night { (now + 11000) / 24000 * 24000 + 13000 } else { (now + 24000) / 24000 * 24000 };
                    let time = (target - begun) * i64::from(counter - 100) / 100 + begun;
                    let _ = level.set_clock_time(host, time.max(0));
                    if counter >= 200 {
                        let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5];
                        let _ = level.strike_lightning(host, centre, true);
                        with_effects(|m| m.remove(&key));
                        end_without_output(host, level, pos);
                        return;
                    }
                }
            }
            _ => {
                let special = *special;
                let rotation = state.rotation;
                inside(host, level, pos, |host, e| collide(host, e, special, rotation, glowstone, second));
            }
        }
    }
    let attempt = tick(&mut state, &mut effect, || effect_for(&*host, input.as_ref(), catalyst.as_ref()));
    with_effects(|m| match &effect {
        Some(e) => m.insert(key.clone(), e.clone()),
        None => m.remove(&key),
    });
    if let Attempt::Finished(output) = attempt {
        with_effects(|m| m.remove(&key));
        finish(host, level, pos, output);
        return;
    }
    let sprite = sprite_for(&*host, input.as_ref(), catalyst.as_ref());
    let changed_sprite = get_s(&fields.nbt, "texture") != sprite;
    store(&mut fields.nbt, &state, &sprite);
    if changed_sprite && let Some(entity) = host.block_entity(level, pos) {
        // A hopper changed the slots: the client's circle follows.
        let _ = entity.sync(host);
    }
}

/// What stands in the array: the entities touching its shape (1 to 15 across, a sixteenth high).
fn inside(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, mut act: impl FnMut(&mut dyn ServerHost, EntityRef)) {
    let lo = [f64::from(pos[0]) + 1.0 / 16.0, f64::from(pos[1]), f64::from(pos[2]) + 1.0 / 16.0];
    let hi = [f64::from(pos[0]) + 15.0 / 16.0, f64::from(pos[1]) + 1.0 / 16.0, f64::from(pos[2]) + 15.0 / 16.0];
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, lo, hi, &mut |e| {
        found.push(e);
        std::ops::ControlFlow::Continue(())
    });
    for e in found {
        act(host, e);
    }
}

/// The effect arrays' onEntityCollidedWithBlock.
fn collide(host: &mut dyn ServerHost, e: EntityRef, special: Special, rotation: i32, glowstone: i32, second: i32) {
    match special {
        Special::Movement => {
            let up = 0.5 + 0.05 * f64::from(glowstone);
            let speed = 1.5 + 0.15 * f64::from(second);
            let _ = e.reset_fall_distance(host);
            // The array's facing as its 2D value: south 0, west 1, north 2, east 3.
            let v = match rotation {
                0 => [0.0, up, speed],
                1 => [-speed, up, 0.0],
                2 => [0.0, up, -speed],
                _ => [speed, up, 0.0],
            };
            let _ = crate::util::set_synced_delta_movement(host, e, v);
        }
        Special::Updraft => {
            let up = 1.0 + 0.1 * f64::from(glowstone) + 0.05 * f64::from(second);
            let _ = e.reset_fall_distance(host);
            let _ = crate::util::set_synced_delta_movement(host, e, [0.0, up, 0.0]);
        }
        Special::Spike => {
            if host.living(e).is_some() {
                let _ = e.hurt(host, "minecraft:cactus", 2.0, None, None);
            }
        }
        Special::Bounce => {
            if e.is_shift_key_down(&*host).unwrap_or(false) {
                let _ = e.reset_fall_distance(host);
            } else if let Some(v) = e.delta_movement(&*host)
                && v[1] < 0.0
            {
                let k = if host.living(e).is_some() { 1.0 } else { 0.8 };
                let _ = crate::util::set_synced_delta_movement(host, e, [v[0], -v[1] * k, v[2]]);
                let _ = e.reset_fall_distance(host);
            }
        }
        Special::Day(_) | Special::Night(_) => {}
    }
}

/// Day and night at their end: one of each item used up and the array gone, the rest kept from dropping.
fn end_without_output(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = host.transaction(|host, tx| {
            for slot in 0..2 {
                let rest = match entity.item_slot(&*host, slot) {
                    Ok(Some(mut stack)) if stack.count() > 1 => stack.set_count(stack.count() - 1).ok().map(|_| stack),
                    _ => None,
                };
                if !matches!(entity.set_item_slot(host, tx, slot, rest), Ok(true)) {
                    return Err(());
                }
            }
            Ok(())
        });
    }
    if let Some(air) = host.block_state_id("minecraft:air") {
        let _ = level.set_block(host, pos, air, BlockUpdateFlags::from_bits_retain(3));
    }
}

/// The end of a craft (AlchemyArrayEffectCrafting.update then attemptCraft): the output at the middle, one of each
/// input used up and the array gone, its remaining items scattered (onRemove's dropItems).
fn finish(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, output: ItemStack) {
    let [x, y, z] = pos;
    let _ = level.spawn_item(host, f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5, output, 0);
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = host.transaction(|host, tx| {
            for slot in 0..2 {
                let rest = match entity.item_slot(&*host, slot) {
                    Ok(Some(mut stack)) if stack.count() > 1 => stack.set_count(stack.count() - 1).ok().map(|_| stack),
                    _ => None,
                };
                if !matches!(entity.set_item_slot(host, tx, slot, rest), Ok(true)) {
                    return Err(());
                }
            }
            Ok(())
        });
    }
    if let Some(air) = host.block_state_id("minecraft:air") {
        // setBlockAndUpdate: flags 3.
        let _ = level.set_block(host, pos, air, BlockUpdateFlags::from_bits_retain(3));
    }
}

/// BlockAlchemyArray.use: sneaking fails; with an item in hand, one goes into the first slot if it is empty, else
/// into the second, and the array tries to craft; the client is told (sendBlockUpdated).
pub fn use_on_array(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    let pos = click.pos;
    let Some(entity) = host.block_entity(level, pos) else { return InteractionResult::Fail };
    if p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return InteractionResult::Fail;
    }
    if crate::orbs::held(host, click.player, click.hand).is_some() {
        let first_empty = entity.item_slot(&*host, 0).ok().flatten().is_none();
        insert_item(host, click.player, entity, if first_empty { 0 } else { 1 });
        if !first_empty {
            attempt_at(host, level, pos, entity);
        }
    }
    if host.block_entity(level, pos).is_some() {
        let _ = entity.sync(host);
    }
    InteractionResult::Success
}

/// Utils.insertItemToTile with an item in the main hand: one of it into an empty `slot`.
fn insert_item(host: &mut dyn ServerHost, player: u128, entity: BlockEntityRef, slot: u32) {
    let Some(hand) = crate::orbs::held(host, player, Hand::Main) else { return };
    if entity.item_slot(&*host, slot).ok().flatten().is_some() {
        return;
    }
    let Some(one) = hand.clone().split(1).taken else { return };
    let selected = host.player(player).and_then(|p| p.selected_slot(&*host)).unwrap_or(0) as i32;
    let place = ItemPlace::PlayerSlot { player, slot: selected };
    let resource = ItemResource::of(&hand);
    let _ = host.transaction(|host, tx| {
        if place.extract(host, tx, &resource, 1) != Ok(1) {
            return Err(());
        }
        match entity.set_item_slot(host, tx, slot, Some(one)) {
            Ok(true) => Ok(()),
            _ => Err(()),
        }
    });
}

/// TileAlchemyArray.attemptCraft from a right click, outside the tick.
fn attempt_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, entity: BlockEntityRef) {
    let Some(nbt) = entity.data(&*host) else { return };
    let mut state = ArrayState::read(&nbt);
    let key = (host.dimension().to_owned(), pos);
    let mut effect = with_effects(|m| m.get(&key).cloned());
    let input = entity.item_slot(&*host, 0).ok().flatten();
    let catalyst = entity.item_slot(&*host, 1).ok().flatten();
    let attempt = attempt_craft(&mut state, &mut effect, || effect_for(&*host, input.as_ref(), catalyst.as_ref()));
    with_effects(|m| match &effect {
        Some(e) => m.insert(key.clone(), e.clone()),
        None => m.remove(&key),
    });
    if let Attempt::Finished(output) = attempt {
        with_effects(|m| m.remove(&key));
        finish(host, level, pos, output);
        return;
    }
    let mut tag = Compound::new();
    store(&mut tag, &state, &sprite_for(&*host, input.as_ref(), catalyst.as_ref()));
    let _ = entity.merge_data(host, tag);
}

/// What the client gets of an array (getUpdateTag): its state and the circle to draw.
pub fn update_tag(nbt: &Compound) -> Compound {
    let mut tag = Compound::new();
    store(&mut tag, &ArrayState::read(nbt), &get_s(nbt, "texture"));
    tag
}

/// ItemArcaneAshes.useOn on the server: an array drawn on the face clicked, where there is air, turned the way the
/// player looks, and the ashes worn by one.
pub fn use_ashes(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos, face: Pos) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let at = offset(pos, face);
    if !is_air(&*host, level, at) {
        return Some(InteractionResult::Fail);
    }
    let array = host.block_state_id(ARRAY)?;
    // setBlockAndUpdate: flags 3.
    if !matches!(level.set_block(host, at, array, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
        return Some(InteractionResult::Fail);
    }
    let yaw = p.entity().head_yaw(&*host).unwrap_or(0.0);
    if let Some(entity) = host.block_entity(level, at) {
        let state = ArrayState { rotation: rotation_from_yaw(yaw), ..ArrayState::default() };
        let mut tag = Compound::new();
        store(&mut tag, &state, BASE_SPRITE);
        let _ = entity.merge_data(host, tag);
        let _ = entity.sync(host);
    }
    // ItemStack.hurtAndBreak(1, player): not in creative.
    if !p.has_infinite_materials(&*host).unwrap_or(false) {
        let slot = if hand == Hand::Main { EquipmentSlot::MainHand } else { EquipmentSlot::OffHand };
        let _ = LivingRef::new(p.entity()).hurt_and_break(host, slot, 1);
    }
    Some(InteractionResult::Success)
}

/// ItemArcaneAshes.useOn as the client can tell it: SUCCESS where the array would go in air, else FAIL.
pub fn ashes_client_answer(host: &dyn ClientHost, player: u128, pos: Pos, face: Pos) -> Option<InteractionResult> {
    let level = host.player(player)?.level(host)?;
    Some(if is_air(host, level, offset(pos, face)) { InteractionResult::Success } else { InteractionResult::Fail })
}

/// Level.isEmptyBlock: air.
fn is_air(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    level.block_state(host, pos).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false))
}

// ---- The client: the counter between updates, and the circle.

/// Per array the client has seen: the counter and activity last sent, and the client's own count since.
#[derive(Clone, Copy)]
struct Seen {
    sent: (i32, bool),
    counter: i32,
}

static CLIENT: Mutex<Option<HashMap<Pos, Seen>>> = Mutex::new(None);

/// The client's tick of its copy of the array (Java's client tile ticks too): an active array counts on from the
/// counter the server last sent, the tick after an update included (the tag sets the counter, the tick adds one).
pub fn client_tick(pos: Pos, nbt: &Compound) {
    let sent = (get_i(nbt, "activeCounter"), get_b(nbt, "isActive"));
    let mut guard = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    let seen = map.entry(pos).or_insert(Seen { sent, counter: sent.0 });
    if seen.sent != sent {
        *seen = Seen { sent, counter: sent.0 };
    }
    if sent.1 {
        seen.counter += 1;
    }
}

/// RenderAlchemyArray.render with AlchemyArrayRenderer.renderAt: the circle, a square a block wide lying flat,
/// turned the way the array was drawn, rising, spinning and tilting as the craft goes on and shrinking away from
/// tick 150, full bright.
pub fn submit(pos: Pos, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let counter = CLIENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&pos).map(|s| s.counter))
        .unwrap_or_else(|| get_i(nbt, "activeCounter"));
    let craft_time = counter as f32 + draw.partial();
    let sprite = match get_s(nbt, "texture") {
        s if s.is_empty() => BASE_SPRITE.to_owned(),
        s => s,
    };
    let facing_yaw = (get_i(nbt, "direction") & 3) as f32 * 90.0;
    let size = size_modifier(craft_time);
    let secondary = secondary_rotation(craft_time);
    draw.push();
    draw.translate([0.5, 0.5, 0.5]);
    draw.translate([0.0, vertical_offset(craft_time), 0.0]);
    draw.rotate_about([0.0, 1.0, 0.0], -facing_yaw, [0.0; 3]);
    draw.rotate_about([0.0, 1.0, 0.0], rotation(craft_time), [0.0; 3]);
    draw.rotate_about([0.0, 0.0, -1.0], secondary, [0.0; 3]);
    draw.rotate_about([1.0, 0.0, 0.0], secondary * 0.45812, [0.0; 3]);
    draw.scale([size, size, size]);
    // RenderType.entityTranslucent at light 0xF000F0, culling off: both faces.
    draw.set_light(0x00F0_00F0);
    let (a, b) = (-0.5, 0.5);
    // RenderResizableQuadrilateral.renderSquare: the UP face at y = 0, v flipped.
    draw.quad(&sprite, [[a, 0.0, b], [a, 0.0, a], [b, 0.0, a], [b, 0.0, b]], [0.0, 0.0, 16.0, 16.0], 0xFF_FFFF);
    draw.quad(&sprite, [[b, 0.0, b], [b, 0.0, a], [a, 0.0, a], [a, 0.0, b]], [16.0, 0.0, 0.0, 16.0], 0xFF_FFFF);
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The output stands in for an `ItemStack`, which needs the game's item keys.
    fn crafting() -> Option<Effect<&'static str>> {
        Some(Effect { output: "divinationsigil", tick_limit: CRAFTING_TICKS, binding: false, special: None })
    }

    #[test]
    fn state_round_trips_under_javas_keys() {
        let s = ArrayState { is_active: true, active_counter: 37, rotation: 2, key: "k".into(), do_drop_ingredients: false };
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        assert_eq!(get_i(&nbt, "direction"), 2);
        assert_eq!(get_s(&nbt, "stringKey"), "k");
        assert_eq!(ArrayState::read(&nbt), s);
        // An empty key is saved as "empty"; an old array without doDropIngredients drops them.
        let mut nbt = Compound::new();
        ArrayState::default().write(&mut nbt);
        assert_eq!(get_s(&nbt, "stringKey"), "empty");
        assert!(ArrayState::read(&Compound::new()).do_drop_ingredients);
    }

    #[test]
    fn an_idle_array_does_nothing_until_used() {
        let mut s = ArrayState::default();
        let mut e = None::<Effect<()>>;
        // tick() never looks for a recipe while the array is not active.
        assert_eq!(tick(&mut s, &mut e, || panic!("no lookup while idle")), Attempt::NoEffect);
        assert_eq!(s.active_counter, 0);
    }

    #[test]
    fn a_craft_takes_two_hundred_ticks() {
        let mut s = ArrayState::default();
        let mut e = None;
        // BlockAlchemyArray.use: the second item in, attemptCraft.
        assert_eq!(attempt_craft(&mut s, &mut e, crafting), Attempt::Running);
        assert!(s.is_active);
        let mut ticks = 0;
        loop {
            match tick(&mut s, &mut e, || panic!("the effect is kept")) {
                Attempt::Running => ticks += 1,
                Attempt::Finished(out) => {
                    assert_eq!(out, "divinationsigil");
                    break;
                }
                Attempt::NoEffect => panic!("stopped"),
            }
        }
        // Counted 0..199, finished on the tick the counter reached 200.
        assert_eq!(ticks, 200);
        assert!(!s.is_active);
        assert_eq!(s.active_counter, 0);
        assert!(e.is_none());
    }

    #[test]
    fn no_recipe_stops_the_array() {
        let mut s = ArrayState { is_active: true, active_counter: 12, ..ArrayState::default() };
        let mut e = None::<Effect<()>>;
        assert_eq!(tick(&mut s, &mut e, || None), Attempt::NoEffect);
        assert_eq!((s.is_active, s.active_counter, s.key.as_str()), (false, 0, "empty"));
    }

    #[test]
    fn a_loaded_array_finds_its_effect_again() {
        // Saved mid-craft: the effect is not saved, the counter is.
        let mut s = ArrayState { is_active: true, active_counter: 150, ..ArrayState::default() };
        let mut e = None;
        assert_eq!(tick(&mut s, &mut e, crafting), Attempt::Running);
        assert_eq!(s.active_counter, 151);
        assert!(e.is_some());
    }

    #[test]
    fn rotation_from_the_players_yaw() {
        // Direction.fromYRot: south 0, west 90, north 180, east 270.
        assert_eq!(rotation_from_yaw(0.0), 0);
        assert_eq!(rotation_from_yaw(44.9), 0);
        assert_eq!(rotation_from_yaw(45.0), 1);
        assert_eq!(rotation_from_yaw(180.0), 2);
        assert_eq!(rotation_from_yaw(-90.0), 3);
        assert_eq!(rotation_from_yaw(-180.0), 2);
        assert_eq!(rotation_from_yaw(359.0), 0);
    }

    #[test]
    fn the_circles_motion() {
        assert_eq!(vertical_offset(0.0), -0.4);
        assert_eq!(vertical_offset(5.0), -0.4);
        assert!((vertical_offset(22.5) - (-0.35)).abs() < 1e-6);
        assert_eq!(vertical_offset(41.0), 0.0);
        assert_eq!(rotation(1.0), 0.0);
        assert_eq!(rotation(6.0), 8.0);
        assert_eq!(secondary_rotation(49.0), 0.0);
        assert_eq!(size_modifier(149.0), 1.0);
        assert_eq!(size_modifier(175.0), 0.5);
        assert_eq!(size_modifier(200.0), 0.0);
    }

    #[test]
    fn recipe_textures_as_sprites() {
        assert_eq!(sprite_of("bloodmagic:textures/models/alchemyarrays/watersigil.png"), "bloodmagic:models/alchemyarrays/watersigil");
    }

    #[test]
    fn the_client_counts_between_updates() {
        let pos = [9, 64, -3];
        let mut nbt = Compound::new();
        ArrayState { is_active: true, active_counter: 4, ..ArrayState::default() }.write(&mut nbt);
        client_tick(pos, &nbt);
        client_tick(pos, &nbt);
        client_tick(pos, &nbt);
        let seen = CLIENT.lock().unwrap().as_ref().unwrap()[&pos];
        assert_eq!(seen.counter, 7);
        // A new update from the server starts again from what it says.
        ArrayState { is_active: true, active_counter: 30, ..ArrayState::default() }.write(&mut nbt);
        client_tick(pos, &nbt);
        assert_eq!(CLIENT.lock().unwrap().as_ref().unwrap()[&pos].counter, 31);
    }
}
