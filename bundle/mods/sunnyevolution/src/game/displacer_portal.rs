//! The displacer blocks (10): the portal receptacle (one displacer of any kind, automation through its item
//! interface, the charged-obsidian camouflage, redstone on / off, the frame scan and the edges-inwards build run a
//! number of steps per tick, the arrival point), the displacer portal block (stays while its frame holds, removes
//! itself a tick after a neighbour breaks the frame so the whole portal goes in a cascade, sends touching entities to
//! the receptacle's destination once per tick with the vanilla portal cooldown), the displacer pedestal (one
//! displacer, free teleports to its destination, the rotated model, the held displacer and its label) and the
//! displacement inhibitor's tooltip (it does not block displacers). The portal surface and the arrival hide are drawn
//! here; the particles are `displacer_fx.rs`.

use super::displacer::{self as dsp, paired_of, say, teleport_entity};
use super::util::*;
use super::{config, tr};
use crate::logic::displacer::{self as rules, Location, PortalProbe, PortalScan, PortalShape, ScanState, Whereabouts};
use crate::logic::{Axis, Dir, Pos};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

pub(crate) const INHIBITOR: &str = "sunnyevolution:displacement_inhibitor";
pub(crate) const PEDESTAL: &str = "sunnyevolution:displacer_pedestal";
pub(crate) const RECEPTACLE: &str = "sunnyevolution:portal_receptacle";
pub(crate) const PORTAL: &str = "sunnyevolution:displacer_portal";
pub(crate) const CHARGED_OBSIDIAN: &str = "sunnyevolution:charged_obsidian";
/// The portal surface (our own animated swirl, S66).
const SURFACE: &str = "sunnyevolution:block/generated/displacer_portal_swirl";

struct PedestalPart;
struct ReceptaclePart;
struct PortalPart;
struct InhibitorItem;

static PORTAL_KEY: OnceLock<BlockKey> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    for (id, part) in [(PEDESTAL, 0), (RECEPTACLE, 1), (PORTAL, 2)] {
        let name = id.trim_start_matches("sunnyevolution:");
        // The pedestal and the receptacle tick only until the server tick knows them (`sleep`); the portal has no
        // `sleep` property, so the selector leaves it as it was.
        let ty = r.block_entity_type(name).blocks(&[id]).ticker_when(super::sleep::ticks).build();
        let key = r.block_key(id);
        match part {
            0 | 1 => {
                // One slot. The receptacle's is reached by automation from every face (10); the pedestal's by hand only.
                let faces: [Vec<usize>; 6] = std::array::from_fn(|_| if part == 1 { vec![0] } else { Vec::new() });
                r.block_container(&key, ModContainer {
                    slots: 1,
                    faces,
                    inputs: vec![0],
                    outputs: vec![0],
                    insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty],
                    menu: None,
                });
                if part == 0 {
                    r.block_entity_part(&ty, PedestalPart).expect("pedestal block entity");
                } else {
                    r.block_entity_part(&ty, ReceptaclePart).expect("receptacle block entity");
                }
            }
            _ => {
                let _ = PORTAL_KEY.set(key);
                r.block_entity_part(&ty, PortalPart).expect("portal block entity");
            }
        }
    }
    let k = r.item_key(INHIBITOR);
    r.item_part(k, InhibitorItem);
}

#[mod_api::sunrise_part]
impl ItemPart for InhibitorItem {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((tr("tooltip.sunnyevolution.displacement_inhibitor"), 0xAAAAAA));
    }
}

fn block_id(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    let k = level.block(host, arr(p))?;
    k.id(host).map(str::to_owned)
}

fn slot_stack(host: &dyn Host, level: LevelRef, p: Pos) -> Option<ItemStack> {
    host.block_entity(level, arr(p))?.item_slot(host, 0).ok().flatten()
}

fn player_dim(host: &dyn Host, uuid: u128) -> String {
    host.player(uuid).and_then(|p| p.dimension(host)).map(|d| d.to_string()).unwrap_or_else(|| host.dimension().to_owned())
}

// ---- Receptacle state ------------------------------------------------------------------------------------------------

enum Phase {
    Idle,
    Scanning(Box<PortalScan>),
    Building { shape: PortalShape, order: Vec<Pos>, next: usize },
    Open,
}

struct Rec {
    phase: Phase,
    powered: bool,
    /// The paired record was told where this receptacle's displacer is (once per load).
    noted: bool,
}

