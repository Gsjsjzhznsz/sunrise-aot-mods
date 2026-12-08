//! Real client particles: the vault stabilizer streams (14-visuals "Stabilizer particles"), the wireless node to
//! machine travelling sprites (14-visuals "Energy node beams", last bullet) and the pylon transfer particles and link
//! beam (14-visuals "Vault pylon"; the link beam uses a second type, `orb_fx`, with the white orb sprite).
//!
//! One registered particle type, `sunnyevolution:energy_fx`, whose sprite set is `textures/particle/energy_0..4`
//! (`assets/sunnyevolution/particles/energy_fx.json`, generated from `tools/static/particles/energy_fx.json`). It is
//! client-only: nothing sends it, so its codecs refuse. Each particle carries a `Fx` (where it flies, how fast, the
//! circling aim point) and moves itself every tick; the client tick (`client_tick`) spawns them from what the block
//! entity renders noted (`vault_fx::fx_sources`), so only vaults and nodes in view make particles.
//!
//! The Particles option (all / decreased / minimal) is applied by the engine on `add_particle`, so it needs no check
//! here.

use super::util::*;
use super::vault_fx::{self as fx, V, add, basis, deg, len, norm, scale, sub};
use crate::logic::Dir;
use mod_api::*;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// What one particle does. Plain numbers so it is `PartialEq + Send + Sync`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fx {
    /// The point it flies toward (the vault centre, the stabilizer centre or a machine face).
    pub target: V,
    /// Normal of the plane in which the aim point circles the target.
    pub normal: V,
    /// Radius of that circle (0: aim straight at the target).
    pub aim_radius: f64,
    /// Where on the circle the aim point is at age 0, in degrees; it advances 1 degree per tick.
    pub aim_phase: f64,
    /// Blocks per tick.
    pub speed: f64,
    /// Removed when this close to the aim point.
    pub arrive: f64,
    /// Billboard half width in blocks.
    pub size: f32,
    /// Tint 0xAARRGGBB.
    pub colour: u32,
    pub life: i32,
    /// A random sprite frame every tick.
    pub flicker: bool,
    /// Fixed full-bright light (else the world's light at the particle).
    pub full_bright: bool,
}

static TYPE: OnceLock<ParticleType<Fx>> = OnceLock::new();
/// The same particle with the white orb sprite (`particles/orb_fx.json`): the pylon link beam.
static ORB: OnceLock<ParticleType<Fx>> = OnceLock::new();

