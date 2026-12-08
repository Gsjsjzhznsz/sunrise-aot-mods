//! Weapons and drops (07): the sword and staff sweep, the modular bow and its energy arrows, the junk filter, and the
//! chestpiece's shield bubble.
//!
//! Energy arrows are vanilla arrow entities driven by our rules: the bow sets their speed, damage, critical flag and
//! penetration (pierce level), and their gravity compensation is applied each server tick from here.

use super::util::*;
use crate::logic::items as rules;
use crate::logic::modules::{self as m, Host as HostKind, Kind};
use mod_api::*;
use std::sync::Mutex;

// ---- Sweep -----------------------------------------------------------------------------------------------------------

/// Sword and staff with an AoE module (07 "Sweep"): other living entities within the attack AoE radius around the
/// target, in a 100-degree cone in front of the player, not closer than 1 block, each take the hit and cost energy.
pub(crate) fn sweep(host: &mut dyn ServerHost, uuid: u128, target: u32) {
    let Some(player) = host.player(uuid) else { return };
    let Some(level) = player.level(&*host) else { return };
    let Some(stack) = main_hand(&*host, player) else { return };
    let Some(g) = super::items::grid(&*host, &stack) else { return };
    if !g.host.sweeps() || g.aoe() == 0 {
        return;
    }
    let radius = super::screens::setting(&stack, "attack_aoe", 1.5 * g.aoe() as f64).clamp(0.0, 1.5 * g.aoe() as f64);
    if radius <= 0.0 {
        return;
    }
    let Some(t) = host.entity(target) else { return };
    let Some(tp) = t.position(&*host) else { return };
    let pe = player.entity();
    let pp = pe.position(&*host).unwrap_or(tp);
    let look = pe.view_vector(&*host).unwrap_or([0.0, 0.0, 1.0]);
    let cfg = super::config();
    let creative = player.is_creative(&*host).unwrap_or(false);
    let damage = rules::attack_damage(cfg, g.host, g.tier, g.damage(), super::items::energy(&stack)) as f32;
    let mut victims = Vec::new();
    let _ = level.visit_entities_in(&*host, [tp[0] - radius, tp[1] - 0.25, tp[2] - radius], [tp[0] + radius, tp[1] + 0.25 + 2.0, tp[2] + radius], &mut |e| {
        victims.push(e);
        std::ops::ControlFlow::Continue(())
    });
    for e in victims {
        if e.id() == target || e.id() == pe.id() || host.living(e).is_none() {
            continue;
        }
        let Some(ep) = e.position(&*host) else { continue };
        let d = [ep[0] - pp[0], ep[2] - pp[2]];
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if len < 1.0 {
            continue;
        }
        let hl = (look[0] * look[0] + look[2] * look[2]).sqrt().max(1e-9);
        let cos = (d[0] * look[0] + d[1] * look[2]) / (len * hl);
        if cos < (50.0f64).to_radians().cos() {
            continue;
        }
        let dist = ((ep[0] - tp[0]).powi(2) + (ep[2] - tp[2]).powi(2)).sqrt();
        if dist > radius || (ep[1] - tp[1]).abs() > 0.25 + 1.0 {
            continue;
        }
        // Energy per extra target; stop when it runs out.
        if !creative {
            let have = main_hand(&*host, player).map_or(0, |s| super::items::energy(&s));
            let cost = rules::energy_per_hit(cfg, g.host, damage as f64);
            if have < cost {
                break;
            }
            super::items::hit_paid(host, uuid);
        }
        let _ = e.hurt(host, "minecraft:player_attack", damage, Some(pe), Some(pe));
    }
}

// ---- Bow --------------------------------------------------------------------------------------------------------------

fn bow_values(g: &m::Grid) -> (f64, f64, f64, f64, f64, f64) {
    let (v, a, p, d, gr) = g.projectile();
    (g.speed(), v, a, p, d, gr)
}

