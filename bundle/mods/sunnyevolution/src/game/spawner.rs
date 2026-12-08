//! The steady spawner in the world (11 "Steady spawner", 14 "Bottled soul and steady spawner"): the block and its
//! block entity (tier, soul, the spawn cycle), souls, spawn eggs and crafting cores used on it, a crafting core used
//! on a vanilla monster spawner, the 30-second persistence of Corona+ mobs, and the look (the soul's mob turning in
//! the cage, the tier's core on top, smoke and flames while active). Rules: `logic::spawner`.

use super::souls::{make_soul, soul_of, BOTTLED_SOUL};
use super::util::*;
use super::{config, tr};
use crate::logic::spawner::{self as rules, Cycle, RunEnd, Step};
use crate::logic::{Pos, Rng, Tier};
use mod_api::text::TextStyle;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub(crate) const SPAWNER: &str = "sunnyevolution:steady_spawner";
const VANILLA_SPAWNER: &str = "minecraft:spawner";
const PIG: &str = "minecraft:pig";

pub(crate) struct SpawnerPart;
struct CoreItem;
struct SpawnerItem;

struct Keys {
    smoke: ParticleKey,
    flame: ParticleKey,
}
static KEYS: OnceLock<Keys> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let t = r.block_entity_type("steady_spawner").blocks(&[SPAWNER]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&t, SpawnerPart).expect("steady spawner block entity");
    let k = r.item_key(SPAWNER);
    r.item_part(k, SpawnerItem);
    for t in Tier::ALL {
        let k = r.item_key(&format!("sunnyevolution:{}", rules::core_of(t)));
        r.item_part(k, CoreItem);
    }
    let _ = KEYS.set(Keys { smoke: r.particle_key("minecraft:smoke"), flame: r.particle_key("minecraft:flame") });
}

static RNG: Mutex<u64> = Mutex::new(0x5EED_5A7A_0000_0011);

fn rng() -> Rng {
    let mut s = RNG.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ now.rotate_left(23);
    Rng(*s | 1)
}

fn tier_of(nbt: &Compound) -> Tier {
    Tier::from_index(get_i(nbt, "tier", 0).clamp(0, 3) as usize).unwrap_or(Tier::Solarium)
}

/// The id as the registry spells it (`zombie` -> `minecraft:zombie`).
fn full_id(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

fn creative(host: &dyn Host, player: u128) -> bool {
    host.player(player).and_then(|p| p.is_creative(host)).unwrap_or(false)
}

fn give(host: &mut dyn ServerHost, uuid: u128, stack: ItemStack) {
    let Some(pl) = host.player(uuid) else { return };
    if let Ok(Some(rest)) = pl.give_stack(host, stack)
        && let (Some(at), Some(level)) = (pl.entity().position(&*host), pl.level(&*host))
    {
        let _ = level.spawn_item(host, at[0], at[1], at[2], rest, 0);
    }
}

fn take_one(host: &mut dyn ServerHost, uuid: u128, hand: Hand, stack: &ItemStack) -> bool {
    let place = ItemPlace::PlayerHand { player: uuid, hand };
    let res = ItemResource::of(stack);
    host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) }).is_ok()
}

// ---- Interaction ------------------------------------------------------------------------------------------------------

