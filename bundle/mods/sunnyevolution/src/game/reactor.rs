//! The stellar reactor in the world (08): the core, stabilizer and field injector blocks, the structure and its
//! binding, the per-tick running maths (`logic::reactor::Reactor::tick`), energy in through the injectors' back
//! faces and out through the stabilizers, comparator output per component, blocks burning inside the core sphere,
//! meltdown (component blasts, the small blast, the large explosion computed over ticks and detonated ring by ring,
//! the entity damage waves) and the screen's server half (buttons, fuel clicks, comparator modes; Q19, Q26).
//!
//! While a core is loaded its live state is kept here (`REACTORS`), and written to the block entity every tick so it
//! is saved; the field injectors' and stabilizers' energy handlers act on that live state. World changes that
//! remove or explode blocks are queued and done in the server tick, outside any block entity's tick.

use super::util::*;
use super::{red, tr, with_state};
use crate::logic::reactor::{
    self as rx, Action, BlastBlock, BlastCalc, BlastWorld, Click, ComparatorMode, Event, FuelClick, FuelItem, FuelSlot,
    Held, Part, Probe, Reactor, Requester, State, Structure, TickInput,
};
use crate::logic::{Dir, Pos, Rng};
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub(crate) const CORE: &str = "sunnyevolution:stellar_reactor_core";
pub(crate) const STABILIZER: &str = "sunnyevolution:reactor_stabilizer";
pub(crate) const INJECTOR: &str = "sunnyevolution:reactor_field_injector";
pub(crate) const MENU: &str = "sunnyevolution:stellar_reactor";
pub(crate) const FUSION_DAMAGE: &str = "sunnyevolution:fusion_explosion";

// Menu buttons.
pub(crate) const B_CHARGE: i32 = 0;
pub(crate) const B_ACTIVATE: i32 = 1;
pub(crate) const B_SHUTDOWN: i32 = 2;
pub(crate) const B_FAIL_SAFE: i32 = 3;
/// + the mode's index (0..7, screen order).
pub(crate) const B_MODE: i32 = 10;
/// + slot * 2 + (1 for a right click); slots 0..2 fuel (largest first), 3..5 eclipse matter.
pub(crate) const B_FUEL: i32 = 20;

// Menu data (block menus sync signed shorts: wide values use 4 slots of 16 bits, `put_i64`).
pub(crate) const D_STATE: usize = 0;
/// bit 0 fail-safe on, bit 1 Charge allowed, bit 2 Activate allowed, bit 3 the countdown is known.
pub(crate) const D_FLAGS: usize = 1;
/// Temperature x 10.
pub(crate) const D_TEMP: usize = 2;
pub(crate) const D_FIELD: usize = 6;
pub(crate) const D_MAX_FIELD: usize = 10;
pub(crate) const D_SAT: usize = 14;
pub(crate) const D_MAX_SAT: usize = 18;
/// Fuel and eclipse matter in thousandths of a unit.
pub(crate) const D_FUEL: usize = 22;
pub(crate) const D_CONV: usize = 26;
pub(crate) const D_GEN: usize = 30;
pub(crate) const D_INPUT: usize = 34;
/// Fuel use x 10^9 (the screen shows x 10^6 as nb/t with three decimals).
pub(crate) const D_FUEL_USE: usize = 38;
/// Ticks to detonation, -1 when unknown.
pub(crate) const D_COUNTDOWN: usize = 42;
pub(crate) const DATA: usize = 48;

/// Parts.
pub(crate) struct CorePart;
pub(crate) struct ComponentPart;
pub(crate) struct ReactorMenu;

pub(crate) struct Particles {
    pub flame: ParticleKey,
    pub large_smoke: ParticleKey,
    pub cloud: ParticleKey,
}

pub(crate) static PARTICLES: OnceLock<Particles> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = PARTICLES.set(Particles {
        flame: r.particle_key("minecraft:flame"),
        large_smoke: r.particle_key("minecraft:large_smoke"),
        cloud: r.particle_key("minecraft:cloud"),
    });
    let core = r.block_entity_type("stellar_reactor_core").blocks(&[CORE]).build();
    r.block_entity_part(&core, CorePart).expect("stellar_reactor_core block entity");
    let comp = r.block_entity_type("reactor_component").blocks(&[STABILIZER, INJECTOR]).build();
    r.block_entity_part(&comp, ComponentPart).expect("reactor_component block entity");
    r.block_entity_capability_before_game(&ENERGY, &comp, |_, at, _, _, offer| offer.offer(|| Box::new(ComponentEnergy(at))));
    let core_block = r.block_key(CORE);
    r.block_container(&core_block, ModContainer {
        slots: 0,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
    });
    r.menu_part(MENU, ReactorMenu);
    super::reactor_ui::register(r);
    super::reactor_fx::register_payload(r);
}

// ---- Live state -------------------------------------------------------------------------------------------------

/// A loaded core's state between ticks.
pub(crate) struct Live {
    pub r: Reactor,
    pub structure: Option<Structure>,
    blast: Option<BlastCalc>,
    /// Blocks inside the core sphere, burning, with their ticks left.
    burning: Vec<(Pos, u32)>,
    rng: Rng,
    /// Ticks since this core was loaded.
    t: u64,
    scanned: bool,
    /// The comparator value last sent per bound component.
    cmp: HashMap<Pos, i32>,
}

type Map = HashMap<(LevelRef, Pos), Live>;
static REACTORS: Mutex<Option<Map>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn reactors<T>(f: impl FnOnce(&mut Map) -> T) -> T {
    let mut g = lock(&REACTORS);
    f(g.get_or_insert_with(HashMap::new))
}

/// Components placed or removed since the last server tick: nearby cores check their structure at once.
static POKES: Mutex<Vec<Pos>> = Mutex::new(Vec::new());
/// Each player's last opening of a reactor screen: the component it was opened from (None = the core).
static ORIGINS: Mutex<Option<HashMap<u128, Option<Pos>>>> = Mutex::new(None);

fn set_origin(player: u128, comp: Option<Pos>) {
    lock(&ORIGINS).get_or_insert_with(HashMap::new).insert(player, comp);
}

fn origin(player: u128) -> Option<Pos> {
    lock(&ORIGINS).as_ref().and_then(|m| m.get(&player).copied()).flatten()
}