fn has_enchant(stack: &ItemStack, id: &str) -> bool {
    let Some(c) = stack.components() else { return false };
    match c.as_nbt().get(&j("minecraft:enchantments")) {
        Some(Tag::Compound(e)) => {
            e.contains_key(&j(id)) || matches!(e.get(&j("levels")), Some(Tag::Compound(l)) if l.contains_key(&j(id)))
        }
        _ => false,
    }
}

/// The level of enchantment `id` on the stack (0 when absent), in either component shape.
fn enchant_level(stack: &ItemStack, id: &str) -> i32 {
    let Some(c) = stack.components() else { return 0 };
    let lv = |t: Option<&Tag>| match t {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Short(v)) => *v as i32,
        Some(Tag::Byte(v)) => *v as i32,
        _ => 0,
    };
    match c.as_nbt().get(&j("minecraft:enchantments")) {
        Some(Tag::Compound(e)) => match e.get(&j(id)) {
            Some(t) => lv(Some(t)),
            None => match e.get(&j("levels")) {
                Some(Tag::Compound(l)) => lv(l.get(&j(id))),
                _ => 0,
            },
        },
        _ => 0,
    }
}

/// The first arrow in the inventory: (slot, stack).
fn find_arrow(host: &mut dyn ServerHost, uuid: u128) -> Option<(i32, ItemStack)> {
    for slot in std::iter::once(-106).chain(0..36) {
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let Some(s) = place.owned(host) else { continue };
        let id = id_of(&*host, &s);
        if id == "minecraft:arrow" || id == "minecraft:spectral_arrow" || id == "minecraft:tipped_arrow" {
            return Some((slot, s));
        }
    }
    None
}

/// Start drawing (07 "Bow"): needs arrows (or Infinity / creative) and the shot energy.
pub(crate) fn bow_use(host: &mut dyn ServerHost, uuid: u128, hand: Hand) -> bool {
    let Some(player) = host.player(uuid) else { return false };
    let Some(stack) = main_hand(&*host, player) else { return false };
    let Some(g) = super::items::grid(&*host, &stack) else { return false };
    if g.host != HostKind::Bow {
        return false;
    }
    let creative = player.is_creative(&*host).unwrap_or(false);
    let (_, v, _, _, d, _) = bow_values(&g);
    if !creative && super::items::energy(&stack) < rules::shot_energy(super::config(), d, v) {
        return false;
    }
    if !creative && !has_enchant(&stack, "minecraft:infinity") && find_arrow(host, uuid).is_none() {
        return false;
    }
    host.living(player.entity()).is_some_and(|l| l.start_using_item(host, hand))
}

/// An energy arrow in flight (07 "Energy arrow"): what the bow set when it fired, and what has happened since.
struct Arrow {
    id: u32,
    /// Initial speed and gravity compensation.
    v0: f64,
    g: f64,
    tier: crate::logic::Tier,
    /// Penetration count n.
    n: u8,
    /// The bow has a proj_anti_immune module.
    anti_immune: bool,
    /// The bow's Punch level (knockback 0.6 per level on an entity hit).
    punch: i32,
    /// Entities hit so far, and block penetration already used up.
    hits: u8,
    used: u8,
    hit_ids: Vec<u32>,
}

/// The energy arrows in flight, by entity id. Only these follow our rules.
static ARROWS: Mutex<Vec<Arrow>> = Mutex::new(Vec::new());

fn with_arrow<R>(id: u32, f: impl FnOnce(&mut Arrow) -> R) -> Option<R> {
    ARROWS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|a| a.id == id).map(f)
}

/// An energy arrow's tier (the warden crystals' eclipse-tier rule, 09), None for any other projectile.
pub(crate) fn arrow_tier(id: u32) -> Option<crate::logic::Tier> {
    with_arrow(id, |a| a.tier)
}

/// The crit particle's key, resolved at setup (`register_particles`).
static CRIT: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

/// Call from `game::register` next to the other particle keys: `combat::register_particles(r);`
pub(crate) fn register_particles(r: &mut dyn Registrar) {
    let _ = CRIT.set(r.particle_key("minecraft:crit"));
}