fn client_only(r: &mut dyn Registrar, name: &str) -> ParticleType<Fx> {
    r.register_particle_type::<Fx>(
        name,
        false,
        ParticleMapCodec::new(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
        ParticleStreamCodec::mapped::<()>(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
    )
}

/// Call from `game::register`: `particle_fx::register(r);`
pub(crate) fn register(r: &mut dyn Registrar) {
    // A bare name takes the mod's namespace: `sunnyevolution:energy_fx`.
    let _ = TYPE.set(client_only(r, "energy_fx"));
    let _ = ORB.set(client_only(r, "orb_fx"));
}

/// Call from `Hooks::register_particle_providers`.
pub(crate) fn register_providers(event: &mut RegisterParticleProvidersEvent<'_>) {
    for ty in [TYPE.get(), ORB.get()].into_iter().flatten() {
        event.providers.register_sprite_set(*ty, |sprites| Provider { frames: sprites.frame_count() });
    }
}

struct Provider {
    frames: usize,
}

impl ParticleProvider<Fx> for Provider {
    fn create_particle(&self, spawn: &mut ParticleSpawn<'_, Fx>, p: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        let o = *spawn.options;
        p.set_lifetime(o.life);
        p.set_has_physics(false);
        p.set_gravity(0.0);
        p.set_friction(1.0);
        p.set_size(o.size);
        let c = o.colour;
        p.set_rgba([(c >> 16 & 0xFF) as f32 / 255.0, (c >> 8 & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0, (c >> 24) as f32 / 255.0]);
        let seed = (spawn.random.next_int() as u32 as u64) << 32 | 0x9E37_79B9;
        let mut me = Particle { o, frames: self.frames.max(1), rng: seed };
        if self.frames > 1 {
            let f = me.next() as usize % self.frames;
            p.set_sprite_index(f);
        }
        Some(Box::new(me))
    }
}

struct Particle {
    o: Fx,
    frames: usize,
    rng: u64,
}

impl Particle {
    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33
    }
}

impl CustomParticle for Particle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _level: &dyn ParticleLevelView) {
        if !p.advance_age() {
            return;
        }
        let o = self.o;
        let pos = p.position();
        let mut aim = o.target;
        if o.aim_radius > 0.0 {
            let (a, b) = basis(norm(o.normal));
            let ph = deg(o.aim_phase + p.age() as f64);
            aim = add(aim, add(scale(a, o.aim_radius * ph.cos()), scale(b, o.aim_radius * ph.sin())));
        }
        let d = sub(aim, pos);
        let dist = len(d);
        if dist < o.arrive {
            p.remove();
            return;
        }
        let step = o.speed.min(dist);
        p.set_position(add(pos, scale(d, step / dist)));
        if o.flicker && self.frames > 1 {
            let f = self.next() as usize % self.frames;
            p.set_sprite_index(f);
        }
    }

    /// A camera-facing quad at the interpolated position, translucent; full-bright when asked.
    fn extract(&self, p: &dyn ParticleView, v: &ParticleExtractView, out: &mut dyn QuadParticleRenderState) {
        let (a, b) = (p.previous_position(), p.position());
        let t = v.partial_tick as f64;
        let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
        let rgba = p.rgba();
        let mut q = ParticleQuad::default();
        q.layer = ParticleBlend::Translucent;
        q.center = [(at[0] - v.camera[0]) as f32, (at[1] - v.camera[1]) as f32, (at[2] - v.camera[2]) as f32];
        q.rotation = v.rotation;
        q.half_size = p.size();
        q.frame = p.sprite_index() as u32;
        q.color = ch(rgba[3]) << 24 | ch(rgba[0]) << 16 | ch(rgba[1]) << 8 | ch(rgba[2]);
        q.light_coords = if self.o.full_bright { 0x00F0_00F0 } else { v.light_coords };
        out.add(q);
    }
}

// ---- Spawning ----------------------------------------------------------------------------------------------------

static TICKS: AtomicU64 = AtomicU64::new(0);
static RNG: Mutex<u64> = Mutex::new(0x1234_5678_9ABC_DEF1);

fn rnd() -> f64 {
    let mut s = RNG.lock().unwrap_or_else(|e| e.into_inner());
    // splitmix64
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// `Hooks::client_tick_post`: note whether the node linker is held, then spawn this tick's particles.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    // A key compare on the held item, not a stack copy and id text per tick (perf budget).
    static LINKER: OnceLock<ItemKey> = OnceLock::new();
    let player = host.local_player();
    let held = player.and_then(|p| main_hand_item(&*host, p));
    let wrench = held.is_some() && held == item_key_in(&LINKER, &*host, "sunnyevolution:node_linker");
    fx::set_wrench(wrench);
    if host.is_paused() {
        return;
    }
    let Some(ty) = TYPE.get().copied() else { return };
    let tick = TICKS.fetch_add(1, Ordering::Relaxed) as f64;
    let (stabs, wireless, pylons) = fx::fx_sources();
    if stabs.is_empty() && wireless.is_empty() && pylons.is_empty() {
        return;
    }
    let level = host.level(host.dimension());
    let prop = |h: &dyn ClientHost, at: [i32; 3], key: &str| level.and_then(|l| l.block_property(h, at, key).map(|s| s.to_string()));

    let mut spawns: Vec<(Fx, V)> = Vec::new();
    for s in &stabs {
        let sc = [s.stab[0] as f64 + 0.5, s.stab[1] as f64 + 0.5, s.stab[2] as f64 + 0.5];
        // The stabilizer block state says whether it is a large one; without a level fall back to the vault tier.
        let large = match prop(&*host, s.stab, "large") {
            Some(v) => v == "true",
            None => s.tier >= 5,
        };
        if large {
            for _ in 0..2 {
                spawns.push(large_particle(sc, s.vault, tick));
            }
        } else {
            spawns.push(small_particle(sc, s.vault, tick));
        }
    }
    for n in &wireless {
        spawns.extend(machine_particles(&*host, n, &prop));
    }
    for py in &pylons {
        spawns.extend(transfer_particles(py));
    }
    for (f, at) in spawns {
        let _ = host.add_particle(&ty.options(f), at, [0.0; 3]);
    }
    if let Some(orb) = ORB.get().copied() {
        for py in pylons.iter().filter(|p| p.burst) {
            for (f, at) in link_beam(py) {
                let _ = host.add_particle(&orb.options(f), at, [0.0; 3]);
            }
        }
    }
}