/// World changes queued by a core's tick, done in the server tick.
enum Pending {
    Explosion { level: LevelRef, at: [f64; 3], power: f32 },
    SmallBlast { level: LevelRef, core: Pos, power: f32, lava: u32, seed: u64 },
    Detonate { level: LevelRef, core: Pos, calc: Box<BlastCalc> },
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

/// A large blast being applied: rings cleared from the centre out, then the entity waves.
struct Detonation {
    level: LevelRef,
    origin: Pos,
    calc: Box<BlastCalc>,
    next_ring: usize,
    age: u32,
    waves: Vec<(u32, f64)>,
    cleared: bool,
}

static DETONATIONS: Mutex<Vec<Detonation>> = Mutex::new(Vec::new());

fn cfg() -> rx::ReactorConfig {
    super::config().reactor.clone()
}

// ---- Saved data ---------------------------------------------------------------------------------------------------

fn load_reactor(nbt: &Compound) -> Reactor {
    let mut r = Reactor::new();
    r.state = State::from_name(&get_s(nbt, "state")).unwrap_or(State::Invalid);
    r.temp = get_f(nbt, "temp", 20.0);
    r.fuel = get_f(nbt, "fuel", 0.0);
    r.converted = get_f(nbt, "conv", 0.0);
    r.field = get_f(nbt, "field", 0.0);
    r.max_field = get_f(nbt, "max_field", 0.0);
    r.saturation = get_l(nbt, "sat", 0);
    r.max_sat = get_l(nbt, "max_sat", 0);
    r.started = get_b(nbt, "started");
    r.fail_safe = get_b(nbt, "fail_safe");
    if nbt.contains_key(&j("melt")) {
        let m = get_c(nbt, "melt");
        let countdown = get_l(&m, "countdown", -1);
        r.meltdown = Some(rx::Meltdown {
            small: get_b(&m, "small"),
            radius: get_f(&m, "radius", 50.0),
            min_delay: get_l(&m, "min_delay", 0),
            countdown: (countdown >= 0).then_some(countdown),
            done: get_b(&m, "done"),
        });
    }
    r.shown_field = r.field;
    r
}

fn save_reactor(nbt: &mut Compound, r: &Reactor) {
    set_s(nbt, "state", r.state.name());
    set_f(nbt, "temp", r.temp);
    set_f(nbt, "fuel", r.fuel);
    set_f(nbt, "conv", r.converted);
    set_f(nbt, "field", r.field);
    set_f(nbt, "shown_field", r.shown_field);
    set_f(nbt, "max_field", r.max_field);
    set_l(nbt, "sat", r.saturation);
    set_l(nbt, "max_sat", r.max_sat);
    set_b(nbt, "started", r.started);
    set_b(nbt, "fail_safe", r.fail_safe);
    match &r.meltdown {
        Some(m) => {
            let mut c = Compound::new();
            set_b(&mut c, "small", m.small);
            set_f(&mut c, "radius", m.radius);
            set_l(&mut c, "min_delay", m.min_delay);
            set_l(&mut c, "countdown", m.countdown.unwrap_or(-1));
            set_b(&mut c, "done", m.done);
            set_c(nbt, "melt", c);
        }
        None => remove(nbt, "melt"),
    }
}

impl Live {
    fn load(nbt: &Compound, p: Pos) -> Live {
        let mut r = load_reactor(nbt);
        // A large blast's calculation is not saved: after a reload it starts again (the countdown waits for it).
        if let Some(m) = r.meltdown.as_mut()
            && !m.small
            && !m.done
        {
            m.countdown = None;
        }
        let seed = (p.x as i64).wrapping_mul(73_856_093) ^ (p.y as i64).wrapping_mul(19_349_663) ^ (p.z as i64).wrapping_mul(83_492_791);
        let burning = get_ints(nbt, "burning").chunks_exact(4).map(|c| (Pos::new(c[0], c[1], c[2]), c[3].max(0) as u32)).collect();
        Live {
            r,
            structure: None,
            blast: None,
            burning,
            rng: Rng(seed as u64 ^ 0x5EAC_7012),
            t: 0,
            scanned: false,
            cmp: HashMap::new(),
        }
    }
}

/// The components as an int array for the client: x, y, z, part (0 stabilizer, 1 injector), facing index.
fn comps_of(s: &Option<Structure>) -> Vec<i32> {
    let Some(s) = s else { return Vec::new() };
    let mut out = Vec::new();
    for (list, part) in [(&s.stabilizers, 0), (&s.injectors, 1)] {
        for &(p, f) in list {
            out.extend([p.x, p.y, p.z, part, f as i32]);
        }
    }
    out
}

pub(crate) fn comps_from(v: &[i32]) -> Vec<(Pos, Part, Dir)> {
    v.chunks_exact(5)
        .map(|c| (Pos::new(c[0], c[1], c[2]), if c[3] == 0 { Part::Stabilizer } else { Part::Injector }, Dir::ALL[c[4].clamp(0, 5) as usize]))
        .collect()
}

// ---- Structure ------------------------------------------------------------------------------------------------------

fn part_of(id: &str) -> Option<Part> {
    match id {
        STABILIZER => Some(Part::Stabilizer),
        INJECTOR => Some(Part::Injector),
        _ => None,
    }
}

fn probe(host: &dyn Host, level: LevelRef, p: Pos) -> Probe {
    let Some(state) = level.block_state(host, arr(p)) else { return Probe::Other };
    if let Some(id) = super::vault::block_id(host, level, p)
        && let Some(part) = part_of(&id)
    {
        let facing = level.block_property(host, arr(p), "facing").and_then(|f| Dir::from_name(&f)).unwrap_or(Dir::Up);
        return Probe::Component(part, facing);
    }
    if host.block_states().is_air(state).unwrap_or(false) { Probe::Air } else { Probe::Other }
}

/// Re-check the structure; bind new components to this core and release the ones it lost.
fn rescan(host: &mut dyn ServerHost, level: LevelRef, p: Pos, live: &mut Live, nbt: &mut Compound) {
    live.scanned = true;
    let found = rx::check_structure(p, &|q| probe(&*host, level, q));
    let before = comps_from(&get_ints(nbt, "comps"));
    let now_list: Vec<Pos> = found.iter().flat_map(|s| s.stabilizers.iter().chain(s.injectors.iter()).map(|&(q, _)| q)).collect();
    for (q, _, _) in &before {
        if !now_list.contains(q) {
            release(host, level, *q, p);
            live.cmp.remove(q);
        }
    }
    for &q in &now_list {
        if let Some(e) = host.block_entity(level, arr(q))
            && let Some(d) = e.data(&*host)
            && get_pos(&d, "core") != Some(p)
        {
            let mut c = Compound::new();
            set_pos(&mut c, "core", Some(p));
            let _ = e.merge_data(host, c);
            let _ = e.sync(host);
        }
    }
    if live.r.state != State::BeyondHope {
        live.r.set_structure_valid(found.is_some());
    }
    // In meltdown the structure is kept as it was (the blast points and beams need it), unless none is known.
    if live.r.state != State::BeyondHope || live.structure.is_none() {
        live.structure = found;
    }
    set_ints(nbt, "comps", &comps_of(&live.structure));
}

/// A component no longer belongs to core `core`: forget the binding and drop its comparator output.
fn release(host: &mut dyn ServerHost, level: LevelRef, q: Pos, core: Pos) {
    let Some(e) = host.block_entity(level, arr(q)) else { return };
    let Some(mut d) = e.data(&*host) else { return };
    if get_pos(&d, "core") == Some(core) {
        remove(&mut d, "core");
        let _ = e.replace_data(host, d);
        let _ = e.sync(host);
    }
    set_comparator(host, level, q, 0);
}

fn set_comparator(host: &mut dyn ServerHost, level: LevelRef, q: Pos, v: i32) {
    let old = with_state(|s| s.comparator.insert((level, q), v));
    if old != Some(v)
        && let Some(state) = level.block_state(&*host, arr(q))
    {
        let _ = level.update_neighbors(host, arr(q), state, NeighbourUpdate::Neighbours);
    }
}

fn take_pokes_near(p: Pos) -> bool {
    let mut g = lock(&POKES);
    let before = g.len();
    g.retain(|q| q.chebyshev(p) > rx::SCAN_MAX);
    g.len() != before
}

// ---- The core's tick --------------------------------------------------------------------------------------------------

/// How long a core may spend on its large blast calculation per tick.
const BLAST_BUDGET: Duration = Duration::from_millis(8);

fn core_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, f: &mut ModBlockEntityFields) {
    if f.data.len() < DATA {
        f.data.resize(DATA, 0);
    }
    let key = (level, p);
    let mut live = reactors(|m| m.remove(&key)).unwrap_or_else(|| Live::load(&f.nbt, p));
    live.t += 1;
    let cfg = cfg();
    let old_state = live.r.state;

    // Structure: on load, every 10 ticks and when a component nearby was placed or removed.
    if !live.scanned || take_pokes_near(p) || live.t % 10 == 0 {
        rescan(host, level, p, &mut live, &mut f.nbt);
    }

    // Meltdown with a large blast: its calculation runs in the background (restarted after a reload).
    if live.r.state == State::BeyondHope
        && let Some(m) = &live.r.meltdown
        && !m.small
        && !m.done
        && live.blast.is_none()
    {
        live.blast = Some(BlastCalc::new(p, m.radius, live.rng.next_u64()));
    }
    let computed = live.blast.as_ref().is_some_and(|b| b.done());
    let out = live.r.tick(&cfg, TickInput { blast_computed: computed }, &mut live.rng);

    // Energy out: each stabilizer pushes saturation into the block behind it (Running only).
    // The structure is lent out of `live` and put back, not copied each tick (perf budget).
    if live.r.state == State::Running
        && let Some(s) = live.structure.take()
    {
        for &(sp, facing) in &s.stabilizers {
            if live.r.saturation <= 0 {
                break;
            }
            let q = sp.offset(rx::stabilizer_output_side(facing));
            let Some(other) = level.capability(host, &ENERGY, arr(q), Some(direction(facing))) else { continue };
            let offer = live.r.saturation.min(i32::MAX as i64) as u32;
            let took = host.transaction(|host, tx| other.insert(host, tx, offer)).unwrap_or(0).min(offer);
            live.r.extract_energy(took as i64);
        }
        live.structure = Some(s);
    }

    let mut gone = false;
    for ev in out.events {
        match ev {
            Event::ComponentBlasts { power } => {
                if let Some(s) = &live.structure {
                    let mut q = lock(&PENDING);
                    for b in rx::component_blast_points(s) {
                        q.push(Pending::Explosion { level, at: centre(b), power });
                    }
                }
            }
            Event::ComputeBlast { radius } => live.blast = Some(BlastCalc::new(p, radius, live.rng.next_u64())),
            Event::SmallBlast { power, lava } => {
                let seed = live.rng.next_u64();
                lock(&PENDING).push(Pending::SmallBlast { level, core: p, power, lava, seed });
                gone = true;
            }
            Event::Detonate { .. } => {
                let calc = live.blast.take().unwrap_or_else(|| BlastCalc::new(p, 0.0, 1));
                lock(&PENDING).push(Pending::Detonate { level, core: p, calc: Box::new(calc) });
                gone = true;
            }
            Event::Cooled => {}
        }
    }

    // The large blast's calculation, a few milliseconds per tick.
    if let Some(b) = live.blast.as_mut()
        && !b.done()
    {
        let start = Instant::now();
        let world = LevelBlast::new(&*host, level);
        while start.elapsed() < BLAST_BUDGET {
            if b.step_columns(&world, 48) {
                break;
            }
        }
    }

    burn(host, level, p, &mut live);
    meltdown_effects(host, level, &mut live);

    // Comparator output of each bound component, in its own mode.
    if live.r.state != State::Invalid
        && let Some(s) = live.structure.take()
    {
        for (q, _) in s.stabilizers.iter().chain(s.injectors.iter()) {
            let mode = host.block_entity(level, arr(*q)).and_then(|e| e.data(&*host)).map(|d| get_i(&d, "mode", 0)).unwrap_or(0);
            let v = live.r.comparator(ComparatorMode::from_index(mode as i64).unwrap_or_default()) as i32;
            if live.cmp.get(q) != Some(&v) {
                live.cmp.insert(*q, v);
                set_comparator(host, level, *q, v);
            }
        }
        live.structure = Some(s);
    }

    // Saved data and the screen's numbers.
    save_reactor(&mut f.nbt, &live.r);
    let burning: Vec<i32> = live.burning.iter().flat_map(|(q, n)| [q.x, q.y, q.z, *n as i32]).collect();
    set_ints(&mut f.nbt, "burning", &burning);
    write_data(&mut f.data, &live);

    let t = level.game_time(&*host).unwrap_or(0);
    let changed = live.r.state != old_state;
    if !gone {
        reactors(|m| m.insert(key, live));
    }
    if changed || t % 4 == 0 {
        // The client draws from the update tag (`block_entity_update_tag`), so it needs the values now.
        lock(&RESYNC).push((level, p));
    }
}

