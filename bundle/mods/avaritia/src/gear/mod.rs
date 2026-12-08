//! alpha.3, the Infinity gear: `items/tools/*`, `ItemArmorInfinity` with its `compat/draconicevolution` effect and
//! runtime handlers (which run without Draconic Evolution, on their defaults), `LudicrousEvents` and
//! `DamageSourceInfinitySword`.
//!
//! - `area.rs`: the pure rules (area shapes, felling search, dig speed), `cargo test`ed;
//! - `cluster.rs`: the area breaks' drops packed into Matter Clusters;
//! - `tools.rs`: pickaxe (hammer), shovel (destroyer), axe (clearing, felling), the World Breaker on bedrock;
//! - `sword.rs`: the Sword of the Cosmos and the Skullfire Sword;
//! - `bow.rs`: the Longbow of the Heavens' draw and fire (each shot a heaven arrow, `crate::heaven`);
//! - `armor.rs`: the armour's per-piece effects, full-set immunity, flight and the boots.

pub(crate) mod area;
pub(crate) mod armor;
pub(crate) mod bow;
pub(crate) mod cluster;
pub(crate) mod sword;
pub(crate) mod tools;

use mod_api::*;
use std::sync::OnceLock;

pub(crate) const PICKAXE: &str = "avaritia:infinity_pickaxe";
pub(crate) const SHOVEL: &str = "avaritia:infinity_shovel";
pub(crate) const AXE: &str = "avaritia:infinity_axe";
pub(crate) const SWORD: &str = "avaritia:infinity_sword";
pub(crate) const SKULL_SWORD: &str = "avaritia:skull_sword";
pub(crate) const BOW: &str = "avaritia:infinity_bow";
pub(crate) const HELM: &str = "avaritia:infinity_helm";
pub(crate) const CHEST: &str = "avaritia:infinity_chest";
pub(crate) const PANTS: &str = "avaritia:infinity_pants";
pub(crate) const SHOES: &str = "avaritia:infinity_shoes";
pub(crate) const MATTER_CLUSTER: &str = "avaritia:matter_cluster";

/// `DamageSourceInfinitySword` (`"infinity"` in Java) as the execution uses it (`setHealth(0)` + `onDeath`): a
/// damage type (data) tagged to pass invulnerability (creative players, a spawning Wither), armour, resistance,
/// enchantments, the hurt cooldown and the totem.
pub(crate) const INFINITY_DAMAGE: &str = "avaritia:infinity";
/// The same source on an Infinity-armoured player (`setDamageBypassesArmor`, 4 damage): armour only.
pub(crate) const INFINITY_HIT_DAMAGE: &str = "avaritia:infinity_hit";

pub(crate) const INFINITY_DAMAGE_VARIANTS: [(&str, &str); 5] = [
    (INFINITY_DAMAGE, INFINITY_HIT_DAMAGE),
    ("avaritia:infinity_1", "avaritia:infinity_hit_1"),
    ("avaritia:infinity_2", "avaritia:infinity_hit_2"),
    ("avaritia:infinity_3", "avaritia:infinity_hit_3"),
    ("avaritia:infinity_4", "avaritia:infinity_hit_4"),
];

/// `event.source.damageType.equals("infinity")`.
pub(crate) fn is_infinity_damage(damage_type: &str) -> bool {
    INFINITY_DAMAGE_VARIANTS.iter().any(|&(execution, hit)| damage_type == execution || damage_type == hit)
}