/// Use on the spawner: a soul or a spawn egg sets its mob (the old soul goes back, Q46); a crafting core of another
/// tier changes the tier (the old tier's core pops out on top). Anything else, the same tier or an empty hand: nothing.
fn use_on_spawner(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    let uuid = click.player;
    let level = host.player(uuid)?.level(&*host)?;
    let id = id_of(&*host, stack);
    let e = host.block_entity(level, click.pos)?;
    let nbt = e.data(&*host)?;
    let free = creative(&*host, uuid);
    let new_soul = if id == BOTTLED_SOUL {
        Some(soul_of(stack))
    } else {
        rules::spawn_egg_entity(&id)
    };
    if let Some(soul) = new_soul {
        if !free && !take_one(host, uuid, click.hand, stack) {
            return Some(InteractionResult::Fail);
        }
        let old = get_s(&nbt, "soul");
        let mut c = Compound::new();
        set_s(&mut c, "soul", &soul);
        let _ = e.merge_data(host, c);
        if !old.is_empty()
            && let Some(s) = make_soul(&*host, &old, None)
        {
            give(host, uuid, s);
        }
        sync_at(host, click.pos);
        return Some(InteractionResult::SuccessServer);
    }
    let tier = id.strip_prefix("sunnyevolution:").and_then(rules::core_tier)?;
    let now = tier_of(&nbt);
    if tier == now {
        return None;
    }
    if !free {
        if !take_one(host, uuid, click.hand, stack) {
            return Some(InteractionResult::Fail);
        }
        if let Some(old) = stack_of(&*host, &format!("sunnyevolution:{}", rules::core_of(now)), 1) {
            let p = click.pos;
            let _ = level.spawn_item_with_motion(host, p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5, old, [0.0, 0.2, 0.0], 10);
        }
    }
    let mut c = Compound::new();
    set_i(&mut c, "tier", tier.index() as i32);
    let _ = e.merge_data(host, c);
    sync_at(host, click.pos);
    Some(InteractionResult::SuccessServer)
}

/// A crafting core used on a vanilla spawner with a mob set: the spawner goes, one core is used and a steady spawner
/// of the core's tier holding a soul of that mob drops at its centre (T-MAT-9). An empty spawner refuses.
fn core_on_vanilla(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) -> Option<InteractionResult> {
    let level = host.player(event.player)?.level(&*host)?;
    if level.block(&*host, event.pos).and_then(|b| b.id(&*host).map(str::to_owned)).as_deref() != Some(VANILLA_SPAWNER) {
        return None;
    }
    let tier = our_path(&*host, event.stack).as_deref().and_then(rules::core_tier)?;
    let data = host.block_entity(level, event.pos).and_then(|e| e.data(&*host)).unwrap_or_default();
    let mob_id = get_s(&get_c(&get_c(&data, "SpawnData"), "entity"), "id");
    let Some(mob) = rules::vanilla_spawner_mob(Some(&mob_id)) else {
        return Some(InteractionResult::Fail);
    };
    let air = host.block_state_id("minecraft:air")?;
    let mut item = stack_of(&*host, SPAWNER, 1)?;
    let mut keep = Compound::new();
    set_i(&mut keep, "tier", tier.index() as i32);
    set_s(&mut keep, "soul", &mob);
    let mut c = custom_data(&item);
    set_c(&mut c, "spawner", keep);
    set_custom_data(&mut item, c);
    if !take_one(host, event.player, event.hand, event.stack) {
        return Some(InteractionResult::Fail);
    }
    let _ = level.set_block(host, event.pos, air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
    let p = event.pos;
    let _ = level.spawn_item(host, p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5, item, 10);
    Some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl ItemPart for CoreItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        core_on_vanilla(host, event)
    }
}

fn styled(t: Text, colour: u32) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(format!("#{colour:06X}"));
    t.with_style(style)
}

/// The mob's own name (`entity.<ns>.<path>`).
pub(crate) fn mob_name(id: &str) -> Text {
    let id = full_id(id);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    Text::translate(&format!("entity.{ns}.{}", path.replace('/', ".")), Vec::new())
}

#[mod_api::sunrise_part]
impl ItemPart for SpawnerItem {
    /// The tier name in the tier colour and (a spawner made from a vanilla one) the soul's mob in yellow.
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let keep = get_c(&custom_data(event.stack), "spawner");
        let tier = tier_of(&keep);
        let name = tr(&format!("tooltip.sunnyevolution.spawner.tier.{}", tier.name()));
        let _ = event.lines.push((Text::translate("tooltip.sunnyevolution.spawner.tier", vec![styled(name, tier.name_colour())]), 0xAAAAAA));
        let soul = get_s(&keep, "soul");
        if !soul.is_empty() {
            let _ = event.lines.push((Text::translate("tooltip.sunnyevolution.spawner.soul", vec![mob_name(&soul)]), 0xFFFF55));
        }
    }
}

