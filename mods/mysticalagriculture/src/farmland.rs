//! The game-side glue for [`farm_rules`]: the essence farmland's random tick and trample answer, the essence's
//! farmland conversion, and the `mysticalagriculture:farmland_till` crafting kind.
//!
//! The till kind cannot resolve ids while it decodes or matches, and its remainder callback has no host to read a
//! hoe's durability, so [`on_tags_updated`] fills a [`Lookup`] (every item's id and durability, every item tag's key)
//! each time the tags are published, before any craft. A recipe naming an id or tag nobody has never matches.
use crate::farm_rules::{self, Choice, Conversion, Soil};
use crate::{seam, support};
use mod_api::serde_json::{self, Map, Value, json};
use mod_api::{
    BlockMetadata, BlockPart, BlockState, BlockUpdateFlags, CraftingGrid, CraftingRecipeKind,
    CraftingRemainders, FarmlandTrampleEvent, Flow, FluidKey, Host, HostBlockStates, HostSide,
    Identifier, InteractionResult, ItemKey, ItemPart, ItemResource, ItemStack, LevelRef,
    LevelWriteHost, LivingRef, LoopContext, RandomTickEvent, Registrar, ReloadContext, ServerHost,
    SoundSource, Tag, TagKey, UseOnEvent,
};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// The crafting kind's serializer id, a till recipe file's `type`.
const TILL: &str = "farmland_till";
/// `SoundEvents.SAND_BREAK`, which a conversion plays.
const CONVERT_SOUND: &str = "minecraft:block.sand.break";
/// `FarmlandBlock.MOISTURE`.
const MOISTURE: &str = "moisture";

/// What the hooks compare, resolved once in [`register`].
struct Keys {
    water: TagKey<FluidKey>,
    hoes: TagKey<ItemKey>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// Attach each shipped tier's farmland tick and essence conversion, and the till kind.
pub(crate) fn register(r: &mut dyn Registrar) {
    let keys = Keys {
        water: r.tag_key("minecraft:water").typed(),
        hoes: r.tag_key("minecraft:hoes").typed(),
    };
    let _ = KEYS.set(keys);
    for tier in seam::shipped_tiers() {
        let farmland = r.block_key(tier.farmland);
        r.block_part(farmland, Farmland);
        let essence = r.item_key(tier.essence);
        r.item_part(essence, Essence { tier: tier.level });
    }
    r.register_crafting_recipe_serializer(TILL, FarmlandTill);
}

/// A landing on farmland: an essence farmland of any tier the game has is never trampled (`InfusedFarmlandBlock.fallOn`
/// only takes the fall damage, which the game deals either way).
pub(crate) fn on_trample(host: &mut dyn ServerHost, event: &mut FarmlandTrampleEvent) -> Flow {
    let block = event.state.block();
    let essence = seam::TIERS
        .iter()
        .any(|tier| host.block_key(tier.farmland) == Some(block));
    if essence {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

/// The tags were published (a world's data load, `/reload`, or a client receiving its server's tags): rebuild the till
/// kind's [`Lookup`] from this generation.
pub(crate) fn on_tags_updated(context: &dyn ReloadContext) {
    let lookup = Arc::new(Lookup::read(context));
    if let Ok(mut current) = LOOKUP.write() {
        *current = Some(lookup);
    }
}

/// The essence farmland's own Part: `InfusedFarmlandBlock.randomTick`.
struct Farmland;

#[mod_api::sunrise_part]
impl BlockPart for Farmland {
    /// Moisten near water or rain, else dry one step; the template's own tick (which dries to dirt) never runs.
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let Some(keys) = KEYS.get() else {
            return Flow::Cancel;
        };
        let Some(moisture) = moisture(&level.block_states(), event.state) else {
            return Flow::Cancel;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let near_water = farm_rules::water_scan(pos).any(|pos| {
            level
                .fluid_state(pos)
                .is_some_and(|fluid| fluid.is_in_tag(level.tags(), keys.water) == Some(true))
        });
        let raining = level.is_raining_at([pos[0], pos[1] + 1, pos[2]]);
        if let Some(next) = farm_rules::farmland_tick(moisture, near_water, raining) {
            // A refused write leaves the farmland as it was, as a failed `setBlock` does.
            let _ = level.set_block_property(
                pos,
                MOISTURE,
                &next.to_string(),
                BlockUpdateFlags::CLIENTS,
            );
        }
        Flow::Cancel
    }
}

/// A farmland state's moisture, 0 through [`farm_rules::MAX_MOISTURE`].
fn moisture(states: &impl BlockMetadata, state: BlockState) -> Option<u8> {
    states.property(state, MOISTURE).ok()??.parse().ok()
}

/// An essence's own Part: `EssenceItem.useOn`, which is `FarmlandConverter.convert`.
struct Essence {
    tier: u8,
}

#[mod_api::sunrise_part]
impl ItemPart for Essence {
    /// On farmland the essence converts, both sides answer Success and the server writes; elsewhere it passes.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(client) => {
                target(client, event, self.tier)?;
                Some(InteractionResult::Success)
            }
            HostSide::Server(server) => {
                let target = target(server, event, self.tier)?;
                convert(server, event, target);
                Some(InteractionResult::Success)
            }
        }
    }
}