/// Targets the "ignore projectile immunity" flag matters for (cfg `antiImmuneTargets`, 12). The config has no such
/// field yet, so these are its defaults.
const ANTI_IMMUNE_DEFAULT: [&str; 5] =
    ["minecraft:enderman", "minecraft:wither", "minecraft:ender_dragon", "minecraft:shulker", "sunnyevolution:warden_wither"];

/// Release: power from the draw time, the arrow from the inventory, energy per shot.
pub(crate) fn bow_release(host: &mut dyn ServerHost, uuid: u128, ticks: i32) {
    let Some(player) = host.player(uuid) else { return };
    let Some(stack) = main_hand(&*host, player) else { return };
    let Some(g) = super::items::grid(&*host, &stack) else { return };
    if g.host != HostKind::Bow {
        return;
    }
    let cfg = super::config();
    let (s, v, a, p, d, gr) = bow_values(&g);
    let full = rules::full_draw(s);
    let power = rules::bow_power(ticks, full, v);
    if power < 0.1 {
        return;
    }
    let creative = player.is_creative(&*host).unwrap_or(false);
    let infinite = creative || has_enchant(&stack, "minecraft:infinity");
    let arrow = find_arrow(host, uuid);
    let (arrow_slot, arrow_stack) = match arrow {
        Some((slot, s)) => (Some(slot), s),
        None if infinite => (None, match stack_of(&*host, "minecraft:arrow", 1) { Some(s) => s, None => return }),
        None => return,
    };
    let arrow_id = id_of(&*host, &arrow_stack);
    let base = 2.0 * (1.0 + d);
    let cost = rules::shot_cost(cfg, base, power);
    if !creative && super::items::energy(&stack) < cost {
        return;
    }
    let Some(living) = host.living(player.entity()) else { return };
    let entity_type = if arrow_id == "minecraft:spectral_arrow" { "minecraft:spectral_arrow" } else { "minecraft:arrow" };
    let one = with_count(&arrow_stack, 1).unwrap_or(arrow_stack.clone());
    let Some(proj) = host.spawn_projectile_from_rotation(living, &ident(entity_type), &one, 0.0, (power * 3.0) as f32, (1.0 - a).max(0.0) as f32) else {
        return;
    };
    let base_now = proj.base_damage(&*host).unwrap_or(2.0);
    let _ = proj.set_base_damage(host, base_now * (1.0 + d));
    if power >= 1.0 {
        let _ = proj.set_critical(host, true);
    }
    let mut rng = crate::logic::Rng(uuid as u64 ^ host.players().acting_player().map_or(7, |_| 13));
    let n = rules::penetration_count(p, &mut rng);
    if n > 0 {
        let _ = proj.set_pierce_level(host, n.min(127) as i8);
    }
    if infinite && arrow_id == "minecraft:arrow" {
        let _ = proj.set_pickup(host, ArrowPickup::CreativeOnly);
    }
    if arrow_id == "minecraft:arrow" || arrow_id == "minecraft:spectral_arrow" {
        ARROWS.lock().unwrap_or_else(|e| e.into_inner()).push(Arrow {
            id: proj.entity().id(),
            v0: power * 3.0,
            g: gr,
            tier: g.tier,
            n,
            anti_immune: g.of(Kind::ProjAntiImmune).next().is_some(),
            punch: enchant_level(&stack, "minecraft:punch"),
            hits: 0,
            used: 0,
            hit_ids: Vec::new(),
        });
    }
    // The arrow (not with Infinity on a plain arrow, nor in creative) and the energy.
    if !(infinite && arrow_id == "minecraft:arrow") && !creative && let Some(slot) = arrow_slot {
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let res = ItemResource::of(&arrow_stack);
        let _ = host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) });
    }
    if !creative {
        let slot = player.selected_slot(&*host).unwrap_or(0) as i32;
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let e = super::items::energy(&stack);
        super::items::edit_at(host, &place, |st| super::items::write_grid(st, &g, (e - cost).max(0)));
    }
    if let Some(level) = player.level(&*host) {
        let at = player.entity().position(&*host).unwrap_or([0.0; 3]);
        let _ = level.play_sound(host, "minecraft:entity.arrow.shoot", at, SoundSource::Players, 1.0, 1.0 / (1.2 + power as f32 * 0.5), None);
    }
}

