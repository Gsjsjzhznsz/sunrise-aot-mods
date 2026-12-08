//! The spawner block (`ApothSpawnerBlock`, `ApothSpawnerTile`) over the vanilla one: its activation rules, the spawn
//! checks Ignore Conditions and Ignore Light skip, instability, Silk Touch with the spawner's data, placing it back,
//! spawn eggs and the item's tooltip.

use crate::config;
use crate::stats::{self, SPAWNER, Stats};
use crate::{Rand, java, with_state};
use mod_api::*;

// ---- The tick: activation (redstone), instability.

/// `level_tick_post` on the server: for each spawner of this level with stats (an attachment query, so a level
/// without any pays one lookup), keep the activation field right (Redstone Control follows the signal) and count an
/// unstable spawner down to its burst.
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(dim) = level.dimension().id(host).map(str::to_owned) else { return };
    stats::refresh(host, &dim);
    let mut work = Vec::new();
    stats::for_each(host, |be, s| {
        if s.unstable >= 0 || s.flag("redstone_control") {
            work.push((be, s.clone()));
        }
    });
    for (be, mut s) in work {
        let Some(pos) = be.position(host) else { continue };
        if s.unstable >= 0 {
            unstable_particles(host, level, pos);
            // `if (unstableTicks-- == 0) detonateUnstable`.
            if s.unstable == 0 {
                stats::set(host, &dim, pos, None);
                detonate(host, level, pos, s.captured.as_ref());
                continue;
            }
            s.unstable -= 1;
            stats::set(host, &dim, pos, Some(s));
            continue;
        }
        if stats::sync_range(host, level, be, pos, &mut s) {
            stats::set(host, &dim, pos, Some(s));
        }
    }
    // Spawners placed from an item this tick get their data (`setPlacedBy`).
    crate::items::finish_placing(host, level);
}

/// `spawner_active`: a spawner block with stats answers `ApothSpawnerLogic.isNearPlayer` (Ignore Players, Redstone
/// Control, instability) from the stats mirror, which the level tick keeps; vanilla's answer stands otherwise. A
/// client that shares the mirror with its integrated server answers the same; a client of a remote server has no
/// mirror and keeps vanilla's answer (its spinning mob and particles only).
#[cfg(sunrise_next)]
pub(crate) fn active(host: &dyn Host, dimension: &str, spawner: Spawner, active: &mut bool) {
    let Spawner::Block { pos } = spawner else { return };
    let pos = [pos.x, pos.y, pos.z];
    let Some(s) = stats::read(dimension, pos) else { return };
    let powered = host.level(dimension).is_some_and(|l| l.has_neighbor_signal(host, pos));
    *active = s.active(*active, powered);
}

/// The client tick's unstable effect (eight flames and eight large smokes a tick, scattered and thrown), sent by the
/// server to the players near.
fn unstable_particles(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some([flame, smoke]) = crate::PARTICLES.get().map(|k| k.map(ParticleOptions::simple)) else { return };
    let mut r = Rand::new(level.game_time(host).unwrap_or(0) as u64 ^ ((pos[0] as u64) << 40) ^ ((pos[1] as u64) << 20) ^ pos[2] as u64);
    for _ in 0..8 {
        let at = [
            f64::from(pos[0]) + 0.5 + (r.next() - r.next()) * 2.5,
            f64::from(pos[1]) + r.next(),
            f64::from(pos[2]) + 0.5 + (r.next() - r.next()) * 2.5,
        ];
        let d = [r.gauss(), r.next() * 0.01, r.gauss()];
        // A count of 0 sends one particle moving along `d`.
        level.send_particles(host, &flame, None, at, d, 1.0, 0);
        level.send_particles(host, &smoke, None, at, d, 1.0, 0);
    }
}

