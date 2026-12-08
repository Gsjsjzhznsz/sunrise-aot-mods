//! The M3 devices' looks (14-visuals "M3 blocks"): the spark particle (`sunnyevolution:device_spark`, the copied
//! `spark_0..7` sprites played through over its life, tinted, full-bright), the entity sensor's head and sparks, the
//! signal dial's knob, the charging station's items on its faces and the rain sensor's redstone dust.
//!
//! Block entity renders note what they drew; the client tick turns the sensor heads and spawns the sparks for the
//! devices noted in the last few ticks, so only devices in view make particles.

use super::util::*;
use super::vault_fx::V;
use crate::logic::devices::SensorTier;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// One spark (14 "Spark"): it moves by `vel` each tick and gains `rise` upward speed per tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spark {
    pub vel: V,
    pub rise: f64,
    pub life: i32,
    /// Billboard half width in blocks.
    pub size: f32,
    /// 0xAARRGGBB.
    pub colour: u32,
}

static SPARK: OnceLock<ParticleType<Spark>> = OnceLock::new();
static DUST: OnceLock<ParticleKey> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let ty = r.register_particle_type::<Spark>(
        "device_spark",
        true,
        ParticleMapCodec::new(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
        ParticleStreamCodec::mapped::<()>(|_, _| Err("client-only particle".into()), |_, _| Err("client-only particle".into())),
    );
    let _ = SPARK.set(ty);
    let _ = DUST.set(r.particle_key("minecraft:dust"));
}

pub(crate) fn register_providers(event: &mut RegisterParticleProvidersEvent<'_>) {
    if let Some(ty) = SPARK.get() {
        event.providers.register_sprite_set(*ty, |sprites| SparkProvider { frames: sprites.frame_count() });
    }
}

struct SparkProvider {
    frames: usize,
}

impl ParticleProvider<Spark> for SparkProvider {
    fn create_particle(&self, spawn: &mut ParticleSpawn<'_, Spark>, p: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        let o = *spawn.options;
        p.set_lifetime(o.life.max(1));
        p.set_has_physics(false);
        p.set_gravity(0.0);
        p.set_friction(1.0);
        p.set_size(o.size);
        let c = o.colour;
        p.set_rgba([(c >> 16 & 0xFF) as f32 / 255.0, (c >> 8 & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0, (c >> 24) as f32 / 255.0]);
        p.set_sprite_index(0);
        Some(Box::new(SparkParticle { o, vel: o.vel, frames: self.frames.max(1) }))
    }
}

struct SparkParticle {
    o: Spark,
    vel: V,
    frames: usize,
}

impl CustomParticle for SparkParticle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _level: &dyn ParticleLevelView) {
        if !p.advance_age() {
            return;
        }
        let at = p.position();
        p.set_position([at[0] + self.vel[0], at[1] + self.vel[1], at[2] + self.vel[2]]);
        self.vel[1] += self.o.rise;
        let a = p.age() as f64 / self.o.life.max(1) as f64;
        p.set_sprite_index(((a * self.frames as f64) as usize).min(self.frames - 1));
    }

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
        q.light_coords = 0x00F0_00F0;
        out.add(q);
    }
}

static RNG: Mutex<u64> = Mutex::new(0x51A7_C0DE_0BAD_F00D);

/// Uniform 0..1.
pub(crate) fn rnd() -> f64 {
    let mut s = RNG.lock().unwrap_or_else(|e| e.into_inner());
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// Spawn one spark at `at`: tint rgb (0..255), spark `scale` (width 0.4 (r + 0.1) x scale, r random), random
/// horizontal drift up to `drift` per tick, upward speed `up`, rising `rise`, `life` ticks (None: 30 + 0..9).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spark(host: &mut dyn ClientHost, at: V, rgb: [u8; 3], scale: f64, drift: f64, up: f64, rise: f64, life: Option<i32>) {
    let Some(ty) = SPARK.get().copied() else { return };
    let width = 0.4 * (rnd() + 0.1) * scale;
    let vel = [(rnd() - 0.5) * 2.0 * drift, up, (rnd() - 0.5) * 2.0 * drift];
    let colour = 0xFF00_0000 | (rgb[0] as u32) << 16 | (rgb[1] as u32) << 8 | rgb[2] as u32;
    let fx = Spark { vel, rise, life: life.unwrap_or(30 + (rnd() * 10.0) as i32), size: (width / 2.0) as f32, colour };
    let _ = host.add_particle(&ty.options(fx), at, [0.0; 3]);
}

