//! Anointments (Anointment, AnointmentHolder, AnointmentRegistrar, ItemAnointmentProvider, ItemBowAnointmentProvider
//! and their GenericHandler / GlobalLootModifier effects).
//!
//! An anointment flask used with a tool or sword in the other hand (a bow or crossbow for the bow ones) puts its
//! anointment on that item, at the flask's level with the flask's uses, unless an incompatible one is on it or the
//! one there is stronger (a higher level, or as high with more uses left). The holder is the item's
//! `anointment_holder` tag: `anointments`, a list of `key`, `level`, `damage` and `max_damage`. A use is spent on
//! each hit (melee damage, holy water, looting, will power), each block broken (silk touch, fortune, smelting,
//! voiding), each shot (quick draw, bow power and velocity, repairing), and as hidden knowledge or repairing work;
//! the last use takes the anointment off with a splash and smoke.
//!
//! Effects: melee damage adds 3/6/9 to a hit, holy water 5/10/15 against the undead; looting adds its level to
//! Looting; fortune to Fortune; silk touch drops the block itself; smelting drops what the drops smelt into;
//! voiding drops nothing; hidden knowledge adds 2/4/6 experience to a block's; repairing turns 2/4/6 experience
//! into durability on a hit or a block broken; quick draw draws a bow 0.33/0.5/0.67 ticks faster a tick; bow power
//! multiplies an arrow's damage by 1.25/1.5/1.75, bow velocity its speed by 1.5/2/3 (its damage divided by as much).
//!
//! Differences: silk touch drops the block's own item (Java rerolls the loot table with a silk-touched tool, which
//! some tables answer differently); the uses spent on a hit are taken on the attacker's next tick; holy water's
//! undead are vanilla's (`UNDEAD`); the flask's particles on use are left out.

use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

const HOLDER: &str = "anointment_holder";

/// AnointmentRegistrar: key, consumed on attack / harvest / use finish, incompatible keys, bonus tables.
pub struct Kind {
    pub key: &'static str,
    attack: bool,
    harvest: bool,
    use_finish: bool,
    incompatible: &'static [&'static str],
    bonuses: &'static [(&'static str, [f64; 3])],
}

pub const KINDS: [Kind; 13] = [
    Kind { key: "bloodmagic:melee_damage", attack: true, harvest: false, use_finish: false, incompatible: &["bloodmagic:holy_water"], bonuses: &[("damage", [3.0, 6.0, 9.0])] },
    Kind { key: "bloodmagic:silk_touch", attack: false, harvest: true, use_finish: false, incompatible: &["bloodmagic:fortune"], bonuses: &[] },
    Kind { key: "bloodmagic:fortune", attack: false, harvest: true, use_finish: false, incompatible: &["bloodmagic:silk_touch"], bonuses: &[] },
    Kind { key: "bloodmagic:holy_water", attack: true, harvest: false, use_finish: false, incompatible: &["bloodmagic:melee_damage"], bonuses: &[("damage", [5.0, 10.0, 15.0])] },
    Kind { key: "bloodmagic:hidden_knowledge", attack: false, harvest: false, use_finish: false, incompatible: &[], bonuses: &[("exp", [2.0, 4.0, 6.0])] },
    Kind { key: "bloodmagic:quick_draw", attack: false, harvest: false, use_finish: true, incompatible: &[], bonuses: &[("speed", [0.33, 0.5, 0.67])] },
    Kind { key: "bloodmagic:looting", attack: true, harvest: false, use_finish: false, incompatible: &[], bonuses: &[] },
    Kind { key: "bloodmagic:bow_power", attack: false, harvest: false, use_finish: true, incompatible: &[], bonuses: &[("damage", [1.25, 1.5, 1.75])] },
    Kind { key: "bloodmagic:will_power", attack: true, harvest: false, use_finish: false, incompatible: &[], bonuses: &[] },
    Kind { key: "bloodmagic:smelting", attack: false, harvest: true, use_finish: false, incompatible: &[], bonuses: &[] },
    Kind { key: "bloodmagic:voiding", attack: false, harvest: true, use_finish: false, incompatible: &[], bonuses: &[] },
    Kind { key: "bloodmagic:bow_velocity", attack: false, harvest: false, use_finish: true, incompatible: &[], bonuses: &[("multiplier", [1.5, 2.0, 3.0])] },
    Kind { key: "bloodmagic:repairing", attack: false, harvest: false, use_finish: true, incompatible: &[], bonuses: &[("exp", [2.0, 4.0, 6.0])] },
];

