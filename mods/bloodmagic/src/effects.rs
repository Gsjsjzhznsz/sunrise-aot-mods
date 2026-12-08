//! Blood Magic's mob effects that the rituals give (milestone 3): Soul Fray (PotionBloodMagic, a mark only), Soft
//! Fall (PotionSoftFall), Fire Fuse (PotionFireFuse) and Sacrificial Lamb (PotionSacrificialLamb).
//!
//! Java ticks the three active ones in `applyEffectTick`; Sunrise's effect tick may only heal, hurt and feed, so
//! their work runs in the entity's tick instead, for the entities given one (kept in a set, as `on_effect_added`
//! tells them), and every tick, as Java's `isDurationEffectTick` is always true:
//! - Soft Fall forgets the fall;
//! - Fire Fuse, in its last 3 ticks, explodes (radius amplifier + 1; blocks break when the entity may grief; Java's
//!   flame is added on the server's level, where it shows nothing);
//! - Sacrificial Lamb makes a pathfinding mob hunt monsters (Java's NearestAttackableTargetGoal on Monster: here the
//!   vanilla monsters by id) and charge them at twice its speed, and explode (radius 2 + 1.5 per amplifier, no
//!   blocks broken) once its target is within 2 blocks;
//! - Heavy Heart (PotionHeavyHeart) pulls down 0.03 a tick per level, and a fall counts more (distance and damage
//!   multiplier, both + level);
//! - Bounce (a fall over 1.5 blocks, not sneaking: no damage, and the player bounces back up as fast as they fell);
//! - Flight (PotionFlight) lets a player fly (fly speed 0.05 per level), and takes it back when it ends;
//! - Obsidian Cloak takes 20% per level off any damage but magic;
//! - Passivity (PotionPassivity: a dummy target goal at priority 0) keeps a mob from taking a target;
//! - Spectral Sight (MixinLivingEntity, on the client) outlines every living thing within 24 blocks, 32 more a level.
//!
//! Gravity, the Hard Cloak, Grounded and Suspended are their attribute modifiers (the effect files): gravity x1.5,
//! plus 3 armour toughness, no jump, and no gravity.

use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub const SOUL_FRAY: &str = "bloodmagic:soulfray";
pub const SOFT_FALL: &str = "bloodmagic:soft_fall";
pub const FIRE_FUSE: &str = "bloodmagic:firefuse";
pub const LAMB: &str = "bloodmagic:sacrificallamb";
pub const HEAVY_HEART: &str = "bloodmagic:heavy_heart";
pub const BOUNCE: &str = "bloodmagic:bounce";
pub const FLIGHT: &str = "bloodmagic:flight";
pub const OBSIDIAN_CLOAK: &str = "bloodmagic:obsidian_cloak";
pub const PASSIVITY: &str = "bloodmagic:passivity";
pub const SPECTRAL_SIGHT: &str = "bloodmagic:spectral_sight";

pub struct Effects {
    pub soul_fray: EffectKey,
    pub soft_fall: EffectKey,
    pub fire_fuse: EffectKey,
    pub lamb: EffectKey,
    pub heavy_heart: EffectKey,
    pub bounce: EffectKey,
    pub flight: EffectKey,
    pub obsidian_cloak: EffectKey,
    pub passivity: EffectKey,
    pub spectral_sight: EffectKey,
}

/// What the hooks without a host read, as of the entity's last tick: (heavy heart level, bouncing, vertical speed,
/// sneaking).
type Fall = (i32, bool, f64, bool);
static FALLS: Mutex<Option<HashMap<u32, Fall>>> = Mutex::new(None);
/// Obsidian cloak's level by entity.
static CLOAKS: Mutex<Option<HashMap<u32, i32>>> = Mutex::new(None);
/// Mobs under Passivity.
static PASSIVE: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
/// Players flying by the effect (so it's taken back once).
static FLYING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
/// A bounce to give on the entity's next tick (the speed up).
static BOUNCES: Mutex<Option<HashMap<u32, f64>>> = Mutex::new(None);

fn with<T: Default, R>(m: &Mutex<Option<T>>, f: impl FnOnce(&mut T) -> R) -> R {
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(T::default))
}

/// onLivingFall: heavy heart's extra distance and damage, bounce's none (and its bounce queued). Whether the fall
/// is cancelled.
pub fn fall(entity: u32, distance: &mut f64, multiplier: &mut f32) -> bool {
    let Some((heavy, bounce, falling_speed, sneaking)) = with(&FALLS, |m| m.get(&entity).copied()) else { return false };
    if heavy > 0 {
        *multiplier += heavy as f32;
        *distance += f64::from(heavy);
    }
    if bounce {
        *multiplier = 0.0;
        if !sneaking && *distance > 1.5 {
            with(&BOUNCES, |m| m.insert(entity, falling_speed.abs()));
            return true;
        }
    }
    false
}