/// Server tick: energy arrows in flight get gravity back only as they slow (07 "Energy arrow").
pub(crate) fn arrows_tick(host: &mut dyn ServerHost) {
    let ids: Vec<(u32, f64, f64)> = ARROWS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|a| (a.id, a.v0, a.g)).collect();
    let mut gone = Vec::new();
    for (id, v0, g) in ids {
        let Some(e) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if g <= 0.0 {
            continue;
        }
        let Some(v) = e.delta_movement(&*host) else { continue };
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if speed < 0.05 || e.on_ground(&*host).unwrap_or(false) {
            continue; // stuck in a block or stopped
        }
        // Vanilla takes 0.05 a tick; give back what our rule keeps off.
        let back = 0.05 - rules::arrow_gravity(speed, v0, g);
        if back > 0.0 {
            let _ = e.set_delta_movement(host, [v[0], v[1] + back, v[2]]);
        }
    }
    if !gone.is_empty() {
        ARROWS.lock().unwrap_or_else(|e| e.into_inner()).retain(|a| !gone.contains(&a.id));
    }
}

// ---- Energy arrow impacts ---------------------------------------------------------------------------------------------

fn kind_id(host: &dyn Host, e: EntityRef) -> String {
    e.kind(host).and_then(|k| k.id(host)).map(|n| n.to_string()).unwrap_or_default()
}

/// One arrow hit on `target`: the tier's arrow damage type, or its unblockable variant with no direct entity when the
/// arrow ignores projectile immunity and the target is on the list (07 "Damage types").
fn arrow_hurt(host: &mut dyn ServerHost, tier: crate::logic::Tier, anti_immune: bool, target: EntityRef, kind: &str, arrow: EntityRef, owner: Option<EntityRef>, amount: f32) {
    if anti_immune && ANTI_IMMUNE_DEFAULT.contains(&kind) {
        let _ = target.hurt(host, &format!("sunnyevolution:{}_arrow_unblockable", tier.name()), amount, None, owner);
    } else {
        let _ = target.hurt(host, &format!("sunnyevolution:{}_arrow", tier.name()), amount, Some(arrow), owner);
    }
    if arrow.is_on_fire(&*host).unwrap_or(false) && kind != "minecraft:enderman" {
        let _ = target.set_remaining_fire_ticks(host, 100);
    }
    if let Some(l) = host.living(target) {
        let n = l.arrow_count(host).unwrap_or(0);
        let _ = l.set_arrow_count(host, n + 1);
    }
}