/// The block an essence is used on, when it converts.
struct Target {
    level: LevelRef,
    state: BlockState,
    conversion: Conversion,
}

/// The clicked block and what the essence does to it, read the same way on both sides.
fn target(host: &dyn Host, event: &UseOnEvent<'_>, tier: u8) -> Option<Target> {
    let level = host.player(event.player)?.level(host)?;
    let state = level.block_state(host, event.pos)?;
    let states = host.block_states();
    let soil = Soil::from_block(states.name(state.block()).ok()?);
    let conversion = farm_rules::convert(tier, soil)?;
    Some(Target {
        level,
        state,
        conversion,
    })
}

/// `FarmlandConverter.convert` on the server: the new farmland with the old moisture, the sand sound, one essence
/// spent (none for a player with infinite materials, as vanilla restores the count), then the old essence's roll.
fn convert(host: &mut dyn ServerHost, event: &UseOnEvent<'_>, target: Target) {
    let Target {
        level,
        state,
        conversion,
    } = target;
    let Some(farmland) = seam::Tier::by_level(conversion.to_tier) else {
        return;
    };
    let Some(converted) = converted_state(host, farmland.farmland, state) else {
        return;
    };
    let pos = event.pos;
    if !matches!(
        level.set_block(
            host,
            pos,
            converted,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
        ),
        Ok(true)
    ) {
        return;
    }
    let centre = pos.map(|c| f64::from(c) + 0.5);
    level.play_sound(
        host,
        CONVERT_SOUND,
        centre,
        SoundSource::Blocks,
        1.0,
        1.0,
        None,
    );
    if let Some(player) = host.player(event.player)
        && player.has_infinite_materials(host) != Some(true)
    {
        // The hand write refuses only for a stale player, who has nothing left to spend.
        let _ = LivingRef::new(player.entity()).set_hand_item(
            host,
            event.hand,
            event.stack.clone().shrink(1),
        );
    }
    let Some(old) = conversion
        .pop_old_essence_roll
        .and_then(seam::Tier::by_level)
    else {
        return;
    };
    if farm_rules::pops_old_essence(support::next_f64())
        && let Some(essence) = essence_key(host, old)
    {
        // A refused pop (the `block_drops` rule off, a mod keeping it out) drops nothing, as upstream's would.
        let _ = level.pop_resource(host, [pos[0], pos[1] + 1, pos[2]], ItemStack::of(essence));
    }
}

/// The default state of `farmland` carrying `old`'s moisture.
fn converted_state(host: &dyn Host, farmland: &str, old: BlockState) -> Option<BlockState> {
    let states = host.block_states();
    let block = states.key(farmland)?;
    let fresh = states.default_state(block).ok()?;
    match states.property(old, MOISTURE).ok()? {
        Some(moisture) => states.with(fresh, MOISTURE, moisture).ok(),
        None => Some(fresh),
    }
}

/// The essence item of `tier`, when the game has it.
fn essence_key(host: &dyn Host, tier: seam::Tier) -> Option<ItemKey> {
    let id = Identifier::parse(tier.essence).ok()?;
    host.item_key(&id)
}

/// What the till kind reads instead of resolving ids: one tag generation's view, rebuilt by [`on_tags_updated`].
#[derive(Default)]
struct Lookup {
    /// Every item, by id.
    items: HashMap<String, ItemKey>,
    /// Every bound item tag, by id.
    tags: HashMap<String, TagKey<ItemKey>>,
    /// The default durability of every item that is damageable by default.
    max_damage: HashMap<ItemKey, u32>,
}

static LOOKUP: RwLock<Option<Arc<Lookup>>> = RwLock::new(None);