/// `block_drops`: the tier rides on the dropped spawner; the soul is lost (11 "Breaking").
pub(crate) fn keep_on_drop(data: &Compound, drops: &mut [ItemDrop]) {
    let mut keep = Compound::new();
    set_i(&mut keep, "tier", get_i(data, "tier", 0));
    for d in drops.iter_mut().filter(|d| cached_item_id(d.stack.item()) == Some(SPAWNER)) {
        let mut c = custom_data(&d.stack);
        set_c(&mut c, "spawner", keep.clone());
        set_custom_data(&mut d.stack, c);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SpawnerPart {
    /// The redstone input may have changed: a sleeping spawner looks again (`sleep`).
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        super::sleep::neighbor_changed(level, event);
    }

    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None };
        use_on_spawner(host, event.click)
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let keep = get_c(&custom_data(stack), "spawner");
        let Some(e) = host.block_entity(event.level, event.pos) else { return };
        let mut c = Compound::new();
        set_i(&mut c, "tier", get_i(&keep, "tier", 0).clamp(0, 3));
        let soul = get_s(&keep, "soul");
        if !soul.is_empty() {
            set_s(&mut c, "soul", &soul);
        }
        let _ = e.merge_data(host, c);
        sync_at(host, event.pos);
    }

    /// Not broken by explosions.
    fn explosion_resistance(&self, _level: &dyn LevelHost, _event: &mut ExplosionResistanceEvent<'_>) -> Option<f32> {
        Some(3_600_000.0)
    }

    /// Mobs cannot break it.
    fn can_entity_destroy(&self, _host: &dyn Host, _event: &mut CanEntityDestroyEvent) -> Option<bool> {
        Some(false)
    }

    /// Redstone wires connect on every side.
    fn should_redstone_wire_connect_to(&self, _level: &dyn LevelHost, event: &mut ShouldRedstoneWireConnectToEvent) {
        event.connected = true;
    }
}

// ---- The spawn cycle ------------------------------------------------------------------------------------------------

/// Mobs that must not despawn until a game time, by entity id (Q47: 600 ticks for Corona and higher).
static PERSIST: Mutex<Option<HashMap<i32, (String, i64)>>> = Mutex::new(None);

/// `mob_despawn`: a steady spawner's Corona+ mob stays for its 600 ticks.
pub(crate) fn mob_despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    let id = event.mob.entity().id() as i32;
    let mut g = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(map) = g.as_mut() else { return };
    let Some((dim, until)) = map.get(&id).cloned() else { return };
    let now = host.level(&dim).and_then(|l| l.game_time(host)).unwrap_or(i64::MAX);
    if dim != event.dimension || now >= until {
        map.remove(&id);
        return;
    }
    *event.result = Despawn::Deny;
}

fn persist(dim: &str, entity: EntityRef, until: i64) {
    let mut g = PERSIST.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() > 4096 {
        map.retain(|_, (_, t)| *t > until - rules::PERSIST_TICKS);
    }
    map.insert(entity.id() as i32, (dim.to_owned(), until));
}

fn player_near(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    let c = centre(p);
    let r2 = rules::PLAYER_RANGE * rules::PLAYER_RANGE;
    let mut found = false;
    let _ = level.visit_online_players(host, &mut |pl| {
        let e = pl.entity();
        let ok = e.is_alive(host).unwrap_or(false) && !pl.is_spectator(host).unwrap_or(false)
            && e.position(host).is_some_and(|q| (q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2) + (q[2] - c[2]).powi(2) <= r2);
        if ok {
            found = true;
            std::ops::ControlFlow::Break(())
        } else {
            std::ops::ControlFlow::Continue(())
        }
    });
    found
}

fn same_kind_count(host: &dyn Host, level: LevelRef, p: Pos, soul: &str) -> u32 {
    let g = rules::COUNT_GROW as f64;
    let min = [p.x as f64 - g, p.y as f64 - g, p.z as f64 - g];
    let max = [p.x as f64 + 1.0 + g, p.y as f64 + 1.0 + g, p.z as f64 + 1.0 + g];
    let mut n = 0;
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if e.kind(host).and_then(|k| k.id(host).map(|i| i.to_string())).as_deref() == Some(soul) && e.is_alive(host).unwrap_or(false) {
            n += 1;
        }
        std::ops::ControlFlow::Continue(())
    });
    n
}