/// `projectile_impact` for our arrows. Returns true to cancel the vanilla impact: the hit is then ours (damage type,
/// piercing, shield breaking), and a cancelled impact leaves the arrow flying. A block hit is left to vanilla (the
/// arrow sticks) after the shrapnel rule ran.
pub(crate) fn arrow_impact(host: &mut dyn ServerHost, e: &ProjectileImpactEvent<'_>) -> bool {
    let Some(arrow_ent) = host.entity(e.projectile) else { return false };
    let Some(proj) = host.projectile(arrow_ent) else { return false };
    let Some((tier, n, hits, used, anti, hit_ids, punch)) =
        with_arrow(e.projectile, |a| (a.tier, a.n, a.hits, a.used, a.anti_immune, a.hit_ids.clone(), a.punch))
    else {
        return false;
    };
    let owner = if e.owner != 0 { host.entity(e.owner) } else { None };
    let v = arrow_ent.delta_movement(&*host).unwrap_or([0.0; 3]);
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let base = proj.base_damage(&*host).unwrap_or(2.0);
    let crit = proj.critical(&*host).unwrap_or(false);
    let mut rng = crate::logic::Rng(((e.projectile as u64) << 8) ^ (hits as u64 + 1) ^ speed.to_bits());
    let amount = (speed * base).ceil();

    if let Some(victim) = e.entity {
        if hit_ids.contains(&victim) {
            return true; // already hit: fly on
        }
        let Some(target) = host.entity(victim) else { return false };
        // Team rule: a player the shooter may not harm (pvp off, allies without friendly fire) is passed through,
        // no damage and no hit counted; the cancelled impact leaves the arrow flying.
        if e.entity_kind == "minecraft:player" {
            let shooter_id = owner.and_then(|o| o.uuid(host));
            let victim_id = target.uuid(host);
            if let (Some(su), Some(vu)) = (shooter_id, victim_id)
                && let (Some(shooter), Some(victim_player)) = (host.player(su), host.player(vu))
                && shooter.can_harm(&*host, victim_player) == Some(false)
            {
                return true;
            }
        }
        let ender = e.entity_kind == "minecraft:enderman";
        // With n = 0 the first hit ends it; with n > 0 it hits n + 1 entities and is removed at the next.
        if !ender && hits as u32 > n as u32 {
            let _ = arrow_ent.discard(host);
            return true;
        }
        // Shield breaking: n >= 2 against a player raising a shield.
        if n >= 2 && e.entity_kind == "minecraft:player" && host.living(target).is_some_and(|l| l.is_blocking(&*host).unwrap_or(false)) {
            if let Some(uuid) = target.uuid(host)
                && let Some(pl) = host.player(uuid)
            {
                let _ = pl.set_item_cooldown(host, "minecraft:shield", 100);
            }
            if let Some(l) = host.living(target) {
                let _ = l.release_using_item(host);
            }
        }
        let mut dmg = amount;
        if crit {
            dmg += (rng.f64() * (amount / 2.0 + 1.0)).floor();
        }
        arrow_hurt(host, tier, anti, target, e.entity_kind, arrow_ent, owner, dmg as f32);
        // Punch (vanilla arrow): a push of 0.6 per level along the arrow's horizontal motion, scaled by
        // (1 - knockback resistance), plus 0.1 upward, added to the target's motion.
        if punch > 0 && let Some(l) = host.living(target) {
            let h = (v[0] * v[0] + v[2] * v[2]).sqrt();
            let resist = l.attribute_value(&*host, "minecraft:knockback_resistance").unwrap_or(0.0).clamp(0.0, 1.0);
            let k = punch as f64 * 0.6 * (1.0 - resist);
            if h > 1e-6 && k > 0.0 && let Some(cur) = target.delta_movement(&*host) {
                let _ = target.set_delta_movement(host, [cur[0] + v[0] / h * k, cur[1] + 0.1, cur[2] + v[2] / h * k]);
            }
        }
        let done = with_arrow(e.projectile, |a| {
            a.hit_ids.push(victim);
            if !ender {
                a.hits += 1;
            }
            !ender && n == 0
        });
        if done == Some(true) {
            let _ = arrow_ent.discard(host);
        }
        return true;
    }

    // A block: shrapnel (07 "Hitting blocks").
    let Some(r) = rules::shrapnel(n, used, hits, tier) else { return false };
    if speed < 1e-6 {
        return false;
    }
    let dir = [v[0] / speed, v[1] / speed, v[2] / speed];
    let rf = r as f64;
    let p = [e.at[0] + dir[0] * 0.25 * rf, e.at[1] + dir[1] * 0.25 * rf, e.at[2] + dir[2] * 0.25 * rf];
    with_arrow(e.projectile, |a| a.used = a.used.saturating_add(r));
    let Some(level) = arrow_ent.level(&*host) else { return false };
    let clear = level
        .has_collisions(&*host, [p[0] - 0.01, p[1] - 0.01, p[2] - 0.01, p[0] + 0.01, p[1] + 0.01, p[2] + 0.01])
        == Some(false);
    if clear {
        let _ = level.play_sound(host, "minecraft:block.ancient_debris.break", e.at, SoundSource::Blocks, 1.0, 1.0, None);
        if let Some(&k) = CRIT.get() {
            for _ in 0..25 {
                // Count 0: one particle whose motion is the offset times the speed, so they spray forward.
                let d = [dir[0] + (rng.f64() - 0.5) * 0.4, dir[1] + (rng.f64() - 0.5) * 0.4, dir[2] + (rng.f64() - 0.5) * 0.4];
                let _ = level.send_particles(host, &ParticleOptions::simple(k), None, e.at, d, 1.0, 0);
            }
        }
        let to = [e.at[0] + dir[0] * rf, e.at[1] + dir[1] * rf, e.at[2] + dir[2] * rf];
        let owner_id = e.owner;
        let found = {
            let h: &dyn ServerHost = &*host;
            level.ray_trace_nearest_entity(h, e.at, to, 0.3, Some(arrow_ent), &mut |x| x.id() != owner_id && h.living(x).is_some())
        };
        if let Ok(Some(hit)) = found {
            let kind = kind_id(&*host, hit.entity);
            arrow_hurt(host, tier, anti, hit.entity, &kind, arrow_ent, owner, (0.75 * amount) as f32);
        }
    }
    // The arrow stops in the block like a vanilla arrow, without crit or Piercing.
    let _ = proj.set_critical(host, false);
    let _ = proj.set_pierce_level(host, 0);
    false
}