#[derive(Default)]
struct State {
    /// Loaded receptacles by (dimension, position).
    recs: HashMap<(String, Pos), Rec>,
    /// Receptacles whose contents changed (handled in the server tick).
    changed: HashSet<(String, Pos)>,
    /// Entities touching portal blocks this tick: (dimension, entity id, portal block).
    inside: Vec<(String, i32, Pos)>,
    /// Pedestals seen this session (the paired record is told once per load).
    pedestals: HashSet<(String, Pos)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn st<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

/// The world closed: forget the session's receptacles.
pub(crate) fn forget() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn rec_nbt(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Compound> {
    host.block_entity(level, arr(p))?.data(host)
}

fn write_rec(host: &mut dyn ServerHost, level: LevelRef, p: Pos, f: impl FnOnce(&mut Compound)) {
    let Some(e) = host.block_entity(level, arr(p)) else { return };
    let mut c = Compound::new();
    f(&mut c);
    let _ = e.merge_data(host, c);
}

/// An open receptacle's arrival point (where entities sent to it appear).
pub(crate) fn arrival_of(host: &dyn Host, dim: &str, p: Pos) -> Option<Pos> {
    let level = host.level(dim)?;
    if block_id(host, level, p).as_deref() != Some(RECEPTACLE) {
        return None;
    }
    let open = st(|s| s.recs.get(&(dim.to_owned(), p)).map(|r| matches!(r.phase, Phase::Open)));
    let nbt = rec_nbt(host, level, p)?;
    if !open.unwrap_or_else(|| get_b(&nbt, "open")) {
        return None;
    }
    get_pos(&nbt, "arrival")
}

/// Whether a destination is a receptacle's arrival point (a portal block there).
pub(crate) fn is_receptacle_arrival(host: &dyn Host, to: &Location) -> bool {
    let Some(level) = host.level(&to.dimension) else { return false };
    let p = Pos::new(to.x.floor() as i32, to.y.floor() as i32, to.z.floor() as i32);
    block_id(host, level, p).as_deref() == Some(PORTAL)
}

/// An entity arrived at a receptacle's portal: the vanilla portal cooldown, and the hide effect for a player.
pub(crate) fn arrived_by_portal(host: &mut dyn ServerHost, e: EntityRef, player: Option<u128>) {
    let _ = e.set_portal_cooldown(host, rules::PORTAL_COOLDOWN);
    if let Some(uuid) = player
        && let Some(pl) = host.player(uuid)
    {
        super::displacer_fx::send_hide(host, pl);
    }
}

fn portal_rec(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Pos> {
    get_pos(&host.block_entity(level, arr(p))?.data(host)?, "rec")
}

fn probe(host: &dyn Host, level: LevelRef, receptacle: Pos, q: Pos) -> PortalProbe {
    if q == receptacle {
        return PortalProbe::Frame;
    }
    if let Some(t) = level.dimension_type(host)
        && (q.y < t.min_y || q.y >= t.min_y + t.height)
    {
        return PortalProbe::OutOfWorld;
    }
    if !level.is_loaded(host, arr(q)) {
        return PortalProbe::Unloaded;
    }
    let Some(state) = level.block_state(host, arr(q)) else { return PortalProbe::Unloaded };
    if host.block_states().is_air(state).unwrap_or(false) {
        return PortalProbe::Air;
    }
    match block_id(host, level, q).as_deref() {
        Some(PORTAL) if portal_rec(host, level, q).is_none_or(|r| r == receptacle) => PortalProbe::Air,
        Some(CHARGED_OBSIDIAN) => PortalProbe::Frame,
        _ => PortalProbe::Other,
    }
}

fn set_active(host: &mut dyn ServerHost, level: LevelRef, p: Pos, on: bool) {
    let want = if on { "true" } else { "false" };
    if level.block_property(&*host, arr(p), "active").as_deref() != Some(want) {
        set_prop(host, arr(p), "active", want);
    }
}

fn air(host: &dyn Host) -> Option<BlockState> {
    host.block_state_id("minecraft:air")
}

/// Remove this receptacle's portal blocks next to it; the rest follow by the cascade (`update_shape`).
fn remove_adjacent_portal(host: &mut dyn ServerHost, level: LevelRef, p: Pos) {
    let Some(air) = air(&*host) else { return };
    for d in Dir::ALL {
        let q = p.offset(d);
        if block_id(&*host, level, q).as_deref() == Some(PORTAL) && portal_rec(&*host, level, q).is_none_or(|r| r == p) {
            let _ = level.set_block(host, arr(q), air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
    }
}

/// Shut the portal: inactive texture, its blocks go.
fn shutdown(host: &mut dyn ServerHost, dim: &str, level: LevelRef, p: Pos) {
    let was = st(|s| s.recs.get_mut(&(dim.to_owned(), p)).map(|r| std::mem::replace(&mut r.phase, Phase::Idle)));
    if let Some(Phase::Building { order, next, .. }) = &was {
        undo_build(host, level, &order[..*next]);
    }
    remove_adjacent_portal(host, level, p);
    set_active(host, level, p, false);
    write_rec(host, level, p, |c| set_b(c, "open", false));
}

fn undo_build(host: &mut dyn ServerHost, level: LevelRef, placed: &[Pos]) {
    let Some(air) = air(&*host) else { return };
    for b in placed {
        if block_id(&*host, level, *b).as_deref() == Some(PORTAL) {
            let _ = level.set_block(host, arr(*b), air, BlockUpdateFlags::CLIENTS);
        }
    }
}

/// Start an activation when the held displacer has a destination right now.
fn try_activate(host: &mut dyn ServerHost, dim: &str, level: LevelRef, p: Pos) {
    let Some(stack) = slot_stack(&*host, level, p) else { return };
    if dsp::destination(host, &stack).is_err() {
        return;
    }
    let scan = PortalScan::new(p, &|q| probe(&*host, level, p, q));
    st(|s| {
        if let Some(r) = s.recs.get_mut(&(dim.to_owned(), p)) {
            r.phase = Phase::Scanning(Box::new(scan));
        }
    });
}

/// The receptacle's contents changed: abort a running scan / build; empty shuts the portal; a displacer starts an
/// activation when the portal is not open.
fn contents_changed(host: &mut dyn ServerHost, dim: &str, level: LevelRef, p: Pos) {
    let key = (dim.to_owned(), p);
    let (phase_open, aborted) = st(|s| match s.recs.get_mut(&key) {
        Some(r) => match std::mem::replace(&mut r.phase, Phase::Idle) {
            Phase::Open => {
                r.phase = Phase::Open;
                (true, None)
            }
            Phase::Building { order, next, .. } => (false, Some(order[..next].to_vec())),
            _ => (false, None),
        },
        None => (false, None),
    });
    if let Some(placed) = aborted {
        undo_build(host, level, &placed);
    }
    let stack = slot_stack(&*host, level, p);
    match stack {
        None => {
            if phase_open {
                shutdown(host, dim, level, p);
            }
        }
        Some(s) => {
            if paired_of(&s).is_some() {
                dsp::note_paired(&s, Whereabouts::Receptacle { dimension: dim.to_owned(), pos: p });
            }
            if !phase_open {
                try_activate(host, dim, level, p);
            }
        }
    }
}

/// One receptacle's tick: redstone edges, the scan and build steps.
fn tick_receptacle(host: &mut dyn ServerHost, key: &(String, Pos)) -> bool {
    // The key comes from the tick's own list: no new copy of it per receptacle (perf budget).
    let (dim, p) = (key.0.as_str(), key.1);
    let Some(level) = host.level(dim) else { return false };
    if !level.is_loaded(&*host, arr(p)) || block_id(&*host, level, p).as_deref() != Some(RECEPTACLE) {
        return false;
    }
    // Redstone: on tries to activate, off deactivates.
    let powered = level.has_neighbor_signal(&*host, arr(p));
    let (was, noted) = st(|s| s.recs.get(key).map(|r| (r.powered, r.noted))).unwrap_or((powered, true));
    if powered != was {
        st(|s| {
            if let Some(r) = s.recs.get_mut(key) {
                r.powered = powered;
            }
        });
        write_rec(host, level, p, |c| set_b(c, "powered", powered));
        if powered {
            let idle = st(|s| s.recs.get(key).is_some_and(|r| matches!(r.phase, Phase::Idle)));
            if idle {
                try_activate(host, dim, level, p);
            }
        } else {
            shutdown(host, dim, level, p);
        }
    }
    if !noted {
        st(|s| {
            if let Some(r) = s.recs.get_mut(key) {
                r.noted = true;
            }
        });
        if let Some(s) = slot_stack(&*host, level, p)
            && paired_of(&s).is_some()
        {
            dsp::note_paired(&s, Whereabouts::Receptacle { dimension: dim.to_owned(), pos: p });
        }
    }
    // Scan / build steps.
    let cfg = &config().displacer;
    let phase = st(|s| s.recs.get_mut(key).map(|r| std::mem::replace(&mut r.phase, Phase::Idle)));
    let next = match phase {
        Some(Phase::Scanning(mut scan)) => {
            match scan.run(rules::SCAN_STEPS_PER_TICK, &|q| probe(&*host, level, p, q), cfg) {
                ScanState::Running => Phase::Scanning(scan),
                ScanState::Failed => Phase::Idle,
                ScanState::Found(shape) => {
                    let order = rules::build_order(&shape.blocks);
                    Phase::Building { shape, order, next: 0 }
                }
            }
        }
        Some(Phase::Building { shape, order, mut next }) => {
            let state = host.block_state_id(&format!("{PORTAL}[normal={}]", shape.normal.name()));
            let mut failed = state.is_none();
            let end = (next + rules::BUILD_STEPS_PER_TICK).min(order.len());
            while !failed && next < end {
                let b = order[next];
                if probe(&*host, level, p, b) != PortalProbe::Air {
                    failed = true;
                    break;
                }
                if block_id(&*host, level, b).as_deref() != Some(PORTAL)
                    && let Some(state) = state
                {
                    let _ = level.set_block(host, arr(b), state, BlockUpdateFlags::CLIENTS);
                }
                if let Some(e) = host.block_entity(level, arr(b)) {
                    let mut c = Compound::new();
                    set_pos(&mut c, "rec", Some(p));
                    let _ = e.merge_data(host, c);
                }
                next += 1;
            }
            if failed {
                undo_build(host, level, &order[..next]);
                Phase::Idle
            } else if next >= order.len() {
                open(host, level, p, &shape);
                Phase::Open
            } else {
                Phase::Building { shape, order, next }
            }
        }
        Some(other) => other,
        None => return true,
    };
    st(|s| {
        if let Some(r) = s.recs.get_mut(key) {
            r.phase = next;
        }
    });
    true
}

/// The portal is open: active texture, arrival point saved.
fn open(host: &mut dyn ServerHost, level: LevelRef, p: Pos, shape: &PortalShape) {
    let set: HashSet<Pos> = shape.blocks.iter().copied().collect();
    let arrival = rules::arrival_point(&shape.blocks, &|b| {
        let up = b.offset(Dir::Up);
        set.contains(&up) || level.block_state(&*host, arr(up)).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false))
    });
    set_active(host, level, p, true);
    write_rec(host, level, p, |c| {
        set_b(c, "open", true);
        set_s(c, "normal", shape.normal.name());
        set_pos(c, "arrival", arrival);
    });
    let _ = level.play_sound(host, "sunnyevolution:portal", centre(p), SoundSource::Blocks, 1.0, 1.0, None);
}

/// Server tick: content changes, every loaded receptacle's tick, then the entities that touched a portal.
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let changed: Vec<(String, Pos)> = st(|s| std::mem::take(&mut s.changed)).into_iter().collect();
    for (dim, p) in changed {
        if let Some(level) = host.level(&dim) {
            contents_changed(host, &dim, level, p);
        }
    }
    let keys: Vec<(String, Pos)> = st(|s| s.recs.keys().cloned().collect());
    for key in keys {
        if !tick_receptacle(host, &key) {
            st(|s| s.recs.remove(&key));
        }
    }
    let inside = st(|s| std::mem::take(&mut s.inside));
    let mut done = HashSet::new();
    for (dim, id, at) in inside {
        if !done.insert((dim.clone(), id)) {
            continue;
        }
        send_through(host, &dim, id, at);
    }
}

/// An entity touching a portal block: to the receptacle's destination (resolved now), once per tick.
fn send_through(host: &mut dyn ServerHost, dim: &str, id: i32, at: Pos) {
    let Some(level) = host.level(dim) else { return };
    let Some(rec) = portal_rec(&*host, level, at) else { return };
    let open = st(|s| s.recs.get(&(dim.to_owned(), rec)).is_some_and(|r| matches!(r.phase, Phase::Open)));
    if !open {
        return;
    }
    let Some(e) = host.entity(id as u32) else { return };
    if e.portal_cooldown(&*host).unwrap_or(0) > 0 {
        // Standing in the portal keeps the cooldown running.
        let _ = e.set_portal_cooldown(host, rules::PORTAL_COOLDOWN);
        return;
    }
    let Some(stack) = slot_stack(&*host, level, rec) else { return };
    let to = match dsp::destination(host, &stack) {
        Ok(to) => to,
        Err(_) => {
            // The destination has gone: the portal shuts and the entity stays.
            shutdown(host, dim, level, rec);
            return;
        }
    };
    let player = e.uuid(host).filter(|u| host.player(*u).is_some());
    let arrives = is_receptacle_arrival(&*host, &to);
    let _ = e.set_portal_cooldown(host, rules::PORTAL_COOLDOWN);
    if teleport_entity(host, e, dim, &to) {
        // Into the same level the handle stays; a player keeps it across levels too.
        let moved = match player {
            Some(u) => host.player(u).map(|p| p.entity()),
            None => (to.dimension == dim).then_some(e),
        };
        if let Some(m) = moved {
            let _ = m.set_portal_cooldown(host, rules::PORTAL_COOLDOWN);
        }
        if arrives && let (Some(u), Some(m)) = (player, moved) {
            arrived_by_portal(host, m, Some(u));
        }
    }
}

// ---- Energy through paired receptacles ------------------------------------------------------------------------

/// The energy node linked to a receptacle (one at most).
pub(crate) fn receptacle_node(host: &dyn Host, level: LevelRef, rec: Pos) -> Option<Pos> {
    get_pos(&rec_nbt(host, level, rec)?, "node")
}

pub(crate) fn set_receptacle_node(host: &mut dyn ServerHost, level: LevelRef, rec: Pos, node: Option<Pos>) {
    write_rec(host, level, rec, |c| set_pos(c, "node", node));
}

/// What a node linked to a receptacle balances with.
pub(crate) enum RemoteNode {
    /// The link is gone (the receptacle no longer lists this node).
    Gone,
    /// The far end is not ready (no paired partner in an open receptacle, not loaded, no node there).
    Waiting,
    /// The node linked at the partner's receptacle.
    At(LevelRef, Pos),
}

/// The node at the far end of a paired receptacle pair, for the node at `node` linked to the receptacle `rec` in
/// the level in place.
pub(crate) fn remote_node(host: &dyn Host, level: LevelRef, rec: Pos, node: Pos) -> RemoteNode {
    if receptacle_node(host, level, rec) != Some(node) {
        return RemoteNode::Gone;
    }
    let here = host.dimension();
    if arrival_of(host, here, rec).is_none() {
        return RemoteNode::Waiting;
    }
    let Some(id) = slot_stack(host, level, rec).and_then(|s| paired_of(&s)) else { return RemoteNode::Waiting };
    let Some(Whereabouts::Receptacle { dimension, pos: far }) = dsp::paired_partner(id) else { return RemoteNode::Waiting };
    let Some(far_level) = host.level(&dimension) else { return RemoteNode::Waiting };
    if !far_level.is_loaded(host, arr(far)) || arrival_of(host, &dimension, far).is_none() {
        return RemoteNode::Waiting;
    }
    let Some(far_partner) = slot_stack(host, far_level, far).and_then(|s| paired_of(&s)) else { return RemoteNode::Waiting };
    if far_partner.link != id.link {
        return RemoteNode::Waiting;
    }
    match receptacle_node(host, far_level, far) {
        Some(q) if far_level.is_loaded(host, arr(q)) => RemoteNode::At(far_level, q),
        _ => RemoteNode::Waiting,
    }
}

// ---- Putting displacers in and taking them out -----------------------------------------------------------------

/// Put the held displacer in, take the stored one out, or swap them. True when something moved.
fn swap_slot(host: &mut dyn ServerHost, player: u128, hand: Hand, p: Pos) -> bool {
    let Some(pl) = host.player(player) else { return false };
    let Some(level) = pl.level(&*host) else { return false };
    let Some(e) = host.block_entity(level, arr(p)) else { return false };
    let inside = e.item_slot(&*host, 0).ok().flatten();
    let hand_place = ItemPlace::PlayerHand { player, hand };
    let held = hand_place.owned(host).filter(|s| dsp::is_displacer(&id_of(&*host, s)));
    if inside.is_none() && held.is_none() {
        return false;
    }
    let ok = host.transaction(|host, tx| {
        if let Some(h) = &held {
            if hand_place.extract(host, tx, &ItemResource::of(h), 1) != Ok(1) {
                return Err(());
            }
        }
        e.set_item_slot(host, tx, 0, held.as_ref().and_then(|h| with_count(h, 1))).map_err(|_| ())?;
        if let Some(i) = &inside
            && hand_place.insert(host, tx, &ItemResource::of(i), 1) != Ok(1)
        {
            return Err(());
        }
        Ok(())
    });
    if ok.is_err() {
        return false;
    }
    let dim = player_dim(&*host, player);
    if let Some(i) = &inside
        && paired_of(i).is_some()
    {
        dsp::note_paired(i, Whereabouts::Carried { player });
    }
    if let Some(h) = &held
        && paired_of(h).is_some()
    {
        let at = if block_id(&*host, level, p).as_deref() == Some(RECEPTACLE) {
            Whereabouts::Receptacle { dimension: dim.clone(), pos: p }
        } else {
            Whereabouts::Pedestal { dimension: dim.clone(), pos: p }
        };
        dsp::note_paired(h, at);
    }
    sync_at(host, arr(p));
    if block_id(&*host, level, p).as_deref() == Some(RECEPTACLE) {
        st(|s| s.changed.insert((dim, p)));
    }
    true
}

/// A displacer used on a receptacle or pedestal while sneaking (vanilla skips the block's own use then): the
/// pedestal's and receptacle's slot rules. None for other blocks.
pub(crate) fn item_used_on(host: &mut dyn ServerHost, player: u128, hand: Hand, p: [i32; 3]) -> Option<InteractionResult> {
    let pl = host.player(player)?;
    let level = pl.level(&*host)?;
    match block_id(&*host, level, pos(p))?.as_str() {
        PEDESTAL => {
            swap_slot(host, player, hand, pos(p));
            Some(InteractionResult::SuccessServer)
        }
        RECEPTACLE => Some(receptacle_use(host, player, hand, pos(p))),
        _ => None,
    }
}

fn receptacle_use(host: &mut dyn ServerHost, player: u128, hand: Hand, p: Pos) -> InteractionResult {
    let Some(level) = host.player(player).and_then(|pl| pl.level(&*host)) else { return InteractionResult::Pass };
    // With a redstone signal right-clicks do nothing special.
    if level.has_neighbor_signal(&*host, arr(p)) {
        return InteractionResult::Pass;
    }
    let held = ItemPlace::PlayerHand { player, hand }.owned(host);
    if held.as_ref().is_some_and(|s| id_of(&*host, s) == CHARGED_OBSIDIAN) {
        // The camouflage look; the obsidian is not used up.
        let camo = level.block_property(&*host, arr(p), "camo").as_deref() == Some("true");
        set_prop(host, arr(p), "camo", if camo { "false" } else { "true" });
        return InteractionResult::SuccessServer;
    }
    if swap_slot(host, player, hand, p) { InteractionResult::SuccessServer } else { InteractionResult::Pass }
}

/// The client's answer, the same checks read-only (so the client never predicts placing the held block).
fn client_answer(host: &dyn ClientHost, held: Option<&ItemStack>) -> Option<InteractionResult> {
    match held {
        None => Some(InteractionResult::Success),
        Some(s) => {
            let id = id_of(host, s);
            (dsp::is_displacer(&id) || id == CHARGED_OBSIDIAN).then_some(InteractionResult::Success)
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ReceptaclePart {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(h) => client_answer(&*h, None),
            HostSide::Server(h) => Some(receptacle_use(h, event.click.player, event.click.hand, pos(event.click.pos))),
        }
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(h) => client_answer(&*h, event.click.stack),
            HostSide::Server(h) => match receptacle_use(h, event.click.player, event.click.hand, pos(event.click.pos)) {
                InteractionResult::Pass => None,
                r => Some(r),
            },
        }
    }

    /// Automation (hoppers, pipes) or any other change of the slot.
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        if event.observer.is_some() {
            return;
        }
        let dim = host.dimension().to_owned();
        let p = Pos::new(event.pos.x, event.pos.y, event.pos.z);
        st(|s| s.changed.insert((dim, p)));
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ReceptaclePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    /// Only displacers go in.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(cached_item_id(event.stack.item()).is_some_and(dsp::is_displacer))
    }

    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }

