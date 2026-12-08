//! What a spawner's mobs carry (`ApothSpawnerTile`'s spawn loop, `ASEvents`): the stats applied to each mob, the
//! `apotheosis:movable` and Echoing marks (attachments on the mob, saved with it), the despawn delay, Echoing's extra
//! loot and experience, Capturing, and no-AI movable mobs that can't teleport.

use crate::spawner::blacklisted;
use crate::stats::{self, Stats};
use crate::att::Att;
use crate::{Rand, with_state};
use mod_api::*;

/// `getPersistentData().putBoolean("apotheosis:movable", true)`.
pub(crate) static MOVABLE: Att<bool> = Att::new(|| flag_attachment("apothic_spawners:movable"));
/// `getPersistentData().putInt("apothic_spawners:echoing", n)`.
pub(crate) static ECHOING: Att<i32> = Att::new(|| {
    AttachmentDescriptor::new("apothic_spawners:echoing", || 0).serialize(AttachmentCodec {
        encode: |v| Ok([(crate::java("echoing"), Tag::Int(*v))].into()),
        decode: |c| Ok(stats::number(c.get(&crate::java("echoing"))).map_or(0, |v| v as i32)),
    })
});
/// The mob came from a spawner (Java reads `Mob.getSpawnType()`, which NeoForge saves with the mob).
pub(crate) static FROM_SPAWNER: Att<bool> = Att::new(|| flag_attachment("apothic_spawners:from_spawner"));

fn flag_attachment(id: &'static str) -> AttachmentDescriptor<bool> {
    AttachmentDescriptor::new(id, || false).serialize(AttachmentCodec {
        encode: |v| Ok([(crate::java("value"), Tag::Byte(i8::from(*v)))].into()),
        decode: |c| Ok(stats::number(c.get(&crate::java("value"))).is_some_and(|v| v != 0.0)),
    })
}

/// Declares the mobs' attachments (from `register`).
pub(crate) fn register(r: &mut dyn Registrar) {
    MOVABLE.register(r);
    ECHOING.register(r);
    FROM_SPAWNER.register(r);
}

/// The tag `finalize_spawn` puts on a spawner's mob before it is added, naming its spawner; `entity_join_level`
/// reads it, applies the stats and takes it off.
const TAG: &str = "apothic_spawners.spawner:";
/// The tag `mob_split` puts on the children of a movable mob.
const SPLIT_TAG: &str = "apothic_spawners.movable_child";

/// `finalize_spawn`: a mob a spawner block (or trial spawner) makes is marked with where it came from. The edit is
/// the mob's own, so a replayed tick marks it the same way.
pub(crate) fn finalize(event: &mut FinalizeSpawnEvent<'_>) {
    if event.reason != SpawnReason::Spawner && event.reason != SpawnReason::TrialSpawner {
        return;
    }
    let Some(Spawner::Block { pos }) = event.spawner else { return };
    crate::debug(&format!("finalize {} {:?}", event.kind, event.pos));
    let _ = event.mob.add_tag(&format!("{TAG}{},{},{}", pos.x, pos.y, pos.z));
}

/// `entity_join_level`: a fresh spawner mob takes its spawner's stats (`getSelfAndPassengers`: its passengers too);
/// a mob coming back from disk has its movable mark and despawn hold read back.
pub(crate) fn joined(host: &mut dyn ServerHost, event: &EntityJoinLevelEvent<'_>) {
    let entity = event.subject;
    let Some(mob) = host.mob(entity) else { return };
    let id = entity.id();
    let now = entity.level(host).and_then(|l| l.game_time(host)).unwrap_or(0);
    if event.loaded_from_disk {
        if MOVABLE.get_existing(host, Holder::Entity(id)) == Some(true) {
            with_state(|s| s.movable.insert(id));
            // The pause is saved with the mob (`sunrise:attachments`) and read back on load.
        }
        if FROM_SPAWNER.get_existing(host, Holder::Entity(id)) == Some(true) {
            with_state(|s| s.joined.insert(id, now));
        }
        return;
    }
    let tags: Vec<String> = entity.tags(host).map(|tags| tags.iter_utf16().map(String::from_utf16_lossy).collect()).unwrap_or_default();
    // A slime's children of a movable parent (`ASEvents.split`), tagged by `mob_split` before they spawned.
    if tags.iter().any(|t| t == SPLIT_TAG) {
        entity.remove_tag(host, SPLIT_TAG);
        crate::debug(&format!("movable child {}", event.kind));
        make_movable(host, mob);
    }
    let Some(tag) = tags.into_iter().find(|t| t.starts_with(TAG)) else { return };
    crate::debug(&format!("joined {} {tag}", event.kind));
    entity.remove_tag(host, &tag);
    let p: Vec<i32> = tag[TAG.len()..].split(',').filter_map(|v| v.parse().ok()).collect();
    let [x, y, z] = p[..] else { return };
    let _ = FROM_SPAWNER.set(host, Holder::Entity(id), true);
    with_state(|s| s.joined.insert(id, now));
    let Some(st) = stats::read(event.dimension, [x, y, z]) else { return };
    let mut all = vec![mob.entity()];
    let _ = entity.visit_indirect_passengers(host, &mut |p| {
        all.push(p);
        std::ops::ControlFlow::Continue(())
    });
    for e in all {
        apply(host, e, &st);
    }
}

