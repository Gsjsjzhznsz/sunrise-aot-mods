//! The energy vault's shader look (14-visuals "Energy vault", 03 "Vault sphere colour"): the inner core, the fancy
//! and legacy shells, the stabilizer spheres and beams, the pylon sphere and pulse, and the energy node link beams.
//!
//! `BlockEntityDrawContext` cannot draw with a mod pipeline, so the block entity renders only *note* what to draw
//! here (`note_vault`, `note_pylon`, `note_node`). `prepare` turns every fresh note into pipeline quads (one batch
//! per pipeline) in `prepare_render_buffers`, and `draw` hands the batches to the matching world pass in
//! `render_level_stage`. A note lives for `FRESH` (a few frames) so it does not matter whether a frame submits
//! block entities before or after it prepares buffers; a block entity that stops being submitted disappears.
//!
//! Every pipeline is optional: when one cannot be built (or none are registered) `ready` is false and the block
//! entity renders keep drawing their textured quads instead.
//!
//! Shaders: `assets/sunnyevolution/shaders/core/*.fsh` (GLSL; the vertex stage is vanilla's
//! `minecraft:core/position_tex_color`).

use super::util::*;
use crate::logic::vault as vrules;
use crate::logic::nodes::Kind;
use crate::logic::{Dir, Tier};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How long a note stays drawn without being renewed by its block entity render.
const FRESH: Duration = Duration::from_millis(150);

// ---- Pipelines -------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pipe {
    /// Inner core: `energy_vault_base`, opaque, tinted by the fill colour.
    Core,
    /// Fancy shell: procedural bands with the overlay texture as detail, opaque with discard.
    Shell,
    /// Stabilizer inner sphere: `stabilizer_sphere`, opaque cyan.
    StabSphere,
    /// Stabilizer inner beam: `stabilizer_beam`, opaque, scrolling.
    StabBeam,
    /// Pylon sphere: `pylon_sphere_texture`, opaque, tinted.
    PylonSphere,
    /// Legacy shell: `energy_vault_overlay`, translucent.
    Legacy,
    /// Stabilizer outer sphere: `stabilizer_sphere`, cyan at alpha 0.5, translucent.
    StabGlass,
    /// Stabilizer outer beam: `stabilizer_beam`, white at alpha 32/255, translucent.
    StabGlow,
    /// Pylon pulse shell: `pylon_sphere_texture`, additive.
    PylonPulse,
    /// Node link beams by texture (14-visuals): Solarium `energy_beam_basic`, Corona `energy_beam_wyvern`,
    /// Radiant/Eclipse `energy_beam_draconic`, linker in hand `energy_beam_highlight`. Additive, scrolling.
    BeamBasic,
    BeamWyvern,
    BeamDraconic,
    BeamHighlight,
    /// Node end cap: `fx/white_orb` tinted like its beam, additive, camera-facing.
    NodeCap,
    /// The spark ring around a node: `fx/spark_strip` (8 frames side by side), additive, camera-facing.
    NodeSpark,
    /// The orb ring around a node: `fx/white_orb`, additive, camera-facing.
    NodeOrb,
}

/// Every pipeline in draw order: the opaque ones first (they write depth), then the blended ones.
const PIPES: [Pipe; 16] = [
    Pipe::Core,
    Pipe::Shell,
    Pipe::StabSphere,
    Pipe::StabBeam,
    Pipe::PylonSphere,
    Pipe::Legacy,
    Pipe::StabGlass,
    Pipe::StabGlow,
    Pipe::PylonPulse,
    Pipe::BeamBasic,
    Pipe::BeamWyvern,
    Pipe::BeamDraconic,
    Pipe::BeamHighlight,
    Pipe::NodeCap,
    Pipe::NodeSpark,
    Pipe::NodeOrb,
];

impl Pipe {
    fn id(self) -> &'static str {
        match self {
            Pipe::Core => "sunnyevolution:vault_core",
            Pipe::Shell => "sunnyevolution:vault_shell",
            Pipe::StabSphere => "sunnyevolution:stabilizer_sphere",
            Pipe::StabBeam => "sunnyevolution:stabilizer_beam",
            Pipe::PylonSphere => "sunnyevolution:pylon_sphere",
            Pipe::Legacy => "sunnyevolution:vault_legacy",
            Pipe::StabGlass => "sunnyevolution:stabilizer_glass",
            Pipe::StabGlow => "sunnyevolution:stabilizer_glow",
            Pipe::PylonPulse => "sunnyevolution:pylon_pulse",
            Pipe::BeamBasic => "sunnyevolution:node_beam_basic",
            Pipe::BeamWyvern => "sunnyevolution:node_beam_wyvern",
            Pipe::BeamDraconic => "sunnyevolution:node_beam_draconic",
            Pipe::BeamHighlight => "sunnyevolution:node_beam_highlight",
            Pipe::NodeCap => "sunnyevolution:node_cap",
            Pipe::NodeSpark => "sunnyevolution:node_spark",
            Pipe::NodeOrb => "sunnyevolution:node_orb",
        }
    }

    /// The fragment program (`assets/sunnyevolution/shaders/core/<name>.fsh`).
    fn fragment(self) -> &'static str {
        match self {
            Pipe::Shell => "sunnyevolution:core/vault_shell",
            _ => "sunnyevolution:core/fx_sprite",
        }
    }

    /// The block-atlas sprite the shader samples, if any.
    fn sprite(self) -> Option<&'static str> {
        match self {
            Pipe::Core => Some("sunnyevolution:block/energy_core/energy_vault_base"),
            Pipe::Legacy | Pipe::Shell => Some("sunnyevolution:block/energy_core/energy_vault_overlay"),
            Pipe::StabSphere | Pipe::StabGlass => Some("sunnyevolution:block/energy_core/stabilizer_sphere"),
            Pipe::StabBeam | Pipe::StabGlow => Some("sunnyevolution:block/energy_core/stabilizer_beam"),
            Pipe::PylonSphere | Pipe::PylonPulse => Some("sunnyevolution:block/pylon_sphere_texture"),
            Pipe::BeamBasic => Some("sunnyevolution:block/fx/energy_beam_basic"),
            Pipe::BeamWyvern => Some("sunnyevolution:block/fx/energy_beam_wyvern"),
            Pipe::BeamDraconic => Some("sunnyevolution:block/fx/energy_beam_draconic"),
            Pipe::BeamHighlight => Some("sunnyevolution:block/fx/energy_beam_highlight"),
            Pipe::NodeSpark => Some("sunnyevolution:block/fx/spark_strip"),
            Pipe::NodeOrb | Pipe::NodeCap => Some("sunnyevolution:block/fx/white_orb"),
        }
    }

    fn blend(self) -> PipelineBlend {
        match self {
            Pipe::Core | Pipe::Shell | Pipe::StabSphere | Pipe::StabBeam | Pipe::PylonSphere => PipelineBlend::Opaque,
            Pipe::Legacy | Pipe::StabGlass | Pipe::StabGlow => PipelineBlend::Translucent,
            Pipe::PylonPulse
            | Pipe::BeamBasic
            | Pipe::BeamWyvern
            | Pipe::BeamDraconic
            | Pipe::BeamHighlight
            | Pipe::NodeCap
            | Pipe::NodeSpark
            | Pipe::NodeOrb => PipelineBlend::Additive,
        }
    }

    fn opaque(self) -> bool {
        self.blend() == PipelineBlend::Opaque
    }

    /// Opaque pipelines draw after opaque features (both transparency modes). Blended ones draw after translucent
    /// blocks with classic transparency; with improved transparency (OIT) that stage does not run, so they draw
    /// after opaque features too, behind the opaque ones in submission order.
    fn stage(self, improved_transparency: bool) -> RenderLevelStage {
        if self.opaque() || improved_transparency {
            RenderLevelStage::AfterOpaqueFeatures
        } else {
            RenderLevelStage::AfterTranslucentBlocks
        }
    }
}