/// `detonateUnstable`: the block goes, an explosion of 8 (block interaction), twelve of the captured mob scattered
/// round, and the `gameplay/unstable_spawner` loot thrown out.
fn detonate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], captured: Option<&Compound>) {
    let data = stats::spawner_at(host, level, pos).and_then(|be| be.data(host));
    // `capturedSpawnData`, else the spawner's `nextSpawnData`: its entity compound, loaded whole for each mob.
    let next = data.as_ref().and_then(|d| match d.get(&java("SpawnData")) {
        Some(Tag::Compound(sd)) => Some(sd.clone()),
        _ => None,
    });
    let entity = captured.or(next.as_ref()).and_then(|sd| match sd.get(&java("entity")) {
        Some(Tag::Compound(e)) => Some(e.clone()),
        _ => None,
    });
    level.remove_block(host, pos, false);
    let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    // `Level.explode(null, ..)`: no source, vanilla's damage, particles and sound.
    let _ = level.explode(host, None, centre, 8.0, false, ExplosionInteraction::Block, ExplosionSettings::default());
    let mut r = Rand::new(level.game_time(host).unwrap_or(0) as u64 ^ 0x5eed ^ (pos[0] as u64) << 32 ^ pos[2] as u64);
    if let Some(mut e) = entity
        && let Some(Tag::String(kind)) = e.remove(&java("id"))
    {
        let kind = kind.to_string_lossy();
        for _ in 0..12 {
            let at = [
                centre[0] + (r.next() - r.next()) * 1.5,
                f64::from(pos[1]) + (r.next() - 0.5),
                centre[2] + (r.next() - r.next()) * 1.5,
            ];
            // `loadEntityRecursive` + `snapTo(x, y, z, yaw, 0)`: the compound as saved, passengers too, no
            // `finalizeSpawn` (`/summon` with a non-empty compound doesn't finalize either).
            let mut nbt = e.clone();
            nbt.insert(java("Rotation"), Tag::List(vec![Tag::Float(((r.next() as f32) * 360.0).to_bits()), Tag::Float(0)]));
            if let Ok(Some(e)) = level.summon(host, &kind, at, nbt)
                && host.mob(e).is_some()
            {
                // spawnAnim: the poof.
                e.broadcast_event(host, 20);
            }
        }
    }
    if let Ok(Some(items)) = level.roll_loot(host, "apothic_spawners:gameplay/unstable_spawner", centre, None, None) {
        for stack in items {
            let x = centre[0] + (r.next() - r.next()) * 2.0;
            let y = centre[1] + r.next() * 0.5;
            let z = centre[2] + (r.next() - r.next()) * 2.0;
            let motion = [(r.next() - 0.5) * 0.4, 0.2 + r.next() * 0.3, (r.next() - 0.5) * 0.4];
            let _ = level.spawn_item_with_motion(host, x, y, z, stack, motion, 10);
        }
    }
}

/// `explosion_detonate` (`onBlockExploded`): an explosion doesn't break a spawner; it begins its instability, unless
/// it is unstable already. The spawner is taken out of the blast's list, so it keeps its block and data.
pub(crate) fn explosion(host: &mut dyn ServerHost, dimension: &str, blocks: &mut Vec<[i32; 3]>) {
    let Some(level) = host.level(dimension) else { return };
    let hit: Vec<[i32; 3]> = blocks.iter().copied().filter(|p| level.block(host, *p).is_some_and(|b| b.id(host) == Some(SPAWNER))).collect();
    if hit.is_empty() {
        return;
    }
    blocks.retain(|p| !hit.contains(p));
    for pos in hit {
        let Some(be) = stats::spawner_at(host, level, pos) else { continue };
        let Some(data) = be.data(host) else { continue };
        let mut s = stats::get(host, pos).unwrap_or_else(|| Stats::for_range(stats::field(&data, "RequiredPlayerRange").unwrap_or(16)));
        if s.unstable >= 0 {
            continue;
        }
        // beginInstability: the next spawn data is what bursts out (or a random potential: the first, here).
        s.captured = match data.get(&java("SpawnData")) {
            Some(Tag::Compound(d)) => Some(d.clone()),
            _ => match data.get(&java("SpawnPotentials")) {
                Some(Tag::List(l)) => l.iter().find_map(|e| match e {
                    Tag::Compound(e) => match e.get(&java("data")) {
                        Some(Tag::Compound(d)) => Some(d.clone()),
                        _ => None,
                    },
                    _ => None,
                }),
                _ => None,
            },
        };
        s.unstable = 60;
        stats::sync_range(host, level, be, pos, &mut s);
        stats::set(host, dimension, pos, Some(s));
    }
}

// ---- Spawn checks: Ignore Conditions and Ignore Light.