fn kind(key: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.key == key)
}

/// Anointment.getBonusValue: the level's value (the last for higher levels), 0 at level 0.
pub fn bonus(key: &str, name: &str, level: i32) -> f64 {
    let Some(k) = kind(key) else { return 0.0 };
    let Some((_, values)) = k.bonuses.iter().find(|(n, _)| *n == name) else { return 0.0 };
    if level <= 0 {
        return 0.0;
    }
    values[(level as usize - 1).min(2)]
}

pub use crate::anoint_flasks::PROVIDERS;

/// AnointmentData: level, uses taken, uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub level: i32,
    pub damage: i32,
    pub max: i32,
}

/// AnointmentHolder.fromItemStack.
pub fn read(stack: &ItemStack) -> Vec<Entry> {
    read_tag(&custom_data(stack))
}

pub fn read_tag(tag: &Compound) -> Vec<Entry> {
    let Some(holder) = get_c(tag, HOLDER) else { return Vec::new() };
    let Some(Tag::List(list)) = holder.get(&java("anointments")) else { return Vec::new() };
    list.iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => {
                let key = get_s(c, "key");
                kind(&key)?;
                Some(Entry { key, level: get_i(c, "level"), damage: get_i(c, "damage"), max: get_i(c, "max_damage") })
            }
            _ => None,
        })
        .collect()
}

/// AnointmentHolder.toItemStack.
pub fn write_tag(tag: &mut Compound, entries: &[Entry]) {
    let list = entries
        .iter()
        .map(|e| {
            let mut c = Compound::new();
            set_s(&mut c, "key", &e.key);
            set_i(&mut c, "level", e.level);
            set_i(&mut c, "damage", e.damage);
            set_i(&mut c, "max_damage", e.max);
            Tag::Compound(c)
        })
        .collect();
    let mut holder = Compound::new();
    holder.insert(java("anointments"), Tag::List(list));
    tag.insert(java(HOLDER), Tag::Compound(holder));
}

pub fn level_of(entries: &[Entry], key: &str) -> i32 {
    entries.iter().find(|e| e.key == key).map_or(0, |e| e.level)
}

/// AnointmentHolder.canApplyAnointment.
pub fn can_apply(entries: &[Entry], new: &Entry) -> bool {
    let Some(k) = kind(&new.key) else { return false };
    for e in entries {
        let other = kind(&e.key);
        if k.incompatible.contains(&e.key.as_str()) || other.is_some_and(|o| o.incompatible.contains(&k.key)) {
            return false;
        }
    }
    match entries.iter().find(|e| e.key == new.key) {
        Some(prev) => prev.level < new.level || (prev.level == new.level && prev.max - prev.damage < new.max - new.damage),
        None => true,
    }
}

/// applyAnointment.
pub fn apply(entries: &mut Vec<Entry>, new: Entry) {
    entries.retain(|e| e.key != new.key);
    entries.push(new);
}

/// A use of each anointment `pick` chooses; those used up are taken off. (spent any, removed any)
pub fn spend(entries: &mut Vec<Entry>, pick: impl Fn(&Kind) -> bool) -> (bool, bool) {
    let mut spent = false;
    for e in entries.iter_mut() {
        if kind(&e.key).is_some_and(&pick) {
            e.damage += 1;
            spent = true;
        }
    }
    let before = entries.len();
    entries.retain(|e| e.damage < e.max);
    (spent, entries.len() != before)
}

fn spend_one(entries: &mut Vec<Entry>, key: &str) -> (bool, bool) {
    spend(entries, |k| k.key == key)
}

// ---- Which items take anointments.

