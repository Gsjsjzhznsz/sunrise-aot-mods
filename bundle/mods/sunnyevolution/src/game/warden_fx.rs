//! The Eclipse Warden fight's looks (14-visuals "Eclipse Warden fight"): the warden (the vanilla dragon skeleton and
//! its animation with the copied `chaos_guardian` texture, eyes, hurt tint, the shield ripple, the healing beam, the
//! dissolving death with its light rays), the warden crystals (the vanilla end crystal layout, spin, tumble, bob,
//! shield, beams, unstable sparks and flickers, recharge pulses, spawn beams), the projectile, the charge-up phase
//! (charging beam, spiral particles, trap clouds, flight-denial haze), the laser beam particles and sounds, the impact
//! bursts, the boss bar's shield strip and crystal counter, and the eclipse crystal block (starfield, skin, shield).
//!
//! The entity renderers draw the models (`model_part`) and note what the render pipelines add; `prepare` turns the
//! notes into pipeline quads and `draw` hands them to the world passes, as vault_fx.rs does. Everything the server
//! knows reaches here through each puppet's synced `Look` (warden.rs) and the burst message.

use super::util::*;
use super::warden::{lc, lw, Look};
use mod_api::*;
use std::collections::{HashMap, VecDeque};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_millis(150);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type V = [f64; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn norm(a: V) -> V {
    let l = len(a);
    if l < 1e-9 { [0.0, 1.0, 0.0] } else { mul(a, 1.0 / l) }
}
/// Two unit vectors perpendicular to `d` and each other.
fn basis(d: V) -> (V, V) {
    let up = if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let a = norm(cross(d, up));
    (a, norm(cross(d, a)))
}

fn wrap(a: f32) -> f32 {
    let mut a = a % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// The 16-bit clock bits (vertexColor g, b) of `v` over `range`.
fn clock_bits(v: f64, range: f64) -> u32 {
    ((v.rem_euclid(range) / range * 65536.0) as u32).min(0xFFFF)
}

// ---- 4x4 matrices (row-major, column vectors) for posing model trees in the world -------------------------------

#[derive(Clone, Copy, Debug)]
struct M([[f64; 4]; 4]);

impl M {
    fn id() -> M {
        M([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
    fn mul(self, o: M) -> M {
        let mut r = [[0.0; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        M(r)
    }
    fn translate(t: V) -> M {
        let mut m = M::id();
        m.0[0][3] = t[0];
        m.0[1][3] = t[1];
        m.0[2][3] = t[2];
        m
    }
    fn scale(s: V) -> M {
        let mut m = M::id();
        m.0[0][0] = s[0];
        m.0[1][1] = s[1];
        m.0[2][2] = s[2];
        m
    }
    fn rot_x(a: f64) -> M {
        let (s, c) = a.sin_cos();
        M([[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
    fn rot_y(a: f64) -> M {
        let (s, c) = a.sin_cos();
        M([[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
    fn rot_z(a: f64) -> M {
        let (s, c) = a.sin_cos();
        M([[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
    fn apply(&self, p: V) -> V {
        let m = &self.0;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        ]
    }
}

/// A posed model tree's faces in world space (corners and texture coordinates), as `ModelPart.render` places them:
/// moved by its position in texels, turned about z, then y, then x, scaled; vertices in texels.
fn walk(part: &ModelPart, m: M, inflate: f64, out: &mut Vec<([V; 4], [[f32; 2]; 4])>) {
    if !part.visible {
        return;
    }
    let m = m
        .mul(M::translate([part.x as f64 / 16.0, part.y as f64 / 16.0, part.z as f64 / 16.0]))
        .mul(M::rot_z(part.z_rot as f64))
        .mul(M::rot_y(part.y_rot as f64))
        .mul(M::rot_x(part.x_rot as f64))
        .mul(M::scale([part.x_scale as f64, part.y_scale as f64, part.z_scale as f64]));
    if !part.skip_draw {
        for poly in &part.polygons {
            let c: V = {
                let s = poly.vertices.iter().fold([0.0; 3], |a, v| add(a, [v.pos[0] as f64, v.pos[1] as f64, v.pos[2] as f64]));
                mul(s, 0.25)
            };
            let corners = std::array::from_fn(|i| {
                let v = poly.vertices[i].pos;
                let p = [v[0] as f64, v[1] as f64, v[2] as f64];
                let p = add(c, mul(sub(p, c), 1.0 + inflate));
                let n = [poly.normal[0] as f64, poly.normal[1] as f64, poly.normal[2] as f64];
                m.apply(mul(add(p, mul(n, inflate * 2.0)), 1.0 / 16.0))
            });
            let uv = std::array::from_fn(|i| [poly.vertices[i].u, poly.vertices[i].v]);
            out.push((corners, uv));
        }
    }
    for (_, child) in part.children() {
        walk(child, m, inflate, out);
    }
}

// ---- Models --------------------------------------------------------------------------------------------------------

struct Models {
    dragon: ModelPart,
    crystal: ModelPart,
}

static MODELS: Mutex<Option<Arc<Models>>> = Mutex::new(None);

fn models() -> Option<Arc<Models>> {
    lock(&MODELS).clone()
}

fn bake(host: &dyn ClientHost) {
    if lock(&MODELS).is_some() {
        return;
    }
    if let (Some(dragon), Some(crystal)) = (host.bake_layer("minecraft:ender_dragon#main"), host.bake_layer("minecraft:end_crystal#main")) {
        *lock(&MODELS) = Some(Arc::new(Models { dragon, crystal }));
    }
}

// ---- Flight history (the dragon model's neck and tail follow it) ---------------------------------------------------

#[derive(Default)]
struct History {
    samples: VecDeque<(f64, f32)>,
    flap: f32,
    old_flap: f32,
    last: Option<Instant>,
}

impl History {
    /// `EnderDragon.getLatencyPos`: (y, yaw) `delay` ticks back, between the two samples by `a`.
    fn h(&self, delay: usize, a: f32) -> (f64, f32) {
        let get = |d: usize| self.samples.get(d).copied().or_else(|| self.samples.back().copied()).unwrap_or((0.0, 0.0));
        let (cur, prev) = (get(delay), get(delay + 1));
        (prev.0 + (cur.0 - prev.0) * a as f64, prev.1 + wrap(cur.1 - prev.1) * a)
    }
}

static HISTORY: Mutex<Option<HashMap<u32, History>>> = Mutex::new(None);

/// Set when a warden, crystal or eclipse crystal block is drawn: the client tick then scans every tick, else only
/// every 20 ticks (perf budget).
static PUPPETS_NEAR: AtomicBool = AtomicBool::new(false);
static IDLE_TICKS: AtomicU32 = AtomicU32::new(0);
/// The puppets' entity type keys after the first resolve (perf budget: no id strings per entity per tick).
static WARDEN_KEY: OnceLock<EntityTypeKey> = OnceLock::new();
static CRYSTAL_KEY: OnceLock<EntityTypeKey> = OnceLock::new();
/// Batches waiting for their stage; `draw` skips the scene lock when there are none (perf budget).
static BATCHED: AtomicBool = AtomicBool::new(false);

// ---- Client view of the fight (looks read in the client tick) -----------------------------------------------------

#[derive(Clone, Debug)]
struct Seen {
    id: u32,
    kind: u8,
    pos: V,
    look: Vec<f32>,
}

#[derive(Default)]
struct Client {
    seen: Vec<Seen>,
    pulse_seq: HashMap<u32, (f32, f32)>,
    crystal_pulse: HashMap<u32, (f32, Instant)>,
    crystal_flick: HashMap<u32, (f32, Instant)>,
    charge_pulse: HashMap<u32, (Instant, f64)>,
    hum: Option<(SoundRef, Option<SoundRef>, u32)>,
    tick: u64,
    bars: Vec<[i32; 2]>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn client<T>(f: impl FnOnce(&mut Client) -> T) -> T {
    let mut g = lock(&CLIENT);
    f(g.get_or_insert_with(Client::default))
}

fn look_of(l: &[f32], i: usize) -> f32 {
    l.get(i).copied().unwrap_or(0.0)
}

fn v3(l: &[f32], i: usize) -> V {
    [look_of(l, i) as f64, look_of(l, i + 1) as f64, look_of(l, i + 2) as f64]
}

// ---- Registration ----------------------------------------------------------------------------------------------------

/// One particle of the fight, moving itself (spiral orbs, trap clouds, haze, laser and burst sparks).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WFx {
    /// 0 spiral orb, 1 cloud, 2 haze, 3 laser spark, 4 burst spark.
    pub kind: u8,
    pub from: V,
    pub to: V,
    pub vel: V,
    pub life: i32,
    pub angle: f64,
    pub size: f32,
    pub colour: u32,
}

static ORB: OnceLock<ParticleType<WFx>> = OnceLock::new();
static CLOUD: OnceLock<ParticleType<WFx>> = OnceLock::new();
static SPARK: OnceLock<ParticleType<WFx>> = OnceLock::new();
const BURST_ID: &str = "sunnyevolution:warden_burst";

fn client_only(r: &mut dyn Registrar, name: &str) -> ParticleType<WFx> {
    r.register_particle_type::<WFx>(
        name,
        true,
        ParticleMapCodec::new(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
        ParticleStreamCodec::mapped::<()>(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
    )
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = ORB.set(client_only(r, "warden_orb"));
    let _ = CLOUD.set(client_only(r, "warden_cloud"));
    let _ = SPARK.set(client_only(r, "warden_spark"));
    let mut ev = r.payload_handlers();
    ev.registrar("1").play_to_client(PayloadId(BURST_ID.to_owned()), Some(Arc::new(BurstHandler)));
}

pub(crate) fn register_providers(event: &mut RegisterParticleProvidersEvent<'_>) {
    for ty in [ORB.get(), CLOUD.get(), SPARK.get()].into_iter().flatten() {
        event.providers.register_sprite_set(*ty, |sprites| Provider { frames: sprites.frame_count() });
    }
}

pub(crate) fn register_renderers(event: &mut RegisterEntityRenderersEvent<'_>) {
    event.renderers.register(super::warden::WARDEN.to_owned(), Arc::new(WardenRenderer));
    event.renderers.register(super::warden::CRYSTAL.to_owned(), Arc::new(CrystalRenderer));
    event.renderers.register(super::warden::PROJECTILE.to_owned(), Arc::new(ProjectileRenderer));
}

// ---- Particles -----------------------------------------------------------------------------------------------------------

struct Provider {
    frames: usize,
}

impl ParticleProvider<WFx> for Provider {
    fn create_particle(&self, spawn: &mut ParticleSpawn<'_, WFx>, p: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        let o = *spawn.options;
        p.set_lifetime(o.life.max(1));
        p.set_has_physics(false);
        p.set_gravity(0.0);
        p.set_friction(1.0);
        p.set_size(o.size);
        let c = o.colour;
        p.set_rgba([(c >> 16 & 0xFF) as f32 / 255.0, (c >> 8 & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0, (c >> 24) as f32 / 255.0]);
        if o.kind == 3 {
            p.set_sprite_index(self.frames.saturating_sub(1));
        }
        Some(Box::new(Fly { o, frames: self.frames.max(1), vel: o.vel }))
    }
}

struct Fly {
    o: WFx,
    frames: usize,
    vel: V,
}

impl CustomParticle for Fly {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _level: &dyn ParticleLevelView) {
        if !p.advance_age() {
            return;
        }
        let o = self.o;
        let age = p.age() as f64;
        let life = o.life.max(1) as f64;
        let a = (age / life).min(1.0);
        match o.kind {
            0 => {
                // Spiral: the centre moves from the arena centre to the warden; around that line it orbits at radius
                // 2a + 5 sin(pi a), its angle advancing by a radians.
                let axis = sub(o.to, o.from);
                let c = add(o.from, mul(axis, a));
                let (b1, b2) = basis(norm(axis));
                let r = 2.0 * a + 5.0 * (PI * a).sin();
                let th = o.angle + a;
                p.set_position(add(c, add(mul(b1, r * th.cos()), mul(b2, r * th.sin()))));
            }
            1 => {
                let pos = p.position();
                p.set_position(add(pos, self.vel));
                self.vel = mul(self.vel, 0.96);
                // Full size in the first 1/32 of life; the smoke sequence over the life.
                let grow = (a * 32.0).min(1.0) as f32;
                p.set_size(o.size * grow.max(0.05));
                p.set_sprite_index(((a * self.frames as f64) as usize).min(self.frames - 1));
            }
            2 => {}
            3 => {
                // The spark sequence backwards over the life.
                let f = self.frames - 1 - ((a * self.frames as f64) as usize).min(self.frames - 1);
                p.set_sprite_index(f);
            }
            _ => {
                let pos = p.position();
                self.vel[1] += 0.004;
                self.vel = mul(self.vel, 0.98);
                p.set_position(add(pos, self.vel));
                p.set_sprite_index(((a * self.frames as f64) as usize).min(self.frames - 1));
                // Twinkle: fully visible the first third, then on and off every 3 ticks.
                let on = a < 1.0 / 3.0 || (p.age() / 3) % 2 == 0;
                let c = o.colour;
                p.set_rgba([(c >> 16 & 0xFF) as f32 / 255.0, (c >> 8 & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0, if on { 1.0 } else { 0.0 }]);
            }
        }
    }

    fn extract(&self, p: &dyn ParticleView, v: &ParticleExtractView, out: &mut dyn QuadParticleRenderState) {
        let (a, b) = (p.previous_position(), p.position());
        let t = v.partial_tick as f64;
        let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
        let rgba = p.rgba();
        if rgba[3] <= 0.0 {
            return;
        }
        let mut q = ParticleQuad::default();
        q.layer = ParticleBlend::Translucent;
        q.center = [(at[0] - v.camera[0]) as f32, (at[1] - v.camera[1]) as f32, (at[2] - v.camera[2]) as f32];
        q.rotation = v.rotation;
        q.half_size = p.size();
        q.frame = p.sprite_index() as u32;
        q.color = ch(rgba[3]) << 24 | ch(rgba[0]) << 16 | ch(rgba[1]) << 8 | ch(rgba[2]);
        q.light_coords = if self.o.kind == 1 { v.light_coords } else { 0x00F0_00F0 };
        out.add(q);
    }
}

fn spawn(host: &mut dyn ClientHost, ty: Option<&ParticleType<WFx>>, f: WFx, at: V) {
    if let Some(ty) = ty {
        let _ = host.add_particle(&ty.options(f), at, [0.0; 3]);
    }
}

static RNG: Mutex<u64> = Mutex::new(0x5EED_0F_EC11_95E5);

fn rnd() -> f64 {
    let mut s = lock(&RNG);
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn gauss() -> f64 {
    let u1 = rnd().max(1e-12);
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * rnd()).cos()
}

fn argb(a: f64, r: f64, g: f64, b: f64) -> u32 {
    let c = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    c(a) << 24 | c(r) << 16 | c(g) << 8 | c(b)
}

// ---- The burst message -------------------------------------------------------------------------------------------------

static BURSTS: Mutex<Vec<V>> = Mutex::new(Vec::new());

struct BurstHandler;

impl IPayloadHandler for BurstHandler {
    fn handle(&self, payload: PayloadBytes, _context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let b = payload.0;
        if b.len() == 24 {
            let f = |k: usize| f64::from_le_bytes(b[k..k + 8].try_into().unwrap_or([0; 8]));
            lock(&BURSTS).push([f(0), f(8), f(16)]);
        }
        Ok(())
    }
}

/// The impact burst at `at`, to everyone within 160 blocks.
pub(crate) fn send_burst(host: &mut dyn ServerHost, level: LevelRef, at: super::super::logic::warden_ai::V3) {
    let mut b = Vec::with_capacity(24);
    for v in [at.x, at.y, at.z] {
        b.extend(v.to_le_bytes());
    }
    let mut players = Vec::new();
    let _ = level.visit_online_players(&*host, &mut |p| {
        players.push(p);
        std::ops::ControlFlow::Continue(())
    });
    players.retain(|p| p.entity().position(&*host).is_some_and(|q| len(sub(q, [at.x, at.y, at.z])) <= 160.0));
    if !players.is_empty() {
        let _ = host.players_send_payload(&players, &PayloadId(BURST_ID.to_owned()), PayloadBytes(b));
    }
}

/// 14 "Impact burst": about 390 sparks on the surface of a 9 x 9 x 9 grid, each direction randomised by up to 0.5,
/// speed 1 / (grid distance + gaussian x 6); orange to amber, 0.75 size, life 15-19, floating up, twinkling.
fn burst_particles(host: &mut dyn ClientHost, at: V) {
    for x in -4i32..=4 {
        for y in -4i32..=4 {
            for z in -4i32..=4 {
                if x.abs() != 4 && y.abs() != 4 && z.abs() != 4 {
                    continue;
                }
                let d = [x as f64 + rnd() - 0.5, y as f64 + rnd() - 0.5, z as f64 + rnd() - 0.5];
                let g = len([x as f64, y as f64, z as f64]);
                let speed = 1.0 / (g + gauss() * 6.0).abs().max(1.0);
                let c = 0.5 + rnd() * 0.5;
                let f = WFx { kind: 4, from: at, to: at, vel: mul(norm(d), speed), life: 15 + (rnd() * 5.0) as i32, angle: 0.0,
                              size: 0.15 * 0.75 + rnd() as f32 * 0.075, colour: argb(1.0, 1.0, 0.6 * c, 0.06 * c) };
                spawn(host, SPARK.get(), f, at);
            }
        }
    }
}

// ---- Renderers -----------------------------------------------------------------------------------------------------------

fn look_in(state: &EntityRenderState) -> Option<Vec<f32>> {
    let k = super::warden::keys()?;
    let a = state.attachments.as_ref()?;
    a.get(&k.look).ok().flatten().map(|l: &Look| l.0.clone())
}

/// What the world passes draw for one warden this frame.
#[derive(Clone)]
struct WardenNote {
    pos: V,
    look: Vec<f32>,
    /// The posed body in world space (shield and dissolve passes).
    faces: Vec<([V; 4], [[f32; 2]; 4])>,
    /// The death rays' origin and the warden's yaw.
    rays_from: V,
    light: f64,
}

#[derive(Clone)]
struct CrystalNote {
    centre: V,
    look: Vec<f32>,
    faces: Vec<([V; 4], [[f32; 2]; 4])>,
}

#[derive(Default)]
struct Scene {
    wardens: HashMap<u32, (Instant, WardenNote)>,
    crystals: HashMap<u32, (Instant, CrystalNote)>,
    blocks: HashMap<[i32; 3], (Instant, bool)>,
    batches: Vec<(RenderLevelStage, PreparedWorldDraw)>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn scene<T>(f: impl FnOnce(&mut Scene) -> T) -> T {
    let mut g = lock(&SCENE);
    f(g.get_or_insert_with(Scene::default))
}

fn light_factor(light: u32) -> f64 {
    let block = ((light >> 4) & 0xF) as f64;
    let sky = ((light >> 20) & 0xF) as f64;
    0.25 + 0.75 * block.max(sky) / 15.0
}

struct WardenRenderer;

impl EntityRenderer for WardenRenderer {
    fn submit(&self, s: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let look = look_in(s).unwrap_or_default();
        let Some(m) = models() else { return Ok(()) };
        let mut part = m.dragon.clone();
        let a = s.partial;
        let (base, rays_local) = {
            let g = lock(&HISTORY);
            let hist = g.as_ref().and_then(|h| h.get(&s.id));
            pose_dragon(&mut part, hist, a, look_of(&look, lw::STATIONARY) > 0.5)
        };
        // The pose stack as the vanilla dragon renderer turns it (rotation from the flight history).
        draw.push();
        apply_ops(draw, &base);
        let death = look_of(&look, lw::DEATH);
        let hurt = look_of(&look, lw::HURT) > 0.0;
        if death <= 0.0 {
            draw.level_light();
            let _ = draw.model_part(&part, "sunnyevolution:entity/chaos_guardian", if hurt { 0xFF8080 } else { 0xFFFFFF });
        }
        // Eyes: full-bright.
        draw.unlit(true);
        let _ = draw.model_part(&part, "minecraft:entity/enderdragon/dragon_eyes", 0xFFFFFF);
        draw.unlit(false);
        draw.pop();
        // The world passes: the same pose in world space.
        let mut world = M::translate(s.position);
        for op in &base {
            world = world.mul(op.matrix());
        }
        let mut faces = Vec::new();
        walk(&part, world, 0.0, &mut faces);
        let rays_from = world.apply(rays_local);
        let note = WardenNote { pos: s.position, look, faces, rays_from, light: light_factor(draw.light()) };
        scene(|sc| sc.wardens.insert(s.id, (Instant::now(), note)));
        PUPPETS_NEAR.store(true, Ordering::Relaxed);
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Op {
    RotY(f64),
    RotX(f64),
    Translate(V),
    Scale(V),
}

impl Op {
    fn matrix(self) -> M {
        match self {
            Op::RotY(d) => M::rot_y(d.to_radians()),
            Op::RotX(d) => M::rot_x(d.to_radians()),
            Op::Translate(t) => M::translate(t),
            Op::Scale(s) => M::scale(s),
        }
    }
}

fn apply_ops(draw: &mut dyn BlockEntityDrawContext, ops: &[Op]) {
    for op in ops {
        match *op {
            Op::RotY(d) => draw.rotate_about([0.0, 1.0, 0.0], d as f32, [0.0; 3]),
            Op::RotX(d) => draw.rotate_about([1.0, 0.0, 0.0], d as f32, [0.0; 3]),
            Op::Translate(t) => draw.translate([t[0] as f32, t[1] as f32, t[2] as f32]),
            Op::Scale(s) => draw.scale([s[0] as f32, s[1] as f32, s[2] as f32]),
        }
    }
}

/// The vanilla dragon's pose (`EnderDragonRenderer` + `EnderDragonModel.setupAnim`, as the engine runs them): the
/// pose stack ops, the parts' poses, and the death rays' origin in that frame. A stationary phase holds the wings at a
/// fixed pace and droops the head (the history keeps it level).
fn pose_dragon(model: &mut ModelPart, hist: Option<&History>, a: f32, stationary: bool) -> (Vec<Op>, V) {
    let empty = History::default();
    let hist = hist.unwrap_or(&empty);
    let h = |d: usize| hist.h(d, a);
    let yr = h(7).1;
    let rot2 = (h(5).0 - h(10).0) as f32;
    let flap = (hist.old_flap + (hist.flap - hist.old_flap) * a) * std::f32::consts::TAU;
    let mut bounce = (flap - 1.0).sin() + 1.0;
    bounce = (bounce * bounce + bounce * 2.0) * 0.05;
    let ops = vec![
        Op::RotY(-yr as f64),
        Op::RotX((rot2 * 10.0) as f64),
        Op::Translate([0.0, 0.0, 1.0]),
        Op::Scale([-1.0, -1.0, 1.0]),
        Op::Translate([0.0, -1.501, 0.0]),
        Op::Translate([0.0, ((bounce - 2.0) * 16.0 / 16.0) as f64, -3.0]),
        Op::RotX((bounce * 2.0) as f64),
    ];
    let set = |m: &mut ModelPart, name: &str, f: &dyn Fn(&mut ModelPart)| {
        if let Some(p) = find_mut(m, name) {
            f(p);
        }
    };
    set(model, "jaw", &|p| p.x_rot = (flap.sin() + 1.0) * 0.2);
    let deg = std::f32::consts::PI / 180.0;
    let start = h(6);
    let rot2y = wrap(h(5).1 - h(10).1);
    let rot = wrap(h(5).1 + rot2y / 2.0);
    let droop = if stationary { 1.0 } else { 0.0 };
    let (mut xx, mut yy, mut zz) = (0.0f32, 20.0f32, -12.0f32);
    for i in 0..5 {
        let point = h(5 - i);
        let neck_x = (i as f32 * 0.45 + flap).cos() * 0.15;
        let yrot = wrap(point.1 - start.1) * deg * 1.5;
        let xrot = neck_x + (point.0 - start.0) as f32 * deg * 1.5 * 5.0 + droop * 0.08;
        let zrot = -wrap(point.1 - rot) * deg * 1.5;
        let (px, py, pz) = (xx, yy, zz);
        set(model, &format!("neck{i}"), &|p| {
            p.y_rot = yrot;
            p.x_rot = xrot;
            p.z_rot = zrot;
            p.x = px;
            p.y = py;
            p.z = pz;
        });
        xx -= yrot.sin() * xrot.cos() * 10.0;
        yy += xrot.sin() * 10.0;
        zz -= yrot.cos() * xrot.cos() * 10.0;
    }
    let current = h(0);
    let (hx, hy, hz) = (xx, yy, zz);
    set(model, "head", &|p| {
        p.x = hx;
        p.y = hy;
        p.z = hz;
        p.y_rot = wrap(current.1 - start.1) * deg;
        p.x_rot = droop * 0.3;
        p.z_rot = -wrap(current.1 - rot) * deg;
    });
    set(model, "body", &|p| p.z_rot = -rot2y * 1.5 * deg);
    let lw_ = [0.125 - flap.cos() * 0.2, -0.25, -(flap.sin() + 0.125) * 0.8];
    let lt = ((flap + 2.0).sin() + 0.5) * 0.75;
    set(model, "left_wing", &|p| {
        p.x_rot = lw_[0];
        p.y_rot = lw_[1];
        p.z_rot = lw_[2];
    });
    set(model, "left_wing_tip", &|p| p.z_rot = lt);
    set(model, "right_wing", &|p| {
        p.x_rot = lw_[0];
        p.y_rot = -lw_[1];
        p.z_rot = -lw_[2];
    });
    set(model, "right_wing_tip", &|p| p.z_rot = -lt);
    for side in ["left", "right"] {
        set(model, &format!("{side}_hind_leg"), &|p| p.x_rot = 1.0 + bounce * 0.1);
        set(model, &format!("{side}_hind_leg_tip"), &|p| p.x_rot = 0.5 + bounce * 0.1);
        set(model, &format!("{side}_hind_foot"), &|p| p.x_rot = 0.75 + bounce * 0.1);
        set(model, &format!("{side}_front_leg"), &|p| p.x_rot = 1.3 + bounce * 0.1);
        set(model, &format!("{side}_front_leg_tip"), &|p| p.x_rot = -0.5 - bounce * 0.1);
        set(model, &format!("{side}_front_foot"), &|p| p.x_rot = 0.75 + bounce * 0.1);
    }
    let mut tail_x = 0.0f32;
    let (mut xx, mut yy, mut zz) = (0.0f32, 10.0f32, 60.0f32);
    let start = h(11);
    for i in 0..12 {
        let point = h(12 + i);
        tail_x += (i as f32 * 0.45 + flap).sin() * 0.05;
        let yrot = (wrap(point.1 - start.1) * 1.5 + 180.0) * deg;
        let xrot = tail_x + (point.0 - start.0) as f32 * deg * 1.5 * 5.0;
        let zrot = wrap(point.1 - rot) * deg * 1.5;
        let (px, py, pz) = (xx, yy, zz);
        set(model, &format!("tail{i}"), &|p| {
            p.y_rot = yrot;
            p.x_rot = xrot;
            p.z_rot = zrot;
            p.x = px;
            p.y = py;
            p.z = pz;
        });
        yy += xrot.sin() * 10.0;
        zz -= yrot.cos() * xrot.cos() * 10.0;
        xx -= yrot.sin() * xrot.cos() * 10.0;
    }
    // The rays' origin: 1 below and 2 behind in the model frame (before the bounce ops).
    let rays = {
        let mut m = M::id();
        for op in &ops[..5] {
            m = m.mul(op.matrix());
        }
        m.apply([0.0, -1.0, -2.0])
    };
    (ops, rays)
}

fn find_mut<'a>(part: &'a mut ModelPart, name: &str) -> Option<&'a mut ModelPart> {
    if part.get_child(name).is_some() {
        return part.get_child_mut(name);
    }
    for (_, c) in part.children_mut() {
        if let Some(p) = find_mut(c, name) {
            return Some(p);
        }
    }
    None
}

struct CrystalRenderer;

/// `EndCrystalModel.setupAnim` at 2 x: spin 3 degrees per tick, each nested cube tilted 60 degrees about the
/// horizontal diagonal; the glass raised by half the bob.
fn pose_crystal(model: &mut ModelPart, age: f32) -> f64 {
    let hh = (age * 0.2).sin() / 2.0 + 0.5;
    let bob = (hh * hh + hh) * 0.4 - 1.4;
    if let Some(b) = find_mut(model, "base") {
        b.visible = false;
    }
    let spin = quat_axis([0.0, 1.0, 0.0], (age * 3.0).to_radians() as f64);
    let s45 = std::f64::consts::FRAC_PI_4.sin();
    let tilt = quat_axis([s45, 0.0, s45], std::f64::consts::FRAC_PI_3);
    if let Some(o) = find_mut(model, "outer_glass") {
        o.y += bob * 16.0 / 2.0;
    }
    for (name, q) in [("outer_glass", quat_mul(spin, tilt)), ("inner_glass", quat_mul(tilt, spin)), ("cube", quat_mul(tilt, spin))] {
        let (x, y, z) = quat_zyx(q);
        if let Some(p) = find_mut(model, name) {
            p.x_rot = x as f32;
            p.y_rot = y as f32;
            p.z_rot = z as f32;
        }
    }
    bob as f64
}

type Q = [f64; 4];

fn quat_axis(axis: V, angle: f64) -> Q {
    let (s, c) = (angle / 2.0).sin_cos();
    let a = norm(axis);
    [a[0] * s, a[1] * s, a[2] * s, c]
}

fn quat_mul(a: Q, b: Q) -> Q {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// The rotation as angles (x, y, z) with R = Rz Ry Rx.
fn quat_zyx(q: Q) -> (f64, f64, f64) {
    let [x, y, z, w] = q;
    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r10 = 2.0 * (x * y + w * z);
    let r20 = 2.0 * (x * z - w * y);
    let r21 = 2.0 * (y * z + w * x);
    let r22 = 1.0 - 2.0 * (x * x + y * y);
    let ry = (-r20).clamp(-1.0, 1.0).asin();
    (r21.atan2(r22), ry, r10.atan2(r00))
}

impl EntityRenderer for CrystalRenderer {
    fn submit(&self, s: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let look = look_in(s).unwrap_or_default();
        let Some(m) = models() else { return Ok(()) };
        let mut part = m.crystal.clone();
        let bob = pose_crystal(&mut part, s.age);
        draw.push();
        draw.scale([2.0, 2.0, 2.0]);
        draw.translate([0.0, -0.5, 0.0]);
        draw.level_light();
        let _ = draw.model_part(&part, "sunnyevolution:entity/warden_crystal", 0xFFFFFF);
        draw.pop();
        let world = M::translate(s.position).mul(M::scale([2.0, 2.0, 2.0])).mul(M::translate([0.0, -0.5, 0.0]));
        let mut faces = Vec::new();
        walk(&part, world, 0.01, &mut faces);
        let centre = add(s.position, [0.0, 2.0 + bob, 0.0]);
        scene(|sc| sc.crystals.insert(s.id, (Instant::now(), CrystalNote { centre, look, faces })));
        PUPPETS_NEAR.store(true, Ordering::Relaxed);
        Ok(())
    }
}

struct ProjectileRenderer;

impl EntityRenderer for ProjectileRenderer {
    /// A camera-facing 2 x 2 square centred 0.5 above the origin, `guardian_fireball`, full-bright.
    fn submit(&self, s: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let cam = draw.view().camera_position();
        let centre = add(s.position, [0.0, 0.5, 0.0]);
        let f = norm(sub(cam, centre));
        let (r, u) = basis(f);
        let c = [0.0, 0.5, 0.0];
        let p = |dr: f64, du: f64| {
            let v = add(c, add(mul(r, dr), mul(u, du)));
            [v[0] as f32, v[1] as f32, v[2] as f32]
        };
        draw.unlit(true);
        let corners = [p(-1.0, 1.0), p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0)];
        let _ = draw.quad("sunnyevolution:entity/guardian_fireball", corners, [0.0, 0.0, 16.0, 16.0], 0xFFFFFF);
        let back = [corners[3], corners[2], corners[1], corners[0]];
        let _ = draw.quad("sunnyevolution:entity/guardian_fireball", back, [16.0, 0.0, 0.0, 16.0], 0xFFFFFF);
        draw.unlit(false);
        Ok(())
    }
}

// ---- The eclipse crystal block ---------------------------------------------------------------------------------------

/// Our own shard (14: a tall faceted, irregular, double-pointed shard about 1.2 wide, 1.3 deep and 5.1 tall, 2.7
/// below and 2.5 above the block centre): seven sides on three rings, fixed irregular radii.
fn shard() -> &'static Vec<([V; 4], [[f32; 2]; 4])> {
    static SHARD: OnceLock<Vec<([V; 4], [[f32; 2]; 4])>> = OnceLock::new();
    SHARD.get_or_init(|| {
        let n = 7;
        let rings: [(f64, f64); 3] = [(-1.4, 0.42), (0.1, 0.62), (1.3, 0.38)];
        let jitter = [1.0, 0.82, 1.08, 0.9, 1.12, 0.86, 0.97];
        let pt = |ring: usize, k: usize| -> V {
            let (y, r) = rings[ring];
            let a = 2.0 * PI * k as f64 / n as f64 + ring as f64 * 0.21;
            let rr = r * jitter[(k + ring * 2) % n];
            [rr * a.cos(), y, rr * a.sin() * 1.08]
        };
        let (bottom, top) = ([0.04, -2.7, -0.03], [-0.05, 2.5, 0.04]);
        let mut out = Vec::new();
        let uv = |u0: f32, v0: f32, u1: f32, v1: f32| [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
        for k in 0..n {
            let k1 = (k + 1) % n;
            let (u0, u1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            out.push(([pt(0, k), bottom, bottom, pt(0, k1)], uv(u0, 0.9, u1, 1.0)));
            out.push(([pt(1, k), pt(0, k), pt(0, k1), pt(1, k1)], uv(u0, 0.5, u1, 0.9)));
            out.push(([pt(2, k), pt(1, k), pt(1, k1), pt(2, k1)], uv(u0, 0.15, u1, 0.5)));
            out.push(([top, pt(2, k), pt(2, k1), top], uv(u0, 0.0, u1, 0.15)));
        }
        out
    })
}

fn shard_world(p: [i32; 3], t: f64, scale: f64) -> Vec<([V; 4], [[f32; 2]; 4])> {
    let c = [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
    let a = t / 180.0;
    let (s, co) = a.sin_cos();
    shard()
        .iter()
        .map(|(cs, uv)| {
            let w = cs.map(|v| {
                let v = mul(v, scale);
                add(c, [v[0] * co - v[2] * s, v[1], v[0] * s + v[2] * co])
            });
            (w, *uv)
        })
        .collect()
}

/// `block_entity_submit` of the eclipse crystal: noted for the pipelines; without them, the skin as plain quads.
pub(crate) fn render_crystal_block(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let defeated = get_b(event.entity.nbt(), "defeated");
    scene(|s| s.blocks.insert(event.pos, (Instant::now(), defeated)));
    if !defeated {
        PUPPETS_NEAR.store(true, Ordering::Relaxed);
    }
    if ready(host) {
        return;
    }
    let draw = &mut *event.draw;
    let t = draw.animation_time();
    let p = event.pos;
    let origin = [p[0] as f64, p[1] as f64, p[2] as f64];
    for (cs, uv) in shard_world(p, t, 1.0) {
        let local = cs.map(|v| {
            let l = sub(v, origin);
            [l[0] as f32, l[1] as f32, l[2] as f32]
        });
        let r = [uv[0][0] * 16.0, uv[0][1] * 16.0, uv[2][0] * 16.0, uv[2][1] * 16.0];
        let _ = draw.quad("sunnyevolution:block/eclipse_crystal", local, r, 0xFFFFFF);
        let back = [local[3], local[2], local[1], local[0]];
        let _ = draw.quad("sunnyevolution:block/eclipse_crystal", back, r, 0xFFFFFF);
    }
}

// ---- Field guide scenes ------------------------------------------------------------------------------------------------

/// A number from a guide scene's SNBT: GuideME stores whole numbers as ints and the rest as doubles.
fn guide_num(nbt: &Compound, key: &str, default: f64) -> f64 {
    match nbt.get(&j(key)) {
        Some(Tag::Int(v)) => *v as f64,
        Some(Tag::Byte(v)) => *v as f64,
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        _ => default,
    }
}

/// `block_entity_submit` of the eclipse crystal in a field guide scene (GuideME, `nbt='{guide:1,...}'`). A scene has
/// no world and no render pipelines, and its position is the scene's: nothing is read from the level or noted for
/// `prepare`, and the active look is drawn here, full-bright, with plain quads and model parts:
/// - `shard` (default 1): the turning crystal skin (the starfield under it is a pipeline; the skin is 0.94 opaque);
/// - `warden_crystal:1`: a warden crystal (the end crystal layout at 2 x, spinning and bobbing) standing with its feet
///   at `dx, dy, dz` blocks from this block's corner (default 0.5, 0, 0.5);
/// - `warden:1`: the Eclipse Warden in flight (wings beating, body level) with its feet at `dx, dy, dz`, turned `yaw`
///   degrees.
///
/// The shields (the ripple), beams and particles are pipelines or particles and are not drawn here.
pub(crate) fn render_guide_block(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt().clone();
    let draw = &mut *event.draw;
    let t = draw.animation_time();
    draw.set_light(0xF000F0);
    if guide_num(&nbt, "shard", 1.0) != 0.0 {
        for (cs, uv) in shard_world([0, 0, 0], t, 1.0) {
            let local = cs.map(|v| [v[0] as f32, v[1] as f32, v[2] as f32]);
            let r = [uv[0][0] * 16.0, uv[0][1] * 16.0, uv[2][0] * 16.0, uv[2][1] * 16.0];
            let _ = draw.quad("sunnyevolution:block/eclipse_crystal", local, r, 0xFFFFFF);
            let back = [local[3], local[2], local[1], local[0]];
            let _ = draw.quad("sunnyevolution:block/eclipse_crystal", back, r, 0xFFFFFF);
        }
    }
    let crystal = guide_num(&nbt, "warden_crystal", 0.0) != 0.0;
    let warden = guide_num(&nbt, "warden", 0.0) != 0.0;
    if !crystal && !warden {
        return;
    }
    bake(host);
    let Some(m) = models() else { return };
    let at = [guide_num(&nbt, "dx", 0.5) as f32, guide_num(&nbt, "dy", 0.0) as f32, guide_num(&nbt, "dz", 0.5) as f32];
    // The animation clock wrapped so f32 angles stay smooth (the spin repeats every 120 ticks).
    let age = t.rem_euclid(7200.0) as f32;
    if crystal {
        let mut part = m.crystal.clone();
        pose_crystal(&mut part, age);
        draw.push();
        draw.translate(at);
        draw.scale([2.0, 2.0, 2.0]);
        draw.translate([0.0, -0.5, 0.0]);
        let _ = draw.model_part(&part, "sunnyevolution:entity/warden_crystal", 0xFFFFFF);
        draw.pop();
    }
    if warden {
        let mut part = m.dragon.clone();
        // One wing beat a second; no flight history, so the neck, body and tail stay level.
        let flap = (t * 0.05).rem_euclid(1.0) as f32;
        let hist = History { flap, old_flap: flap, ..History::default() };
        let (base, _) = pose_dragon(&mut part, Some(&hist), 1.0, false);
        draw.push();
        draw.translate(at);
        draw.rotate_about([0.0, 1.0, 0.0], guide_num(&nbt, "yaw", 0.0) as f32, [0.0; 3]);
        apply_ops(draw, &base);
        let _ = draw.model_part(&part, "sunnyevolution:entity/chaos_guardian", 0xFFFFFF);
        draw.unlit(true);
        let _ = draw.model_part(&part, "minecraft:entity/enderdragon/dragon_eyes", 0xFFFFFF);
        draw.unlit(false);
        draw.pop();
    }
}

// ---- Pipelines -------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pipe {
    /// The crystal block's starfield: opaque.
    Starfield,
    /// The dying body: opaque with discard.
    Dissolve,
    /// Full-power crystal beams: `warden_crystal_beam`, opaque, black to white.
    BeamSolid,
    /// Partial beams and the charging beam: translucent white.
    BeamFade,
    /// The crystal block's skin over the starfield: translucent, alpha 0.94.
    Skin,
    /// The shield ripple: translucent.
    Ripple,
    /// The death rays: additive.
    Rays,
}

const PIPES: [Pipe; 7] = [Pipe::Starfield, Pipe::Dissolve, Pipe::BeamSolid, Pipe::BeamFade, Pipe::Skin, Pipe::Ripple, Pipe::Rays];

impl Pipe {
    fn id(self) -> &'static str {
        match self {
            Pipe::Starfield => "sunnyevolution:eclipse_starfield",
            Pipe::Dissolve => "sunnyevolution:warden_dissolve",
            Pipe::BeamSolid => "sunnyevolution:crystal_beam_solid",
            Pipe::BeamFade => "sunnyevolution:crystal_beam_fade",
            Pipe::Skin => "sunnyevolution:eclipse_crystal_skin",
            Pipe::Ripple => "sunnyevolution:warden_ripple",
            Pipe::Rays => "sunnyevolution:warden_rays",
        }
    }
    fn fragment(self) -> &'static str {
        match self {
            Pipe::Starfield => "sunnyevolution:core/eclipse_starfield",
            Pipe::Dissolve => "sunnyevolution:core/warden_dissolve",
            Pipe::BeamSolid | Pipe::BeamFade | Pipe::Skin => "sunnyevolution:core/fx_sprite",
            Pipe::Ripple => "sunnyevolution:core/warden_ripple",
            Pipe::Rays => "sunnyevolution:core/fx_colour",
        }
    }
    fn sprite(self) -> Option<&'static str> {
        match self {
            Pipe::Starfield => Some("sunnyevolution:block/fx/chaos_shader"),
            Pipe::Dissolve => Some("sunnyevolution:block/fx/chaos_guardian"),
            Pipe::BeamSolid | Pipe::BeamFade => Some("sunnyevolution:block/fx/warden_crystal_beam"),
            Pipe::Skin => Some("sunnyevolution:block/eclipse_crystal"),
            Pipe::Ripple | Pipe::Rays => None,
        }
    }
    fn blend(self) -> PipelineBlend {
        match self {
            Pipe::Starfield | Pipe::Dissolve | Pipe::BeamSolid => PipelineBlend::Opaque,
            Pipe::BeamFade | Pipe::Skin | Pipe::Ripple => PipelineBlend::Translucent,
            Pipe::Rays => PipelineBlend::Additive,
        }
    }
    fn opaque(self) -> bool {
        self.blend() == PipelineBlend::Opaque
    }
    fn stage(self, oit: bool) -> RenderLevelStage {
        if self.opaque() || oit { RenderLevelStage::AfterOpaqueFeatures } else { RenderLevelStage::AfterTranslucentBlocks }
    }
}

pub(crate) fn register_pipelines(event: &mut RegisterRenderPipelinesEvent<'_>) {
    for p in PIPES {
        let mut rp = RenderPipeline::new(ident(p.id()), ident(p.fragment()), p.blend(), WorldDepth::Tested)
            .vertex_shader(ident("minecraft:core/position_tex_color"))
            .cull(false)
            .optional();
        if p.opaque() {
            rp = rp.depth_write(true).define("OPAQUE");
        }
        if let Some(s) = p.sprite() {
            rp = rp.textured(PipelineTexture::Sprite(ident(s)));
        }
        event.register(rp);
    }
}

/// Shared, so a lookup per block entity per frame copies a pointer, not the map (perf budget).
static HANDLES: Mutex<Option<Arc<HashMap<Pipe, RenderPipelineRef>>>> = Mutex::new(None);

fn handles(host: &dyn ClientHost) -> Arc<HashMap<Pipe, RenderPipelineRef>> {
    let mut h = lock(&HANDLES);
    if h.is_none() {
        let assets = host.render_assets();
        *h = Some(Arc::new(PIPES.iter().filter_map(|&p| assets.render_pipeline(&ident(p.id())).ok().map(|r| (p, r))).collect()));
    }
    h.clone().unwrap_or_default()
}

/// Whether every pipeline is built, as last found (0 not looked up since the last `forget`, 1 yes, 2 no): the
/// renders ask once per block entity per frame, so the answer is kept (perf budget: no lock, no map copy).
static READY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn ready(host: &dyn ClientHost) -> bool {
    match READY.load(std::sync::atomic::Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let ok = handles(host).len() == PIPES.len();
            READY.store(if ok { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
            ok
        }
    }
}

/// `client_resources_reloaded`: pipelines and baked models are looked up again.
pub(crate) fn forget() {
    *lock(&HANDLES) = None;
    READY.store(0, std::sync::atomic::Ordering::Relaxed);
    *lock(&MODELS) = None;
}

fn q(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, p: Pipe, corners: [V; 4], uv: [[f32; 2]; 4], colour: u32) {
    out.entry(p).or_default().push(PipelineQuad::new(corners, uv, colour));
}

/// An 8-sided tube from `a` (radius `ra`) to `b` (radius `rb`), the beam texture repeating every 32 blocks and
/// scrolling `scroll` repeats; full power: opaque, black at `a` to white at `b`; else translucent white at `power`.
fn tube(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, a: V, b: V, ra: f64, rb: f64, scroll: f64, power: f64) {
    let d = sub(b, a);
    let l = len(d);
    if l < 1e-3 {
        return;
    }
    let (e1, e2) = basis(norm(d));
    let (v0, v1) = (scroll as f32, (scroll + l / 32.0) as f32);
    let full = power >= 1.0;
    let pipe = if full { Pipe::BeamSolid } else { Pipe::BeamFade };
    for k in 0..8 {
        let (t0, t1) = (2.0 * PI * k as f64 / 8.0, 2.0 * PI * (k + 1) as f64 / 8.0);
        let ring = |t: f64, r: f64| add(mul(e1, r * t.cos()), mul(e2, r * t.sin()));
        let corners = [add(a, ring(t0, ra)), add(b, ring(t0, rb)), add(b, ring(t1, rb)), add(a, ring(t1, ra))];
        let (u0, u1) = (k as f32 / 8.0, (k + 1) as f32 / 8.0);
        let uv = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
        if full {
            // The gradient: the quad's colour can't vary per vertex, so the tube is cut in 4 lengths of grey.
            for s in 0..4 {
                let (f0, f1) = (s as f64 / 4.0, (s + 1) as f64 / 4.0);
                let lerp = |x: V, y: V, f: f64| add(x, mul(sub(y, x), f));
                let cs = [lerp(corners[0], corners[1], f0), lerp(corners[0], corners[1], f1), lerp(corners[3], corners[2], f1), lerp(corners[3], corners[2], f0)];
                let vv = |f: f64| v0 + (v1 - v0) * f as f32;
                let g = (f0 + f1) / 2.0;
                q(out, pipe, cs, [[u0, vv(f0)], [u0, vv(f1)], [u1, vv(f1)], [u1, vv(f0)]], argb(1.0, g, g, g));
            }
        } else {
            q(out, pipe, corners, uv, argb(power.clamp(0.0, 1.0), 1.0, 1.0, 1.0));
        }
    }
}

fn ripple(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, faces: &[([V; 4], [[f32; 2]; 4])], cyan: bool, alpha: f64, t: f64, centre: V) {
    let colour = argb((alpha / 2.0).clamp(0.0, 1.0), if cyan { 1.0 } else { 0.0 }, 0.0, 0.0) & 0xFF_FF_00_00 | clock_bits(t / 20.0, 4096.0);
    for (cs, uv) in faces {
        // Inflated 1 % away from the body's centre (no "equal" depth test).
        let cs = cs.map(|v| add(centre, mul(sub(v, centre), 1.01)));
        q(out, Pipe::Ripple, cs, *uv, colour);
    }
}

/// `prepare_render_buffers`.
pub(crate) fn prepare(host: &dyn ClientHost, event: &mut PrepareRenderBuffersEvent<'_>) {
    let view = event.view;
    let t = view.animation_time;
    let cam = view.camera_position();
    let oit = view.improved_transparency;
    let now = Instant::now();
    let (wardens, crystals, blocks) = scene(|s| {
        s.batches.clear();
        BATCHED.store(false, Ordering::Relaxed);
        s.wardens.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
        s.crystals.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
        s.blocks.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
        (s.wardens.clone(), s.crystals.clone(), s.blocks.clone())
    });
    if wardens.is_empty() && crystals.is_empty() && blocks.is_empty() {
        return;
    }
    let handles = handles(host);
    if handles.is_empty() {
        return;
    }
    let mut out: HashMap<Pipe, Vec<PipelineQuad>> = HashMap::new();
    let (pulses, flicks, charges) = client(|c| (c.crystal_pulse.clone(), c.crystal_flick.clone(), c.charge_pulse.clone()));
    let scroll = (t * 0.01).rem_euclid(1.0);
    for (id, (_, w)) in &wardens {
        let l = &w.look;
        let death = look_of(l, lw::DEATH) as f64;
        let centre = add(w.pos, [0.0, 2.0, 0.0]);
        if death > 0.0 {
            let qd = death / 200.0;
            let colour = argb(qd, w.light, w.light, w.light);
            for (cs, uv) in &w.faces {
                q(&mut out, Pipe::Dissolve, *cs, *uv, colour);
            }
            rays(&mut out, w.rays_from, qd, *id);
            continue;
        }
        // Shield: cyan alpha 2 while immune, else red 1.5 x shield.
        let immune = look_of(l, lw::IMMUNE) > 0.5;
        let shield = look_of(l, lw::SHIELD) as f64;
        if immune || shield > 0.0 {
            ripple(&mut out, &w.faces, immune, if immune { 2.0 } else { 1.5 * shield }, t, centre);
        }
        // Healing beam: from 2 above the warden to the healer's centre, wide end at the crystal.
        let h = v3(l, lw::HEALER);
        if h.iter().all(|x| x.is_finite()) {
            tube(&mut out, add(w.pos, [0.0, 2.0, 0.0]), h, 0.15, 0.75, scroll, 1.0);
        }
        // Charge-up: the charging beam to the arena centre, flashing once per pulse.
        if let Some((at, life)) = charges.get(id) {
            let rem = (life - now.duration_since(*at).as_secs_f64() * 20.0).max(0.0);
            let a = (PI * rem / life.max(1.0)).sin();
            if a > 0.0 {
                let o = v3(l, lw::ORIGIN);
                let arena = add(o, [0.5, 0.5, 0.5]);
                tube(&mut out, add(w.pos, [0.0, 2.0, 0.0]), arena, 1.0, 0.1, -scroll, a.min(0.999));
            }
        }
    }
    for (id, (_, c)) in &crystals {
        let l = &c.look;
        let shield = look_of(l, lc::SHIELD) as f64;
        let unstable = look_of(l, lc::UNSTABLE) > 0.5;
        if shield > 0.0 {
            ripple(&mut out, &c.faces, false, 1.5 * shield, t, c.centre);
        }
        let arena = v3(l, lc::CENTRE);
        if look_of(l, lc::INVULNERABLE) > 0.5 {
            tube(&mut out, v3(l, lc::SPAWN_BEAM), c.centre, 0.15, 0.75, scroll, 1.0);
        } else if unstable {
            if let Some((_, at)) = flicks.get(id)
                && now.duration_since(*at) < Duration::from_millis(60)
            {
                tube(&mut out, arena, c.centre, 0.15, 0.75, scroll, 0.999);
            }
        } else if let Some((_, at)) = pulses.get(id) {
            let rem = 20.0 - now.duration_since(*at).as_secs_f64() * 20.0;
            if rem > 0.0 {
                tube(&mut out, arena, c.centre, 0.15, 0.75, scroll, (PI * rem / 20.0).sin().min(0.999));
            }
        }
    }
    for (p, (_, defeated)) in &blocks {
        let faces = shard_world(*p, t, 0.75 / 0.75);
        let c = [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
        let dist = len(sub(cam, c));
        let detail = (1.0 - (dist - 8.0) / 120.0).clamp(0.0, 1.0);
        let dir = |v: V| {
            let d = norm(sub(v, cam));
            (d[2].atan2(d[0]), d[1].clamp(-1.0, 1.0).asin())
        };
        let (lon_c, _) = dir(c);
        let star = argb(1.0, detail, 0.0, 0.0) & 0xFFFF_0000 | clock_bits(t / 20.0, 4096.0);
        for (cs, _) in &faces {
            let uv = cs.map(|v| {
                let (lon, lat) = dir(v);
                let mut d = lon - lon_c;
                while d > PI {
                    d -= 2.0 * PI;
                }
                while d < -PI {
                    d += 2.0 * PI;
                }
                [(lon_c + d) as f32, lat as f32]
            });
            q(&mut out, Pipe::Starfield, *cs, uv, star);
        }
        let skin = shard_world(*p, t, 1.006);
        for (cs, uv) in &skin {
            q(&mut out, Pipe::Skin, *cs, *uv, argb(0.94, 1.0, 1.0, 1.0));
        }
        if !defeated {
            let shell = shard_world(*p, t, 1.0);
            ripple(&mut out, &shell, false, 1.0, t, c);
        }
    }
    let mut stale = false;
    let mut batches = Vec::new();
    for p in PIPES {
        let (Some(quads), Some(&h)) = (out.get(&p), handles.get(&p)) else { continue };
        if quads.is_empty() {
            continue;
        }
        let stage = p.stage(oit);
        match event.context.pipeline_quads(stage, h, quads) {
            Ok(batch) => batches.push((stage, batch)),
            Err(PipelineDrawError::Pipeline(RenderPipelineError::Stale)) => stale = true,
            Err(_) => {}
        }
    }
    if !batches.is_empty() {
        BATCHED.store(true, Ordering::Relaxed);
        scene(|s| s.batches.extend(batches));
    }
    if stale {
        *lock(&HANDLES) = None;
        READY.store(0, Ordering::Relaxed);
    }
}

/// 14 "Light rays": (q + q^2) / 2 x 60 thin three-sided spikes in seeded directions, turning 90 degrees over the
/// animation; length 5-25 + 10 z, half width 1-3 + 2 z (z rises from 0 at q = 0.8 to 1); red at the centre with alpha
/// 1 - z, fading to nothing at the tips.
fn rays(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, from: V, qd: f64, seed: u32) {
    let n = ((qd + qd * qd) / 2.0 * 60.0) as usize;
    let z = ((qd - 0.8) / 0.2).clamp(0.0, 1.0);
    let turn = qd * PI / 2.0;
    let mut s = seed as u64 | 1;
    let mut r = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    for _ in 0..n {
        let (a, b, len_r, wid_r) = (r(), r(), r(), r());
        let th = 2.0 * PI * a + turn;
        let ph = (2.0 * b - 1.0).acos();
        let d = [ph.sin() * th.cos(), ph.cos(), ph.sin() * th.sin()];
        let l = 5.0 + 20.0 * len_r + 10.0 * z;
        let w = 1.0 + 2.0 * wid_r + 2.0 * z;
        let tip = add(from, mul(d, l));
        let (e1, e2) = basis(d);
        let centre = argb(1.0 - z, 1.0, 0.0, 0.0);
        let _ = centre;
        for k in 0..3 {
            let t0 = 2.0 * PI * k as f64 / 3.0;
            let t1 = 2.0 * PI * (k + 1) as f64 / 3.0;
            let p0 = add(from, add(mul(e1, w * 0.1 * t0.cos()), mul(e2, w * 0.1 * t0.sin())));
            let p1 = add(tip, add(mul(e1, w * t0.cos()), mul(e2, w * t0.sin())));
            let p2 = add(tip, add(mul(e1, w * t1.cos()), mul(e2, w * t1.sin())));
            // Two strips: the bright inner half and the fading outer half (colour is per quad).
            let mid = |x: V, y: V| add(x, mul(sub(y, x), 0.5));
            q(out, Pipe::Rays, [p0, mid(p0, p1), mid(p0, p2), p0], [[0.0; 2]; 4], argb((1.0 - z) * 0.9, 1.0, 0.0, 0.0));
            q(out, Pipe::Rays, [mid(p0, p1), p1, p2, mid(p0, p2)], [[0.0; 2]; 4], argb((1.0 - z) * 0.25, 1.0, 0.0, 0.3));
        }
    }
}

/// `render_level_stage`: this stage's batches.
pub(crate) fn draw(event: &mut RenderLevelStageEvent<'_>) {
    if !BATCHED.load(Ordering::Relaxed) {
        return;
    }
    let stage = event.stage;
    let mine: Vec<PreparedWorldDraw> = scene(|s| {
        let mut mine = Vec::new();
        s.batches.retain(|(st, b)| {
            if *st == stage {
                mine.push(*b);
                false
            } else {
                true
            }
        });
        if s.batches.is_empty() {
            BATCHED.store(false, Ordering::Relaxed);
        }
        mine
    });
    if mine.is_empty() {
        return;
    }
    if let Some(pass) = event.context.world_pass() {
        for b in mine {
            let _ = pass.draw(b);
        }
    }
}

// ---- Client tick: the looks, flight history, particles and sounds -------------------------------------------------

pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    bake(&*host);
    if host.is_paused() {
        return;
    }
    // Perf budget: the 320-block scan runs every tick only while puppets are known near (drawn, or found by the last
    // scan), else every 20 ticks; impact bursts still play the tick they arrive.
    let near = PUPPETS_NEAR.swap(false, Ordering::Relaxed) || client(|c| !c.seen.is_empty());
    let scan = IDLE_TICKS.fetch_add(1, Ordering::Relaxed) % 20 == 0 || near;
    if !scan && lock(&BURSTS).is_empty() {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let Some(me) = player.entity().position(&*host) else { return };
    let Some(level) = host.level(host.dimension()) else { return };
    let tick = client(|c| {
        c.tick += 1;
        c.tick
    });
    let mut seen = Vec::new();
    if scan {
        // Our puppets within 320 blocks.
        let mut found = Vec::new();
        let r = 320.0;
        let _ = level.visit_entities_in(&*host, [me[0] - r, me[1] - r, me[2] - r], [me[0] + r, me[1] + r, me[2] + r], &mut |e| {
            found.push(e);
            std::ops::ControlFlow::Continue(())
        });
        let keys = (entity_key_in(&WARDEN_KEY, &*host, super::warden::WARDEN), entity_key_in(&CRYSTAL_KEY, &*host, super::warden::CRYSTAL));
        for e in found {
            let k = match keys {
                (Some(wk), Some(ck)) => match e.kind(&*host) {
                    Some(t) if t == wk => 1,
                    Some(t) if t == ck => 2,
                    _ => continue,
                },
                _ => {
                    let Some(kind) = e.kind(&*host).and_then(|k| k.id(&*host)).map(|k| k.to_string()) else { continue };
                    match kind.as_str() {
                        super::warden::WARDEN => 1,
                        super::warden::CRYSTAL => 2,
                        _ => continue,
                    }
                }
            };
            let Some(pos) = e.position(&*host) else { continue };
            let look = super::warden::keys()
                .and_then(|keys| keys.look.get_existing(host, Holder::Entity(e.id()), |v| v.map(|l| l.0.clone())).ok().flatten())
                .unwrap_or_default();
            if k == 1 {
                let yaw = e.rotation(&*host).map_or(0.0, |r| r[0]);
                let stationary = look_of(&look, lw::STATIONARY) > 0.5;
                let mut g = lock(&HISTORY);
                let hs = g.get_or_insert_with(HashMap::new).entry(e.id()).or_default();
                hs.samples.push_front((pos[1], yaw));
                hs.samples.truncate(64);
                hs.old_flap = hs.flap;
                // Wing beats: a fixed pace while stationary, else faster when moving slowly (as the vanilla dragon).
                hs.flap += if stationary { 0.1 } else { 0.08 };
                hs.last = Some(Instant::now());
            }
            seen.push(Seen { id: e.id(), kind: k, pos, look });
        }
        if let Some(h) = lock(&HISTORY).as_mut().filter(|h| !h.is_empty()) {
            h.retain(|_, h| h.last.is_some_and(|t| t.elapsed() < Duration::from_secs(5)));
        }
    }
    let bursts = std::mem::take(&mut *lock(&BURSTS));
    for b in bursts {
        burst_particles(host, b);
    }
    if !scan {
        return;
    }
    for s in &seen {
        if s.kind == 1 {
            warden_effects(host, s, tick);
        } else {
            crystal_effects(s);
        }
    }
    laser_sound(host, &seen);
    client(|c| c.seen = seen);
}

fn warden_effects(host: &mut dyn ClientHost, s: &Seen, tick: u64) {
    let l = &s.look;
    let w = s.pos;
    let o = v3(l, lw::ORIGIN);
    let arena = add(o, [0.5, 0.5, 0.5]);
    // Charge pulses: a new pulse starts the charging beam and 32 spiral orbs.
    let seq = look_of(l, lw::PULSE_SEQ);
    let fresh = client(|c| {
        let last = c.pulse_seq.insert(s.id, (seq, look_of(l, lw::PULSE_LIFE)));
        last.is_some_and(|(q, _)| q != seq)
    });
    if fresh {
        let life = look_of(l, lw::PULSE_LIFE).max(1.0) as f64;
        client(|c| c.charge_pulse.insert(s.id, (Instant::now(), life)));
        for k in 0..32 {
            let f = WFx { kind: 0, from: arena, to: add(w, [0.0, 2.0, 0.0]), vel: [0.0; 3], life: (4.0 * life) as i32,
                          angle: 2.0 * PI * k as f64 / 32.0, size: 0.15 * 5.0, colour: argb(1.0, 0.75, 0.0, 0.0) };
            spawn(host, ORB.get(), f, arena);
        }
    }
    let g = look_of(l, lw::CHARGE) as f64;
    // Trap clouds: 4 a tick, 95-125 blocks out and 8-40 below the warden, drifting in.
    if look_of(l, lw::TRAP) > 0.5 {
        for _ in 0..4 {
            let a = rnd() * 2.0 * PI;
            let d = 95.0 + rnd() * 30.0;
            let at = add(w, [d * a.cos(), -(8.0 + rnd() * 32.0), d * a.sin()]);
            let inward = mul(norm(sub([w[0], at[1], w[2]], at)), (1.0 + rnd()) * g);
            let c = 0.7 + rnd() * 0.3;
            let f = WFx { kind: 1, from: at, to: at, vel: inward, life: 18 + (rnd() * 48.0) as i32, angle: 0.0,
                          size: (0.15 * 10.0 * 1.875 * (0.75 + rnd() * 0.5)) as f32 * 1.4, colour: argb(0.9, c, c, c) };
            spawn(host, CLOUD.get(), f, at);
        }
    }
    // Flight-denial haze: 2 purple clouds a tick within 95 blocks and 0-35 below (only near the warden).
    if look_of(l, lw::HAZE) > 0.5 {
        for _ in 0..2 {
            let a = rnd() * 2.0 * PI;
            let d = rnd() * 95.0;
            let at = add(w, [d * a.cos(), -rnd() * 35.0, d * a.sin()]);
            let k = 0.7 + rnd() * 0.3;
            let f = WFx { kind: 2, from: at, to: at, vel: [0.0; 3], life: 40, angle: 0.0,
                          size: (0.15 * 5.0 * 1.875 * (0.67 + rnd() * 0.66)) as f32 * 1.3, colour: argb(0.6, 0.5 * k, 0.0, k) };
            spawn(host, CLOUD.get(), f, at);
        }
    }
    // Laser: one spark every 2 blocks along the line, shifted up to 1 block; red, or red to cyan-white in the
    // secondary.
    let pw = look_of(l, lw::LASER_W) as f64;
    if pw >= 0.0 {
        let from = v3(l, lw::LASER);
        let to = v3(l, lw::LASER + 3);
        let d = sub(to, from);
        let length = len(d);
        let x = (pw - 1.0).clamp(0.0, 1.0);
        let colour = if pw <= 1.0 { argb(1.0, 1.0, 0.0, 0.0) } else { argb(1.0, 1.0 - x, x, x) };
        let size = (0.15 * pw.min(1.0) * 4.0).max(0.05) as f32;
        let n = (length / 2.0) as usize;
        for i in 0..=n {
            let t = ((i as f64 * 2.0 + rnd()) / length.max(1e-3)).min(1.0);
            let at = add(from, mul(d, t));
            let f = WFx { kind: 3, from: at, to: at, vel: [0.0; 3], life: 2 + (rnd() * 2.0) as i32, angle: 0.0, size, colour };
            spawn(host, SPARK.get(), f, at);
        }
    }
    let _ = tick;
}

fn crystal_effects(s: &Seen) {
    let l = &s.look;
    let pulse = look_of(l, lc::PULSE_SEQ);
    let flick = look_of(l, lc::FLICKER_SEQ);
    client(|c| {
        let p = c.crystal_pulse.entry(s.id).or_insert((pulse, Instant::now() - Duration::from_secs(9)));
        if p.0 != pulse {
            *p = (pulse, Instant::now());
        }
        let f = c.crystal_flick.entry(s.id).or_insert((flick, Instant::now() - Duration::from_secs(9)));
        if f.0 != flick {
            *f = (flick, Instant::now());
        }
    });
}

/// The beam loops (14 "Laser beam phase"): the first at pitch 0.5 + B from the moment the charge is full, the second
/// at 1.5 + X / 2 during the secondary; volume 100; both stop with the phase.
fn laser_sound(host: &mut dyn ClientHost, seen: &[Seen]) {
    let w = seen.iter().find(|s| s.kind == 1 && look_of(&s.look, lw::BEAM_B) >= 0.0);
    let mut hum = client(|c| c.hum.take());
    let stop = |host: &dyn ClientHost, h: (SoundRef, Option<SoundRef>, u32)| {
        let _ = h.0.stop(host);
        if let Some(b) = h.1 {
            let _ = b.stop(host);
        }
    };
    match w {
        None => {
            if let Some(h) = hum.take() {
                stop(&*host, h);
            }
        }
        Some(s) => {
            let b = look_of(&s.look, lw::BEAM_B);
            let x = look_of(&s.look, lw::BEAM_X);
            if hum.as_ref().is_some_and(|h| h.2 != s.id)
                && let Some(h) = hum.take()
            {
                stop(&*host, h);
            }
            if hum.is_none() {
                let one = SoundPlay::at("sunnyevolution:beam", SoundSource::Hostile, s.pos).looping(0).with_volume(100.0).with_pitch(0.5 + b);
                if let Some(a) = host.play_local_sound(&one, 0) {
                    hum = Some((a, None, s.id));
                }
            }
            if let Some(h) = hum.as_mut() {
                let _ = h.0.set_pitch(&*host, 0.5 + b);
                if x >= 0.0 {
                    match &h.1 {
                        Some(two) => {
                            let _ = two.set_pitch(&*host, 1.5 + x / 2.0);
                        }
                        None => {
                            let two = SoundPlay::at("sunnyevolution:beam", SoundSource::Hostile, s.pos).looping(0).with_volume(100.0).with_pitch(1.5 + x / 2.0);
                            h.1 = host.play_local_sound(&two, 0);
                        }
                    }
                }
            }
        }
    }
    client(|c| c.hum = hum);
}

// ---- The boss bar ---------------------------------------------------------------------------------------------------

/// `customize_boss_event_progress`: our bar leaves room under it for the shield strip and the crystal counter.
pub(crate) fn boss_bar(bar: &ClientBossBar, x: i32, y: i32, increment: &mut i32) {
    if bar.name != Text::translate("entity.sunnyevolution.eclipse_warden", Vec::new()) {
        return;
    }
    *increment += 8;
    client(|c| c.bars.push([x, y]));
}

/// `render_gui_post`: the shield strip under each warden bar (cyan while immune, red otherwise, with moving ripple
/// lines, hidden right of the shield fraction) and a small spinning crystal with "xN" for the crystals left.
pub(crate) fn hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let hud = client(|c| {
        if c.bars.is_empty() {
            return None;
        }
        let bars = std::mem::take(&mut c.bars);
        let look = &c.seen.iter().find(|s| s.kind == 1)?.look;
        Some((
            bars,
            look_of(look, lw::SHIELD).clamp(0.0, 1.0),
            look_of(look, lw::IMMUNE) > 0.5,
            look_of(look, lw::CRYSTALS) as i32,
        ))
    });
    let Some((bars, shield, immune, crystals)) = hud else { return };
    let t = host.level(host.dimension()).and_then(|lv| lv.game_time(host)).unwrap_or(0) as f64;
    for [x, y] in bars {
        let (x, y) = (x as f32, y as f32 + 6.0);
        let (r, g, b) = if immune { (0.0, 1.0, 1.0) } else { (1.0, 0.0, 0.0) };
        draw.fill([x, y, 182.0, 3.0], 0x8010_0010);
        let wpx = 182.0 * shield;
        if wpx > 0.0 {
            draw.fill([x, y, wpx, 3.0], argb(0.45, r, g, b));
            // Ripple lines sweeping along the strip, every 2 s, period 6 s.
            for k in 0..3 {
                let s = ((t / 20.0 + 2.0 * k as f64) % 6.0) / 6.0;
                let px = x + 182.0 * s as f32;
                if px < x + wpx - 2.0 {
                    draw.fill([px, y, 2.0, 3.0], argb(0.9, r, g, b));
                }
            }
        }
        if crystals > 0 {
            let cx = x + 182.0 + 6.0;
            let cy = y - 6.0;
            let spin = (t * 0.15).sin().abs() as f32;
            let half = 3.0 * spin.max(0.2);
            draw.quad([[cx - half, cy + 4.0], [cx, cy], [cx + half, cy + 4.0], [cx, cy + 8.0]], 0xFFD0_2030);
            draw.text(&format!("x{crystals}"), [cx + 5.0, cy], 0xFFE0_E0E0, true);
        }
    }
}