impl Lookup {
    fn read(context: &dyn ReloadContext) -> Self {
        let mut lookup = Self::default();
        for item in context.item_keys() {
            if let Some(id) = context.item_key_id(item) {
                lookup.items.insert(id.to_owned(), item);
            }
            let unbreakable = context
                .item_default_component(item, "minecraft:unbreakable")
                .is_some();
            if let Some(max) = context.max_damage(item).filter(|&max| max > 0)
                && !unbreakable
            {
                lookup.max_damage.insert(item, max);
            }
        }
        let tags = context.tags();
        for id in tags.item_tag_names().unwrap_or_default() {
            if let Some(key) = tags.key(&id) {
                lookup.tags.insert(id.as_str().to_owned(), key.typed());
            }
        }
        lookup
    }

    /// The published lookup, or `None` before the first tags arrive.
    fn current() -> Option<Arc<Self>> {
        LOOKUP.read().ok()?.clone()
    }

    /// Whether `item` is one of `choices` (`Ingredient.test` over a holder set).
    fn accepts(&self, context: &dyn LoopContext, choices: &[Choice], item: ItemKey) -> bool {
        choices.iter().any(|choice| match choice {
            Choice::Item(id) => self.items.get(id) == Some(&item),
            Choice::Tag(id) => self
                .tags
                .get(id)
                .is_some_and(|&tag| context.is_in_tag(item, tag) == Some(true)),
        })
    }

    /// `stack`'s maximum damage when it is damageable (`ItemStack.isDamageableItem`): its own components first, then
    /// its item's defaults.
    fn max_damage_of(&self, stack: &ItemStack) -> Option<u32> {
        let resource = ItemResource::of(stack);
        let own = |id: &str| mod_api::ComponentId::new(id).and_then(|id| resource.component(&id));
        let own_max = match own("minecraft:max_damage") {
            Some(Tag::Int(max)) => Some(i64::from(max)),
            _ => None,
        };
        farm_rules::hoe_max_damage(
            own("minecraft:unbreakable").is_some(),
            own_max,
            self.max_damage.get(&stack.item()).copied(),
        )
    }
}

/// One decoded till recipe (`FarmlandTillRecipe`'s codec: `ingredients` and `result`, plus the optional `group`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct TillRecipe {
    group: Option<String>,
    ingredients: Vec<Vec<Choice>>,
    result: String,
    count: u32,
}

impl TillRecipe {
    fn decode(json: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let object = value.as_object().ok_or("recipe is not an object")?;
        let group = match object.get("group") {
            None => None,
            Some(Value::String(group)) => Some(group.clone()),
            Some(_) => return Err("group is not a string".into()),
        };
        let ingredients = object
            .get("ingredients")
            .and_then(Value::as_array)
            .ok_or("recipe has no ingredients list")?;
        if ingredients.is_empty() {
            return Err("No ingredients for shapeless recipe".into());
        }
        if ingredients.len() > farm_rules::MAX_INGREDIENTS {
            return Err(format!(
                "Too many ingredients for shapeless recipe. The maximum is: {}",
                farm_rules::MAX_INGREDIENTS
            ));
        }
        let ingredients = ingredients
            .iter()
            .map(ingredient)
            .collect::<Result<_, _>>()?;
        let (result, count) = result(object.get("result").ok_or("recipe has no result")?)?;
        Ok(Self {
            group,
            ingredients,
            result,
            count,
        })
    }

    fn encode(&self) -> String {
        let ingredients: Vec<Value> = self
            .ingredients
            .iter()
            .map(|choices| match choices.as_slice() {
                [one] => Value::String(one.text()),
                many => Value::Array(many.iter().map(|c| Value::String(c.text())).collect()),
            })
            .collect();
        let mut object = Map::new();
        if let Some(group) = &self.group {
            object.insert("group".into(), json!(group));
        }
        object.insert("ingredients".into(), Value::Array(ingredients));
        object.insert(
            "result".into(),
            json!({ "id": self.result, "count": self.count }),
        );
        Value::Object(object).to_string()
    }
}

/// An ingredient: an item id, a `#tag`, or a list of item ids. Custom (object) ingredients are refused.
fn ingredient(json: &Value) -> Result<Vec<Choice>, String> {
    match json {
        Value::String(text) => Ok(vec![Choice::parse(text)?]),
        Value::Array(items) if !items.is_empty() => items
            .iter()
            .map(|item| match item.as_str().map(Choice::parse) {
                Some(Ok(choice @ Choice::Item(_))) => Ok(choice),
                Some(Ok(Choice::Tag(_))) => {
                    Err("an ingredient list holds item ids, not tags".into())
                }
                Some(Err(error)) => Err(error),
                None => Err("an ingredient list holds item ids".into()),
            })
            .collect(),
        Value::Array(_) => Err("an ingredient list is empty".into()),
        _ => Err("an ingredient is an item id, a #tag or a list of item ids".into()),
    }
}

