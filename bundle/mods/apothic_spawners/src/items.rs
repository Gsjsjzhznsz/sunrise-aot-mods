//! The spawner as an item (`ApothSpawnerItem`, `ApothSpawnerBlock.setPlacedBy`) and the spawn eggs' tooltip line.
//! A picked-up spawner carries its data in `minecraft:block_entity_data` as the Java mod's does (the vanilla fields,
//! `stats` and `modified`), so a Java item and this one read the same.

use crate::modifiers;
use crate::stats::{self, SPAWNER, Stats};
use crate::{java, with_state};
use mod_api::*;

const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
const TOOLTIP_COPY: &str = "apothic_spawners:spawner_data";

/// The level of `enchantment` on `stack`, from its `minecraft:enchantments` component.
pub(crate) fn enchantment_level(stack: &ItemStack, enchantment: &str) -> u32 {
    let Some(c) = stack.components() else { return 0 };
    let Some(Tag::Compound(e)) = c.as_nbt().get(&java("minecraft:enchantments")) else { return 0 };
    let levels = match e.get(&java("levels")) {
        Some(Tag::Compound(l)) => l,
        _ => e,
    };
    stats::number(levels.get(&java(enchantment))).map_or(0, |v| v.max(0.0) as u32)
}

/// The spawner item holding `data` (the block entity's saved fields) and `stats`.
pub(crate) fn spawner_item(host: &dyn Host, mut data: Compound, s: &Stats) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(SPAWNER).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    // Java's requiredPlayerRange is the player's range; the vanilla field may hold the activation rule's -1 or 0.
    data.insert(java("RequiredPlayerRange"), Tag::Short(s.range.clamp(0, i32::from(i16::MAX)) as i16));
    let mut extra = s.to_nbt();
    extra.remove(&java("hz_applied"));
    extra.remove(&java("unstable_ticks"));
    extra.remove(&java("captured_spawn_data"));
    for (k, v) in extra {
        data.insert(k, v);
    }
    data.insert(java("id"), Tag::String(java(SPAWNER)));
    let mut patch = Compound::new();
    // The fork's client drops `block_entity_data` from the stacks it is sent (horizon-protocol item/skip.rs), so the
    // tooltip reads a copy in `custom_data`, which reaches it.
    let mut copy = Compound::new();
    copy.insert(java(TOOLTIP_COPY), Tag::Compound(data.clone()));
    patch.insert(java("minecraft:custom_data"), Tag::Compound(copy));
    patch.insert(java(BLOCK_ENTITY_DATA), Tag::Compound(data));
    stack.set_components(patch).ok()?;
    Some(stack)
}

fn item_data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&java(BLOCK_ENTITY_DATA)) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

/// The client's look at the data: `block_entity_data` when it came, else the `custom_data` copy.
fn client_data(stack: &ItemStack) -> Option<Compound> {
    item_data(stack).or_else(|| match stack.components()?.as_nbt().get(&java("minecraft:custom_data")) {
        Some(Tag::Compound(c)) => match c.get(&java(TOOLTIP_COPY)) {
            Some(Tag::Compound(d)) => Some(d.clone()),
            _ => None,
        },
        _ => None,
    })
}

// ---- Placing (setPlacedBy: `data.loadInto(spawner)` for any player, not only operators).

/// `use_on` of a spawner item (where `BlockItem.place` starts): its data, kept for the placement that follows.
pub(crate) fn use_on(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) {
    let _ = host;
    let Some(data) = item_data(event.stack) else { return };
    let player = event.player;
    with_state(|s| {
        s.placing.retain(|(p, _)| *p != player);
        s.placing.push((player, data));
    });
}

/// `entity_place`: the spawner a player puts down takes the data its item had, once it stands (the level tick).
pub(crate) fn placed(host: &mut dyn ServerHost, event: &EntityPlaceEvent) {
    let Some(placer) = event.placer else { return };
    if event.state.block().id(host) != Some(SPAWNER) {
        return;
    }
    let Some(uuid) = placer.uuid(host) else { return };
    let Some(level) = placer.level(host) else { return };
    let Some(dim) = level.dimension().id(host).map(str::to_owned) else { return };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    with_state(|s| {
        if let Some(i) = s.placing.iter().position(|(p, _)| *p == uuid) {
            let (_, data) = s.placing.remove(i);
            s.placed.push((dim, pos, data));
        }
    });
}

/// The level tick: placed spawners take their item's fields and stats; spawn eggs' spawners their single potential.
pub(crate) fn finish_placing(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(dim) = level.dimension().id(host).map(str::to_owned) else { return };
    let (placed, eggs) = with_state(|s| {
        let mut placed = Vec::new();
        s.placed.retain(|(d, p, data)| {
            let here = *d == dim;
            if here {
                placed.push((*p, data.clone()));
            }
            !here
        });
        let mut eggs = Vec::new();
        s.eggs.retain(|(d, p)| {
            let here = *d == dim;
            if here {
                eggs.push(*p);
            }
            !here
        });
        (placed, eggs)
    });
    for pos in eggs {
        crate::spawner::egg_used(host, level, pos);
    }
    for (pos, mut data) in placed {
        let Some(be) = stats::spawner_at(host, level, pos) else { continue };
        let mut s = Stats::from_nbt(&data, stats::field(&data, "RequiredPlayerRange"));
        s.unstable = -1;
        s.captured = None;
        for k in ["stats", "modified", "hz_range", "hz_applied", "unstable_ticks", "captured_spawn_data", "id", "x", "y", "z"] {
            data.remove(&java(k));
        }
        let _ = be.merge_data(host, data);
        s.applied = i32::MIN;
        stats::sync_range(host, level, be, pos, &mut s);
        let plain = !s.modified && s == Stats { applied: s.applied, ..Stats::for_range(s.range) };
        stats::set(host, &dim, pos, (!plain).then_some(s));
    }
}