    /// Each tick the receptacle makes sure the server tick knows it (its state after a load comes from its NBT).
    /// Once it is known there is nothing more to do: it sleeps, and a load (the only way its record is dropped while
    /// it stands, the chunk going, or the world closing) or a change of its properties wakes it (`sleep`).
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // The two flags are read in place: no copy of the fields per tick (perf budget).
        let Some((at, level, open, powered)) =
            event.subject.with_view(|v| (v.position(), v.level(), get_b(v.nbt(), "open"), get_b(v.nbt(), "powered")))
        else {
            return;
        };
        let dim = event.subject.host().dimension().to_owned();
        let p = pos(at);
        st(|s| {
            s.recs.entry((dim, p)).or_insert_with(|| Rec {
                phase: if open { Phase::Open } else { Phase::Idle },
                powered,
                noted: false,
            });
        });
        super::sleep::doze(event.subject.host(), level, at);
    }
}

// ---- The portal block ------------------------------------------------------------------------------------------------

fn in_plane(normal: Axis) -> impl Iterator<Item = Dir> {
    Dir::ALL.into_iter().filter(move |d| d.axis() != normal)
}

/// Each portal block's framed in-plane sides (one bit per `Dir`) and the second (game time / 20) they were read in:
/// the render reads its four neighbours once a second, not every frame (perf budget). A frame that changes under a
/// portal breaks it within a tick anyway.
static FRAMED: Mutex<Option<HashMap<Pos, (i64, u8)>>> = Mutex::new(None);

