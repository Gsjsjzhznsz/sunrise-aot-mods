//! `ItemFracturedOre`, `FracturedOreRenderer`, and the `Config.fractured` branch of `LudicrousEvents.extraLuck`.
//!
//! When `config/avaritia.toml` sets `fractured = true` (off by default, as in Java), mining an ore block in `#c:ores`
//! with the World Breaker whose drop is the block's own item (in 26.3: Ancient Debris, silk-touched vanilla ores, or
//! any modded `#c:ores` block that drops itself; vanilla iron/gold/copper ores drop raw ore items which `extraLuck`
//! already multiplies ×4) turns that drop into `count * (mult + 1)` (= `count * 5`, capped at stack size)
//! `avaritia:fractured_ore` items carrying `minecraft:custom_data: {"ore": "<item_id>"}`.
//!
//! The item uses the source ore's name and, for vanilla ores, its block texture inside the fracture silhouette.
//! Other tagged stacks use a tint, and untagged stacks display "Unknown Fractured Ore" with a question mark.
//! It smelts or blasts into the source ore's ingot or gem via the `avaritia:fractured_ore` custom ingredient kind.

use crate::config;
use crate::gear::{java, CustomData};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub(crate) const ITEM: &str = "avaritia:fractured_ore";
pub(crate) const ORE_KEY: &str = "ore";
pub(crate) const TINT_SOURCE_ID: &str = "avaritia:fractured_ore";
const ORE_PROPERTY_ID: &str = "avaritia:fractured_ore_type";
pub(crate) const KNOWN_PROPERTY_ID: &str = "avaritia:fractured_ore_known";
pub(crate) const INGREDIENT_KIND: &str = "avaritia:fractured_ore";

struct Keys {
    fractured_ore: ItemKey,
    ores_block: TagKey<BlockKey>,
    ores_item: TagKey<ItemKey>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// `block -> (block's own ItemKey, item's string id)`. `block_drops`' `&dyn LevelHost` cannot query `block_item` or
/// item ids directly, so this is populated once from a full host (`cache_blocks`).
static BLOCK_ITEMS: Mutex<Option<HashMap<BlockKey, (ItemKey, String)>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let fractured_ore = r.item_key(ITEM);
    let _ = KEYS.set(Keys {
        fractured_ore,
        ores_block: r.tag_key("c:ores").typed(),
        ores_item: r.tag_key("c:ores").typed(),
    });
    r.item_part(fractured_ore, FracturedOreItem);
    if let Some(id) = Identifier::parse_namespaced(INGREDIENT_KIND) {
        r.register_holder_set_type(&id, FracturedOreItems);
    }
}

/// The ingredient kind read as an item holder set: the Fractured Ore item, whatever its ore. Sunrise's loot loader reads
/// every `minecraft:smelting` ingredient as a holder set (for `furnace_smelt`), and a world refused to load with these
/// recipes on (`smelting[0].ingredient: item set type "avaritia:fractured_ore" is not read`). Recipes still match
/// through [`ingredient`]'s predicate.
struct FracturedOreItems;

impl HolderSetKind for FracturedOreItems {
    type Config = ();

    fn decode(&self, _data: &DatapackValue) -> Result<(), HolderSetError> {
        Ok(())
    }

    fn resolve(&self, _config: &(), lookup: &dyn HolderSetLookup) -> Result<Vec<Identifier>, HolderSetError> {
        Ok(Identifier::parse_namespaced(ITEM)
            .filter(|id| lookup.registry().to_string() == "minecraft:item" && lookup.contains_entry(id))
            .into_iter()
            .collect())
    }
}

pub(crate) fn cache_blocks(host: &dyn Host) {
    let mut cache = lock(&BLOCK_ITEMS);
    if cache.is_some() {
        return;
    }
    let mut map = HashMap::new();
    for item_key in host.item_keys() {
        if let Some(block_key) = host.item_block(item_key)
            && let Some(id) = item_key.id(host)
        {
            map.insert(block_key, (item_key, id.to_owned()));
        }
    }
    *cache = Some(map);
}