/// Cores whose update tag should go to the clients after this tick (sent from the server tick, when the block
/// entity holds the values just written).
static RESYNC: Mutex<Vec<(LevelRef, Pos)>> = Mutex::new(Vec::new());

fn write_data(d: &mut [i32], live: &Live) {
    let r = &live.r;
    d[D_STATE] = r.state as i32;
    let charge_ok = matches!(r.state, State::Cold | State::Cooling) && r.total() >= rx::MIN_CHARGE_UNITS;
    d[D_FLAGS] = r.fail_safe as i32 | (charge_ok as i32) << 1 | (r.can_activate() as i32) << 2 | (r.countdown().is_some() as i32) << 3;
    put_i64(d, D_TEMP, (r.temp * 10.0).round() as i64);
    put_i64(d, D_FIELD, r.shown_field.max(0.0) as i64);
    put_i64(d, D_MAX_FIELD, r.max_field.max(0.0) as i64);
    put_i64(d, D_SAT, r.saturation);
    put_i64(d, D_MAX_SAT, r.max_sat);
    put_i64(d, D_FUEL, (r.fuel * 1000.0).round() as i64);
    put_i64(d, D_CONV, (r.converted * 1000.0).round() as i64);
    put_i64(d, D_GEN, r.rates.generation.floor() as i64);
    put_i64(d, D_INPUT, r.rates.field_input_rate.min(i32::MAX as f64).max(0.0) as i64);
    put_i64(d, D_FUEL_USE, (r.rates.fuel_use * 1e9).round() as i64);
    put_i64(d, D_COUNTDOWN, r.countdown().unwrap_or(-1));
}