// ---- Tooltips (client).

/// `ApothSpawnerItem.getName` and `appendHoverText`, and `ASEvents.handleTooltips`.
pub(crate) fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let id = event.stack.item().id(host).unwrap_or_default();
    if let Some(kind) = crate::spawner::egg_kind(id) {
        if crate::spawner::blacklisted(host, &kind) {
            let text = host.translate("misc.apothic_spawners.banned").unwrap_or_else(|| "Cannot be used on a Spawner".to_owned());
            let _ = event.lines.push(Text::literal(text), 0xFFAA_AAAA);
        }
        return;
    }
    if id != SPAWNER {
        return;
    }
    let Some(stack) = event.stack.project() else { return };
    let Some(data) = client_data(&stack) else { return };
    // The name: "<Mob> Spawner", coloured by the mob's category.
    if let Some(kind) = stats::next_kind(&data)
        && !event.lines.is_empty()
    {
        let (ns, path) = kind.split_once(':').unwrap_or(("minecraft", &kind));
        if let Some(mob) = host.translate(&format!("entity.{ns}.{path}")) {
            let name = host.translate("item.apothic_spawners.spawner").unwrap_or_else(|| "%s Spawner".to_owned()).replacen("%s", &mob, 1);
            let _ = event.lines.set(0, Text::literal(name), category_colour(host, &kind));
        }
    }
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    if !shift {
        let text = host.translate("misc.apothic_spawners.shift_stats").unwrap_or_else(|| "Hold Shift for Stats".to_owned());
        let _ = event.lines.push(Text::literal(text), 0xFFAA_AAAA);
        return;
    }
    let s = Stats::from_nbt(&data, stats::field(&data, "RequiredPlayerRange"));
    let values = modifiers::vanilla_values(&data, &s);
    for line in modifiers::stat_lines(&modifiers::Lang::of(host), &values, &s) {
        let _ = event.lines.push(Text::literal(line), u32::MAX);
    }
}

const MONSTER: &[&str] = &[
    "zombie", "husk", "drowned", "skeleton", "stray", "bogged", "parched", "wither_skeleton", "creeper", "spider", "cave_spider",
    "enderman", "endermite", "silverfish", "blaze", "ghast", "magma_cube", "slime", "witch", "evoker", "vindicator", "pillager",
    "ravager", "vex", "illusioner", "phantom", "guardian", "elder_guardian", "shulker", "hoglin", "zoglin", "piglin", "piglin_brute",
    "zombified_piglin", "zombie_villager", "warden", "breeze", "creaking", "wither", "giant", "zombie_nautilus", "camel_husk",
];
const WATER: &[&str] = &["squid", "glow_squid", "cod", "salmon", "tropical_fish", "pufferfish", "dolphin", "axolotl", "tadpole", "nautilus"];
const CREATURE: &[&str] = &[
    "bat", "pig", "cow", "sheep", "chicken", "horse", "donkey", "mule", "rabbit", "llama", "trader_llama", "goat", "mooshroom", "fox",
    "wolf", "cat", "ocelot", "panda", "polar_bear", "bee", "camel", "armadillo", "sniffer", "frog", "turtle", "parrot", "strider",
    "skeleton_horse", "zombie_horse", "allay", "happy_ghast",
];

/// The kind's `MobCategory` from its type alone (`EntityTypeKey::category`, sunrise#6094; base newer than ba1f24e).
#[cfg(sunrise_next)]
fn type_category(host: &dyn Host, kind: &str) -> Option<MobCategory> {
    resolved_entity_type_key(kind)?.category(host)
}

/// A kind of `MobCategory.MONSTER`: from its type where the base can say (`sunrise_next`), else the vanilla list
/// (ba1f24e has a category only for a live entity).
pub(crate) fn is_monster(host: &dyn Host, kind: &str) -> bool {
    #[cfg(sunrise_next)]
    if let Some(c) = type_category(host, kind) {
        return c == MobCategory::Monster;
    }
    let _ = host;
    MONSTER.contains(&kind.trim_start_matches("minecraft:"))
}

/// `ApothSpawnerItem.getName`'s colours by `MobCategory`: creatures and ambient dark green, monsters red, water
/// mobs blue, the rest white (the vanilla kinds are listed above).
fn category_colour(host: &dyn Host, kind: &str) -> u32 {
    // The tooltip's colours are packed A, B, G, R (0xAABBGGRR).
    #[cfg(sunrise_next)]
    if let Some(c) = type_category(host, kind) {
        return match c {
            MobCategory::Monster => 0xFF55_55FF,
            MobCategory::Creature | MobCategory::Ambient => 0xFF00_AA00,
            MobCategory::WaterCreature | MobCategory::WaterAmbient | MobCategory::UndergroundWaterCreature | MobCategory::Axolotls => 0xFFFF_5555,
            _ => 0xFFFF_FFFF,
        };
    }
    let _ = host;
    let path = kind.trim_start_matches("minecraft:");
    if MONSTER.contains(&path) {
        0xFF55_55FF
    } else if WATER.contains(&path) {
        0xFFFF_5555
    } else if CREATURE.contains(&path) {
        0xFF00_AA00
    } else {
        0xFFFF_FFFF
    }
}
