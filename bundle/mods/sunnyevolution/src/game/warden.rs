//! The Eclipse Warden fight on the server (09 "Eclipse crystal block", "Warden crystals", "The warden", "The fight").
//!
//! Each isle's fight manager lives in its eclipse crystal's block entity: the rules (`logic::warden::Fight`) and the
//! AI (`logic::warden_ai::Brain`) are kept in memory per loaded crystal (`Live`) and saved to the block entity's NBT
//! every 20 ticks and on every stage change. The warden, its 14 crystals and its projectiles are our own general
//! entities that never save: they are puppets the manager moves and re-creates from its saved state (a lost warden
//! is put back at once, S55). Warden withers are vanilla withers marked with an attachment.
//!
//! Players hit the puppets through `attack_entity` (melee: the part under the crosshair) and `projectile_impact`
//! (arrows: the part nearest the hit). Explosions the warden sets off hurt its crystals through our own explosion
//! damage (general entities take none from the engine). Clients draw from each puppet's synced `Look` and the
//! `warden_fx` messages (warden_fx.rs).

use super::util::*;
use crate::logic::eclipse::{self as isle, IsleBlock};
use crate::logic::warden::{
    self as wr, CrystalHit, CrystalHitEffect, CrystalEvent, Fight, FightEvent, FightStage, WardenConfig, WardenCrystal,
    WardenEvent, WardenHit, WardenHitResult,
};
use crate::logic::warden_ai::{self as ai, Act, AiWorld, Brain, PhaseId, Projectile, Target, V3};
use crate::logic::{Pos, Rng};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub(crate) const CRYSTAL_BLOCK: &str = "sunnyevolution:eclipse_crystal";
pub(crate) const PART_BLOCK: &str = "sunnyevolution:eclipse_crystal_part";
pub(crate) const WARDEN: &str = "sunnyevolution:eclipse_warden";
pub(crate) const CRYSTAL: &str = "sunnyevolution:warden_crystal";
pub(crate) const PROJECTILE: &str = "sunnyevolution:warden_projectile";
pub(crate) const DMG_CONTACT: &str = "sunnyevolution:warden";
pub(crate) const DMG_LASER: &str = "sunnyevolution:warden_laser";
pub(crate) const DMG_PROJECTILE: &str = "sunnyevolution:warden_projectile";
pub(crate) const DMG_IMPLOSION: &str = "sunnyevolution:implosion";

// ---- What clients see: each puppet's synced Look -----------------------------------------------------------------

/// A puppet's visual state, synced to clients: a flat list of numbers (layout by the kind in slot 0).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look(pub Vec<f32>);

/// Look slots for the warden (kind 1).
pub(crate) mod lw {
    pub const KIND: usize = 0;
    pub const HEALTH: usize = 1;
    pub const SHIELD: usize = 2;
    pub const IMMUNE: usize = 3;
    pub const CRYSTALS: usize = 4;
    pub const PHASE: usize = 5;
    pub const CHARGE: usize = 6;
    pub const DEATH: usize = 7;
    pub const HURT: usize = 8;
    pub const STATIONARY: usize = 9;
    /// The healer crystal's glowing centre (x, y, z), NaN when none.
    pub const HEALER: usize = 10;
    /// Laser line from, to (6) and power w; w < 0 when no beam.
    pub const LASER: usize = 13;
    pub const LASER_W: usize = 19;
    /// The arena origin O (block position).
    pub const ORIGIN: usize = 20;
    /// Charge pulses: a counter, the pulse length L and the progress g when it started.
    pub const PULSE_SEQ: usize = 23;
    pub const PULSE_LIFE: usize = 24;
    pub const PULSE_G: usize = 25;
    pub const RESTART_SEQ: usize = 26;
    /// Ground effect / aerial bombard: trap clouds on, flight-denial haze on.
    pub const TRAP: usize = 27;
    pub const HAZE: usize = 28;
    /// Laser beam: the beam charge B and the secondary charge X (-1 before it starts).
    pub const BEAM_B: usize = 29;
    pub const BEAM_X: usize = 30;
    pub const LEN: usize = 31;
}

/// Look slots for a warden crystal (kind 2).
pub(crate) mod lc {
    pub const KIND: usize = 0;
    pub const SHIELD: usize = 1;
    pub const UNSTABLE: usize = 2;
    pub const INVULNERABLE: usize = 3;
    /// The arena centre (beam pulses and flickers aim there).
    pub const CENTRE: usize = 4;
    /// The point the spawn beam aims at (O + 80); shown while invulnerable.
    pub const SPAWN_BEAM: usize = 7;
    /// Recharge pulses and flickers: counters.
    pub const PULSE_SEQ: usize = 10;
    pub const FLICKER_SEQ: usize = 11;
    pub const LEN: usize = 12;
}

fn encode_look(l: &Look, _context: &CodecContext, _initial: bool) -> Result<Option<Compound>, AttachmentError> {
    let mut c = Compound::new();
    c.insert(j("v"), Tag::IntArray(l.0.iter().map(|f| f.to_bits() as i32).collect()));
    Ok(Some(c))
}

fn decode_look(c: &Compound, _context: &CodecContext) -> Result<Look, AttachmentError> {
    match c.get(&j("v")) {
        Some(Tag::IntArray(v)) => Ok(Look(v.iter().map(|b| f32::from_bits(*b as u32)).collect())),
        _ => Ok(Look::default()),
    }
}

fn encode_mark(v: &bool, _context: &CodecContext) -> Result<Option<Compound>, AttachmentError> {
    let mut c = Compound::new();
    c.insert(j("w"), Tag::Byte(*v as i8));
    Ok(Some(c))
}

fn decode_mark(c: &Compound, _context: &CodecContext) -> Result<bool, AttachmentError> {
    Ok(matches!(c.get(&j("w")), Some(Tag::Byte(1))))
}

pub(crate) struct Keys {
    pub look: AttachmentKey<Look>,
    /// Saved on a vanilla wither: it is a warden wither.
    pub wither: AttachmentKey<bool>,
    tickets: TicketController,
    explosion: ParticleKey,
    emitter: ParticleKey,
    firework: ParticleKey,
    breath: ParticleKey,
}

pub(crate) static KEYS: OnceLock<Keys> = OnceLock::new();

pub(crate) fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

pub(crate) struct CrystalBlockPart;
pub(crate) struct PartBlockPart;
pub(crate) struct Puppet;

pub(crate) fn register(r: &mut dyn Registrar) {
    let look = r
        .register_attachment_type(AttachmentDescriptor::new("sunnyevolution:warden_look", Look::default)
            .sync(AttachmentSyncCodec { encode: encode_look, decode: decode_look }))
        .expect("warden_look attachment");
    let wither = r
        .register_attachment_type(AttachmentDescriptor::new("sunnyevolution:warden_wither", || false)
            .serialize(AttachmentCodec { encode: encode_mark, decode: decode_mark }))
        .expect("warden_wither attachment");
    let tickets = r.register_ticket_controller("eclipse_fight", None);
    let _ = KEYS.set(Keys {
        look,
        wither,
        tickets,
        explosion: r.particle_key("minecraft:explosion"),
        emitter: r.particle_key("minecraft:explosion_emitter"),
        firework: r.particle_key("minecraft:firework"),
        breath: r.particle_key("minecraft:dragon_breath"),
    });
    // The puppets (09): the 16 x 8 warden, the crystal and the 2 x 2 projectile. They never save, and fire never hurts
    // them (09: the warden and its projectile are fire immune; each crystal sits on a fire block).
    for (path, w, h, pickable, chunks) in [("eclipse_warden", 16.0, 8.0, true, 16), ("warden_crystal", 2.0, 3.0, true, 16),
                                           ("warden_projectile", 2.0, 2.0, false, 12)] {
        let _ = r.declare_general_entity(path, GeneralEntityCategory::Misc, w, h, None, GeneralSavePolicy::NoSave, false,
                                         pickable, true, Some(PushReaction::IgnoreEntity), chunks, 1, 1, &[]);
    }
    for e in [WARDEN, CRYSTAL, PROJECTILE] {
        r.entity_part(e, Puppet);
    }
    let be = r.block_entity_type("eclipse_crystal").blocks(&[CRYSTAL_BLOCK]).build();
    r.block_entity_part(&be, CrystalBlockPart).expect("eclipse_crystal block entity");
    let k = r.block_key(PART_BLOCK);
    r.block_part(k, PartBlockPart);
    super::warden_fx::register(r);
}

/// The puppets tick themselves only in the manager (nothing here; the hook keeps a part on the type).
#[mod_api::sunrise_part]
impl EntityPart for Puppet {
    fn general_entity_tick(&self, event: &mut GeneralEntityTickEvent<'_>) {
        // A puppet whose manager is gone (its isle unloaded, or a stray copy) removes itself.
        let Some(id) = event.subject.with_view(|v| v.id()) else { return };
        if !indexed(id) {
            let host = event.subject.host();
            if let Some(e) = host.entity(id) {
                let _ = e.discard(host);
            }
        }
    }
}

fn cfg() -> WardenConfig {
    super::config().warden.clone()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- Puppet index ------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Warden,
    Crystal(usize),
    Projectile,
}

static INDEX: Mutex<Option<HashMap<u32, (LevelRef, Pos, Role)>>> = Mutex::new(None);

fn indexed(id: u32) -> bool {
    lock(&INDEX).as_ref().is_some_and(|m| m.contains_key(&id))
}

fn index_set(id: u32, v: Option<(LevelRef, Pos, Role)>) {
    let mut g = lock(&INDEX);
    let m = g.get_or_insert_with(HashMap::new);
    match v {
        Some(v) => {
            m.insert(id, v);
        }
        None => {
            m.remove(&id);
        }
    }
}