static TOOL_TAGS: std::sync::OnceLock<Vec<TagKey<ItemKey>>> = std::sync::OnceLock::new();
static BOW_TAGS: std::sync::OnceLock<Vec<TagKey<ItemKey>>> = std::sync::OnceLock::new();
/// The tool and weapon tags the holder's tooltip and the flasks know (ToolActions' diggers and SwordItem).
pub const TOOL_TAG_IDS: [&str; 5] = ["minecraft:swords", "minecraft:axes", "minecraft:pickaxes", "minecraft:shovels", "minecraft:hoes"];
pub const BOW_TAG_IDS: [&str; 2] = ["c:tools/bow", "c:tools/crossbow"];

pub fn register_tags(r: &mut dyn Registrar) {
    let _ = TOOL_TAGS.set(TOOL_TAG_IDS.iter().map(|t| r.tag_key(t).typed::<ItemKey>()).collect());
    let _ = BOW_TAGS.set(BOW_TAG_IDS.iter().map(|t| r.tag_key(t).typed::<ItemKey>()).collect());
}

fn in_any(host: &dyn Host, stack: &ItemStack, tags: &std::sync::OnceLock<Vec<TagKey<ItemKey>>>) -> bool {
    tags.get().is_some_and(|ts| ts.iter().any(|&t| stack.item().is_in_tag(host.tags(), t) == Some(true)))
}

/// isItemValidForApplication.
pub fn valid_for(host: &dyn Host, stack: &ItemStack, bow: bool) -> bool {
    if bow { in_any(host, stack, &BOW_TAGS) } else { in_any(host, stack, &TOOL_TAGS) || crate::sentient::tool_of(stack.item()).is_some() }
}

fn provider(host: &dyn Host, stack: &ItemStack) -> Option<&'static (&'static str, &'static str, u32, i32, i32, bool)> {
    let id = id_of(host, stack.item());
    let path = id.strip_prefix("bloodmagic:")?;
    PROVIDERS.iter().find(|p| p.0 == path)
}

/// ItemAnointmentProvider.use on the server: the anointment onto the other hand's item, the flask used up.
pub fn use_flask(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    let flask = crate::orbs::held(host, player, hand)?;
    let &(_, key, _, level, uses, bow) = provider(&*host, &flask)?;
    let other = if hand == Hand::Main { Hand::Off } else { Hand::Main };
    let weapon = crate::orbs::held(host, player, other)?;
    if !valid_for(&*host, &weapon, bow) {
        return None;
    }
    let new = Entry { key: format!("bloodmagic:{key}"), level, damage: 0, max: uses };
    let mut entries = read(&weapon);
    if !can_apply(&entries, &new) {
        return None;
    }
    apply(&mut entries, new);
    crate::orbs::edit_held_tag(host, player, other, |tag| write_tag(tag, &entries));
    if let Some(p) = host.player(player)
        && let Some(level) = p.level(&*host)
        && let Some(at) = p.entity().position(&*host)
    {
        let _ = level.play_sound(host, "minecraft:item.bottle.empty", at, SoundSource::Blocks, 1.0, 1.0, None);
        if !p.has_infinite_materials(&*host).unwrap_or(false) {
            let place = ItemPlace::PlayerHand { player, hand };
            let resource = ItemResource::of(&flask);
            let _ = host.transaction(|host, tx| if place.extract(host, tx, &resource, 1) == Ok(1) { Ok(()) } else { Err(()) });
        }
    }
    Some(InteractionResult::Consume)
}

/// The tooltip: each anointment with its level, or (holding Shift) its uses left.
pub fn tooltip(stack: &ItemStack, shift: bool) -> Vec<Text> {
    read(stack)
        .iter()
        .map(|e| {
            let name = Text::translate(format!("anointment.{}", e.key.replace(':', ".")), Vec::new());
            let second = if shift {
                Text::literal(format!(": ({}/{})", e.max - e.damage, e.max))
            } else {
                Text::translate(format!("enchantment.level.{}", e.level), Vec::new())
            };
            Text::translate("%s %s", vec![name, second])
        })
        .collect()
}

// ---- Effects.