/// 08 "Blocks inside the core": every 100 ticks in the burning states, every non-air block inside the sphere (not
/// the core itself) starts burning; it is removed 100 ticks later with break particles and no drops.
fn burn(host: &mut dyn ServerHost, level: LevelRef, p: Pos, live: &mut Live) {
    if live.r.state.burns_blocks() && live.t % rx::BURN_INTERVAL as u64 == 0 {
        let r = rx::burn_radius(live.r.diameter());
        let n = r.ceil() as i32 + 1;
        let c = centre(p);
        for dx in -n..=n {
            for dy in -n..=n {
                for dz in -n..=n {
                    let q = Pos::new(p.x + dx, p.y + dy, p.z + dz);
                    if q == p || live.burning.iter().any(|(b, _)| *b == q) {
                        continue;
                    }
                    let qc = centre(q);
                    let dist = ((qc[0] - c[0]).powi(2) + (qc[1] - c[1]).powi(2) + (qc[2] - c[2]).powi(2)).sqrt();
                    if !rx::burns(dist, r) {
                        continue;
                    }
                    let Some(state) = level.block_state(&*host, arr(q)) else { continue };
                    if host.block_states().is_air(state).unwrap_or(true) {
                        continue;
                    }
                    // Blocks nothing breaks (bedrock, our own components) are left alone.
                    if host.block_states().destroy_speed(state).is_some_and(|s| s < 0.0) {
                        continue;
                    }
                    live.burning.push((q, rx::BURN_TICKS));
                }
            }
        }
    }
    if live.burning.is_empty() {
        return;
    }
    let flame = PARTICLES.get().map(|k| k.flame);
    let air = air_state(&*host);
    let mut left = Vec::new();
    for (q, n) in std::mem::take(&mut live.burning) {
        let at = centre(q);
        if let Some(k) = flame
            && live.t % 4 == 0
        {
            let _ = level.send_particles(host, &ParticleOptions::simple(k), None, at, [0.3, 0.3, 0.3], 0.01, 5);
        }
        if n <= 1 {
            if let (Some(state), Some(air)) = (level.block_state(&*host, arr(q)), air)
                && !host.block_states().is_air(state).unwrap_or(true)
            {
                let _ = level.block_break_effect(host, arr(q), state);
                let _ = level.set_block(host, arr(q), air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
        } else {
            left.push((q, n - 1));
        }
    }
    if !left.is_empty() && live.t % 20 == 0 {
        let _ = level.play_sound(host, "minecraft:block.fire.extinguish", centre(p), SoundSource::Blocks, 0.6, 1.0 + live.rng.f64() as f32 * 0.4, None);
    }
    live.burning = left;
}

/// Meltdown: smoke or cloud particles at random points inside the components, 1 tick in 10 each (14-visuals).
fn meltdown_effects(host: &mut dyn ServerHost, level: LevelRef, live: &mut Live) {
    if live.r.state != State::BeyondHope {
        return;
    }
    let Some(k) = PARTICLES.get() else { return };
    // Lent out and put back, not copied (perf budget).
    let Some(s) = live.structure.take() else { return };
    for (q, _) in s.stabilizers.iter().chain(s.injectors.iter()) {
        if live.rng.range(0, 9) != 0 {
            continue;
        }
        let at = [q.x as f64 + live.rng.f64(), q.y as f64 + live.rng.f64(), q.z as f64 + live.rng.f64()];
        let kind = if live.rng.range(0, 1) == 0 { k.large_smoke } else { k.cloud };
        let _ = level.send_particles(host, &ParticleOptions::simple(kind), None, at, [0.0; 3], 0.02, 1);
    }
    live.structure = Some(s);
}

fn air_state(host: &dyn Host) -> Option<BlockState> {
    host.block_key("minecraft:air").and_then(|k| host.block_state_default(k))
}

// ---- The large explosion's view of the world ----------------------------------------------------------------------

/// Falling blocks (the blast marks surviving ones for an update).
fn falls(bs: &BlockStates<'_>, state: BlockState, id: &str) -> bool {
    // Java's `instanceof Fallable` (sunrise#6604, on main cffe922e60): sand, gravel, concrete powder, anvils, the
    // dragon egg, suspicious blocks, pointed dripstone, and mod blocks built on those templates. Scaffolding falls on
    // its own rules without being Fallable. The id list stays as the answer when the engine can't tell.
    let _ = (bs, state);
    match () {
        _ => matches!(id, "minecraft:sand" | "minecraft:red_sand" | "minecraft:gravel" | "minecraft:suspicious_sand"
            | "minecraft:suspicious_gravel" | "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"
            | "minecraft:dragon_egg" | "minecraft:pointed_dripstone" | "minecraft:scaffolding")
            || id.ends_with("_concrete_powder"),
    }
}

struct LevelBlast<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    min_y: i32,
    max_y: i32,
    cache: RefCell<HashMap<BlockState, BlastBlock>>,
}

impl<'a> LevelBlast<'a> {
    fn new(host: &'a dyn Host, level: LevelRef) -> Self {
        let (min_y, max_y) = level.dimension_shape(host).map_or((-64, 319), |s| (s.min_y, s.min_y + s.height - 1));
        LevelBlast { host, level, min_y, max_y, cache: RefCell::new(HashMap::new()) }
    }
}

impl BlastWorld for LevelBlast<'_> {
    fn block(&self, p: Pos) -> BlastBlock {
        // Unloaded places are not changed: the blast sees them as air and they are skipped at detonation (S27).
        let Some(state) = self.level.block_state(self.host, arr(p)) else { return BlastBlock::Air };
        if let Some(b) = self.cache.borrow().get(&state) {
            return *b;
        }
        let bs = self.host.block_states();
        let id = self.level.block(self.host, arr(p)).and_then(|b| b.id(self.host).map(str::to_owned)).unwrap_or_default();
        let b = if bs.is_air(state).unwrap_or(false) {
            BlastBlock::Air
        } else if id == "minecraft:water" || id == "minecraft:lava" {
            BlastBlock::Fluid
        } else {
            let q = bs.explosion_resistance(state).unwrap_or(0.0) as f64;
            // Blocks nothing can break (bedrock, barriers, end portal frames) never fall to the blast.
            let unbreakable = bs.destroy_speed(state).is_some_and(|s| s < 0.0);
            BlastBlock::Solid { resistance: if unbreakable { q.max(3_600_000.0) } else { q }, falling: falls(&bs, state, &id) }
        };
        self.cache.borrow_mut().insert(state, b);
        b
    }
    fn min_y(&self) -> i32 {
        self.min_y
    }
    fn max_y(&self) -> i32 {
        self.max_y
    }
}