fn role_of(id: u32) -> Option<(LevelRef, Pos, Role)> {
    lock(&INDEX).as_ref().and_then(|m| m.get(&id).copied())
}

// ---- Live fights -------------------------------------------------------------------------------------------------

struct Shot {
    entity: Option<EntityRef>,
    p: Projectile,
}

pub(crate) struct Live {
    fight: Fight,
    brain: Option<Brain>,
    warden: Option<EntityRef>,
    crystals: Vec<Option<EntityRef>>,
    shots: Vec<Shot>,
    withers: Vec<u128>,
    bar: Option<BossBarRef>,
    bar_players: HashSet<u128>,
    tracked: Vec<(PlayerRef, u128)>,
    forced: bool,
    rng: Rng,
    t: u64,
    slowed: bool,
    pulse_seq: u32,
    pulse_life: u32,
    pulse_g: f32,
    restart_seq: u32,
    crystal_pulse: Vec<u32>,
    crystal_flicker: Vec<u32>,
    /// The trap's remembered positions and flight denial's ticks off the ground, per player.
    trap_last: HashMap<u128, [f64; 3]>,
    air_ticks: HashMap<u128, u32>,
    /// Entities a wing hurt recently (the 2-tick rule), by id and tick.
    wing_hits: HashMap<u32, u64>,
    /// The fight's arena is not at its isle's centre (a hand-placed crystal): inert, breakable, no blast.
    moved: bool,
    dirty: bool,
}

type Map = HashMap<(LevelRef, Pos), Live>;
static FIGHTS: Mutex<Option<Map>> = Mutex::new(None);

fn fights<T>(f: impl FnOnce(&mut Map) -> T) -> T {
    let mut g = lock(&FIGHTS);
    f(g.get_or_insert_with(HashMap::new))
}

/// Defeated (or inert) fights by crystal position: the block may be mined (read by the break-speed hook).
static OPEN: Mutex<Option<HashSet<Pos>>> = Mutex::new(None);

pub(crate) fn crystal_breakable(p: [i32; 3]) -> bool {
    lock(&OPEN).as_ref().is_some_and(|s| s.contains(&pos(p)))
}

fn set_open(p: Pos, open: bool) {
    let mut g = lock(&OPEN);
    let s = g.get_or_insert_with(HashSet::new);
    if open {
        s.insert(p);
    } else {
        s.remove(&p);
    }
}

// ---- Saving ------------------------------------------------------------------------------------------------------

fn load(nbt: &Compound, origin: Pos, moved: bool) -> Live {
    let c = cfg();
    let mut fight = Fight::new(origin);
    let (k, t, n) = (get_i(nbt, "stage", 0), get_i(nbt, "stage_t", 0), get_i(nbt, "stage_n", 0));
    fight.stage = FightStage::from_id(k as u8, t.max(0) as u32, n.max(0) as u32);
    if moved {
        fight.stage = FightStage::Defeated;
    }
    let shields = get_ints(nbt, "c_shield");
    let unstable = get_ints(nbt, "c_unstable");
    let alive = get_ints(nbt, "c_alive");
    let positions = wr::crystal_positions(origin);
    for i in 0..shields.len().min(wr::CRYSTAL_COUNT) {
        let mut k = WardenCrystal::new(positions[i], &c);
        k.shield = shields[i] as f64;
        k.unstable = unstable.get(i).copied().unwrap_or(0).max(0) as u32;
        k.alive = alive.get(i).copied().unwrap_or(1) != 0;
        k.invulnerable = !matches!(fight.stage, FightStage::Active | FightStage::Defeated);
        fight.crystals.push(k);
    }
    let mut brain = None;
    if fight.stage == FightStage::Active && nbt.contains_key(&j("w_health")) {
        let mut w = wr::Warden::new(&c);
        w.health = get_f(nbt, "w_health", c.health);
        w.shield = get_f(nbt, "w_shield", 0.0);
        w.dying_flight = get_b(nbt, "w_dying");
        let dt = get_i(nbt, "w_death", -1);
        w.death_ticks = (dt >= 0).then_some(dt as u32);
        fight.warden = Some(w);
        let at = V3::new(get_f(nbt, "w_x", origin.x as f64 + 0.5), get_f(nbt, "w_y", origin.y as f64 + 80.0), get_f(nbt, "w_z", origin.z as f64 + 0.5));
        let mut b = Brain::new(origin, at, get_f(nbt, "w_yaw", 0.0), c.charge_attack, (origin.x as u64) << 20 ^ origin.z as u64);
        b.aggression = get_f(nbt, "w_aggr", 0.0);
        b.failures = get_i(nbt, "w_fail", 0).max(0) as u32;
        b.restore(PhaseId::from_id(get_i(nbt, "w_phase", 1) as u8));
        if fight.warden.as_ref().is_some_and(|w| w.dying_flight) {
            b.enter_dying();
        }
        brain = Some(b);
    } else if fight.stage == FightStage::Active {
        // An active fight with no saved warden: summon one (the lost-warden rescue).
        fight.warden = Some(wr::Warden::new(&c));
        brain = Some(Brain::new(origin, V3::centre(origin + Pos::new(0, wr::WARDEN_SPAWN_HEIGHT, 0)), 0.0, c.charge_attack, 7));
    }
    // Room for every crystal the raising will add: sized to the saved count only, the first raised crystal
    // indexed past the end (a panic each tick that stopped every summoning at stage 2).
    let n = fight.crystals.len().max(wr::CRYSTAL_COUNT);
    Live {
        fight,
        brain,
        warden: None,
        crystals: vec![None; n],
        shots: Vec::new(),
        withers: Vec::new(),
        bar: None,
        bar_players: HashSet::new(),
        tracked: Vec::new(),
        forced: false,
        rng: Rng(((origin.x as u64) << 32 ^ origin.z as u64 ^ 0xEC11_95E0) | 1),
        t: 0,
        slowed: false,
        pulse_seq: 0,
        pulse_life: 20,
        pulse_g: 0.0,
        restart_seq: 0,
        crystal_pulse: vec![0; wr::CRYSTAL_COUNT],
        crystal_flicker: vec![0; wr::CRYSTAL_COUNT],
        trap_last: HashMap::new(),
        air_ticks: HashMap::new(),
        wing_hits: HashMap::new(),
        moved,
        dirty: false,
    }
}

fn save(nbt: &mut Compound, live: &Live) {
    let (k, t, n) = live.fight.stage.id();
    set_i(nbt, "stage", k as i32);
    set_i(nbt, "stage_t", t as i32);
    set_i(nbt, "stage_n", n as i32);
    set_b(nbt, "defeated", live.fight.defeated() || live.moved);
    set_b(nbt, "moved", live.moved);
    let cs = &live.fight.crystals;
    set_ints(nbt, "c_shield", &cs.iter().map(|c| c.shield as i32).collect::<Vec<_>>());
    set_ints(nbt, "c_unstable", &cs.iter().map(|c| c.unstable as i32).collect::<Vec<_>>());
    set_ints(nbt, "c_alive", &cs.iter().map(|c| c.alive as i32).collect::<Vec<_>>());
    match (&live.fight.warden, &live.brain) {
        (Some(w), Some(b)) => {
            set_f(nbt, "w_health", w.health);
            set_f(nbt, "w_shield", w.shield);
            set_b(nbt, "w_dying", w.dying_flight);
            set_i(nbt, "w_death", w.death_ticks.map_or(-1, |t| t as i32));
            set_f(nbt, "w_x", b.body.pos.x);
            set_f(nbt, "w_y", b.body.pos.y);
            set_f(nbt, "w_z", b.body.pos.z);
            set_f(nbt, "w_yaw", b.body.yaw);
            set_f(nbt, "w_aggr", b.aggression);
            set_i(nbt, "w_fail", b.failures as i32);
            set_i(nbt, "w_phase", b.phase_id().id() as i32);
        }
        _ => {
            for key in ["w_health", "w_shield", "w_dying", "w_death", "w_x", "w_y", "w_z", "w_yaw", "w_aggr", "w_fail", "w_phase"] {
                remove(nbt, key);
            }
        }
    }
}

// ---- The crystal block ---------------------------------------------------------------------------------------------