// ---- Junk filter ------------------------------------------------------------------------------------------------------

/// Drops of blocks broken with a tool carrying a junk filter: items matching its filters are destroyed.
pub(crate) fn junk_filter(tool: Option<&ItemStack>, drops: &mut Vec<ItemDrop>) {
    let Some(tool) = tool else { return };
    let Some(g) = super::items::grid_cached(tool) else { return };
    let mut filters: Vec<String> = Vec::new();
    for mo in g.of(Kind::JunkFilter) {
        if mo.state.settings.iter().any(|(k, v)| k == "enabled" && *v == 0.0) {
            continue;
        }
        filters.extend(mo.state.filters.iter().cloned());
    }
    if filters.is_empty() {
        return;
    }
    drops.retain(|d| cached_item_id(d.stack.item()).is_none_or(|id| !filters.iter().any(|f| f == id)));
}

// ---- Shield bubble ----------------------------------------------------------------------------------------------------

/// The bubble's quads prepared for this frame's view (`prepare_render_buffers`), drawn at their stage.
static BUBBLE: Mutex<Option<PreparedWorldDraw>> = Mutex::new(None);

/// The local wearer's bubble (07 "Shield" visual): tier colour, alpha by points, drawn after translucent blocks.
/// Its quads are prepared with the frame's buffers and drawn in the stage's pass (`shield_bubble_draw`).
pub(crate) fn shield_bubble(host: &dyn ClientHost, event: &mut PrepareRenderBuffersEvent<'_>) {
    let quads = bubble_quads(host);
    let prepared = if quads.is_empty() { None } else { event.context.quads(RenderLevelStage::AfterTranslucentBlocks, &quads).ok() };
    *BUBBLE.lock().unwrap_or_else(|e| e.into_inner()) = prepared;
}

/// The prepared bubble, drawn after translucent blocks.
pub(crate) fn shield_bubble_draw(event: &mut RenderLevelStageEvent<'_>) {
    if event.stage != RenderLevelStage::AfterTranslucentBlocks {
        return;
    }
    let Some(batch) = BUBBLE.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    if let Some(pass) = event.context.world_pass() {
        let _ = pass.draw(batch);
    }
}

/// Other players near the camera wearing a shielded chestpiece, found at most every 10 ticks (perf budget: no
/// entity scan per frame), with when they were last looked for.
static OTHER_WEARERS: Mutex<(Option<std::time::Instant>, Vec<EntityRef>)> = Mutex::new((None, Vec::new()));
static PLAYER_KEY: std::sync::OnceLock<EntityTypeKey> = std::sync::OnceLock::new();

