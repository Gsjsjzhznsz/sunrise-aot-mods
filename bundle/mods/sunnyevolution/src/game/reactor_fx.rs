//! The stellar reactor's looks (14-visuals "Stellar reactor"): the core star and its containment shell, the beams
//! between the components and the core, the stabilizer's rotors and focus ring and the injector's emitters, the
//! small core view in the screen, the core's sound and its push on players, and the final explosion (fireball,
//! shock rings, blast domes, ground haze, screen flash).
//!
//! The core, shell, beams and explosion are our own shaders (`tools/static/shaders/core/rx_*.fsh`) drawn through mod
//! render pipelines, as `vault_fx` does: the core's block entity render notes what to draw, `prepare` builds the
//! quads, `draw` hands them to the world pass. If a pipeline cannot be built, the block entity render draws
//! textured spheres instead. The components' moving parts are drawn by their own block entity renders.

use super::reactor::comps_from;
use super::util::*;
use crate::logic::reactor::{self as rx, Part, State};
use crate::logic::{Dir, Pos};
use mod_api::*;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type V = [f64; 3];

/// How long a note stays drawn without its block entity render renewing it.
const FRESH: Duration = Duration::from_millis(150);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- Pipelines -------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pipe {
    Core,
    Shell,
    BeamExtract,
    BeamInjector,
    BeamField,
    Haze,
    Fire,
    Ring,
}

const PIPES: [Pipe; 8] = [Pipe::Core, Pipe::Shell, Pipe::BeamExtract, Pipe::BeamInjector, Pipe::BeamField, Pipe::Haze, Pipe::Fire, Pipe::Ring];

impl Pipe {
    fn id(self) -> &'static str {
        match self {
            Pipe::Core => "sunnyevolution:reactor_core",
            Pipe::Shell => "sunnyevolution:reactor_shell",
            Pipe::BeamExtract => "sunnyevolution:reactor_beam_extract",
            Pipe::BeamInjector => "sunnyevolution:reactor_beam_injector",
            Pipe::BeamField => "sunnyevolution:reactor_beam_field",
            Pipe::Haze => "sunnyevolution:reactor_blast_haze",
            Pipe::Fire => "sunnyevolution:reactor_blast_fire",
            Pipe::Ring => "sunnyevolution:reactor_blast_ring",
        }
    }
    fn fragment(self) -> &'static str {
        match self {
            Pipe::Core => "sunnyevolution:core/rx_core",
            Pipe::Shell => "sunnyevolution:core/rx_shell",
            Pipe::BeamExtract | Pipe::BeamInjector | Pipe::BeamField => "sunnyevolution:core/rx_beam",
            Pipe::Haze | Pipe::Fire | Pipe::Ring => "sunnyevolution:core/rx_blast",
        }
    }
    fn kind(self) -> Option<&'static str> {
        match self {
            Pipe::BeamInjector | Pipe::Fire => Some("0"),
            Pipe::BeamField | Pipe::Ring => Some("1"),
            Pipe::BeamExtract | Pipe::Haze => Some("2"),
            _ => None,
        }
    }
    fn opaque(self) -> bool {
        self == Pipe::Core
    }
    /// The fireball, rings and domes are seen through terrain (14-visuals).
    fn through_walls(self) -> bool {
        matches!(self, Pipe::Fire | Pipe::Ring)
    }
    fn stage(self, improved_transparency: bool) -> RenderLevelStage {
        if self.opaque() || improved_transparency {
            RenderLevelStage::AfterOpaqueFeatures
        } else {
            RenderLevelStage::AfterTranslucentBlocks
        }
    }
}

pub(crate) fn register_pipelines(event: &mut RegisterRenderPipelinesEvent<'_>) {
    for p in PIPES {
        let blend = if p.opaque() { PipelineBlend::Opaque } else { PipelineBlend::Translucent };
        let depth = if p.through_walls() { WorldDepth::ThroughWalls } else { WorldDepth::Tested };
        let mut rp = RenderPipeline::new(ident(p.id()), ident(p.fragment()), blend, depth)
            .vertex_shader(ident("minecraft:core/position_tex_color"))
            .cull(false)
            .optional();
        if p.opaque() {
            rp = rp.depth_write(true).define("OPAQUE");
        }
        if let Some(k) = p.kind() {
            rp = rp.define_value("KIND", k);
        }
        event.register(rp);
    }
}

/// Shared, so the lookup per block entity per frame copies a pointer, not the map (perf budget).
static HANDLES: Mutex<Option<Arc<HashMap<Pipe, RenderPipelineRef>>>> = Mutex::new(None);

fn handles(host: &dyn ClientHost) -> Arc<HashMap<Pipe, RenderPipelineRef>> {
    let mut h = lock(&HANDLES);
    if h.is_none() {
        let assets = host.render_assets();
        *h = Some(Arc::new(PIPES.iter().filter_map(|&p| assets.render_pipeline(&ident(p.id())).ok().map(|r| (p, r))).collect()));
    }
    h.clone().unwrap_or_default()
}

pub(crate) fn forget() {
    *lock(&HANDLES) = None;
    READY.store(0, std::sync::atomic::Ordering::Relaxed);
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

/// Set when a pipeline draw is refused (other than a stale pipeline): the block entity renders draw the textured
/// spheres from then on, and the refusal is logged once.
static PIPES_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn pipes_failed() -> bool {
    PIPES_FAILED.load(std::sync::atomic::Ordering::Relaxed)
}

fn pipe_refused(why: &str) {
    if !PIPES_FAILED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        diag(&format!("Sunny Evolution: reactor pipeline draw refused ({why}); drawing textured spheres instead"));
    }
}

// ---- What the client knows about each core (from the block entity's update tag) ---------------------------------

#[derive(Clone, Debug)]
pub(crate) struct CoreNote {
    pub state: State,
    pub temp: f64,
    pub total: f64,
    pub field: f64,
    pub has_field: bool,
    pub sat: f64,
    pub comps: Vec<(Pos, Part, Dir)>,
}

impl CoreNote {
    fn of(nbt: &Compound) -> CoreNote {
        let max_field = get_f(nbt, "max_field", 0.0);
        let max_sat = get_l(nbt, "max_sat", 0);
        CoreNote {
            state: State::from_name(&get_s(nbt, "state")).unwrap_or(State::Invalid),
            temp: get_f(nbt, "temp", 20.0),
            total: get_f(nbt, "fuel", 0.0) + get_f(nbt, "conv", 0.0),
            field: if max_field > 0.0 { (get_f(nbt, "shown_field", 0.0) / max_field).clamp(0.0, 1.0) } else { 0.0 },
            has_field: max_field > 0.0,
            sat: if max_sat > 0 { (get_l(nbt, "sat", 0) as f64 / max_sat as f64).clamp(0.0, 1.0) } else { 0.0 },
            comps: comps_from(&get_ints(nbt, "comps")),
        }
    }
    pub fn diameter(&self) -> f64 {
        rx::core_diameter(self.total, self.temp)
    }
    /// The animation speed factor: 0 when cold or with no field, full from 1020 degrees.
    fn speed(&self) -> f64 {
        if !self.has_field { 0.0 } else { ((self.temp - 20.0) / 1000.0).clamp(0.0, 1.0) }
    }
    /// The core's intensity from its heat (14-visuals), continuing the last slope above 10,000 degrees.
    fn intensity(&self) -> f64 {
        intensity(self.temp)
    }
    /// "Field state" at tick `t`: min(1, 10 f), 0 cold or empty; flickering off 1 tick in 10 in meltdown.
    pub fn field_state(&self, pos: [i32; 3], t: i64) -> f64 {
        match self.state {
            State::BeyondHope => {
                if hash(pos, t, 7) % 10 == 0 { 0.0 } else { 1.0 }
            }
            State::Invalid | State::Cold => 0.0,
            _ => (10.0 * self.field).min(1.0),
        }
    }
    fn extraction_state(&self) -> f64 {
        match self.state {
            State::Running => (10.0 * (1.0 - self.sat)).min(1.0),
            State::BeyondHope => 1.0,
            _ => 0.0,
        }
    }
}