#[mod_api::sunrise_part]
impl BlockEntityPart for CrystalBlockPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Perf budget: a fight already in memory runs without a copy of the fields; they are copied only on the ticks
        // it saves (every 20, or when something changed), as `fight_tick` would.
        let Some((at, saved)) = event.subject.with_view(|v| (v.position(), v.nbt().contains_key(&j("stage")))) else { return };
        if saved {
            let p = pos(at);
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else { return };
            if let Some(mut live) = fights(|m| m.remove(&(level, p))) {
                fight_step(host, level, p, &mut live);
                if live.t % 20 == 0 || live.dirty {
                    tick_on_fields(&mut event.subject, |_, _, fields| fight_save(&mut fields.nbt, p, &mut live));
                }
                fights(|m| m.insert((level, p), live));
                return;
            }
        }
        tick_on_fields(&mut event.subject, |host, p, fields| {
            let Some(level) = host.level(host.dimension()) else { return };
            fight_tick(host, level, p, &mut fields.nbt);
        });
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        set_b(&mut tag, "defeated", get_b(event.entity.nbt(), "defeated"));
        Some(tag)
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let p = pos([event.pos.x, event.pos.y, event.pos.z]);
        let nbt = event.entity.nbt();
        let defeated = get_b(nbt, "defeated");
        let moved = get_b(nbt, "moved");
        if super::with_state(|s| s.quiet.contains(&p)) {
            return;
        }
        match wr::crystal_block_broken(defeated, moved, &cfg()) {
            wr::CrystalBlockBreak::Restore => lock(&PENDING).push(Pending::Restore(p, nbt.clone())),
            wr::CrystalBlockBreak::Shatter { shards, explode } => {
                if shards > 0
                    && let Some(k) = cached_item_key("sunnyevolution:eclipse_shard")
                    && let Some(stack) = ItemStack::new(k, shards)
                {
                    let _ = event.effects.drop_slot(Some(stack));
                }
                lock(&PENDING).push(Pending::Shatter(p, explode));
            }
        }
        fights(|m| m.retain(|(_, q), _| *q != p));
        set_open(p, false);
    }

    /// A field guide scene (GuideME, `nbt='{guide:1,...}'`) has no world and no render pipelines: it draws its own
    /// look (`warden_fx::render_guide_block`).
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        if get_b(event.entity.nbt(), "guide") {
            super::warden_fx::render_guide_block(host, event);
        } else {
            super::warden_fx::render_crystal_block(host, event);
        }
    }

    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        // Bounds are in blocks from the block's lower north-west corner (relative), not world coordinates: absolute
        // ones put the box far away and the engine culled the render every frame.
        *event.bounds = [-3.0, -3.0, -3.0, 4.0, 4.0, 4.0];
    }

    fn block_entity_view_distance(&self, _host: &dyn ClientHost, event: &mut BlockEntityViewDistanceEvent<'_>) {
        event.distance = 256.0;
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CrystalBlockPart {
    /// Placing one by hand in survival kills the placer (09, "implosion" damage).
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let Some(uuid) = placer.uuid(host) else { return };
        let Some(pl) = host.player(uuid) else { return };
        let survival = !pl.is_creative(&*host).unwrap_or(false) && !pl.is_spectator(&*host).unwrap_or(false);
        if wr::crystal_placement_kills(survival) {
            let _ = placer.hurt(host, DMG_IMPLOSION, f32::MAX, None, None);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for PartBlockPart {}

enum Pending {
    /// The block entity's update tag changed (the defeat): send it again.
    Sync(Pos),
    /// Broken before the defeat: put back with its saved fight.
    Restore(Pos, Compound),
    /// Broken after: remove the parts, maybe explode.
    Shatter(Pos, bool),
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

/// Mining the crystal: no progress while its warden is undefeated (09). Both sides read the block entity's
/// `defeated` flag (the client from the update tag, sent again when it changes).
pub(crate) fn unbreakable_now(host: &dyn Host, p: [i32; 3]) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    if super::vault::block_id(host, level, pos(p)).as_deref() != Some(CRYSTAL_BLOCK) {
        return false;
    }
    let defeated = host.block_entity(level, p).and_then(|e| e.data(host)).is_some_and(|d| get_b(&d, "defeated"));
    !(defeated || crystal_breakable(p))
}

/// Server tick: deferred block work and the puppet clean-up of unloaded fights.
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let jobs = std::mem::take(&mut *lock(&PENDING));
    for job in jobs {
        if let Pending::Sync(p) = &job {
            sync_at(host, arr(*p));
            continue;
        }
        for level in all_levels(&*host) {
            match &job {
                Pending::Sync(_) => {}
                Pending::Restore(p, nbt) => {
                    if super::vault::block_id(&*host, level, *p).as_deref() == Some("minecraft:air")
                        && let Some(s) = host.block_state_id(CRYSTAL_BLOCK)
                    {
                        let _ = level.set_block(host, arr(*p), s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                        if let Some(e) = host.block_entity(level, arr(*p)) {
                            let _ = e.replace_data(host, nbt.clone());
                        }
                    }
                }
                Pending::Shatter(p, explode) => {
                    let Some(air) = host.block_state_id("minecraft:air") else { continue };
                    let mut found = false;
                    for (q, b) in isle::crystal_blocks(*p) {
                        if b == IsleBlock::EclipseCrystalPart && super::vault::block_id(&*host, level, q).as_deref() == Some(PART_BLOCK) {
                            let _ = level.set_block(host, arr(q), air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                            found = true;
                        }
                    }
                    if found && *explode {
                        let _ = level.explode(host, None, centre(*p), wr::CRYSTAL_BLOCK_EXPLOSION_POWER, false, ExplosionInteraction::Block,
                                              ExplosionSettings::default());
                    }
                }
            }
        }
    }
}

// ---- The fight tick ------------------------------------------------------------------------------------------------

fn fight_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound) {
    let key = (level, p);
    let mut live = match fights(|m| m.remove(&key)) {
        Some(l) => l,
        None => {
            // A crystal away from its isle's centre (placed by hand) runs no fight (S50).
            let c = super::config().isle.clone();
            let moved = isle::nearest_centre(p.x, p.z, &c) != Some(p) || get_b(nbt, "moved");
            load(nbt, p, moved)
        }
    };
    fight_step(host, level, p, &mut live);
    if live.t % 20 == 0 || live.dirty || !nbt.contains_key(&j("stage")) {
        fight_save(nbt, p, &mut live);
    }
    fights(|m| m.insert(key, live));
}

/// One tick of a fight (or of its release), without its saved data: run and release write none of the crystal
/// block's own data (its sync and restore are deferred to the server tick).
fn fight_step(host: &mut dyn ServerHost, level: LevelRef, p: Pos, live: &mut Live) {
    live.t += 1;
    // Diagnostics (a test fight stayed at stage 2 in its saved data): every stage change and the first obelisks.
    let before = live.fight.stage.id();
    let next_before = before.2;
    let _ = next_before;
    set_open(p, live.fight.defeated() || live.moved);
    if !(live.fight.defeated() || live.moved) {
        run(host, level, p, live);
    } else {
        release(host, level, live);
    }
    let after = live.fight.stage.id();
    if after.0 != before.0 || (after.0 == 2 && after.2 != before.2 && after.2 <= 3) {
        diag(&format!("Sunny Evolution: warden fight at {p:?}: stage {} -> {} (next {} -> {}, t {})", before.0, after.0, before.2, after.2, live.t));
    }
}

fn fight_save(nbt: &mut Compound, p: Pos, live: &mut Live) {
    {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 200 == 0 {
            diag(&format!("Sunny Evolution: warden fight at {p:?} saved: stage {:?} t {}", live.fight.stage.id(), live.t));
        }
    }
    let was = get_b(nbt, "defeated");
    save(nbt, live);
    live.dirty = false;
    if get_b(nbt, "defeated") != was {
        lock(&PENDING).push(Pending::Sync(p));
    }
}

fn mob_loot(host: &dyn Host, level: LevelRef) -> bool {
    for name in ["mob_drops", "doMobLoot", "minecraft:mob_drops"] {
        if let Ok(Some(GameRuleValue::Bool(b))) = level.game_rule(host, name) {
            return b;
        }
    }
    true
}

fn mob_griefing(host: &dyn Host, level: LevelRef) -> bool {
    for name in ["mob_griefing", "mobGriefing", "minecraft:mob_griefing"] {
        if let Ok(Some(GameRuleValue::Bool(b))) = level.game_rule(host, name) {
            return b;
        }
    }
    true
}

fn players_near(host: &mut dyn ServerHost, level: LevelRef, at: V3, r: f64) -> Vec<(PlayerRef, u128)> {
    let mut out = Vec::new();
    let _ = level.visit_online_players(&*host, &mut |pl| {
        out.push(pl);
        ControlFlow::Continue(())
    });
    let near: Vec<PlayerRef> = out
        .into_iter()
        .filter(|pl| {
            let e = pl.entity();
            let alive = e.is_alive(&*host).unwrap_or(false);
            alive && e.position(&*host).is_some_and(|ps| V3::of(ps).dist(at) <= r)
        })
        .collect();
    let mut res = Vec::new();
    for pl in near {
        if let Some(u) = pl.entity().uuid(host) {
            res.push((pl, u));
        }
    }
    res
}

fn run(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live) {
    let c = cfg();
    let arena = V3::centre(o);
    if live.t % 20 == 1 || live.tracked.is_empty() {
        live.tracked = players_near(host, level, arena, wr::TRACK_RADIUS);
    }
    if live.tracked.is_empty() {
        release(host, level, live);
        return;
    }
    force_chunks(host, level, o, live, true);
    // The summoning sequence (and the warden's appearance).
    if live.fight.stage != FightStage::Active {
        let trigger = live.tracked.iter().any(|(pl, _)| {
            pl.entity().position(&*host).is_some_and(|ps| live.fight.triggers(Pos::new(ps[0].floor() as i32, ps[1].floor() as i32, ps[2].floor() as i32)))
        });
        let before = live.fight.stage;
        let events = live.fight.tick_summoning(trigger, &c, &mut live.rng);
        if live.fight.stage != before {
            live.dirty = true;
        }
        for e in events {
            fight_event(host, level, o, live, e);
        }
        sync_puppets(host, level, o, live);
        update_bar(host, level, o, live);
        return;
    }
    // The fight.
    ensure_puppets(host, level, o, live);
    let wpos = live.brain.as_ref().map(|b| b.body.pos).unwrap_or(arena);
    let events = live.fight.tick((wpos.x, wpos.y, wpos.z), mob_loot(&*host, level), &mut live.rng);
    for e in events {
        fight_event(host, level, o, live, e);
    }
    if live.fight.defeated() {
        return;
    }
    let dying_anim = live.fight.warden.as_ref().is_some_and(|w| w.death_ticks.is_some());
    if dying_anim {
        death_step(host, level, live);
    } else if live.brain.is_some() {
        brain_step(host, level, o, live);
    }
    projectiles_step(host, level, o, live);
    sync_puppets(host, level, o, live);
    update_bar(host, level, o, live);
}

/// Forget the fight's hold on its chunks and its puppets (nobody tracked, or the fight is over).
fn release(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live) {
    let o = live.fight.origin;
    force_chunks(host, level, o, live, false);
    for e in live.crystals.iter_mut().chain(std::iter::once(&mut live.warden)) {
        if let Some(ent) = e.take() {
            index_set(ent.id(), None);
            let _ = ent.discard(host);
        }
    }
    for s in live.shots.drain(..) {
        if let Some(ent) = s.entity {
            index_set(ent.id(), None);
            let _ = ent.discard(host);
        }
    }
    if live.fight.defeated()
        && let Some(bar) = live.bar.take()
    {
        let _ = bar.remove(host);
    } else if let Some(bar) = live.bar {
        for (pl, _) in std::mem::take(&mut live.tracked) {
            let _ = bar.remove_player(host, pl);
        }
        live.bar_players.clear();
        let _ = bar.set_visible(host, false);
    }
}

fn force_chunks(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, on: bool) {
    if live.forced == on {
        return;
    }
    let Some(k) = keys() else { return };
    let (cx, cz) = (o.x.div_euclid(16), o.z.div_euclid(16));
    let r = wr::CHUNK_RADIUS;
    for dx in -r..=r {
        for dz in -r..=r {
            if let Some(ch) = level.chunk_ref(&*host, [cx + dx, cz + dz]) {
                let _ = ch.set_mod_forced(host, k.tickets, TicketOwner::Block(arr(o)), on, false);
            }
        }
    }
    live.forced = on;
}

// ---- Fight events ------------------------------------------------------------------------------------------------

fn sound(host: &mut dyn ServerHost, level: LevelRef, at: V3, id: &str, volume: f32, pitch: f32) {
    let _ = level.play_sound(host, id, at.arr(), SoundSource::Hostile, volume, pitch, None);
}

fn particle(host: &mut dyn ServerHost, level: LevelRef, key: ParticleKey, at: V3, spread: [f64; 3], speed: f64, count: i32) {
    let _ = level.send_particles(host, &ParticleOptions::simple(key), None, at.arr(), spread, speed, count);
}

fn fight_event(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, e: FightEvent) {
    let c = cfg();
    match e {
        FightEvent::Roar(at) => sound(host, level, V3::of(at), "minecraft:entity.ender_dragon.growl", 64.0, 0.8 + live.rng.f64() as f32 * 0.3),
        FightEvent::SpawnCrystal { index, pos: p } => {
            raise_obelisk(host, level, p, live);
            live.dirty = true;
            let _ = index;
        }
        FightEvent::SpawnWarden { pos: at, yaw } => {
            let v = V3::centre(at);
            live.brain = Some(Brain::new(o, V3::new(v.x, at.y as f64, v.z), yaw as f64, c.charge_attack, live.rng.next_u64()));
            live.dirty = true;
            // The summoned-entity advancement trigger has no API (MISSING-APIS).
        }
        FightEvent::Crystal { index, event } => match event {
            CrystalEvent::Sparks => {
                if let Some(k) = keys()
                    && let Some(cr) = live.fight.crystals.get(index)
                {
                    let at = V3::of(cr.entity_pos()).add(V3::new(0.0, 2.0, 0.0));
                    particle(host, level, k.firework, at, [0.2, 0.3, 0.2], 0.35, 3);
                }
            }
            CrystalEvent::Flicker => {
                live.crystal_flicker[index] = live.crystal_flicker[index].wrapping_add(1);
                if let Some(cr) = live.fight.crystals.get(index) {
                    sound(host, level, V3::of(cr.entity_pos()), "sunnyevolution:crystal_unstable", 6.0, 0.9 + live.rng.f64() as f32 * 0.2);
                }
            }
            CrystalEvent::Stabilised => {
                if let Some(cr) = live.fight.crystals.get(index) {
                    sound(host, level, V3::of(cr.entity_pos()), "sunnyevolution:crystal_restore", 8.0, 0.5 + live.rng.f64() as f32 * 0.2);
                }
            }
            CrystalEvent::RechargePulse => live.crystal_pulse[index] = live.crystal_pulse[index].wrapping_add(1),
        },
        FightEvent::CrystalDestroyed { .. } => {}
        FightEvent::Warden(we) => {
            let at = live.brain.as_ref().map(|b| b.body.pos).unwrap_or(V3::centre(o));
            match we {
                WardenEvent::DeathSound => {
                    let _ = level.global_level_event(host, 1028, [at.x as i32, at.y as i32, at.z as i32], 0);
                }
                WardenEvent::Xp(n) => {
                    let _ = level.award_experience(host, at.x, at.y, at.z, n);
                }
                WardenEvent::DeathBlast => {
                    if let Some(k) = keys() {
                        particle(host, level, k.emitter, at.add(V3::new(0.0, 2.0, 0.0)), [4.0, 2.0, 4.0], 0.0, 1);
                    }
                }
                WardenEvent::Died => {
                    super::armour::dust_shower(host, level, at.arr(), live.rng.next_u64());
                }
            }
        }
        FightEvent::Defeated => {
            // 09 "Defeat": the drake heart at the centre of O + 20, no motion, no gravity, invulnerable, never despawning.
            let at = V3::centre(o + Pos::new(0, wr::DRAKE_HEART_HEIGHT, 0));
            if let Some(heart) = stack_of(&*host, "sunnyevolution:drake_heart", 1)
                && let Ok(Some(item)) = level.spawn_item_with_motion(host, at.x, at.y, at.z, heart, [0.0; 3], 10)
            {
                let _ = item.set_no_gravity(host, true);
                let _ = item.set_invulnerable(host, true);
                let _ = item.set_persistent(host, true);
                let mut c = Compound::new();
                c.insert(j("Age"), Tag::Short(-32768));
                let _ = item.merge_nbt(host, c);
            }
            for w in std::mem::take(&mut live.withers) {
                if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(w)) {
                    let _ = e.discard(host);
                }
            }
            live.dirty = true;
            live.brain = None;
            release(host, level, live);
            if let Some(bar) = live.bar.take() {
                let _ = bar.remove(host);
            }
        }
    }
}

/// 09 "Raising the obelisks": clear the 21-cube, build the obelisk, charged obsidian at P, the crystal on top.
fn raise_obelisk(host: &mut dyn ServerHost, level: LevelRef, p: Pos, live: &mut Live) {
    let void_mode = super::config().isle.void_mode;
    let Some(air) = host.block_state_id("minecraft:air") else { return };
    for dx in -10..=10 {
        for dy in -10..=10 {
            for dz in -10..=10 {
                let q = p + Pos::new(dx, dy, dz);
                if level.block_state(&*host, arr(q)).is_some_and(|s| s != air) {
                    let _ = level.set_block(host, arr(q), air, BlockUpdateFlags::CLIENTS);
                }
            }
        }
    }
    let ob = isle::obelisk(p, void_mode, &mut live.rng);
    for l in &ob.lightning {
        let _ = level.strike_lightning(host, [l.x as f64 + 0.5, l.y as f64, l.z as f64 + 0.5], true);
    }
    for (q, b) in &ob.blocks {
        let id = b.id();
        let state = if *b == IsleBlock::NetherBrickSlab { host.block_state_id("minecraft:nether_brick_slab[type=bottom]").or_else(|| host.block_state_id(id)) } else { host.block_state_id(id) };
        if let Some(s) = state {
            let _ = level.set_block(host, arr(*q), s, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
}

// ---- Puppets ------------------------------------------------------------------------------------------------------

fn spawn_puppet(host: &mut dyn ServerHost, level: LevelRef, kind: &str, at: V3, yaw: f32) -> Option<EntityRef> {
    let mut s = EntitySpawn::new(SpawnBody::General);
    s.rotation = Some([yaw, 0.0]);
    level.spawn_entity(host, kind, at.arr(), &s)
}

fn alive_puppet(host: &dyn Host, e: Option<EntityRef>) -> Option<EntityRef> {
    e.filter(|e| e.is_alive(host).unwrap_or(false))
}

/// Crystal puppets for every living crystal raised so far, and the warden's.
fn ensure_puppets(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live) {
    for i in 0..live.fight.crystals.len() {
        let alive = live.fight.crystals[i].alive;
        let have = alive_puppet(&*host, live.crystals[i]);
        if alive && have.is_none() {
            let at = V3::of(live.fight.crystals[i].entity_pos());
            if let Some(e) = spawn_puppet(host, level, CRYSTAL, at, 0.0) {
                index_set(e.id(), Some((level, o, Role::Crystal(i))));
                live.crystals[i] = Some(e);
            }
        } else if !alive && let Some(e) = have {
            index_set(e.id(), None);
            let _ = e.discard(host);
            live.crystals[i] = None;
        }
    }
    if let Some(b) = live.brain.as_ref()
        && alive_puppet(&*host, live.warden).is_none()
        && let Some(e) = spawn_puppet(host, level, WARDEN, b.body.pos, b.body.yaw as f32)
    {
        index_set(e.id(), Some((level, o, Role::Warden)));
        live.warden = Some(e);
    }
}

fn set_look(host: &mut dyn ServerHost, e: EntityRef, v: Vec<f32>) {
    if let Some(k) = keys() {
        let _ = k.look.set(host, Holder::Entity(e.id()), Look(v));
    }
}

fn sync_puppets(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live) {
    if !matches!(live.fight.stage, FightStage::Active) {
        // During the raising, the crystals already stand (invulnerable, spawn beams).
        for i in 0..live.fight.crystals.len() {
            if alive_puppet(&*host, live.crystals[i]).is_none() {
                let at = V3::of(live.fight.crystals[i].entity_pos());
                if let Some(e) = spawn_puppet(host, level, CRYSTAL, at, 0.0) {
                    index_set(e.id(), Some((level, o, Role::Crystal(i))));
                    live.crystals[i] = Some(e);
                }
            }
        }
    }
    let centre = V3::centre(o);
    let above = V3::centre(o + Pos::new(0, wr::WARDEN_SPAWN_HEIGHT, 0));
    for i in 0..live.fight.crystals.len() {
        let Some(e) = live.crystals[i] else { continue };
        let cr = &live.fight.crystals[i];
        let mut v = vec![0.0f32; lc::LEN];
        v[lc::KIND] = 2.0;
        v[lc::SHIELD] = (cr.shield / cr.max_shield) as f32;
        v[lc::UNSTABLE] = cr.is_unstable() as u8 as f32;
        v[lc::INVULNERABLE] = cr.invulnerable as u8 as f32;
        v[lc::CENTRE..lc::CENTRE + 3].copy_from_slice(&[centre.x as f32, centre.y as f32, centre.z as f32]);
        v[lc::SPAWN_BEAM..lc::SPAWN_BEAM + 3].copy_from_slice(&[above.x as f32, above.y as f32, above.z as f32]);
        v[lc::PULSE_SEQ] = live.crystal_pulse[i] as f32;
        v[lc::FLICKER_SEQ] = live.crystal_flicker[i] as f32;
        set_look(host, e, v);
    }
    let (Some(e), Some(b), Some(w)) = (live.warden, live.brain.as_ref(), live.fight.warden.as_ref()) else { return };
    let _ = e.teleport_to(host, b.body.pos.arr(), Some([b.body.yaw as f32, 0.0]));
    let mut v = vec![0.0f32; lw::LEN];
    v[lw::KIND] = 1.0;
    v[lw::HEALTH] = (w.health / w.max_health) as f32;
    v[lw::SHIELD] = if w.max_shield > 0.0 { (w.shield / w.max_shield) as f32 } else { 0.0 };
    v[lw::IMMUNE] = b.is_immune() as u8 as f32;
    v[lw::CRYSTALS] = live.fight.crystals_alive() as f32;
    v[lw::PHASE] = b.phase_id().id() as f32;
    v[lw::CHARGE] = b.charge_progress() as f32;
    v[lw::DEATH] = w.death_ticks.map_or(0.0, |t| t as f32);
    v[lw::HURT] = w.hurt_flash as f32;
    v[lw::STATIONARY] = b.is_stationary() as u8 as f32;
    let healer = live.fight.healer.and_then(|h| live.fight.crystals.get(h)).filter(|c| c.alive).map(|c| V3::of(c.entity_pos()).add(V3::new(0.0, 2.0, 0.0)));
    match healer {
        Some(h) => v[lw::HEALER..lw::HEALER + 3].copy_from_slice(&[h.x as f32, h.y as f32, h.z as f32]),
        None => v[lw::HEALER..lw::HEALER + 3].copy_from_slice(&[f32::NAN; 3]),
    }
    v[lw::LASER_W] = -1.0;
    v[lw::BEAM_B] = -1.0;
    v[lw::BEAM_X] = -1.0;
    if let ai::Phase::Laser(l) = &b.phase {
        if l.charge.full() {
            v[lw::BEAM_B] = l.beam_charge() as f32;
            v[lw::BEAM_X] = l.secondary().map_or(-1.0, |x| x as f32);
        }
        if let Some((from, to, pw)) = l.beam {
            v[lw::LASER..lw::LASER + 6].copy_from_slice(&[from.x as f32, from.y as f32, from.z as f32, to.x as f32, to.y as f32, to.z as f32]);
            v[lw::LASER_W] = pw as f32;
        }
    }
    v[lw::ORIGIN..lw::ORIGIN + 3].copy_from_slice(&[o.x as f32, o.y as f32, o.z as f32]);
    v[lw::PULSE_SEQ] = live.pulse_seq as f32;
    v[lw::PULSE_LIFE] = live.pulse_life as f32;
    v[lw::PULSE_G] = live.pulse_g;
    v[lw::RESTART_SEQ] = live.restart_seq as f32;
    let (trap, _pull, haze) = b.player_effects();
    v[lw::TRAP] = (trap && b.is_immune()) as u8 as f32;
    v[lw::HAZE] = haze as u8 as f32;
    set_look(host, e, v);
}

fn update_bar(host: &mut dyn ServerHost, _level: LevelRef, o: Pos, live: &mut Live) {
    if !live.fight.stage.bar_visible() {
        return;
    }
    if live.bar.is_none() {
        let id = format!("sunnyevolution:eclipse_warden_{}_{}", o.x, o.z);
        live.bar = host.boss_bar(&id).or_else(|| host.create_boss_bar(&id, Text::translate("entity.sunnyevolution.eclipse_warden", Vec::new())).ok().flatten());
        if let Some(bar) = live.bar {
            let _ = bar.set_max(host, 1000);
            let _ = bar.set_play_boss_music(host, true);
            let _ = bar.set_create_world_fog(host, true);
        }
    }
    let Some(bar) = live.bar else { return };
    let _ = bar.set_visible(host, true);
    let immune = live.brain.as_ref().is_some_and(|b| b.is_immune());
    match live.fight.boss_bar(immune) {
        Some(bb) => {
            let _ = bar.set_value(host, (bb.health * 1000.0).round() as i32);
            let _ = bar.set_color(host, if bb.colour == wr::BarColour::Purple { BossBarColor::Purple } else { BossBarColor::Red });
        }
        None => {
            let _ = bar.set_value(host, 1000);
            let _ = bar.set_color(host, BossBarColor::Purple);
        }
    }
    let now: HashSet<u128> = live.tracked.iter().map(|(_, u)| *u).collect();
    for (pl, u) in &live.tracked {
        if live.bar_players.insert(*u) {
            let _ = bar.add_player(host, *pl);
        }
    }
    let gone: Vec<u128> = live.bar_players.difference(&now).copied().collect();
    for u in gone {
        live.bar_players.remove(&u);
        if let Some(pl) = host.player(u) {
            let _ = bar.remove_player(host, pl);
        }
    }
}

// ---- The warden's tick ------------------------------------------------------------------------------------------

/// The AI's view of the world this tick.
struct View<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    warden: V3,
    tracked: usize,
    players: Vec<(Target, bool, bool)>,
    withers: usize,
}

impl AiWorld for View<'_> {
    fn tracked_players(&self) -> usize {
        self.tracked
    }
    fn close_player(&self) -> bool {
        self.players.iter().any(|(t, attackable, _)| *attackable && t.feet.dist(self.warden) <= 30.0)
    }
    fn attackable(&self) -> Vec<u64> {
        let centre = self.warden;
        let _ = centre;
        self.players.iter().filter(|(_, a, near)| *a && *near).map(|(t, _, _)| t.id).collect()
    }
    fn target(&self, id: u64) -> Option<Target> {
        self.players.iter().find(|(t, _, _)| t.id == id).map(|(t, _, _)| *t).filter(|t| t.feet.dist(self.warden) <= 300.0)
    }
    fn terrain_top(&self, _x: i32, _z: i32) -> i32 {
        // The column top is read through a block ray down from the build limit would cost a ray per waypoint per
        // tick; the circling height is max(O + 40, top) and the isle never reaches O + 40 (S53).
        i32::MIN
    }
    fn ray_block(&self, from: V3, to: V3) -> Option<V3> {
        let hit = clip_hit(self.level, self.host, from.arr(), to.arr(), ClipBlock::Collider, ClipFluid::None)?;
        (!hit.miss).then(|| V3::of(hit.location))
    }
    fn withers_alive(&self) -> usize {
        self.withers
    }
}

fn player_target(host: &mut dyn ServerHost, pl: PlayerRef, uuid: u128, arena: V3, warden: V3, peaceful: bool) -> Option<(Target, bool, bool)> {
    let e = pl.entity();
    let feet = V3::of(e.position(&*host)?);
    let bb = e.bounding_box(&*host);
    let centre = bb.map(|b| V3::new((b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, (b[0][2] + b[1][2]) / 2.0)).unwrap_or(feet.add(V3::new(0.0, 0.9, 0.0)));
    let vel = V3::of(e.delta_movement(&*host).unwrap_or([0.0; 3]));
    let creative = pl.is_creative(&*host).unwrap_or(false);
    let spectator = pl.is_spectator(&*host).unwrap_or(false);
    let attackable = !creative && !spectator && !peaceful && feet.dist(warden) <= 300.0;
    let near = feet.dist(arena) <= 200.0;
    Some((Target { id: uuid as u64, feet, centre, vel, invulnerable: creative }, attackable, near))
}

fn uuid_of(live: &Live, id: u64) -> Option<(PlayerRef, u128)> {
    live.tracked.iter().find(|(_, u)| *u as u64 == id).copied()
}

fn brain_step(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live) {
    let c = cfg();
    let arena = V3::centre(o);
    let Some(wpos) = live.brain.as_ref().map(|b| b.body.pos) else { return };
    let peaceful = level.difficulty(&*host).is_some_and(|d| d == "peaceful");
    let mut players = Vec::new();
    for (pl, u) in live.tracked.clone() {
        if let Some(t) = player_target(host, pl, u, arena, wpos, peaceful) {
            players.push(t);
        }
    }
    let withers = live.withers.iter().filter(|u| level.entity_by_uuid(&*host, EntityUuid(**u)).is_some_and(|e| e.is_alive(&*host).unwrap_or(false))).count();
    let acts = {
        let view = View { host: &*host, level, warden: wpos, tracked: live.tracked.len(), players: players.clone(), withers };
        let (shield, alive) = live.fight.warden.as_ref().map(|w| (w.shield, live.fight.crystals_alive())).unwrap_or((0.0, 0));
        let slowed = live.slowed;
        let b = live.brain.as_mut().expect("brain");
        b.tick(&view, shield, c.shield, c.health, alive, slowed)
    };
    for a in acts {
        act(host, level, o, live, a, &players);
    }
    if live.fight.warden.as_ref().is_some_and(|w| w.death_ticks.is_none()) {
        contact(host, level, live);
        charged_effects(host, level, o, live, &players);
    }
}

fn act(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, a: Act, players: &[(Target, bool, bool)]) {
    let Some(wpos) = live.brain.as_ref().map(|b| b.body.pos) else { return };
    let warden = live.warden;
    match a {
        Act::Shoot { from, dir, fuse } => {
            let p = Projectile::new(from, dir, fuse);
            let entity = spawn_puppet(host, level, PROJECTILE, from, 0.0);
            if let Some(e) = entity {
                index_set(e.id(), Some((level, o, Role::Projectile)));
                set_look(host, e, vec![3.0]);
            }
            live.shots.push(Shot { entity, p });
        }
        Act::ShootSound { pitch } => sound(host, level, wpos, "minecraft:entity.ender_dragon.shoot", 32.0, pitch),
        Act::ShootEvent => {
            let _ = level.level_event(host, 1017, [wpos.x as i32, wpos.y as i32, wpos.z as i32], 0);
        }
        Act::Puff(at) => {
            if let Some(k) = keys() {
                particle(host, level, k.explosion, at, [0.0; 3], 0.0, 1);
            }
        }
        Act::Growl { pitch } => sound(host, level, wpos, "minecraft:entity.ender_dragon.growl", 20.0, pitch),
        Act::Bite { target } => {
            if let Some((pl, _)) = uuid_of(live, target) {
                let e = pl.entity();
                let _ = e.hurt(host, DMG_CONTACT, wr::CHARGE_DAMAGE as f32, warden, warden);
                for _ in 0..2 {
                    sound(host, level, wpos, "minecraft:entity.generic.eat", 20.0, 0.95 + live.rng.f64() as f32 * 0.2);
                }
                if let Some(at) = e.position(&*host) {
                    super::warden_fx::send_burst(host, level, V3::of(at).add(V3::new(0.0, 1.0, 0.0)));
                }
            }
        }
        // The beam line reaches clients through the warden's Look (sync_puppets).
        Act::Laser { .. } => {}
        Act::LaserBlast(at) => {
            let interaction = if mob_griefing(&*host, level) { ExplosionInteraction::Mob } else { ExplosionInteraction::None };
            let mut s = ExplosionSettings::default();
            s.damage_type = Some(DMG_LASER.to_owned());
            let _ = level.explode(host, warden, at.arr(), 8.0, false, interaction, s);
            explosion_on_crystals(host, level, o, live, at, 8.0);
        }
        Act::LaserHit { target, amount, bypass } => {
            if let Some((pl, _)) = uuid_of(live, target) {
                let e = pl.entity();
                if bypass && let Some(l) = host.living(e) {
                    // 09: the full secondary sets health directly; the death is recorded as laser damage.
                    let h = l.health(&*host).unwrap_or(0.0);
                    if h > 1.0 {
                        let _ = l.set_health(host, 1.0);
                    }
                }
                let _ = e.hurt(host, DMG_LASER, amount.min(f32::MAX as f64) as f32, warden, warden);
            }
        }
        Act::ChargePulse { g, life } => {
            live.pulse_seq = live.pulse_seq.wrapping_add(1);
            live.pulse_life = life;
            live.pulse_g = g as f32;
            sound(host, level, wpos, "sunnyevolution:crystal_beam", 64.0, 1.0 + g as f32);
        }
        Act::ChargeRestart => live.restart_seq = live.restart_seq.wrapping_add(1),
        Act::SpawnWither(at) => spawn_wither(host, level, live, at),
        Act::RemoveWithers => remove_withers(host, level, live, wpos),
        Act::StartDeath => {
            if let Some(w) = live.fight.warden.as_mut() {
                w.start_death();
            }
            live.dirty = true;
        }
        Act::Phase(_) => live.dirty = true,
    }
    let _ = players;
}

/// The warden wither (09 "Warden wither"): a vanilla wither with 600 health, armour 4, speed 1.6 and follow range
/// 200, named, marked; its loot is cleared in `living_drops`. Its goals and block-breaking timer are vanilla's (no API,
/// MISSING-APIS).
fn spawn_wither(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live, at: V3) {
    let Some(e) = level.spawn_mob(host, "minecraft:wither", at.arr(), SpawnReason::MobSummoned) else { return };
    if let Some(l) = host.living(e) {
        for (attr, v) in [("minecraft:max_health", 600.0), ("minecraft:armor", 4.0), ("minecraft:movement_speed", 1.6),
                          ("minecraft:flying_speed", 1.6), ("minecraft:follow_range", 200.0)] {
            let _ = l.set_attribute_base(host, attr, v);
        }
        let _ = l.set_health(host, 600.0);
    }
    let _ = e.set_custom_name(host, Some(Text::translate("entity.sunnyevolution.warden_wither", Vec::new())));
    if let Some(k) = keys() {
        let _ = k.wither.set(host, Holder::Entity(e.id()), true);
    }
    if let Some(u) = e.uuid(host) {
        live.withers.push(u);
    }
}

fn remove_withers(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live, at: V3) {
    for u in std::mem::take(&mut live.withers) {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(u)) {
            let _ = e.discard(host);
        }
    }
    // Any other marked wither within 500 blocks (left from before a reload).
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, [at.x - 500.0, at.y - 500.0, at.z - 500.0], [at.x + 500.0, at.y + 500.0, at.z + 500.0], &mut |e| {
        found.push(e);
        ControlFlow::Continue(())
    });
    for e in found {
        if is_warden_wither(host, e.id()) {
            let _ = e.discard(host);
        }
    }
}

pub(crate) fn is_warden_wither(host: &mut dyn ServerHost, id: u32) -> bool {
    keys().is_some_and(|k| k.wither.get_existing(host, Holder::Entity(id), |v| v.copied().unwrap_or(false)).unwrap_or(false))
}

/// Withers aim at the nearest survival/adventure player within 200 blocks (09 "Wither spawner").
fn wither_targets(host: &mut dyn ServerHost, level: LevelRef, live: &Live) {
    for u in &live.withers {
        let Some(e) = level.entity_by_uuid(&*host, EntityUuid(*u)) else { continue };
        let Some(at) = e.position(&*host).map(V3::of) else { continue };
        let mut best: Option<(f64, PlayerRef)> = None;
        for (pl, _) in &live.tracked {
            if pl.is_creative(&*host).unwrap_or(false) || pl.is_spectator(&*host).unwrap_or(false) {
                continue;
            }
            let Some(ps) = pl.entity().position(&*host).map(V3::of) else { continue };
            let d = ps.dist(at);
            if d <= 200.0 && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, *pl));
            }
        }
        if let (Some((_, pl)), Some(m)) = (best, host.mob(e))
            && let Some(l) = host.living(pl.entity())
        {
            let _ = m.set_target(host, Some(l));
        }
    }
}