/// A chestpiece with a shield control: the only stacks a bubble can come from.
fn shielded_chest(host: &dyn ClientHost, e: EntityRef) -> Option<ItemStack> {
    let living = host.living(e)?;
    if !living.with_equipment(host, EquipmentSlot::Chest, |s| super::items::is_host_key(s.item()))? {
        return None;
    }
    let chest = living.with_equipment(host, EquipmentSlot::Chest, |s| s.project()).flatten()?;
    super::items::grid(host, &chest)?.of(Kind::ShieldControl).next()?;
    Some(chest)
}

fn bubble_quads(host: &dyn ClientHost) -> Vec<WorldQuad> {
    // Every player near the camera wearing a chestpiece with a shield (other players' items sync with their
    // equipment, the points ride on the item's settings).
    let Some(me) = host.local_player() else { return Vec::new() };
    let mine = me.entity();
    let Some(at) = mine.position(host) else { return Vec::new() };
    let mut quads = Vec::new();
    if let Some(chest) = shielded_chest(host, mine) {
        bubble_for(host, mine, &chest, &mut quads);
    }
    let others = {
        let mut g = OTHER_WEARERS.lock().unwrap_or_else(|e| e.into_inner());
        if g.0.is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(500)) {
            g.0 = Some(std::time::Instant::now());
            g.1.clear();
            if let Some(level) = host.level(host.dimension()) {
                let player_key = entity_key_in(&PLAYER_KEY, host, "minecraft:player");
                let found = &mut g.1;
                let _ = level.visit_entities_in(host, [at[0] - 64.0, at[1] - 64.0, at[2] - 64.0], [at[0] + 64.0, at[1] + 64.0, at[2] + 64.0], &mut |e| {
                    let player = match player_key {
                        Some(k) => e.kind(host) == Some(k),
                        None => kind_id(host, e) == "minecraft:player",
                    };
                    if player && e.id() != mine.id() {
                        found.push(e);
                    }
                    std::ops::ControlFlow::Continue(())
                });
                g.1.retain(|e| shielded_chest(host, *e).is_some());
            }
        }
        g.1.clone()
    };
    for e in others {
        let Some(chest) = shielded_chest(host, e) else { continue };
        bubble_for(host, e, &chest, &mut quads);
    }
    quads
}

fn bubble_for(host: &dyn ClientHost, e: EntityRef, chest: &ItemStack, quads: &mut Vec<WorldQuad>) {
    let Some(g) = super::items::grid(host, chest) else { return };
    let Some(control) = g.of(Kind::ShieldControl).next() else { return };
    if super::screens::setting(chest, "shield_enabled", 1.0) == 0.0 || super::screens::setting(chest, "shield_visible", 1.0) == 0.0 {
        return;
    }
    let (cap, _) = g.shield();
    let points = super::screens::setting(chest, "shield_points", 0.0);
    if cap <= 0.0 || points <= 0.0 {
        return;
    }
    let alpha = (63.0 * (points / (0.1 * cap)).min(1.0)) as u32;
    let colour = (alpha << 24) | control.tier.shield_colour();
    let Some(at) = e.position(host) else { return };
    let c = [at[0], at[1] + 0.9, at[2]];
    let (rx, ry) = (0.75, 1.15);
    let (rings, segs) = (10, 20);
    let pt = |i: usize, k: usize| {
        let th = std::f64::consts::PI * i as f64 / rings as f64;
        let ph = 2.0 * std::f64::consts::PI * k as f64 / segs as f64;
        [c[0] + rx * th.sin() * ph.cos(), c[1] + ry * th.cos(), c[2] + rx * th.sin() * ph.sin()]
    };
    for i in 0..rings {
        for k in 0..segs {
            quads.push(WorldQuad::new([pt(i, k), pt(i + 1, k), pt(i + 1, k + 1), pt(i, k + 1)], colour, WorldDepth::Tested));
        }
    }
}
