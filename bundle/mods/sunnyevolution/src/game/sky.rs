//! The sky controller (11 "Sky controller", 14-visuals "Sky controller"): weather changes and time skips for energy,
//! from its screen or by redstone, with the orb-and-bolt show, its sparks and sounds on the client.

use super::util::*;
use super::{red, tr_args};
use crate::logic::devices::{self as dv, SkyAction, SkyPhase, SkyRefusal, SkyWorld};
use crate::logic::Rng;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub(crate) const SKY: &str = "sunnyevolution:sky_controller";
pub(crate) const MENU: &str = "sunnyevolution:sky_controller";

pub(crate) struct SkyPart;

/// Menu data: energy (4 slots), the page (0 weather, 1 time), the redstone action (0..9), the phase (0 idle, 1
/// weather, 2 skipping, 3 winding down).
pub(crate) const D_E: usize = 0;
pub(crate) const D_PAGE: usize = 4;
pub(crate) const D_RS: usize = 5;
pub(crate) const D_PHASE: usize = 6;

/// Buttons: 0..10 the actions (`SkyAction::index`, 10 = Stop); 20 / 21 the Weather / Time page; 30..39 the redstone
/// action.
pub(crate) const B_PAGE: i32 = 20;
pub(crate) const B_RS: i32 = 30;

pub(crate) fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type("sky_controller").blocks(&[SKY]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&ty, SkyPart).expect("sky controller block entity");
    r.block_entity_capability_before_game(&ENERGY, &ty, |_, at, _, _, offer| offer.offer(|| Box::new(SkyEnergy(at))));
    let k = r.block_key(SKY);
    r.block_container(&k, ModContainer {
        slots: 0,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
    });
}

// ---- The phase on the block entity ---------------------------------------------------------------------------------

fn phase_of(nbt: &Compound) -> SkyPhase {
    match get_i(nbt, "ph", 0) {
        1 => SkyPhase::Weather { action: SkyAction::from_index(get_i(nbt, "pa", 0)).unwrap_or(SkyAction::Clear), t: get_i(nbt, "pt", 0) },
        2 => SkyPhase::Skip { target: get_l(nbt, "ptg", 0), t: get_i(nbt, "pt", 0) },
        3 => SkyPhase::WindDown { p: get_i(nbt, "pp", 0) },
        _ => SkyPhase::Idle,
    }
}

fn phase_kind(ph: SkyPhase) -> i32 {
    match ph {
        SkyPhase::Idle => 0,
        SkyPhase::Weather { .. } => 1,
        SkyPhase::Skip { .. } => 2,
        SkyPhase::WindDown { .. } => 3,
    }
}

fn write_phase(nbt: &mut Compound, ph: SkyPhase) {
    set_i(nbt, "ph", phase_kind(ph));
    match ph {
        SkyPhase::Weather { action, t } => {
            set_i(nbt, "pa", action.index());
            set_i(nbt, "pt", t);
        }
        SkyPhase::Skip { target, t } => {
            set_l(nbt, "ptg", target);
            set_i(nbt, "pt", t);
        }
        SkyPhase::WindDown { p } => set_i(nbt, "pp", p),
        SkyPhase::Idle => {}
    }
}

/// The world as the controller sees it: the level's weather and its own clock.
struct GameSky<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    seed: u64,
}

impl GameSky<'_> {
    fn clock_level(&self) -> LevelRef {
        if self.level.clock_time(&*self.host).is_some() {
            return self.level;
        }
        self.host.level("minecraft:overworld").unwrap_or(self.level)
    }
}