/// A spark with a given velocity (the sky controller's blown and burst sparks).
pub(crate) fn spark_vel(host: &mut dyn ClientHost, at: V, rgb: [u8; 3], width: f64, vel: V, rise: f64, life: i32) {
    let Some(ty) = SPARK.get().copied() else { return };
    let colour = 0xFF00_0000 | (rgb[0] as u32) << 16 | (rgb[1] as u32) << 8 | rgb[2] as u32;
    let fx = Spark { vel, rise, life, size: (width / 2.0).max(0.005) as f32, colour };
    let _ = host.add_particle(&ty.options(fx), at, [0.0; 3]);
}

// ---- Notes from the renders ------------------------------------------------------------------------------------

/// What a render noted about a device in view: the game time it was drawn and its kind.
/// The sensor's fields are shared, so the tick reads them without copying every note (perf budget).
#[derive(Clone)]
struct Note {
    seen: i64,
    sensor: Option<(SensorTier, i32, Arc<Compound>)>,
}

static NOTES: Mutex<Option<HashMap<[i32; 3], Note>>> = Mutex::new(None);

/// A sensor head's angles: (yaw, pitch) now and one tick before, in degrees.
static HEADS: Mutex<Option<HashMap<[i32; 3], ([f64; 2], [f64; 2])>>> = Mutex::new(None);

/// A sensor drawn this frame; its fields are copied only when they changed (perf budget).
fn note_sensor(p: [i32; 3], seen: i64, tier: SensorTier, range: i32, nbt: &Compound) {
    let mut g = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    let kept = m.get(&p).and_then(|n| n.sensor.as_ref()).filter(|s| *s.2 == *nbt).map(|s| s.2.clone());
    let fields = kept.unwrap_or_else(|| Arc::new(nbt.clone()));
    m.insert(p, Note { seen, sensor: Some((tier, range, fields)) });
}

/// Call from `Hooks::client_tick_post`: turn the heads, spawn the sparks of the noted devices.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    if host.is_paused() {
        return;
    }
    // No device drawn lately: nothing to tick, and no head to keep (perf budget: no level lookup).
    if NOTES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|m| m.is_empty()) {
        if let Some(h) = HEADS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            h.clear();
        }
        return;
    }
    let Some(level) = host.level(host.dimension()) else { return };
    let now = level.game_time(&*host).unwrap_or(0);
    let notes: Vec<([i32; 3], SensorTier, i32, Arc<Compound>)> = {
        let mut g = NOTES.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        m.retain(|_, n| now - n.seen <= 3);
        m.iter().filter_map(|(k, v)| v.sensor.as_ref().map(|(t, r, f)| (*k, *t, *r, f.clone()))).collect()
    };
    for (p, tier, range, filter) in notes {
        sensor_tick(host, level, p, tier, range, &filter);
    }
    let alive: Vec<[i32; 3]> = NOTES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|m| m.keys().copied().collect()).unwrap_or_default();
    if let Some(h) = HEADS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        h.retain(|k, _| alive.contains(k));
    }
}