fn framed_sides(host: &dyn ClientHost, p: Pos, normal: Axis, now: i64) -> u8 {
    let second = now.div_euclid(20);
    let mut g = FRAMED.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(&(t, mask)) = m.get(&p)
        && t == second
    {
        return mask;
    }
    let level = host.level(host.dimension());
    let neighbour = |d: Dir| level.and_then(|l| l.block(host, arr(p.offset(d)))).and_then(|k| k.id(host));
    let mask = in_plane(normal).filter(|&d| matches!(neighbour(d), Some(CHARGED_OBSIDIAN | RECEPTACLE))).fold(0u8, |m, d| m | (1 << d as u8));
    if m.len() > 8192 {
        m.clear();
    }
    m.insert(p, (second, mask));
    mask
}

fn frame_or_portal(id: Option<&str>) -> bool {
    matches!(id, Some(PORTAL | CHARGED_OBSIDIAN | RECEPTACLE))
}

#[mod_api::sunrise_part]
impl BlockPart for PortalPart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        let p = Pos::new(event.pos.x, event.pos.y, event.pos.z);
        let dim = event.dimension.to_owned();
        st(|s| s.inside.push((dim, event.entity, p)));
    }

    /// A neighbour in the portal's plane that is not portal, frame or receptacle: the block removes itself on the
    /// next tick (and the whole portal follows).
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let normal = level.state_string(event.state).and_then(|s| s.split("normal=").nth(1).and_then(|r| r.get(..1).map(str::to_owned)))?;
        let d = dir_of(event.direction);
        if d.axis().name() == normal {
            return None;
        }
        if !frame_or_portal(level.state_block(event.neighbour))
            && let Some(k) = PORTAL_KEY.get().copied()
        {
            let _ = level.schedule_block_tick([event.pos.x, event.pos.y, event.pos.z], k, 1);
        }
        None
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let p = [event.pos.x, event.pos.y, event.pos.z];
        let Some(normal) = level.state_string(event.state).and_then(|s| s.split("normal=").nth(1).and_then(|r| Axis::from_name(r.get(..1)?))) else {
            return Flow::Continue;
        };
        let ok: Vec<bool> = in_plane(normal).map(|d| {
            let o = d.offset();
            let q = [p[0] + o.x, p[1] + o.y, p[2] + o.z];
            frame_or_portal(level.block_state(q).and_then(|s| level.state_block(s)))
        }).collect();
        let ok: [bool; 4] = [ok[0], ok[1], ok[2], ok[3]];
        if !rules::portal_block_stays(true, ok)
            && let Some(air) = level.block_state_id("minecraft:air")
        {
            let _ = level.set_block(p, air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
        Flow::Continue
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for PortalPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, _event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    /// The portal surface: a plane through the block's middle (both sides) and thin glowing strips along frame
    /// edges; hidden near a player who just arrived (14 "Arrival hide").
    ///
    /// A field guide scene (GuideME, `nbt='{guide:1,edges:"down,west"}'`) has no world: its position is the scene's,
    /// so it reads nothing from the level, notes nothing for the particles or the hide, and takes the in-plane sides
    /// that touch the frame from `edges` (comma-separated direction names).
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let p = Pos::new(event.pos[0], event.pos[1], event.pos[2]);
        let Some(normal) = state_text(host, event.state).and_then(|s| s.split("normal=").nth(1).and_then(|r| Axis::from_name(r.get(..1)?))) else {
            return;
        };
        let guide = get_b(event.entity.nbt(), "guide");
        // The in-plane sides that touch the frame, one bit per `Dir`.
        let framed: u8 = if guide {
            get_s(event.entity.nbt(), "edges").split(',').filter_map(|s| Dir::from_name(s.trim())).fold(0u8, |m, d| m | (1 << d as u8))
        } else {
            // The particles come from the noted blocks: none beyond `DETAIL_DISTANCE` (the surface still draws).
            if !far(&*event.draw, event.pos, DETAIL_DISTANCE) {
                super::displacer_fx::note_portal_block(p, normal);
            }
            if super::displacer_fx::hidden(p) {
                return;
            }
            framed_sides(host, p, normal, event.draw.game_time())
        };
        let draw = &mut *event.draw;
        if guide {
            draw.set_light(0xF000F0);
        } else {
            draw.level_light();
        }
        let (a, b) = normal.plane();
        // Corners of the middle plane in block space: c + u a + v b, u, v in 0..1.
        let n = match normal {
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => [0.0, 1.0, 0.0],
            Axis::Z => [0.0, 0.0, 1.0],
        };
        let (av, bv) = ([a.x as f32, a.y as f32, a.z as f32], [b.x as f32, b.y as f32, b.z as f32]);
        let point = |u: f32, v: f32, off: f32| -> [f32; 3] {
            std::array::from_fn(|k| n[k] * (0.5 + off) + av[k] * u + bv[k] * v)
        };
        let quad = |draw: &mut dyn BlockEntityDrawContext, u0: f32, v0: f32, u1: f32, v1: f32, off: f32, tex: [f32; 4]| {
            let front = [point(u0, v1, off), point(u0, v0, off), point(u1, v0, off), point(u1, v1, off)];
            let back = [front[3], front[2], front[1], front[0]];
            draw.quad(SURFACE, front, tex, 0xFFFFFF);
            draw.quad(SURFACE, back, tex, 0xFFFFFF);
        };
        quad(draw, 0.0, 0.0, 1.0, 1.0, 0.0, [0.0, 0.0, 16.0, 16.0]);
        // Edge strips where the neighbour in the plane is charged obsidian or a receptacle (brighter, a little off
        // the plane on each side).
        let strip = 0.0625;
        for d in in_plane(normal) {
            if framed & (1 << d as u8) == 0 {
                continue;
            }
            let o = d.offset();
            let (du, dv) = (o.x * a.x + o.y * a.y + o.z * a.z, o.x * b.x + o.y * b.y + o.z * b.z);
            let (u0, v0, u1, v1) = match (du, dv) {
                (1, _) => (1.0 - strip, 0.0, 1.0, 1.0),
                (-1, _) => (0.0, 0.0, strip, 1.0),
                (_, 1) => (0.0, 1.0 - strip, 1.0, 1.0),
                _ => (0.0, 0.0, 1.0, strip),
            };
            draw.unlit(true);
            for off in [-0.01, 0.01] {
                quad(draw, u0, v0, u1, v1, off, [u0 * 16.0, v0 * 16.0, u1 * 16.0, v1 * 16.0]);
            }
            draw.unlit(false);
        }
    }
}