/// Obsidian Cloak on damage that isn't magic.
pub fn cloak(entity: u32, damage_type: &str, damage: f32) -> Option<f32> {
    if damage_type == "minecraft:magic" {
        return None;
    }
    let level = with(&CLOAKS, |m| m.get(&entity).copied())?;
    Some(damage * (1.0 - 0.2 * (1 + level) as f32).max(0.0))
}

/// Passivity: the mob takes no target.
pub fn passive(entity: u32) -> bool {
    with(&PASSIVE, |s| s.contains(&entity))
}

static EFFECTS: OnceLock<Effects> = OnceLock::new();

pub fn get() -> Option<&'static Effects> {
    EFFECTS.get()
}

/// The entities given one of the ticking effects, by id (unique across the server's levels).
static TICKING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
/// Whether any entity is watched (read on every entity's tick, before the lock).
static ANY: AtomicBool = AtomicBool::new(false);

/// The Monster class's vanilla members, for the lamb's hunt.
const MONSTERS: [&str; 27] = [
    "minecraft:zombie", "minecraft:husk", "minecraft:drowned", "minecraft:zombie_villager", "minecraft:skeleton",
    "minecraft:stray", "minecraft:bogged", "minecraft:wither_skeleton", "minecraft:creeper", "minecraft:spider",
    "minecraft:cave_spider", "minecraft:enderman", "minecraft:endermite", "minecraft:silverfish", "minecraft:witch",
    "minecraft:blaze", "minecraft:pillager", "minecraft:vindicator", "minecraft:evoker", "minecraft:ravager",
    "minecraft:vex", "minecraft:piglin_brute", "minecraft:zombified_piglin", "minecraft:guardian",
    "minecraft:elder_guardian", "minecraft:breeze", "minecraft:creaking",
];

pub fn register(r: &mut dyn Registrar) -> [EffectKey; 8] {
    let effects = Effects {
        soul_fray: r.effect_key(SOUL_FRAY),
        soft_fall: r.effect_key(SOFT_FALL),
        fire_fuse: r.effect_key(FIRE_FUSE),
        lamb: r.effect_key(LAMB),
        heavy_heart: r.effect_key(HEAVY_HEART),
        bounce: r.effect_key(BOUNCE),
        flight: r.effect_key(FLIGHT),
        obsidian_cloak: r.effect_key(OBSIDIAN_CLOAK),
        passivity: r.effect_key(PASSIVITY),
        spectral_sight: r.effect_key(SPECTRAL_SIGHT),
    };
    let ticking = [
        effects.soft_fall,
        effects.fire_fuse,
        effects.lamb,
        effects.heavy_heart,
        effects.bounce,
        effects.flight,
        effects.obsidian_cloak,
        effects.passivity,
    ];
    let _ = EFFECTS.set(effects);
    ticking
}

pub fn forget_world() {
    *TICKING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    ANY.store(false, Ordering::Relaxed);
    *FALLS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CLOAKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *PASSIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *FLYING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *BOUNCES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `on_effect_added` for a ticking effect: the entity is watched, and a lamb gets its goals.
pub fn added(host: &mut dyn ServerHost, effect: EffectKey, entity: LivingRef) {
    let Some(effects) = EFFECTS.get() else { return };
    let e = entity.entity();
    let id = e.id();
    TICKING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(id);
    ANY.store(true, Ordering::Relaxed);
    if effect == effects.lamb
        && let Some(mob) = host.mob(e)
    {
        let prey = MobFilter::Species(MONSTERS.iter().map(|s| (*s).to_owned()).collect());
        let _ = mob.add_target_goal(host, 2, &GoalSpec::NearestTarget { prey, must_see: false, must_reach: false, interval: 10 });
        let _ = mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 2.0, follow_unseen: false });
    }
}