impl SkyWorld for GameSky<'_> {
    fn raining(&self) -> bool {
        self.level.is_raining(&*self.host).unwrap_or(false)
    }
    fn thundering(&self) -> bool {
        self.level.is_thundering(&*self.host).unwrap_or(false)
    }
    /// The level's own clock; a level without one (the Nether, the End) runs on the Overworld's (S87).
    fn day_time(&self) -> i64 {
        self.clock_level().clock_time(&*self.host).or_else(|| self.level.day_time(&*self.host)).unwrap_or(0)
    }
    fn set_day_time(&mut self, t: i64) {
        let l = self.clock_level();
        let _ = l.set_clock_time(self.host, t);
    }
    /// Rain on: rain (and thunder) for `duration`, the clear timer 0; off: clear weather for `duration` (both rain and
    /// thunder timers follow `MinecraftServer.setWeatherParameters`, so a storm's thunder lasts as long, Q53).
    fn set_weather(&mut self, raining: bool, thundering: bool, duration: i32) {
        if raining {
            let _ = self.level.set_weather(self.host, 0, duration, true, thundering);
        } else {
            let _ = self.level.set_weather(self.host, duration, 0, false, false);
        }
    }
    fn random_extra(&mut self) -> i32 {
        Rng(self.seed).range(0, 23_999) as i32
    }
}

fn refusal_key(r: SkyRefusal) -> (&'static str, Vec<String>) {
    match r {
        SkyRefusal::Busy => ("msg.sunnyevolution.sky.busy", Vec::new()),
        SkyRefusal::NothingToClear => ("msg.sunnyevolution.sky.nothing_to_clear", Vec::new()),
        SkyRefusal::AlreadyRaining => ("msg.sunnyevolution.sky.already_raining", Vec::new()),
        SkyRefusal::AlreadyStorming => ("msg.sunnyevolution.sky.already_storming", Vec::new()),
        SkyRefusal::NotEnoughEnergy(n) => ("msg.sunnyevolution.sky.not_enough", vec![crate::logic::energy::grouped(&n.to_string())]),
        SkyRefusal::NotSkipping => ("msg.sunnyevolution.sky.not_skipping", Vec::new()),
    }
}

/// A screen button (server; every value checked).
pub(crate) fn button(host: &mut dyn ServerHost, uuid: u128, level: LevelRef, nbt: &mut Compound, id: i32) {
    match id {
        0..=10 => {
            let Some(action) = SkyAction::from_index(id) else { return };
            let mut ph = phase_of(nbt);
            let mut stored = get_l(nbt, "E", 0).clamp(0, dv::SKY_STORE);
            let seed = level.game_time(&*host).unwrap_or(0) as u64 ^ 0x5C1E;
            let res = ph.request(action, &mut stored, &GameSky { host: &mut *host, level, seed });
            match res {
                Ok(()) => {
                    write_phase(nbt, ph);
                    set_l(nbt, "E", stored);
                    set_l(nbt, "st", level.game_time(&*host).unwrap_or(0));
                }
                Err(r) => {
                    let (key, args) = refusal_key(r);
                    if let Some(pl) = host.player(uuid) {
                        let args: Vec<&str> = args.iter().map(String::as_str).collect();
                        let _ = pl.tell(host, red(tr_args(key, &args)));
                    }
                }
            }
        }
        B_PAGE | 21 => set_i(nbt, "page", id - B_PAGE),
        _ if (B_RS..B_RS + 10).contains(&id) => set_i(nbt, "rs_action", id - B_RS),
        _ => {}
    }
}

fn sky_tick(host: &mut dyn ServerHost, level: LevelRef, p: crate::logic::Pos, f: &mut mod_api::item::containers::ModBlockEntityFields) -> bool {
    if f.data.len() < 16 {
        f.data.resize(16, 0);
    }
    let now = level.game_time(&*host).unwrap_or(0);
    let mut ph = phase_of(&f.nbt);
    let before = phase_kind(ph);
    let mut stored = get_l(&f.nbt, "E", 0).clamp(0, dv::SKY_STORE);
    // Redstone: a rising edge runs the chosen action silently; a falling edge stops a Skip 24 hours.
    let powered = level.has_neighbor_signal(&*host, arr(p));
    let chosen = SkyAction::from_index(get_i(&f.nbt, "rs_action", 0)).unwrap_or(SkyAction::Clear);
    let seed = now as u64 ^ (p.x as u64).wrapping_mul(31) ^ (p.z as u64).wrapping_mul(17);
    if let Some(a) = dv::sky_redstone(get_b(&f.nbt, "rs"), powered, chosen) {
        let _ = ph.request(a, &mut stored, &GameSky { host: &mut *host, level, seed });
    }
    set_b(&mut f.nbt, "rs", powered);
    ph.tick(&mut stored, dv::SKY_IO, &mut GameSky { host: &mut *host, level, seed });
    write_phase(&mut f.nbt, ph);
    set_l(&mut f.nbt, "E", stored);
    let changed = phase_kind(ph) != before || (ph.busy() && now % 20 == 0);
    if changed {
        set_l(&mut f.nbt, "st", now);
    }
    put_i64(&mut f.data, D_E, stored);
    f.data[D_PAGE] = get_i(&f.nbt, "page", 0);
    f.data[D_RS] = get_i(&f.nbt, "rs_action", 0);
    f.data[D_PHASE] = phase_kind(ph);
    changed
}