// ---- The pedestal ------------------------------------------------------------------------------------------------

/// Right-click on a filled pedestal (not sneaking): the player goes to that displacer's destination, free.
fn pedestal_teleport(host: &mut dyn ServerHost, player: u128, p: Pos) {
    let Some(pl) = host.player(player) else { return };
    let Some(level) = pl.level(&*host) else { return };
    let Some(stack) = slot_stack(&*host, level, p) else { return };
    let dim = player_dim(&*host, player);
    match dsp::destination(host, &stack) {
        Ok(to) => {
            // Silent over any wool.
            let below = level.block(&*host, arr(p.offset(Dir::Down)));
            let silent = below.is_some_and(|k| block_in_tag(&*host, k, "minecraft:wool").unwrap_or(false));
            let arrives = is_receptacle_arrival(&*host, &to);
            let ok = if silent { teleport_silently(host, pl.entity(), &dim, &to) } else { teleport_entity(host, pl.entity(), &dim, &to) };
            if ok && arrives {
                arrived_by_portal(host, pl.entity(), Some(player));
            }
        }
        Err(Some(m)) => say(host, player, m, None),
        Err(None) => {}
    }
}

fn teleport_silently(host: &mut dyn ServerHost, e: EntityRef, from_dim: &str, to: &Location) -> bool {
    let root = e.root_vehicle(&*host).unwrap_or(e);
    let facing = to.facing.map(|(yaw, pitch)| [yaw, pitch]);
    let dest = [to.x, to.y, to.z];
    if to.dimension == from_dim { root.teleport_to(host, dest, facing) } else { root.teleport_to_level(host, &to.dimension, dest, facing) }
}