/// vanilla's undead (EntityType tag `minecraft:undead`).
const UNDEAD: [&str; 16] = [
    "minecraft:drowned",
    "minecraft:husk",
    "minecraft:phantom",
    "minecraft:skeleton",
    "minecraft:skeleton_horse",
    "minecraft:stray",
    "minecraft:wither",
    "minecraft:wither_skeleton",
    "minecraft:zoglin",
    "minecraft:zombie",
    "minecraft:zombie_horse",
    "minecraft:zombie_villager",
    "minecraft:zombified_piglin",
    "minecraft:bogged",
    "minecraft:camel_husk",
    "minecraft:parched",
];

/// AnointmentHolder.getAdditionalDamage: melee damage, and holy water against the undead.
pub fn extra_damage(entries: &[Entry], victim_kind: &str) -> f64 {
    let melee = bonus("bloodmagic:melee_damage", "damage", level_of(entries, "bloodmagic:melee_damage"));
    let holy = if UNDEAD.contains(&victim_kind) { bonus("bloodmagic:holy_water", "damage", level_of(entries, "bloodmagic:holy_water")) } else { 0.0 };
    melee + holy
}

/// Hits waiting for the attacker's tick (entity ids).
static HITS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub fn hit_by(entity: u32) {
    HITS.lock().unwrap_or_else(|e| e.into_inner()).push(entity);
}

fn off_with_a_splash(host: &mut dyn ServerHost, player: u128) {
    let Some(p) = host.player(player) else { return };
    let (Some(level), Some(at)) = (p.level(&*host), p.entity().position(&*host)) else { return };
    let _ = level.play_sound(host, "minecraft:entity.splash_potion.break", at, SoundSource::Blocks, 1.0, 1.0, None);
    if let Some(keys) = crate::keys() {
        let options = ParticleOptions::simple(keys.large_smoke);
        level.send_particles(host, &options, None, [at[0], at[1] + 1.0, at[2]], [0.3, 0.0, 0.3], 0.0, 16);
    }
}

/// XpRepairRatio-based repair (repairing): the durability restored, or None.
fn repair_amount(stack: &ItemStack, level: i32, ratio: f64) -> Option<u32> {
    let exp = bonus("bloodmagic:repairing", "exp", level);
    if exp <= 0.0 || stack.damage() == 0 {
        return None;
    }
    let durability = (exp / ratio.max(0.000_001)).min(f64::from(stack.damage()));
    let added = durability as u32 + u32::from(durability % 1.0 > next_double());
    Some(added)
}

/// Writes the main hand's anointments (and repair) back, with the splash when one wore off.
fn write_main(host: &mut dyn ServerHost, player: u128, entries: &[Entry], removed: bool, repair: u32) {
    let place = ItemPlace::PlayerHand { player, hand: Hand::Main };
    let _ = host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let mut tag = editor.get(&CustomData).unwrap_or_default();
                write_tag(&mut tag, entries);
                let _ = editor.set(&CustomData, tag);
                if repair > 0 {
                    let damage = editor.damage();
                    editor.set_damage(damage.saturating_sub(repair));
                }
            })
            .map_err(|_| ())
    });
    if removed {
        off_with_a_splash(host, player);
    }
}

/// The attacker's tick after its hits: repairing, then a use of every on-attack anointment per hit.
pub fn player_tick(host: &mut dyn ServerHost, player: u128) {
    let Some(entity) = host.player(player).map(|p| p.entity().id()) else { return };
    let hits = {
        let mut queue = HITS.lock().unwrap_or_else(|e| e.into_inner());
        let n = queue.iter().filter(|&&e| e == entity).count();
        queue.retain(|&e| e != entity);
        n
    };
    for _ in 0..hits {
        let Some(held) = crate::orbs::held(host, player, Hand::Main) else { return };
        let mut entries = read(&held);
        if entries.is_empty() {
            return;
        }
        let mut removed = false;
        let mut repair = 0;
        let repair_level = level_of(&entries, "bloodmagic:repairing");
        if repair_level > 0
            && let Some(n) = repair_amount(&held, repair_level, 0.5)
        {
            repair = n;
            removed |= spend_one(&mut entries, "bloodmagic:repairing").1;
        }
        removed |= spend(&mut entries, |k| k.attack).1;
        write_main(host, player, &entries, removed, repair);
    }
}