/// `ItemStackTemplate`: `id` and a `count` of 1 through 99 (default 1). Components are not supported.
fn result(json: &Value) -> Result<(String, u32), String> {
    let object = json.as_object().ok_or("result is not an object")?;
    if object.contains_key("components") {
        return Err("result components are not supported".into());
    }
    let id = match object.get("id").and_then(Value::as_str).map(Choice::parse) {
        Some(Ok(Choice::Item(id))) => id,
        Some(Ok(Choice::Tag(_))) => return Err("result id is a tag".into()),
        Some(Err(error)) => return Err(error),
        None => return Err("result has no id".into()),
    };
    let count = match object.get("count") {
        None => 1,
        Some(count) => count
            .as_u64()
            .and_then(|count| u32::try_from(count).ok())
            .filter(|count| (1..=99).contains(count))
            .ok_or("result count is not 1 through 99")?,
    };
    Ok((id, count))
}

/// `mysticalagriculture:farmland_till` (`FarmlandTillRecipe`): a shapeless recipe whose hoes come back worn.
struct FarmlandTill;

impl FarmlandTill {
    fn matches_grid(context: &dyn LoopContext, recipe: &TillRecipe, grid: &CraftingGrid) -> bool {
        let Some(lookup) = Lookup::current() else {
            return false;
        };
        let inputs: Vec<ItemKey> = grid.cells.iter().flatten().map(ItemStack::item).collect();
        farm_rules::shapeless_match(inputs.len(), recipe.ingredients.len(), |input, slot| {
            lookup.accepts(context, &recipe.ingredients[slot], inputs[input])
        })
    }
}

impl CraftingRecipeKind for FarmlandTill {
    type Value = TillRecipe;

    fn decode(&self, json: &str) -> Result<TillRecipe, String> {
        TillRecipe::decode(json)
    }

    fn write(&self, value: &TillRecipe) -> Result<String, String> {
        Ok(value.encode())
    }

    fn matches(&self, context: &dyn LoopContext, value: &TillRecipe, grid: CraftingGrid) -> bool {
        Self::matches_grid(context, value, &grid)
    }

    fn assemble(
        &self,
        context: &dyn LoopContext,
        value: &TillRecipe,
        grid: CraftingGrid,
    ) -> Option<ItemStack> {
        if !Self::matches_grid(context, value, &grid) {
            return None;
        }
        let item = *Lookup::current()?.items.get(&value.result)?;
        ItemStack::new(item, value.count)
    }

    /// The default remainders, except that every hoe (`#minecraft:hoes`) comes back with one more damage, gone once
    /// that reaches its maximum; a hoe that cannot be damaged comes back as it was.
    fn remaining_items(
        &self,
        context: &dyn CraftingRemainders,
        _: &TillRecipe,
        grid: CraftingGrid,
    ) -> Option<Vec<Option<ItemStack>>> {
        let hoes = KEYS.get()?.hoes;
        let lookup = Lookup::current()?;
        let remainders = grid
            .cells
            .iter()
            .zip(0u32..)
            .map(|(cell, index)| match cell {
                Some(stack) if context.is_in_tag(stack.item(), hoes) == Some(true) => {
                    worn_hoe(stack, lookup.max_damage_of(stack))
                }
                _ => context.default_remainder(index),
            })
            .collect();
        Some(remainders)
    }
}

