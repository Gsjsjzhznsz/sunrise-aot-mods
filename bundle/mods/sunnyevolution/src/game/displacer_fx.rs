//! Displacer visuals on the client (10 "Visuals"): the blink trail (100 violet particles along the look direction,
//! sent to the players near the blinker), the portal particles (dense close up, sparse far away, flying into the
//! portal block) and the arrival hide (10, 20 and 60 ticks after a player arrives through a portal, the portal surface
//! near them is hidden until they step 1.5 blocks away along the portal's normal). Two client-only particle types:
//! `displacer_blink` (the copied white orb, tinted; no blink sprite was copied, S67) and `displacer_portal`.

use crate::logic::displacer as rules;
use crate::logic::{Axis, Pos, Rng};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

const TRAIL_ID: &str = "sunnyevolution:displacer_trail";
const HIDE_ID: &str = "sunnyevolution:displacer_hide";

/// One particle: plain numbers so it is `PartialEq + Send + Sync`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dfx {
    /// 0 = blink trail, 1 = portal.
    pub kind: u8,
    /// Blink: blocks per tick.
    pub velocity: [f64; 3],
    /// Portal: where it flies.
    pub target: [f64; 3],
    /// Portal: share of the remaining vector per tick.
    pub rate: f64,
    /// Portal: the start-to-target distance.
    pub start: f64,
    pub size: f32,
    pub colour: [f32; 3],
    pub life: i32,
}

static BLINK: OnceLock<ParticleType<Dfx>> = OnceLock::new();
static PORTAL: OnceLock<ParticleType<Dfx>> = OnceLock::new();

fn client_only(r: &mut dyn Registrar, name: &str) -> ParticleType<Dfx> {
    r.register_particle_type::<Dfx>(
        name,
        false,
        ParticleMapCodec::new(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
        ParticleStreamCodec::mapped::<()>(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
    )
}

struct TrailIn;
struct HideIn;

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = BLINK.set(client_only(r, "displacer_blink"));
    let _ = PORTAL.set(client_only(r, "displacer_portal"));
    let mut ev = r.payload_handlers();
    let mut reg = ev.registrar("1");
    reg.play_to_client(PayloadId(TRAIL_ID.to_owned()), Some(Arc::new(TrailIn)));
    reg.play_to_client(PayloadId(HIDE_ID.to_owned()), Some(Arc::new(HideIn)));
}

/// `Hooks::register_particle_providers`.
pub(crate) fn register_providers(event: &mut RegisterParticleProvidersEvent<'_>) {
    for ty in [BLINK.get(), PORTAL.get()].into_iter().flatten() {
        event.providers.register_sprite_set(*ty, |_| Provider);
    }
}

struct Provider;

impl ParticleProvider<Dfx> for Provider {
    fn create_particle(&self, spawn: &mut ParticleSpawn<'_, Dfx>, p: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        let o = *spawn.options;
        p.set_lifetime(o.life);
        p.set_has_physics(false);
        p.set_gravity(0.0);
        p.set_friction(1.0);
        p.set_size(o.size);
        p.set_rgba([o.colour[0], o.colour[1], o.colour[2], 1.0]);
        Some(Box::new(Particle { o }))
    }
}

struct Particle {
    o: Dfx,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

impl CustomParticle for Particle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _level: &dyn ParticleLevelView) {
        if !p.advance_age() {
            return;
        }
        let o = self.o;
        let at = p.position();
        if o.kind == 0 {
            p.set_position([at[0] + o.velocity[0], at[1] + o.velocity[1], at[2] + o.velocity[2]]);
            // Shrinks linearly to a third over its life.
            let f = 1.0 - (2.0 / 3.0) * (p.age() as f32 / o.life.max(1) as f32).min(1.0);
            p.set_size(o.size * f);
            return;
        }
        let d = sub(o.target, at);
        let left = len(d);
        if left < 0.15 || p.age() >= 120 {
            p.remove();
            return;
        }
        p.set_position([at[0] + d[0] * o.rate, at[1] + d[1] * o.rate, at[2] + d[2] * o.rate]);
        p.set_size(o.size * (left / o.start.max(1e-6)).min(1.0) as f32);
    }

    fn extract(&self, p: &dyn ParticleView, v: &ParticleExtractView, out: &mut dyn QuadParticleRenderState) {
        let (a, b) = (p.previous_position(), p.position());
        let t = v.partial_tick as f64;
        let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
        let rgba = p.rgba();
        let mut q = ParticleQuad::default();
        q.layer = if self.o.kind == 0 { ParticleBlend::Opaque } else { ParticleBlend::Translucent };
        q.center = [(at[0] - v.camera[0]) as f32, (at[1] - v.camera[1]) as f32, (at[2] - v.camera[2]) as f32];
        q.rotation = v.rotation;
        q.half_size = p.size();
        q.frame = 0;
        q.color = ch(rgba[3]) << 24 | ch(rgba[0]) << 16 | ch(rgba[1]) << 8 | ch(rgba[2]);
        q.light_coords = if self.o.kind == 1 { 0x00F0_00F0 } else { v.light_coords };
        out.add(q);
    }
}