fn pedestal_use(host: &mut dyn ServerHost, player: u128, hand: Hand, p: Pos) -> InteractionResult {
    let Some(pl) = host.player(player) else { return InteractionResult::Pass };
    let Some(level) = pl.level(&*host) else { return InteractionResult::Pass };
    let filled = slot_stack(&*host, level, p).is_some();
    if sneaking(&*host, pl) || !filled {
        return if swap_slot(host, player, hand, p) { InteractionResult::SuccessServer } else { InteractionResult::Pass };
    }
    pedestal_teleport(host, player, p);
    InteractionResult::SuccessServer
}

#[mod_api::sunrise_part]
impl BlockPart for PedestalPart {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(h) => Some(pedestal_use(h, event.click.player, event.click.hand, pos(event.click.pos))),
        }
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(h) => {
                let held = event.click.stack.map(|s| id_of(&*h, s));
                held.is_some_and(|id| dsp::is_displacer(&id)).then_some(InteractionResult::Success)
            }
            HostSide::Server(h) => {
                let filled = h.player(event.click.player).and_then(|pl| pl.level(&*h)).and_then(|l| slot_stack(&*h, l, pos(event.click.pos))).is_some();
                let held_displacer = event.click.stack.is_some_and(|s| dsp::is_displacer(&id_of(&*h, s)));
                if !held_displacer && !filled {
                    return None;
                }
                match pedestal_use(h, event.click.player, event.click.hand, pos(event.click.pos)) {
                    InteractionResult::Pass => None,
                    r => Some(r),
                }
            }
        }
    }

    /// Faces the placer, in 16 steps of 22.5 degrees.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let yaw = placer.rotation(&*host).map(|r| r[0]).unwrap_or(0.0);
        let step = (((yaw + 180.0) * 16.0 / 360.0).round() as i32).rem_euclid(16);
        set_prop(host, event.pos, "rotation", &step.to_string());
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for PedestalPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(cached_item_id(event.stack.item()).is_some_and(dsp::is_displacer))
    }

    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }

    /// The paired record learns where a paired displacer on a pedestal is, each time the pedestal loads. After its
    /// first tick every later one would return at once: it sleeps until it loads again (`sleep`).
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((at, own)) = event.subject.with_view(|v| (v.position(), v.level())) else { return };
        let host = event.subject.host();
        let dim = host.dimension().to_owned();
        let p = pos(at);
        if !st(|s| s.pedestals.insert((dim.clone(), p))) {
            super::sleep::doze(host, own, at);
            return;
        }
        if let Some(level) = host.level(&dim)
            && let Some(s) = slot_stack(&*host, level, p)
            && paired_of(&s).is_some()
        {
            dsp::note_paired(&s, Whereabouts::Pedestal { dimension: dim, pos: p });
        }
        super::sleep::doze(host, own, at);
    }

    /// The pedestal model turned to its facing, the displacer on top and the name label (14 "Pedestal").
    ///
    /// A field guide scene (GuideME, `nbt='{guide:1,item:"sunnyevolution:displacer",label:"Home"}'`) has no world:
    /// the held displacer is `item` and the label, always shown, is `label`.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let rotation = state_text(host, event.state)
            .and_then(|s| s.split("rotation=").nth(1).and_then(|r| r.split([',', ']']).next().and_then(|n| n.parse::<i32>().ok())))
            .unwrap_or(0);
        let angle = -(rotation as f32) * 22.5;
        if get_b(event.entity.nbt(), "guide") {
            let item = stack_of(host, &get_s(event.entity.nbt(), "item"), 1);
            let label = get_s(event.entity.nbt(), "label");
            let draw = &mut *event.draw;
            draw.set_light(0xF000F0);
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5, 0.0, 0.5]);
            draw.block(event.state);
            if let Some(s) = &item {
                draw.push();
                draw.translate([0.5, 0.79, 0.52]);
                draw.rotate_about([1.0, 0.0, 0.0], -67.5, [0.0, 0.0, 0.0]);
                draw.scale([0.5, 0.5, 0.5]);
                draw.item(s, ItemDisplayContext::Fixed, None, 0);
                draw.pop();
            }
            draw.pop();
            if item.is_some() && !label.is_empty() {
                let camera = draw.view().camera.position;
                let p = event.pos;
                let at = [p[0] as f64 + 0.5, p[1] as f64 + 1.125, p[2] as f64 + 0.5];
                let face = ((camera[0] - at[0]).atan2(camera[2] - at[2])).to_degrees() as f32;
                let text = Text::literal(label);
                draw.push();
                draw.translate([0.5, 1.125, 0.5]);
                draw.rotate_about([0.0, 1.0, 0.0], face, [0.0, 0.0, 0.0]);
                draw.scale([0.02, -0.02, 0.02]);
                let w = draw.text_width(&text);
                draw.translate([0.0, 0.0, -0.5]);
                let _ = draw.text(&text, [-w / 2.0 + 1.0, 1.0], 0x3F3F3F, true, None);
                draw.translate([0.0, 0.0, 0.5]);
                let _ = draw.text(&text, [-w / 2.0, 0.0], 0xFFFFFF, true, None);
                draw.pop();
            }
            return;
        }
        let item = host.level(host.dimension()).and_then(|l| host.block_entity(l, event.pos)).and_then(|e| e.item_slot(host, 0).ok().flatten());
        let camera = event.draw.view().camera.position;
        let (yaw, pitch) = (event.draw.view().camera.yaw, event.draw.view().camera.pitch);
        let draw = &mut *event.draw;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5, 0.0, 0.5]);
        draw.level_light();
        draw.block(event.state);
        if let Some(s) = &item {
            draw.push();
            draw.translate([0.5, 0.79, 0.52]);
            draw.rotate_about([1.0, 0.0, 0.0], -67.5, [0.0, 0.0, 0.0]);
            draw.scale([0.5, 0.5, 0.5]);
            draw.item(s, ItemDisplayContext::Fixed, None, 0);
            draw.pop();
        }
        draw.pop();
        let Some(s) = item else { return };
        let label = if id_of(host, &s) == dsp::ADVANCED {
            dsp::advanced_of(&s).selected_place().map(|p| p.name.clone())
        } else {
            dsp::custom_name(&s)
        };
        let Some(label) = label.filter(|l| !l.is_empty()) else { return };
        // Shown while the viewer looks at the pedestal within 10 blocks, or while sneaking (inverted by the option).
        let p = event.pos;
        let looking = looks_at(camera, yaw, pitch, [p[0] as f64, p[1] as f64, p[2] as f64], 10.0);
        let sneak = host.local_player().is_some_and(|pl| sneaking(host, pl));
        let show = if config().displacer.pedestal_labels_inverted { sneak } else { looking || sneak };
        if !show {
            return;
        }
        let at = [p[0] as f64 + 0.5, p[1] as f64 + 1.125, p[2] as f64 + 0.5];
        let face = ((camera[0] - at[0]).atan2(camera[2] - at[2])).to_degrees() as f32;
        let text = Text::literal(label);
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5, 1.125, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], face, [0.0, 0.0, 0.0]);
        draw.scale([0.02, -0.02, 0.02]);
        let w = draw.text_width(&text);
        draw.translate([0.0, 0.0, -0.5]);
        let _ = draw.text(&text, [-w / 2.0 + 1.0, 1.0], 0x3F3F3F, true, None);
        draw.translate([0.0, 0.0, 0.5]);
        let _ = draw.text(&text, [-w / 2.0, 0.0], 0xFFFFFF, true, None);
        draw.pop();
    }
}

/// Whether the camera's look ray hits the block cube at `corner` within `range` blocks.
fn looks_at(eye: [f64; 3], yaw: f32, pitch: f32, corner: [f64; 3], range: f64) -> bool {
    let (y, p) = ((yaw as f64).to_radians(), (pitch as f64).to_radians());
    let d = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
    let (mut t0, mut t1) = (0.0f64, range);
    for k in 0..3 {
        let (lo, hi) = (corner[k], corner[k] + 1.0);
        if d[k].abs() < 1e-9 {
            if eye[k] < lo || eye[k] > hi {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo - eye[k]) / d[k], (hi - eye[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return false;
        }
    }
    true
}