/// `Hooks::register_render_pipelines`: every pipeline, optional (a broken shader falls back to the quads).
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

/// Resolved pipeline handles; `None` until the first lookup after a (re)load. Shared, so the lookup per block entity
/// per frame copies a pointer, not the map (perf budget).
static HANDLES: Mutex<Option<Arc<HashMap<Pipe, RenderPipelineRef>>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn handles(host: &dyn ClientHost) -> Arc<HashMap<Pipe, RenderPipelineRef>> {
    let mut h = lock(&HANDLES);
    if h.is_none() {
        let assets = host.render_assets();
        let map = PIPES
            .iter()
            .filter_map(|&p| assets.render_pipeline(&ident(p.id())).ok().map(|r| (p, r)))
            .collect();
        *h = Some(Arc::new(map));
    }
    h.clone().unwrap_or_default()
}

/// Forget the handles (call from `client_resources_reloaded`; also done on a stale draw).
pub(crate) fn forget() {
    *lock(&HANDLES) = None;
    READY.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Whether every pipeline is built. When false the block entity renders draw their textured quads instead.
/// Whether every pipeline is built, as last found (0 not looked up since the last `forget`, 1 yes, 2 no): the
/// renders ask once per block entity per frame, so the answer is kept (perf budget: no lock, no map copy).
static READY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn ready(host: &dyn ClientHost) -> bool {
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

// ---- What the block entity renders noted ------------------------------------------------------------------------

struct VaultNote {
    tier: i32,
    fill: f64,
    /// Frame, inner, effect.
    colours: (u32, u32, u32),
    legacy: bool,
    /// Stabilizer block positions (empty while the stabilizers are not valid).
    stabs: Vec<[i32; 3]>,
}

struct PylonNote {
    /// The glass block the sphere sits in.
    glass: [i32; 3],
    /// The dye colour, 0x00C8FF when undyed (`pylon::beam_colour`).
    colour: u32,
    /// Input mode (the pylon feeds the vault): expanding pulse; output: contracting.
    input: bool,
    /// The linked vault controller.
    vault: [i32; 3],
    /// Transfer particle rate 0..20 (`pylon::transfer_rate`).
    rate: i32,
}

struct LinkNote {
    to: [i32; 3],
    /// Flow level 0..1 the beam's power eases toward.
    level: f64,
}

struct NodeNote {
    tier: Tier,
    kind: Kind,
    links: Vec<LinkNote>,
    /// Stored energy / buffer, 0..1 (the wireless sprites' power).
    fill: f64,
    /// A wireless node's machine links: (block, face, moved energy on the last service).
    machines: Vec<([i32; 3], i32, bool)>,
    /// `util::fingerprint` of the fields this note was built from: rebuilt only when they change.
    fp: u64,
}

#[derive(Default)]
struct Scene {
    vaults: HashMap<[i32; 3], (Instant, VaultNote)>,
    pylons: HashMap<[i32; 3], (Instant, PylonNote)>,
    nodes: HashMap<[i32; 3], (Instant, NodeNote)>,
    /// Eased beam power per link (from, to): (power, animation time of the last ease).
    power: HashMap<([i32; 3], [i32; 3]), (f64, f64)>,
    /// Whether the local player holds the node linker (the "wrench"): every link is shown, highlighted.
    wrench: bool,
    /// Each node's link targets as of the last frame, to spot a link made since.
    prev_links: HashMap<[i32; 3], HashSet<[i32; 3]>>,
    /// Just-made links and the animation time they appeared at (red flash for `FLASH_TICKS`).
    flash: HashMap<([i32; 3], [i32; 3]), f64>,
    /// Each pylon's link counter as last seen; a change queues a link beam.
    pylon_links: HashMap<[i32; 3], i32>,
    /// Pylons whose link beam is due (taken by the next `fx_sources`).
    link_bursts: Vec<[i32; 3]>,
    /// This view's prepared batches, drawn by `draw` at their stage.
    batches: Vec<(RenderLevelStage, PreparedWorldDraw)>,
}

static SCENE: LazyLock<Mutex<Scene>> = LazyLock::new(|| Mutex::new(Scene::default()));

/// Batches waiting for their stage; `draw` skips the scene lock when there are none (perf budget).
static BATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// From `render_vault`: note an active vault (an inactive one is dropped; its build guide stays in the BER).
pub(crate) fn note_vault(event: &BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt();
    let mut s = lock(&SCENE);
    if !get_b(nbt, "active") {
        s.vaults.remove(&event.pos);
        return;
    }
    let tier = get_i(nbt, "tier", 1).clamp(1, 8);
    let colours = get_ints(nbt, "colours");
    let colours = if get_b(nbt, "custom") && colours.len() == 3 {
        (colours[0] as u32 & 0xFFFFFF, colours[1] as u32 & 0xFFFFFF, colours[2] as u32 & 0xFFFFFF)
    } else {
        vrules::default_colours(tier as u8)
    };
    let stabs = if get_b(nbt, "ok_stabs") { get_positions(nbt, "stabs").into_iter().map(arr).collect() } else { Vec::new() };
    let note = VaultNote { tier, fill: get_i(nbt, "fill", 0) as f64 / 1000.0, colours, legacy: get_b(nbt, "legacy"), stabs };
    s.vaults.insert(event.pos, (Instant::now(), note));
}

/// From `render_pylon`: note a pylon linked to a vault.
pub(crate) fn note_pylon(host: &dyn ClientHost, event: &BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt();
    let mut s = lock(&SCENE);
    let dir = get_dir(nbt, "glass");
    let (Some(vault), Some(d)) = (get_pos(nbt, "vault"), dir) else {
        s.pylons.remove(&event.pos);
        return;
    };
    let link = get_i(nbt, "link", 0);
    if let Some(prev) = s.pylon_links.insert(event.pos, link)
        && prev != link
    {
        s.link_bursts.push(event.pos);
    }
    let o = d.offset();
    let glass = [event.pos[0] + o.x, event.pos[1] + o.y, event.pos[2] + o.z];
    // The pylon's "mode" property; missing reads as output, as the toggle does.
    let input = state_text(host, event.state).is_some_and(|st| st.contains("mode=input"));
    let colour = get_i(nbt, "beam", 0x00C8FF) as u32 & 0xFFFFFF;
    let rate = get_i(nbt, "rate", 0);
    s.pylons.insert(event.pos, (Instant::now(), PylonNote { glass, colour, input, vault: arr(vault), rate }));
}

/// From `render_node`: note a node and its links (each link drawn once, from the node with the smaller position).
pub(crate) fn note_node(event: &BlockEntitySubmitEvent<'_>) {
    let Some((tier, kind)) = super::nodes::node_of(event.block) else { return };
    let nbt = event.entity.nbt();
    // Unchanged fields: only the note's time moves (perf budget: no lists built per frame).
    let fp = fingerprint(nbt, &["flow", "E", "machines", "links"]) ^ ((tier as u64) << 56) ^ ((kind as u64) << 48);
    {
        let mut s = lock(&SCENE);
        if let Some((at, n)) = s.nodes.get_mut(&event.pos)
            && n.fp == fp
        {
            *at = Instant::now();
            return;
        }
    }
    let flows = get_ints(nbt, "flow");
    let cap = crate::logic::nodes::buffer(tier) as f64;
    let fill = (get_l(nbt, "E", 0) as f64 / cap).clamp(0.0, 1.0);
    let machines = if kind == Kind::Wireless {
        get_ints(nbt, "machines").chunks_exact(7).map(|m| ([m[0], m[1], m[2]], m[3], m[4] == 0)).collect()
    } else {
        Vec::new()
    };
    let links = get_positions(nbt, "links")
        .into_iter()
        .enumerate()
        .filter(|(_, q)| arr(*q) >= event.pos)
        .map(|(i, q)| {
            let flow = flows.get(i).copied().unwrap_or(0).max(0) as f64;
            LinkNote { to: arr(q), level: if flow > 0.0 { flow / (cap * 0.001 + flow) } else { 0.0 } }
        })
        .collect();
    lock(&SCENE).nodes.insert(event.pos, (Instant::now(), NodeNote { tier, kind, links, fill, machines, fp }));
}

// ---- Prepare and draw -----------------------------------------------------------------------------------------------

/// `Hooks::prepare_render_buffers`: build this view's quads and prepare one batch per pipeline.
pub(crate) fn prepare(host: &dyn ClientHost, event: &mut PrepareRenderBuffersEvent<'_>) {
    let view = event.view;
    // The client animation clock already carries the partial tick and holds on pause.
    let t = view.animation_time;
    let cam = view.camera_position();
    let oit = view.improved_transparency;
    let mut s = lock(&SCENE);
    s.batches.clear();
    BATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
    let now = Instant::now();
    s.vaults.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
    s.pylons.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
    s.nodes.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
    if s.vaults.is_empty() && s.pylons.is_empty() && s.nodes.is_empty() {
        s.power.clear();
        s.prev_links.clear();
        s.flash.clear();
        return;
    }
    let handles = handles(host);
    if handles.is_empty() {
        return;
    }
    let mut out: HashMap<Pipe, Vec<PipelineQuad>> = HashMap::new();
    for (p, (_, v)) in &s.vaults {
        vault_quads(&mut out, *p, v, t);
    }
    for (_, (_, p)) in &s.pylons {
        pylon_quads(&mut out, p, t);
    }
    node_quads(&mut out, &mut s, t, cam);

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
            Err(_) => {}
        }
    }
    BATCHED.store(!s.batches.is_empty(), std::sync::atomic::Ordering::Relaxed);
    drop(s);
    if stale {
        forget();
    }
}