/// The spawn loop's `forEach` over the mob and its passengers.
fn apply(host: &mut dyn ServerHost, e: EntityRef, st: &Stats) {
    let id = e.id();
    let mob = host.mob(e);
    if st.flag("no_ai")
        && let Some(m) = mob
    {
        make_movable(host, m);
    }
    if st.flag("youthful")
        && let Some(m) = mob
    {
        m.set_baby(host, true);
    }
    if st.flag("silent") {
        e.set_silent(host, true);
    }
    if st.initial_health != 1.0
        && let Some(l) = host.living(e)
        && let Some(h) = l.health(host)
    {
        l.set_health(host, h * st.initial_health);
    }
    if st.flag("burning") && !e.fire_immune(host).unwrap_or(false) {
        e.set_remaining_fire_ticks(host, i32::MAX);
    }
    if st.echoing > 0 {
        let _ = ECHOING.set(host, Holder::Entity(id), st.echoing);
    }
}

/// A spawner's no-AI mob that still moves (`mob.setNoAi(true)` + `apotheosis:movable`, which `tickDumbMobs` lets
/// `travel`): its AI step is paused (`MobRef::set_ai_paused`) while its physics runs, so it neither thinks, looks nor
/// paths, and still falls, swims, is pushed and takes knockback, as Java's. Brain and goal mobs alike. A mob held out
/// of the level just now is paused at the end of the level tick.
fn make_movable(host: &mut dyn ServerHost, m: MobRef) {
    let id = m.entity().id();
    let _ = MOVABLE.set(host, Holder::Entity(id), true);
    with_state(|s| s.movable.insert(id));
    match m.set_ai_paused(host, true) {
        Ok(()) => crate::debug(&format!("movable {id}: paused")),
        Err(MobAiPauseRefusal::HeldOut) => with_state(|s| s.to_pause.push(id)),
        Err(e) => crate::debug(&format!("movable {id}: {e}")),
    }
}

/// The movable mobs that were held out when they were made movable.
pub(crate) fn pause_pending(host: &mut dyn ServerHost) {
    for id in with_state(|s| std::mem::take(&mut s.to_pause)) {
        if let Some(e) = host.entity(id)
            && let Some(m) = host.mob(e)
        {
            let r = m.set_ai_paused(host, true);
            crate::debug(&format!("movable {id}: paused late {r:?}"));
        }
    }
}

/// `entity_leave_level`: forgotten at the end of the next tick, since a dying slime leaves the level before it splits
/// (`mob_split` still needs to know it was movable).
pub(crate) fn left(id: u32) {
    with_state(|s| s.gone.push(id));
}

/// The end of a level tick: entities that left are forgotten.
pub(crate) fn end_of_tick() {
    with_state(|s| {
        for id in std::mem::replace(&mut s.gone_prev, std::mem::take(&mut s.gone)) {
            s.movable.remove(&id);
            s.joined.remove(&id);
        }
    });
}

/// `ASEvents.onDespawn`: a spawner's mob is kept its first Entity Despawn Delay ticks, unless the level is peaceful
/// and its kind not allowed there (vanilla discards it then).
pub(crate) fn despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    let id = event.mob.entity().id();
    let Some(joined) = with_state(|s| s.joined.get(&id).copied()) else { return };
    let delay = i64::from(crate::config::get(host).despawn_delay);
    let Some(level) = host.level(event.dimension) else { return };
    let now = level.game_time(host).unwrap_or(0);
    let peaceful = level.difficulty(host) == Some("peaceful");
    if peaceful && crate::items::is_monster(host, event.kind) {
        return;
    }
    if delay >= now - joined {
        *event.result = Despawn::Deny;
    } else {
        with_state(|s| s.joined.remove(&id));
    }
}

/// `ASEvents.dumbMobsCantTeleport`: a movable no-AI mob (an enderman, a shulker) doesn't teleport on its own.
pub(crate) fn ender_teleport(event: &EnderEntityTeleportEvent<'_>) -> Flow {
    if with_state(|s| s.movable.contains(&event.entity)) { Flow::Cancel } else { Flow::Continue }
}