// ---- Server tick: queued world changes, detonations -------------------------------------------------------------------

pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let resync = std::mem::take(&mut *lock(&RESYNC));
    for (level, p) in resync {
        if let Some(e) = host.block_entity(level, arr(p)) {
            let _ = e.sync(host);
        }
    }
    let pending = std::mem::take(&mut *lock(&PENDING));
    for job in pending {
        match job {
            Pending::Explosion { level, at, power } => {
                let _ = level.explode(host, None, at, power, false, ExplosionInteraction::Block, ExplosionSettings::default());
            }
            Pending::SmallBlast { level, core, power, lava, seed } => small_blast(host, level, core, power, lava, seed),
            Pending::Detonate { level, core, calc } => {
                remove_core(host, level, core);
                let waves = rx::entity_waves(calc.radius);
                super::reactor_fx::send_blast(host, level, core, calc.radius);
                lock(&DETONATIONS).push(Detonation { level, origin: core, calc, next_ring: 0, age: 0, waves, cleared: false });
            }
        }
    }
    detonations(host);
    // Forget players' origins for screens no longer open is not needed: the next opening overwrites them.
}

/// Remove a core block without its own drop handling (it is consumed by the blast).
fn remove_core(host: &mut dyn ServerHost, level: LevelRef, core: Pos) {
    with_state(|s| s.quiet.insert(core));
    if let Some(air) = air_state(&*host) {
        let _ = level.set_block(host, arr(core), air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    with_state(|s| s.quiet.remove(&core));
    reactors(|m| m.remove(&(level, core)));
}

/// 08 "Beyond hope", small blast: the core goes, a power-8 explosion at it, and 25..49 falling lava blocks thrown out.
fn small_blast(host: &mut dyn ServerHost, level: LevelRef, core: Pos, power: f32, lava: u32, seed: u64) {
    remove_core(host, level, core);
    let at = centre(core);
    let _ = level.explode(host, None, at, power, false, ExplosionInteraction::Block, ExplosionSettings::default());
    let Some(lava_state) = host.block_key("minecraft:lava").and_then(|k| host.block_state_default(k)) else { return };
    let mut rng = Rng(seed | 1);
    let mut falling = Falling::default();
    falling.drop_item = false;
    falling.hurts = true;
    for _ in 0..lava {
        let v = [rng.f64() * 1.6 - 0.8, 0.4 + rng.f64() * 0.8, rng.f64() * 1.6 - 0.8];
        let _ = level.spawn_falling_block(host, lava_state, at, v, falling);
    }
}

/// How long a tick may spend clearing a detonation's rings (08: "as many rings per tick as fit in 50 ms").
const CLEAR_BUDGET: Duration = Duration::from_millis(50);

fn detonations(host: &mut dyn ServerHost) {
    let mut list = std::mem::take(&mut *lock(&DETONATIONS));
    let Some(air) = air_state(&*host) else { return };
    for d in &mut list {
        d.age += 1;
        if !d.cleared {
            let start = Instant::now();
            while d.next_ring < d.calc.rings.len() && start.elapsed() < CLEAR_BUDGET {
                let ring = std::mem::take(&mut d.calc.rings[d.next_ring]);
                d.next_ring += 1;
                for q in ring {
                    if !d.level.is_loaded(&*host, arr(q)) {
                        continue;
                    }
                    let Some(state) = d.level.block_state(&*host, arr(q)) else { continue };
                    if host.block_states().is_air(state).unwrap_or(true) {
                        continue;
                    }
                    // No drops: block entities are removed with the block (their contents are lost); light and
                    // the clients follow the change; neighbours are told once at the end (marked blocks).
                    let has_be = host.block_states().has_block_entity(state).unwrap_or(false);
                    let flags = if has_be {
                        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SUPPRESS_DROPS
                    } else {
                        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE | BlockUpdateFlags::SUPPRESS_DROPS | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS
                    };
                    let _ = d.level.set_block(host, arr(q), air, flags);
                }
            }
            if d.next_ring >= d.calc.rings.len() {
                d.cleared = true;
                if let Some(lava) = host.block_key("minecraft:lava").and_then(|k| host.block_state_default(k)) {
                    for q in std::mem::take(&mut d.calc.lava) {
                        if d.level.is_loaded(&*host, arr(q)) {
                            let _ = d.level.set_block(host, arr(q), lava, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                        }
                    }
                }
                for q in std::mem::take(&mut d.calc.marked) {
                    if d.level.is_loaded(&*host, arr(q))
                        && let Some(state) = d.level.block_state(&*host, arr(q))
                    {
                        let _ = d.level.neighbor_changed(host, arr(q), state);
                        let _ = d.level.update_neighbors(host, arr(q), state, NeighbourUpdate::Neighbours);
                    }
                }
                super::reactor_fx::send_blast_finished(host, d.level, d.origin);
            }
        }
        // The explosion sound at tick 10 of the effect, volume 100, pitch 0.9 (14-visuals).
        if d.age == 10 {
            let _ = d.level.play_sound(host, "sunnyevolution:fusion_explosion", centre(d.origin), SoundSource::Blocks, 100.0, 0.9, None);
        }
        // The entity damage waves (08 "Entity damage").
        let due: Vec<f64> = d.waves.iter().filter(|(t, _)| *t == d.age).map(|(_, c)| *c).collect();
        for c in due {
            wave(host, d.level, d.origin, c);
        }
    }
    list.retain(|d| !d.cleared || d.waves.iter().any(|(t, _)| *t > d.age));
    let mut g = lock(&DETONATIONS);
    list.append(&mut g);
    *g = list;
}

fn wave(host: &mut dyn ServerHost, level: LevelRef, o: Pos, c: f64) {
    if c <= 0.0 {
        return;
    }
    let oc = centre(o);
    let b = 2.5 * c;
    let mut hit = Vec::new();
    let _ = level.visit_entities_in(&*host, [oc[0] - b, oc[1] - b, oc[2] - b], [oc[0] + b, oc[1] + b, oc[2] + b], &mut |e| {
        hit.push(e);
        std::ops::ControlFlow::Continue(())
    });
    for e in hit {
        let Some(at) = e.position(&*host) else { continue };
        let dmg = rx::wave_damage(c, (at[0] - oc[0], at[1] - oc[1], at[2] - oc[2]));
        if dmg > 0.0 {
            let _ = e.hurt(host, "sunnyevolution:fusion_explosion", dmg as f32, None, None);
        }
    }
}

/// The large explosion's damage ignores armour, protection, resistance, shields (ours included) and the damage
/// cooldown (08). Damage-type tags would say so, but sunrise#6120 keeps mod types out of vanilla tags: done here.
/// True when the hit is the reactor's (the caller then skips the chestpiece shield).
pub(crate) fn fusion_damage(damage_type: &str, container: &mut DamageContainer) -> bool {
    if damage_type != FUSION_DAMAGE {
        return false;
    }
    for r in [Reduction::Armor, Reduction::Enchantments, Reduction::MobEffects, Reduction::Invulnerability, Reduction::InnateResistance] {
        container.add_reduction_modifier(r, |_, _| 0.0);
    }
    true
}

// ---- Energy -----------------------------------------------------------------------------------------------------------

/// A component's ENERGY: an injector takes energy for the field on its back face only; a stabilizer gives
/// saturation (to its own push and to anyone pulling), only while its core runs.
pub(crate) struct ComponentEnergy(pub BlockSide);

impl ComponentEnergy {
    /// (core key, part, facing) when this component is bound to a loaded core that lists it.
    fn bound(&self, host: &dyn Host) -> Option<((LevelRef, Pos), Part, Dir)> {
        let p = pos(self.0.pos);
        let level = self.0.level;
        let id = super::vault::block_id(host, level, p)?;
        let part = part_of(&id)?;
        let facing = level.block_property(host, self.0.pos, "facing").and_then(|f| Dir::from_name(&f))?;
        let core = get_pos(&host.block_entity(level, self.0.pos)?.data(host)?, "core")?;
        let key = (level, core);
        let listed = reactors(|m| {
            m.get(&key).and_then(|l| l.structure.as_ref()).is_some_and(|s| {
                let list = if part == Part::Stabilizer { &s.stabilizers } else { &s.injectors };
                list.iter().any(|&(q, _)| q == p)
            })
        });
        listed.then_some((key, part, facing))
    }
}

impl EnergyHandler for ComponentEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some((key, part, _)) = self.bound(&*host) else { return 0 };
        reactors(|m| {
            m.get(&key).map_or(0, |l| match part {
                Part::Stabilizer => crate::logic::energy::report_edge(l.r.saturation) as u32,
                Part::Injector => crate::logic::energy::report_edge(l.r.field as i64) as u32,
            })
        })
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        let Some((key, part, _)) = self.bound(&*host) else { return 0 };
        reactors(|m| {
            m.get(&key).map_or(0, |l| match part {
                Part::Stabilizer => crate::logic::energy::report_edge(l.r.max_sat) as u32,
                Part::Injector => crate::logic::energy::report_edge(l.r.max_field as i64) as u32,
            })
        })
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((key, part, facing)) = self.bound(&*host) else { return Ok(0) };
        if part != Part::Injector {
            return Ok(0);
        }
        // T-RX-20: only through the back face (the face away from the core).
        let Some(side) = self.0.side.map(dir_of) else { return Ok(0) };
        if !rx::injector_accepts_side(facing, side) {
            return Ok(0);
        }
        Ok(reactors(|m| m.get_mut(&key).map_or(0, |l| l.r.accept_energy(amount as i64))).clamp(0, amount as i64) as u32)
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((key, part, _)) = self.bound(&*host) else { return Ok(0) };
        if part != Part::Stabilizer {
            return Ok(0);
        }
        Ok(reactors(|m| m.get_mut(&key).map_or(0, |l| l.r.extract_energy(amount as i64))).clamp(0, amount as i64) as u32)
    }
}

// ---- Blocks -----------------------------------------------------------------------------------------------------------

/// Open the core's screen for `player`, remembering where it was opened from (the comparator panel needs a
/// component).
fn open_screen(host: &mut dyn ServerHost, player: u128, level: LevelRef, core: Pos, from: Option<Pos>) -> Option<InteractionResult> {
    let pl = host.player(player)?;
    let e = host.block_entity(level, arr(core))?;
    set_origin(player, from);
    matches!(pl.open_menu(host, e), Ok(true)).then_some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockPart for CorePart {
    /// The screen opens without placing the held block (session rule: answered on both sides).
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let host = match side {
            HostSide::Server(h) => h,
            HostSide::Client(_) => return Some(InteractionResult::Success),
        };
        let level = host.player(event.click.player)?.level(&*host)?;
        open_screen(host, event.click.player, level, pos(event.click.pos), None).or(Some(InteractionResult::SuccessServer))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let host = match side {
            HostSide::Server(h) => h,
            HostSide::Client(_) => return Some(InteractionResult::Success),
        };
        let level = host.player(event.click.player)?.level(&*host)?;
        open_screen(host, event.click.player, level, pos(event.click.pos), None).or(Some(InteractionResult::SuccessServer))
    }
}

/// Fuel and eclipse matter left in a broken core come out as items (S28: floor amounts; the fractions are lost).
fn fuel_drops(nbt: &Compound) -> Vec<(FuelItem, u32)> {
    let mut out = Vec::new();
    for (converted, units) in [(false, get_f(nbt, "fuel", 0.0)), (true, get_f(nbt, "conv", 0.0))] {
        for (size, n) in rx::floor_amounts(units).into_iter().enumerate() {
            if n > 0 {
                out.push((FuelItem::of(converted, size), n));
            }
        }
    }
    out
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CorePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        set_s(&mut c, "state", State::Invalid.name());
        set_f(&mut c, "temp", 20.0);
        Some(c)
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, |host, p, fields| {
            let Some(level) = host.level(host.dimension()) else { return };
            core_tick(host, level, p, fields);
        });
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in ["state", "temp", "fuel", "conv", "shown_field", "max_field", "sat", "max_sat", "comps"] {
            if let Some(v) = event.entity.nbt().get(&j(key)) {
                tag.insert(j(key), v.clone());
            }
        }
        Some(tag)
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let p = pos([event.pos.x, event.pos.y, event.pos.z]);
        // Released components and the live state are forgotten on the next tick of anything that looks.
        lock(&POKES).push(p);
        reactors(|m| m.retain(|(_, q), _| *q != p));
        if with_state(|s| s.quiet.contains(&p)) {
            return;
        }
        for (item, n) in fuel_drops(event.entity.nbt()) {
            if let Some(k) = cached_item_key(&format!("sunnyevolution:{}", item.id()))
                && let Some(stack) = ItemStack::new(k, n)
            {
                let _ = event.effects.drop_slot(Some(stack));
            }
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::reactor_fx::render_core(host, event);
    }

    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        // 14-visuals: a cube from -14 to +15 around the block, so the beams draw while the core is off-screen.
        // Bounds are in blocks from the block's lower north-west corner (relative), not world coordinates: absolute
        // ones put the box far away and the engine culled the render every frame.
        *event.bounds = [-14.0, -14.0, -14.0, 15.0, 15.0, 15.0];
    }
}