/// `Hooks::render_level_stage`: draw the batches prepared for this stage, in pipeline order.
pub(crate) fn draw(event: &mut RenderLevelStageEvent<'_>) {
    if !BATCHED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let stage = event.stage;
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
    if let Some(pass) = event.context.world_pass() {
        for b in mine {
            let _ = pass.draw(b);
        }
    }
}

// ---- Vault ------------------------------------------------------------------------------------------------------------

/// The tier factor S (14-visuals size table): core diameter 1.3 S, shell diameter 1.4 S.
fn tier_factor(tier: i32) -> f64 {
    [1.1, 1.7, 2.3, 3.6, 5.5, 7.1, 8.6, 10.2][(tier.clamp(1, 8) - 1) as usize]
}

/// The tilted spin axis (0, 1, 0.5) normalised.
fn spin_axis() -> V {
    norm([0.0, 1.0, 0.5])
}

fn vault_quads(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, pos: [i32; 3], v: &VaultNote, t: f64) {
    let c = centre(pos);
    let s = tier_factor(v.tier);
    let axis = spin_axis();
    let mesh = geodesic(2);

    // Inner core: fill colour, brightness 140 + 100 |sin(t / 100)| of 240, 0.5 degree per tick.
    let fill = vrules::sphere_colour(v.tier as u8, v.fill);
    let bright = (140.0 + 100.0 * (t / 100.0).sin().abs()) / 240.0;
    let core_colour = argb(1.0, [fill[0] as f64 * bright, fill[1] as f64 * bright, fill[2] as f64 * bright]);
    let a = deg(0.5 * t);
    let r = 0.65 * s;
    emit_mesh(out.entry(Pipe::Core).or_default(), mesh, |p| add(c, scale(rotate(p, axis, a), r)), core_colour, false);

    // Shell: 0.25 degree per tick the other way.
    let a = -deg(0.25 * t);
    let r = 0.7 * s;
    let xf = |p: V| add(c, scale(rotate(p, axis, a), r));
    if v.legacy {
        let tint = if v.tier >= 8 { 0xFFF27300 } else { 0xFF33FFFF };
        emit_mesh(out.entry(Pipe::Legacy).or_default(), mesh, xf, tint, false);
    } else {
        // Three passes over the same faces; the alpha picks the band (see vault_shell.fsh).
        let (frame, inner, effect) = v.colours;
        let shell = out.entry(Pipe::Shell).or_default();
        emit_mesh(shell, mesh, xf, (0x40 << 24) | frame, true);
        emit_mesh(shell, mesh, xf, (0x80 << 24) | inner, true);
        emit_mesh(shell, mesh, xf, (0xC0 << 24) | effect, true);
    }

    for &sp in &v.stabs {
        stabilizer_quads(out, v.tier, centre(sp), c, t);
    }
}