/// The head (client, every tick, same filter and range as the block): toward the eyes of the nearest matching
/// entity, 20 % of the remaining yaw and pitch per tick (the short way round); with nothing in range it sweeps (yaw
/// + 1.15 per tick, pitch back toward level by 1.15). Then the two sparks.
fn sensor_tick(host: &mut dyn ClientHost, level: LevelRef, p: [i32; 3], tier: SensorTier, range: i32, nbt: &Compound) {
    let filter = super::machines::filter_of(nbt);
    let head = [p[0] as f64 + 0.5, p[1] as f64 + 0.73, p[2] as f64 + 0.5];
    let found = super::devices::matching_entities(&*host, level, pos(p), range.max(1), tier, &filter);
    let mut best: Option<(f64, V)> = None;
    for e in found {
        let Some(eye) = e.eye_position(&*host) else { continue };
        let d = (eye[0] - head[0]).powi(2) + (eye[1] - head[1]).powi(2) + (eye[2] - head[2]).powi(2);
        if best.is_none_or(|(b, _)| d < b) {
            best = Some((d, eye));
        }
    }
    {
        let mut g = HEADS.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        let (cur, _) = *m.get(&p).unwrap_or(&([0.0, 0.0], [0.0, 0.0]));
        let mut next = cur;
        match best {
            Some((_, eye)) => {
                let d = [eye[0] - head[0], eye[1] - head[1], eye[2] - head[2]];
                let yaw = (-d[0]).atan2(d[2]).to_degrees();
                let pitch = (-d[1]).atan2((d[0] * d[0] + d[2] * d[2]).sqrt()).to_degrees();
                let dy = (yaw - cur[0] + 540.0).rem_euclid(360.0) - 180.0;
                next[0] = cur[0] + dy * 0.2;
                next[1] = cur[1] + (pitch - cur[1]) * 0.2;
            }
            None => {
                next[0] = cur[0] + 1.15;
                next[1] = if cur[1].abs() <= 1.15 { 0.0 } else { cur[1] - 1.15 * cur[1].signum() };
            }
        }
        next[0] = next[0].rem_euclid(360.0);
        m.insert(p, (next, cur));
    }
    let base = [p[0] as f64, p[1] as f64, p[2] as f64];
    let j = |k: f64| (rnd() - 0.5) * 2.0 * k;
    spark(host, [base[0] + 0.5 + j(0.05), base[1] + 0.9 + j(0.05), base[2] + 0.5 + j(0.05)], [0, 255, 255], 0.15, 0.02, 0.0, 0.005, None);
    let cx = if rnd() < 0.5 { 0.14 } else { 0.86 };
    let cz = if rnd() < 0.5 { 0.14 } else { 0.86 };
    let rgb = if tier == SensorTier::Advanced { [255, 178, 0] } else { [76, 0, 255] };
    spark(host, [base[0] + cx, base[1] + 0.17, base[2] + cz], rgb, 0.15, 0.002, 0.0, 0.005, None);
}

// ---- Renders -------------------------------------------------------------------------------------------------------

/// The sensor: its plate is the block model; the head (our own eye-like lens) sits at 0.73, scale 0.35 (basic) or
/// 0.5 (advanced), turned by yaw then pitch.
pub(crate) fn render_sensor(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // The turning head and its sparks are small details: beyond `DETAIL_DISTANCE` neither is drawn nor noted (the head
    // stays where it was until the sensor is near again).
    if far(&*event.draw, event.pos, DETAIL_DISTANCE) {
        return;
    }
    let advanced = event.block == super::devices::ADVANCED_SENSOR;
    let tier = if advanced { SensorTier::Advanced } else { SensorTier::Basic };
    let nbt = event.entity.nbt();
    let range = get_i(nbt, "range", 10);
    let seen = event.draw.game_time();
    note_sensor(event.pos, seen, tier, range, nbt);
    let (now, before) = HEADS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&event.pos).copied()).unwrap_or(([0.0; 2], [0.0; 2]));
    let t = event.draw.partial() as f64;
    let dy = (now[0] - before[0] + 540.0).rem_euclid(360.0) - 180.0;
    let yaw = before[0] + dy * t;
    let pitch = before[1] + (now[1] - before[1]) * t;
    let sprite = if advanced { "sunnyevolution:block/advanced_entity_sensor" } else { "sunnyevolution:block/entity_sensor" };
    let scale = if advanced { 0.5 } else { 0.35 };
    let draw = &mut *event.draw;
    let _ = host;
    draw.push();
    draw.level_light();
    draw.translate([0.5, 0.73, 0.5]);
    draw.rotate_about([0.0, 1.0, 0.0], -yaw as f32, [0.0, 0.0, 0.0]);
    draw.rotate_about([1.0, 0.0, 0.0], pitch as f32, [0.0, 0.0, 0.0]);
    draw.scale([scale, scale, scale]);
    // The body: dark casing; the lens on the front (+z): the iris, then the pupil, then a glint.
    let body = |uv: [f32; 4]| Some(CubeFace::new(sprite).with_uv(uv));
    let dark = [1.0, 1.0, 11.0, 11.0];
    let _ = draw.cube([-4.0, -4.0, -4.0], [4.0, 4.0, 4.0], [body(dark), body(dark), body(dark), body([4.0, 12.0, 8.0, 16.0]), body(dark), body(dark)], 0xFFFFFF);
    // The lens ring and pupil stand out from the front face.
    let _ = draw.cube([-3.0, -3.0, 4.0], [3.0, 3.0, 4.6], [body([0.0, 12.0, 4.0, 16.0]), body([0.0, 12.0, 4.0, 16.0]), None, body([4.0, 12.0, 8.0, 16.0]), body([0.0, 12.0, 4.0, 16.0]), body([0.0, 12.0, 4.0, 16.0])], 0xFFFFFF);
    draw.set_light(0xF000F0);
    let _ = draw.cube([-1.2, -1.2, 4.6], [1.2, 1.2, 5.0], [None, None, None, body([8.0, 12.0, 12.0, 16.0]), None, None], 0xFFFFFF);
    draw.pop();
}

