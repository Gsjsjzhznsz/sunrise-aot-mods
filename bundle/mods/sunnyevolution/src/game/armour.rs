//! The chestpiece's shield and undying (07), and the Ender Dragon's drops (01). The shield lives in memory per
//! wearer (the damage hook gets no server host to edit items) and is written back to the chestpiece by its tick.

use super::util::*;
use super::with_state;
use crate::logic::modules::{self as m, Grid, Kind};
use crate::logic::shield::{Block, DamageKind, Shield};
use crate::logic::Pos;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Default)]
pub(crate) struct Wearer {
    pub shield: Shield,
    /// Undying's invulnerability: the server tick it ends.
    pub invulnerable_until: i64,
    pub now: i64,
}

static WEARERS: Mutex<Option<HashMap<u32, Wearer>>> = Mutex::new(None);

fn with_wearers<T>(f: impl FnOnce(&mut HashMap<u32, Wearer>) -> T) -> T {
    let mut g = WEARERS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// Our own kill damage (never stopped by undying): the void converts to it for chestpiece wearers.
pub(crate) const KILL: &str = "minecraft:out_of_world";

// The fallback tables hold exactly the vanilla 26.3 tag members (tools/validate_damage.py checks them).
fn magic(id: &str) -> bool {
    matches!(id, "minecraft:magic" | "minecraft:indirect_magic" | "minecraft:sonic_boom" | "minecraft:thorns")
}

fn bypasses_armour(id: &str) -> bool {
    matches!(id, "minecraft:on_fire" | "minecraft:in_wall" | "minecraft:cramming" | "minecraft:drown" | "minecraft:fly_into_wall"
        | "minecraft:generic" | "minecraft:wither" | "minecraft:dragon_breath" | "minecraft:starve" | "minecraft:fall"
        | "minecraft:ender_pearl" | "minecraft:freeze" | "minecraft:stalagmite" | "minecraft:magic" | "minecraft:indirect_magic"
        | "minecraft:out_of_world" | "minecraft:generic_kill" | "minecraft:sonic_boom" | "minecraft:outside_border")
}

fn bypasses_invulnerability(id: &str) -> bool {
    matches!(id, "minecraft:out_of_world" | "minecraft:generic_kill")
}

/// The damage hook: true cancels the hit (shield blocked it, or undying's invulnerability).
/// Is the damage type in a damage-type tag (mod types included)? None when tags are unavailable.
fn in_tag(level: &dyn LevelHost, damage_type: &str, tag: &str) -> Option<bool> {
    let t = Identifier::parse(tag).ok()?;
    let key = level.tags().key(&t)?;
    level.tags().damage_type_in_tag(damage_type, key.typed::<DamageTypeKey>())
}

pub(crate) fn incoming(level: &dyn LevelHost, entity: i32, damage_type: &str, container: &mut DamageContainer) -> bool {
    // The tags (vanilla's `minecraft:bypasses_armor`, `bypasses_invulnerability`; magic = the witch's resisted set),
    // or'd with the fixed vanilla table: while sunrise#6120 stands, a mod adding its damage types to a vanilla tag
    // (Tinkers) makes the engine drop that tag whole, so the tag alone would answer false for vanilla types.
    let either = |tag: &str, table: fn(&str) -> bool| in_tag(level, damage_type, tag).unwrap_or(false) || table(damage_type);
    // The warden's damage types bypass armour too (09; mod types stay out of vanilla tags while sunrise#6120 stands).
    let bypass = either("minecraft:bypasses_armor", bypasses_armour) || super::warden::bypasses_armour(damage_type);
    let invul = either("minecraft:bypasses_invulnerability", bypasses_invulnerability);
    let is_magic = either("minecraft:witch_resistant_to", magic);
    with_wearers(|w| {
        let Some(wear) = w.get_mut(&(entity as u32)) else { return false };
        if wear.invulnerable_until > wear.now && !invul {
            return true;
        }
        let kind = DamageKind::of(damage_type, bypass, is_magic, invul);
        match wear.shield.attack(kind, container.new_damage()) {
            Block::Blocked => true,
            Block::Through(left) => {
                let _ = container.set_new_damage(left);
                false
            }
            Block::Untouched => false,
        }
    })
}

/// The chestpiece tick's shield half: capacity and recharge from its modules, energy taken.
pub(crate) fn shield_tick(entity: u32, g: &Grid, stack: &ItemStack, energy: i64, t: i64) -> (i64, f64) {
    let cfg = super::config();
    with_wearers(|w| {
        let wear = w.entry(entity).or_default();
        wear.now = t;
        let controls = g.of(Kind::ShieldControl).count();
        let (cap, recharge_s) = g.shield();
        let s = &mut wear.shield;
        if controls == 0 || crate::logic::shield::conflict(controls) {
            s.capacity = 0.0;
            s.points = 0.0;
            return (0, 0.0);
        }
        let control = g.of(Kind::ShieldControl).next().map(|mo| m::values(mo.kind, mo.tier).shield_delay_s).unwrap_or(20.0);
        s.capacity = cap;
        s.rate = recharge_s / 20.0;
        s.delay = control * 20.0;
        s.enabled = super::screens::setting(stack, "shield_enabled", 1.0) != 0.0;
        s.hit_flash = (s.hit_flash - 0.1).max(0.0);
        if s.points == 0.0 && t % 200 == 0 {
            // restored from the item after a relog
            s.points = super::screens::setting(stack, "shield_points", 0.0).min(cap);
        }
        let cost = s.tick(cfg, energy);
        (cost, s.points)
    })
}

/// Undying (07): the first fully charged module in the chest item saves the wearer.
pub(crate) fn death(host: &mut dyn ServerHost, entity: u32, damage_type: &str) -> bool {
    if damage_type == KILL || damage_type == "minecraft:generic_kill" {
        return false;
    }
    let Some(e) = host.entity(entity) else { return false };
    let Some(uuid) = e.uuid(host) else { return false };
    if host.player(uuid).is_none() {
        return false;
    }
    let place = ItemPlace::PlayerSlot { player: uuid, slot: 102 };
    let Some(stack) = place.owned(host) else { return false };
    let Some(mut g) = super::items::grid(&*host, &stack) else { return false };
    let Some(i) = g.modules.iter().position(|mo| mo.kind == Kind::Undying && mo.state.charge >= m::undying(mo.tier).recharge_ticks) else {
        return false;
    };
    let tier = g.modules[i].tier;
    let u = m::undying(tier);
    g.modules[i].state.charge = 0;
    let stored = super::items::energy(&stack);
    super::items::edit_at(host, &place, |s| super::items::write_grid(s, &g, stored));
    if let Some(l) = host.living(e) {
        let hp = l.health(&*host).unwrap_or(0.0).max(0.0);
        let _ = l.set_health(host, hp + u.heal);
        if tier >= crate::logic::Tier::Radiant {
            let _ = e.extinguish_fire(host);
            let _ = l.remove_all_effects(host);
        }
    }
    let at = e.position(&*host).unwrap_or([0.0; 3]);
    if let Some(level) = host.player(uuid).and_then(|p| p.level(&*host)) {
        let _ = level.play_sound(host, "minecraft:item.totem.use", at, SoundSource::Players, 1.0, 1.0, None);
    }
    let t = host.player(uuid).and_then(|p| p.level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0);
    with_wearers(|w| {
        let wear = w.entry(entity).or_default();
        wear.invulnerable_until = t + u.invulnerable_ticks as i64;
        if g.has(Kind::ShieldControl) {
            wear.shield.boost += u.boost;
            wear.shield.boost_ticks = u.boost_ticks;
            wear.shield.max_boost = wear.shield.max_boost.max(u.boost);
        }
    });
    if let Some(p) = host.player(uuid) {
        let _ = p.action_bar(host, Text::translate("msg.sunnyevolution.undying.invulnerable",
            vec![Text::literal(format!("{:.1}", u.invulnerable_ticks as f64 / 20.0))]));
    }
    true
}

static DRAGONS: Mutex<Option<HashSet<u128>>> = Mutex::new(None);

/// The Ender Dragon's drops (01 "Ender Dragon kill"): each dragon once.
pub(crate) fn dragon_death(host: &mut dyn ServerHost, entity: u32, kind: &str) {
    if kind != "minecraft:ender_dragon" {
        return;
    }
    let Some(e) = host.entity(entity) else { return };
    dragon_drops(host, e);
}

/// Fallback while the base (Dev ba1f24e) lacks sunrise#6091: the dragon fires no `living_death` there, so every
/// 10 ticks the End's dragons are checked and one in its Dying phase (entered on the killing blow) drops. Both paths
/// meet in `dragon_drops`, which runs each dragon once, so this stays harmless once the event fires.
pub(crate) fn dragon_watch(host: &mut dyn ServerHost) {
    // The End's handle is kept and looked up again only once it reads as stale (perf budget: no level lookup by
    // name per tick).
    static END: Mutex<Option<LevelRef>> = Mutex::new(None);
    let kept = *END.lock().unwrap_or_else(|e| e.into_inner());
    let (level, time) = match kept.and_then(|l| l.game_time(&*host).map(|t| (l, t))) {
        Some(lt) => lt,
        None => {
            let Some(level) = host.level("minecraft:the_end") else { return };
            *END.lock().unwrap_or_else(|e| e.into_inner()) = Some(level);
            (level, level.game_time(&*host).unwrap_or(1))
        }
    };
    if time % 10 != 0 {
        return;
    }
    // Perf budget: no scan while the End has had no player for 600 ticks (vanilla stops ticking an empty level's
    // entities 300 ticks after the last player leaves, and a dragon's death takes 200), so no dragon can be dying.
    static EMPTY_FOR: AtomicU32 = AtomicU32::new(0);
    let mut anyone = false;
    let seen = level.visit_online_players(&*host, &mut |_| {
        anyone = true;
        std::ops::ControlFlow::Break(())
    });
    if seen.is_ok() && !anyone {
        if EMPTY_FOR.fetch_add(10, Ordering::Relaxed) >= 600 {
            return;
        }
    } else {
        EMPTY_FOR.store(0, Ordering::Relaxed);
    }
    static DRAGON: OnceLock<EntityTypeKey> = OnceLock::new();
    let dragon = entity_key_in(&DRAGON, &*host, "minecraft:ender_dragon");
    let mut dying = Vec::new();
    let _ = level.visit_entities_in(&*host, [-512.0, -64.0, -512.0], [512.0, 320.0, 512.0], &mut |e| {
        dying.push(e);
        std::ops::ControlFlow::Continue(())
    });
    dying.retain(|e| {
        let is_dragon = match dragon {
            Some(k) => e.kind(&*host) == Some(k),
            None => e.kind(&*host).and_then(|k| k.id(&*host)).is_some_and(|n| n.to_string() == "minecraft:ender_dragon"),
        };
        is_dragon && host.dragon(*e).and_then(|d| d.phase(&*host)) == Some(DragonPhase::Dying)
    });
    for e in dying {
        dragon_drops(host, e);
    }
}

fn dragon_drops(host: &mut dyn ServerHost, e: EntityRef) {
    let Some(uuid) = e.uuid(host) else { return };
    let first_time = DRAGONS.lock().unwrap_or_else(|x| x.into_inner()).get_or_insert_with(HashSet::new).insert(uuid);
    if !first_time {
        return;
    }
    let Some(level) = host.level("minecraft:the_end") else { return };
    let cfg = super::config();
    // The exit portal's centre column: (0, 0) in the vanilla fight; its top surface block.
    let top = (0..=255).rev().find(|y| {
        super::vault::block_id(&*host, level, Pos::new(0, *y, 0)).is_some_and(|b| b != "minecraft:air")
    }).unwrap_or(64);
    if let Some(heart) = stack_of(&*host, "sunnyevolution:drake_heart", 1)
        && let Ok(Some(item)) = level.spawn_item_with_motion(host, 0.5, top as f64 + 4.0, 0.5, heart, [0.0; 3], 10)
    {
        let _ = item.set_no_gravity(host, true);
        let _ = item.set_persistent(host, true);
        let mut c = Compound::new();
        c.insert(j("Age"), Tag::Short(-32768));
        let _ = item.merge_nbt(host, c);
    }
    let previously = host.dragon(e).and_then(|d| d.previously_killed(&*host)).unwrap_or(false);
    if cfg.egg_every_dragon_kill && previously
        && let Some(egg) = host.block_state_id("minecraft:dragon_egg")
    {
        let _ = level.set_block(host, [0, top + 1, -4], egg, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    let at = e.position(&*host).unwrap_or([0.0, 80.0, 0.0]);
    dust_shower(host, level, at, t_seed(uuid));
    let _ = with_state(|_| ());
}

fn t_seed(uuid: u128) -> u64 {
    (uuid as u64) ^ ((uuid >> 64) as u64)
}

/// The solarium dust shower: N = floor(0.9 M + U 0.2 M), each at an offset in {-2..1} with up to 0.15 motion.
pub(crate) fn dust_shower(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], seed: u64) {
    let m = super::config().boss_dust_drops.max(0) as f64;
    if m == 0.0 {
        return;
    }
    let mut rng = crate::logic::Rng(seed | 1);
    let n = (0.9 * m + rng.f64() * 0.2 * m).floor() as i64;
    for _ in 0..n {
        let Some(dust) = stack_of(&*host, "sunnyevolution:solarium_dust", 1) else { return };
        let o = [rng.range(-2, 1) as f64, rng.range(-2, 1) as f64, rng.range(-2, 1) as f64];
        let v = [(rng.f64() - 0.5) * 0.3, (rng.f64() - 0.5) * 0.3, (rng.f64() - 0.5) * 0.3];
        let _ = level.spawn_item_with_motion(host, at[0] + o[0], at[1] + o[1], at[2] + o[2], dust, v, 10);
    }
}