/// The spawn rules a Solarium or Corona spawner keeps, as far as the API lets us ask (S-numbers in SPEC-QUESTIONS):
/// monsters need light 11 or less where they stand, land animals light above 8 and a solid block below.
fn rules_allow(host: &dyn Host, level: LevelRef, e: EntityRef, at: [f64; 3]) -> bool {
    let feet = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let light = |layer| level.brightness(host, layer, feet).unwrap_or(0);
    let darkened = level.get_sky_darken(host).unwrap_or(0);
    let total = light(LightLayer::Block).max(light(LightLayer::Sky) - darkened);
    match e.classification(host) {
        Some(MobCategory::Monster) => total <= 11,
        Some(MobCategory::Creature) => {
            let below = [feet[0], feet[1] - 1, feet[2]];
            total > 8 && level.block_face_sturdy(host, below, BlockFace::Up, SupportType::Full).unwrap_or(false)
        }
        _ => true,
    }
}

/// No block or liquid in the mob's box.
fn space_free(host: &dyn Host, level: LevelRef, e: EntityRef) -> bool {
    let Some([lo, hi]) = e.bounding_box(host) else { return false };
    if level.has_collisions(host, [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]) != Some(false) {
        return false;
    }
    for x in lo[0].floor() as i32..=(hi[0] - 1e-6).floor() as i32 {
        for y in lo[1].floor() as i32..=(hi[1] - 1e-6).floor() as i32 {
            for z in lo[2].floor() as i32..=(hi[2] - 1e-6).floor() as i32 {
                if level.fluid_state(host, [x, y, z]).is_some_and(|f| !f.is_empty()) {
                    return false;
                }
            }
        }
    }
    true
}

/// Up to `tries` attempts (11 "Spawn cycle" steps 2..6).
fn run(host: &mut dyn ServerHost, level: LevelRef, p: Pos, tier: Tier, soul: &str, r: &mut Rng) -> RunEnd {
    let t = rules::rules(tier);
    let dim = host.dimension().to_owned();
    let now = level.game_time(&*host).unwrap_or(0);
    let mut spawned = 0;
    for _ in 0..t.tries {
        if spawned >= t.mobs {
            break;
        }
        let at = rules::spot(p, r);
        if same_kind_count(&*host, level, p, soul) >= t.cap {
            return RunEnd::Capped;
        }
        let yaw = (r.f64() * 360.0) as f32;
        let mut spawn = EntitySpawn::new(SpawnBody::Living { reason: SpawnReason::Spawner });
        spawn.rotation = Some([yaw, 0.0]);
        let Some(e) = level.spawn_entity(host, soul, at, &spawn) else {
            // Not a mob the world takes there (an unknown id, a non-living kind, peaceful): this try fails.
            continue;
        };
        let living = host.living(e).is_some();
        let ok = !living || ((t.ignores_rules || rules_allow(&*host, level, e, at)) && space_free(&*host, level, e));
        if !ok {
            let _ = e.discard(host);
            continue;
        }
        if t.persists && living && host.mob(e).is_some() {
            persist(&dim, e, now + rules::PERSIST_TICKS);
        }
        let _ = level.level_event(host, 2004, arr(p), 0);
        if host.mob(e).is_some() {
            let _ = e.broadcast_event(host, 20);
        }
        if t.flings && living {
            let _ = e.set_delta_movement(host, rules::fling(r));
        }
        spawned += 1;
    }
    RunEnd::Done { spawned }
}