pub(crate) struct Keys {
    pub pickaxe: ItemKey,
    pub shovel: ItemKey,
    pub axe: ItemKey,
    pub sword: ItemKey,
    pub skull_sword: ItemKey,
    pub bow: ItemKey,
    pub helm: ItemKey,
    pub chest: ItemKey,
    pub pants: ItemKey,
    pub shoes: ItemKey,
    pub matter_cluster: ItemKey,
    pub skeleton_skull: ItemKey,
    pub wither_skull: ItemKey,
    /// `ItemPickaxeInfinity.MATERIALS` (rock, iron, ice, glass, piston, anvil, grass, ground, sand, snow, clay).
    pub hammer_blocks: TagKey<BlockKey>,
    /// `ToolHelper.materialsAxe` (leaves, plants, wood, vine).
    pub axe_blocks: TagKey<BlockKey>,
    /// `Material.rock`, for `extraLuck`.
    pub rock_blocks: TagKey<BlockKey>,
    /// `LudicrousEvents.isGarbageBlock` (ore names cobblestone, stone, netherrack): the destroyer harvests them.
    pub garbage_blocks: TagKey<BlockKey>,
    /// `LudicrousEvents.trash`: drops the destroyer throws away.
    pub trash_items: TagKey<ItemKey>,
    pub logs: TagKey<BlockKey>,
    pub leaves: TagKey<BlockKey>,
    pub grass_block: BlockKey,
    pub dirt: BlockKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub(crate) fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let keys = Keys {
        pickaxe: r.item_key(PICKAXE),
        shovel: r.item_key(SHOVEL),
        axe: r.item_key(AXE),
        sword: r.item_key(SWORD),
        skull_sword: r.item_key(SKULL_SWORD),
        bow: r.item_key(BOW),
        helm: r.item_key(HELM),
        chest: r.item_key(CHEST),
        pants: r.item_key(PANTS),
        shoes: r.item_key(SHOES),
        matter_cluster: r.item_key(MATTER_CLUSTER),
        skeleton_skull: r.item_key("minecraft:skeleton_skull"),
        wither_skull: r.item_key("minecraft:wither_skeleton_skull"),
        hammer_blocks: r.tag_key("avaritia:hammer_mineable").typed(),
        axe_blocks: r.tag_key("avaritia:axe_mineable").typed(),
        rock_blocks: r.tag_key("minecraft:mineable/pickaxe").typed(),
        garbage_blocks: r.tag_key("avaritia:destroyer_harvestable").typed(),
        trash_items: r.tag_key("avaritia:destroyer_trash").typed(),
        logs: r.tag_key("minecraft:logs").typed(),
        leaves: r.tag_key("minecraft:leaves").typed(),
        grass_block: r.block_key("minecraft:grass_block"),
        dirt: r.block_key("minecraft:dirt"),
    };
    let (pickaxe, shovel, axe, sword, bow) = (keys.pickaxe, keys.shovel, keys.axe, keys.sword, keys.bow);
    let _ = KEYS.set(keys);
    armor::register(r);
    r.item_part(pickaxe, tools::Pickaxe);
    r.item_part(shovel, tools::Shovel);
    r.item_part(axe, tools::Axe);
    r.item_part(sword, sword::InfinitySword);
    r.item_part(bow, bow::InfinityBow);
}

// ---- Stack data

/// `minecraft:custom_data`: the stack's NBT in Java (`hammer`, `destroyer`).
pub(crate) struct CustomData;

impl Component for CustomData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// `minecraft:enchantments`: enchantment id to level.
pub(crate) struct Enchantments;

impl Component for Enchantments {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:enchantments"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// `minecraft:custom_model_data`: its first flag picks the hammer / destroyer model (`getIcon`).
pub(crate) struct CustomModelData;

impl Component for CustomModelData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_model_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

pub(crate) fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// `NBTTagCompound.getBoolean`.
pub(crate) fn get_bool(c: &Compound, key: &str) -> bool {
    match c.get(&java(key)) {
        Some(Tag::Byte(v)) => *v != 0,
        Some(Tag::Int(v)) => *v != 0,
        _ => false,
    }
}

/// The stack's `tags.getBoolean(key)` (false without a tag).
pub(crate) fn stack_flag(stack: &ItemStack, key: &str) -> bool {
    stack.get(&CustomData).is_some_and(|c| get_bool(&c, key))
}

pub(crate) fn view_flag(stack: &ItemStackView<'_>, key: &str) -> bool {
    stack.get(&CustomData).is_some_and(|c| get_bool(&c, key))
}

/// The tool after a sneak-use: `tags.setBoolean(key, !tags.getBoolean(key))`, and the model flag that follows it.
pub(crate) fn toggled(stack: &ItemStack, key: &str) -> ItemStack {
    let mut s = stack.clone();
    let mut data = s.get(&CustomData).unwrap_or_default();
    let on = toggle_flag(&mut data, key);
    let _ = s.set(&CustomData, data);
    let mut model = Compound::new();
    model.insert(java("flags"), Tag::List(vec![Tag::Byte(i8::from(on))]));
    let _ = s.set(&CustomModelData, model);
    s
}

/// `tags.setBoolean(key, !tags.getBoolean(key))`, keeping the tag's other entries; the new value.
pub(crate) fn toggle_flag(data: &mut Compound, key: &str) -> bool {
    let on = !get_bool(data, key);
    data.insert(java(key), Tag::Byte(i8::from(on)));
    on
}

/// `EnchantmentHelper.getEnchantmentLevel(id, stack)`.
pub(crate) fn enchantment_level(stack: &ItemStack, id: &str) -> i32 {
    match stack.get(&Enchantments).as_ref().and_then(|c| c.get(&java(id))) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Short(v)) => i32::from(*v),
        _ => 0,
    }
}