/// The entity's tick, for a watched entity: what its effects do (see the module doc).
pub fn entity_tick(host: &mut dyn ServerHost, id: u32) {
    if !ANY.load(Ordering::Relaxed) {
        return;
    }
    let watched = TICKING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|s| s.contains(&id));
    if !watched {
        return;
    }
    let (Some(effects), Some(e)) = (EFFECTS.get(), host.entity(id)) else { return };
    let living = LivingRef::new(e);
    let soft = living.effect(&*host, effects.soft_fall);
    let fuse = living.effect(&*host, effects.fire_fuse);
    let lamb = living.effect(&*host, effects.lamb);
    let heavy = living.effect(&*host, effects.heavy_heart);
    let bounce = living.effect(&*host, effects.bounce);
    let flight = living.effect(&*host, effects.flight);
    let cloak = living.effect(&*host, effects.obsidian_cloak);
    let passivity = living.effect(&*host, effects.passivity);
    let watching_more = heavy.is_some() || bounce.is_some() || flight.is_some() || cloak.is_some() || passivity.is_some();
    // The maps the host-less hooks read.
    if heavy.is_some() || bounce.is_some() {
        let vy = e.delta_movement(&*host).map_or(0.0, |v| v[1]);
        let sneaking = e.is_shift_key_down(&*host).unwrap_or(false);
        with(&FALLS, |m| m.insert(id, (heavy.as_ref().map_or(0, |h| h.amplifier + 1), bounce.is_some(), vy, sneaking)));
    } else {
        with(&FALLS, |m| m.remove(&id));
    }
    match &cloak {
        Some(c) => with(&CLOAKS, |m| m.insert(id, c.amplifier)),
        None => with(&CLOAKS, |m| m.remove(&id)),
    };
    if passivity.is_some() {
        with(&PASSIVE, |s| s.insert(id));
    } else {
        with(&PASSIVE, |s| s.remove(&id));
    }
    if let Some(speed) = with(&BOUNCES, |m| m.remove(&id))
        && let Some(v) = e.delta_movement(&*host)
    {
        let _ = crate::util::set_synced_delta_movement(host, e, [v[0], speed, v[2]]);
    }
    if let Some(h) = &heavy
        && let Some(v) = e.delta_movement(&*host)
    {
        let _ = crate::util::set_synced_delta_movement(host, e, [v[0], v[1] - 0.03 * f64::from(h.amplifier + 1), v[2]]);
    }
    // Flight: the player may fly while it lasts (PotionFlight's add/remove).
    if let Some(p) = e.uuid(host).and_then(|u| host.player(u)) {
        let was = with(&FLYING, |s| s.contains(&id));
        if let Some(f) = &flight {
            if let Some(mut abilities) = p.abilities(&*host) {
                let speed = 0.05 * (f.amplifier + 1) as f32;
                if !abilities.may_fly || abilities.fly_speed != speed {
                    abilities.may_fly = true;
                    abilities.fly_speed = speed;
                    let _ = p.set_abilities(host, abilities);
                }
            }
            let _ = e.reset_fall_distance(host);
            with(&FLYING, |s| s.insert(id));
        } else if was {
            if let Some(mut abilities) = p.abilities(&*host) {
                let creative = p.is_creative(&*host).unwrap_or(false);
                abilities.may_fly = creative;
                abilities.flying = abilities.flying && creative;
                abilities.fly_speed = 0.05;
                let _ = p.set_abilities(host, abilities);
            }
            with(&FLYING, |s| s.remove(&id));
        }
    }
    if soft.is_none() && fuse.is_none() && lamb.is_none() && !watching_more || !e.is_alive(&*host).unwrap_or(false) {
        if let Some(s) = TICKING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            s.remove(&id);
            ANY.store(!s.is_empty(), Ordering::Relaxed);
        }
        return;
    }
    if soft.is_some() {
        let _ = e.reset_fall_distance(host);
    }
    let (Some(level), Some(at)) = (e.level(&*host), e.position(&*host)) else { return };
    if let Some(fuse) = fuse
        && fuse.duration <= 3
    {
        let _ = level.explode(host, None, at, (fuse.amplifier + 1) as f32, false, ExplosionInteraction::Mob, ExplosionSettings::default());
    }
    if let (Some(lamb), Some(mob)) = (lamb, host.mob(e))
        && let Some(target) = mob.target(&*host)
        && let Some(there) = target.entity().position(&*host)
        && e.distance_to_sqr(&*host, there).unwrap_or(f64::MAX) < 4.0
    {
        let height = e.dimensions(&*host).map_or(0.0, |d| d[1]);
        let radius = 2.0 + lamb.amplifier as f32 * 1.5;
        let center = [at[0], at[1] + height / 16.0, at[2]];
        let _ = level.explode(host, None, center, radius, false, ExplosionInteraction::None, ExplosionSettings::default());
    }
}

/// The local player's Spectral Sight reach (blocks) and position, refreshed each client tick so the per-frame
/// outline check is a distance test (None: no sight).
static SIGHT: Mutex<Option<(f64, [f64; 3])>> = Mutex::new(None);

pub fn client_tick(host: &dyn ClientHost) {
    let sight = (|| {
        let effects = EFFECTS.get()?;
        let me = host.local_player()?;
        let s = LivingRef::new(me.entity()).effect(host, effects.spectral_sight)?;
        Some((f64::from(s.amplifier * 32 + 24), me.entity().position(host)?))
    })();
    *SIGHT.lock().unwrap_or_else(|e| e.into_inner()) = sight;
}

/// MixinLivingEntity.isCurrentlyGlowing: with Spectral Sight, the living things within 24 + 32 x level blocks of the
/// local player glow (white, as an entity without a team).
pub fn spectral(host: &dyn ClientHost, entity: u32) -> bool {
    let Some((distance, b)) = *SIGHT.lock().unwrap_or_else(|e| e.into_inner()) else { return false };
    let Some(e) = host.entity(entity) else { return false };
    if host.living(e).is_none() {
        return false;
    }
    let Some(a) = e.position(host) else { return false };
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= distance * distance
}