/// Hook called from `gear::tools::block_drops` for rock-block `ItemBlock` drops mined by the World Breaker.
/// Mirrors `LudicrousEvents.extraLuck` (`Config.fractured && drop.getItem() == Item.getItemFromBlock(event.block)`).
pub(crate) fn try_fracture(
    host: &dyn LevelHost,
    block: BlockKey,
    stack: &ItemStack,
    max_stack: u32,
    mult: u32,
) -> Option<ItemStack> {
    if !config::current().fractured {
        return None;
    }
    let k = KEYS.get()?;
    let cache = lock(&BLOCK_ITEMS);
    let (block_item, ore_id) = cache.as_ref()?.get(&block)?;
    if stack.item() != *block_item {
        return None;
    }
    let in_ores = host.tags().block_in_tag(block, k.ores_block).unwrap_or(false)
        || host.tags().is_in_tag(stack.item(), k.ores_item).unwrap_or(false);
    if !in_ores || !is_fracturable_ore_id(ore_id) {
        return None;
    }
    let mut out = ItemStack::of(k.fractured_ore);
    let _ = out.set(&CustomData, make_ore_custom_data(ore_id));
    let count = fractured_count(stack.count(), max_stack, mult);
    let _ = out.set_count(count);
    Some(out)
}

pub(crate) struct FracturedOreItem;

#[mod_api::sunrise_part]
impl ItemPart for FracturedOreItem {
    /// `ItemFracturedOre.getItemStackDisplayName`: `"Fractured " + ore display name`, else the base lang key
    /// (`"Unknown Fractured Ore"`).
    fn item_name(&self, _cx: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        let Some(data) = event.stack.get(&CustomData) else { return };
        let Some(ore_id) = extract_ore_id(&data) else { return };
        let Some(ore_key) = ore_translation_key(&ore_id) else { return };
        let mut root = Text::literal("");
        root.children.push(Text::translate("item.avaritia.fractured_ore.prefix", Vec::new()));
        root.children.push(Text::literal(" "));
        root.children.push(Text::translate(&ore_key, Vec::new()));
        *event.name = Some(root);
    }
}

/// Selects the generated model for a stored ore ID, including IDs on existing Java-style stacks.
pub(crate) fn register_select_property(event: &mut RegisterSelectItemModelPropertyEvent<'_>) {
    event.register(Identifier::parse(ORE_PROPERTY_ID).unwrap(), |_| {
        Ok((decode_ore_case, |_: &dyn ClientHost, input: &ItemModelPropertyInput<'_>| {
            input.stack.get(&CustomData).and_then(|data| extract_ore_id(&data))
        }))
    });
}

fn decode_ore_case(when: &Tag) -> Result<String, String> {
    if let Tag::String(value) = when {
        let id = value.to_string_lossy();
        if Identifier::parse_namespaced(&id).is_some() {
            return Ok(id);
        }
    }
    Err("expected a namespaced ore ID".into())
}

/// Tints the fallback model by its stored ore ID.
pub(crate) fn register_tint_source(event: &mut RegisterItemTintSourcesEvent<'_>) {
    let Ok(id) = Identifier::parse(TINT_SOURCE_ID) else { return };
    event.register(id, |_config| {
        Ok(|_host: &dyn ClientHost, input: &ItemTintInput<'_>| {
            let ore_id = input.stack.get(&CustomData).and_then(|c| extract_ore_id(&c));
            ore_tint_argb(ore_id.as_deref())
        })
    });
}

/// `Hooks::item_model_property`: `avaritia:fractured_ore_known` selects the tinted ore model vs the `unknown` overlay.
pub(crate) fn item_model_property(event: &mut ItemModelPropertyEvent<'_>) {
    if event.property != KNOWN_PROPERTY_ID {
        return;
    }
    event.value = event.stack.get(&CustomData).and_then(|c| extract_ore_id(&c)).is_some();
}