/// `checkSpawnRules` (SpawnPlacements) for a spawner with stats. Ignore Conditions passes it. Ignore Light: Java asks
/// the predicate again at every light level through a lying level; the fork's hook gives the predicate's answer at
/// the real light, so a failed answer is turned where light alone can have failed it: a monster's rules never ask
/// for light from a spawner (`EntitySpawnReason.ignoresLightRequirements`), so it keeps its answer; an animal's
/// (`Animal.checkAnimalSpawnRules`: the ground and the light) passes when the ground below is
/// `#minecraft:animals_spawnable_on`. Other kinds keep vanilla's answer (README, "Ignore Light").
pub(crate) fn placement_check(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.reason != SpawnReason::Spawner {
        return;
    }
    // The hook no longer names the spawner: the one this spot belongs to is the nearest spawner with stats in this
    // dimension whose spawn box (a spawn range of at most 32 out, one block up or down) holds the spot.
    let at = [event.pos.x, event.pos.y, event.pos.z];
    let Some(s) = stats::near(event.dimension, at) else { return };
    crate::debug(&format!("placement {} default {}", event.kind, event.default_result));
    if s.flag("ignore_conditions") {
        *event.result = SpawnCheck::Succeed;
        return;
    }
    #[cfg(sunrise_6042)]
    if s.flag("ignore_light") && !event.default_result {
        // `SpawnerLogicExt`'s lying level: the type's rule again at every light level 0..15 (`LightOverride::Any`).
        // The call asks this hook once per level tried; those nested asks keep their answer (`IN_LIGHT_CHECK`).
        if IN_LIGHT_CHECK.get() {
            return;
        }
        IN_LIGHT_CHECK.set(true);
        let passes = event.level.check_spawn_rules(host, event.kind, at, SpawnReason::Spawner, LightOverride::Any);
        IN_LIGHT_CHECK.set(false);
        match passes {
            Ok(true) => *event.result = SpawnCheck::Succeed,
            Ok(false) => {}
            // Refused (a nested check, a level not in place): the fallback below.
            Err(_) => return light_fallback(host, event),
        }
        return;
    }
    light_fallback(host, event);
}

/// Ignore Light without a light override: an animal (`Animal.checkAnimalSpawnRules`: the ground and the light)
/// passes when the ground below is `#minecraft:animals_spawnable_on`; other kinds keep vanilla's answer.
fn light_fallback(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    let Some(s) = stats::near(event.dimension, [event.pos.x, event.pos.y, event.pos.z]) else { return };
    if s.flag("ignore_light") && !event.default_result && is_animal(event.kind) {
        let below = [event.pos.x, event.pos.y - 1, event.pos.z];
        let tags = host.tags();
        let in_tag = event.level.block(host, below).and_then(|b| {
            let key = tags.key(&Identifier::parse("minecraft:animals_spawnable_on").ok()?)?.typed::<BlockKey>();
            tags.block_in_tag(b, key)
        });
        if in_tag == Some(true) {
            *event.result = SpawnCheck::Succeed;
        }
    }
}