/// Whether `sky_tick` would change nothing while the redstone input stays as saved: Some(the saved input) when no
/// phase runs and the energy, the phase and the screen's numbers are already as the tick writes them. (An unchanged
/// input is no edge; an idle phase does nothing.)
fn idle(nbt: &Compound, data: &[i32]) -> Option<bool> {
    if data.len() < 16 || !is_int(nbt, "ph", 0) {
        return None;
    }
    let stored = long_in(nbt, "E", 0, dv::SKY_STORE)?;
    let rs = match nbt.get(&j("rs")) {
        Some(Tag::Int(0)) => false,
        Some(Tag::Int(1)) => true,
        _ => return None,
    };
    let numbers = data_i64_is(data, D_E, stored)
        && data[D_PAGE] == get_i(nbt, "page", 0)
        && data[D_RS] == get_i(nbt, "rs_action", 0)
        && data[D_PHASE] == 0;
    numbers.then_some(rs)
}

struct SkyEnergy(BlockSide);

impl SkyEnergy {
    /// The energy moved this tick through `key` ("in" / "out"): at most 4,000,000 E each way (Q52 keeps the pull).
    fn budget(&self, host: &mut dyn ServerHost, key: &str) -> (i64, i64, i64) {
        let d = host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).unwrap_or_default();
        let now = self.0.level.game_time(&*host).unwrap_or(0);
        let used = if get_l(&d, &format!("{key}_t"), -1) == now { get_l(&d, &format!("{key}_n"), 0) } else { 0 };
        (get_l(&d, "E", 0), now, used)
    }
}

impl EnergyHandler for SkyEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| get_l(&d, "E", 0) as u32)
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        dv::SKY_STORE as u32
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let (stored, now, used) = self.budget(host, "in");
        let n = (amount as i64).min(dv::SKY_IO - used).min(dv::SKY_STORE - stored).max(0);
        if n > 0 && let Some(e) = host.block_entity(self.0.level, self.0.pos) {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored + n);
            set_l(&mut c, "in_t", now);
            set_l(&mut c, "in_n", used + n);
            let _ = e.merge_data(host, c);
        }
        Ok(n as u32)
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let (stored, now, used) = self.budget(host, "out");
        let n = (amount as i64).min(dv::SKY_IO - used).min(stored).max(0);
        if n > 0 && let Some(e) = host.block_entity(self.0.level, self.0.pos) {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored - n);
            set_l(&mut c, "out_t", now);
            set_l(&mut c, "out_n", used + n);
            let _ = e.merge_data(host, c);
        }
        Ok(n as u32)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SkyPart {
    /// The redstone input may have changed: a sleeping controller looks for the edge (`sleep`).
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        super::sleep::neighbor_changed(level, event);
    }
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(h) => super::machines::open_at(h, event.click.player, pos(event.click.pos)).or(Some(InteractionResult::SuccessServer)),
        }
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(h) => super::machines::open_at(h, event.click.player, pos(event.click.pos)).or(Some(InteractionResult::SuccessServer)),
        }
    }
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let kept = get_c(&custom_data(stack), "se_device");
        if !kept.is_empty() && let Some(e) = host.block_entity(event.level, event.pos) {
            let _ = e.merge_data(host, kept);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SkyPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): no show running, no redstone edge, everything as the tick writes it. It sleeps until a
        // neighbour, its data or a load changes that (`sleep`).
        if let Some((at, Some(rs))) = event.subject.with_view(|v| (v.position(), idle(v.nbt(), v.data_slots()))) {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else { return };
            if level.has_neighbor_signal(&*host, at) == rs {
                super::sleep::doze(host, level, at);
                return;
            }
        }
        let mut sync = false;
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            sync = sky_tick(host, level, p, f);
        });
        if sync && let Some(at) = event.subject.with_view(|v| v.position()) {
            sync_at(event.subject.host(), at);
        }
    }
    /// The show's state for the client: the phase, its timer and the game time it was written at.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        for k in ["ph", "pa", "pt", "pp", "st"] {
            if let Some(v) = event.entity.nbt().get(&j(k)) {
                c.insert(j(k), v.clone());
            }
        }
        Some(c)
    }
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render(host, event);
    }
    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        if get_i(event.entity.nbt(), "ph", 0) == 0 {
            return;
        }
        // Bounds are in blocks from the block's lower north-west corner (relative), not world coordinates: absolute
        // ones put the box far away and the engine culled the render every frame.
        *event.bounds = [-110.0, -2.0, -110.0, 111.0, 600.0, 111.0];
    }
}