fn stabilizer_quads(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, tier: i32, sc: V, vault: V, t: f64) {
    let to = sub(vault, sc);
    let dist = len(to);
    if dist < 1e-3 {
        return;
    }
    let n = scale(to, 1.0 / dist);
    let (a, b) = basis(n);
    let large = tier >= 5;
    // Local frame: x -> a, y (up) -> n (toward the vault), z -> b.
    let local = |p: V, across: f64, along: f64| add(sc, add(add(scale(a, p[0] * across), scale(n, p[1] * along)), scale(b, p[2] * across)));

    // Spheres: inner 0.9 x size opaque cyan at +1 degree per tick, outer 1.1 x at alpha 0.5 at -0.5 degree.
    let (across, along) = if large { (1.2, 0.5) } else { (0.45, 0.45) };
    let ico = geodesic(0);
    let up = [0.0, 1.0, 0.0];
    let ai = deg(t);
    emit_mesh(out.entry(Pipe::StabSphere).or_default(), ico, |p| local(rotate(p, up, ai), across * 0.9, along * 0.9), 0xFF00FFFF, false);
    let ao = -deg(0.5 * t);
    emit_mesh(out.entry(Pipe::StabGlass).or_default(), ico, |p| local(rotate(p, up, ao), across * 1.1, along * 1.1), 0x8000FFFF, false);

    // Inner beam: two square prisms (the second turned 44 degrees), corners 0.2 (large 0.7) from the axis,
    // stabilizer centre to 0.5 short of the vault centre, 2.5 repeats per block scrolling 0.08 block per tick
    // toward the vault, spinning 2.15 degrees per tick.
    let r = if large { 0.7 } else { 0.2 };
    let spin = deg(2.15 * t);
    let scroll = (0.08 * t * 2.5).fract();
    let length = (dist - 0.5).max(0.0);
    let inner = out.entry(Pipe::StabBeam).or_default();
    for k in 0..2 {
        let start = spin + deg(44.0 * k as f64);
        tube(inner, sc, n, (a, b), 0.0, length, r, r, 4, start, 2.5, scroll, 0xFFFFFFFF);
    }

    // Outer beam: white at alpha 32, from 0.4 to the vault centre, twice the scroll speed. Small: a square tube
    // turned 45 degrees, radius 0.35. Large: a 12-sided cone 1.225 -> 3.5 x (0.5 + 0.1 (tier - 5)), 0.6 deg/tick.
    let scroll = (0.16 * t * 2.5).fract();
    let glow = out.entry(Pipe::StabGlow).or_default();
    if large {
        let r1 = 3.5 * (0.5 + 0.1 * (tier - 5) as f64);
        tube(glow, sc, n, (a, b), 0.4, dist, 1.225, r1, 12, deg(0.6 * t), 2.5, scroll, 0x20FFFFFF);
    } else {
        tube(glow, sc, n, (a, b), 0.4, dist, 0.35, 0.35, 4, deg(45.0), 2.5, scroll, 0x20FFFFFF);
    }
}

/// A `sides`-sided tube (or cone) along `n` from `d0` to `d1` blocks past `from`, radius `r0` -> `r1`, its first
/// corner at angle `start`; the texture repeats `per_block` times per block along it, shifted back by `scroll`.
#[allow(clippy::too_many_arguments)]
fn tube(out: &mut Vec<PipelineQuad>, from: V, n: V, (a, b): (V, V), d0: f64, d1: f64, r0: f64, r1: f64, sides: usize, start: f64, per_block: f64, scroll: f64, colour: u32) {
    if d1 <= d0 {
        return;
    }
    let corner = |j: usize, d: f64, r: f64| {
        let th = start + 2.0 * PI * j as f64 / sides as f64;
        add(add(from, scale(n, d)), add(scale(a, r * th.cos()), scale(b, r * th.sin())))
    };
    let (v0, v1) = ((d0 * per_block - scroll) as f32, (d1 * per_block - scroll) as f32);
    for j in 0..sides {
        let corners = [corner(j, d1, r1), corner(j, d0, r0), corner(j + 1, d0, r0), corner(j + 1, d1, r1)];
        out.push(PipelineQuad::new(corners, [[0.0, v1], [0.0, v0], [1.0, v0], [1.0, v1]], colour));
    }
}

// ---- Pylon ------------------------------------------------------------------------------------------------------------

fn pylon_quads(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, p: &PylonNote, t: f64) {
    let c = centre(p.glass);
    let axis = spin_axis();
    let mesh = geodesic(1);
    let undyed = p.colour == 0x00C8FF;
    let tint = if undyed { 0x005EFA } else { p.colour };
    let a = deg(2.0 * t);
    // Sphere: diameter 0.7, opaque, 2 degrees per tick.
    emit_mesh(out.entry(Pipe::PylonSphere).or_default(), mesh, |q| add(c, scale(rotate(q, axis, a), 0.35)), 0xFF000000 | tint, false);

    // Pulse: 35-tick cycle, p 0 -> 1 over 30 ticks (backwards in output mode), then 5 ticks unseen.
    let phase = t.rem_euclid(35.0);
    if phase >= 30.0 {
        return;
    }
    let mut k = phase / 30.0;
    if !p.input {
        k = 1.0 - k;
    }
    let (rgb, alpha) = if undyed {
        ([1.0 - k, 0.96, 0.98], 1.0 - k)
    } else {
        let d = unpack(p.colour);
        ([d[0] * (1.0 - k), d[1], d[2]], 1.0 - k * k)
    };
    let r = 0.35 * (1.0 + k);
    emit_mesh(out.entry(Pipe::PylonPulse).or_default(), mesh, |q| add(c, scale(rotate(q, axis, a), r)), argb(alpha, rgb), false);
}

// ---- Node beams -------------------------------------------------------------------------------------------------------

pub(crate) fn tier_colour(tier: Tier) -> [f64; 3] {
    match tier {
        Tier::Solarium => [0.0, 0.8, 1.0],
        Tier::Corona => [0.8, 0.1, 1.0],
        Tier::Radiant | Tier::Eclipse => [1.0, 0.7, 0.2],
    }
}

/// How long a just-made link flashes red while the wrench is held (not in the spec: "remaining flash ticks" only).
const FLASH_TICKS: f64 = 20.0;

fn node_quads(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, s: &mut Scene, t: f64, cam: V) {
    let Scene { nodes, power, wrench, prev_links, flash, .. } = s;
    let wrench = *wrench;

    // A link that was not in the node's list on the previous frame is new: it flashes. A node seen for the first
    // time (or back in view) has no previous list, so loading a chunk flashes nothing.
    for (from, (_, node)) in nodes.iter() {
        let set: HashSet<[i32; 3]> = node.links.iter().map(|l| l.to).collect();
        if let Some(prev) = prev_links.get(from) {
            for to in &set {
                if !prev.contains(to) {
                    flash.insert((*from, *to), t);
                }
            }
        }
        prev_links.insert(*from, set);
    }
    prev_links.retain(|k, _| nodes.contains_key(k));
    flash.retain(|_, start| (0.0..FLASH_TICKS).contains(&(t - *start)));

    let mut seen = Vec::new();
    for (from, (_, node)) in nodes.iter() {
        node_sparks(out, centre(*from), node, t, cam);
        // The beam texture by tier; Corona's is drawn with the green channel at 0.3, the others white.
        let (tier_pipe, tier_rgb) = match node.tier {
            Tier::Solarium => (Pipe::BeamBasic, [1.0, 1.0, 1.0]),
            Tier::Corona => (Pipe::BeamWyvern, [1.0, 0.3, 1.0]),
            Tier::Radiant | Tier::Eclipse => (Pipe::BeamDraconic, [1.0, 1.0, 1.0]),
        };
        for link in &node.links {
            let key = (*from, link.to);
            seen.push(key);
            // Power eases toward the flow level at 5 % per tick; hidden at 0.
            let (pw, last) = power.entry(key).or_insert((link.level, t));
            let dt = (t - *last).clamp(0.0, 20.0);
            *pw += (link.level - *pw) * (1.0 - 0.95f64.powf(dt));
            *last = t;
            let pw = *pw;
            // Wrench in hand: every link at full width 0.1 in the highlight blue; a just-made one red and wider
            // (0.1 + 0.005 x remaining flash ticks).
            let (pipe, w, rgb) = if wrench {
                match flash.get(&key) {
                    Some(start) => (Pipe::BeamHighlight, 0.1 + 0.005 * (FLASH_TICKS - (t - start)).max(0.0), [1.0, 0.0, 0.0]),
                    None => (Pipe::BeamHighlight, 0.1, [0.0, 0.0, 1.0]),
                }
            } else if pw < 0.005 {
                continue;
            } else {
                (tier_pipe, 0.1 * pw, tier_rgb)
            };
            let (a, b) = (centre(*from), centre(link.to));
            let colour = argb(1.0, rgb);
            beam(out.entry(pipe).or_default(), a, b, w, t, colour);
            // The end caps glow in the colour the beam reads as (the tier colour under an untinted texture).
            let cap_colour = if pipe == tier_pipe { argb(1.0, tier_colour(node.tier)) } else { colour };
            let caps = out.entry(Pipe::NodeCap).or_default();
            cap(caps, a, 2.0 * w, cam, cap_colour);
            if nodes.contains_key(&link.to) {
                cap(caps, b, 2.0 * w, cam, cap_colour);
            }
        }
    }
    power.retain(|k, _| seen.contains(k));
}