// ---- Server side: what the clients are told --------------------------------------------------------------------

fn bytes_f64(v: &mut Vec<u8>, xs: &[f64]) {
    for x in xs {
        v.extend(x.to_le_bytes());
    }
}

fn f64_at(b: &[u8], k: usize) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[k * 8..k * 8 + 8]);
    f64::from_le_bytes(a)
}

/// The blink trail for the players near the blinker (within 128 blocks, our reading of "near its chunk").
pub(crate) fn send_trail(host: &mut dyn ServerHost, level: LevelRef, eye: [f64; 3], look: [f64; 3]) {
    let mut players = Vec::new();
    let _ = level.visit_online_players(&*host, &mut |p| {
        if p.entity().position(&*host).is_some_and(|q| len(sub(q, eye)) <= 128.0) {
            players.push(p);
        }
        std::ops::ControlFlow::Continue(())
    });
    let seed = (eye[0].to_bits() ^ eye[2].to_bits().rotate_left(17) ^ look[1].to_bits().rotate_left(33)) | 1;
    let mut b = Vec::with_capacity(56);
    bytes_f64(&mut b, &[eye[0], eye[1], eye[2], look[0], look[1], look[2]]);
    b.extend(seed.to_le_bytes());
    let _ = host.players_send_payload(&players, &PayloadId(TRAIL_ID.to_owned()), PayloadBytes(b));
}

/// The arrival hide for one player.
pub(crate) fn send_hide(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = host.players_send_payload(&[player], &PayloadId(HIDE_ID.to_owned()), PayloadBytes(vec![1]));
}

// ---- Client state ------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Fx {
    /// Portal blocks drawn recently (position -> (normal, client tick last drawn)).
    portals: HashMap<Pos, (Axis, u64)>,
    /// Hidden portal blocks and their normals.
    hidden: HashMap<Pos, Axis>,
    /// Client ticks at which to hide the surfaces near the player.
    hide_at: Vec<u64>,
    /// Trails waiting for the client tick.
    trails: Vec<([f64; 3], [f64; 3], u64)>,
    tick: u64,
    rng: u64,
}

static FX: Mutex<Option<Fx>> = Mutex::new(None);

fn fx<T>(f: impl FnOnce(&mut Fx) -> T) -> T {
    let mut g = FX.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(|| Fx { rng: 0x0DD5_EED5_1234_5679, ..Fx::default() }))
}

impl IPayloadHandler for TrailIn {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let b = payload.0;
        if b.len() == 56 {
            let eye = [f64_at(&b, 0), f64_at(&b, 1), f64_at(&b, 2)];
            let look = [f64_at(&b, 3), f64_at(&b, 4), f64_at(&b, 5)];
            let mut s = [0u8; 8];
            s.copy_from_slice(&b[48..56]);
            if eye.iter().chain(look.iter()).all(|x| x.is_finite()) {
                fx(|f| f.trails.push((eye, look, u64::from_le_bytes(s))));
            }
        }
        Ok(())
    }
}

impl IPayloadHandler for HideIn {
    fn handle(&self, _payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        fx(|f| {
            let t = f.tick;
            f.hide_at.extend([t + 10, t + 20, t + 60]);
        });
        Ok(())
    }
}