pub(crate) fn intensity(temp: f64) -> f64 {
    let h = temp / 10000.0;
    if h <= 0.2 {
        h.max(0.0) * 1.5
    } else if h <= 0.8 {
        0.3 + (h - 0.2) * 0.7 / 0.6
    } else {
        1.0 + (h - 0.8) * 1.5
    }
}

fn hash(pos: [i32; 3], t: i64, salt: u64) -> u64 {
    let mut x = (pos[0] as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (pos[1] as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (pos[2] as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ (t as u64).wrapping_mul(0x27D4_EB2F_1656_67C5)
        ^ salt;
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x
}

#[derive(Default)]
struct Scene {
    cores: HashMap<[i32; 3], (Instant, CoreNote)>,
    /// `util::fingerprint` of the fields each core's note was built from: rebuilt only when they change.
    core_fps: HashMap<[i32; 3], u64>,
    /// Each core's animation clock in seconds and the animation time it was last advanced at.
    clocks: HashMap<[i32; 3], (f64, f64)>,
    batches: Vec<(RenderLevelStage, PreparedWorldDraw)>,
}

static SCENE: LazyLock<Mutex<Scene>> = LazyLock::new(|| Mutex::new(Scene::default()));

/// Batches waiting for their stage; `draw` skips the scene lock when there are none (perf budget).
static BATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A core the client saw lately, as the components read it: its field state at `tick` and whether it is in meltdown
/// (perf budget: no copy of the note per component per frame).
fn core_field(pos: [i32; 3], tick: i64) -> Option<(f64, bool)> {
    lock(&SCENE).cores.get(&pos).map(|(_, n)| (n.field_state(pos, tick), n.state == State::BeyondHope))
}

/// The fields `CoreNote::of` reads.
const CORE_KEYS: [&str; 9] = ["state", "temp", "fuel", "conv", "max_field", "shown_field", "max_sat", "sat", "comps"];

// ---- Block entity renders ---------------------------------------------------------------------------------------------

/// The core's render: note it for the pipelines; textured spheres when they could not be built.
pub(crate) fn render_core(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // A field guide scene (GuideME, `nbt='{guide:1,...}'`) draws its core here: the world pipelines are not part of a
    // screen scene, and its position is the scene's, not the world's.
    let guide = get_b(event.entity.nbt(), "guide");
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| diag(&format!("Sunny Evolution: reactor core render called (pipelines ready: {})", ready(host))));
    }
    if !guide {
        // The note is built again only when the fields it reads change; otherwise only its time moves (perf budget).
        let fp = fingerprint(event.entity.nbt(), &CORE_KEYS);
        {
            let mut g = lock(&SCENE);
            let s = &mut *g;
            let same = s.core_fps.get(&event.pos) == Some(&fp) && s.cores.contains_key(&event.pos);
            if same {
                if let Some((at, _)) = s.cores.get_mut(&event.pos) {
                    *at = Instant::now();
                }
            } else {
                s.cores.insert(event.pos, (Instant::now(), CoreNote::of(event.entity.nbt())));
                if s.core_fps.len() > 1024 {
                    s.core_fps.clear();
                }
                s.core_fps.insert(event.pos, fp);
            }
        }
        if ready(host) && !pipes_failed() {
            return;
        }
        // The textured core is a big effect: not drawn beyond `EFFECT_DISTANCE` (the note above still feeds the
        // components and the screen).
        if far(&*event.draw, event.pos, EFFECT_DISTANCE) {
            return;
        }
    }
    let note = CoreNote::of(event.entity.nbt());
    // The guide scene lists its components in its SNBT (`comps`: x, y, z, part, facing per component, scene positions).
    let comps = if guide { comps_from(&guide_ints(event.entity.nbt(), "comps")) } else { Vec::new() };
    let draw = &mut *event.draw;
    let t = draw.animation_time();
    let d = note.diameter() as f32;
    let i = note.intensity();
    let c = i.clamp(0.0, 1.0);
    let b = (1.4 * i.max(-0.4)).max(0.15);
    let rgb = pack_rgb([b, 0.4 * b * b * c, 0.15 * b * b * b * c]);
    draw.unlit(true);
    draw.set_light(0xF000F0);
    if guide {
        guide_beams(draw, event.pos, &note, &comps, t);
    }
    let spin = (t / 400.0) as f32;
    sphere_quads(draw, "sunnyevolution:block/reactor/stellar_reactor_core", d / 2.0, rgb, spin);
    if note.field > 0.0 {
        let q = 0.7 * note.field;
        sphere_quads(draw, "sunnyevolution:block/reactor/reactor_shield", 1.05 * d / 2.0, pack_rgb([0.2, 0.5 + q * 0.5, 1.0]), spin);
    }
}

fn sphere_quads(draw: &mut dyn BlockEntityDrawContext, sprite: &str, r: f32, tint: u32, spin: f32) {
    use std::f32::consts::PI as P;
    let (rings, segs) = (16usize, 24usize);
    let pt = |i: usize, k: usize| {
        let th = P * i as f32 / rings as f32;
        let ph = 2.0 * P * k as f32 / segs as f32 + spin;
        [0.5 + r * th.sin() * ph.cos(), 0.5 + r * th.cos(), 0.5 + r * th.sin() * ph.sin()]
    };
    for i in 0..rings {
        for k in 0..segs {
            let uv = [k as f32 / segs as f32 * 16.0, i as f32 / rings as f32 * 16.0, (k + 1) as f32 / segs as f32 * 16.0, (i + 1) as f32 / rings as f32 * 16.0];
            draw.quad(sprite, [pt(i, k), pt(i + 1, k), pt(i + 1, k + 1), pt(i, k + 1)], uv, tint);
        }
    }
}

fn pack_rgb(c: [f64; 3]) -> u32 {
    let ch = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

fn argb(a: f64, c: [f64; 3]) -> u32 {
    let ch = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(a) << 24) | (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

// ---- Field guide scenes (GuideME) -------------------------------------------------------------------------------------
//
// A guide scene has no level and none of the world pipelines: the core and the components read everything from their
// scene SNBT (`guide:1`) and draw the look with textured quads. The beams stand in for the beam shaders: tubes of the
// shell texture whose pieces scroll toward the core (field and injector beams) or away from it (extraction), tinted
// per 14-visuals and brightest at the component.

/// A number from a guide scene's SNBT, which holds whole numbers as Int and the rest as Double.
pub(crate) fn guide_num(nbt: &Compound, key: &str, default: f64) -> f64 {
    match nbt.get(&j(key)) {
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        Some(Tag::Float(bits)) => f32::from_bits(*bits) as f64,
        Some(Tag::Int(v)) => *v as f64,
        Some(Tag::Long(v)) => *v as f64,
        Some(Tag::Short(v)) => *v as f64,
        Some(Tag::Byte(v)) => *v as f64,
        _ => default,
    }
}

/// Ints from a guide scene's SNBT: a list of ints (`[1,2,3]`) or an int array (`[I;1,2,3]`).
pub(crate) fn guide_ints(nbt: &Compound, key: &str) -> Vec<i32> {
    match nbt.get(&j(key)) {
        Some(Tag::IntArray(a)) => a.to_vec(),
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Int(v) => Some(*v),
                Tag::Short(v) => Some(*v as i32),
                Tag::Byte(v) => Some(*v as i32),
                Tag::Long(v) => Some(*v as i32),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

const SHIELD_SPRITE: &str = "sunnyevolution:block/reactor/reactor_shield";
const CORE_SPRITE: &str = "sunnyevolution:block/reactor/stellar_reactor_core";

/// `rgb` (0xRRGGBB) times `k` (0..1).
fn rgb_times(rgb: u32, k: f64) -> u32 {
    let k = k.clamp(0.0, 1.0);
    let ch = |s: u32| ((((rgb >> s) & 0xFF) as f64 * k).round() as u32) << s;
    ch(16) | ch(8) | ch(0)
}

fn f3(v: V) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

/// A tube of quads along `n` from `from`, `l` long, radius `r0` -> `r1`, turned `turn` radians about its axis, drawn
/// from both sides. It is cut along into pieces `piece` long that each show the sprite once, the cuts moved by
/// `scroll` blocks toward the end (the texture flows that way; negative flows back). Each piece is tinted by
/// `tint(along)`, along 0 at `from` to 1 at the end. `strips` draws every other side only, a cage of streaks that
/// shows what is inside it whatever the blending.
#[allow(clippy::too_many_arguments)]
fn guide_tube(draw: &mut dyn BlockEntityDrawContext, sprite: &str, from: V, n: V, l: f64, r0: f64, r1: f64, sides: usize, turn: f64,
              piece: f64, scroll: f64, strips: bool, tint: &dyn Fn(f64) -> u32) {
    if l <= 0.0 || piece <= 0.0 || sides == 0 {
        return;
    }
    let (a, b) = basis(n);
    let at = |s: f64, k: usize| {
        let r = r0 + (r1 - r0) * s / l;
        let ang = 2.0 * PI * k as f64 / sides as f64 + turn;
        f3(add(add(from, scale(n, s)), add(scale(a, r * ang.cos()), scale(b, r * ang.sin()))))
    };
    let off = scroll.rem_euclid(piece);
    let mut cuts = vec![0.0];
    let mut x = off;
    while x < l {
        if x > 1e-4 {
            cuts.push(x);
        }
        x += piece;
    }
    cuts.push(l);
    for w in cuts.windows(2) {
        let (s0, s1) = (w[0], w[1]);
        if s1 - s0 < 1e-4 {
            continue;
        }
        let v0 = (s0 - off).rem_euclid(piece) / piece;
        let v1 = (v0 + (s1 - s0) / piece).min(1.0);
        let c = tint((s0 + s1) / 2.0 / l);
        for k in 0..sides {
            if strips && k % 2 == 1 {
                continue;
            }
            let uv = [k as f32 / sides as f32 * 16.0, v0 as f32 * 16.0, (k + 1) as f32 / sides as f32 * 16.0, v1 as f32 * 16.0];
            draw.quad(sprite, [at(s0, k), at(s1, k), at(s1, k + 1), at(s0, k + 1)], uv, c);
            draw.quad(sprite, [at(s0, k + 1), at(s1, k + 1), at(s1, k), at(s0, k)], uv, c);
        }
    }
}

/// The beams of a guide scene's core (14-visuals "Beams between components and the core"), in the core's frame:
/// per field injector a red-pink stream, per stabilizer the cyan field sheath around the orange extraction stream.
/// Same geometry as `core_quads`: an emitter segment from 0.35 behind the component's centre, then the main segment
/// widening toward the core.
fn guide_beams(draw: &mut dyn BlockEntityDrawContext, core: [i32; 3], note: &CoreNote, comps: &[(Pos, Part, Dir)], t: f64) {
    let c = [0.5, 0.5, 0.5];
    let d = note.diameter();
    let fs = note.field_state(core, t.floor() as i64);
    let ex = note.extraction_state();
    // Emitters light up toward the main beam; main beams are brightest at the component and dim toward the core.
    let emitter = |base: u32, p: f64| move |s: f64| rgb_times(base, p * (0.3 + 0.7 * s));
    let main = |base: u32, p: f64| move |s: f64| rgb_times(base, p * (1.0 - 0.55 * s));
    for (q, part, _) in comps {
        let qc = [(q.x - core[0]) as f64 + 0.5, (q.y - core[1]) as f64 + 0.5, (q.z - core[2]) as f64 + 0.5];
        let n = norm(sub(c, qc));
        let start = sub(qc, scale(n, 0.35));
        match part {
            Part::Injector => {
                if fs <= 0.0 {
                    continue;
                }
                let (le, re) = (0.6, 0.1);
                let from = add(start, scale(n, le));
                let dist = len(sub(c, from));
                // Noise flows toward the core at 0.04 per tick.
                let flow = 0.04 * t;
                guide_tube(draw, SHIELD_SPRITE, start, n, le, re, re, 8, 0.0, le, flow, false, &emitter(0xFF3A50, fs));
                guide_tube(draw, SHIELD_SPRITE, from, n, dist - 1.3 * d / 2.3, re, d / 3.45, 16, 0.0, 1.0, flow, false, &main(0xFF3A50, fs));
            }
            Part::Stabilizer => {
                let le = 0.8;
                let from = add(start, scale(n, le));
                let dist = len(sub(c, from));
                if ex > 0.0 {
                    // Flows out of the core at 0.02 per tick, turning at -0.01 of a turn per tick.
                    let (flow, turn) = (-0.02 * t, -0.01 * t * 2.0 * PI);
                    guide_tube(draw, CORE_SPRITE, start, n, le, 0.263, 0.263, 12, turn, le, flow, false, &emitter(0xFFD8A0, ex));
                    guide_tube(draw, CORE_SPRITE, from, n, dist - 1.3 * d / 2.3, 0.263, d / 4.6, 16, turn, 1.0, flow, false, &main(0xFFD8A0, ex));
                }
                if fs > 0.0 {
                    // Flows toward the core at 0.04 per tick, turning at 0.01 of a turn per tick: drawn as streaks so the
                    // orange stream shows inside.
                    let (flow, turn) = (0.04 * t, 0.01 * t * 2.0 * PI);
                    guide_tube(draw, SHIELD_SPRITE, start, n, le, 0.355, 0.355, 16, turn, le, flow, true, &emitter(0x70E8FF, fs));
                    guide_tube(draw, SHIELD_SPRITE, from, n, dist - d / 2.3, 0.355, d / 2.3, 24, turn, 1.0, flow, true, &main(0x70E8FF, fs));
                }
            }
        }
    }
}

/// Each component's rotor angle (degrees) and the animation time it was last advanced at.
static ANGLES: Mutex<Option<HashMap<[i32; 3], (f64, f64)>>> = Mutex::new(None);

const STAB_SPRITE: &str = "sunnyevolution:block/reactor/reactor_stabilizer";
const INJ_SPRITE: &str = "sunnyevolution:block/reactor/reactor_field_injector";
// Stabilizer texture regions (uv in sixteenths of the texture): cyan blades, the blue outer blades, the orange ring,
// the grey frame.
const UV_CYAN: [f32; 4] = [0.0, 3.0, 6.5, 4.25];
const UV_BLUE: [f32; 4] = [0.0, 10.0, 3.25, 14.25];
const UV_ORANGE: [f32; 4] = [0.0, 4.5, 5.5, 5.75];
const UV_GREY: [f32; 4] = [0.0, 0.0, 9.0, 1.0];
const UV_RED: [f32; 4] = [12.0, 0.0, 14.0, 3.0];

fn faces(sprite: &str, uv: [f32; 4]) -> [Option<CubeFace<'_>>; 6] {
    std::array::from_fn(|_| Some(CubeFace::new(sprite).with_uv(uv)))
}

/// Turn the pose so the model's +y (its face toward the core) points along `facing`.
fn orient(draw: &mut dyn BlockEntityDrawContext, facing: Dir) {
    let c = [0.5, 0.5, 0.5];
    match facing {
        Dir::Up => {}
        Dir::Down => draw.rotate_about([1.0, 0.0, 0.0], 180.0, c),
        Dir::North => draw.rotate_about([1.0, 0.0, 0.0], -90.0, c),
        Dir::South => draw.rotate_about([1.0, 0.0, 0.0], 90.0, c),
        Dir::East => draw.rotate_about([0.0, 0.0, 1.0], -90.0, c),
        Dir::West => draw.rotate_about([0.0, 0.0, 1.0], 90.0, c),
    }
}

fn glow_light(f: f64) -> u32 {
    let l = (f.clamp(0.0, 1.0) * 240.0) as u32;
    l | (l << 16)
}

/// The stabilizer's rotors and focus ring, and the injector's emitters (14-visuals). The static parts are block models.
pub(crate) fn render_component(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let stab = event.block.ends_with("reactor_stabilizer");
    let state = state_text(host, event.state).unwrap_or_default();
    let facing = state.split("facing=").nth(1).and_then(|f| Dir::from_name(f.split([',', ']']).next().unwrap_or("up"))).unwrap_or(Dir::Up);
    // A field guide scene (`guide:1`) has no level and no core note: its field state comes from the SNBT (`fs`, default
    // 1, a running reactor) and the rotors turn at the steady rate without the per-position angle map.
    let guide = get_b(event.entity.nbt(), "guide");
    let guide_fs = guide_num(event.entity.nbt(), "fs", 1.0).clamp(0.0, 1.0);
    let core = if guide { None } else { get_pos(event.entity.nbt(), "core").map(arr) };
    // An unbound component in the world: its field state is 0 for good, so its rotors rest at their angle and the
    // emitters stay dark until its data (`core`) changes. The draw reads no time then; it is kept (perf budget).
    let unbound = !guide && core.is_none();
    // Bound: the rotors are small turning details, not drawn beyond `DETAIL_DISTANCE`.
    if !guide && !unbound && far(&*event.draw, event.pos, DETAIL_DISTANCE) {
        return;
    }
    let draw = &mut *event.draw;
    let t = draw.animation_time();
    let tick = t.floor() as i64;
    let field = core.and_then(|c| core_field(c, tick));
    let fs = match field {
        _ if guide => guide_fs,
        Some((f, _)) => f,
        None => 0.0,
    };
    let melt = field.is_some_and(|(_, m)| m);
    // The inner rotor's angle: 15 degrees per tick x field state, accumulated; in meltdown 1 tick in 10 it jumps by a
    // random -180..180 degrees.
    let angle: f64 = if guide {
        (t * 15.0 * fs).rem_euclid(360.0)
    } else {
        let mut g = lock(&ANGLES);
        let map = g.get_or_insert_with(HashMap::new);
        let e = map.entry(event.pos).or_insert((0.0, t));
        let dt = (t - e.1).clamp(0.0, 20.0);
        let mut a = e.0 + dt * 15.0 * fs;
        if melt && e.1.floor() as i64 != tick && hash(event.pos, tick, 3) % 10 == 0 {
            a += (hash(event.pos, tick, 5) % 361) as f64 - 180.0;
        }
        *e = (a.rem_euclid(360.0), t);
        e.0
    };
    let angle = angle as f32;
    draw.push();
    orient(draw, facing);
    let axis = [0.0, 1.0, 0.0];
    let pivot = [0.5, 0.0, 0.5];
    if stab {
        draw.level_light();
        // Hub arm through the rotors.
        draw.cube([7.0, 9.0, 7.0], [9.0, 11.5, 9.0], faces(STAB_SPRITE, UV_GREY), 0xFFFFFF);
        draw.set_light(glow_light(fs));
        if fs >= 0.999 {
            draw.unlit(true);
        }
        // Inner rotor: 5 blades.
        for k in 0..5 {
            draw.push();
            draw.rotate_about(axis, angle + k as f32 * 72.0, pivot);
            draw.cube([7.25, 9.4, 9.0], [8.75, 9.9, 14.5], faces(STAB_SPRITE, UV_CYAN), 0xFFFFFF);
            draw.pop();
        }
        // Outer rotor: 7 blades, the other way at twice the speed.
        for k in 0..7 {
            draw.push();
            draw.rotate_about(axis, -2.0 * angle + k as f32 * (360.0 / 7.0), pivot);
            draw.cube([7.4, 10.6, 9.5], [8.6, 11.1, 15.2], faces(STAB_SPRITE, UV_BLUE), 0xFFFFFF);
            draw.pop();
        }
        draw.unlit(false);
        // Focus ring: 4 quarter pieces at half the inner speed, opposite to it, each with its hinge and a panel tilted
        // 45 degrees inward (hinged 15/16 up and 9.5/16 out from the centre).
        for k in 0..4 {
            draw.push();
            draw.rotate_about(axis, -0.5 * angle + k as f32 * 90.0, pivot);
            draw.level_light();
            draw.cube([4.5, 15.0, 13.5], [11.5, 16.5, 15.0], faces(STAB_SPRITE, UV_ORANGE), 0xFFFFFF);
            draw.cube([7.25, 14.0, 13.0], [8.75, 17.0, 14.0], faces(STAB_SPRITE, UV_GREY), 0xFFFFFF);
            draw.set_light(glow_light(fs));
            draw.rotate_about([1.0, 0.0, 0.0], -45.0, [0.5, 15.0 / 16.0, 0.5 + 9.5 / 16.0 - 0.5]);
            draw.cube([5.5, 15.0, 9.0], [10.5, 15.6, 13.5], faces(STAB_SPRITE, UV_CYAN), 0xFFFFFF);
            draw.pop();
        }
    } else {
        // Injector: 4 pairs of emitters around the front, lit by the field state.
        draw.set_light(glow_light(fs));
        if fs >= 0.999 {
            draw.unlit(true);
        }
        for k in 0..4 {
            draw.push();
            draw.rotate_about(axis, k as f32 * 90.0, pivot);
            draw.cube([5.0, 9.0, 2.0], [6.5, 12.0, 3.5], faces(INJ_SPRITE, UV_RED), 0xFFFFFF);
            draw.cube([9.5, 9.0, 2.0], [11.0, 12.0, 3.5], faces(INJ_SPRITE, UV_RED), 0xFFFFFF);
            draw.pop();
        }
        draw.unlit(false);
    }
    draw.pop();
    if unbound {
        keep_world(event);
    }
}

// ---- Prepare and draw -----------------------------------------------------------------------------------------------

pub(crate) fn prepare(host: &dyn ClientHost, event: &mut PrepareRenderBuffersEvent<'_>) {
    let view = event.view;
    let t = view.animation_time;
    let oit = view.improved_transparency;
    let mut s = lock(&SCENE);
    s.batches.clear();
    BATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
    let now = Instant::now();
    s.cores.retain(|_, (at, _)| now.duration_since(*at) <= Duration::from_secs(2));
    let blasts = blast_list();
    // The fresh cores are read in place, not copied out each frame (perf budget).
    let sc = &mut *s;
    let any_fresh = sc.cores.values().any(|(at, _)| now.duration_since(*at) <= FRESH);
    if !any_fresh && blasts.is_empty() {
        return;
    }
    let handles = handles(host);
    if handles.len() != PIPES.len() {
        return;
    }
    let mut out: HashMap<Pipe, Vec<PipelineQuad>> = HashMap::new();
    for (p, (at, note)) in &sc.cores {
        if now.duration_since(*at) > FRESH {
            continue;
        }
        let speed = note.speed();
        let clock = {
            let e = sc.clocks.entry(*p).or_insert((0.0, t));
            let dt = ((t - e.1) / 20.0).clamp(0.0, 1.0);
            e.0 += dt * speed;
            e.1 = t;
            e.0
        };
        core_quads(&mut out, *p, note, t, clock);
    }
    for b in &blasts {
        blast_quads(&mut out, b);
    }
    {
        // Diagnostics (the world core was invisible with no refusal logged): once, what was built for which stage.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let counts: Vec<String> = PIPES.iter().map(|p| format!("{p:?}:{}@{:?}", out.get(p).map_or(0, |q| q.len()), p.stage(oit))).collect();
            let first = out.values().flat_map(|q| q.first()).next().map(|q| q.corners[0]);
            diag(&format!("Sunny Evolution: reactor prepare: {} cores, quads {} (first corner {first:?}, oit {oit})", sc.cores.len(), counts.join(" ")));
        });
    }
    let mut stale = false;
    for p in PIPES {
        let (Some(quads), Some(&h)) = (out.get(&p), handles.get(&p)) else { continue };
        if quads.is_empty() {
            continue;
        }
        let stage = p.stage(oit);
        match event.context.pipeline_quads(stage, h, quads) {
            Ok(batch) => s.batches.push((stage, batch)),
            Err(PipelineDrawError::Pipeline(RenderPipelineError::Stale)) => stale = true,
            Err(e) => pipe_refused(&format!("{e:?}")),
        }
    }
    BATCHED.store(!s.batches.is_empty(), std::sync::atomic::Ordering::Relaxed);
    drop(s);
    if stale {
        forget();
    }
}

pub(crate) fn draw(event: &mut RenderLevelStageEvent<'_>) {
    let stage = event.stage;
    {
        // Diagnostics: every stage the engine calls us with, once each (the first 16 kinds).
        static SEEN: Mutex<Vec<RenderLevelStage>> = Mutex::new(Vec::new());
        let mut seen = lock(&SEEN);
        if seen.len() < 16 && !seen.contains(&stage) {
            diag(&format!("Sunny Evolution: render stage {stage:?} (batched {})", BATCHED.load(std::sync::atomic::Ordering::Relaxed)));
            seen.push(stage);
        }
    }
    if !BATCHED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let mine: Vec<PreparedWorldDraw> = {
        let mut s = lock(&SCENE);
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
            BATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        mine
    };
    if mine.is_empty() {
        return;
    }
    match event.context.world_pass() {
        Some(pass) => {
            for b in mine {
                match pass.draw(b) {
                    Ok(()) => {
                        static ONCE: std::sync::Once = std::sync::Once::new();
                        ONCE.call_once(|| diag(&format!("Sunny Evolution: reactor pipelines drawing (first batch at {stage:?})")));
                    }
                    Err(e) => pipe_refused(&format!("world pass: {e:?}")),
                }
            }
        }
        None => pipe_refused(&format!("no world pass at {stage:?}")),
    }
}

// ---- Geometry ---------------------------------------------------------------------------------------------------------

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn len(a: V) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn norm(a: V) -> V {
    let l = len(a).max(1e-12);
    scale(a, 1.0 / l)
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn basis(n: V) -> (V, V) {
    let up = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let a = norm(cross(n, up));
    (a, cross(n, a))
}
fn block_centre(p: [i32; 3]) -> V {
    [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]
}

/// 16 bits of `v` over 0..`range` in the green and blue channels.
fn clock_bits(v: f64, range: f64) -> u32 {
    let x = ((v.rem_euclid(range) / range) * 65536.0).floor().clamp(0.0, 65535.0) as u32;
    ((x >> 8) << 8) | (x & 0xFF)
}

/// A latitude/longitude sphere (14-visuals: 22 x 22), radii per axis, turned by `spin` about the vertical axis.
fn sphere(out: &mut Vec<PipelineQuad>, c: V, r: V, spin: f64, n: usize, uv_x: f32, colour: u32) {
    let pt = |i: usize, k: usize| {
        let th = PI * i as f64 / n as f64;
        let ph = 2.0 * PI * k as f64 / n as f64 + spin;
        [c[0] + r[0] * th.sin() * ph.cos(), c[1] + r[1] * th.cos(), c[2] + r[2] * th.sin() * ph.sin()]
    };
    for i in 0..n {
        for k in 0..n {
            let (u0, u1) = (k as f32 / n as f32 + uv_x, (k + 1) as f32 / n as f32 + uv_x);
            let (v0, v1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            out.push(PipelineQuad::new([pt(i, k), pt(i + 1, k), pt(i + 1, k + 1), pt(i, k + 1)], [[u0, v0], [u0, v1], [u1, v1], [u1, v0]], colour));
        }
    }
}

/// A tube along `n` from `from`, length `l`, radius `r0` -> `r1`, texture `along` from `a0` to `a1`.
#[allow(clippy::too_many_arguments)]
fn tube(out: &mut Vec<PipelineQuad>, from: V, n: V, l: f64, r0: f64, r1: f64, a0: f32, a1: f32, sides: usize, colour: u32) {
    if l <= 0.0 {
        return;
    }
    let (a, b) = basis(n);
    let to = add(from, scale(n, l));
    let ring = |c: V, r: f64, k: usize| {
        let ang = 2.0 * PI * k as f64 / sides as f64;
        add(c, add(scale(a, r * ang.cos()), scale(b, r * ang.sin())))
    };
    for k in 0..sides {
        let (u0, u1) = (k as f32 / sides as f32, (k + 1) as f32 / sides as f32);
        out.push(PipelineQuad::new(
            [ring(from, r0, k), ring(to, r1, k), ring(to, r1, k + 1), ring(from, r0, k + 1)],
            [[u0, a0], [u0, a1], [u1, a1], [u1, a0]],
            colour,
        ));
    }
}

fn core_quads(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, pos: [i32; 3], note: &CoreNote, t: f64, clock: f64) {
    let c = block_centre(pos);
    let d = note.diameter();
    let spin = t / 400.0;
    // Core: intensity / 2 in red, the noise drift (0.01 per animation second) in green and blue.
    let i = note.intensity();
    let core_colour = 0xFF00_0000 | (((i / 2.0).clamp(0.0, 1.0) * 255.0).round() as u32) << 16 | clock_bits(0.01 * clock, 256.0);
    sphere(out.entry(Pipe::Core).or_default(), c, [d / 2.0; 3], spin, 22, 0.0, core_colour);
    // Shell: q = 0.7 f - (1 - speed), as (q + 1) / 1.7, and the clock in seconds.
    let q = 0.7 * note.field - (1.0 - note.speed());
    let shell_colour = 0xFF00_0000 | ((((q + 1.0) / 1.7).clamp(0.0, 1.0) * 255.0).round() as u32) << 16 | clock_bits(clock, 4096.0);
    sphere(out.entry(Pipe::Shell).or_default(), c, [1.05 * d / 2.0; 3], spin, 22, 0.0, shell_colour);
    // Beams, one set per component.
    let tick = t.floor() as i64;
    let fs = note.field_state(pos, tick);
    let ex = note.extraction_state();
    let tb = clock_bits(t, 2500.0);
    let col = |p: f64, emitter: bool| ((if emitter { 0x80u32 } else { 0xFF }) << 24) | ((p.clamp(0.0, 1.0) * 255.0).round() as u32) << 16 | tb;
    for (q, part, _facing) in &note.comps {
        let qc = block_centre(arr(*q));
        let n = norm(sub(c, qc));
        let start = sub(qc, scale(n, 0.35));
        match part {
            Part::Injector => {
                if fs <= 0.0 {
                    continue;
                }
                let (le, re) = (0.6, 0.1);
                let main = add(start, scale(n, le));
                let dist = len(sub(c, main));
                let v = out.entry(Pipe::BeamInjector).or_default();
                tube(v, start, n, le, re, re, 0.1, 0.0, 16, col(fs, true));
                tube(v, main, n, dist - 1.3 * d / 2.3, 0.1, d / 3.45, 1.0, 0.0, 32, col(fs, false));
            }
            Part::Stabilizer => {
                let le = 0.8;
                let main = add(start, scale(n, le));
                let dist = len(sub(c, main));
                if ex > 0.0 {
                    let v = out.entry(Pipe::BeamExtract).or_default();
                    tube(v, start, n, le, 0.263, 0.263, 0.1, 0.0, 24, col(ex, true));
                    tube(v, main, n, dist - 1.3 * d / 2.3, 0.263, d / 4.6, 1.0, 0.0, 48, col(ex, false));
                }
                if fs > 0.0 {
                    let v = out.entry(Pipe::BeamField).or_default();
                    tube(v, start, n, le, 0.355, 0.355, 0.1, 0.0, 32, col(fs, true));
                    tube(v, main, n, dist - d / 2.3, 0.355, d / 2.3, 1.0, 0.0, 64, col(fs, false));
                }
            }
        }
    }
}

// ---- The screen's small core view ---------------------------------------------------------------------------------

fn hash3(x: i64, y: i64, z: i64) -> f64 {
    let h = hash([x as i32, y as i32, z as i32], 0, 11);
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth value noise in -1..1 (CPU, for the screen's core view).
fn vnoise(p: V) -> f64 {
    let i = [p[0].floor(), p[1].floor(), p[2].floor()];
    let f = [p[0] - i[0], p[1] - i[1], p[2] - i[2]];
    let u = f.map(|x| x * x * (3.0 - 2.0 * x));
    let mut r = 0.0;
    for c in 0..8 {
        let o = [(c & 1) as f64, ((c >> 1) & 1) as f64, ((c >> 2) & 1) as f64];
        let w = (0..3).map(|k| if o[k] > 0.5 { u[k] } else { 1.0 - u[k] }).product::<f64>();
        r += hash3((i[0] + o[0]) as i64, (i[1] + o[1]) as i64, (i[2] + o[2]) as i64) * w;
    }
    r * 2.0 - 1.0
}

fn fbm(p: V, octaves: usize) -> f64 {
    (1..=octaves).map(|k| {
        let m = (1u32 << k) as f64;
        (1.5 / m) * vnoise(scale(p, m)).max(-1.0)
    }).sum()
}

/// The screen's live core render (14-visuals "Reactor screen: small core render"): the core and its shell, 100 GUI
/// pixels across whatever the real size, with the same colour formulas and rotation, drawn as small cells.
pub(crate) fn gui_core(_host: &dyn ClientHost, draw: &mut dyn DrawContext, rect: [f32; 4], temp: f64, field: f64, has_field: bool, meltdown: bool) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) % 100_000.0;
    let ticks = secs * 20.0;
    let i = intensity(temp);
    let c = i.clamp(0.0, 1.0);
    let speed = if has_field { ((temp - 20.0) / 1000.0).clamp(0.0, 1.0) } else { 0.0 };
    let shown_field = if meltdown { 0.0 } else { field };
    let q = 0.7 * shown_field - (1.0 - speed);
    let spin = ticks / 400.0;
    let anim = secs * speed;
    let n = 36usize;
    let cell = rect[2] / n as f32;
    for gy in 0..n {
        for gx in 0..n {
            let x = (gx as f64 + 0.5) / n as f64 * 2.0 - 1.0;
            let y = (gy as f64 + 0.5) / n as f64 * 2.0 - 1.0;
            let rr = x * x + y * y;
            let at = [rect[0] + gx as f32 * cell, rect[1] + gy as f32 * cell, cell + 0.05, cell + 0.05];
            // The shell is 1.05 x the core: its rim shows just outside the core's disc.
            if rr > 1.0 {
                if rr <= 1.05 * 1.05 && q > -0.9 {
                    let a = (0.15 + 0.6 * (q + 0.3).max(0.0)).min(0.8);
                    draw.fill(at, argb(a, [0.1, 0.6 * (q + 0.5).max(0.0), (2.0 * q + 0.6).max(0.2)]));
                }
                continue;
            }
            let z = (1.0 - rr).sqrt();
            // Screen y points down; the sphere's pole is up.
            let (sx, sy, sz) = (x * spin.cos() + z * spin.sin(), -y, -x * spin.sin() + z * spin.cos());
            let lat = sy.clamp(-1.0, 1.0).acos() / PI;
            let dp = lat.min(1.0 - lat);
            let pole = (1.0 - dp / 0.1).max(0.0);
            let nz = fbm([sx * 1.6, sy * 1.6, sz * 1.6 + 0.01 * anim], 4);
            let b = (1.4 + 1.2 * pole * c) * i.max(-0.4) + nz;
            // A little limb darkening so the disc reads as a sphere.
            let shade = 0.75 + 0.25 * z;
            let core = [b * shade, 0.4 * b * b * c * shade, 0.15 * b * b * b * c * shade];
            draw.fill(at, argb(1.0, core));
            // The shell over it.
            if q > -0.9 {
                let p2 = (1.0 - dp / 0.05).max(0.0);
                let ns = fbm([sx * 5.0 + anim * 0.1, sy * 5.0 + anim * 0.2, sz * 5.0 + 0.006 * anim], 3);
                let bs = 1.2 - 2.0 * p2 + 1.0 - (3.0 * q).min(1.0) + ns;
                let bb = bs.max(0.8);
                let alpha = ((2.0 - bs).max(0.1) * (1.0 - z * 0.5)).clamp(0.0, 0.85);
                draw.fill(at, argb(alpha, [bb * (0.5 - 2.0 * q), bb * bb * (q + 0.5 * p2), bb * bb * bb * (2.0 * q + 0.5 * p2)]));
            }
        }
    }
}

// ---- Client tick: the core's sound and its push ------------------------------------------------------------------

struct Hum {
    sound: SoundRef,
    pitch: f32,
    meltdown: bool,
}

static HUMS: Mutex<Option<HashMap<[i32; 3], Hum>>> = Mutex::new(None);

pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    let cores: Vec<([i32; 3], CoreNote)> = {
        let s = lock(&SCENE);
        let now = Instant::now();
        s.cores.iter().filter(|(_, (at, _))| now.duration_since(*at) <= Duration::from_secs(1)).map(|(p, (_, n))| (*p, n.clone())).collect()
    };
    // Players inside the sphere radius + 0.5 are pushed outwards, harder the deeper they are.
    if !cores.is_empty() && let Some(pl) = host.local_player() {
        let e = pl.entity();
        if let (Some(at), Some(vel)) = (e.position(&*host), e.delta_movement(&*host)) {
            let body = [at[0], at[1] + 0.9, at[2]];
            let mut push = [0.0; 3];
            for (p, n) in &cores {
                let c = block_centre(*p);
                let r = n.diameter() / 2.0 + 0.5;
                let d = sub(body, c);
                let dist = len(d);
                if dist < r && dist > 1e-6 {
                    let depth = (r - dist) / r;
                    push = add(push, scale(norm(d), 0.08 + 0.25 * depth));
                }
            }
            if len(push) > 0.0 {
                let _ = e.set_delta_movement(host, add(vel, push));
            }
        }
    }
    // The core's loop sound (14-visuals "Meltdown look"): pitch 0.5 + field state / 2 while warming, stopping or
    // cooling; 1.0 up to 1.5 (as the field weakens below 10 %) while running; volume 10 and a random pitch
    // 1.0..1.5 (changing 1 tick in 10) in meltdown. The pitch eases 5 % per tick toward its target.
    let mut g = lock(&HUMS);
    let hums = g.get_or_insert_with(HashMap::new);
    hums.retain(|p, h| {
        let keep = cores.iter().any(|(q, n)| q == p && !matches!(n.state, State::Invalid | State::Cold)) && h.sound.state(&*host) != Some(SoundState::Stopped);
        if !keep {
            let _ = h.sound.stop(&*host);
        }
        keep
    });
    if cores.is_empty() {
        return;
    }
    let level_t = host.level(host.dimension()).and_then(|l| l.game_time(&*host)).unwrap_or(0);
    for (p, n) in &cores {
        if matches!(n.state, State::Invalid | State::Cold) {
            continue;
        }
        let melt = n.state == State::BeyondHope;
        let fs = n.field_state(*p, level_t);
        let target = if melt {
            1.0 + (hash(*p, level_t / 10, 13) % 1000) as f32 / 2000.0
        } else if n.state == State::Running {
            1.0 + 0.5 * (1.0 - fs as f32)
        } else {
            0.5 + fs as f32 / 2.0
        };
        if hums.get(p).is_some_and(|h| h.meltdown != melt) {
            if let Some(h) = hums.remove(p) {
                let _ = h.sound.stop(&*host);
            }
        }
        match hums.get_mut(p) {
            Some(h) => {
                h.pitch += (target - h.pitch) * 0.05;
                let _ = h.sound.set_pitch(&*host, h.pitch);
            }
            None => {
                let volume = if melt { 10.0 } else { 1.4 };
                let play = SoundPlay::at("sunnyevolution:core_sound", SoundSource::Blocks, block_centre(*p)).looping(0).with_volume(volume).with_pitch(target);
                if let Some(sound) = host.play_local_sound(&play, 0) {
                    hums.insert(*p, Hum { sound, pitch: target, meltdown: melt });
                }
            }
        }
    }
}

// ---- The final explosion -----------------------------------------------------------------------------------------------

const BLAST_ID: &str = "sunnyevolution:reactor_blast";

#[derive(Clone, Debug)]
struct BlastFx {
    pos: [i32; 3],
    radius: f64,
    start: Instant,
    /// Each part's random noise offset (fireball, 3 rings, 5 domes).
    offsets: [f64; 9],
}

impl BlastFx {
    fn age(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 20.0
    }
}

static BLASTS: Mutex<Vec<BlastFx>> = Mutex::new(Vec::new());

fn blast_list() -> Vec<BlastFx> {
    let mut g = lock(&BLASTS);
    g.retain(|b| b.age() < 240.0);
    g.clone()
}

struct BlastHandler;

impl IPayloadHandler for BlastHandler {
    fn handle(&self, payload: PayloadBytes, _context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let b = payload.0;
        if b.len() >= 21 && b[0] == 1 {
            let v = |k: usize| i32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
            let radius = f64::from_le_bytes([b[13], b[14], b[15], b[16], b[17], b[18], b[19], b[20]]);
            let pos = [v(1), v(5), v(9)];
            let offsets = std::array::from_fn(|k| (hash(pos, k as i64, 21) % 1000) as f64 / 100.0);
            lock(&BLASTS).push(BlastFx { pos, radius, start: Instant::now(), offsets });
        }
        Ok(())
    }
}

/// The explosion effect message: sent to every player in the dimension when the large blast goes off.
pub(crate) fn register_payload(r: &mut dyn Registrar) {
    let mut ev = r.payload_handlers();
    ev.registrar("1").play_to_client(PayloadId(BLAST_ID.to_owned()), Some(Arc::new(BlastHandler)));
}

fn level_players(host: &dyn Host, level: LevelRef) -> Vec<PlayerRef> {
    let mut out = Vec::new();
    let _ = level.visit_online_players(host, &mut |p| {
        out.push(p);
        std::ops::ControlFlow::Continue(())
    });
    out
}

pub(crate) fn send_blast(host: &mut dyn ServerHost, level: LevelRef, core: Pos, radius: f64) {
    let mut b = vec![1u8];
    for v in [core.x, core.y, core.z] {
        b.extend(v.to_le_bytes());
    }
    b.extend(radius.to_le_bytes());
    let players = level_players(&*host, level);
    let _ = host.players_send_payload(&players, &PayloadId(BLAST_ID.to_owned()), PayloadBytes(b));
}

/// The second message, when removal ends (08): the explosion sound plays at tick 10 of the effect instead (heard by
/// everyone it reaches), so nothing more is drawn for it.
pub(crate) fn send_blast_finished(host: &mut dyn ServerHost, level: LevelRef, core: Pos) {
    let mut b = vec![2u8];
    for v in [core.x, core.y, core.z] {
        b.extend(v.to_le_bytes());
    }
    b.extend(0f64.to_le_bytes());
    let players = level_players(&*host, level);
    let _ = host.players_send_payload(&players, &PayloadId(BLAST_ID.to_owned()), PayloadBytes(b));
}

/// The blast's drift-encoded u: longitude + 2 x round(100 x drift).
fn blast_uv_x(drift: f64) -> f32 {
    2.0 * (100.0 * drift.max(0.0)).round() as f32
}

fn blast_colour(k: f64, a: f64) -> u32 {
    argb(1.0, [k / 5.0, a, 0.0])
}

fn blast_quads(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, b: &BlastFx) {
    let age = b.age();
    let c = block_centre(b.pos);
    let rf = 4.0 * b.radius;
    // Fireball: 60 ticks, up to Rf / 3 wide, flattened 2 : 1.
    if age < 60.0 {
        let a = age / 60.0;
        let w = (rf / 6.0) * 2.0 * a;
        let g = if age < 35.0 { 0.0 } else { 0.1 * (age - 35.0) };
        let alpha = if age < 50.0 { 1.0 } else { 1.0 - (age - 50.0) / 10.0 };
        let drift = 0.005 * age + b.offsets[0];
        sphere(out.entry(Pipe::Fire).or_default(), c, [w / 2.0, w / 4.0, w / 2.0], 0.0, 22, blast_uv_x(drift), blast_colour(0.5 + g, alpha));
    }
    // Leading shock rings: start at 3, 8, 13; each lives 40 + its start.
    for (k, s) in [3.0, 8.0, 13.0].into_iter().enumerate() {
        let life = 40.0 + s;
        let la = age - s;
        if la < 0.0 || la >= life {
            continue;
        }
        let a = la / life;
        let w = rf * 2.0 * a;
        let drift = 0.005 * age + b.offsets[1 + k];
        sphere(out.entry(Pipe::Ring).or_default(), c, [w / 2.0, 0.5, w / 2.0], 0.0, 22, blast_uv_x(drift), blast_colour(4.0 - 3.0 * a, 1.0 - a));
    }
    // Blast domes n = 1..5: start at 30 + n, live 150 + 5 n.
    for n in 1..=5 {
        let s = 30.0 + n as f64;
        let life = 150.0 + 5.0 * n as f64;
        let la = age - s;
        if la < 0.0 || la >= life {
            continue;
        }
        let a = la / life;
        let w = rf * 2.0 * a;
        let h = (rf / 5.0) * a * n as f64;
        let alpha = if la < 20.0 { 0.0 } else if la < 40.0 { (la - 20.0) / 20.0 } else { 1.0 - a };
        if alpha <= 0.0 {
            continue;
        }
        let drift = 0.005 * age + b.offsets[3 + n];
        sphere(out.entry(Pipe::Fire).or_default(), c, [w / 2.0, (h / 2.0).max(0.05), w / 2.0], 0.0, 22, blast_uv_x(drift), blast_colour(4.0 - a, alpha));
    }
    // Ground haze: 16 stacked flat white ellipsoids.
    let k = if age < 192.0 { 1.0 } else { (1.0 - (age - 192.0) / 48.0).max(0.0) };
    if k > 0.0 {
        let mut w = 1200.0;
        for i in 0..16 {
            let h = i as f64 * rf / 100.0;
            sphere(out.entry(Pipe::Haze).or_default(), c, [w / 2.0, (h / 2.0).max(0.05), w / 2.0], 0.0, 16, 0.0, argb(0.15 * k, [1.0, 1.0, 1.0]));
            w += i as f64 * rf / 100.0;
        }
    }
}

/// The screen flash (2-D, under the HUD): rising 0.05 per tick for 20 ticks as a warm lens flare centred on the
/// blast's projected screen point (`ClientHost::project`; behind the camera or unprojectable: off-screen at the
/// bottom-left), then a plain white overlay fading 0.01 per tick. The flare is drawn as a grid of cells, each the
/// glow at its centre: 1 / (16 d + 2.5) x min(1, 10 I) with angular streaks (+-10 % by a noise of 4 x the angle),
/// plus I evenly; tint (1.4, 1.2, 1.0), alpha the average of the channels.
pub(crate) fn screen_flash(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let blasts = lock(&BLASTS).clone();
    if blasts.is_empty() || host.level(host.dimension()).is_none() {
        return;
    }
    let size = draw.size();
    for b in blasts {
        let age = b.age();
        let (i, warm) = if age < 20.0 { (0.05 * age, true) } else if age < 120.0 { (1.0 - 0.01 * (age - 20.0), false) } else { continue };
        if i <= 0.0 {
            continue;
        }
        if !warm {
            draw.fill([0.0, 0.0, size[0], size[1]], argb(i, [1.0, 1.0, 1.0]));
            continue;
        }
        let centre = flare_centre(host.project(block_centre(b.pos)), size);
        const COLS: usize = 64;
        const ROWS: usize = 36;
        let (cw, ch) = (size[0] / COLS as f32, size[1] / ROWS as f32);
        for row in 0..ROWS {
            for col in 0..COLS {
                let x = (col as f32 + 0.5) * cw;
                let y = (row as f32 + 0.5) * ch;
                let g = flare_glow([x, y], centre, size[1], i) as f64;
                let (r, gr, bl) = ((1.4 * g).min(1.0), (1.2 * g).min(1.0), g.min(1.0));
                let alpha = (r + gr + bl) / 3.0;
                if alpha > 0.004 {
                    draw.fill([col as f32 * cw, row as f32 * ch, cw, ch],
                        argb(alpha, [r / alpha.max(1e-6), gr / alpha.max(1e-6), bl / alpha.max(1e-6)].map(|c| c.min(1.0))));
                }
            }
        }
    }
}

/// The flare centre in GUI pixels from the projected point (normalised device coordinates, y up); behind the camera
/// (depth outside 0..1 or no projection) it is put off-screen at the bottom-left corner.
fn flare_centre(ndc: Option<[f32; 3]>, size: [f32; 2]) -> [f32; 2] {
    match ndc {
        Some([x, y, z]) if (-1.0..=1.0).contains(&z) => [(x + 1.0) / 2.0 * size[0], (1.0 - y) / 2.0 * size[1]],
        _ => [-0.25 * size[1], size[1] * 1.25],
    }
}

/// The flare's brightness at a screen point (before tint).
fn flare_glow(at: [f32; 2], centre: [f32; 2], height: f32, i: f64) -> f32 {
    let (dx, dy) = (at[0] - centre[0], at[1] - centre[1]);
    let d = (dx * dx + dy * dy).sqrt() / height.max(1.0);
    let angle = dy.atan2(dx) as f64;
    let n = 4.0 * angle;
    let streak = 1.0 + 0.1 * (0.6 * (n * 1.7).sin() + 0.4 * (n * 3.1 + 1.3).sin());
    (1.0 / (16.0 * d as f64 + 2.5) * (10.0 * i).min(1.0) * streak + i) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intensity_curve() {
        assert!((intensity(0.0) - 0.0).abs() < 1e-12);
        assert!((intensity(2000.0) - 0.3).abs() < 1e-9);
        assert!((intensity(8000.0) - 1.0).abs() < 1e-9);
        assert!((intensity(10000.0) - 1.3).abs() < 1e-9);
        assert!((intensity(12000.0) - 1.6).abs() < 1e-9);
    }

    #[test]
    fn flare_centre_and_glow() {
        assert_eq!(flare_centre(Some([0.0, 0.0, 0.5]), [200.0, 100.0]), [100.0, 50.0]);
        assert_eq!(flare_centre(Some([1.0, 1.0, 0.5]), [200.0, 100.0]), [200.0, 0.0]);
        let behind = flare_centre(None, [200.0, 100.0]);
        assert!(behind[0] < 0.0 && behind[1] > 100.0);
        // At the centre: 1 / 2.5 x min(1, 10 I) x streak + I, streak within +-10 %.
        let g = flare_glow([100.0, 50.0], [100.0, 50.0], 100.0, 0.5);
        assert!(g > (0.4 * 0.9 + 0.5) as f32 - 1e-4 && g < (0.4 * 1.1 + 0.5) as f32 + 1e-4);
        assert!(flare_glow([200.0, 50.0], [100.0, 50.0], 100.0, 0.5) < g);
    }

    #[test]
    fn clock_bits_wrap() {
        assert_eq!(clock_bits(0.0, 256.0), 0);
        assert_eq!(clock_bits(128.0, 256.0), 0x8000);
        assert_eq!(clock_bits(256.0, 256.0), 0);
        assert!(clock_bits(255.999, 256.0) <= 0xFFFF);
    }
}