/// onBreakBlock: silk touch's experience (none), hidden knowledge's and repairing's, and a use of each on-harvest
/// anointment. `exp` is the block's experience.
pub fn broke(host: &mut dyn ServerHost, player: u128, exp: &mut Option<u32>) {
    let Some(held) = crate::orbs::held(host, player, Hand::Main) else { return };
    let mut entries = read(&held);
    if entries.is_empty() {
        return;
    }
    let mut removed = false;
    if level_of(&entries, "bloodmagic:silk_touch") >= 1 {
        // getExpDrop with silk touch: ores give none.
        *exp = Some(0);
    }
    let hidden = level_of(&entries, "bloodmagic:hidden_knowledge");
    let bonus_exp = bonus("bloodmagic:hidden_knowledge", "exp", hidden);
    if hidden > 0 && exp.unwrap_or(0) > 0 && bonus_exp > 0.0 {
        let added = bonus_exp as u32 + u32::from(bonus_exp % 1.0 > next_double());
        *exp = Some(exp.unwrap_or(0) + added);
        removed |= spend_one(&mut entries, "bloodmagic:hidden_knowledge").1;
    }
    let mut repair = 0;
    let repair_level = level_of(&entries, "bloodmagic:repairing");
    if repair_level > 0
        && let Some(n) = repair_amount(&held, repair_level, 0.5)
    {
        repair = n;
        removed |= spend_one(&mut entries, "bloodmagic:repairing").1;
    }
    removed |= spend(&mut entries, |k| k.harvest).1;
    write_main(host, player, &entries, removed, repair);
}

/// FortuneModifier / LootingLevelEvent: the anointment's level added to the enchantment's.
pub fn extra_level(tool: Option<&ItemStack>, enchantment: &str) -> u32 {
    let Some(tool) = tool else { return 0 };
    let entries = read(tool);
    let key = match enchantment {
        "minecraft:fortune" => "bloodmagic:fortune",
        "minecraft:looting" => "bloodmagic:looting",
        _ => return 0,
    };
    level_of(&entries, key).max(0) as u32
}

/// SilkTouchModifier, SmeltingModifier and VoidingModifier on a block's drops broken with `tool`.
pub fn block_drops(host: &dyn Host, tool: &ItemStack, state: BlockState, drops: &mut Vec<ItemStack>) {
    let entries = read(tool);
    if entries.is_empty() {
        return;
    }
    if level_of(&entries, "bloodmagic:voiding") > 0 {
        drops.clear();
        return;
    }
    if level_of(&entries, "bloodmagic:silk_touch") > 0
        && let Some(item) = host.block_item(state.block())
        && let Some(own) = ItemStack::new(item, 1)
    {
        *drops = vec![own];
    }
    if level_of(&entries, "bloodmagic:smelting") > 0 {
        for d in drops.iter_mut() {
            if let Some(out) = crate::arc::smelt_result(host, d) {
                let mut s = out.clone();
                let _ = s.set_count(d.count() * out.count());
                *d = s;
            }
        }
    }
}

/// Quick draw's fraction of a tick, per using entity.
static ROLL: Mutex<Option<HashMap<i32, f64>>> = Mutex::new(None);

/// onEntityUseTick: a bow or crossbow with quick draw is drawn faster.
pub fn use_tick(entity: i32, stack: &ItemStack, duration: &mut i32) {
    let level = level_of(&read(stack), "bloodmagic:quick_draw");
    if level <= 0 {
        return;
    }
    let mut guard = ROLL.lock().unwrap_or_else(|e| e.into_inner());
    let roll = guard.get_or_insert_with(HashMap::new);
    let amount = roll.get(&entity).copied().unwrap_or(0.0) + bonus("bloodmagic:quick_draw", "speed", level);
    if amount >= 1.0 {
        *duration -= amount as i32;
        roll.remove(&entity);
    } else {
        roll.insert(entity, amount);
    }
}