fn tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound) {
    let tier = tier_of(nbt);
    let soul = get_s(nbt, "soul");
    let powered = level.has_neighbor_signal(&*host, arr(p));
    let near = tier != Tier::Solarium || player_near(&*host, level, p);
    let active = rules::active(powered, !soul.is_empty(), tier, near);
    let was = get_b(nbt, "active");
    let now = level.game_time(&*host).unwrap_or(0);
    // A gap in the ticks means the chunk was (re)loaded: the cycle starts again at 100.
    let mut cycle = Cycle { delay: get_i(nbt, "delay", 0), started: get_b(nbt, "started") && now - get_l(nbt, "last", now) <= 1 };
    set_l(nbt, "last", now);
    let mut resync = was != active;
    set_b(nbt, "active", active);
    if active {
        let had = cycle.started;
        match cycle.tick() {
            Step::Wait => {}
            Step::Run => {
                let mut r = rng();
                let soul = full_id(&soul);
                let end = run(host, level, p, tier, &soul, &mut r);
                cycle.after(end, config().spawner.delays[tier.index()], &mut r);
                if cycle.delay > 0 {
                    resync = true;
                }
            }
        }
        resync |= !had;
    }
    set_i(nbt, "delay", cycle.delay);
    set_b(nbt, "started", cycle.started);
    if resync {
        set_i(nbt, "seq", get_i(nbt, "seq", 0).wrapping_add(1));
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SpawnerPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        set_i(&mut c, "tier", 0);
        Some(c)
    }

    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): inactive and not started, so the tick only stamps `last`, which nothing reads while
        // `started` is false (the next tick that counts writes it before it matters), and leaves the rest as it is.
        let quiet = event.subject.with_view(|v| {
            let n = v.nbt();
            let still = is_int(n, "active", 0) && is_int(n, "started", 0) && matches!(n.get(&j("delay")), Some(Tag::Int(_)));
            (still, v.position(), tier_of(n), matches!(n.get(&j("soul")), Some(Tag::String(s)) if !s.0.is_empty()))
        });
        if let Some((true, at, tier, has_soul)) = quiet {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else { return };
            // `waits`: only a player coming near could start it (a solarium spawner with a soul and no signal), which
            // no block event tells; every other idle spawner sleeps until its data, a neighbour or a load changes
            // (`sleep`).
            let (active, waits) = if has_soul {
                let powered = level.has_neighbor_signal(&*host, at);
                let near = tier != Tier::Solarium || player_near(&*host, level, pos(at));
                (rules::active(powered, true, tier, near), !powered && tier == Tier::Solarium)
            } else {
                (false, false)
            };
            if !active {
                if !waits {
                    super::sleep::doze(host, level, at);
                }
                return;
            }
        }
        let mut seq = None;
        let mut at = [0; 3];
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            let before = get_i(&f.nbt, "seq", 0);
            tick(host, level, p, &mut f.nbt);
            at = arr(p);
            if get_i(&f.nbt, "seq", 0) != before {
                seq = Some(());
            }
        });
        if seq.is_some() {
            sync_at(event.subject.host(), at);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in ["tier", "soul", "active", "delay", "seq"] {
            if let Some(v) = event.entity.nbt().get(&j(key)) {
                tag.insert(j(key), v.clone());
            }
        }
        Some(tag)
    }

    /// Smoke and flames inside the cage every client tick while active; the client counts the delay down and turns
    /// the shown mob.
    fn block_entity_client_tick(&self, event: &mut BlockEntityClientTickEvent<'_>) {
        // Read in place: no copy of the fields per tick (perf budget).
        let Some((at, active)) = event.subject.with_view(|v| {
            let at = v.position();
            client_step(at, v.nbt());
            (at, get_b(v.nbt(), "active"))
        }) else {
            return;
        };
        if !active {
            return;
        }
        let Some(k) = KEYS.get() else { return };
        let host = event.subject.host();
        let mut r = rng();
        for key in [k.smoke, k.flame] {
            let p = [at[0] as f64 + r.f64(), at[1] as f64 + r.f64(), at[2] as f64 + r.f64()];
            let _ = host.add_particle(&ParticleOptions::simple(key), p, [0.0; 3]);
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render(host, event);
    }
}

// ---- The look (client) --------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Shown {
    seq: i32,
    delay: i32,
    angle: f64,
    old_angle: f64,
}

static SHOWN: Mutex<Option<HashMap<[i32; 3], Shown>>> = Mutex::new(None);

/// One client tick of the shown mob: the delay counts down (reset by each server update) and, while active, the mob
/// turns 10 x 1000 / (delay + 200) degrees.
fn client_step(at: [i32; 3], nbt: &Compound) {
    let mut g = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() > 2048 {
        map.clear();
    }
    let s = map.entry(at).or_default();
    let seq = get_i(nbt, "seq", 0);
    if seq != s.seq {
        s.seq = seq;
        s.delay = get_i(nbt, "delay", 0);
    }
    s.old_angle = s.angle;
    if get_b(nbt, "active") {
        s.delay = (s.delay - 1).max(0);
        s.angle = (s.angle + rules::turn_per_tick(s.delay)) % 360.0;
        if s.angle < s.old_angle {
            s.old_angle -= 360.0;
        }
    }
}