/// `Hooks::ingredient`: `{"type": "avaritia:fractured_ore", "ore": "<ore_id>"}` for furnace & blast-furnace smelting.
pub(crate) fn ingredient(event: &mut IngredientEvent<'_>) -> Option<IngredientDefinition> {
    if event.kind != INGREDIENT_KIND {
        return None;
    }
    let expected = match event.data.get(&java(ORE_KEY))? {
        Tag::String(s) => s.to_string_lossy(),
        _ => return None,
    };
    if expected.is_empty() {
        return None;
    }
    Some(IngredientDefinition::new(vec![ITEM.to_owned()], move |_, stack| {
        matches_ingredient(&expected, stack.stored_component("minecraft:custom_data"))
    }))
}

// ---- Pure logic (unit-tested)

/// `LudicrousEvents.extraLuck`: `Math.min(drop.stackSize * (mult + 1), drop.getMaxStackSize())`.
pub(crate) fn fractured_count(drop_count: u32, max_stack: u32, mult: u32) -> u32 {
    drop_count.saturating_mul(mult.saturating_add(1)).min(max_stack)
}

/// `ItemFracturedOre.brushUpUncomfortablyAgainstTheOreDictionary`: excludes `oreberry` ores.
pub(crate) fn is_fracturable_ore_id(ore_id: &str) -> bool {
    let path = ore_id.split_once(':').map_or(ore_id, |(_, p)| p);
    !path.is_empty() && !path.contains("oreberry")
}

/// Builds the `minecraft:custom_data` compound naming the source ore.
pub(crate) fn make_ore_custom_data(ore_id: &str) -> Compound {
    let mut c = Compound::new();
    c.insert(java(ORE_KEY), Tag::String(java(ore_id)));
    c
}

/// Reads the source ore id from `minecraft:custom_data`: accepts flat `{"ore": "minecraft:iron_ore"}` or Java-style
/// `{"ore": {"name": "minecraft:iron_ore"}}`.
pub(crate) fn extract_ore_id(custom_data: &Compound) -> Option<String> {
    let raw = match custom_data.get(&java(ORE_KEY))? {
        Tag::String(s) => s.to_string_lossy(),
        Tag::Compound(inner) => match inner.get(&java("name"))? {
            Tag::String(s) => s.to_string_lossy(),
            _ => return None,
        },
        _ => return None,
    };
    if raw.is_empty() { None } else { Some(raw) }
}

/// Standard 26.3 block translation key for an ore id (`"minecraft:iron_ore"` -> `"block.minecraft.iron_ore"`).
pub(crate) fn ore_translation_key(ore_id: &str) -> Option<String> {
    let (ns, path) = ore_id.split_once(':')?;
    if ns.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("block.{ns}.{path}"))
}

/// Fallback RGB tint for the tinted fallback model: a deterministic hash colour of the ore ID. Vanilla ores are
/// drawn with their own live block textures (`models/item/fractured_ore/*.json`), so no colour table taken from
/// the game is kept here (the registry's mod policy forbids values generated from Minecraft's assets).
pub(crate) fn ore_tint_rgb(ore_id: &str) -> u32 {
    hash_ore_rgb(ore_id)
}

/// Full-alpha ARGB tint for an optional source ore (`0xFFFF_FFFF` when unknown).
pub(crate) fn ore_tint_argb(ore_id: Option<&str>) -> u32 {
    match ore_id {
        Some(id) => 0xFF00_0000 | ore_tint_rgb(id),
        None => 0xFFFF_FFFF,
    }
}

/// Deterministic visible RGB colour for an arbitrary modded ore id (each channel in `0x48..=0xE7`).
fn hash_ore_rgb(id: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for b in id.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let r = 0x48 + ((h & 0xFF) % 160);
    let g = 0x48 + (((h >> 8) & 0xFF) % 160);
    let b = 0x48 + (((h >> 16) & 0xFF) % 160);
    (r << 16) | (g << 8) | b
}