/// A random point in a cube of side `side` centred on `c`.
fn in_cube(c: V, side: f64) -> V {
    [c[0] + (rnd() - 0.5) * side, c[1] + (rnd() - 0.5) * side, c[2] + (rnd() - 0.5) * side]
}

/// Pylon transfer particles: the energy sprites at twice the stabilizer size, tinted the pylon colour, normal
/// lighting, 0.5 block per tick straight to the target, gone within 0.5 of it. Input: sphere to a point in a cube of
/// side tier / 2 around the vault centre; output: from a point in a cube of side tier to the sphere.
fn transfer_particles(py: &fx::PylonSource) -> Vec<(Fx, V)> {
    let n = crate::logic::pylon::transfer_particles(py.rate, rnd());
    let mut out = Vec::new();
    for _ in 0..n {
        let (from, to) = if py.input {
            (py.sphere, in_cube(py.vault, py.tier as f64 / 2.0))
        } else {
            (in_cube(py.vault, py.tier as f64), py.sphere)
        };
        let ticks = (len(sub(to, from)) / 0.5).ceil() as i32 + 4;
        let f = Fx {
            target: to,
            normal: [0.0, 1.0, 0.0],
            aim_radius: 0.0,
            aim_phase: 0.0,
            speed: 0.5,
            arrive: 0.5,
            size: BASE_SIZE * 2.0,
            colour: 0xFF00_0000 | py.colour,
            life: ticks,
            flicker: true,
            full_bright: false,
        };
        out.push((f, from));
    }
    out
}

/// The link beam on right-click: 100 white orbs spaced along the line from the sphere to the vault centre, each
/// jittered up to 0.1 block and drifting up to 0.01 block per tick, violet (150, 0, 255), 40 to 59 ticks, full-bright.
fn link_beam(py: &fx::PylonSource) -> Vec<(Fx, V)> {
    let d = sub(py.vault, py.sphere);
    let mut out = Vec::new();
    for i in 0..100 {
        let k = i as f64 / 99.0;
        let jitter = [(rnd() - 0.5) * 0.2, (rnd() - 0.5) * 0.2, (rnd() - 0.5) * 0.2];
        let at = add(add(py.sphere, scale(d, k)), jitter);
        let drift = [(rnd() - 0.5) * 0.02, (rnd() - 0.5) * 0.02, (rnd() - 0.5) * 0.02];
        let life = 40 + (rnd() * 20.0) as i32;
        let speed = len(drift);
        let f = Fx {
            // Drift: aim far along the drift direction at its speed; never arrives.
            target: add(at, scale(drift, 1000.0)),
            normal: [0.0, 1.0, 0.0],
            aim_radius: 0.0,
            aim_phase: 0.0,
            speed,
            arrive: 0.0,
            size: 0.05,
            colour: 0xFF96_00FF,
            life,
            flicker: false,
            full_bright: true,
        };
        out.push((f, at));
    }
    out
}

/// A vault stabilizer particle's base size (half width): not in the spec, so a small spark.
const BASE_SIZE: f32 = 0.1;