// ---- The show (client) -----------------------------------------------------------------------------------------------

/// The show as the client sees it at game time `now` (+ partial): (phase kind, weather t, time-show p).
fn show_at(nbt: &Compound, now: f64) -> (i32, f64, f64) {
    let kind = get_i(nbt, "ph", 0);
    let since = (now - get_l(nbt, "st", 0) as f64).max(0.0);
    match kind {
        1 => (1, get_i(nbt, "pt", 0) as f64 + since, 0.0),
        2 => (2, 0.0, ((get_i(nbt, "pt", 0) as f64 + since) / 100.0).min(1.0)),
        3 => (3, 0.0, ((get_i(nbt, "pp", 0) as f64 - since) / 100.0).clamp(0.0, 1.0)),
        _ => (0, 0.0, 0.0),
    }
}

/// What the render noted for the client tick (sparks and sounds): the show and when it was seen.
/// The fields are shared and copied only when they change (perf budget: no compound copies per frame or tick).
#[derive(Clone)]
struct Note {
    seen: i64,
    nbt: Arc<Compound>,
}

static NOTES: Mutex<Option<HashMap<[i32; 3], Note>>> = Mutex::new(None);

const WHITE: &str = "minecraft:block/white_concrete";
const ORB: &str = "sunnyevolution:block/fx/white_orb";

fn rgb(r: f64, g: f64, b: f64) -> u32 {
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0) as u32;
    c(r) << 16 | c(g) << 8 | c(b)
}

/// A glowing orb: a small sphere and a camera-facing halo of the orb sprite, both full-bright, in the block's frame.
fn orb(draw: &mut dyn BlockEntityDrawContext, c: [f64; 3], radius: f64, tint: u32, eye: [f64; 3]) {
    if radius <= 0.001 {
        return;
    }
    let (rings, segs) = (6, 10);
    let pt = |i: usize, k: usize| {
        let th = std::f64::consts::PI * i as f64 / rings as f64;
        let ph = std::f64::consts::TAU * k as f64 / segs as f64;
        [(c[0] + radius * th.sin() * ph.cos()) as f32, (c[1] + radius * th.cos()) as f32, (c[2] + radius * th.sin() * ph.sin()) as f32]
    };
    for i in 0..rings {
        for k in 0..segs {
            let _ = draw.quad(WHITE, [pt(i, k), pt(i + 1, k), pt(i + 1, k + 1), pt(i, k + 1)], [0.0, 0.0, 16.0, 16.0], tint);
        }
    }
    // The halo, twice the size, facing the eye.
    let to_eye = [eye[0] - c[0], eye[1] - c[1], eye[2] - c[2]];
    let l = (to_eye[0] * to_eye[0] + to_eye[1] * to_eye[1] + to_eye[2] * to_eye[2]).sqrt().max(1e-6);
    let n = [to_eye[0] / l, to_eye[1] / l, to_eye[2] / l];
    let (a, b) = super::vault_fx::basis(n);
    let h = radius * 2.2;
    let corner = |sa: f64, sb: f64| [(c[0] + (a[0] * sa + b[0] * sb) * h) as f32, (c[1] + (a[1] * sa + b[1] * sb) * h) as f32, (c[2] + (a[2] * sa + b[2] * sb) * h) as f32];
    let _ = draw.quad(ORB, [corner(-1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0)], [0.0, 0.0, 16.0, 16.0], tint);
}