/// Predicate core for the `avaritia:fractured_ore` custom ingredient kind.
pub(crate) fn matches_ingredient(expected_ore: &str, custom_data: Option<&Tag>) -> bool {
    let Some(Tag::Compound(c)) = custom_data else {
        return false;
    };
    extract_ore_id(c).as_deref() == Some(expected_ore)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractured_count_matches_java_extra_luck_formula() {
        assert_eq!(fractured_count(1, 64, 4), 5);
        assert_eq!(fractured_count(10, 64, 4), 50);
        assert_eq!(fractured_count(20, 64, 4), 64);
        assert_eq!(fractured_count(1, 16, 4), 5);
    }

    #[test]
    fn custom_data_round_trips_and_accepts_java_namestack() {
        let flat = make_ore_custom_data("minecraft:iron_ore");
        assert_eq!(extract_ore_id(&flat).as_deref(), Some("minecraft:iron_ore"));

        let mut nested_inner = Compound::new();
        nested_inner.insert(java("name"), Tag::String(java("minecraft:ancient_debris")));
        let mut nested = Compound::new();
        nested.insert(java(ORE_KEY), Tag::Compound(nested_inner));
        assert_eq!(extract_ore_id(&nested).as_deref(), Some("minecraft:ancient_debris"));

        assert_eq!(extract_ore_id(&Compound::new()), None);
        assert_eq!(extract_ore_id(&make_ore_custom_data("")), None);
    }

    #[test]
    fn model_cases_match_stored_ore_ids() {
        let id = "minecraft:ancient_debris";
        let case = decode_ore_case(&Tag::String(java(id))).unwrap();
        assert_eq!(extract_ore_id(&make_ore_custom_data(id)), Some(case.clone()));

        let mut name_stack = Compound::new();
        name_stack.insert(java("name"), Tag::String(java(id)));
        let mut legacy = Compound::new();
        legacy.insert(java(ORE_KEY), Tag::Compound(name_stack));
        assert_eq!(extract_ore_id(&legacy), Some(case));

        assert!(decode_ore_case(&Tag::String(java("ancient_debris"))).is_err());
        assert!(decode_ore_case(&Tag::Int(0)).is_err());
    }

    #[test]
    fn ore_translation_key_formats_block_keys() {
        assert_eq!(ore_translation_key("minecraft:iron_ore").as_deref(), Some("block.minecraft.iron_ore"));
        assert_eq!(ore_translation_key("minecraft:ancient_debris").as_deref(), Some("block.minecraft.ancient_debris"));
        assert_eq!(ore_translation_key("bad"), None);
        assert_eq!(ore_translation_key(":iron_ore"), None);
    }

    #[test]
    fn oreberry_is_excluded() {
        assert!(is_fracturable_ore_id("minecraft:iron_ore"));
        assert!(is_fracturable_ore_id("minecraft:ancient_debris"));
        assert!(!is_fracturable_ore_id("tconstruct:oreberry_iron"));
        assert!(!is_fracturable_ore_id(""));
    }

    #[test]
    fn tints_are_opaque_and_distinct() {
        let iron = ore_tint_argb(Some("minecraft:iron_ore"));
        let gold = ore_tint_argb(Some("minecraft:gold_ore"));
        let diamond = ore_tint_argb(Some("minecraft:diamond_ore"));
        let unknown = ore_tint_argb(None);
        assert_eq!(iron >> 24, 0xFF);
        assert_eq!(unknown, 0xFFFF_FFFF);
        assert_ne!(iron, gold);
        assert_ne!(gold, diamond);
        // Modded ore fallback is deterministic and opaque.
        let modded_a = ore_tint_argb(Some("modx:tin_ore"));
        let modded_b = ore_tint_argb(Some("modx:tin_ore"));
        assert_eq!(modded_a, modded_b);
        assert_eq!(modded_a >> 24, 0xFF);
    }

    #[test]
    fn ingredient_matches_exact_source_ore_only() {
        let iron = Tag::Compound(make_ore_custom_data("minecraft:iron_ore"));
        let gold = Tag::Compound(make_ore_custom_data("minecraft:gold_ore"));
        assert!(matches_ingredient("minecraft:iron_ore", Some(&iron)));
        assert!(!matches_ingredient("minecraft:iron_ore", Some(&gold)));
        assert!(!matches_ingredient("minecraft:iron_ore", None));
    }
}