/// Small stabilizer: starts on a circle of radius 0.25 around the stabilizer in the plane facing the vault, at a
/// random angle that also turns 1 degree per tick; flies 0.5 block per tick at a point circling the vault centre on
/// radius 0.2 (1 degree per tick), so the streams spiral a little. Gone after 40 ticks or within 0.1 of the aim.
fn small_particle(stab: V, vault: V, tick: f64) -> (Fx, V) {
    let n = norm(sub(vault, stab));
    let (a, b) = basis(n);
    let ang = rnd() * 2.0 * PI + deg(tick);
    let at = add(stab, add(scale(a, 0.25 * ang.cos()), scale(b, 0.25 * ang.sin())));
    let f = Fx {
        target: vault,
        normal: n,
        aim_radius: 0.2,
        aim_phase: tick,
        speed: 0.5,
        arrive: 0.1,
        size: BASE_SIZE,
        colour: 0xFFFF_FFFF,
        life: 40,
        flicker: true,
        full_bright: true,
    };
    (f, at)
}

/// Large stabilizer, even odds each: outgoing (circle radius 1.1, 0.38 in front of or behind the ring, 0.5 per tick
/// at a point circling the vault centre on radius 1.8, twice the size) or incoming (radius 1.2, 0.25 per tick to the
/// stabilizer centre, a swirl sucked into the ring).
fn large_particle(stab: V, vault: V, tick: f64) -> (Fx, V) {
    let n = norm(sub(vault, stab));
    let (a, b) = basis(n);
    let ang = rnd() * 2.0 * PI + deg(tick);
    let side = if rnd() < 0.5 { -0.38 } else { 0.38 };
    let outgoing = rnd() < 0.5;
    let r = if outgoing { 1.1 } else { 1.2 };
    let at = add(add(stab, scale(n, side)), add(scale(a, r * ang.cos()), scale(b, r * ang.sin())));
    let f = if outgoing {
        Fx { target: vault, normal: n, aim_radius: 1.8, aim_phase: tick, speed: 0.5, arrive: 0.1, size: BASE_SIZE * 2.0, colour: 0xFFFF_FFFF, life: 40, flicker: true, full_bright: true }
    } else {
        Fx { target: stab, normal: n, aim_radius: 0.0, aim_phase: 0.0, speed: 0.25, arrive: 0.1, size: BASE_SIZE, colour: 0xFFFF_FFFF, life: 40, flicker: true, full_bright: true }
    };
    (f, at)
}

/// Wireless node to machine: a 0.08 sprite along the line, 50 to 100 ticks for the trip (faster at higher power),
/// from the machine to the node in input mode and the other way in output mode. Only links that moved energy on their
/// last service make them; the chance per tick grows with the power (the node's fill, inverted for input).
fn machine_particles(
    host: &dyn ClientHost,
    n: &fx::WirelessSource,
    prop: &dyn Fn(&dyn ClientHost, [i32; 3], &str) -> Option<String>,
) -> Vec<(Fx, V)> {
    let input = prop(host, n.at, "mode").as_deref() != Some("output");
    let power = if input { 1.0 - n.fill } else { n.fill };
    let rgb = fx::tier_colour(n.tier);
    let colour = 0xFF00_0000 | ((rgb[0] * 255.0) as u32) << 16 | ((rgb[1] * 255.0) as u32) << 8 | (rgb[2] * 255.0) as u32;
    let node = [n.at[0] as f64 + 0.5, n.at[1] as f64 + 0.5, n.at[2] as f64 + 0.5];
    let mut out = Vec::new();
    for &(q, face) in &n.active {
        if rnd() > 0.25 + 0.5 * power {
            continue;
        }
        let o = Dir::ALL.get(face.max(0) as usize).map(|d| d.offset()).unwrap_or_else(|| Dir::Up.offset());
        let machine = [q[0] as f64 + 0.5 + 0.5 * o.x as f64, q[1] as f64 + 0.5 + 0.5 * o.y as f64, q[2] as f64 + 0.5 + 0.5 * o.z as f64];
        let (from, to) = if input { (machine, node) } else { (node, machine) };
        let ticks = 100.0 - 50.0 * power.clamp(0.0, 1.0);
        let dist = len(sub(to, from));
        let f = Fx {
            target: to,
            normal: [0.0, 1.0, 0.0],
            aim_radius: 0.0,
            aim_phase: 0.0,
            speed: (dist / ticks).max(0.02),
            arrive: 0.05,
            size: 0.08,
            colour,
            life: ticks as i32 + 2,
            flicker: false,
            full_bright: true,
        };
        out.push((f, from));
    }
    out
}