/// The hoe a till craft leaves: one more damage while under `max`, nothing at it, unchanged with no `max`.
fn worn_hoe(hoe: &ItemStack, max: Option<u32>) -> Option<ItemStack> {
    let Some(max) = max else {
        return Some(hoe.clone());
    };
    let damage = farm_rules::till_remainder(hoe.damage(), max)?;
    let mut worn = hoe.clone();
    worn.set_damage(damage);
    Some(worn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upstream(ingredients: &[&str], result: &str) -> String {
        json!({
            "group": "mysticalagriculture:farmland_till",
            "ingredients": ingredients,
            "result": { "id": result, "count": 1 },
        })
        .to_string()
    }

    #[test]
    fn the_carried_till_recipes_decode() {
        let plain = TillRecipe::decode(&upstream(
            &["#minecraft:hoes", "minecraft:dirt"],
            "minecraft:farmland",
        ))
        .unwrap();
        assert_eq!(
            plain,
            TillRecipe {
                group: Some("mysticalagriculture:farmland_till".into()),
                ingredients: vec![
                    vec![Choice::Tag("minecraft:hoes".into())],
                    vec![Choice::Item("minecraft:dirt".into())],
                ],
                result: "minecraft:farmland".into(),
                count: 1,
            }
        );
        let inferium = TillRecipe::decode(&upstream(
            &[
                "#minecraft:hoes",
                "mysticalagriculture:inferium_essence",
                "minecraft:dirt",
            ],
            "mysticalagriculture:inferium_farmland",
        ))
        .unwrap();
        assert_eq!(inferium.ingredients.len(), 3);
        assert_eq!(inferium.result, seam::TIERS[0].farmland);
    }

    #[test]
    fn the_upstream_insanium_till_recipe_decodes_with_foreign_ids_and_no_count() {
        let text = r##"{
  "type": "mysticalagriculture:farmland_till",
  "group": "mysticalagriculture:farmland_till",
  "ingredients": [
    "#minecraft:hoes",
    "mysticalagradditions:insanium_essence",
    "minecraft:dirt"
  ],
  "result": {
    "id": "mysticalagradditions:insanium_farmland"
  }
}"##;
        let recipe = TillRecipe::decode(text).unwrap();
        assert_eq!(
            recipe,
            TillRecipe {
                group: Some("mysticalagriculture:farmland_till".into()),
                ingredients: vec![
                    vec![Choice::Tag("minecraft:hoes".into())],
                    vec![Choice::Item("mysticalagradditions:insanium_essence".into())],
                    vec![Choice::Item("minecraft:dirt".into())],
                ],
                result: "mysticalagradditions:insanium_farmland".into(),
                count: 1,
            }
        );
    }

    #[test]
    fn write_gives_back_what_decode_reads() {
        for json in [
            upstream(&["#minecraft:hoes", "minecraft:dirt"], "minecraft:farmland"),
            json!({ "ingredients": [["minecraft:dirt", "minecraft:coarse_dirt"], "#minecraft:hoes"],
                    "result": { "id": "minecraft:farmland", "count": 2 } })
            .to_string(),
        ] {
            let recipe = TillRecipe::decode(&json).unwrap();
            assert_eq!(TillRecipe::decode(&recipe.encode()), Ok(recipe));
        }
    }

    #[test]
    fn a_result_count_defaults_to_one_and_stays_in_range() {
        let decode = |result: Value| {
            TillRecipe::decode(
                &json!({ "ingredients": ["minecraft:dirt"], "result": result }).to_string(),
            )
        };
        assert_eq!(
            decode(json!({ "id": "minecraft:farmland" })).map(|r| r.count),
            Ok(1)
        );
        assert_eq!(
            decode(json!({ "id": "minecraft:farmland", "count": 99 })).map(|r| r.count),
            Ok(99)
        );
        for bad in [
            json!({ "id": "minecraft:farmland", "count": 0 }),
            json!({ "id": "minecraft:farmland", "count": 100 }),
            json!({ "id": "#minecraft:hoes" }),
            json!({ "count": 1 }),
            json!({ "id": "minecraft:farmland", "components": {} }),
            json!("minecraft:farmland"),
        ] {
            assert!(decode(bad.clone()).is_err(), "{bad} decoded");
        }
    }

    #[test]
    fn malformed_ingredient_lists_are_refused() {
        let decode = |ingredients: Value| {
            TillRecipe::decode(
                &json!({ "ingredients": ingredients, "result": { "id": "minecraft:farmland" } })
                    .to_string(),
            )
        };
        assert!(decode(json!([])).is_err());
        assert!(decode(json!(vec!["minecraft:dirt"; 10])).is_err());
        assert!(decode(json!(vec!["minecraft:dirt"; 9])).is_ok());
        for bad in [
            json!([{ "item": "minecraft:dirt" }]),
            json!([["#minecraft:hoes"]]),
            json!([[]]),
            json!([1]),
            json!(["Minecraft:Dirt"]),
            json!("minecraft:dirt"),
        ] {
            assert!(decode(bad.clone()).is_err(), "{bad} decoded");
        }
        assert!(TillRecipe::decode(r#"{"result":{"id":"minecraft:farmland"}}"#).is_err());
        assert!(TillRecipe::decode("[]").is_err());
        assert!(
            TillRecipe::decode(
                r#"{"group":1,"ingredients":["minecraft:dirt"],"result":{"id":"minecraft:farmland"}}"#
            )
            .is_err()
        );
    }
}