fn death_step(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live) {
    let Some(b) = live.brain.as_mut() else { return };
    // 09 "Death": rising 0.1 block and spinning 20 degrees per tick.
    b.body.pos.y += wr::DEATH_RISE_PER_TICK;
    b.body.yaw = (b.body.yaw + wr::DEATH_SPIN_PER_TICK) % 360.0;
    let at = b.body.pos;
    if let Some(k) = keys() {
        let r = &mut live.rng;
        let p = at.add(V3::new(r.f64() * 8.0 - 4.0, 2.0 + r.f64() * 4.0 - 2.0, r.f64() * 8.0 - 4.0));
        particle(host, level, k.explosion, p, [0.0; 3], 0.0, 1);
        if live.t % 10 == 0 {
            particle(host, level, k.emitter, p, [0.0; 3], 0.0, 1);
        }
    }
}

// ---- Contact effects (09) -----------------------------------------------------------------------------------------

/// Living entities in a box, without creative and spectator players (09 "Contact effects", "Burst").
fn living_in(host: &mut dyn ServerHost, level: LevelRef, bx: ai::Aabb) -> Vec<EntityRef> {
    let mut out = Vec::new();
    let _ = level.visit_entities_in(&*host, bx.min.arr(), bx.max.arr(), &mut |e| {
        out.push(e);
        ControlFlow::Continue(())
    });
    out.retain(|e| host.living(*e).is_some());
    out.into_iter()
        .filter(|e| {
            let player = e.uuid(host).and_then(|u| host.player(u));
            !player.is_some_and(|pl| pl.is_creative(&*host).unwrap_or(false) || pl.is_spectator(&*host).unwrap_or(false))
        })
        .collect()
}