/// The facing a component is placed with: toward a core 4..7 blocks away along an axis, else the way the player
/// looks (S26).
fn placement_facing(level: &dyn LevelHost, at: [i32; 3], source: &PlacementSource) -> Dir {
    let p = pos(at);
    for d in Dir::ALL {
        for dist in rx::SCAN_MIN..=rx::SCAN_MAX {
            let q = p + d.offset() * dist;
            if level.block_state(arr(q)).and_then(|s| level.state_block(s)) == Some(CORE) {
                return d;
            }
        }
    }
    match source {
        PlacementSource::Player { yaw, pitch, .. } => {
            let (y, pi) = ((*yaw as f64).to_radians(), (*pitch as f64).to_radians());
            let v = [-y.sin() * pi.cos(), -pi.sin(), y.cos() * pi.cos()];
            let ax = (0..3).max_by(|&a, &b| v[a].abs().total_cmp(&v[b].abs())).unwrap_or(1);
            match (ax, v[ax] >= 0.0) {
                (0, true) => Dir::East,
                (0, false) => Dir::West,
                (1, true) => Dir::Up,
                (1, false) => Dir::Down,
                (_, true) => Dir::South,
                (_, false) => Dir::North,
            }
        }
        PlacementSource::Directional { direction: d } => dir_of(*d),
        _ => Dir::Up,
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ComponentPart {
    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let at = [event.context.pos.x, event.context.pos.y, event.context.pos.z];
        let facing = placement_facing(level, at, &event.context.source);
        level.state_with_property(event.state, "facing", facing.name()).map(Some)
    }

    /// A bound component opens its core's screen (session rule: the client answers the same as the server, from the
    /// binding it was sent). An unbound one says so on the server, and lets a held block be placed.
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        component_use(side, event.click)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        component_use(side, event.click)
    }

    fn set_placed_by(&self, _host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        lock(&POKES).push(pos(event.pos));
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let key = [event.pos.x, event.pos.y, event.pos.z];
        event.output = with_state(|s| s.comparator.iter().find(|((_, p), _)| arr(*p) == key).map(|(_, v)| *v)).unwrap_or(0);
    }
}