/// The rings around a node: 20 to 100 tiny sparks in the tier colour on radius 0.4 (100 up to 4.5 blocks away, 20
/// from 25), larger with distance so they stay visible, and a second, tilted ring of 6 orbs turning the other way,
/// cyan (red for a wireless node). Each spark shows one of the 8 spark frames, cycling (offset per spark) every 2
/// ticks, so the ring twinkles; the orbs are the white orb sprite tinted.
fn node_sparks(out: &mut HashMap<Pipe, Vec<PipelineQuad>>, at: V, node: &NodeNote, t: f64, cam: V) {
    let d = len(sub(cam, at));
    if d > 48.0 {
        return;
    }
    let k = ((d - 4.5) / 20.5).clamp(0.0, 1.0);
    let n = (100.0 - 80.0 * k).round() as usize;
    let spark = argb(0.9, tier_colour(node.tier));
    let spin = deg(3.0 * t);
    for i in 0..n {
        let th = 2.0 * PI * i as f64 / n as f64 + spin;
        // A loose band: the latitude wobbles a little per spark; the radius stays 0.4.
        let lat = 0.2 * (i as f64 * 2.4 + 0.15 * t).sin();
        let p = [0.4 * lat.cos() * th.cos(), 0.4 * lat.sin(), 0.4 * lat.cos() * th.sin()];
        let frame = (i + (t / 2.0) as usize) % 8;
        cap_frame(out.entry(Pipe::NodeSpark).or_default(), add(at, p), 0.02 + 0.03 * k, cam, spark, frame, 8);
    }
    let orb = argb(0.95, if node.kind == Kind::Wireless { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 1.0] });
    let tilt = norm([1.0, 0.0, 0.3]);
    let spin = -deg(2.0 * t);
    for i in 0..6 {
        let th = 2.0 * PI * i as f64 / 6.0 + spin;
        let p = rotate([0.4 * th.cos(), 0.0, 0.4 * th.sin()], tilt, deg(60.0));
        cap(out.entry(Pipe::NodeOrb).or_default(), add(at, p), 0.045 + 0.03 * k, cam, orb);
    }
}

// ---- What the client particles read -------------------------------------------------------------------------------

/// From the client tick: whether the local player holds the node linker.
pub(crate) fn set_wrench(held: bool) {
    lock(&SCENE).wrench = held;
}

/// A stabilizer of an active vault, for the particle streams.
pub(crate) struct StabSource {
    pub tier: i32,
    pub stab: [i32; 3],
    pub vault: V,
}

/// A wireless node with its active machine links, for the travelling sprites.
pub(crate) struct WirelessSource {
    pub at: [i32; 3],
    pub tier: Tier,
    pub fill: f64,
    /// (machine block, face) of every link that moved energy on its last service.
    pub active: Vec<([i32; 3], i32)>,
}

/// A linked pylon, for the transfer particles and the link beam.
pub(crate) struct PylonSource {
    /// The sphere centre (the glass block centre).
    pub sphere: V,
    pub vault: V,
    /// The vault tier (1..8; 1 when the vault is not in view).
    pub tier: i32,
    pub rate: i32,
    pub input: bool,
    /// Particle colour: the dye colour, cyan (0, 200, 255) when undyed.
    pub colour: u32,
    /// Its link beam is due this tick.
    pub burst: bool,
}