/// `stack.addEnchantment(id, level)` where the stack has less.
pub(crate) fn with_enchantment_at_least(stack: &ItemStack, id: &str, level: i32) -> ItemStack {
    if enchantment_level(stack, id) >= level {
        return stack.clone();
    }
    let mut s = stack.clone();
    let mut e = s.get(&Enchantments).unwrap_or_default();
    e.insert(java(id), Tag::Int(level));
    let _ = s.set(&Enchantments, e);
    s
}

// ---- Players

/// The main-hand stack of a player.
pub(crate) fn held(host: &dyn Host, player: PlayerRef) -> Option<ItemStack> {
    LivingRef::new(player.entity()).with_hand_item(host, Hand::Main, |s| s.project()).flatten()
}

/// The item in a player's main hand, without copying the stack.
pub(crate) fn held_item(host: &dyn Host, player: PlayerRef) -> Option<ItemKey> {
    LivingRef::new(player.entity()).with_hand_item(host, Hand::Main, |s| s.item())
}

pub(crate) fn worn_item(host: &dyn Host, living: LivingRef, slot: EquipmentSlot) -> Option<ItemKey> {
    living.with_equipment(host, slot, |s| s.item())
}

/// `LudicrousItems.isInfinite`: all four Infinity armour pieces worn.
pub(crate) fn is_infinite(host: &dyn Host, living: LivingRef) -> bool {
    let Some(k) = keys() else { return false };
    worn_item(host, living, EquipmentSlot::Feet) == Some(k.shoes)
        && worn_item(host, living, EquipmentSlot::Legs) == Some(k.pants)
        && worn_item(host, living, EquipmentSlot::Chest) == Some(k.chest)
        && worn_item(host, living, EquipmentSlot::Head) == Some(k.helm)
}

/// `player.getHeldItem().getItem() == infinity_sword && player.isUsingItem()`.
pub(crate) fn blocking_with_sword(host: &dyn Host, living: LivingRef) -> bool {
    let Some(k) = keys() else { return false };
    let Some(hand) = living.used_item_hand(host) else { return false };
    living.with_hand_item(host, hand, |s| s.item()) == Some(k.sword) && living.item_use_remaining(host).is_some_and(|r| r > 0)
}

pub(crate) fn block_in(host: &dyn Host, block: BlockKey, tag: TagKey<BlockKey>) -> bool {
    host.tags().block_in_tag(block, tag).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sneak_use_toggles_the_mode_flag() {
        let mut data = Compound::new();
        assert!(!get_bool(&data, "hammer"), "a tool without a tag is in its normal mode");
        assert!(toggle_flag(&mut data, "hammer"));
        assert!(get_bool(&data, "hammer"));
        data.insert(java("other"), Tag::Int(7));
        assert!(!toggle_flag(&mut data, "hammer"));
        assert!(!get_bool(&data, "hammer"));
        assert_eq!(data.get(&java("other")), Some(&Tag::Int(7)), "other entries stay");
        // The pickaxe's and shovel's flags are separate keys.
        assert!(toggle_flag(&mut data, "destroyer"));
        assert!(!get_bool(&data, "hammer"));
    }

    #[test]
    fn infinity_damage_types() {
        assert!(is_infinity_damage(INFINITY_DAMAGE) && is_infinity_damage(INFINITY_HIT_DAMAGE));
        for (execution, hit) in INFINITY_DAMAGE_VARIANTS {
            assert!(is_infinity_damage(execution) && is_infinity_damage(hit));
        }
        assert!(!is_infinity_damage("avaritia:infinity_5"));
        assert!(!is_infinity_damage("minecraft:player_attack"));
    }
}