/// A flickering bolt between two points: 8 jagged segments, re-randomised every tick (`seed`), as two crossed thin
/// quads each.
fn bolt(draw: &mut dyn BlockEntityDrawContext, from: [f64; 3], to: [f64; 3], thick: f64, tint: u32, seed: u64) {
    if thick <= 0.0005 {
        return;
    }
    let mut rng = Rng(seed | 1);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-4 {
        return;
    }
    let jitter = (len * 0.08).min(0.6);
    let n = 8;
    let mut pts = vec![from];
    for i in 1..n {
        let f = i as f64 / n as f64;
        pts.push([from[0] + d[0] * f + (rng.f64() - 0.5) * jitter, from[1] + d[1] * f + (rng.f64() - 0.5) * jitter, from[2] + d[2] * f + (rng.f64() - 0.5) * jitter]);
    }
    pts.push(to);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let s = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let sl = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-6);
        let u = [s[0] / sl, s[1] / sl, s[2] / sl];
        let (p1, p2) = super::vault_fx::basis(u);
        for o in [p1, p2] {
            let off = [o[0] * thick, o[1] * thick, o[2] * thick];
            let q = |p: [f64; 3], k: f64| [(p[0] + off[0] * k) as f32, (p[1] + off[1] * k) as f32, (p[2] + off[2] * k) as f32];
            let _ = draw.quad(WHITE, [q(a, -1.0), q(a, 1.0), q(b, 1.0), q(b, -1.0)], [0.0, 0.0, 16.0, 16.0], tint);
        }
    }
}

/// The weather show: a ring of 8 blue orbs joined to the focus and to each other by bolts; the time show: the sun
/// and moon on a vertical circle following the time of day, and 10 small orange and blue orbs circling the focus.
fn render(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt();
    // Idle (no show), the controller only feeds its rising sparks through the note: beyond `DETAIL_DISTANCE` it is
    // neither noted nor drawn (perf budget). A running show is always noted: its sounds carry far.
    if get_i(nbt, "ph", 0) == 0 && far(&*event.draw, event.pos, DETAIL_DISTANCE) {
        return;
    }
    let draw = &mut *event.draw;
    let game = draw.game_time();
    let now = game as f64 + draw.partial() as f64;
    {
        let mut g = NOTES.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        let kept = m.get(&event.pos).filter(|n| *n.nbt == *nbt).map(|n| n.nbt.clone());
        m.insert(event.pos, Note { seen: game, nbt: kept.unwrap_or_else(|| Arc::new(nbt.clone())) });
    }
    let (kind, t, p) = show_at(nbt, now);
    if kind == 0 {
        return;
    }
    let cam = draw.view().camera_position();
    let base = [event.pos[0] as f64, event.pos[1] as f64, event.pos[2] as f64];
    let eye = [cam[0] - base[0], cam[1] - base[1], cam[2] - base[2]];
    draw.push();
    draw.unlit(true);
    draw.set_light(0xF000F0);
    let centre = [0.5, 0.5, 0.5];
    if kind == 1 && t <= 220.0 {
        let (height, radius, spin, scale, _) = dv::weather_show(t);
        let focus = [centre[0], centre[1] + height, centre[2]];
        let blue = rgb(0.1, 0.1, 1.0);
        let bolt_tint = rgb(0.55, 0.7, 1.0);
        let orbs: Vec<[f64; 3]> = (0..8).map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 8.0 + spin;
            [focus[0] + radius * a.cos(), focus[1], focus[2] + radius * a.sin()]
        }).collect();
        for (i, o) in orbs.iter().enumerate() {
            orb(draw, *o, 0.15 * scale, blue, eye);
            let seed = (game as u64).wrapping_mul(0x9E37_79B9) ^ (i as u64) << 8;
            bolt(draw, *o, focus, 0.05 * scale, bolt_tint, seed);
            bolt(draw, *o, orbs[(i + 1) % 8], 0.05 * scale, bolt_tint, seed ^ 0xA5A5);
        }
    } else if kind >= 2 && p > 0.0 {
        let focus = [centre[0], centre[1] + 5.5 * p, centre[2]];
        let day = host.level(host.dimension()).and_then(|l| l.day_time(host)).unwrap_or(0) as f64 + draw.partial() as f64;
        let ang = std::f64::consts::TAU * (day.rem_euclid(24_000.0) / 24_000.0);
        let r = 2.5 * p;
        let sun = [focus[0] + r * ang.cos(), focus[1] + r * ang.sin(), focus[2]];
        let moon = [focus[0] - r * ang.cos(), focus[1] - r * ang.sin(), focus[2]];
        orb(draw, sun, 0.15 * p * 2.0, rgb(1.0, 0.821, 0.174), eye);
        orb(draw, moon, 0.15 * p * 2.0, rgb(1.0, 1.0, 1.0), eye);
        for i in 0..10 {
            let a = std::f64::consts::TAU * (i as f64 / 10.0 + now / 50.0);
            let x = p * a.cos();
            let o = [focus[0] + x, focus[1] + if i % 2 == 0 { 0.8 * x } else { -0.8 * x }, focus[2] + p * a.sin()];
            let tint = if i % 2 == 0 { rgb(0.9, 0.5, 0.1) } else { rgb(0.3, 0.2, 1.0) };
            orb(draw, o, 0.15 * p, tint, eye);
        }
    }
    draw.unlit(false);
    draw.pop();
}