/// The vault stabilizers, wireless nodes and pylons the block entity renders noted lately (so only ones in view).
pub(crate) fn fx_sources() -> (Vec<StabSource>, Vec<WirelessSource>, Vec<PylonSource>) {
    let mut s = lock(&SCENE);
    // Nothing drawn lately: the same empty result without walking the scene (perf budget).
    if s.vaults.is_empty() && s.nodes.is_empty() && s.pylons.is_empty() {
        s.link_bursts.clear();
        s.pylon_links.clear();
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let bursts = std::mem::take(&mut s.link_bursts);
    let now = Instant::now();
    let fresh = |at: &Instant| now.duration_since(*at) <= FRESH;
    let mut stabs = Vec::new();
    for (p, (at, v)) in &s.vaults {
        if fresh(at) {
            stabs.extend(v.stabs.iter().map(|&sp| StabSource { tier: v.tier, stab: sp, vault: centre(*p) }));
        }
    }
    let mut wireless = Vec::new();
    for (p, (at, n)) in &s.nodes {
        if fresh(at) && n.kind == Kind::Wireless {
            let active = n.machines.iter().filter(|m| m.2).map(|m| (m.0, m.1)).collect();
            wireless.push(WirelessSource { at: *p, tier: n.tier, fill: n.fill, active });
        }
    }
    let mut pylons = Vec::new();
    for (p, (at, n)) in &s.pylons {
        let burst = bursts.contains(p);
        if fresh(at) && (n.rate > 0 || burst) {
            let tier = s.vaults.get(&n.vault).map_or(1, |(_, v)| v.tier.clamp(1, 8));
            pylons.push(PylonSource { sphere: centre(n.glass), vault: centre(n.vault), tier, rate: n.rate, input: n.input, colour: n.colour, burst });
        }
    }
    let s = &mut *s;
    let seen = &s.pylons;
    s.pylon_links.retain(|k, _| seen.contains_key(k));
    (stabs, wireless, pylons)
}

/// Four crossed quads (0, 90, 45, -45 degrees around the line), half width `w`; one repeat per 5 blocks scrolling
/// 1/15 repeat per tick.
fn beam(out: &mut Vec<PipelineQuad>, from: V, to: V, w: f64, t: f64, colour: u32) {
    let d = sub(to, from);
    let l = len(d);
    if l < 1e-3 {
        return;
    }
    let n = scale(d, 1.0 / l);
    let (a, b) = basis(n);
    let scroll = (t / 15.0).fract() as f32;
    let (v0, v1) = (-scroll, (l / 5.0) as f32 - scroll);
    for th in [0.0f64, 90.0, 45.0, -45.0] {
        let th = th.to_radians();
        let o = scale(add(scale(a, th.cos()), scale(b, th.sin())), w);
        let corners = [sub(from, o), sub(to, o), add(to, o), add(from, o)];
        out.push(PipelineQuad::new(corners, [[0.0, v0], [0.0, v1], [1.0, v1], [1.0, v0]], colour));
    }
}

/// A camera-facing square of half size `h` at `at`.
fn cap(out: &mut Vec<PipelineQuad>, at: V, h: f64, cam: V, colour: u32) {
    cap_frame(out, at, h, cam, colour, 0, 1);
}

/// A camera-facing square showing frame `frame` of `frames` laid side by side in the sprite (inset half a texel of
/// an 8-pixel frame, so a neighbouring frame never bleeds in).
fn cap_frame(out: &mut Vec<PipelineQuad>, at: V, h: f64, cam: V, colour: u32, frame: usize, frames: usize) {
    let to_cam = sub(cam, at);
    if len(to_cam) < 1e-3 {
        return;
    }
    let f = norm(to_cam);
    let (right, up) = basis(f);
    let (r, u) = (scale(right, h), scale(up, h));
    let corners = [add(sub(at, r), u), sub(sub(at, r), u), sub(add(at, r), u), add(add(at, r), u)];
    if frames <= 1 {
        out.push(PipelineQuad::spanning(corners, colour));
        return;
    }
    let inset = 0.5 / (8.0 * frames as f32);
    let (u0, u1) = (frame as f32 / frames as f32 + inset, (frame + 1) as f32 / frames as f32 - inset);
    out.push(PipelineQuad::new(corners, [[u0, 0.0625], [u0, 0.9375], [u1, 0.9375], [u1, 0.0625]], colour));
}

// ---- Meshes and maths ---------------------------------------------------------------------------------------------

pub(crate) type V = [f64; 3];

pub(crate) fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn scale(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(crate) fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
pub(crate) fn norm(a: V) -> V {
    let l = len(a);
    if l < 1e-12 { [0.0, 1.0, 0.0] } else { scale(a, 1.0 / l) }
}
pub(crate) fn centre(p: [i32; 3]) -> V {
    [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]
}
/// Degrees (any size) to radians, wrapped to one turn so large tick counts keep their precision.
pub(crate) fn deg(d: f64) -> f64 {
    d.rem_euclid(360.0).to_radians()
}

/// Rotate `v` about the unit `axis` by `angle` radians (Rodrigues).
pub(crate) fn rotate(v: V, axis: V, angle: f64) -> V {
    let (s, c) = angle.sin_cos();
    add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)))
}

/// Two unit vectors perpendicular to the unit `n` and to each other.
pub(crate) fn basis(n: V) -> (V, V) {
    let up = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let a = norm(cross(n, up));
    (a, cross(n, a))
}

fn unpack(rgb: u32) -> [f64; 3] {
    [(rgb >> 16 & 0xFF) as f64 / 255.0, (rgb >> 8 & 0xFF) as f64 / 255.0, (rgb & 0xFF) as f64 / 255.0]
}

fn argb(a: f64, rgb: [f64; 3]) -> u32 {
    let ch = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(a) << 24) | (ch(rgb[0]) << 16) | (ch(rgb[1]) << 8) | ch(rgb[2])
}

/// Each triangle maps onto the texture-space triangle (0,0) (0,1) (1,1) (one diagonal half of the square), inset a
/// little so the sprite lookup never wraps at 1.
const TRI_UV: [[f32; 2]; 3] = [[0.001, 0.001], [0.001, 0.999], [0.999, 0.999]];

/// Emit each unit triangle of `mesh`, moved by `xf`, as a pipeline quad with its last corner doubled. With
/// `face_ids`, u is offset by 4 x the face index (the shell shader's per-face seed).
fn emit_mesh(out: &mut Vec<PipelineQuad>, mesh: &[[V; 3]], xf: impl Fn(V) -> V, colour: u32, face_ids: bool) {
    out.reserve(mesh.len());
    for (i, tri) in mesh.iter().enumerate() {
        let du = if face_ids { 4.0 * i as f32 } else { 0.0 };
        let uv = TRI_UV.map(|[u, v]| [u + du, v]);
        let (a, b, c) = (xf(tri[0]), xf(tri[1]), xf(tri[2]));
        out.push(PipelineQuad::new([a, b, c, c], [uv[0], uv[1], uv[2], uv[2]], colour));
    }
}