/// A portal block was drawn this frame (for its particles and the hide).
pub(crate) fn note_portal_block(p: Pos, normal: Axis) {
    fx(|f| {
        let t = f.tick;
        f.portals.insert(p, (normal, t));
    });
}

/// Whether this portal block's surface is hidden for the arriving player.
pub(crate) fn hidden(p: Pos) -> bool {
    fx(|f| f.hidden.contains_key(&p))
}

fn axis_k(a: Axis) -> usize {
    match a {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    }
}

/// Client tick: trails, the hide schedule, portal particles.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    if host.is_paused() {
        return;
    }
    let me = host.local_player().and_then(|p| p.entity().position(&*host));
    let eye = host.local_player().and_then(|p| p.entity().eye_position(&*host));
    let (trails, spawns) = fx(|f| {
        f.tick += 1;
        let t = f.tick;
        f.portals.retain(|_, (_, seen)| t.saturating_sub(*seen) < 40);
        // The hide: mark the portal blocks within 1 block (cube) of the player; unhide beyond 1.5 along the normal.
        if let Some(me) = me {
            if f.hide_at.iter().any(|&h| h == t) {
                let feet = Pos::new(me[0].floor() as i32, me[1].floor() as i32, me[2].floor() as i32);
                let near: Vec<(Pos, Axis)> = f.portals.iter().filter(|(p, _)| p.chebyshev(feet) <= 1 || p.chebyshev(feet.offset(crate::logic::Dir::Up)) <= 1)
                    .map(|(p, (n, _))| (*p, *n)).collect();
                f.hidden.extend(near);
            }
            f.hidden.retain(|p, n| {
                let k = axis_k(*n);
                let c = [p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5];
                (me[k] - c[k]).abs() <= 1.5
            });
        }
        f.hide_at.retain(|&h| h > t);
        let trails = std::mem::take(&mut f.trails);
        // Portal particles: chance 1 / max(1, floor(d^2 / 5)) per block and tick.
        let mut spawns = Vec::new();
        if let Some(eye) = eye {
            let mut rng = Rng(f.rng);
            for (p, (n, _)) in &f.portals {
                if f.hidden.contains_key(p) {
                    continue;
                }
                let c = [p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5];
                let d = len(sub(eye, c));
                if rng.f64() >= rules::portal_particle_chance(d) {
                    continue;
                }
                let k = axis_k(*n);
                let toward = if eye[k] > c[k] { 1.0 } else { -1.0 };
                let mut start = [p.x as f64 + rng.f64(), p.y as f64 + rng.f64(), p.z as f64 + rng.f64()];
                start[k] = c[k] + 0.5 * toward;
                let mut target = start;
                target[k] = start[k] - 0.75 * toward;
                for j in 0..3 {
                    if j != k {
                        target[j] += (rng.f64() * 2.0 - 1.0) * 0.1;
                    }
                }
                let size = rules::portal_particle_scale(d, rng.f64()) as f32;
                let o = Dfx { kind: 1, velocity: [0.0; 3], target, rate: 0.12 + 0.2 * rng.f64(), start: len(sub(target, start)),
                    size, colour: [1.0, 1.0, 1.0], life: 120 };
                spawns.push((o, start));
            }
            f.rng = rng.0;
        }
        (trails, spawns)
    });
    if let Some(ty) = PORTAL.get().copied() {
        for (o, at) in spawns {
            let _ = host.add_particle(&ty.options(o), at, [0.0; 3]);
        }
    }
    if let Some(ty) = BLINK.get().copied() {
        for (eye, look, seed) in trails {
            for t in rules::blink_trail(eye, look, &mut Rng(seed)) {
                let o = Dfx { kind: 0, velocity: t.velocity, target: [0.0; 3], rate: 0.0, start: 1.0, size: t.size, colour: t.colour, life: t.life };
                let _ = host.add_particle(&ty.options(o), t.pos, [0.0; 3]);
            }
        }
    }
}

/// The world closed: forget the client state.
pub(crate) fn forget() {
    *FX.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