/// onEntityFinishUse: a use of each on-use-finish anointment of the drawn bow.
pub fn use_stop(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let Some(held) = crate::orbs::held(host, player, hand) else { return };
    let mut entries = read(&held);
    let (spent, removed) = spend(&mut entries, |k| k.use_finish);
    if spent {
        crate::orbs::edit_held_tag(host, player, hand, |tag| write_tag(tag, &entries));
        if removed {
            off_with_a_splash(host, player);
        }
    }
}

/// onEntityJoin for a player's new arrow: bow power and bow velocity of the first hand holding anointments.
pub fn arrow_shot(host: &mut dyn ServerHost, arrow: EntityRef) {
    let Some(projectile) = host.projectile(arrow) else { return };
    let Some(owner) = projectile.owner(&*host) else { return };
    let Some(owner) = owner.uuid(host) else { return };
    if host.player(owner).is_none() {
        return;
    }
    for hand in [Hand::Main, Hand::Off] {
        let Some(held) = crate::orbs::held(host, owner, hand) else { continue };
        let entries = read(&held);
        if entries.is_empty() {
            continue;
        }
        let power = level_of(&entries, "bloodmagic:bow_power");
        if power > 0
            && let Some(d) = projectile.base_damage(&*host)
        {
            let _ = projectile.set_base_damage(host, d * bonus("bloodmagic:bow_power", "damage", power));
        }
        let velocity = level_of(&entries, "bloodmagic:bow_velocity");
        if velocity > 0 {
            let m = bonus("bloodmagic:bow_velocity", "multiplier", velocity);
            if let Some(v) = arrow.delta_movement(&*host) {
                let _ = crate::util::set_synced_delta_movement(host, arrow, [v[0] * m, v[1] * m, v[2] * m]);
            }
            if let Some(d) = projectile.base_damage(&*host) {
                let _ = projectile.set_base_damage(host, d / m);
            }
        }
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(key: &str, level: i32, damage: i32, max: i32) -> Entry {
        Entry { key: key.into(), level, damage, max }
    }

    #[test]
    fn stronger_or_fresher_replaces() {
        let have = vec![e("bloodmagic:fortune", 2, 10, 256)];
        assert!(can_apply(&have, &e("bloodmagic:fortune", 3, 0, 256)));
        assert!(can_apply(&have, &e("bloodmagic:fortune", 2, 0, 256)));
        assert!(!can_apply(&have, &e("bloodmagic:fortune", 1, 0, 4096)));
        assert!(!can_apply(&have, &e("bloodmagic:silk_touch", 1, 0, 256)));
        assert!(can_apply(&have, &e("bloodmagic:smelting", 1, 0, 256)));
        assert!(!can_apply(&[e("bloodmagic:melee_damage", 1, 0, 256)], &e("bloodmagic:holy_water", 1, 0, 256)));
    }

    #[test]
    fn uses_wear_off() {
        let mut entries = vec![e("bloodmagic:melee_damage", 1, 254, 256), e("bloodmagic:smelting", 1, 0, 256)];
        assert_eq!(spend(&mut entries, |k| k.attack), (true, false));
        assert_eq!(spend(&mut entries, |k| k.attack), (true, true));
        assert_eq!(entries.len(), 1);
        assert_eq!(spend(&mut entries, |k| k.attack), (false, false));
    }

    #[test]
    fn bonuses_and_tag_round_trip() {
        assert_eq!(bonus("bloodmagic:melee_damage", "damage", 2), 6.0);
        assert_eq!(bonus("bloodmagic:melee_damage", "damage", 7), 9.0);
        assert_eq!(bonus("bloodmagic:melee_damage", "damage", 0), 0.0);
        let entries = vec![e("bloodmagic:looting", 3, 5, 256)];
        let mut tag = Compound::new();
        write_tag(&mut tag, &entries);
        assert_eq!(read_tag(&tag), entries);
        assert_eq!(extra_damage(&[e("bloodmagic:holy_water", 1, 0, 256)], "minecraft:zombie"), 5.0);
        assert_eq!(extra_damage(&[e("bloodmagic:holy_water", 1, 0, 256)], "minecraft:cow"), 0.0);
    }
}