/// A unit geodesic sphere: an icosahedron subdivided `level` times (0: 20 faces, 1: 80, 2: 320).
fn geodesic(level: usize) -> &'static [[V; 3]] {
    static MESHES: [OnceLock<Vec<[V; 3]>>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let level = level.min(2);
    MESHES[level].get_or_init(|| {
        let g = (1.0 + 5f64.sqrt()) / 2.0;
        let v: [V; 12] = [
            [-1.0, g, 0.0], [1.0, g, 0.0], [-1.0, -g, 0.0], [1.0, -g, 0.0],
            [0.0, -1.0, g], [0.0, 1.0, g], [0.0, -1.0, -g], [0.0, 1.0, -g],
            [g, 0.0, -1.0], [g, 0.0, 1.0], [-g, 0.0, -1.0], [-g, 0.0, 1.0],
        ];
        const F: [[usize; 3]; 20] = [
            [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
            [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
            [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
            [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
        ];
        let mut tris: Vec<[V; 3]> = F.iter().map(|f| [norm(v[f[0]]), norm(v[f[1]]), norm(v[f[2]])]).collect();
        for _ in 0..level {
            let mut next = Vec::with_capacity(tris.len() * 4);
            for [a, b, c] in tris {
                let ab = norm(scale(add(a, b), 0.5));
                let bc = norm(scale(add(b, c), 0.5));
                let ca = norm(scale(add(c, a), 0.5));
                next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
            }
            tris = next;
        }
        tris
    })
}

// ---- Field guide scenes -------------------------------------------------------------------------------------------
//
// A GuideME scene (`nbt='{scene:1,...}'` on the controller, `{guide:1,...}` on a pylon or large stabilizer) has no
// world passes and no world: its block entity renders call these instead of noting into `SCENE`. They draw the
// formed look with the block entity's own quads, in the block's frame (the controller's corner is 0,0,0), from the
// same sizes, colours and spins as the pipelines above. What a quad cannot do: additive blending (the pylon pulse
// is drawn alpha-blended), alpha from the vertex colour (a translucent layer picks texels of the alpha it needs from
// the overlay sprite), and the stabilizer glow sleeve (white at alpha 32: left out, see `guide_stabilizer`).

const CORE_SPRITE: &str = "sunnyevolution:block/energy_core/energy_vault_base";
const OVERLAY_SPRITE: &str = "sunnyevolution:block/energy_core/energy_vault_overlay";
const STAB_SPHERE_SPRITE: &str = "sunnyevolution:block/energy_core/stabilizer_sphere";
const STAB_BEAM_SPRITE: &str = "sunnyevolution:block/energy_core/stabilizer_beam";
const PYLON_SPRITE: &str = "sunnyevolution:block/pylon_sphere_texture";
/// The pipelines' per-triangle mapping (`TRI_UV`) in texels of 16: (0,0) (0,1) (1,1), inset a little.
const TRI_UV16: [f32; 4] = [0.016, 0.016, 15.984, 15.984];
/// Four fully white, opaque texels of `stabilizer_sphere` (its top-left corner): a flat colour under a tint.
const WHITE_UV: [f32; 4] = [0.5, 0.5, 3.5, 3.5];

/// Scene SNBT int lists: an IntArray (`[I; 5, 0, 0]`) or a plain list of ints (`[5, 0, 0]`).
pub(crate) fn scene_ints(nbt: &Compound, key: &str) -> Vec<i32> {
    match nbt.get(&j(key)) {
        Some(Tag::IntArray(a)) => a.to_vec(),
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Int(v) => Some(*v),
                Tag::Short(v) => Some(*v as i32),
                Tag::Byte(v) => Some(*v as i32),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn f32v(p: V) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}

fn scale_rgb(c: u32, k: f64) -> u32 {
    let ch = |s: u32| ((((c >> s) & 0xFF) as f64 * k).round().clamp(0.0, 255.0) as u32) << s;
    ch(16) | ch(8) | ch(0)
}

/// A triangle as a quad with its last corner doubled.
fn tri(draw: &mut dyn BlockEntityDrawContext, sprite: &str, p: [[f32; 3]; 3], uv: [f32; 4], tint: u32) {
    draw.quad(sprite, [p[0], p[1], p[2], p[2]], uv, tint);
}

/// Every triangle of `mesh` moved by `xf`.
fn mesh_tris(draw: &mut dyn BlockEntityDrawContext, mesh: &[[V; 3]], xf: impl Fn(V) -> V, sprite: &str, uv: [f32; 4], tint: u32) {
    for t in mesh {
        tri(draw, sprite, [f32v(xf(t[0])), f32v(xf(t[1])), f32v(xf(t[2]))], uv, tint);
    }
}

/// A small UV rectangle of the overlay sprite whose texels have about `alpha` (row 8 runs from 0.80 down to 0.15),
/// for a translucent layer; None below 0.1 (not drawn).
fn overlay_uv(alpha: f64) -> Option<[f32; 4]> {
    const COLS: [(f32, f64); 7] = [(6.0, 0.80), (7.0, 0.76), (8.0, 0.70), (9.0, 0.54), (10.0, 0.32), (11.0, 0.22), (12.0, 0.15)];
    if alpha < 0.1 {
        return None;
    }
    let (x, _) = COLS.iter().copied().min_by(|a, b| (a.1 - alpha).abs().total_cmp(&(b.1 - alpha).abs()))?;
    Some([x + 0.3, 8.3, x + 0.7, 8.7])
}

/// The formed vault of a scene (14-visuals "Energy vault"): the inner core, the fancy or legacy shell, and the
/// stabilizer spheres and beams toward the offsets in `offsets` (x, y, z triples from the controller).
/// SNBT: `tier` (1..8), `fill` (0..1000), `legacy`, `custom` + `colours` (frame, inner, effect), `offsets`.
pub(crate) fn guide_vault(draw: &mut dyn BlockEntityDrawContext, nbt: &Compound) {
    let t = draw.animation_time();
    let tier = get_i(nbt, "tier", 1).clamp(1, 8);
    let s = tier_factor(tier);
    let c: V = [0.5, 0.5, 0.5];
    let axis = spin_axis();
    let mesh = geodesic(2);
    draw.unlit(true);
    draw.set_light(0xF000F0);

    // Inner core: fill colour times the brightness pulse, 0.5 degree per tick. The pipeline draws the sprite opaque
    // (its clear texels black): a black ball just inside stands in for those texels.
    let fill = vrules::sphere_colour(tier as u8, (get_i(nbt, "fill", 0).clamp(0, 1000) as f64) / 1000.0);
    let bright = (140.0 + 100.0 * (t / 100.0).sin().abs()) / 240.0;
    let core = argb(1.0, [fill[0] as f64 * bright, fill[1] as f64 * bright, fill[2] as f64 * bright]) & 0xFF_FFFF;
    let a = deg(0.5 * t);
    let r = 0.65 * s;
    mesh_tris(draw, mesh, |p| add(c, scale(rotate(p, axis, a), 0.99 * r)), STAB_SPHERE_SPRITE, WHITE_UV, 0x000000);
    mesh_tris(draw, mesh, |p| add(c, scale(rotate(p, axis, a), r)), CORE_SPRITE, TRI_UV16, core);

    // Shell: 0.25 degree per tick the other way.
    let a = -deg(0.25 * t);
    let r = 0.7 * s;
    let xf = |p: V| add(c, scale(rotate(p, axis, a), r));
    if get_b(nbt, "legacy") {
        let tint = if tier >= 8 { 0xF27300 } else { 0x33FFFF };
        mesh_tris(draw, mesh, xf, OVERLAY_SPRITE, TRI_UV16, tint);
    } else {
        let cs = get_ints(nbt, "colours");
        let (frame, inner, effect) = if get_b(nbt, "custom") && cs.len() == 3 {
            (cs[0] as u32 & 0xFF_FFFF, cs[1] as u32 & 0xFF_FFFF, cs[2] as u32 & 0xFF_FFFF)
        } else {
            vrules::default_colours(tier as u8)
        };
        // The shell shader's bands by edge distance e (0 on a face's border, 1 at its middle): frame 0-0.094 and
        // 0.281-0.3125, the inner band between (its facets darken by 0..0.3: 0.85 on average), and the effect
        // colour's flowing contour lines, here one thin ring in the face's open interior.
        let bands = [(0.0, 0.094, frame), (0.094, 0.281, scale_rgb(inner, 0.85)), (0.281, 0.3125, frame), (0.52, 0.6, effect)];
        for f in mesh {
            let m = scale(add(add(f[0], f[1]), f[2]), 1.0 / 3.0);
            let at = |k: usize, e: f64| f32v(xf(add(f[k], scale(sub(m, f[k]), e))));
            for &(e0, e1, tint) in &bands {
                for (i, k) in [(0usize, 1usize), (1, 2), (2, 0)] {
                    draw.quad(STAB_SPHERE_SPRITE, [at(i, e0), at(k, e0), at(k, e1), at(i, e1)], WHITE_UV, tint);
                }
            }
        }
    }

    let offsets = scene_ints(nbt, "offsets");
    for o in offsets.chunks_exact(3) {
        guide_stabilizer(draw, tier, add(c, [o[0] as f64, o[1] as f64, o[2] as f64]), c, t);
    }
}

/// One stabilizer's spheres and beams (as `stabilizer_quads`), drawn by the scene's vault.
fn guide_stabilizer(draw: &mut dyn BlockEntityDrawContext, tier: i32, sc: V, vault: V, t: f64) {
    let to = sub(vault, sc);
    let dist = len(to);
    if dist < 1e-3 {
        return;
    }
    let n = scale(to, 1.0 / dist);
    let (a, b) = basis(n);
    let large = tier >= 5;
    let local = |p: V, across: f64, along: f64| add(sc, add(add(scale(a, p[0] * across), scale(n, p[1] * along)), scale(b, p[2] * across)));

    // Spheres: inner 0.9 x size opaque cyan at +1 degree per tick, outer 1.1 x at alpha 0.5 at -0.5 degree.
    let (across, along) = if large { (1.2, 0.5) } else { (0.45, 0.45) };
    let ico = geodesic(0);
    let up = [0.0, 1.0, 0.0];
    let ai = deg(t);
    mesh_tris(draw, ico, |p| local(rotate(p, up, ai), across * 0.9, along * 0.9), STAB_SPHERE_SPRITE, TRI_UV16, 0x00FFFF);
    if let Some(uv) = overlay_uv(0.5) {
        let ao = -deg(0.5 * t);
        mesh_tris(draw, ico, |p| local(rotate(p, up, ao), across * 1.1, along * 1.1), OVERLAY_SPRITE, uv, 0x00FFFF);
    }

    // Inner beam: two square prisms (the second turned 44 degrees), corners 0.2 (large 0.7) from the axis, from the
    // stabilizer centre to 0.5 short of the vault centre, 2.5 repeats per block scrolling toward the vault at 0.08
    // block per tick, spinning 2.15 degrees per tick. The outer glow sleeve (white at alpha 32/255) is left out: a
    // block entity quad takes no vertex alpha and the overlay's faintest texels are 0.15.
    let r = if large { 0.7 } else { 0.2 };
    let spin = deg(2.15 * t);
    let scroll = (0.08 * t * 2.5).fract();
    let length = (dist - 0.5).max(0.0);
    for k in 0..2 {
        let start = spin + deg(44.0 * k as f64);
        guide_tube(draw, STAB_BEAM_SPRITE, sc, n, (a, b), (0.0, length), (r, r), 4, start, 2.5, scroll, 0xFFFFFF);
    }
}

/// `tube` with block entity quads: a `sides`-sided tube along `n` from `d.0` to `d.1` blocks past `from`, radius
/// `r.0` -> `r.1`, its first corner at angle `start`. A sprite does not repeat inside one quad, so the tube is cut
/// where the texture repeats (`per_block` times per block, shifted back by `scroll`).
#[allow(clippy::too_many_arguments)]
fn guide_tube(draw: &mut dyn BlockEntityDrawContext, sprite: &str, from: V, n: V, (a, b): (V, V), d: (f64, f64), r: (f64, f64), sides: usize, start: f64, per_block: f64, scroll: f64, tint: u32) {
    let (d0, d1) = d;
    if d1 <= d0 {
        return;
    }
    let radius = |at: f64| r.0 + (r.1 - r.0) * (at - d0) / (d1 - d0);
    let corner = |j: usize, at: f64| {
        let th = start + 2.0 * PI * j as f64 / sides as f64;
        let rr = radius(at);
        f32v(add(add(from, scale(n, at)), add(scale(a, rr * th.cos()), scale(b, rr * th.sin()))))
    };
    let (v0, v1) = (d0 * per_block - scroll, d1 * per_block - scroll);
    let mut k = v0.floor();
    while k < v1 {
        let (va, vb) = (v0.max(k), v1.min(k + 1.0));
        if vb - va > 1e-4 {
            let (da, db) = ((va + scroll) / per_block, (vb + scroll) / per_block);
            let uv = [0.0, ((va - k) * 16.0) as f32, 16.0, ((vb - k) * 16.0) as f32];
            for j in 0..sides {
                // Outward: down the beam, then back around (the basis a, b, n is right-handed).
                draw.quad(sprite, [corner(j + 1, da), corner(j + 1, db), corner(j, db), corner(j, da)], uv, tint);
            }
        }
        k += 1.0;
    }
}

/// A scene pylon's sphere and pulse (14-visuals "Vault pylon") centred on `at` (blocks from the pylon's corner).
/// `colour`: the pylon's `beam` (0x00C8FF undyed); `input`: its mode (expanding pulse, else contracting).
pub(crate) fn guide_pylon(draw: &mut dyn BlockEntityDrawContext, at: V, colour: u32, input: bool) {
    let t = draw.animation_time();
    let axis = spin_axis();
    let mesh = geodesic(1);
    let undyed = colour == 0x00C8FF;
    let tint = if undyed { 0x005EFA } else { colour };
    let a = deg(2.0 * t);
    draw.unlit(true);
    draw.set_light(0xF000F0);
    // Sphere: diameter 0.7, 2 degrees per tick. The pipeline draws the sprite opaque; it is about 0.37 alpha, so the
    // sprite's dark base colour (0x24) sits just inside as an opaque ball.
    mesh_tris(draw, mesh, |q| add(at, scale(rotate(q, axis, a), 0.345)), STAB_SPHERE_SPRITE, WHITE_UV, scale_rgb(tint, 0x24 as f64 / 255.0));
    mesh_tris(draw, mesh, |q| add(at, scale(rotate(q, axis, a), 0.35)), PYLON_SPRITE, TRI_UV16, tint);

    // Pulse: 35-tick cycle, p 0 -> 1 over 30 ticks (backwards in output mode), then 5 ticks unseen.
    let phase = t.rem_euclid(35.0);
    if phase >= 30.0 {
        return;
    }
    let mut k = phase / 30.0;
    if !input {
        k = 1.0 - k;
    }
    let (rgb, alpha) = if undyed {
        ([1.0 - k, 0.96, 0.98], 1.0 - k)
    } else {
        let d = unpack(colour);
        ([d[0] * (1.0 - k), d[1], d[2]], 1.0 - k * k)
    };
    let Some(uv) = overlay_uv(alpha) else { return };
    let r = 0.35 * (1.0 + k);
    mesh_tris(draw, mesh, |q| add(at, scale(rotate(q, axis, a), r)), OVERLAY_SPRITE, uv, argb(1.0, rgb) & 0xFF_FFFF);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_alpha_pick() {
        assert_eq!(overlay_uv(0.05), None);
        assert_eq!(overlay_uv(0.5).map(|uv| uv[0].floor()), Some(9.0));
        assert_eq!(overlay_uv(1.0).map(|uv| uv[0].floor()), Some(6.0));
        assert_eq!(scene_ints(&Compound::new(), "offsets"), Vec::<i32>::new());
    }

    #[test]
    fn geodesic_face_counts() {
        assert_eq!(geodesic(0).len(), 20);
        assert_eq!(geodesic(1).len(), 80);
        assert_eq!(geodesic(2).len(), 320);
        for tri in geodesic(2) {
            for p in tri {
                assert!((len(*p) - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn rotation_keeps_length_and_axis() {
        let axis = spin_axis();
        let p = rotate([1.0, 0.0, 0.0], axis, 1.0);
        assert!((len(p) - 1.0).abs() < 1e-12);
        let q = rotate(axis, axis, 2.0);
        assert!(len(sub(q, axis)) < 1e-12);
    }

    #[test]
    fn colours_pack() {
        assert_eq!(argb(1.0, [1.0, 0.0, 0.0]), 0xFFFF0000);
        assert_eq!(unpack(0x005EFA), [0.0, 94.0 / 255.0, 250.0 / 255.0]);
    }
}