/// A vanilla mob's model layer, texture and size; unknown mobs try `<id>#main` with `entity/<path>`, else a pig.
fn mob_look(id: &str) -> (String, String, f32, f32) {
    let table: &[(&str, &str, f32, f32)] = &[
        ("zombie", "zombie/zombie", 0.6, 1.95), ("husk", "zombie/husk", 0.6, 1.95), ("drowned", "zombie/drowned", 0.6, 1.95),
        ("skeleton", "skeleton/skeleton", 0.6, 1.99), ("stray", "skeleton/stray", 0.6, 1.99), ("bogged", "skeleton/bogged", 0.6, 1.99),
        ("wither_skeleton", "skeleton/wither_skeleton", 0.7, 2.4), ("spider", "spider/spider", 1.4, 0.9),
        ("cave_spider", "spider/cave_spider", 0.7, 0.5), ("creeper", "creeper/creeper", 0.6, 1.7), ("blaze", "blaze/blaze", 0.6, 1.8),
        ("silverfish", "silverfish/silverfish", 0.4, 0.3), ("magma_cube", "slime/magmacube", 1.04, 1.04), ("slime", "slime/slime", 1.04, 1.04),
        ("enderman", "enderman/enderman", 0.6, 2.9), ("witch", "witch/witch", 0.6, 1.95), ("pig", "pig/pig_temperate", 0.9, 0.9),
        ("cow", "cow/cow_temperate", 0.9, 1.4), ("chicken", "chicken/chicken_temperate", 0.4, 0.7), ("sheep", "sheep/sheep", 0.9, 1.3),
        ("zombified_piglin", "piglin/zombified_piglin", 0.6, 1.95), ("piglin", "piglin/piglin", 0.6, 1.95),
        ("iron_golem", "iron_golem/iron_golem", 1.4, 2.7), ("wolf", "wolf/wolf", 0.6, 0.85), ("guardian", "guardian/guardian", 0.85, 0.85),
    ];
    let id = full_id(id);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    if ns == "minecraft"
        && let Some((_, tex, w, h)) = table.iter().find(|(n, ..)| *n == path)
    {
        return (format!("minecraft:{path}#main"), format!("minecraft:entity/{tex}"), *w, *h);
    }
    (format!("{ns}:{path}#main"), format!("{ns}:entity/{path}"), 0.6, 1.8)
}

static MODELS: Mutex<Option<HashMap<String, Option<ModelPart>>>> = Mutex::new(None);

fn model(host: &dyn ClientHost, layer: &str) -> Option<ModelPart> {
    let mut g = MODELS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    map.entry(layer.to_owned()).or_insert_with(|| host.bake_layer(layer)).clone()
}

/// Client resources reloaded: models are baked again.
pub(crate) fn resources_reloaded() {
    *MODELS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *MOB_LOOKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Each tier's core stack after the first build (perf budget: no id text or lookup per frame).
static CORES: [OnceLock<ItemStack>; 4] = [const { OnceLock::new() }; 4];

/// A soul's mob as drawn: texture, size and model, resolved on its first frame (perf budget: no id text, model lookup
/// or model copy per frame); dropped with the models on a resource reload.
struct MobLook {
    tex: String,
    w: f32,
    h: f32,
    part: Option<ModelPart>,
}

static MOB_LOOKS: Mutex<Option<HashMap<String, Arc<MobLook>>>> = Mutex::new(None);

fn mob_look_of(host: &dyn ClientHost, soul: &str) -> Arc<MobLook> {
    if let Some(l) = MOB_LOOKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(soul)) {
        return l.clone();
    }
    let (look, tex, w, h) = mob_look(soul);
    let l = match model(host, &look) {
        Some(m) => MobLook { tex, w, h, part: Some(m) },
        None => {
            let (look, tex, w, h) = mob_look(PIG);
            MobLook { part: model(host, &look), tex, w, h }
        }
    };
    let l = Arc::new(l);
    let mut g = MOB_LOOKS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() > 256 {
        m.clear();
    }
    m.insert(soul.to_owned(), l.clone());
    l
}