fn component_use(side: HostSide<'_>, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let p = pos(click.pos);
    match side {
        HostSide::Client(h) => {
            let level = h.level(h.dimension())?;
            let bound = h.block_entity(level, click.pos).and_then(|e| e.data(&*h)).is_some_and(|d| get_pos(&d, "core").is_some());
            bound.then_some(InteractionResult::Success)
        }
        HostSide::Server(host) => {
            let level = host.player(click.player)?.level(&*host)?;
            let core = host.block_entity(level, click.pos).and_then(|e| e.data(&*host)).and_then(|d| get_pos(&d, "core"));
            let Some(core) = core else {
                if click.stack.is_none() {
                    let pl = host.player(click.player)?;
                    let _ = pl.tell(host, red(tr("msg.sunnyevolution.reactor.unbound")));
                    return Some(InteractionResult::SuccessServer);
                }
                return None;
            };
            open_screen(host, click.player, level, core, Some(p)).or(Some(InteractionResult::SuccessServer))
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ComponentPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in ["core", "mode"] {
            if let Some(v) = event.entity.nbt().get(&j(key)) {
                tag.insert(j(key), v.clone());
            }
        }
        Some(tag)
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        lock(&POKES).push(pos([event.pos.x, event.pos.y, event.pos.z]));
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::reactor_fx::render_component(host, event);
    }
}

// ---- The screen's server half ---------------------------------------------------------------------------------------

/// `Hooks::menu_extra_data`: the client learns where its screen was opened from (a component, for the comparator
/// panel; T-RX-24).
pub(crate) fn extra_data(player: u128, menu: &str) -> Option<Vec<u8>> {
    if menu != MENU {
        return None;
    }
    let mut out = Vec::with_capacity(13);
    match origin(player) {
        Some(q) => {
            out.push(1);
            for v in [q.x, q.y, q.z] {
                out.extend(v.to_le_bytes());
            }
        }
        None => out.push(0),
    }
    Some(out)
}

fn requester(host: &dyn Host, player: u128, level: LevelRef, core: Pos) -> Requester {
    let Some(pl) = host.player(player) else { return Requester { distance: f64::INFINITY, screen_open: false, alive: false } };
    let same = pl.level(host) == Some(level);
    let at = pl.entity().position(host).unwrap_or([f64::INFINITY; 3]);
    let c = centre(core);
    let distance = if same { ((at[0] - c[0]).powi(2) + (at[1] - c[1]).powi(2) + (at[2] - c[2]).powi(2)).sqrt() } else { f64::INFINITY };
    // menu_button only reaches the part for the player's open menu of this block: the screen is open.
    Requester { distance, screen_open: true, alive: pl.entity().is_alive(host).unwrap_or(false) }
}

fn held(host: &dyn Host, carried: &Option<ItemStack>) -> Held {
    let Some(s) = carried else { return Held::Empty };
    let id = id_of(host, s);
    match FuelItem::ALL.into_iter().find(|f| id == format!("sunnyevolution:{}", f.id())) {
        Some(f) => Held::Fuel(f, s.count()),
        None => Held::Other,
    }
}

#[mod_api::sunrise_part]
impl MenuPart for ReactorMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        let ok = matches!(event.id, B_CHARGE..=B_FAIL_SAFE) || (B_MODE..B_MODE + 8).contains(&event.id) || (B_FUEL..B_FUEL + 12).contains(&event.id);
        if ok { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let Some(core) = event.context.pos.map(pos) else { return };
        let player = event.context.player;
        let id = event.context.id;
        let host = event.subject.host();
        let Some(level) = host.player(player).and_then(|pl| pl.level(&*host)) else { return };
        let who = requester(&*host, player, level, core);
        let key = (level, core);
        if (B_CHARGE..=B_FAIL_SAFE).contains(&id) {
            let action = [Action::Charge, Action::Activate, Action::Shutdown, Action::ToggleFailSafe][id as usize];
            reactors(|m| m.get_mut(&key).map(|l| l.r.request(&who, action)));
        } else if (B_MODE..B_MODE + 8).contains(&id) {
            // The component the screen was opened from must still be bound to this core (Q26).
            let Some(comp) = origin(player) else { return };
            let bound = reactors(|m| {
                m.get(&key).and_then(|l| l.structure.as_ref()).is_some_and(|s| s.stabilizers.iter().chain(s.injectors.iter()).any(|&(q, _)| q == comp))
            });
            if let Some(mode) = rx::accept_mode_change(&who, (id - B_MODE) as i64, bound)
                && let Some(e) = host.block_entity(level, arr(comp))
            {
                let mut c = Compound::new();
                set_i(&mut c, "mode", mode.index() as i32);
                let _ = e.merge_data(host, c);
                let _ = e.sync(host);
            }
        } else if (B_FUEL..B_FUEL + 12).contains(&id) {
            let k = (id - B_FUEL) as usize;
            let slot = FuelSlot { converted: k / 2 >= 3, size: (k / 2) % 3 };
            let click = if k % 2 == 1 { Click::Right } else { Click::Left };
            let hand = held(&*host, &*event.carried);
            let res = reactors(|m| m.get_mut(&key).map_or(FuelClick::Nothing, |l| l.r.request_fuel_click(&who, slot, click, hand)));
            match res {
                FuelClick::Inserted(_, n) => {
                    if let Some(s) = event.carried.take() {
                        *event.carried = if s.count() > n { with_count(&s, s.count() - n) } else { None };
                    }
                }
                FuelClick::Taken(item, n) => {
                    *event.carried = stack_of(&*host, &format!("sunnyevolution:{}", item.id()), n);
                }
                FuelClick::Nothing => {}
            }
        }
    }

    /// Q26: the screen stays open up to 16 blocks from the core (the components are 4..7 blocks out).
    fn menu_still_valid(&self, _context: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        let Some(p) = event.pos else { return };
        let c = centre(pos(p));
        let e = event.eye;
        let d2 = (e[0] - c[0]).powi(2) + (e[1] - c[1]).powi(2) + (e[2] - c[2]).powi(2);
        event.valid = d2 <= rx::ACCESS_DISTANCE * rx::ACCESS_DISTANCE;
    }
}

/// While a core melts down it cannot be mined (S28): its countdown and blast cannot be stopped by breaking it.
pub(crate) fn unbreakable_now(host: &dyn Host, p: [i32; 3]) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    if super::vault::block_id(host, level, pos(p)).as_deref() != Some(CORE) {
        return false;
    }
    host.block_entity(level, p).and_then(|e| e.data(host)).is_some_and(|d| get_s(&d, "state") == State::BeyondHope.name())
}