/// The charging station: each side face shows its holder's item flat on that face, like an item frame's, slightly in
/// front of the face.
pub(crate) fn render_charger(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // Four empty holders (or none sent yet): nothing to draw, and the empty draw is kept, so the engine stops calling
    // here until the holders' data (`held`) changes (perf budget).
    let Some(list @ Tag::List(l)) = tag(event.entity.nbt(), "held") else {
        keep_world(event);
        return;
    };
    if l.iter().all(|t| matches!(t, Tag::Compound(c) if c.is_empty())) {
        keep_world(event);
        return;
    }
    let held = charger_stacks(host, event.pos, list);
    let draw = &mut *event.draw;
    draw.level_light();
    // N, E, S, W: the face's outward normal and the item frame turn (180 - the face's yaw).
    let faces: [([f32; 3], f32); 4] = [([0.0, 0.0, -1.0], 0.0), ([1.0, 0.0, 0.0], -90.0), ([0.0, 0.0, 1.0], 180.0), ([-1.0, 0.0, 0.0], 90.0)];
    for (i, s) in held.iter().enumerate().take(4) {
        let Some(s) = s else { continue };
        let (n, turn) = faces[i];
        let out = 0.5 - 0.5 / 16.0 + 0.02;
        draw.push();
        draw.translate([0.5 + n[0] * out, 0.5, 0.5 + n[2] * out]);
        draw.rotate_about([0.0, 1.0, 0.0], turn, [0.0, 0.0, 0.0]);
        draw.scale([0.5, 0.5, 0.5]);
        let _ = draw.item(s, ItemDisplayContext::Fixed, None, i as i32);
        draw.pop();
    }
}

/// The holders' stacks of each charging station, decoded once per change of its `held` list (perf budget: no stack
/// decode per frame).
static HELD: Mutex<Option<HashMap<[i32; 3], (Tag, Arc<Vec<Option<ItemStack>>>)>>> = Mutex::new(None);

fn charger_stacks(host: &dyn ClientHost, at: [i32; 3], list: &Tag) -> Arc<Vec<Option<ItemStack>>> {
    let mut g = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some((t, s)) = m.get(&at)
        && t == list
    {
        return s.clone();
    }
    let Tag::List(l) = list else { return Arc::new(Vec::new()) };
    let stacks: Arc<Vec<Option<ItemStack>>> =
        Arc::new(l.iter().map(|t| match t { Tag::Compound(c) => super::devices::stack_from_kept(host, c), _ => None }).collect());
    if m.len() > 4096 {
        m.clear();
    }
    m.insert(at, (list.clone(), stacks.clone()));
    stacks
}

/// The rain sensor while active: redstone dust at one of its four plate corners, drifting up.
pub(crate) fn rain_dust(host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
    let on = state_text(&*host, event.state).is_some_and(|s| s.contains("active=true"));
    let Some(key) = DUST.get().copied() else { return };
    if !on {
        return;
    }
    let x = if event.random.next_int() & 1 == 0 { 0.1875 } else { 0.8125 };
    let z = if event.random.next_int() & 2 == 0 { 0.1875 } else { 0.8125 };
    let at = [event.pos.x as f64 + x, event.pos.y as f64 + 0.0625, event.pos.z as f64 + z];
    let _ = host.add_particle(&ParticleOptions::dust(key, [1.0, 0.0, 0.0], 1.0), at, [0.0, 0.0625, 0.0]);
}