/// The loops playing per controller: the weather buzz or the sun dial; and the last show tick handled.
struct Sounds {
    looped: Option<SoundRef>,
    kind: i32,
    last_t: i64,
}

static SOUNDS: Mutex<Option<HashMap<[i32; 3], Sounds>>> = Mutex::new(None);

fn loud(v: f32) -> f32 {
    if super::config().sky_controller_quiet_sound { 1.0 } else { v }
}

/// `Hooks::client_tick_post`: the sparks and sounds of the controllers seen in the last few ticks.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    if host.is_paused() {
        return;
    }
    // No controller drawn lately and no loop playing: nothing to do (perf budget: no level lookup).
    if NOTES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|m| m.is_empty())
        && SOUNDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|m| m.is_empty())
    {
        return;
    }
    let Some(level) = host.level(host.dimension()) else { return };
    let now = level.game_time(&*host).unwrap_or(0);
    let notes: Vec<([i32; 3], Note)> = {
        let mut g = NOTES.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        m.retain(|_, n| now - n.seen <= 3);
        m.iter().map(|(k, v)| (*k, v.clone())).collect()
    };
    let mut sounds = SOUNDS.lock().unwrap_or_else(|e| e.into_inner());
    let sm = sounds.get_or_insert_with(HashMap::new);
    sm.retain(|p, s| {
        let keep = notes.iter().any(|(q, _)| q == p);
        if !keep && let Some(l) = &s.looped {
            let _ = l.stop(&*host);
        }
        keep
    });
    for (p, n) in notes {
        let c = [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
        let (kind, t, sp) = show_at(&n.nbt, now as f64);
        let entry = sm.entry(p).or_insert(Sounds { looped: None, kind: 0, last_t: -1 });
        if entry.kind != kind {
            if let Some(l) = entry.looped.take() {
                let _ = l.stop(&*host);
            }
            entry.kind = kind;
            entry.last_t = -1;
        }
        match kind {
            0 => {
                // Idle: violet sparks rising from the top.
                super::devices_fx::spark(host, c, [76, 0, 255], 0.15, 0.002, 0.01, 0.0, None);
            }
            1 => {
                let ti = t as i64;
                let (height, _, _, _, e) = dv::weather_show(t);
                let focus = [c[0], c[1] + height, c[2]];
                if entry.last_t < 0 {
                    let play = SoundPlay::at("sunnyevolution:fusion_complete", SoundSource::Blocks, c).with_volume(loud(10.0)).with_pitch(0.5);
                    let _ = host.play_local_sound(&play, 0);
                    let buzz = SoundPlay::at("sunnyevolution:electric_buzz", SoundSource::Blocks, [focus[0], focus[1] - 0.8 * height, focus[2]]).looping(0).with_volume(e.max(0.01) as f32).with_pitch((e + 0.5) as f32);
                    entry.looped = host.play_local_sound(&buzz, 0);
                }
                if let Some(l) = entry.looped {
                    let _ = l.move_to(&*host, [focus[0], focus[1] - 0.8 * height, focus[2]]);
                    let _ = l.fade(&*host, e.max(0.01) as f32, 1);
                    let _ = l.set_pitch(&*host, (e + 0.5) as f32);
                }
                if (60..140).contains(&ti) {
                    let size = 5.0 * (t - 60.0) / 80.0;
                    for _ in 0..10 {
                        let (o, v) = side_point(c);
                        let width = 0.4 * (super::devices_fx::rnd() + 0.1) * size;
                        super::devices_fx::spark_vel(host, o, [0, 127, 255], width, [v[0] * 0.03, 0.0, v[2] * 0.03], 0.0, 10);
                    }
                }
                if entry.last_t < 140 && ti >= 140 {
                    let _ = host.play_local_sound(&SoundPlay::at("sunnyevolution:fusion_complete", SoundSource::Blocks, focus).with_volume(1.0).with_pitch(2.0), 0);
                    for _ in 0..100 {
                        let width = 0.4 * 5.0 * (super::devices_fx::rnd() + 0.1);
                        let vel = [0.5 * gauss(), 0.0, 0.5 * gauss()];
                        super::devices_fx::spark_vel(host, c, [0, 127, 255], width, vel, 0.5, 80);
                    }
                }
                if entry.last_t < 220 && ti >= 220 {
                    let _ = host.play_local_sound(&SoundPlay::at("sunnyevolution:boom", SoundSource::Blocks, focus).with_volume(loud(100.0)).with_pitch(1.0), 0);
                    if let Some(l) = entry.looped.take() {
                        let _ = l.stop(&*host);
                    }
                }
                entry.last_t = ti;
            }
            _ => {
                let focus = [c[0], c[1] + 5.5 * sp, c[2]];
                if entry.looped.is_none() && sp > 0.0 && kind == 2 {
                    let play = SoundPlay::at("sunnyevolution:sun_dial_effect", SoundSource::Blocks, focus).looping(0).with_volume(loud(10.0)).with_pitch((0.5 + sp) as f32);
                    entry.looped = host.play_local_sound(&play, 0);
                }
                if let Some(l) = entry.looped {
                    let _ = l.move_to(&*host, focus);
                    let _ = l.fade(&*host, (sp as f32).max(0.01), 1);
                    let _ = l.set_pitch(&*host, (0.5 + sp) as f32);
                }
                if sp > 0.0 {
                    let width = 0.4 * 1.2 * (super::devices_fx::rnd() + 0.1) * 0.5;
                    super::devices_fx::spark_vel(host, c, [255, 127, 0], width, [0.0, 0.04, 0.0], 0.0, 30 + (super::devices_fx::rnd() * 10.0) as i32);
                    let (o, v) = side_point(c);
                    let width = 0.4 * (super::devices_fx::rnd() + 0.1);
                    super::devices_fx::spark_vel(host, o, [255, 127, 255], width, [v[0] * 0.03, 0.0, v[2] * 0.03], 0.0, 10);
                } else if let Some(l) = entry.looped.take() {
                    let _ = l.stop(&*host);
                }
            }
        }
    }
}

/// A point just inside one of the four side faces, and that face's outward direction.
fn side_point(c: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let r = super::devices_fx::rnd;
    let face = (r() * 4.0) as usize % 4;
    let (n, along) = [([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]), ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0])][face];
    let s = r() - 0.5;
    let y = (r() - 0.5) * 0.4;
    ([c[0] + n[0] * 0.42 + along[0] * s * 0.8, c[1] + y, c[2] + n[2] * 0.42 + along[2] * s * 0.8], n)
}

fn gauss() -> f64 {
    let r = super::devices_fx::rnd;
    let (a, b) = (r().max(1e-9), r());
    (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
}