#[cfg(sunrise_6042)]
thread_local! {
    /// True while `placement_check` asks `check_spawn_rules` with any light, so its nested asks don't recurse.
    static IN_LIGHT_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The vanilla kinds whose spawn predicate is `Animal.checkAnimalSpawnRules`.
fn is_animal(kind: &str) -> bool {
    matches!(
        kind.trim_start_matches("minecraft:"),
        "pig" | "cow" | "sheep" | "chicken" | "horse" | "donkey" | "mule" | "rabbit" | "llama" | "goat" | "mooshroom" | "fox" | "wolf" | "cat"
            | "panda" | "polar_bear" | "bee" | "camel" | "armadillo" | "sniffer" | "trader_llama"
    )
}

/// `checkSpawnPositionSpawner`: `mob.checkSpawnObstruction` and, unless Ignore Conditions (or custom spawn rules),
/// `mob.checkSpawnRules`. The hook answers both together; Ignore Conditions and Ignore Light (whose lying level
/// makes `checkSpawnRules`' light read pass) succeed for a spot free of fluid, and a spot with fluid keeps vanilla's
/// answer, which then checks the obstruction itself.
pub(crate) fn position_check(host: &dyn Host, event: &mut MobSpawnPositionCheckEvent<'_>) {
    let Some(Spawner::Block { pos }) = event.spawner else { return };
    let Some(s) = stats::read(event.dimension, [pos.x, pos.y, pos.z]) else { return };
    if !(s.flag("ignore_conditions") || s.flag("ignore_light")) {
        return;
    }
    let at = event.pos;
    let feet = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let wet = |p: [i32; 3]| event.level.fluid_state(host, p).is_some_and(|f| !f.is_empty());
    if !wet(feet) && !wet([feet[0], feet[1] + 1, feet[2]]) {
        *event.result = SpawnCheck::Succeed;
    }
    crate::debug(&format!("position {:?} -> {:?}", event.pos, event.result));
}

// ---- Spawn eggs (`SpawnerLogicExt.setEntityId`, `ASEvents.handleUseItem`).

/// The blacklist tag `apothic_spawners:blacklisted_from_spawners` (bosses included through `#c:bosses`).
pub(crate) fn blacklisted(host: &dyn Host, kind: &str) -> bool {
    host.entity_type_in_tag(kind, "apothic_spawners:blacklisted_from_spawners")
}

/// The entity a spawn egg holds, by its id (`minecraft:zombie_spawn_egg`).
pub(crate) fn egg_kind(item: &str) -> Option<String> {
    item.strip_suffix("_spawn_egg").map(str::to_owned)
}

/// `right_click_block`, both sides: a blacklisted spawn egg on a spawner is refused (the event is cancelled).
pub(crate) fn right_click(host: &dyn Host, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let Some(stack) = event.click.stack else { return Flow::Continue };
    let Some(kind) = stack.item().id(host).and_then(egg_kind) else { return Flow::Continue };
    let Some(level) = host.level(event.click.dimension.key().id()) else { return Flow::Continue };
    if level.block(host, event.click.pos).and_then(|b| b.id(host)) != Some(SPAWNER) || !blacklisted(host, &kind) {
        return Flow::Continue;
    }
    Flow::Cancel
}

/// After vanilla's egg use on a spawner (`setEntityId`): the Java spawner also makes the new mob its only potential
/// and starts a fresh delay. Queued by `use_item_on`, done at the level tick, after the egg's own change.
pub(crate) fn egg_used(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    crate::debug(&format!("egg_used {pos:?}"));
    let Some(be) = stats::spawner_at(host, level, pos) else { return };
    let Some(data) = be.data(host) else { return };
    let Some(Tag::Compound(next)) = data.get(&java("SpawnData")) else { return };
    let mut entry = Compound::new();
    entry.insert(java("data"), Tag::Compound(next.clone()));
    entry.insert(java("weight"), Tag::Int(1));
    let (min, max) = (stats::field(&data, "MinSpawnDelay").unwrap_or(200), stats::field(&data, "MaxSpawnDelay").unwrap_or(800));
    let mut r = Rand::new(level.game_time(host).unwrap_or(0) as u64 ^ pos[0] as u64 ^ (pos[2] as u64) << 21);
    let delay = if max <= min { min } else { min + (r.next() * f64::from(max - min)) as i32 };
    let mut c = Compound::new();
    c.insert(java("SpawnPotentials"), Tag::List(vec![Tag::Compound(entry)]));
    c.insert(java("Delay"), Tag::Short(delay.clamp(0, i32::from(i16::MAX)) as i16));
    let r = be.merge_data(host, c);
    crate::debug(&format!("egg merge {r:?}"));
}

/// The spawner block's own `use_item_on` (server): a spawner modifier, or a spawn egg's change to finish later.
pub(crate) fn use_item_on(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    if let Some(stack) = click.stack
        && stack.item().id(host).and_then(egg_kind).is_some()
    {
        let dim = click.dimension.key().id().to_owned();
        with_state(|s| s.eggs.push((dim, click.pos)));
        return None;
    }
    crate::modifiers::use_on_spawner(host, click)
}

// ---- Silk Touch (`getDrops`, `playerDestroy`).

/// `break_block`: what the spawner holds, kept for its drop (the block entity is gone by `loot_drops`).
pub(crate) fn breaking(host: &mut dyn ServerHost, pos: [i32; 3]) {
    let Some(player) = host.players().acting_player() else { return };
    let Some(level) = player.level(host) else { return };
    let Some(be) = stats::spawner_at(host, level, pos) else { return };
    let Some(data) = be.data(host) else { return };
    let s = stats::get(host, pos);
    with_state(|st| st.broken = Some((pos, data, s)));
}

/// `loot_drops` of a spawner a player broke: with Silk Touch at the configured level, the spawner itself, carrying
/// its data (`writeBlockEntityData`), and the tool takes Spawner Silk Damage - 1 more (`hurtAndBreak`, so Unbreaking
/// counts).
pub(crate) fn block_loot(host: &mut dyn ServerHost, ctx: &LootDrops<'_>, drops: &mut HookList<'_, ItemStack, StackWriteError>) {
    let Some((pos, _)) = ctx.block else { return };
    let Some((at, mut data, s)) = with_state(|st| st.broken.take()) else { return };
    if at != pos || ctx.explosion.is_some() {
        return;
    }
    let cfg = config::get(host);
    let silk = ctx.tool.map_or(0, |t| crate::items::enchantment_level(t, "minecraft:silk_touch"));
    if cfg.silk_level == -1 || (silk as i32) < cfg.silk_level {
        return;
    }
    let mut s = s.unwrap_or_else(|| Stats::for_range(stats::field(&data, "RequiredPlayerRange").unwrap_or(16)));
    s.modified = true;
    if cfg.drop_empty {
        data.insert(java("SpawnPotentials"), Tag::List(Vec::new()));
        data.remove(&java("SpawnData"));
        data.insert(java("Delay"), Tag::Short(0));
    }
    let Some(item) = crate::items::spawner_item(host, data, &s) else { return };
    drops.clear();
    let _ = drops.push(item);
    if let Some(uuid) = ctx.player
        && cfg.silk_damage > 1
        && let Some(p) = host.player(uuid)
    {
        LivingRef::new(p.entity()).hurt_and_break(host, EquipmentSlot::MainHand, cfg.silk_damage - 1);
    }
}