fn contact(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live) {
    let (Some(b), Some(w)) = (live.brain.as_ref(), live.fight.warden.as_ref()) else { return };
    let stationary = b.is_stationary();
    let body = b.body;
    let flash = w.hurt_flash > 0;
    let warden = live.warden;
    live.slowed = false;
    if !flash {
        let parts = ai::parts(&body, stationary);
        let body_centre = parts[2].1.centre();
        for zone in ai::wing_zones(&body, stationary) {
            for e in living_in(host, level, zone) {
                let Some(at) = e.position(&*host).map(V3::of) else { continue };
                let push = ai::wing_push(at, body_centre);
                let _ = e.push(host, push.arr());
                let recent = live.wing_hits.get(&e.id()).is_some_and(|t| live.t.saturating_sub(*t) < 2);
                if !stationary && !recent {
                    let _ = e.hurt(host, DMG_CONTACT, ai::WING_DAMAGE as f32, warden, warden);
                    live.wing_hits.insert(e.id(), live.t);
                }
            }
        }
        for zone in ai::bite_zones(&body, stationary) {
            for e in living_in(host, level, zone) {
                let _ = e.hurt(host, DMG_CONTACT, ai::HEAD_DAMAGE as f32, warden, warden);
            }
        }
        live.wing_hits.retain(|_, t| live.t.saturating_sub(*t) < 5);
    }
    // Eating blocks.
    if !mob_griefing(&*host, level) {
        return;
    }
    let Some(air) = host.block_state_id("minecraft:air") else { return };
    let mut removed = Vec::new();
    for bx in ai::eating_zones(&body, stationary) {
        for x in bx.min.x.floor() as i32..=bx.max.x.floor() as i32 {
            for y in bx.min.y.floor() as i32..=bx.max.y.floor() as i32 {
                for z in bx.min.z.floor() as i32..=bx.max.z.floor() as i32 {
                    let p = Pos::new(x, y, z);
                    let Some(id) = super::vault::block_id(&*host, level, p) else { continue };
                    if matches!(id.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:fire") {
                        continue;
                    }
                    let immune = id == "minecraft:nether_bricks" || id == "minecraft:nether_brick_slab"
                        || host.block_key(&id).and_then(|k| block_in_tag(&*host, k, "minecraft:dragon_immune")).unwrap_or(false);
                    if immune {
                        live.slowed = true;
                    } else {
                        removed.push(p);
                    }
                }
            }
        }
    }
    for p in &removed {
        let _ = level.set_block(host, arr(*p), air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    if !removed.is_empty() {
        let p = removed[live.rng.range(0, removed.len() as i64 - 1) as usize];
        let _ = level.level_event(host, 2008, arr(p), 0);
    }
}

/// Trap, pull and flight denial while ground effect / aerial bombard charge (09 "Charged attacks: shared rules").
fn charged_effects(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, players: &[(Target, bool, bool)]) {
    let Some(b) = live.brain.as_ref() else { return };
    let (trap, pull, denial) = b.player_effects();
    if !pull {
        live.trap_last.clear();
        live.air_ticks.clear();
        if live.t % 20 == 0 {
            wither_targets(host, level, live);
        }
        return;
    }
    let g = b.charge_progress();
    let wpos = b.body.pos;
    let c16 = V3::centre(o + Pos::new(0, 16, 0));
    let oy = o.y as f64;
    for (pl, u) in live.tracked.clone() {
        let e = pl.entity();
        let Some(at) = e.position(&*host).map(V3::of) else { continue };
        let creative = pl.is_creative(&*host).unwrap_or(false);
        let valid = players.iter().any(|(t, _, _)| t.id == u as u64);
        if trap {
            let d = at.dist(c16);
            if let Some(last) = live.trap_last.get(&u).copied()
                && V3::of(last).dist(c16) <= ai::TRAP_RADIUS
                && d > ai::TRAP_RADIUS
                && d <= ai::TRAP_ESCAPE
            {
                let _ = e.teleport_to(host, last, None);
                continue;
            }
            if valid && at.y < oy - 10.0 {
                let _ = e.teleport_to(host, [at.x, oy + 15.0, at.z], None);
                continue;
            }
            if d <= ai::TRAP_RADIUS {
                live.trap_last.insert(u, at.arr());
            }
        }
        if creative || pl.is_spectator(&*host).unwrap_or(false) {
            continue;
        }
        if valid {
            let v = ai::pull(at, wpos, oy, g);
            if v.len() > 0.0 {
                let _ = e.push(host, v.arr());
            }
        }
        if denial && at.y > oy + 8.0 {
            if let Some(mut ab) = pl.abilities(&*host)
                && ab.flying
            {
                ab.flying = false;
                let _ = pl.set_abilities(host, ab);
            }
            if let Some(l) = host.living(e)
                && l.is_gliding(&*host).unwrap_or(false)
                && let Some(v) = e.delta_movement(&*host)
            {
                let _ = e.set_delta_movement(host, [v[0] * 0.75, if v[1] > 0.0 { v[1] * 0.75 } else { v[1] }, v[2] * 0.75]);
            }
            let ground = e.on_ground(&*host).unwrap_or(false);
            let t = live.air_ticks.entry(u).or_insert(0);
            *t = if ground { 0 } else { *t + 1 };
            let fall = ai::denial_fall(*t);
            if fall > 0.0 {
                let _ = e.push(host, [0.0, -fall, 0.0]);
            }
        } else {
            live.air_ticks.remove(&u);
        }
    }
    if live.t % 20 == 0 {
        wither_targets(host, level, live);
    }
}

// ---- Projectiles -------------------------------------------------------------------------------------------------

fn projectiles_step(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live) {
    if live.shots.is_empty() {
        return;
    }
    let warden = live.warden;
    let mut keep = Vec::new();
    let shots = std::mem::take(&mut live.shots);
    for mut s in shots {
        let before = s.p.pos;
        let in_water = super::vault::block_id(&*host, level, Pos::new(before.x.floor() as i32, before.y.floor() as i32, before.z.floor() as i32)).as_deref() == Some("minecraft:water");
        let fused = s.p.tick(in_water);
        let after = s.p.pos;
        let chunk_loaded = level.chunk_ref(&*host, [(after.x.floor() as i32).div_euclid(16), (after.z.floor() as i32).div_euclid(16)]).is_some();
        let mut burst_at = if fused { Some(after) } else { None };
        // A block in the way.
        if burst_at.is_none()
            && let Some(hit) = clip_hit(level, &*host, before.arr(), after.arr(), ClipBlock::Collider, ClipFluid::None)
            && !hit.miss
        {
            burst_at = Some(V3::of(hit.location));
        }
        // Any entity except the warden (its crystals included).
        if burst_at.is_none() {
            let bx = ai::Aabb { min: after.sub(V3::new(1.0, 0.0, 1.0)), max: after.add(V3::new(1.0, 2.0, 1.0)) };
            let mut hit = false;
            let _ = level.visit_entities_in(&*host, bx.min.arr(), bx.max.arr(), &mut |e| {
                let role = role_of(e.id()).map(|r| r.2);
                if matches!(role, Some(Role::Warden) | Some(Role::Projectile)) {
                    return ControlFlow::Continue(());
                }
                hit = true;
                ControlFlow::Break(())
            });
            if hit {
                burst_at = Some(after);
            }
        }
        if !chunk_loaded || live.warden.is_none() && burst_at.is_none() {
            if let Some(e) = s.entity {
                index_set(e.id(), None);
                let _ = e.discard(host);
            }
            continue;
        }
        if let Some(at) = burst_at {
            if let Some(e) = s.entity {
                index_set(e.id(), None);
                let _ = e.discard(host);
            }
            burst(host, level, o, live, at, warden, s.entity);
            continue;
        }
        if let Some(e) = s.entity {
            let _ = e.teleport_to(host, after.arr(), None);
            if live.t % 2 == 0
                && let Some(k) = keys()
            {
                particle(host, level, k.breath, after.add(V3::new(0.0, 0.5, 0.0)), [0.3, 0.3, 0.3], 0.0, 2);
            }
        }
        keep.push(s);
    }
    live.shots.extend(keep);
}

/// 09 "Burst": every living entity but creative/spectator players within 15 blocks takes floor(45 (f^2 + f) + 1)
/// warden projectile damage (exposure: 1 with a clear line, else 0), then a vanilla power-8 explosion at the block
/// corner breaking blocks only above O.y + 20; the impact burst shows.
fn burst(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, at: V3, warden: Option<EntityRef>, direct: Option<EntityRef>) {
    let r = 25.0;
    let bx = ai::Aabb { min: at.sub(V3::new(r, r, r)), max: at.add(V3::new(r, r, r)) };
    for e in living_in(host, level, bx) {
        let Some(p) = e.position(&*host).map(V3::of) else { continue };
        let d = p.dist(at);
        let clear = clip_hit(level, &*host, at.arr(), p.add(V3::new(0.0, 0.5, 0.0)).arr(), ClipBlock::Collider, ClipFluid::None).is_none();
        if let Some(dmg) = ai::burst_damage(d, if clear { 1.0 } else { 0.0 }) {
            let _ = e.hurt(host, DMG_PROJECTILE, dmg as f32, direct.or(warden), warden);
        }
    }
    let corner = [at.x.floor(), at.y.floor(), at.z.floor()];
    let breaks = corner[1] as i32 > o.y + 20;
    let _ = level.explode(host, warden, corner, 8.0, false, if breaks { ExplosionInteraction::Tnt } else { ExplosionInteraction::None },
                          ExplosionSettings::default());
    explosion_on_crystals(host, level, o, live, at, 8.0);
    super::warden_fx::send_burst(host, level, at);
}

/// The warden's explosions on its crystals (general entities the engine's explosions do not hurt): vanilla explosion
/// damage at full exposure, a warden hit (10 %, destabilising) and an explosion (no blast when it destroys one).
fn explosion_on_crystals(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, at: V3, power: f64) {
    let c = cfg();
    for i in 0..live.fight.crystals.len() {
        let cr = &live.fight.crystals[i];
        if !cr.alive {
            continue;
        }
        let d = V3::of(cr.entity_pos()).add(V3::new(0.0, 1.5, 0.0)).dist(at);
        let Some(dmg) = ai::explosion_damage(power, d) else { continue };
        let hit = CrystalHit { amount: dmg, from_warden: true, eclipse_tier: true, explosion: true };
        crystal_hit(host, level, o, live, i, hit, None, &c);
    }
}

fn crystal_hit(host: &mut dyn ServerHost, level: LevelRef, o: Pos, live: &mut Live, i: usize, hit: CrystalHit, blame: Option<PlayerRef>, c: &WardenConfig) {
    let Some(out) = live.fight.hurt_crystal(i, hit, c) else { return };
    let at = V3::of(live.fight.crystals[i].entity_pos()).add(V3::new(0.0, 2.0, 0.0));
    if let Some(f) = out.strike {
        sound(host, level, at, "sunnyevolution:shield_strike", 6.0, 0.5 + f as f32);
    }
    if out.newly_unstable {
        sound(host, level, at, "sunnyevolution:crystal_destabilize", 8.0, 0.5 + live.rng.f64() as f32 * 0.2);
    }
    if out.pulse {
        live.crystal_pulse[i] = live.crystal_pulse[i].wrapping_add(1);
    }
    match out.effect {
        CrystalHitEffect::Ignored => {}
        CrystalHitEffect::Shield { dealt, .. } => {
            if let Some(b) = live.brain.as_mut() {
                b.on_crystal_damaged(dealt);
            }
            live.dirty = true;
        }
        CrystalHitEffect::Destroyed { explosion, .. } => {
            live.dirty = true;
            if let Some(e) = live.crystals[i].take() {
                index_set(e.id(), None);
                let _ = e.discard(host);
            }
            if let Some(p) = explosion {
                let _ = level.explode(host, None, at.arr(), p as f32, false, ExplosionInteraction::Block, ExplosionSettings::default());
            }
            // The healer's loss: 20 explosion damage on the warden's head (09).
            if live.fight.crystal_destroyed(i)
                && let Some(mut b) = live.brain.take()
            {
                let r = live.fight.hurt_warden(WardenHit { amount: wr::HEALER_LOSS_DAMAGE, explosion: true, head: true, ..Default::default() }, &mut b);
                live.brain = Some(b);
                warden_hit_result(host, level, live, r, 0.0);
            }
            // The blamed player: the one who caused it, else the nearest attackable player within 64 blocks.
            let wpos = live.brain.as_ref().map(|b| b.body.pos);
            let mut who = blame;
            if who.is_none() {
                let mut best: Option<(f64, PlayerRef)> = None;
                for (pl, _) in &live.tracked {
                    if pl.is_creative(&*host).unwrap_or(false) || pl.is_spectator(&*host).unwrap_or(false) {
                        continue;
                    }
                    if let Some(ps) = pl.entity().position(&*host).map(V3::of)
                        && ps.dist(at) <= 64.0
                        && best.is_none_or(|(d, _)| ps.dist(at) < d)
                    {
                        best = Some((ps.dist(at), *pl));
                    }
                }
                who = best.map(|b| b.1);
            }
            let blame = who.and_then(|pl| {
                if pl.is_creative(&*host).unwrap_or(false) {
                    return None;
                }
                let u = pl.entity().uuid(host)?;
                let ps = pl.entity().position(&*host).map(V3::of)?;
                Some((u as u64, wpos.map_or(0.0, |w| ps.dist(w))))
            });
            if let Some(b) = live.brain.as_mut() {
                b.on_crystal_destroyed(blame);
            }
            let _ = o;
        }
    }
}

fn warden_hit_result(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live, r: WardenHitResult, shield_before: f64) {
    let Some(wpos) = live.brain.as_ref().map(|b| b.body.pos) else { return };
    if shield_before > 0.0 && !matches!(r, WardenHitResult::Ignored) {
        sound(host, level, wpos, "sunnyevolution:shield_strike", 20.0, 0.9 + live.rng.f64() as f32 * 0.2);
    }
    match r {
        WardenHitResult::Damaged { .. } => sound(host, level, wpos, "minecraft:entity.ender_dragon.hurt", 5.0, 0.8 + live.rng.f64() as f32 * 0.4),
        WardenHitResult::Dying => {
            if let Some(b) = live.brain.as_mut() {
                b.enter_dying();
            }
            live.dirty = true;
        }
        WardenHitResult::Killed => live.dirty = true,
        _ => {}
    }
}

// ---- Hits from players ------------------------------------------------------------------------------------------

/// Whether the main-hand item is an eclipse-tier modular tool or weapon (its hits count as eclipse damage, 07).
fn eclipse_weapon(host: &dyn Host, pl: PlayerRef) -> bool {
    main_hand(host, pl).is_some_and(|s| {
        let id = id_of(host, &s);
        ["sword", "staff", "axe", "pickaxe", "shovel", "hoe"].iter().any(|t| id == format!("sunnyevolution:eclipse_{t}"))
    })
}

/// `attack_entity` on a puppet: true cancels the vanilla attack (it has none on general entities anyway).
pub(crate) fn attack(host: &mut dyn ServerHost, entity: i32) -> bool {
    let Some((level, o, role)) = role_of(entity as u32) else { return false };
    let Some(p) = host.players().acting_player() else { return true };
    let Some(uuid) = p.entity().uuid(host) else { return true };
    let Some(pl) = host.player(uuid) else { return true };
    let Some(l) = host.living(pl.entity()) else { return true };
    let base = l.attribute_value(&*host, "minecraft:attack_damage").unwrap_or(1.0);
    let s = pl.attack_strength_scale(&*host, 0.5).unwrap_or(1.0) as f64;
    let amount = base * (0.2 + s * s * 0.8);
    let eclipse = eclipse_weapon(&*host, pl);
    let key = (level, o);
    let Some(mut live) = fights(|m| m.remove(&key)) else { return true };
    let c = cfg();
    match role {
        Role::Crystal(i) => {
            let hit = CrystalHit { amount, from_warden: false, eclipse_tier: eclipse, explosion: false };
            crystal_hit(host, level, o, &mut live, i, hit, Some(pl), &c);
        }
        Role::Warden => {
            let eye = pl.entity().eye_position(&*host).map(V3::of);
            let look = pl.entity().view_vector(&*host).map(V3::of);
            let stationary = live.brain.as_ref().is_some_and(|b| b.is_stationary());
            let part = match (live.brain.as_ref(), eye, look) {
                (Some(b), Some(e), Some(v)) => ai::part_hit(&b.body, stationary, e, v, 8.0),
                _ => None,
            };
            if let Some(part) = part {
                let hit = WardenHit { amount, player: true, head: part == ai::Part::Head, ..Default::default() };
                hurt_warden(host, level, &mut live, hit);
            }
        }
        Role::Projectile => {}
    }
    fights(|m| m.insert(key, live));
    true
}

fn hurt_warden(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live, hit: WardenHit) {
    let Some(mut b) = live.brain.take() else { return };
    let shield = live.fight.warden.as_ref().map_or(0.0, |w| w.shield);
    let r = live.fight.hurt_warden(hit, &mut b);
    live.brain = Some(b);
    warden_hit_result(host, level, live, r, shield);
}

/// An arrow (or other projectile) hitting a puppet: its damage ceil(speed x base damage), the part nearest the hit;
/// our energy arrows count with their tier. True: handled (the projectile is removed).
pub(crate) fn projectile_hit(host: &mut dyn ServerHost, e: &ProjectileImpactEvent<'_>) -> bool {
    let Some(victim) = e.entity else { return false };
    let Some((level, o, role)) = role_of(victim) else { return false };
    let Some(proj_ent) = host.entity(e.projectile) else { return true };
    if role_of(e.projectile).is_some() {
        return true; // our own projectile: handled by its flight
    }
    let v = proj_ent.delta_movement(&*host).unwrap_or([0.0; 3]);
    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let base = host.projectile(proj_ent).and_then(|p| p.base_damage(&*host)).unwrap_or(2.0);
    let amount = (speed * base).ceil();
    let eclipse = super::combat::arrow_tier(e.projectile).is_some_and(|t| t == crate::logic::Tier::Eclipse);
    let owner = if e.owner != 0 { host.entity(e.owner) } else { None };
    let player = owner.and_then(|o| o.uuid(host)).and_then(|u| host.player(u));
    let key = (level, o);
    let _ = proj_ent.discard(host);
    let Some(mut live) = fights(|m| m.remove(&key)) else { return true };
    let c = cfg();
    match role {
        Role::Crystal(i) => {
            let hit = CrystalHit { amount, from_warden: false, eclipse_tier: eclipse, explosion: false };
            crystal_hit(host, level, o, &mut live, i, hit, player, &c);
        }
        Role::Warden => {
            let stationary = live.brain.as_ref().is_some_and(|b| b.is_stationary());
            let part = live.brain.as_ref().map(|b| ai::part_near(&b.body, stationary, V3::of(e.at)));
            let hit = WardenHit { amount, player: player.is_some(), head: part == Some(ai::Part::Head), ..Default::default() };
            hurt_warden(host, level, &mut live, hit);
        }
        Role::Projectile => {}
    }
    fights(|m| m.insert(key, live));
    true
}

// ---- Damage types ------------------------------------------------------------------------------------------------

/// The warden's damage types and the implosion ignore armour, toughness, Resistance, Protection, shields and the hurt
/// cooldown (09 "Damage types"); applied here while sunrise#6120 keeps mod types out of vanilla's bypass tags.
pub(crate) fn strip(damage_type: &str, container: &mut DamageContainer) -> bool {
    if !matches!(damage_type, DMG_CONTACT | DMG_LASER | DMG_PROJECTILE | DMG_IMPLOSION) {
        return false;
    }
    for r in [Reduction::Armor, Reduction::Enchantments, Reduction::MobEffects, Reduction::Invulnerability] {
        container.add_reduction_modifier(r, |_, _| 0.0);
    }
    true
}

/// Our modular shield treats the warden's types as armour-bypassing (x 3 cost, 09).
pub(crate) fn bypasses_armour(damage_type: &str) -> bool {
    matches!(damage_type, DMG_CONTACT | DMG_LASER | DMG_PROJECTILE | DMG_IMPLOSION)
}