/// `ASEvents.split`: the parent is movable, so its children are: each child waiting to spawn is tagged, and
/// `entity_join_level` makes it movable (vanilla copies `NoAI` to the children; the AI pause it doesn't).
pub(crate) fn split(event: &mut MobSplitEvent<'_>) {
    if !with_state(|s| s.movable.contains(&event.parent)) {
        return;
    }
    let count = event.children.len();
    crate::debug(&format!("split {} x{count}", event.kind));
    for i in 0..count {
        if let Some(mut child) = event.children.get_mut(i) {
            let _ = child.add_tag(SPLIT_TAG);
        }
    }
}

/// `living_drops`: Echoing rolls the mob's loot table once more per level (`dropFromLootTable`), and Capturing on
/// the killer's weapon may add the mob's spawn egg (`handleCapturing`).
pub(crate) fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(entity) = host.entity(event.entity) else { return };
    let Some(at) = entity.position(host) else { return };
    let Some(level) = entity.level(host) else { return };
    let mut r = Rand::new(level.game_time(host).unwrap_or(0) as u64 ^ u64::from(event.entity).rotate_left(29));
    let killer = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32)).flatten().and_then(|e| host.living(e));
    let weapon = killer.and_then(|k| k.with_hand_item(host, Hand::Main, |stack| stack.project()).flatten());
    let echoes = ECHOING.get_existing(host, Holder::Entity(event.entity)).unwrap_or(0);
    crate::debug(&format!("drops {} causing {} direct {} killer {:?} weapon {:?} echoes {echoes}", event.kind, event.source.causing, event.source.direct, killer.map(|k| k.entity().id()), weapon.as_ref().map(|w| w.item().id(host))));
    // Each echo is `dropFromLootTable(level, source, true)`: the mob's own death table (its `DeathLootTable` override
    // too) rolled again with the death's damage source and the player credited with the kill (`LAST_DAMAGE_PLAYER`:
    // the killer, or the player who hurt it last, as a mob a player hit that then burned). NeoForge captures those
    // drops, so they join this list, where later mods see them.
    let credit = killer.map(|k| k.entity()).or_else(|| host.living(entity).and_then(|l| l.kill_credit(host)));
    let by_player = match credit {
        Some(k) if k.kind(&*host).is_some_and(|t| t.id(&*host).is_some_and(|id| id == "minecraft:player")) => k.uuid(host).and_then(|u| host.player(u)),
        _ => None,
    };
    if echoes > 0
        && let Ok(damage_type) = Identifier::parse(event.source.damage_type)
    {
        let causing = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32)).flatten();
        let direct = (event.source.direct > 0).then(|| host.entity(event.source.direct as u32)).flatten();
        let source = LootDamageSource::new(&damage_type, causing, direct);
        let mut rolled = 0;
        for _ in 0..echoes.min(64) {
            match entity.roll_death_loot(host, None, source, by_player) {
                Ok(items) => {
                    rolled += 1;
                    for stack in items {
                        event.drops.push(ItemDrop::new(stack, at, [r.next() * 0.2 - 0.1, 0.2, r.next() * 0.2 - 0.1], 10));
                    }
                }
                Err(e) => {
                    crate::debug(&format!("echo roll refused: {e}"));
                    break;
                }
            }
        }
        crate::debug(&format!("echo rolls {rolled}/{echoes}"));
    }
    // Capturing: `EnchantmentHelper.getHighestLevel(weapon, CAPTURING)`: level x the effect's 0.005.
    let Some(weapon) = weapon else { return };
    let Some(effect) = EnchantmentEffect::new("apothic_spawners:capturing") else { return };
    if !ItemResource::of(&weapon).has_enchantment_effect(host, effect) || blacklisted(host, event.kind) {
        return;
    }
    let level_of = crate::items::enchantment_level(&weapon, "apothic_spawners:capturing");
    if r.next() >= f64::from(level_of) * f64::from(CAPTURING_PER_LEVEL) {
        return;
    }
    let Ok(egg) = Identifier::parse(&format!("{}_spawn_egg", event.kind)) else { return };
    if let Some(key) = host.item_key(&egg)
        && let Some(stack) = ItemStack::new(key, 1)
    {
        event.drops.push(ItemDrop::new(stack, at, [r.next() * 0.2 - 0.1, 0.2, r.next() * 0.2 - 0.1], 10));
    }
}

/// The value of `apothic_spawners:capturing` in `data/apothic_spawners/enchantment/capturing.json`.
const CAPTURING_PER_LEVEL: f32 = 0.005;

/// `ASEvents.handleEchoingXp`: experience x (1 + echoes).
pub(crate) fn experience(host: &mut dyn ServerHost, event: &mut LivingExperienceDropEvent<'_>) {
    let echoes = ECHOING.get_existing(host, Holder::Entity(event.entity)).unwrap_or(0);
    if echoes > 0 {
        event.amount = event.amount.saturating_mul(1 + echoes);
    }
}