/// Each spawner's shown soul (its `soul` tag as last read) and that mob's look: the render reads no id text per frame
/// (perf budget).
static SOUL_LOOKS: Mutex<Option<HashMap<[i32; 3], (Tag, Option<Arc<MobLook>>)>>> = Mutex::new(None);

fn soul_look(host: &dyn ClientHost, at: [i32; 3], soul: Option<&Tag>) -> Option<Arc<MobLook>> {
    let soul = soul?;
    if let Some((t, l)) = SOUL_LOOKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&at))
        && t == soul
    {
        return l.clone();
    }
    let look = match soul {
        Tag::String(s) if !s.0.is_empty() => Some(mob_look_of(host, &s.to_string_lossy())),
        _ => None,
    };
    let mut g = SOUL_LOOKS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() > 2048 {
        m.clear();
    }
    m.insert(at, (soul.clone(), look.clone()));
    look
}

fn render(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt();
    // Inactive with its mob at rest (perf budget): the core and the still mob read no time, so the draw is kept and the
    // engine stops calling here until the spawner's data (`active`, `soul`, `tier`) or light changes.
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&event.pos).copied());
    let still = !get_b(nbt, "active") && shown.is_none_or(|s| s.angle == s.old_angle);
    // Turning, the mob is a small detail: not drawn beyond `DETAIL_DISTANCE` (the core on top still is).
    let mob_shown = still || !far(&*event.draw, event.pos, DETAIL_DISTANCE);
    let draw = &mut *event.draw;
    let partial = draw.partial() as f64;
    // The tier's core lying flat on the top face (centre, height 31/32, 0.75 scale, face up).
    let tier = tier_of(nbt);
    let slot = &CORES[tier as usize];
    let core = match slot.get() {
        Some(s) => Some(s),
        None => stack_of(host, &format!("sunnyevolution:{}", rules::core_of(tier)), 1).map(|s| slot.get_or_init(|| s)),
    };
    if let Some(core) = core {
        draw.push();
        draw.translate([0.5, 31.0 / 32.0, 0.5]);
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0, 0.0, 0.0]);
        draw.scale([0.75, 0.75, 0.75]);
        draw.level_light();
        let _ = draw.item(core, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    let mob = if mob_shown { soul_look(host, event.pos, tag(nbt, "soul")) } else { None };
    if let Some(mob) = mob {
        render_mob(draw, &mob, shown.map_or(0.0, |s| s.old_angle + (s.angle - s.old_angle) * partial));
    }
    if still {
        keep_world(event);
    }
}

/// The soul's mob as the vanilla spawner shows it, turned `angle` degrees.
fn render_mob(draw: &mut dyn BlockEntityDrawContext, mob: &MobLook, angle: f64) {
    let Some(part) = mob.part.as_ref() else { return };
    let (tex, w, h) = (&mob.tex, mob.w, mob.h);
    // As the vanilla spawner shows its mob: 0.53125, divided by the larger side when that exceeds 1; lifted 0.4,
    // turning, lowered 0.2 and tilted 30 degrees forward.
    let mut f = 0.53125f32;
    let g = w.max(h);
    if g > 1.0 {
        f /= g;
    }
    draw.push();
    draw.translate([0.5, 0.4, 0.5]);
    draw.rotate_about([0.0, 1.0, 0.0], angle as f32, [0.0, 0.0, 0.0]);
    draw.translate([0.0, -0.2, 0.0]);
    draw.rotate_about([1.0, 0.0, 0.0], -30.0, [0.0, 0.0, 0.0]);
    draw.scale([f, f, f]);
    // The mob model's own frame (+y down, front towards -z, feet 24 texels down), as LivingEntityRenderer sets it.
    draw.scale([1.0, -1.0, -1.0]);
    draw.translate([0.0, -1.501, 0.0]);
    draw.level_light();
    // A texture the guess got wrong draws nothing rather than a missing texture.
    let _ = draw.model_part(part, tex, 0xFFFFFF);
    draw.pop();
}
