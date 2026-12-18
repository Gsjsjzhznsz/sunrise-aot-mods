//! AE2's ME network on the server: devices report from their block entity's tick, cables are walked from them into
//! grids (`grid::Network`: channels, controllers, ad hoc limits), and each grid keeps one energy buffer (AE2's
//! EnergyService: stores' capacity, idle and channel draw, power lost and back after 30 ticks).
//!
//! The logic is the upstream port's `rebuild` and power pass (`ae2-horizon/mixins/ae2/me.rs`), on the fork's API:
//! one state per level (`NETS`, keyed by the level's id) instead of the swapped thread locals, block reads through
//! `LevelRef`, block states through `set_block_property`, and FE through the game's energy buffer on the
//! acceptor and the controller (`block_entity_energy`), which the fork's `ENERGY` capability answers for every mod.

use crate::config::config;
use crate::grid::{ControllerState, Network, NodeKind};
use crate::util::*;
use mod_api::*;
use std::collections::{HashMap, HashSet, VecDeque};
use crate::api::hosts::{MatrixRole, MatrixRule};
use crate::matrix::Matrix;
use std::sync::{Arc, Mutex};

// ---- AE2's blocks by name

/// `ae2:name` → `name`, with AE2's flat parts and lit twins named as their blocks.
pub(crate) fn ae2_name(id: &str) -> Option<&str> {
    let id = crate::api::hosts::base_of(id);
    id.strip_prefix("ae2:").map(|n| match n {
        "cable_interface" => "interface",
        "cable_pattern_provider" => "pattern_provider",
        "cable_energy_acceptor" => "energy_acceptor",
        "hz_monitor_lit" => "monitor",
        "hz_semi_dark_monitor_lit" => "semi_dark_monitor",
        "hz_dark_monitor_lit" => "dark_monitor",
        n => n,
    })
}

/// Devices: everything that joins a network or holds items (they get a block entity that reports in).
pub(crate) const DEVICES: &[&str] = &[
    "controller", "drive", "chest", "interface", "pattern_provider", "io_port", "molecular_assembler",
    "energy_acceptor", "energy_cell", "dense_energy_cell", "creative_energy_cell", "vibration_chamber",
    "crafting_unit", "crafting_accelerator", "crafting_monitor", "1k_crafting_storage", "4k_crafting_storage",
    "16k_crafting_storage", "64k_crafting_storage", "256k_crafting_storage", "wireless_access_point",
    "quantum_ring", "quantum_link", "spatial_io_port", "spatial_pylon", "spatial_anchor", "cell_workbench",
    "inscriber", "charger", "condenser", "crystal_resonance_generator", "terminal", "crafting_terminal",
    "pattern_encoding_terminal", "pattern_access_terminal", "level_emitter", "import_bus", "export_bus", "storage_bus",
    "growth_accelerator", "me_p2p_tunnel", "item_p2p_tunnel", "fluid_p2p_tunnel", "redstone_p2p_tunnel",
    "light_p2p_tunnel", "fe_p2p_tunnel", "annihilation_plane", "formation_plane", "energy_level_emitter",
    "storage_monitor", "conversion_monitor", "monitor", "semi_dark_monitor", "dark_monitor", "quartz_fiber",
    "toggle_bus", "inverted_toggle_bus", "debug_phantom_node",
];

pub(crate) fn is_device(block: &str) -> bool {
    ae2_name(block).is_some_and(|n| DEVICES.contains(&n)) || crate::api::hosts::matrix_role(block).is_some()
}

/// A cable's colour (`fluix` for AE2's transparent one) and whether it is dense.
pub(crate) fn cable(block: &str) -> Option<(&str, bool)> {
    let name = ae2_name(block)?;
    for suffix in ["_glass_cable", "_covered_cable", "_smart_cable", "_covered_dense_cable", "_smart_dense_cable"] {
        if let Some(color) = name.strip_suffix(suffix) {
            return Some((color, suffix.contains("dense")));
        }
    }
    None
}

pub(crate) fn is_network_block(block: &str) -> bool {
    is_device(block) || cable(block).is_some() || block == EXT
}

// ---- Other mods' grid nodes (`api::report_external_node`: Ender IO's ME conduit)

/// The network's name for a position another mod reported as a grid node (`node_block`); never a block's id.
pub(crate) const EXT: &str = "ae2:external_node";

#[derive(Clone, Copy, PartialEq)]
enum Reported {
    Cable(crate::api::ExternalNode),
    Device(crate::api::device::DeviceNode),
}

/// One level's reported nodes: each with the tick it was last reported, and the level's tick as its rebuild last
/// counted it.
#[derive(Default)]
struct ExtLevel {
    tick: u64,
    nodes: HashMap<Pos, (Reported, u64)>,
    /// Grid links between two reported nodes (`api::device::report_grid_link`): the ordered ends and the tick last reported.
    links: HashMap<(Pos, Pos), u64>,
}

/// Kept apart from `NETS`: a report may come while a level's state is out for its rebuild.
static EXTERNAL: Mutex<Option<HashMap<&'static str, ExtLevel>>> = Mutex::new(None);

fn with_ext<R>(dim: &'static str, f: impl FnOnce(&mut ExtLevel) -> R) -> R {
    let mut g = EXTERNAL.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new).entry(dim).or_default())
}

/// A node's report: a new one or a change makes the level's grids again.
pub(crate) fn report_external(dim: &'static str, pos: Pos, node: crate::api::ExternalNode) {
    let node = Reported::Cable(node);
    let changed = with_ext(dim, |e| {
        let seen = e.tick;
        e.nodes.insert(pos, (node, seen)).is_none_or(|(was, _)| was != node)
    });
    if changed {
        mark_dirty(dim);
    }
}

/// A device node's report (`api::device::report_device_node`).
#[allow(dead_code)]
pub(crate) fn report_device(dim: &'static str, pos: Pos, node: crate::api::device::DeviceNode) {
    let node = Reported::Device(node);
    let changed = with_ext(dim, |e| {
        let seen = e.tick;
        e.nodes.insert(pos, (node, seen)).is_none_or(|(was, _)| was != node)
    });
    if changed {
        mark_dirty(dim);
    }
}

/// A node removed: it leaves at once.
pub(crate) fn remove_external(dim: &'static str, pos: Pos) {
    if with_ext(dim, |e| e.nodes.remove(&pos).is_some()) {
        mark_dirty(dim);
    }
}

/// A grid link's report (`api::device::report_grid_link`, ends already ordered): a new one makes the level's grids again.
pub(crate) fn report_link(dim: &'static str, a: Pos, b: Pos) {
    let new = with_ext(dim, |e| {
        let seen = e.tick;
        e.links.insert((a, b), seen).is_none()
    });
    if new {
        mark_dirty(dim);
    }
}

/// A link removed: it leaves at once.
pub(crate) fn remove_link(dim: &'static str, a: Pos, b: Pos) {
    if with_ext(dim, |e| e.links.remove(&(a, b)).is_some()) {
        mark_dirty(dim);
    }
}

/// Whether the link is still reported and joined its two ends at the last walk.
pub(crate) fn link_up(dim: &'static str, a: Pos, b: Pos) -> bool {
    with_ext(dim, |e| e.links.contains_key(&(a, b))) && with_net(dim, |n| n.linked.contains(&(a, b)))
}

/// At a rebuild: the links not reported for 40 ticks go (as nodes do); whether any did.
fn expire_links(dim: &'static str, tick: u64) -> bool {
    with_ext(dim, |e| {
        let before = e.links.len();
        e.links.retain(|_, seen| tick.saturating_sub(*seen) <= 40);
        e.links.len() != before
    })
}

/// A walk's last step: every reported link whose two ends were walked joins them (GridHelper.createConnection); the
/// links made.
fn connect_links(graph: &mut Network, blocks: &HashMap<Pos, String>, links: impl IntoIterator<Item = (Pos, Pos)>) -> HashSet<(Pos, Pos)> {
    let mut made = HashSet::new();
    for (a, b) in links {
        if blocks.contains_key(&a) && blocks.contains_key(&b) {
            graph.connect(pack(a), pack(b));
            made.insert((a, b));
        }
    }
    made
}

fn reported(dim: &'static str, pos: Pos) -> Option<Reported> {
    if is_hosted(pos) {
        return None;
    }
    with_ext(dim, |e| e.nodes.get(&pos).map(|(n, _)| *n))
}

/// The node reported at `pos`, if any (a hosted position never is one; cables only for Joeypc6's API).
pub(crate) fn external(dim: &'static str, pos: Pos) -> Option<crate::api::ExternalNode> {
    match reported(dim, pos) {
        Some(Reported::Cable(n)) => Some(n),
        _ => None,
    }
}

/// At a rebuild: the nodes not reported for 40 ticks go (as devices do); the positions left.
fn expire_external(dim: &'static str, tick: u64) -> Vec<Pos> {
    with_ext(dim, |e| {
        e.tick = tick;
        e.nodes.retain(|_, (_, seen)| tick.saturating_sub(*seen) <= 40);
        e.nodes.keys().copied().collect()
    })
}

/// The grid node an external node is: AE2's cable or dense cable with its own idle draw.
pub(crate) fn ext_kind(node: &crate::api::ExternalNode) -> NodeKind {
    let kind = if node.dense { NodeKind::DENSE_CABLE } else { NodeKind::CABLE };
    NodeKind { idle_power: node.idle_power.max(0.0), ..kind }
}

fn reported_kind(node: &Reported) -> NodeKind {
    match node {
        Reported::Cable(n) => ext_kind(n),
        Reported::Device(n) => {
            let idle = n.idle_power.max(0.0);
            if n.requires_channel { NodeKind::device(idle) } else { NodeKind::passive(idle) }
        }
    }
}

/// Whether an external node may connect across step `d` (its side bit).
pub(crate) fn ext_opens(node: &crate::api::ExternalNode, d: Pos) -> bool {
    SIDES.iter().position(|s| *s == d).is_some_and(|s| node.sides >> s & 1 == 1)
}

fn reported_opens(node: &Reported, d: Pos) -> bool {
    match node {
        Reported::Cable(n) => ext_opens(n, d),
        Reported::Device(n) => SIDES.iter().position(|s| *s == d).is_some_and(|s| n.sides >> s & 1 == 1),
    }
}

/// Whether `q` (if it is an external node) opens toward its neighbour `p` (a hosted part: its cell).
fn ext_faces(dim: &'static str, q: Pos, p: Pos) -> bool {
    let p = real(p);
    reported(dim, q).is_none_or(|n| reported_opens(&n, [p[0] - q[0], p[1] - q[1], p[2] - q[2]]))
}

/// The join rule with an external node on either end, across step `d` from `a` to `b`: each external node's side
/// bit toward the other, and an AE2 block's side taking a cable (`a_takes`, `b_takes`, asked only when needed).
#[allow(dead_code)]
fn ext_link(a: Option<crate::api::ExternalNode>, b: Option<crate::api::ExternalNode>, d: Pos, a_takes: impl FnOnce() -> bool, b_takes: impl FnOnce() -> bool) -> bool {
    reported_link(a.map(Reported::Cable), b.map(Reported::Cable), d, a_takes, b_takes)
}

fn reported_link(a: Option<Reported>, b: Option<Reported>, d: Pos, a_takes: impl FnOnce() -> bool, b_takes: impl FnOnce() -> bool) -> bool {
    let back = [-d[0], -d[1], -d[2]];
    match (a, b) {
        (Some(x), Some(y)) => reported_opens(&x, d) && reported_opens(&y, back),
        (Some(x), None) => reported_opens(&x, d) && b_takes(),
        (None, Some(y)) => reported_opens(&y, back) && a_takes(),
        (None, None) => false,
    }
}

/// The block at `pos` as the grid walk sees it: a reported external node is `EXT`, else `block_id`.
pub(crate) fn node_block(host: &dyn Host, level: LevelRef, pos: Pos) -> String {
    if reported(host.dimension(), pos).is_some() {
        return EXT.to_owned();
    }
    block_id(host, level, pos)
}

/// CableBusContainer.getGridNode(side) for a cell: its cable's node on a side with no part or facade, or the part's
/// outer node there (getExternalFacingNode: the toggle buses, the quartz fiber, the ME P2P tunnel's front).
pub(crate) fn cell_side_takes(c: &crate::bus::Cell, side: usize) -> bool {
    c.facades[side].is_none()
        && match c.parts[side].as_deref() {
            None => !c.cable.is_empty(),
            Some(id) => crate::links::has_outer(id) || id == "ae2:me_p2p_tunnel",
        }
}

/// `api::accepts_cable`: whether the AE2 block at `pos` takes a cable on side `side`.
pub(crate) fn accepts_cable(host: &dyn Host, level: LevelRef, pos: Pos, side: usize) -> bool {
    let Some(d) = SIDES.get(side).copied() else { return false };
    if is_hosted(pos) {
        return false;
    }
    if let Some(c) = crate::bus::cell(host, level, pos) {
        return cell_side_takes(&c, side);
    }
    let b = block_id(host, level, pos);
    b != EXT && is_network_block(&b) && open_toward(host, level, pos, &b, d)
}

/// `api::channels_in_use`: the most channels over the node's connections at the last rebuild.
pub(crate) fn channels_at(dim: &'static str, pos: Pos) -> Option<u32> {
    with_net(dim, |n| {
        let g = n.grids.get(*n.grid_of.get(&pos)?)?;
        Some(g.side_channels.get(&pos).map_or(0, |s| s.iter().copied().max().unwrap_or(0)))
    })
}

/// Parts: they sit on a cable and join it through their back.
pub(crate) fn is_part(block: &str) -> bool {
    crate::api::hosts::base_of(block).strip_prefix("ae2:").is_some_and(|n| {
        n.ends_with("_bus")
            || n.ends_with("_p2p_tunnel")
            || n.ends_with("_plane")
            || matches!(
                n,
                "terminal" | "crafting_terminal" | "pattern_encoding_terminal" | "pattern_access_terminal" | "level_emitter"
                    | "energy_level_emitter" | "storage_monitor" | "conversion_monitor" | "cable_interface"
                    | "cable_pattern_provider" | "cable_energy_acceptor" | "monitor" | "semi_dark_monitor" | "dark_monitor"
                    | "hz_monitor_lit" | "hz_semi_dark_monitor_lit" | "hz_dark_monitor_lit" | "quartz_fiber" | "cable_anchor"
            )
    })
}

/// Parts and the crystal resonance generator join on their back only.
fn back_only(block: &str) -> bool {
    is_part(block) || ae2_name(block) == Some("crystal_resonance_generator")
}

/// Whether two neighbouring network blocks join (`AEColor.matches`: same colour, or either fluix).
pub(crate) fn joins(a: &str, b: &str) -> bool {
    match (cable(a), cable(b)) {
        (Some((ca, _)), Some((cb, _))) => ca == cb || ca == "fluix" || cb == "fluix",
        _ => true,
    }
}

pub(crate) fn is_crafting(block: &str) -> bool {
    matches!(ae2_name(block), Some(n) if n.starts_with("crafting_") && n != "crafting_terminal" || n.ends_with("_crafting_storage"))
        || crate::api::hosts::cpu_role(block).is_some()
}

/// The formed assembler matrix a block belongs to, as the last rebuild found it; None for any other block.
pub(crate) fn matrix_of(dim: &'static str, pos: Pos) -> Option<Arc<Matrix>> {
    with_net(dim, |n| n.matrices.get(&pos).cloned())
}

/// The grid node each block is (AE2's IGridNode flags and idle draw, AE a tick).
pub(crate) fn node_kind(block: &str) -> NodeKind {
    if let Some((_, idle)) = crate::api::hosts::matrix_role(block) {
        return NodeKind::device(idle);
    }
    if let Some((_, dense)) = cable(block) {
        return if dense { NodeKind::DENSE_CABLE } else { NodeKind::CABLE };
    }
    let mut kind = match ae2_name(block).unwrap_or("") {
        "controller" => NodeKind::CONTROLLER,
        "drive" => NodeKind::device(2.0),
        "chest" => NodeKind::device(1.0),
        "terminal" | "crafting_terminal" | "pattern_encoding_terminal" | "pattern_access_terminal" => NodeKind::device(0.5),
        "level_emitter" | "energy_level_emitter" => NodeKind::passive(1.0),
        "wireless_access_point" | "spatial_anchor" => NodeKind::device(0.0),
        n if is_crafting(&format!("ae2:{n}")) => NodeKind::device(1.0),
        "quantum_ring" | "quantum_link" => NodeKind { max_channels: 32, dense: true, ..NodeKind::passive(22.0) },
        "storage_monitor" | "conversion_monitor" => NodeKind::device(0.5),
        "monitor" | "semi_dark_monitor" | "dark_monitor" => NodeKind::passive(1.0 / 16.0),
        "quartz_fiber" | "toggle_bus" | "inverted_toggle_bus" | "light_detector" => NodeKind::passive(0.0),
        "import_bus" | "export_bus" | "storage_bus" | "interface" | "pattern_provider" | "io_port" => NodeKind::device(1.0),
        "annihilation_plane" | "formation_plane" | "spatial_io_port" => NodeKind::device(1.0),
        "redstone_p2p_tunnel" | "light_p2p_tunnel" => NodeKind::device(0.5),
        "me_p2p_tunnel" => NodeKind::device(2.0),
        "item_p2p_tunnel" | "fluid_p2p_tunnel" | "fe_p2p_tunnel" => NodeKind::device(2.0),
        n if n.ends_with("_p2p_tunnel") => NodeKind::device(1.0),
        "spatial_pylon" => NodeKind::device(0.5),
        "inscriber" => NodeKind::passive(0.0),
        "growth_accelerator" => NodeKind::passive(8.0),
        // PhantomNodeBlockEntity's main node: GridNode's defaults (idle 1 AE/t, no flags).
        "debug_phantom_node" => NodeKind::passive(1.0),
        _ => NodeKind::passive(0.0),
    };
    if let Some(p) = crate::api::hosts::idle_power(block) {
        kind.idle_power = p;
    }
    kind
}

/// CreativeEnergyCellBlockEntity.getAEMaxPower.
pub(crate) const CREATIVE_POWER: f64 = 9.22337203685477E14;

/// What a block holds of its grid's power (AEBasePoweredBlockEntity.internalMaxPower of the stores).
pub(crate) fn store_capacity(block: &str) -> f64 {
    match ae2_name(block).unwrap_or("") {
        "controller" => 8_000.0,
        "energy_cell" => 200_000.0,
        "dense_energy_cell" => 1_600_000.0,
        _ => 0.0,
    }
}

/// AEBasePoweredBlockEntity.getEnergyStorage: what takes FE from outside into the network.
pub(crate) fn takes_fe(block: &str) -> bool {
    matches!(ae2_name(block), Some("energy_acceptor" | "controller"))
}

/// The game's FE buffer on those (insert only): `block_entity_energy`. What comes in goes into the grid each tick.
pub(crate) const FE_BUFFER: i32 = 100_000;

/// Blocks with a `powered` look (terminals, parts): lit on a working network.
fn shows_power(block: &str) -> bool {
    (is_part(block) && !block.ends_with("level_emitter"))
        || matches!(
            ae2_name(block),
            Some("drive" | "chest" | "interface" | "pattern_provider" | "io_port" | "molecular_assembler" | "spatial_io_port"
                | "crafting_monitor" | "crafting_unit" | "crafting_accelerator" | "1k_crafting_storage" | "4k_crafting_storage"
                | "16k_crafting_storage" | "64k_crafting_storage" | "256k_crafting_storage" | "spatial_anchor")
        )
}

// ---- State

/// The side of `p` a connection to `q` leaves by: `q` beside it, or the part on that side of `p`'s cell.
fn side_toward(p: Pos, q: Pos) -> Option<usize> {
    if is_hosted(p) {
        return None;
    }
    if is_hosted(q) {
        let (cell, side) = host_cell(q);
        if cell == p {
            return Some(side);
        }
    }
    let r = real(q);
    SIDES.iter().position(|d| add(p, *d) == r)
}

/// Each node's channels per side from its grid's connections (GridConnection.getUsedChannels).
fn side_channels(edges: &HashMap<(u64, u64), u32>, by_id: &HashMap<u64, Pos>) -> HashMap<Pos, [u32; 6]> {
    let mut out: HashMap<Pos, [u32; 6]> = HashMap::new();
    for ((a, b), c) in edges {
        let (Some(pa), Some(pb)) = (by_id.get(a), by_id.get(b)) else { continue };
        for (p, q) in [(*pa, *pb), (*pb, *pa)] {
            if let Some(s) = side_toward(p, q) {
                out.entry(p).or_default()[s] = *c;
            }
        }
    }
    out
}

/// The channels the cable at `pos` carries on each side (all 0 off a grid).
pub(crate) fn side_channels_at(dim: &'static str, pos: Pos) -> [u32; 6] {
    with_net(dim, |n| n.grid_of.get(&pos).and_then(|g| n.grids.get(*g)).and_then(|g| g.side_channels.get(&pos).copied()).unwrap_or_default())
}

/// One grid as the server last worked it out.
#[derive(Default, Clone)]
pub(crate) struct GridInfo {
    pub(crate) nodes: HashSet<Pos>,
    pub(crate) online: bool,
    pub(crate) conflict: bool,
    pub(crate) too_many: bool,
    pub(crate) nested_p2p: bool,
    pub(crate) channel_drain: f64,
    pub(crate) cable_channels: HashMap<Pos, u32>,
    /// The channels each cable carries on each side (`SIDES` order): CablePart.getChannelsOnSide, from the connection
    /// to that side's neighbour or to the part on that side of its cell.
    pub(crate) side_channels: HashMap<Pos, [u32; 6]>,
    pub(crate) active: HashSet<Pos>,
    pub(crate) idle: f64,
    pub(crate) channels: u32,
    /// [blocks] The power group's root, when quartz fibers join this grid's power with others' (`links`).
    pub(crate) power_group: Option<Pos>,
    /// fixA: where this grid goes on in other levels through quantum bridges (`xlink`): a node there, by level.
    pub(crate) xlinks: Vec<(&'static str, Pos)>,
}

impl GridInfo {
    pub(crate) fn root(&self) -> Option<Pos> {
        self.nodes.iter().min().copied()
    }

    /// [blocks] Where this grid's energy is kept: its power group's root (quartz fibers), else its own.
    pub(crate) fn power_root(&self) -> Option<Pos> {
        self.power_group.or_else(|| self.root())
    }
}

/// [blocks] The grids sharing `g`'s power (itself included).
fn group<'a>(grids: &'a [GridInfo], g: &GridInfo) -> Vec<&'a GridInfo> {
    let root = g.power_root();
    grids.iter().filter(|o| o.power_root() == root).collect()
}

/// [blocks] A power group's capacity and whether a creative energy cell is on it.
/// `group_capacity`, kept per power root until the grids or a device change (each energy cell and each rebuild's
/// cell looks asked it, a walk of the whole grid each: quadratic in the grid's size).
fn group_capacity_c(
    grids: &[GridInfo],
    g: &GridInfo,
    devices: &HashMap<Pos, (String, u64)>,
    caps: &std::cell::RefCell<HashMap<Pos, (f64, bool)>>,
) -> (f64, bool) {
    let Some(root) = g.power_root() else { return group_capacity(grids, g, devices) };
    if let Some(v) = caps.borrow().get(&root) {
        return *v;
    }
    let v = group_capacity(grids, g, devices);
    caps.borrow_mut().insert(root, v);
    v
}

fn group_capacity(grids: &[GridInfo], g: &GridInfo, devices: &HashMap<Pos, (String, u64)>) -> (f64, bool) {
    let members = group(grids, g);
    let cap = members.iter().map(|m| grid_capacity(m, devices)).sum();
    let creative = members.iter().any(|m| m.nodes.iter().any(|p| devices.get(p).is_some_and(|(id, _)| id == "ae2:creative_energy_cell")));
    (cap, creative)
}

/// Energy cells have no server ticker (Java's EnergyCellBlockEntity doesn't tick): the networks' pass reads a new
/// cell's stored energy from its block entity and writes its share back (`write_store_shares`), and sets its
/// comparator reading with its fill look (`apply_looks`).
pub(crate) fn untickable_store(block: &str) -> bool {
    matches!(block, "ae2:energy_cell" | "ae2:dense_energy_cell")
}

/// The networks' pass's new shares for the energy cells, onto their block entities (after the pass: a block entity
/// write can run hooks that read this level's networks).
fn write_store_shares(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str) {
    let pending: Vec<(Pos, f64)> = with_net(dim, |n| n.power_writes.iter().map(|(p, v)| (*p, *v)).collect());
    for (p, share) in pending {
        if !untickable_store(&block_id(&*host, level, p)) {
            continue;
        }
        with_net(dim, |n| n.power_writes.remove(&p));
        if let Some(be) = host.block_entity(level, p) {
            let mut c = Compound::new();
            set_internal_power(&mut c, share);
            let _ = be.merge_data(host, c);
        }
    }
}

/// The last walk's result (`rebuild`): what a pass with no grid change works on.
#[derive(Clone)]
pub(crate) struct Topo {
    starts: HashSet<Pos>,
    blocks: HashMap<Pos, String>,
    grids: Vec<GridInfo>,
    grid_of: HashMap<Pos, usize>,
    /// Each grid's idle draw from its nodes' kinds (what changes on its own is `dynamic_idle`).
    base_idle: Vec<f64>,
    walked: u64,
    matrices: HashMap<Pos, Arc<Matrix>>,
}

/// The part of a grid's idle draw that changes without a grid change: each drive's and chest's cells'
/// (StorageCell.getIdleDrain), each access point's, each spatial anchor's for its chunks.
fn dynamic_idle(host: &dyn ServerHost, level: LevelRef, dim: &'static str, nodes: &HashSet<Pos>, blocks: &HashMap<Pos, String>) -> f64 {
    nodes
        .iter()
        .filter_map(|p| Some((*p, blocks.get(p)?)))
        .map(|(p, b)| {
            if crate::storage::is_holder(b) {
                crate::storage::holder_idle(host, level, p, b)
            } else if b == crate::wireless::WAP {
                crate::wireless::wap_idle(host, level, p)
            } else if b == crate::anchor::ANCHOR {
                crate::anchor::idle(dim, p)
            } else {
                0.0
            }
        })
        .sum()
}

/// One level's networks.
#[derive(Default)]
pub(crate) struct LevelNet {
    /// The last walk (`rebuild`).
    pub(crate) topo: Option<Topo>,
    pub(crate) tick: u64,
    /// Each grid group's capacity and whether it has a creative cell, by power root (`group_capacity_c`); cleared
    /// when the grids are worked out again or a device changes.
    pub(crate) caps: std::cell::RefCell<HashMap<Pos, (f64, bool)>>,
    /// Each grid group's links to other levels, by power root (`grid_power`); cleared with `caps`.
    pub(crate) links_cache: std::cell::RefCell<HashMap<Pos, Vec<(&'static str, Pos)>>>,
    /// Device block entities seen ticking: block and tick.
    pub(crate) devices: HashMap<Pos, (String, u64)>,
    pub(crate) grids: Vec<GridInfo>,
    pub(crate) grid_of: HashMap<Pos, usize>,
    /// AE each grid holds, by its root (lowest position).
    pub(crate) energy: HashMap<Pos, f64>,
    /// What each store held at the last rebuild (a split, a lost block or a reload goes by it).
    node_power: HashMap<Pos, f64>,
    store_caps: HashMap<Pos, f64>,
    /// Each store's share, as last written on its block entity, and shares waiting for its tick to write them.
    power_saved: HashMap<Pos, f64>,
    pub(crate) power_writes: HashMap<Pos, f64>,
    /// Stores' saved power read from their block entities, waiting for the next rebuild.
    power_read: HashMap<Pos, f64>,
    /// Grids (by root) that lost power, and when: back after 30 ticks with power.
    power_lost: HashMap<Pos, u64>,
    power_look: u64,
    power_pools: Vec<(Pos, f64, bool)>,
    /// fixC: each power group's parts in other levels (quantum bridges), by root, as the last rebuild found them: the
    /// boot check between rebuilds (`power_due`) counts their energy and draw too.
    power_remote: HashMap<Pos, Vec<(&'static str, Pos)>>,
    /// EnergyService's averages by root: this second's injection and drain, then the averages a tick.
    pub(crate) energy_flow: HashMap<Pos, [f64; 4]>,
    /// Lit state last set.
    pub(crate) powered: HashMap<Pos, bool>,
    /// Block states to set at the end of the tick (a block entity is out of the world during its own tick).
    pub(crate) prop_sets: Vec<(Pos, &'static str, String)>,
    /// Every member of a formed assembler matrix, as the last rebuild found it, with its matrix.
    pub(crate) matrices: HashMap<Pos, Arc<Matrix>>,
    /// The grid links the last walk made (`connect_links`).
    linked: HashSet<(Pos, Pos)>,
    /// A block joined or left since the last rebuild.
    dirty: bool,
    /// P2P tunnels as their block entities last reported (stage 4): frequency, output, kind, tick seen.
    pub(crate) p2p: HashMap<Pos, P2pInfo>,
}

/// A P2P tunnel's settings (P2PTunnelPart: frequency, output), its kind (`ae2:item_p2p_tunnel`) and when it last ticked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct P2pInfo {
    pub(crate) freq: i64,
    pub(crate) output: bool,
    pub(crate) kind: String,
    pub(crate) seen: u64,
}

/// A tunnel's tick: its settings into the level's table (an ME tunnel's change makes the grids again).
pub(crate) fn report_p2p(dim: &'static str, pos: Pos, kind: &str, freq: i64, output: bool) {
    let changed = with_net(dim, |n| {
        let seen = n.tick;
        let was = n.p2p.insert(pos, P2pInfo { freq, output, kind: kind.to_owned(), seen });
        was.is_none_or(|w| w.freq != freq || w.output != output || w.kind != kind)
    });
    if changed && kind == "ae2:me_p2p_tunnel" {
        mark_dirty(dim);
    }
}

/// The other ends of the tunnel at `pos` (an input's outputs, an output's input) of its kind, on its grid, online and
/// with their channels (P2PTunnelPart.getOutputs / getInput).
pub(crate) fn p2p_peers(dim: &'static str, pos: Pos) -> Vec<Pos> {
    with_net(dim, |n| {
        let Some(me) = n.p2p.get(&pos).cloned() else { return Vec::new() };
        if me.freq == 0 {
            return Vec::new();
        }
        let Some(g) = n.grid_of.get(&pos).and_then(|g| n.grids.get(*g)) else { return Vec::new() };
        if !g.online || !g.active.contains(&pos) {
            return Vec::new();
        }
        let tick = n.tick;
        let mut out: Vec<Pos> = n
            .p2p
            .iter()
            .filter(|(q, i)| {
                **q != pos && i.freq == me.freq && i.kind == me.kind && i.output != me.output && tick.saturating_sub(i.seen) <= 40 && g.active.contains(*q)
            })
            .map(|(q, _)| *q)
            .collect();
        out.sort();
        out
    })
}

// polish: GridNodeState's NETWORK_BOOTING (Jade): the block's grid has power back but is still in its boot after a
// loss (`power_lost`, 32 ticks).
pub(crate) fn booting(dim: &'static str, pos: Pos) -> bool {
    with_net(dim, |n| {
        let Some(root) = n.grid_of.get(&pos).and_then(|g| n.grids.get(*g)).and_then(GridInfo::root) else { return false };
        n.power_lost.get(&root).is_some_and(|t| n.tick.saturating_sub(*t) < 32) && n.energy.get(&root).copied().unwrap_or(0.0) > 0.0
    })
}

pub(crate) fn p2p_info(dim: &'static str, pos: Pos) -> Option<P2pInfo> {
    with_net(dim, |n| n.p2p.get(&pos).cloned())
}

/// Every level's networks, by the level's id.
static NETS: Mutex<Option<HashMap<&'static str, LevelNet>>> = Mutex::new(None);
/// Levels whose blocks changed (set from hooks that may run while a level's state is out for its rebuild).
static DIRTY: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

/// Runs `f` on the level's networks.
pub(crate) fn with_net<R>(dim: &'static str, f: impl FnOnce(&mut LevelNet) -> R) -> R {
    let mut g = NETS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new).entry(dim).or_default())
}

/// Moves on every AE2 block change and every networks' rebuild: what the cable bus's cached looks are checked against.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn generation() -> u64 {
    GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn mark_dirty(dim: &'static str) {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::ticks::wake_all();
    DIRTY.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(dim);
}

// polish: every level's networks worked out again (`/ae2 channelmode`, a reloaded config); how many grids there were.
pub(crate) fn mark_all_dirty() -> usize {
    let (dims, grids): (Vec<&'static str>, usize) = {
        let g = NETS.lock().unwrap_or_else(|e| e.into_inner());
        g.as_ref().map_or((Vec::new(), 0), |m| (m.keys().copied().collect(), m.values().map(|n| n.grids.len()).sum()))
    };
    for d in dims {
        mark_dirty(d);
    }
    grids
}

/// TickHandler.getGridList: the node count of every grid of every level (the debug card's statistics).
pub(crate) fn all_grid_sizes() -> Vec<usize> {
    let g = NETS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().map_or_else(Vec::new, |m| m.values().flat_map(|n| n.grids.iter().map(|g| g.nodes.len())).collect())
}

/// The id of a level whose networks are kept (`dimension` as a level's id), as the network tables key it.
pub(crate) fn known_dim(dimension: &str) -> Option<&'static str> {
    let g = NETS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref()?.keys().copied().find(|d| *d == dimension)
}

pub(crate) fn forget_all() {
    crate::xlink::forget_all(); // fixA
    *EXTERNAL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *NETS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *DIRTY.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The grid a block is on, and whether it is online and the block has its channel.
pub(crate) fn device_state(dim: &'static str, pos: Pos) -> (Option<usize>, bool, bool) {
    with_net(dim, |n| {
        let g = n.grid_of.get(&pos).copied();
        let online = g.and_then(|g| n.grids.get(g)).is_some_and(|g| g.online);
        let active = g.and_then(|g| n.grids.get(g)).is_some_and(|g| g.online && g.active.contains(&pos));
        (g, online, active)
    })
}

/// The devices on the grid `pos` is on (position and block), if it is online (or any grid, `online` false).
pub(crate) fn grid_devices(dim: &'static str, pos: Pos, online: bool) -> Option<Vec<(Pos, String)>> {
    with_net(dim, |n| {
        let g = n.grids.get(*n.grid_of.get(&pos)?)?;
        if online && !g.online {
            return None;
        }
        Some(g.nodes.iter().filter_map(|p| n.devices.get(p).map(|(b, _)| (*p, b.clone()))).collect())
    })
}

/// Grid capacity: its stores plus GridEnergyStoragePerNode for each node.
fn grid_capacity(grid: &GridInfo, devices: &HashMap<Pos, (String, u64)>) -> f64 {
    grid.nodes
        .iter()
        .filter_map(|p| devices.get(p))
        .map(|(id, _)| if ae2_name(id) == Some("creative_energy_cell") { CREATIVE_POWER } else { store_capacity(id) })
        .sum::<f64>()
        + config().grid_energy_storage_per_node * grid.nodes.len() as f64
}

/// The stored AE and capacity of the grid at `pos`.
pub(crate) fn grid_power(dim: &'static str, pos: Pos) -> Option<(f64, f64)> {
    let (e, cap, links) = with_net(dim, |n| {
        let g = n.grids.get(*n.grid_of.get(&pos)?)?;
        let root = g.power_root()?;
        // The group's links to other levels, kept with its capacity (each energy cell's comparator asks a tick).
        let links = n
            .links_cache
            .borrow_mut()
            .entry(root)
            .or_insert_with(|| group(&n.grids, g).iter().flat_map(|m| m.xlinks.iter().copied()).collect())
            .clone();
        Some((n.energy.get(&root).copied().unwrap_or(0.0), group_capacity_c(&n.grids, g, &n.devices, &n.caps).0, links))
    })?;
    // fixA: with the grid's parts in other levels.
    if links.is_empty() {
        return Some((e, cap));
    }
    let (re, rcap, _, _) = remote_power(&remote_roots(&links));
    Some((e + re, cap + rcap))
}

/// IEnergyService.getIdlePowerUsage: the AE a tick the grid at `pos` draws idle (its nodes' and channels'), with its
/// power group's other grids and its parts in other levels. None off a grid.
pub(crate) fn grid_idle(dim: &'static str, pos: Pos) -> Option<f64> {
    let (own, links) = with_net(dim, |n| {
        let g = n.grids.get(*n.grid_of.get(&pos)?)?;
        let members = group(&n.grids, g);
        let own: f64 = members.iter().map(|m| m.idle + m.channel_drain).sum();
        Some((own, members.iter().flat_map(|m| m.xlinks.iter().copied()).collect::<Vec<_>>()))
    })?;
    let remote: f64 = remote_roots(&links)
        .iter()
        .map(|(d, root)| {
            with_net(d, |n| {
                n.grids.iter().find(|g| g.power_root() == Some(*root)).map_or(0.0, |g| group(&n.grids, g).iter().map(|m| m.idle + m.channel_drain).sum::<f64>())
            })
        })
        .sum();
    Some(own + remote)
}

/// AE a generator or acceptor at `pos` adds to its grid, as far as there is room: how much went in.
pub(crate) fn inject_power(dim: &'static str, pos: Pos, ae: f64) -> f64 {
    let (went, links) = with_net(dim, |n| {
        let Some(g) = n.grid_of.get(&pos).and_then(|g| n.grids.get(*g)) else { return (0.0, Vec::new()) };
        let cap = group_capacity_c(&n.grids, g, &n.devices, &n.caps).0;
        let links: Vec<(&'static str, Pos)> = group(&n.grids, g).iter().flat_map(|m| m.xlinks.iter().copied()).collect();
        let Some(root) = g.power_root() else { return (0.0, Vec::new()) };
        let e = n.energy.entry(root).or_insert(0.0);
        let went = ae.min((cap - *e).max(0.0));
        *e += went;
        n.energy_flow.entry(root).or_default()[0] += went;
        (went, links)
    });
    // fixA: what this level's part has no room for goes to the grid's parts in other levels.
    if went < ae && !links.is_empty() {
        return went + give_remote(&remote_roots(&links), ae - went);
    }
    went
}

/// EnergyService.extractAEPower: up to `ae` from the grid at `pos` (on an online grid).
pub(crate) fn extract_power(dim: &'static str, pos: Pos, ae: f64) -> f64 {
    let (came, links) = with_net(dim, |n| {
        let Some(g) = n.grid_of.get(&pos).and_then(|g| n.grids.get(*g)) else { return (0.0, Vec::new()) };
        if !g.online {
            return (0.0, Vec::new());
        }
        let Some(root) = g.power_root() else { return (0.0, Vec::new()) };
        let creative = group_capacity_c(&n.grids, g, &n.devices, &n.caps).1;
        if creative {
            return (ae, Vec::new());
        }
        let links: Vec<(&'static str, Pos)> = group(&n.grids, g).iter().flat_map(|m| m.xlinks.iter().copied()).collect();
        let e = n.energy.entry(root).or_insert(0.0);
        let came = ae.min(*e);
        *e -= came;
        n.energy_flow.entry(root).or_default()[1] += came;
        (came, links)
    });
    // fixA: the rest from the grid's parts in other levels (a creative energy cell there gives it all).
    if came < ae && !links.is_empty() {
        let roots = remote_roots(&links);
        if remote_power(&roots).3 {
            return ae;
        }
        return came + take_remote(&roots, ae - came);
    }
    came
}

// ---- fixA: a grid's parts in other levels (quantum bridges across levels, `xlink`)

/// The linked levels' parts of a grid, by (level, a node there): each part's power root, once.
pub(crate) fn remote_roots(links: &[(&'static str, Pos)]) -> Vec<(&'static str, Pos)> {
    let mut out: Vec<(&'static str, Pos)> = Vec::new();
    for (d, p) in links {
        if let Some(root) = with_net(d, |n| n.grid_of.get(p).and_then(|g| n.grids.get(*g)).and_then(GridInfo::power_root))
            && !out.contains(&(*d, root))
        {
            out.push((*d, root));
        }
    }
    out
}

/// The linked parts' stored AE, capacity, draw a tick, and whether a creative energy cell is on one.
pub(crate) fn remote_power(roots: &[(&'static str, Pos)]) -> (f64, f64, f64, bool) {
    let mut out = (0.0, 0.0, 0.0, false);
    for (d, root) in roots {
        with_net(d, |n| {
            out.0 += n.energy.get(root).copied().unwrap_or(0.0);
            if let Some(g) = n.grids.iter().find(|g| g.power_root() == Some(*root)) {
                let (cap, creative) = group_capacity_c(&n.grids, g, &n.devices, &n.caps);
                out.1 += cap;
                out.3 |= creative;
            }
            if let Some((_, draw, creative)) = n.power_pools.iter().find(|p| p.0 == *root) {
                out.2 += draw;
                out.3 |= *creative;
            }
        });
    }
    out
}

/// fixC: whether a power group has a tick's draw (`draw`) stored, its parts in other levels (`remote_power`: their
/// stored AE, capacity, draw a tick, creative) counted with its own (`had`): one grid's energy over all its levels.
/// None stored is off, even drawing none; a creative energy cell on any part powers all.
pub(crate) fn has_power_with(had: f64, draw: f64, remote: (f64, f64, f64, bool)) -> bool {
    remote.3 || (had + remote.0 > 0.0 && had + remote.0 >= draw + remote.2)
}

/// fixC (from fixA's rebuild): `cost` paid out of a group's own buffer (`had`) first; what it can't pay comes out of
/// its parts in other levels (a creative one there pays it all). What the group's own buffer has left.
pub(crate) fn pay_draw(had: f64, cost: f64, creative: bool, remote: &[(&'static str, Pos)], remote_creative: bool) -> f64 {
    let left = had - cost;
    if left < 0.0 && !creative && !remote.is_empty() {
        if !remote_creative {
            take_remote(remote, -left);
        }
        return 0.0;
    }
    left
}

/// Up to `ae` out of the linked parts' buffers: how much came.
fn take_remote(roots: &[(&'static str, Pos)], ae: f64) -> f64 {
    let mut got = 0.0;
    for (d, root) in roots {
        if got >= ae {
            break;
        }
        got += with_net(d, |n| {
            let e = n.energy.entry(*root).or_insert(0.0);
            let came = (ae - got).min(*e).max(0.0);
            *e -= came;
            n.energy_flow.entry(*root).or_default()[1] += came;
            came
        });
    }
    got
}

/// Up to `ae` into the linked parts' buffers, as far as they have room: how much went.
fn give_remote(roots: &[(&'static str, Pos)], ae: f64) -> f64 {
    let mut went = 0.0;
    for (d, root) in roots {
        if went >= ae {
            break;
        }
        went += with_net(d, |n| {
            let Some(g) = n.grids.iter().find(|g| g.power_root() == Some(*root)) else { return 0.0 };
            let cap = group_capacity_c(&n.grids, g, &n.devices, &n.caps).0;
            let e = n.energy.entry(*root).or_insert(0.0);
            let put = (ae - went).min((cap - *e).max(0.0));
            *e += put;
            n.energy_flow.entry(*root).or_default()[0] += put;
            put
        });
    }
    went
}

/// The grid at `pos` and its parts in other levels (quantum bridges), by (level, a node there); itself first.
pub(crate) fn grid_parts(dim: &'static str, pos: Pos) -> Vec<(&'static str, Pos)> {
    let links = with_net(dim, |n| n.grid_of.get(&pos).and_then(|g| n.grids.get(*g)).map(|g| g.xlinks.clone()));
    let Some(links) = links else { return Vec::new() };
    let mut out = vec![(dim, pos)];
    for (d, p) in links {
        if with_net(d, |n| n.grid_of.contains_key(&p)) && !out.iter().any(|o| o.0 == d) {
            out.push((d, p));
        }
    }
    out
}

/// Every device on the grid at `pos` in every level it reaches, with its level (`grid_devices` over `grid_parts`).
pub(crate) fn grid_devices_all(dim: &'static str, pos: Pos, online: bool) -> Option<Vec<(&'static str, Pos, String)>> {
    let mut out: Vec<(&'static str, Pos, String)> = grid_devices(dim, pos, online)?.into_iter().map(|(q, b)| (dim, q, b)).collect();
    for (d, p) in grid_parts(dim, pos).into_iter().skip(1) {
        if let Some(list) = grid_devices(d, p, online) {
            out.extend(list.into_iter().map(|(q, b)| (d, q, b)));
        }
    }
    Some(out)
}

/// One name for the grid at `pos` whichever level it is asked from: its lowest (level, root) over its parts.
pub(crate) fn grid_key(dim: &'static str, pos: Pos) -> Option<(&'static str, Pos)> {
    grid_parts(dim, pos)
        .into_iter()
        .filter_map(|(d, p)| with_net(d, |n| n.grid_of.get(&p).and_then(|g| n.grids.get(*g)).and_then(GridInfo::root)).map(|r| (d, r)))
        .min()
}

// ---- Device ticks

/// A device's block entity ticked: it reports in, its stored power is read once and written when it changes, and
/// FE that came into its buffer goes into the grid.
pub(crate) fn device_tick(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields) {
    let dim = host.dimension();
    let cap = store_capacity(block);
    let (grid, newly) = with_net(dim, |n| {
        let newly = n.devices.insert(pos, (block.to_owned(), n.tick)).is_none_or(|(b, _)| b != block);
        if newly {
            n.caps.borrow_mut().clear();
            n.links_cache.borrow_mut().clear();
        }
        if cap > 0.0 {
            if !n.node_power.contains_key(&pos) && !n.power_read.contains_key(&pos) {
                n.power_read.insert(pos, internal_power(&fields.nbt));
            }
            if let Some(share) = n.power_writes.remove(&pos) {
                set_internal_power(&mut fields.nbt, share);
            }
        }
        (n.grid_of.get(&pos).copied(), newly)
    });
    if newly {
        mark_dirty(dim);
    }
    if takes_fe(block) {
        fe_into_grid(dim, pos, grid, fields);
    }
}

pub(crate) fn internal_power(nbt: &Compound) -> f64 {
    match nbt.get(&java("internalCurrentPower")) {
        Some(Tag::Double(v)) => f64::from_bits(*v),
        Some(Tag::Float(v)) => f64::from(f32::from_bits(*v)),
        _ => 0.0,
    }
}

pub(crate) fn set_internal_power(nbt: &mut Compound, power: f64) {
    nbt.insert(java("internalCurrentPower"), Tag::Double(power.to_bits()));
}

/// 1 FE (Tech Reborn's E on Fabric) is this many AE (AEConfig `PowerRatios.TechReborn`).
pub(crate) fn ae_per_fe() -> f64 {
    config().power_ratio_tech_reborn
}

/// `funnelPowerIntoStorage`: the FE buffer into the network, as far as it has room.
fn fe_into_grid(dim: &'static str, pos: Pos, grid: Option<usize>, fields: &mut Fields) {
    let held = match fields.nbt.get(&java("energy")) {
        Some(Tag::Int(n)) if *n > 0 => *n,
        _ => return,
    };
    if grid.is_none() {
        return;
    }
    let room_fe = grid_power(dim, pos).map_or(0.0, |(e, cap)| ((cap - e).max(0.0) / ae_per_fe()).floor());
    let fe = f64::from(held).min(room_fe);
    if fe <= 0.0 {
        return;
    }
    let went = inject_power(dim, pos, fe * ae_per_fe());
    let moved = (went / ae_per_fe()).floor() as i32;
    if moved > 0 {
        fields.nbt.insert(java("energy"), Tag::Int(held - moved));
    }
}

// ---- The level's tick

/// The end of a level's tick: blocks wanted by device ticks, then, each second or when something joined or left, the
/// grids worked out again and power paid.
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    crate::xlink::level_ticked(dim); // fixA
    let mut net = {
        let mut g = NETS.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashMap::new).remove(dim).unwrap_or_default()
    };
    net.tick += 1;
    let tick = net.tick;
    with_ext(dim, |e| e.tick = tick);
    if DIRTY.lock().unwrap_or_else(|e| e.into_inner()).as_mut().is_some_and(|d| d.remove(dim)) {
        net.dirty = true;
    }
    for (pos, key, value) in std::mem::take(&mut net.prop_sets) {
        if level.block_property(host, pos, key).map(str::to_owned).is_some_and(|v| v != value) {
            crate::util::set_prop(host, pos, key, &value, 3);
        }
    }
    if tick % 20 == 0 || net.dirty || power_due(&mut net, tick) {
        // A pass with nothing marked dirty (the second's power pass, a power change) works on the last walk's grids.
        let full = net.dirty;
        net.dirty = false;
        let powered_before = net.powered.clone();
        let formed = FormedScope::begin();
        // Put back first: the walk's block writes can run hooks that read this level's state.
        let changes = rebuild(host, level, &mut net, tick, full);
        // Sleeping devices and cached cable looks only follow a pass that changed something (a walk, a grid's power
        // going or coming): a pass that changed nothing waking every device at once made a tick of them all.
        if full || net.powered != powered_before {
            GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            crate::ticks::wake_all();
        }
        NETS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(dim, net);
        apply_looks(host, level, dim, changes);
        drop(formed);
        write_store_shares(host, level, dim);
        return;
    }
    NETS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(dim, net);
}

/// Whether a grid's power ran out or came back since the last pass (EnergyService judges it every tick).
fn power_due(net: &mut LevelNet, tick: u64) -> bool {
    let spent = tick.saturating_sub(net.power_look) as f64;
    let mut due = false;
    for (root, draw, creative) in net.power_pools.clone() {
        if creative {
            continue;
        }
        let local = net.energy.get(&root).copied().unwrap_or(0.0) - draw * spent;
        // fixC: a grid over several levels has its linked parts' energy too. Its own buffer may stay empty while they
        // pay its draw; judged on that alone it lost power every tick, and its 32-tick boot never ended.
        let remote = net.power_remote.get(&root).map(|r| remote_power(r)).unwrap_or_default();
        if remote.3 {
            if net.power_lost.get(&root).is_some_and(|lost| tick.saturating_sub(*lost) >= 32) {
                due = true;
            }
            continue;
        }
        let left = local + remote.0 - remote.2 * spent;
        let powered = left > 0.0 && left >= draw + remote.2;
        match (powered, net.power_lost.get(&root).copied()) {
            (false, None) => due = true,
            (false, Some(_)) => {
                net.power_lost.insert(root, tick);
            }
            (true, Some(lost)) => due |= tick.saturating_sub(lost) >= 32,
            (true, None) => {}
        }
    }
    due
}

/// The block at `pos` as the network sees it: a hosted part is its part, a cable's cell is its cable.
pub(crate) fn block_id(host: &dyn Host, level: LevelRef, pos: Pos) -> String {
    if is_hosted(pos) {
        return crate::bus::part_at(host, level, pos).unwrap_or_default();
    }
    let id = level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default();
    if crate::bus::is_cell_block(&id) {
        return crate::bus::cable_at(host, level, pos).unwrap_or(id);
    }
    id
}

fn part_back(host: &dyn Host, level: LevelRef, p: Pos) -> Pos {
    let f = facing_dir(level.block_property(host, p, "facing").map(str::to_owned).as_deref());
    [-f[0], -f[1], -f[2]]
}

/// Sides a block never joins on (the drive's front, the access point's all but its back...).
fn side_closed(host: &dyn Host, level: LevelRef, p: Pos, block: &str, d: Pos) -> bool {
    // [blocks] A quantum bridge's sides by its formed role (`qnb::side_closed`).
    if crate::qnb::is_qnb(block) {
        let role = level.block_property(host, p, "qnb").map(str::to_owned);
        return crate::qnb::side_closed(role.as_deref(), &block_id(host, level, add(p, d)));
    }
    // An assembler matrix block has no grid sides until it is part of a formed matrix, then all six.
    if crate::api::hosts::matrix_role(block).is_some() {
        return matrix_at(host, level, p).is_none();
    }
    let name = ae2_name(block).unwrap_or("");
    if matches!(name, "condenser" | "cell_workbench") {
        return true;
    }
    if !matches!(name, "drive" | "charger" | "inscriber" | "growth_accelerator" | "wireless_access_point") {
        return false;
    }
    let Some(facing) = level.block_property(host, p, "facing").map(str::to_owned) else { return false };
    let front = facing_dir(Some(facing.as_str()));
    let back = [-front[0], -front[1], -front[2]];
    match name {
        "growth_accelerator" => d != front && d != back,
        "wireless_access_point" => d != back,
        _ => d == front,
    }
}

/// Whether neighbours `a` at `p` and `b` at `q` join.
pub(crate) fn links(host: &dyn Host, level: LevelRef, p: Pos, a: &str, q: Pos, b: &str) -> bool {
    // A hosted part joins its own cell's cable on its back, whatever the colour (CableBusContainer); a cell's side
    // with a part or a facade on it joins nothing beside.
    if is_hosted(p) || is_hosted(q) {
        return real(p) == real(q);
    }
    // An external node joins on its open sides, an AE2 block on a side that takes a cable (a cell's side with no part
    // or facade, an open side, a part's back), whatever the colour: GridHelper.createConnection from the conduit.
    if a == EXT || b == EXT {
        let dim = host.dimension();
        let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let back = [-d[0], -d[1], -d[2]];
        let takes = |x: Pos, y: Pos, block: &str, dir: Pos| !crate::bus::blocked(host, level, x, y) && open_toward(host, level, x, block, dir);
        let ea = if a == EXT { reported(dim, p) } else { None };
        let eb = if b == EXT { reported(dim, q) } else { None };
        if (a == EXT && ea.is_none()) || (b == EXT && eb.is_none()) {
            return false;
        }
        return reported_link(ea, eb, d, || takes(p, q, a, d), || takes(q, p, b, back));
    }
    if crate::bus::blocked(host, level, p, q) || crate::bus::blocked(host, level, q, p) {
        return false;
    }
    if !joins(a, b) {
        return false;
    }
    let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let back = [-d[0], -d[1], -d[2]];
    if side_closed(host, level, p, a, d) || side_closed(host, level, q, b, back) {
        return false;
    }
    if (is_part(a) && cable(b).is_none()) || (is_part(b) && cable(a).is_none()) {
        return false;
    }
    (!back_only(a) || part_back(host, level, p) == d) && (!back_only(b) || part_back(host, level, q) == back)
}

/// [blocks] Whether network block `b` at `q` joins on its side toward `q + d` (its open sides, a part's back).
pub(crate) fn open_toward(host: &dyn Host, level: LevelRef, q: Pos, b: &str, d: Pos) -> bool {
    !side_closed(host, level, q, b, d) && (!back_only(b) || part_back(host, level, q) == d)
}

/// The crafting blocks forming a cuboid with a storage: each formed block and the sides its cluster goes on.
pub(crate) fn crafting_clusters(blocks: &HashMap<Pos, String>) -> (HashMap<Pos, [bool; 6]>, Vec<Vec<Pos>>) {
    let mut seen = HashSet::new();
    let mut out = HashMap::new();
    let mut clusters = Vec::new();
    for (start, name) in blocks {
        if !is_crafting(name) || !seen.insert(*start) {
            continue;
        }
        let family = crate::api::hosts::cluster_family(name);
        let mut cluster = vec![*start];
        let mut i = 0;
        while i < cluster.len() {
            for d in SIDES {
                let q = add(cluster[i], d);
                if blocks.get(&q).is_some_and(|b| is_crafting(b) && crate::api::hosts::cluster_family(b) == family) && seen.insert(q) {
                    cluster.push(q);
                }
            }
            i += 1;
        }
        let ids: Vec<(Pos, &str)> = cluster.iter().map(|p| (*p, blocks[p].as_str())).collect();
        match crate::api::hosts::cluster_valid(&ids) {
            Some(ok) => {
                if !ok {
                    continue;
                }
            }
            None => {
                let (lo, hi) = cluster.iter().fold(([i32::MAX; 3], [i32::MIN; 3]), |(lo, hi), p| {
                    (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k])))
                });
                let volume: i64 = (0..3).map(|k| (hi[k] - lo[k] + 1) as i64).product();
                let storage = cluster.iter().any(|p| {
                    blocks[p].ends_with("_crafting_storage")
                        || matches!(crate::api::hosts::cpu_role(&blocks[p]), Some(crate::api::hosts::CpuRole::Storage { .. }))
                });
                if volume != cluster.len() as i64 || !storage {
                    continue;
                }
            }
        }
        let members: HashSet<Pos> = cluster.iter().copied().collect();
        for p in &cluster {
            out.insert(*p, SIDES.map(|d| members.contains(&add(*p, d))));
        }
        clusters.push(cluster);
    }
    (out, clusters)
}

/// A CPU's blocks (of one cluster family), and a spatial structure's pylons: one channel between each such group.
fn channel_multiblocks(blocks: &HashMap<Pos, String>) -> Vec<Vec<Pos>> {
    let kind = |name: &str| {
        let pylon = ae2_name(name) == Some("spatial_pylon");
        (pylon || is_crafting(name)).then(|| (pylon, crate::api::hosts::cluster_family(name)))
    };
    let mut seen: HashSet<Pos> = HashSet::new();
    let mut groups = Vec::new();
    for (start, name) in blocks {
        let Some(wanted) = kind(name) else { continue };
        if !seen.insert(*start) {
            continue;
        }
        let mut members = vec![*start];
        let mut i = 0;
        while i < members.len() {
            for d in SIDES {
                let q = add(members[i], d);
                if blocks.get(&q).is_some_and(|n| kind(n) == Some(wanted)) && seen.insert(q) {
                    members.push(q);
                }
            }
            i += 1;
        }
        groups.push(members);
    }
    groups
}

// ---- Assembler matrices (ExtendedAE's `CalculatorAssemblerMatrix`, through `api::hosts::MatrixRule`)

/// What a flood fill found: every matrix block it visited and, when they form a working matrix, the matrix.
struct Formation {
    visited: Vec<Pos>,
    matrix: Option<Matrix>,
}

/// The matrix `start` is in: the face-connected blocks that share its rule (the fill gives up once the box passes
/// the rule's `max_edge`), judged by the rule's `valid`. `block_at` is the world's block id at a position.
fn form_matrix(start: Pos, block_at: &mut dyn FnMut(Pos) -> String, role_of: &dyn Fn(&str) -> Option<MatrixRole>, rule_of: &dyn Fn(&str) -> Option<&'static dyn MatrixRule>) -> Formation {
    let first = block_at(start);
    let Some(rule) = rule_of(&first).filter(|_| role_of(&first).is_some()) else { return Formation { visited: vec![start], matrix: None } };
    let max_edge = rule.max_edge();
    let mut members: Vec<(Pos, String)> = vec![(start, first)];
    let mut seen: HashSet<Pos> = HashSet::from([start]);
    let (mut lo, mut hi) = (start, start);
    let mut i = 0;
    while i < members.len() {
        let p = members[i].0;
        i += 1;
        for d in SIDES {
            let q = add(p, d);
            if !seen.insert(q) {
                continue;
            }
            let id = block_at(q);
            if role_of(&id).is_none() || !rule_of(&id).is_some_and(|r| std::ptr::addr_eq(r, rule)) {
                continue;
            }
            lo = std::array::from_fn(|k| lo[k].min(q[k]));
            hi = std::array::from_fn(|k| hi[k].max(q[k]));
            members.push((q, id));
            if (0..3).any(|k| hi[k] - lo[k] + 1 > max_edge) {
                return Formation { visited: members.into_iter().map(|m| m.0).collect(), matrix: None };
            }
        }
    }
    members.sort();
    let visited: Vec<Pos> = members.iter().map(|m| m.0).collect();
    let ids: Vec<(Pos, &str)> = members.iter().map(|(p, id)| (*p, id.as_str())).collect();
    if !rule.valid(&ids) {
        return Formation { visited, matrix: None };
    }
    let (mut patterns, mut crafters, mut speed_cores) = (Vec::new(), Vec::new(), 0);
    for (p, id) in &members {
        match role_of(id) {
            Some(MatrixRole::Pattern { slots }) => patterns.push((*p, slots)),
            Some(MatrixRole::Crafter { threads }) => crafters.push((*p, threads)),
            Some(MatrixRole::Speed) => speed_cores += 1,
            _ => {}
        }
    }
    let matrix = Matrix { min: lo, max: hi, members: visited.clone(), patterns, crafters, speed_cores, rule };
    Formation { visited, matrix: Some(matrix) }
}

type FormedMemo = HashMap<(&'static str, Pos), Option<Arc<Matrix>>>;

thread_local! {
    /// The matrices worked out in this level pass (one fill per component); None outside a pass, where every ask fills.
    static FORMED: std::cell::RefCell<Option<FormedMemo>> = const { std::cell::RefCell::new(None) };
}

/// Keeps the formed matrices of one level pass (`level_tick`: the walk and the looks) for its length.
struct FormedScope;

impl FormedScope {
    fn begin() -> Self {
        FORMED.with(|m| *m.borrow_mut() = Some(HashMap::new()));
        FormedScope
    }
}

impl Drop for FormedScope {
    fn drop(&mut self) {
        FORMED.with(|m| *m.borrow_mut() = None);
    }
}

/// The formed matrix the matrix block at `p` is part of; None when not formed (or not a matrix block).
fn matrix_at(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Arc<Matrix>> {
    let dim = host.dimension();
    if let Some(hit) = FORMED.with(|m| m.borrow().as_ref().and_then(|m| m.get(&(dim, p)).cloned())) {
        return hit;
    }
    let found = form_matrix(
        p,
        &mut |q| block_id(host, level, q),
        &|b| crate::api::hosts::matrix_role(b).map(|(r, _)| r),
        &crate::api::hosts::matrix_rule,
    );
    let matrix = found.matrix.map(Arc::new);
    FORMED.with(|m| {
        if let Some(m) = m.borrow_mut().as_mut() {
            m.extend(found.visited.into_iter().map(|q| ((dim, q), matrix.clone())));
        }
    });
    matrix
}

/// Every member of each formed matrix among the walked `blocks`, with its matrix.
fn formed_matrices(host: &dyn Host, level: LevelRef, blocks: &HashMap<Pos, String>) -> HashMap<Pos, Arc<Matrix>> {
    let mut out: HashMap<Pos, Arc<Matrix>> = HashMap::new();
    for (p, name) in blocks {
        if out.contains_key(p) || crate::api::hosts::matrix_role(name).is_none() {
            continue;
        }
        if let Some(m) = matrix_at(host, level, *p) {
            out.extend(m.members.iter().map(|q| (*q, m.clone())));
        }
    }
    out
}

/// A formed matrix is one multiblock: its walked nodes share one channel (GridFlags.MULTIBLOCK).
fn set_matrix_channels(graph: &mut Network, matrices: &HashMap<Pos, Arc<Matrix>>) {
    for (_, m) in matrices.iter().filter(|(p, m)| **p == m.members[0]) {
        let nodes: Vec<Pos> = m.members.iter().copied().filter(|p| graph.position(pack(*p)).is_some()).collect();
        let Some(group) = nodes.iter().copied().map(pack).min() else { continue };
        for p in nodes {
            graph.set_multiblock(pack(p), group);
        }
    }
}

/// What the looks pass sets after a rebuild.
pub(crate) struct Looks {
    blocks: HashMap<Pos, String>,
    lit: Vec<(Pos, bool, bool)>,
    /// Each matrix block's `formed` and `powered` (its grid online).
    matrix: Vec<(Pos, bool, bool)>,
}

/// The grids worked out again from every device seen in the last two seconds, and a second's power paid.
fn rebuild(host: &mut dyn ServerHost, level: LevelRef, net: &mut LevelNet, tick: u64, full: bool) -> Looks {
    net.devices.retain(|_, (_, seen)| tick.saturating_sub(*seen) <= 40);
    net.caps.borrow_mut().clear();
    net.links_cache.borrow_mut().clear();
    let dim = host.dimension();
    let rb_span = crate::perf::sub("rb.walk");
    // Reported external nodes start walks too (a conduit between devices with no AE2 cable).
    let starts: Vec<Pos> = net.devices.keys().copied().chain(expire_external(dim, tick)).collect();
    // GridNode / PathingService: the walk runs on a grid change (a block, a part, a device seen or gone, a link: each
    // marks the level dirty), not every second. A pass with nothing changed takes the last walk's grids and works
    // out again only what changes on its own (each grid's idle draw: cells, access points, anchors). A small level
    // (under 256 blocks) is walked every pass as before, a big one every minute too, for any change that marks nothing.
    let start_set: HashSet<Pos> = starts.iter().copied().collect();
    let stale = net.topo.as_ref().is_none_or(|t| t.blocks.len() < 256 || tick.saturating_sub(t.walked) >= 1200);
    let links_expired = expire_links(dim, tick);
    let cached = if full || stale || links_expired { None } else { net.topo.take().filter(|t| t.starts == start_set) };
    let (blocks, mut grids, grid_of, matrices) = if let Some(t) = cached {
        let _cached_span = crate::perf::sub("rb.cached");
        let mut grids = t.grids.clone();
        for (g, base) in grids.iter_mut().zip(&t.base_idle) {
            g.idle = base + dynamic_idle(&*host, level, dim, &g.nodes, &t.blocks);
        }
        let out = (t.blocks.clone(), grids, t.grid_of.clone(), t.matrices.clone());
        net.topo = Some(t);
        out
    } else {
    let mut base_idle: Vec<f64> = Vec::new();
    let mut blocks: HashMap<Pos, String> = HashMap::new();
    let mut graph = Network::new();
    let mut me_fronts: Vec<(Pos, Pos)> = Vec::new();
    // [blocks] Toggle buses (on) and quartz fibers: each one's node, what its outer node meets, and whether a fiber.
    let mut outer_links: Vec<(Pos, Pos, bool)> = Vec::new();
    for start in starts {
        if blocks.contains_key(&start) {
            continue;
        }
        let name = node_block(host, level, start);
        if !is_device(&name) && name != EXT {
            continue;
        }
        let mut queue = VecDeque::from([(start, name)]);
        while let Some((p, name)) = queue.pop_front() {
            if blocks.contains_key(&p) {
                continue;
            }
            let kind = if name == EXT { reported(dim, p).map_or(NodeKind::CABLE, |e| reported_kind(&e)) } else { node_kind(&name) };
            graph.add_node(pack(p), kind, p);
            blocks.insert(p, name.clone());
            // An ME tunnel's front is a network of its own (MEP2PTunnelPart's outer node): walked too.
            if name == "ae2:me_p2p_tunnel" {
                let f = facing_dir(crate::bus::prop(host, level, p, "facing").as_deref());
                let q = add(p, f);
                let other = match blocks.get(&q) {
                    Some(n) => n.clone(),
                    None => node_block(host, level, q),
                };
                if is_network_block(&other) && (!back_only(&other) || part_back(host, level, q) == [-f[0], -f[1], -f[2]]) && !side_closed(host, level, q, &other, [-f[0], -f[1], -f[2]]) && ext_faces(dim, q, p) {
                    me_fronts.push((p, q));
                    if !blocks.contains_key(&q) {
                        queue.push_back((q, other));
                    }
                }
            }
            if is_hosted(p) && crate::links::has_outer(&name) {
                let h: &dyn Host = &*host;
                let t = crate::links::outer_target(h, level, p, &mut |q| blocks.get(&q).cloned().unwrap_or_else(|| node_block(h, level, q)));
                let fiber = crate::links::is_fiber(&name);
                if let Some(t) = t.filter(|t| (fiber || crate::links::toggle_enabled(dim, p)) && ext_faces(dim, *t, p)) {
                    outer_links.push((p, t, fiber));
                    if !blocks.contains_key(&t) {
                        let other = node_block(h, level, t);
                        if is_network_block(&other) {
                            queue.push_back((t, other));
                        }
                    }
                }
            }
            for q in crate::bus::edges(host, level, p) {
                let other = match blocks.get(&q) {
                    Some(n) => n.clone(),
                    None => node_block(host, level, q),
                };
                if is_network_block(&other) && links(host, level, p, &name, q, &other) {
                    if blocks.contains_key(&q) {
                        graph.connect(pack(p), pack(q));
                    } else {
                        queue.push_back((q, other));
                    }
                }
            }
        }
    }
    drop(rb_span);
    let rb_span = crate::perf::sub("rb.edges");
    let positions: Vec<Pos> = blocks.keys().copied().collect();
    for p in &positions {
        for q in crate::bus::edges(host, level, *p) {
            if let Some(other) = blocks.get(&q)
                && links(host, level, *p, &blocks[p], q, other)
            {
                graph.connect(pack(*p), pack(q));
            }
        }
    }
    // ME tunnels: each one's outer node joins what is in front of it, and an input's with its outputs' (by frequency).
    for (p, q) in &me_fronts {
        if blocks.contains_key(q) {
            let outer = graph.tunnel_outer(pack(*p));
            graph.connect(outer, pack(*q));
        }
    }
    {
        net.p2p.retain(|_, i| tick.saturating_sub(i.seen) <= 40);
        let me: Vec<(Pos, P2pInfo)> = net.p2p.iter().filter(|(p, i)| i.kind == "ae2:me_p2p_tunnel" && i.freq != 0 && blocks.get(*p).is_some_and(|b| b == &i.kind)).map(|(p, i)| (*p, i.clone())).collect();
        for (i, a) in me.iter().filter(|(_, a)| !a.output) {
            for (o, _) in me.iter().filter(|(_, b)| b.output && b.freq == a.freq) {
                graph.connect_tunnel(pack(*i), pack(*o));
            }
        }
    }
    // [blocks] Quantum bridges: formed chambers whose singularities share a frequency join (`qnb::links`).
    // fixA: a chamber left without a pair here may pair with one in another level (`xlink`).
    let qnb_ends = crate::qnb::formed_ends(&*host, level, &blocks);
    let qnb_pairs = crate::qnb::pairs(qnb_ends.clone());
    for (a, b) in &qnb_pairs {
        graph.connect(pack(*a), pack(*b));
    }
    let qnb_unpaired: Vec<Pos> = qnb_ends.iter().map(|e| e.0).filter(|p| !qnb_pairs.iter().any(|(a, b)| a == p || b == p)).collect();
    let reported_links: Vec<(Pos, Pos)> = with_ext(dim, |e| e.links.keys().copied().collect());
    net.linked = connect_links(&mut graph, &blocks, reported_links);
    // [blocks] A toggle bus that is on joins its cable and what is in front of it as one grid.
    for (p, t, fiber) in &outer_links {
        if !fiber && blocks.contains_key(t) {
            graph.connect(pack(*p), pack(*t));
        }
    }
    drop(rb_span);
    let rb_span = crate::perf::sub("rb.cpus");
    let by_id: HashMap<u64, Pos> = positions.iter().map(|p| (pack(*p), *p)).collect();
    let matrices = formed_matrices(&*host, level, &blocks);
    set_matrix_channels(&mut graph, &matrices);
    for members in channel_multiblocks(&blocks) {
        let group = members.iter().copied().map(pack).min().unwrap_or(0);
        for p in members {
            graph.set_multiblock(pack(p), group);
        }
    }
    drop(rb_span);
    let rb_span = crate::perf::sub("rb.grids");
    let mut grids = Vec::new();
    let mut grid_of = HashMap::new();
    // fixA: with a bridge to another level, the grids are worked out on the joint graph (`xlink::join`).
    let (joint, relink, graph_changed) = crate::xlink::with_links(|l| {
        let relink = l.report(dim, &qnb_ends);
        // Only a level with formed chambers keeps its graph for the others.
        let changed = if qnb_ends.is_empty() { l.snaps.remove(dim).is_some() } else { l.keep(dim, &graph) };
        (crate::xlink::join(l, dim, &graph, &qnb_unpaired), relink, changed)
    });
    for d in relink {
        mark_dirty(d);
    }
    let (raw_grids, mut x_remote, x_wanted): (Vec<crate::grid::Grid>, Vec<Vec<(&'static str, Pos)>>, Vec<usize>) = match joint {
        Some(j) => (j.grids, j.remote, j.wanted),
        None => {
            let gs = graph.grids();
            let wanted = gs.iter().map(|g| graph.channels_wanted(&g.nodes)).collect();
            let n = gs.len();
            (gs, vec![Vec::new(); n], wanted)
        }
    };
    if graph_changed {
        for d in x_remote.iter().flatten().map(|r| r.0).collect::<HashSet<_>>() {
            mark_dirty(d);
        }
    }
    for (gi, g) in raw_grids.into_iter().enumerate() {
        let nodes: HashSet<Pos> = g.nodes.iter().map(|n| by_id[n]).collect();
        let active: HashSet<Pos> = g.nodes.iter().filter(|n| g.is_active(**n, graph.kinds())).map(|n| by_id[n]).collect();
        // The nodes' draw, and each drive's and chest's cells' (StorageCell.getIdleDrain).
        let base: f64 = g.nodes.iter().map(|n| graph.kinds()[n].idle_power).sum::<f64>();
        base_idle.push(base);
        let idle = base + dynamic_idle(&*host, level, dim, &nodes, &blocks);
        let info = GridInfo {
            online: g.controller_state != ControllerState::ControllerConflict,
            conflict: g.controller_state == ControllerState::ControllerConflict,
            too_many: g.controller_state == ControllerState::NoController
                && !g.nested_p2p
                && x_wanted[gi] > crate::grid::ad_hoc_channels(),
            nested_p2p: g.nested_p2p,
            // PathingService.setChannelPowerUsage: channelsByBlocks / 128 (twice the nodes' with a controller).
            channel_drain: f64::from(g.used_channels.values().sum::<u32>())
                * if g.controller_state == ControllerState::ControllerOnline { 2.0 } else { 1.0 }
                / 128.0,
            cable_channels: g.used_channels.iter().filter_map(|(n, c)| Some((*by_id.get(n)?, *c))).collect(),
            side_channels: side_channels(&g.edge_channels, &by_id),
            nodes,
            active,
            idle,
            channels: g.channels_in_use,
            power_group: None,
            xlinks: std::mem::take(&mut x_remote[gi]),
        };
        for p in &info.nodes {
            grid_of.insert(*p, grids.len());
        }
        grids.push(info);
    }
    // [blocks] Quartz fibers: the grids on either side of each share one power group (`links::power_groups`).
    {
        let pairs: Vec<(usize, usize)> = outer_links.iter().filter(|l| l.2).filter_map(|(p, t, _)| Some((*grid_of.get(p)?, *grid_of.get(t)?))).collect();
        let roots: Vec<Option<Pos>> = grids.iter().map(GridInfo::root).collect();
        for (g, root) in grids.iter_mut().zip(crate::links::power_groups(&roots, &pairs)) {
            g.power_group = root.filter(|r| Some(*r) != g.root());
        }
    }
    net.topo = Some(Topo { starts: start_set, blocks: blocks.clone(), grids: grids.clone(), grid_of: grid_of.clone(), base_idle, walked: tick, matrices: matrices.clone() });
    drop(rb_span);
    (blocks, grids, grid_of, matrices)
    };
    let rb_span = crate::perf::sub("rb.power");
    // The energy cells (no tick): seen here; one the networks don't hold yet is read from its block entity.
    for (p, name) in &blocks {
        if !untickable_store(name) {
            continue;
        }
        // Seen by the pass, as a ticking device is by its tick (the networks keep devices seen in the last 2 s).
        net.devices.insert(*p, (name.clone(), tick));
        if !net.node_power.contains_key(p) && !net.power_read.contains_key(p) {
            let power = host.block_entity(level, *p).and_then(|be| be.data(&*host)).map_or(0.0, |d| internal_power(&d));
            net.power_read.insert(*p, power);
        }
    }
    // Each old grid's (power group's) power back into its stores (a split or a lost cable loses none of it).
    let mut node_power: HashMap<Pos, f64> = std::mem::take(&mut net.power_read);
    let mut seen_groups: HashSet<Pos> = HashSet::new();
    for g in &net.grids {
        let Some(root) = g.power_root() else { continue };
        if !seen_groups.insert(root) {
            continue;
        }
        let members = group(&net.grids, g);
        let stores: Vec<(Pos, f64)> = members.iter().flat_map(|m| m.nodes.iter()).filter_map(|p| net.store_caps.get(p).map(|c| (*p, *c))).collect();
        let creative = members.iter().any(|m| m.nodes.iter().any(|p| net.devices.get(p).is_some_and(|(id, _)| id == "ae2:creative_energy_cell")));
        if creative {
            node_power.extend(stores.iter().map(|(p, _)| (*p, net.node_power.get(p).copied().unwrap_or(0.0))));
            continue;
        }
        let e = net.energy.get(&root).copied().unwrap_or(0.0);
        let total: f64 = stores.iter().map(|(_, c)| *c).sum();
        let count: usize = members.iter().map(|m| m.nodes.len()).sum();
        if total > 0.0 {
            node_power.extend(stores.iter().map(|(p, c)| (*p, e * c / total)));
        } else if count > 0 {
            let each = e / count as f64;
            node_power.extend(members.iter().flat_map(|m| m.nodes.iter()).map(|p| (*p, each)));
        }
    }
    node_power.retain(|p, _| blocks.contains_key(p));
    net.node_power = node_power;
    net.store_caps = blocks.iter().filter_map(|(p, name)| Some((*p, store_capacity(name))).filter(|(_, c)| *c > 0.0)).collect();
    // A second's idle and channel draw paid from each power group's buffer (a grid alone is a group of one).
    let cfg = config();
    let paid = tick.saturating_sub(net.power_look).clamp(1, 20) as f64 / 20.0;
    net.power_look = tick;
    let mut energy = HashMap::new();
    let mut pools = Vec::new();
    let mut group_powered: HashMap<Pos, bool> = HashMap::new();
    let mut power_remote: HashMap<Pos, Vec<(&'static str, Pos)>> = HashMap::new(); // fixC
    for i in 0..grids.len() {
        let Some(root) = grids[i].power_root() else { continue };
        if group_powered.contains_key(&root) {
            continue;
        }
        let members = group(&grids, &grids[i]);
        let creative = members.iter().any(|m| m.nodes.iter().any(|p| blocks.get(p).is_some_and(|id| id == "ae2:creative_energy_cell")));
        let had: f64 = members.iter().flat_map(|m| m.nodes.iter()).filter_map(|p| net.node_power.get(p)).sum();
        let cap: f64 = members.iter().map(|m| grid_capacity(m, &net.devices)).sum();
        let need = members.iter().map(|m| m.idle).sum::<f64>() * 20.0 * cfg.power_usage_multiplier;
        let channels = members.iter().map(|m| m.channel_drain).sum::<f64>() * 20.0 * cfg.power_usage_multiplier;
        // fixA: a grid over several levels (quantum bridges): the other levels' parts' energy and draw count too.
        let remote = remote_roots(&members.iter().flat_map(|m| m.xlinks.iter().copied()).collect::<Vec<_>>());
        let r = remote_power(&remote);
        let r_creative = r.3;
        // A grid is powered while it has stored energy for a tick's draw: none stored is off, even drawing none.
        let has_power = creative || has_power_with(had, need / 20.0, r); // fixC
        let powered = if has_power {
            if net.power_lost.get(&root).is_some_and(|t| tick.saturating_sub(*t) < 32) {
                false
            } else {
                net.power_lost.remove(&root);
                true
            }
        } else {
            net.power_lost.insert(root, tick);
            false
        };
        group_powered.insert(root, powered);
        let left = pay_draw(had, (need + channels) * paid, creative, &remote, r_creative); // fixC
        energy.insert(root, if creative { cap } else { left.max(0.0).min(cap) });
        pools.push((root, need / 20.0, creative));
        if !remote.is_empty() {
            power_remote.insert(root, remote); // fixC
        }
    }
    for g in grids.iter_mut() {
        if let Some(root) = g.power_root() {
            g.online &= group_powered.get(&root).copied().unwrap_or(false);
        }
    }
    net.power_pools = pools;
    net.power_remote = power_remote; // fixC
    net.energy = energy;
    // EnergyService.tickDrain's averages over 40 ticks, a second's step at a time.
    let mut flow = HashMap::new();
    for g in &grids {
        let Some(root) = g.power_root() else { continue };
        if flow.contains_key(&root) {
            continue;
        }
        let members = group(&grids, g);
        let draw: f64 = members.iter().map(|m| m.idle + m.channel_drain).sum();
        let [input, output, avg_input, avg_output] = net.energy_flow.get(&root).copied().unwrap_or_default();
        let step = 0.3973;
        flow.insert(
            root,
            [0.0, 0.0, avg_input + (input / 20.0 - avg_input) * step, avg_output + (output / 20.0 + draw * cfg.power_usage_multiplier - avg_output) * step],
        );
    }
    net.energy_flow = flow;
    // Each store's share goes on its block entity (its own tick writes it), so a reload or an unloaded chunk finds it.
    let mut written: HashSet<Pos> = HashSet::new();
    for g in &grids {
        let Some(root) = g.power_root() else { continue };
        if !written.insert(root) {
            continue;
        }
        let members = group(&grids, g);
        if members.iter().any(|m| m.nodes.iter().any(|p| blocks.get(p).is_some_and(|id| id == "ae2:creative_energy_cell"))) {
            continue;
        }
        let e = net.energy.get(&root).copied().unwrap_or(0.0);
        let stores: Vec<(Pos, f64)> = members.iter().flat_map(|m| m.nodes.iter()).filter_map(|p| net.store_caps.get(p).map(|c| (*p, *c))).collect();
        let total: f64 = stores.iter().map(|(_, c)| *c).sum();
        for (p, c) in stores {
            let share = if total > 0.0 { e * c / total } else { 0.0 };
            if net.power_saved.get(&p).is_none_or(|was| (was - share).abs() >= 1.0 || (share == 0.0 && *was != 0.0)) {
                net.power_saved.insert(p, share);
                net.power_writes.insert(p, share);
            }
        }
    }
    net.power_saved.retain(|p, _| blocks.contains_key(p));
    drop(rb_span);
    let rb_span = crate::perf::sub("rb.looks");
    let mut lit = Vec::new();
    for (p, name) in &blocks {
        if !shows_power(name) {
            continue;
        }
        let on = grid_of.get(p).is_some_and(|&g| grids[g].online && grids[g].active.contains(p));
        let powered = grid_of.get(p).is_some_and(|&g: &usize| grids[g].online);
        net.powered.insert(*p, on);
        let lit_now = on || (ae2_name(name) == Some("molecular_assembler") && powered);
        lit.push((*p, lit_now, powered));
    }
    net.powered.retain(|p, _| blocks.contains_key(p));
    let matrix: Vec<(Pos, bool, bool)> = blocks
        .iter()
        .filter(|(_, name)| crate::api::hosts::matrix_role(name).is_some())
        .map(|(p, _)| (*p, matrices.contains_key(p), matrices.contains_key(p) && grid_of.get(p).is_some_and(|&g| grids[g].online)))
        .collect();
    net.matrices = matrices;
    net.grids = grids;
    net.grid_of = grid_of;
    net.caps.borrow_mut().clear();
    net.links_cache.borrow_mut().clear();
    Looks { blocks, lit, matrix }
}

/// An energy cell's (stored, capacity) for its look: its grid's fill, or its own beside a creative cell.
fn cell_reading(creative: bool, own: Option<(f64, f64)>, group: Option<(f64, f64)>) -> Option<(f64, f64)> {
    if creative { own } else { group }
}

/// EnergyCellBlock.getStorageLevelFromFillFactor.
fn storage_level(ratio: Option<f64>) -> i32 {
    (4.0 * (ratio.unwrap_or(0.0) + 0.01).clamp(0.0, 1.0)).floor() as i32
}

/// After a rebuild: the blocks' looks follow their grids (lit parts, smart cables' channels, controllers, energy
/// cells' charge, formed crafting CPUs, cable arms on parts' backs).
fn apply_looks(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, looks: Looks) {
    let set = |host: &mut dyn ServerHost, p: Pos, key: &str, value: &str, flags: i32| {
        if level.block_property(host, p, key).map(str::to_owned).is_some_and(|v| v != value) {
            crate::util::set_prop(host, p, key, value, flags);
        }
    };
    for (p, on, powered) in looks.lit {
        let channel = level.block_property(host, p, "with_channel").map(str::to_owned);
        let want = if on || (channel.is_some() && powered) { "true" } else { "false" };
        set(host, p, "powered", want, 3);
        set(host, p, "with_channel", if on { "true" } else { "false" }, 3);
    }
    for (p, formed, powered) in looks.matrix {
        set(host, p, "formed", if formed { "true" } else { "false" }, 3);
        set(host, p, "powered", if powered { "true" } else { "false" }, 3);
    }
    // fixB: the smart cables' channels are read below, side by side (cable_lights).
    let (controllers, cells): (Vec<(Pos, &'static str)>, Vec<(Pos, i32)>) = with_net(dim, |n| {
        let mut controllers = Vec::new();
        let mut cells = Vec::new();
        for (p, name) in &looks.blocks {
            let g = n.grid_of.get(p).and_then(|g| n.grids.get(*g));
            match ae2_name(name) {
                Some("controller") => controllers.push((
                    *p,
                    match g {
                        Some(g) if g.conflict => "conflicted",
                        Some(g) if g.online => "online",
                        _ => "offline",
                    },
                )),
                Some("energy_cell" | "dense_energy_cell") => {
                    let group_fill = g.and_then(|g| Some((n.energy.get(&g.power_root()?).copied().unwrap_or(0.0), group_capacity_c(&n.grids, g, &n.devices, &n.caps).0)));
                    // A creative cell's infinite pool is no cell's charge: beside one, each cell shows what it stores itself.
                    let creative = g.and_then(GridInfo::power_root).is_some_and(|root| n.power_pools.iter().any(|(r, _, c)| *c && *r == root));
                    let own = n.node_power.get(p).zip(n.store_caps.get(p)).map(|(e, cap)| (*e, *cap));
                    let ec = cell_reading(creative, own, group_fill);
                    // Its comparator reading (EnergyCellBlockEntity.getAnalogOutput's level), set with its look: it doesn't tick.
                    let (e, cap) = ec.unwrap_or((0.0, 1.0));
                    crate::comparator::set(dim, *p, crate::comparator::energy_signal(e, cap));
                    cells.push((*p, storage_level(ec.map(|(e, cap)| e / cap.max(1.0)))));
                }
                _ => {}
            }
        }
        (controllers, cells)
    });
    // fixB: smart cables light each arm for the channels on its own side (up to 8, a dense one a line for each 4 of
    // its 32); W1: every cable is a cable bus, which shows its channels and arms (`bus::refresh`).
    let cables: Vec<Pos> = looks.blocks.iter().filter(|(p, name)| !is_hosted(**p) && cable(name).is_some()).map(|(p, _)| *p).collect();
    crate::bus::after_rebuild(host, level, &cables);
    // AE2's spatial pylon look (SpatialPylonBlockEntity.recalculateDisplay): a column along one axis (start, middle,
    // end) or alone; dim (not red) while its grid is online, and its inner faces lit (SpatialPylonBakedModel's
    // emissive cube) while its node is powered.
    for (p, name) in &looks.blocks {
        if ae2_name(name) != Some("spatial_pylon") {
            continue;
        }
        let is_p = |d: Pos| looks.blocks.get(&add(*p, d)).is_some_and(|b| ae2_name(b) == Some("spatial_pylon"));
        let axes: Vec<(char, bool, bool)> = [('x', [1, 0, 0]), ('y', [0, 1, 0]), ('z', [0, 0, 1])]
            .iter()
            .map(|(a, d)| (*a, is_p([-d[0], -d[1], -d[2]]), is_p(*d)))
            .filter(|(_, lo, hi)| *lo || *hi)
            .collect();
        let span = match axes.as_slice() {
            [(axis, lo, hi)] => format!("{axis}_{}", if !lo { "start" } else if !hi { "end" } else { "middle" }),
            _ => "none".to_owned(),
        };
        let online = with_net(dim, |n| n.grid_of.get(p).and_then(|g| n.grids.get(*g)).is_some_and(|g| g.online));
        let powered = grid_power(dim, *p).is_some_and(|(e, _)| e > 0.0);
        let state = match (span != "none", online, powered) {
            (true, true, _) => "online",
            (true, false, true) => "powered",
            _ => "offline",
        };
        set(host, *p, "span", &span, 2);
        set(host, *p, "state", state, 2);
    }
    // AE2's controller look (ControllerBlockEntity.updateState): a block, a column, or inside a bigger structure.
    for (p, state) in controllers {
        let is_c = |host: &dyn Host, d: Pos| looks.blocks.get(&add(p, d)).is_some_and(|b| b == "ae2:controller") || block_id(host, level, add(p, d)) == "ae2:controller";
        let xx = is_c(host, [-1, 0, 0]) && is_c(host, [1, 0, 0]);
        let yy = is_c(host, [0, -1, 0]) && is_c(host, [0, 1, 0]);
        let zz = is_c(host, [0, 0, -1]) && is_c(host, [0, 0, 1]);
        let kind = match (u8::from(xx) + u8::from(yy) + u8::from(zz), xx, yy, zz) {
            (n, ..) if n >= 2 => {
                if (p[0] + p[1] + p[2]) & 1 == 0 { "inside_a" } else { "inside_b" }
            }
            (_, true, _, _) => "column_x",
            (_, _, true, _) => "column_y",
            (_, _, _, true) => "column_z",
            _ => "block",
        };
        set(host, p, "type", kind, 2);
        set(host, p, "state", state, 2);
    }
    for (p, stage) in cells {
        set(host, p, "fullness", &stage.to_string(), 2);
    }
    // Cable arms as their neighbours are (a part joins only through its back; blocks set by commands skip shapes).
    for (p, name) in &looks.blocks {
        if cable(name).is_none() {
            continue;
        }
        for (d, key) in SIDES.iter().zip(SIDE_NAMES) {
            let q = add(*p, *d);
            let other = looks.blocks.get(&q).cloned().unwrap_or_else(|| node_block(host, level, q));
            let joined = crate::links::faces_outer(host, level, q, *p)
                || is_network_block(&other)
                && (links(host, level, *p, name, q, &other)
                    || (other == "ae2:me_p2p_tunnel" && add(q, facing_dir(level.block_property(host, q, "facing").map(str::to_owned).as_deref())) == *p));
            set(host, *p, key, if joined { "true" } else { "false" }, 2);
        }
    }
    // Crafting blocks show the cluster they form.
    let (formed, _) = crafting_clusters(&looks.blocks);
    for (p, name) in &looks.blocks {
        if !is_crafting(name) {
            continue;
        }
        match formed.get(p) {
            Some(joined) => {
                set(host, *p, "structure", "true", 3);
                for (key, on) in CUBE_SIDES.iter().zip(joined) {
                    set(host, *p, key, if *on { "true" } else { "false" }, 3);
                }
            }
            None => set(host, *p, "structure", "false", 3),
        }
    }
}

/// The state properties naming a formed crafting block's neighbours in its cluster, in `SIDES` order.
const CUBE_SIDES: [&str; 6] = ["side_down", "side_up", "side_north", "side_south", "side_west", "side_east"];

/// A store's share of its grid's power (what it saves as `internalCurrentPower`): PowerStorageDataProvider's line.
pub(crate) fn stored_share(dim: &'static str, pos: Pos) -> Option<f64> {
    with_net(dim, |n| {
        let g = n.grids.get(*n.grid_of.get(&pos)?)?;
        let e = n.energy.get(&g.power_root()?).copied().unwrap_or(0.0);
        let total: f64 = group(&n.grids, g).iter().flat_map(|m| m.nodes.iter()).filter_map(|p| n.devices.get(p)).map(|(b, _)| store_capacity(b)).sum();
        let mine = store_capacity(&n.devices.get(&pos)?.0);
        (total > 0.0).then(|| e * mine / total)
    })
}

// fixC: a grid over two levels (quantum bridges, `xlink`) powered from one side only.
#[cfg(test)]
mod xlink_power_tests {
    use super::*;
    use crate::xlink::{join, tests::level, Links};

    const OVER: &str = "fixc:overworld";
    const NETHER: &str = "fixc:the_nether";

    /// The overworld: a controller and three devices behind a chamber; the nether: twelve devices behind its chamber,
    /// no energy of its own. Both chambers on frequency 91. Each level's grids as `rebuild` keeps them.
    fn setup(over_creative: bool, over_energy: f64) -> (LevelNet, Vec<(&'static str, Pos)>) {
        let mut l = Links::default();
        l.tick(OVER);
        l.tick(NETHER);
        l.report(OVER, &[([0, 64, 0], 91)]);
        l.report(NETHER, &[([0, 64, 0], 91)]);
        let (over, nether) = (level(3, true), level(12, false));
        l.keep(OVER, &over);
        l.keep(NETHER, &nether);
        let infos = |graph: &crate::grid::Network, dim: &'static str| -> Vec<GridInfo> {
            let j = join(&l, dim, graph, &[[0, 64, 0]]).expect("linked");
            j.grids
                .iter()
                .zip(&j.remote)
                .map(|(g, r)| GridInfo {
                    nodes: g.nodes.iter().filter_map(|n| graph.position(*n)).collect(),
                    online: true,
                    xlinks: r.clone(),
                    ..Default::default()
                })
                .collect()
        };
        let over_grids = infos(&over, OVER);
        let nether_grids = infos(&nether, NETHER);
        assert_eq!((over_grids.len(), nether_grids.len()), (1, 1));
        // The overworld's part: its controller is the creative energy cell's stand-in when asked.
        with_net(OVER, |n| {
            *n = LevelNet::default();
            let root = over_grids[0].power_root().expect("root");
            n.grid_of = over_grids[0].nodes.iter().map(|p| (*p, 0)).collect();
            if over_creative {
                n.devices.insert([4, 64, 0], ("ae2:creative_energy_cell".to_owned(), 0));
            }
            n.energy.insert(root, over_energy);
            n.power_pools = vec![(root, 2.0, over_creative)];
            n.grids = over_grids;
        });
        let mut net = LevelNet::default();
        let root = nether_grids[0].power_root().expect("root");
        let remote = remote_roots(&nether_grids[0].xlinks);
        assert_eq!(remote.len(), 1, "the nether's grid goes on in the overworld");
        net.grid_of = nether_grids[0].nodes.iter().map(|p| (*p, 0)).collect();
        net.energy.insert(root, 0.0);
        net.power_pools = vec![(root, 5.0, false)];
        // It booted unpowered (before the link): lost at tick 10.
        net.power_lost.insert(root, 10);
        net.power_remote.insert(root, remote.clone());
        net.grids = nether_grids;
        (net, remote)
    }

    #[test]
    fn unpowered_side_is_powered_over_the_bridge() {
        for creative in [true, false] {
            let (mut nether, remote) = setup(creative, if creative { 0.0 } else { 10_000.0 });
            let root = nether.grids[0].power_root().expect("root");
            // The joint grid has power, though the nether's own buffer is empty.
            assert!(has_power_with(0.0, 5.0, remote_power(&remote)), "creative {creative}");
            assert!(!has_power_with(0.0, 5.0, (0.0, 0.0, 0.0, false)));
            // Between rebuilds the boot runs out instead of starting again each tick, then a rebuild brings it back.
            nether.power_look = 20;
            assert!(!power_due(&mut nether, 20), "creative {creative}");
            assert_eq!(nether.power_lost.get(&root), Some(&10), "creative {creative}: the boot kept its start");
            assert!(power_due(&mut nether, 42), "creative {creative}: booted, a rebuild powers it");
            // The nether's draw comes out of the overworld's buffer (a creative cell pays it all).
            let left = pay_draw(0.0, 100.0, false, &remote, remote_power(&remote).3);
            assert_eq!(left, 0.0);
            let over_root = remote[0].1;
            let over_left = with_net(OVER, |n| n.energy.get(&over_root).copied().unwrap_or(0.0));
            assert_eq!(over_left, if creative { 0.0 } else { 9_900.0 }, "creative {creative}");
        }
        with_net(OVER, |n| *n = LevelNet::default());
    }
}

#[cfg(test)]
mod external_node_tests {
    use super::*;
    use crate::api::ExternalNode;

    const EAST: Pos = [1, 0, 0];
    const WEST: Pos = [-1, 0, 0];

    #[test]
    fn a_node_between_two_cables_joins_them_with_a_cables_channels() {
        // Controller, cable, the other mod's node, cable, and ten terminals on the far cable.
        let node = ExternalNode::cable(false, 0b11_0000);
        assert!(ext_link(None, Some(node), EAST, || true, || true), "the near cable joins it");
        assert!(ext_link(Some(node), None, EAST, || true, || true), "it joins the far cable");
        let mut net = Network::new();
        let at = |x: i32| [x, 64, 0];
        net.add_node(pack(at(0)), NodeKind::CONTROLLER, at(0));
        net.add_node(pack(at(1)), NodeKind::CABLE, at(1));
        net.add_node(pack(at(2)), ext_kind(&node), at(2));
        net.add_node(pack(at(3)), NodeKind::CABLE, at(3));
        for x in 0..3 {
            net.connect(pack(at(x)), pack(at(x + 1)));
        }
        for i in 0..10 {
            let p = [3, 65 + i, 0];
            net.add_node(pack(p), NodeKind::device(0.5), p);
            net.connect(pack(at(3)), pack(p));
        }
        let grids = net.grids();
        assert_eq!(grids.len(), 1, "one grid through the node");
        let g = &grids[0];
        assert_eq!(g.controller_state, ControllerState::ControllerOnline);
        assert_eq!(g.channels_in_use, 8, "CABLE carries 8");
        assert_eq!(g.used_channels[&pack(at(2))], 8);
        let by_id: HashMap<u64, Pos> = g.nodes.iter().filter_map(|n| Some((*n, net.position(*n)?))).collect();
        let sides = side_channels(&g.edge_channels, &by_id);
        assert_eq!(sides[&at(2)].iter().max(), Some(&8), "channels_in_use's number");
        assert_eq!(sides[&at(2)][4], 8, "on its west side");
        let dense = ExternalNode { idle_power: 2.5, ..ExternalNode::cable(true, 63) };
        assert_eq!(ext_kind(&dense), NodeKind { idle_power: 2.5, ..NodeKind::DENSE_CABLE });
        assert_eq!(ext_kind(&node).max_channels, 8);
    }

    #[test]
    fn side_bits_and_the_neighbours_side_decide() {
        let east_only = ExternalNode::cable(false, 1 << 5);
        assert!(ext_opens(&east_only, EAST));
        assert!(!ext_opens(&east_only, WEST));
        assert!(!ext_opens(&east_only, [2, 0, 0]), "only a neighbour");
        // East of it an AE2 cable: joined; west: not (its bit is off).
        assert!(ext_link(Some(east_only), None, EAST, || true, || true));
        assert!(!ext_link(Some(east_only), None, WEST, || true, || true));
        assert!(!ext_link(None, Some(east_only), EAST, || true, || true), "a cable west of it, seen from the cable");
        // The AE2 side closed (a part or a facade there, a drive's front): not joined.
        assert!(!ext_link(Some(east_only), None, EAST, || true, || false));
        // Two nodes: both facing bits.
        let west_only = ExternalNode::cable(false, 1 << 4);
        assert!(ext_link(Some(east_only), Some(west_only), EAST, || false, || false));
        assert!(!ext_link(Some(east_only), Some(east_only), EAST, || false, || false));
    }

    #[test]
    fn a_node_drops_40_ticks_after_its_last_report_or_at_once_when_removed() {
        const DIM: &str = "ext:test_registry";
        with_ext(DIM, |e| e.tick = 100);
        report_external(DIM, [5, 64, 5], ExternalNode::cable(false, 63));
        assert!(DIRTY.lock().unwrap().as_ref().is_some_and(|d| d.contains(DIM)), "a new node makes the grids again");
        assert_eq!(expire_external(DIM, 140), vec![[5, 64, 5]]);
        assert!(expire_external(DIM, 141).is_empty());
        assert_eq!(external(DIM, [5, 64, 5]), None);
        report_external(DIM, [5, 64, 5], ExternalNode::cable(true, 63));
        assert!(external(DIM, [5, 64, 5]).is_some_and(|n| n.dense));
        if let Some(d) = DIRTY.lock().unwrap().as_mut() {
            d.remove(DIM);
        }
        remove_external(DIM, [5, 64, 5]);
        assert_eq!(external(DIM, [5, 64, 5]), None);
        assert!(DIRTY.lock().unwrap().as_ref().is_some_and(|d| d.contains(DIM)), "removed: the grids again at once");
        assert!(expire_external(DIM, 142).is_empty());
        assert_eq!(external(DIM, hosted([5, 64, 5], 2)), None, "a part's position is never one");
    }

    #[test]
    fn a_cell_takes_a_cable_where_no_part_but_an_outer_node_sits() {
        let mut c = crate::bus::Cell { cable: "ae2:fluix_smart_cable".to_owned(), ..Default::default() };
        assert!((0..6).all(|s| cell_side_takes(&c, s)), "a plain cable on every side");
        c.parts[2] = Some("ae2:terminal".to_owned());
        assert!(!cell_side_takes(&c, 2), "the terminal's front");
        assert!(cell_side_takes(&c, 3), "its back: the cable");
        c.parts[4] = Some("ae2:toggle_bus".to_owned());
        c.parts[5] = Some("ae2:me_p2p_tunnel".to_owned());
        assert!(cell_side_takes(&c, 4) && cell_side_takes(&c, 5), "outer nodes");
        c.facades[1] = Some("minecraft:stone".to_owned());
        assert!(!cell_side_takes(&c, 1), "a facade");
        let empty = crate::bus::Cell::default();
        assert!(!cell_side_takes(&empty, 0), "no cable");
        assert!(is_network_block(EXT) && !is_device(EXT) && cable(EXT).is_none() && !is_part(EXT));
        assert!(joins(EXT, "ae2:red_smart_cable"), "transparent");
    }

    #[test]
    fn reported_device_with_requires_channel_takes_a_channel() {
        const DIM: &str = "test:device_channel";
        let dev = crate::api::device::DeviceNode::new(63, 1.5);
        report_device(DIM, [1, 64, 1], dev);
        assert_eq!(external(DIM, [1, 64, 1]), None, "device nodes do not show as cable external nodes");
        let rep = reported(DIM, [1, 64, 1]).expect("reported device present");
        let kind = reported_kind(&rep);
        assert!(kind.requires_channel);
        assert_eq!(kind.idle_power, 1.5);

        let passive = crate::api::device::DeviceNode::new(63, 0.5).without_channel();
        assert!(!reported_kind(&Reported::Device(passive)).requires_channel);
        remove_external(DIM, [1, 64, 1]);
        assert!(reported(DIM, [1, 64, 1]).is_none());
    }
}

#[cfg(test)]
mod cell_look_tests {
    use super::*;

    #[test]
    fn a_cell_beside_a_creative_cell_shows_its_own_charge() {
        let grid = Some((1.0e9, 1.0e9));
        assert_eq!(cell_reading(true, Some((0.0, 200_000.0)), grid), Some((0.0, 200_000.0)));
        assert_eq!(storage_level(cell_reading(true, Some((0.0, 200_000.0)), grid).map(|(e, c)| e / c)), 0);
        assert_eq!(crate::comparator::energy_signal(0.0, 200_000.0), 0);
        let half = cell_reading(true, Some((100_000.0, 200_000.0)), grid).unwrap();
        assert_eq!(storage_level(Some(half.0 / half.1)), 2);
        assert_eq!(crate::comparator::energy_signal(half.0, half.1), 8);
    }

    #[test]
    fn a_cell_without_a_creative_one_shows_its_grids_fill() {
        assert_eq!(cell_reading(false, Some((0.0, 200_000.0)), Some((200_000.0, 200_000.0))), Some((200_000.0, 200_000.0)));
        assert_eq!(storage_level(Some(1.0)), 4);
        assert_eq!(storage_level(None), 0);
    }
}

#[cfg(test)]
mod grid_idle_tests {
    use super::*;

    fn grid(nodes: &[Pos], idle: f64, channel_drain: f64) -> GridInfo {
        GridInfo { nodes: nodes.iter().copied().collect(), idle, channel_drain, ..Default::default() }
    }

    #[test]
    fn idle_is_the_grids_draw_and_none_off_a_grid() {
        const DIM: &str = "aae1:idle_single";
        let (a, b, off) = ([0, 64, 0], [1, 64, 0], [9, 64, 9]);
        with_net(DIM, |n| {
            *n = LevelNet::default();
            n.grid_of = [(a, 0), (b, 0)].into_iter().collect();
            n.grids = vec![grid(&[a, b], 1.0 + 2.0, 0.0)];
        });
        assert_eq!(grid_idle(DIM, a), Some(3.0));
        assert_eq!(grid_idle(DIM, b), Some(3.0));
        assert_eq!(grid_idle(DIM, off), None);
        with_net(DIM, |n| n.grids[0].channel_drain = 0.25);
        assert_eq!(grid_idle(DIM, a), Some(3.25), "channel draw counts, as EnergyService.getIdlePowerUsage");
        with_net(DIM, |n| *n = LevelNet::default());
    }

    #[test]
    fn idle_adds_the_power_groups_other_grids() {
        const DIM: &str = "aae1:idle_group";
        let (a, b) = ([0, 64, 0], [5, 64, 0]);
        with_net(DIM, |n| {
            *n = LevelNet::default();
            n.grid_of = [(a, 0), (b, 1)].into_iter().collect();
            let mut second = grid(&[b], 2.0, 0.0);
            second.power_group = Some(a);
            n.grids = vec![grid(&[a], 1.0, 0.0), second];
        });
        assert_eq!(grid_idle(DIM, a), Some(3.0));
        assert_eq!(grid_idle(DIM, b), Some(3.0));
        with_net(DIM, |n| *n = LevelNet::default());
    }
}

#[cfg(test)]
mod crafting_cluster_tests {
    use super::*;
    use crate::api::hosts::{self, ClusterRule, CpuRole};

    fn layout(blocks: &[(Pos, &str)]) -> HashMap<Pos, String> {
        blocks.iter().map(|(p, b)| (*p, (*b).to_owned())).collect()
    }

    fn sorted(mut groups: Vec<Vec<Pos>>) -> Vec<Vec<Pos>> {
        groups.iter_mut().for_each(|g| g.sort());
        groups.sort();
        groups
    }

    #[test]
    fn ae2_blocks_cluster_as_a_cuboid_with_a_storage() {
        let blocks = layout(&[
            ([0, 0, 0], "ae2:1k_crafting_storage"),
            ([1, 0, 0], "ae2:crafting_unit"),
            ([5, 0, 0], "ae2:crafting_unit"),
            ([9, 0, 0], "ae2:1k_crafting_storage"),
            ([10, 0, 0], "ae2:crafting_unit"),
            ([10, 1, 0], "ae2:crafting_accelerator"),
        ]);
        let (formed, clusters) = crafting_clusters(&blocks);
        assert_eq!(sorted(clusters), vec![vec![[0, 0, 0], [1, 0, 0]]]);
        assert_eq!(formed.len(), 2);
    }

    #[test]
    fn a_rules_blocks_and_ae2s_stay_in_separate_clusters() {
        struct Rule;
        impl ClusterRule for Rule {
            fn owns(&self, block: &str) -> bool {
                block == "tnet:q"
            }
            fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
                blocks.iter().all(|(_, b)| *b == "tnet:q")
            }
        }
        static RULE: Rule = Rule;
        assert_eq!(hosts::record_cpu_block("tnet:q", CpuRole::Unit), Ok(true));
        assert_eq!(hosts::register_cluster_rule(&RULE), Ok(()));
        let blocks = layout(&[
            ([0, 0, 0], "ae2:1k_crafting_storage"),
            ([0, 0, 1], "ae2:1k_crafting_storage"),
            ([1, 0, 0], "tnet:q"),
        ]);
        let separate = vec![vec![[0, 0, 0], [0, 0, 1]], vec![[1, 0, 0]]];
        let (formed, clusters) = crafting_clusters(&blocks);
        assert_eq!(sorted(clusters), separate);
        assert_eq!(formed[&[0, 0, 0]], SIDES.map(|d| d == [0, 0, 1]));
        assert_eq!(formed[&[1, 0, 0]], [false; 6]);
        assert_eq!(sorted(channel_multiblocks(&blocks)), separate);
    }

    #[test]
    fn crafting_blocks_and_pylons_take_separate_channels() {
        let blocks = layout(&[
            ([0, 0, 0], "ae2:crafting_unit"),
            ([1, 0, 0], "ae2:crafting_accelerator"),
            ([2, 0, 0], "ae2:spatial_pylon"),
            ([3, 0, 0], "ae2:spatial_pylon"),
            ([4, 0, 0], "ae2:drive"),
        ]);
        assert_eq!(sorted(channel_multiblocks(&blocks)), vec![vec![[0, 0, 0], [1, 0, 0]], vec![[2, 0, 0], [3, 0, 0]]]);
    }
}

#[cfg(test)]
mod matrix_seam_tests {
    use super::*;

    #[test]
    fn nothing_is_in_a_matrix_with_no_matrix_registered() {
        assert!(matrix_of("eae3c:seam", [0, 64, 0]).is_none());
        assert!(crate::api::hosts::matrix_role("ae2:crafting_unit").is_none());
    }
}

#[cfg(test)]
mod matrix_formation_tests {
    use super::*;

    struct FakeRule;
    static FAKE: FakeRule = FakeRule;

    fn role(block: &str) -> Option<MatrixRole> {
        match block {
            "t:frame" | "t:wall" | "t:glass" => Some(MatrixRole::Casing),
            "t:pattern" => Some(MatrixRole::Pattern { slots: 36 }),
            "t:crafter" => Some(MatrixRole::Crafter { threads: 8 }),
            "t:speed" => Some(MatrixRole::Speed),
            _ => None,
        }
    }

    fn rule(block: &str) -> Option<&'static dyn MatrixRule> {
        role(block).map(|_| &FAKE as &dyn MatrixRule)
    }

    impl MatrixRule for FakeRule {
        fn owns(&self, block: &str) -> bool {
            role(block).is_some()
        }
        fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
            let (lo, hi) = blocks.iter().fold(([i32::MAX; 3], [i32::MIN; 3]), |(lo, hi), (p, _)| {
                (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k])))
            });
            let volume: i64 = (0..3).map(|k| i64::from(hi[k] - lo[k] + 1)).product();
            let count = |id: &str| blocks.iter().filter(|(_, b)| *b == id).count();
            volume == blocks.len() as i64
                && count("t:pattern") >= 1
                && count("t:crafter") >= 1
                && blocks.iter().all(|(p, b)| {
                    let on_bounds = (0..3).filter(|&k| p[k] == lo[k] || p[k] == hi[k]).count();
                    match on_bounds {
                        2.. => *b == "t:frame",
                        1 => matches!(*b, "t:wall" | "t:glass"),
                        _ => matches!(*b, "t:pattern" | "t:crafter" | "t:speed"),
                    }
                })
        }
        fn max_edge(&self) -> i32 {
            7
        }
        fn pace(&self, speed_cores: usize) -> (usize, u32) {
            (speed_cores.min(5), 2)
        }
        fn menu(&self) -> &'static str {
            "t:menu"
        }
    }

    /// A box of `size` at `origin`: frames on its edges, walls on its faces, `inner` inside (by interior index).
    fn cuboid(origin: Pos, size: Pos, inner: &dyn Fn(usize) -> &'static str) -> HashMap<Pos, String> {
        let mut world = HashMap::new();
        let mut n = 0;
        for x in 0..size[0] {
            for y in 0..size[1] {
                for z in 0..size[2] {
                    let at = [x, y, z];
                    let bounds = (0..3).filter(|&k| at[k] == 0 || at[k] == size[k] - 1).count();
                    let id = match bounds {
                        2.. => "t:frame",
                        1 => "t:wall",
                        _ => {
                            n += 1;
                            inner(n - 1)
                        }
                    };
                    world.insert([origin[0] + x, origin[1] + y, origin[2] + z], id.to_owned());
                }
            }
        }
        world
    }

    fn pattern_then_crafter(i: usize) -> &'static str {
        if i == 0 { "t:pattern" } else { "t:crafter" }
    }

    fn form(world: &HashMap<Pos, String>, start: Pos) -> Formation {
        form_matrix(start, &mut |q| world.get(&q).cloned().unwrap_or_default(), &role, &rule)
    }

    #[test]
    fn a_3x3x4_box_forms_from_any_member() {
        let world = cuboid([10, 64, 10], [3, 3, 4], &pattern_then_crafter);
        for start in [[10, 64, 10], [11, 65, 10], [12, 66, 13]] {
            let f = form(&world, start);
            let m = f.matrix.expect("forms");
            assert_eq!(m.members.len(), 36);
            assert_eq!(f.visited.len(), 36);
            assert_eq!((m.min, m.max), ([10, 64, 10], [12, 66, 13]));
            assert_eq!(m.patterns, vec![([11, 65, 11], 36)]);
            assert_eq!(m.crafters, vec![([11, 65, 12], 8)]);
            assert_eq!(m.speed_cores, 0);
            assert!(m.members.windows(2).all(|w| w[0] < w[1]), "sorted");
            assert_eq!(m.pace(), (0, 2));
        }
    }

    #[test]
    fn speed_cores_are_counted_and_the_rule_caps_them() {
        let world = cuboid([0, 64, 0], [5, 5, 5], &|i| match i {
            0 => "t:pattern",
            1 => "t:crafter",
            _ => "t:speed",
        });
        let m = form(&world, [0, 64, 0]).matrix.expect("forms");
        assert_eq!(m.speed_cores, 25);
        assert_eq!(m.pace(), (5, 2));
    }

    #[test]
    fn a_3x3x3_box_never_forms() {
        for core in ["t:pattern", "t:crafter", "t:speed"] {
            let world = cuboid([0, 64, 0], [3, 3, 3], &|_| core);
            let f = form(&world, [0, 64, 0]);
            assert!(f.matrix.is_none(), "{core}");
            assert_eq!(f.visited.len(), 27);
        }
    }

    #[test]
    fn a_hollow_box_or_one_missing_block_fails() {
        let mut world = cuboid([0, 64, 0], [4, 4, 4], &pattern_then_crafter);
        assert!(form(&world, [0, 64, 0]).matrix.is_some());
        for interior in [[1, 65, 1], [2, 65, 1], [1, 66, 1], [2, 66, 1], [1, 65, 2], [2, 65, 2], [1, 66, 2], [2, 66, 2]] {
            world.remove(&interior);
        }
        assert!(form(&world, [0, 64, 0]).matrix.is_none(), "hollow");
        let mut gap = cuboid([0, 64, 0], [3, 3, 4], &pattern_then_crafter);
        gap.remove(&[1, 64, 1]);
        assert!(form(&gap, [0, 64, 0]).matrix.is_none(), "a hole in a face");
        let mut wrong = cuboid([0, 64, 0], [3, 3, 4], &pattern_then_crafter);
        wrong.insert([1, 65, 0], "t:crafter".to_owned());
        assert!(form(&wrong, [0, 64, 0]).matrix.is_none(), "a core on a face");
    }

    #[test]
    fn a_box_past_the_max_edge_fails_without_walking_on() {
        let mut world = cuboid([0, 64, 0], [8, 3, 3], &pattern_then_crafter);
        let f = form(&world, [0, 64, 0]);
        assert!(f.matrix.is_none(), "8 long");
        assert!(f.visited.len() < 72, "gave up before the whole box");
        // A line twenty long, started in the middle: the fill stops once the box passes 7, never walking its length.
        world = (0..20).map(|x| ([x, 64, 0], "t:frame".to_owned())).collect();
        let mut asked: Vec<Pos> = Vec::new();
        let f = form_matrix(
            [10, 64, 0],
            &mut |q| {
                asked.push(q);
                world.get(&q).cloned().unwrap_or_default()
            },
            &role,
            &rule,
        );
        assert!(f.matrix.is_none());
        let extent = |ps: &[Pos]| ps.iter().map(|p| p[0]).max().unwrap() - ps.iter().map(|p| p[0]).min().unwrap() + 1;
        assert_eq!(extent(&f.visited), 8, "max_edge + 1 along the line");
        assert!(extent(&asked) <= 9, "asked about {} blocks along it", extent(&asked));
        // 7 long (the most the rule allows) is judged, not given up on.
        let seven: HashMap<Pos, String> = (0..7).map(|x| ([x, 64, 0], "t:frame".to_owned())).collect();
        assert_eq!(form(&seven, [0, 64, 0]).visited.len(), 7);
    }

    #[test]
    fn a_7x7x7_box_forms() {
        let world = cuboid([0, 64, 0], [7, 7, 7], &pattern_then_crafter);
        let f = form(&world, [3, 64, 3]);
        assert_eq!(f.matrix.expect("7x7x7 forms").members.len(), 343);
    }

    #[test]
    fn two_matrices_side_by_side_are_one_component_and_fail() {
        let mut world = cuboid([0, 64, 0], [3, 3, 4], &pattern_then_crafter);
        world.extend(cuboid([3, 64, 0], [3, 3, 4], &pattern_then_crafter));
        assert!(form(&world, [0, 64, 0]).matrix.is_none());
        let apart = {
            let mut w = cuboid([0, 64, 0], [3, 3, 4], &pattern_then_crafter);
            w.extend(cuboid([4, 64, 0], [3, 3, 4], &pattern_then_crafter));
            w
        };
        assert!(form(&apart, [0, 64, 0]).matrix.is_some() && form(&apart, [4, 64, 0]).matrix.is_some());
    }

    #[test]
    fn a_matrix_block_by_another_block_or_with_no_matrix_registered_forms_nothing() {
        let world = cuboid([0, 64, 0], [3, 3, 4], &pattern_then_crafter);
        let f = form_matrix([0, 64, 0], &mut |q| world.get(&q).cloned().unwrap_or_default(), &|_| None, &|_| None);
        assert!(f.matrix.is_none());
        assert_eq!(f.visited, vec![[0, 64, 0]], "an empty registry looks at nothing but the block itself");
        let mut asked = 0;
        let f = form_matrix([50, 64, 0], &mut |_| { asked += 1; "minecraft:stone".to_owned() }, &role, &rule);
        assert!(f.matrix.is_none() && asked == 1);
        assert!(is_device("ae2:crafting_unit") && is_device("ae2:controller") && !is_device("minecraft:stone"));
        assert!(!is_device("t:frame"), "nothing registered: not a device");
        assert!(matrix_of("eae3c:formation", [0, 64, 0]).is_none());
        assert_eq!(node_kind("ae2:drive"), NodeKind::device(2.0));
    }

    fn graph_of(world: &HashMap<Pos, String>, controller: Option<Pos>) -> (Network, HashMap<Pos, Arc<Matrix>>) {
        let mut graph = Network::new();
        let kind = |b: &str| if role(b) == Some(MatrixRole::Casing) { NodeKind::device(0.5) } else { NodeKind::device(1.0) };
        for (p, b) in world {
            graph.add_node(pack(*p), kind(b), *p);
        }
        if let Some(c) = controller {
            graph.add_node(pack(c), NodeKind::CONTROLLER, c);
        }
        let all: Vec<Pos> = world.keys().copied().chain(controller).collect();
        for p in &all {
            for d in SIDES {
                let q = add(*p, d);
                if q > *p && all.contains(&q) {
                    graph.connect(pack(*p), pack(q));
                }
            }
        }
        let mut matrices = HashMap::new();
        for p in world.keys() {
            if !matrices.contains_key(p)
                && let Some(m) = form(world, *p).matrix.map(Arc::new)
            {
                matrices.extend(m.members.iter().map(|q| (*q, m.clone())));
            }
        }
        (graph, matrices)
    }

    #[test]
    fn a_formed_matrix_beside_a_controller_wants_one_channel() {
        let world = cuboid([10, 64, 10], [3, 3, 4], &pattern_then_crafter);
        let controller = [9, 64, 10];
        let (mut graph, matrices) = graph_of(&world, Some(controller));
        assert_eq!(matrices.len(), 36);
        let nodes: Vec<u64> = graph.grids()[0].nodes.iter().copied().collect();
        assert_eq!(graph.channels_wanted(&nodes), 36, "36 devices each ask one channel before the matrix is a multiblock");
        set_matrix_channels(&mut graph, &matrices);
        let nodes: Vec<u64> = graph.grids()[0].nodes.iter().copied().collect();
        assert_eq!(graph.channels_wanted(&nodes), 1);
        let grid = &graph.grids()[0];
        assert_eq!(grid.controller_state, ControllerState::ControllerOnline);
        assert_eq!(grid.with_channel.len(), 36, "every member has the matrix's channel");
        assert!(world.keys().all(|p| grid.is_active(pack(*p), graph.kinds())));
    }

    #[test]
    fn matrices_apart_each_take_a_channel_and_idle_is_half_a_casing_one_a_core() {
        let mut world = cuboid([10, 64, 10], [3, 3, 4], &pattern_then_crafter);
        world.extend(cuboid([20, 64, 10], [3, 3, 4], &pattern_then_crafter));
        let (mut graph, matrices) = graph_of(&world, None);
        set_matrix_channels(&mut graph, &matrices);
        let ids: Vec<u64> = world.keys().map(|p| pack(*p)).collect();
        assert_eq!(graph.channels_wanted(&ids), 2);
        let idle: f64 = ids.iter().map(|n| graph.kinds()[n].idle_power).sum();
        assert_eq!(idle, 2.0 * (34.0 * 0.5 + 2.0 * 1.0));
    }

    #[test]
    fn an_unformed_matrix_keeps_a_channel_for_each_block() {
        let world = cuboid([0, 64, 0], [3, 3, 3], &|_| "t:pattern");
        let (mut graph, matrices) = graph_of(&world, None);
        assert!(matrices.is_empty());
        set_matrix_channels(&mut graph, &matrices);
        let ids: Vec<u64> = world.keys().map(|p| pack(*p)).collect();
        assert_eq!(graph.channels_wanted(&ids), 27);
    }
}

#[cfg(test)]
mod grid_link_tests {
    use super::*;

    const A: Pos = [0, 64, 0];
    const B: Pos = [20, 64, 0];
    const A_DEVICE: Pos = [1, 64, 0];
    const B_DEVICE: Pos = [19, 64, 0];

    fn clear_dirty(dim: &'static str) {
        if let Some(d) = DIRTY.lock().unwrap().as_mut() {
            d.remove(dim);
        }
    }

    fn is_dirty(dim: &'static str) -> bool {
        DIRTY.lock().unwrap().as_ref().is_some_and(|d| d.contains(dim))
    }

    /// Two dense link ends 20 blocks apart, each with a cable-side device next to it: (graph, walked blocks).
    fn two_grids() -> (Network, HashMap<Pos, String>) {
        let mut graph = Network::new();
        let mut blocks = HashMap::new();
        for (p, kind) in [(A, NodeKind::DENSE_CABLE), (A_DEVICE, NodeKind::device(1.0)), (B, NodeKind::DENSE_CABLE), (B_DEVICE, NodeKind::device(1.0))] {
            graph.add_node(pack(p), kind, p);
            blocks.insert(p, if kind.requires_channel { "ae2:drive" } else { EXT }.to_owned());
        }
        graph.connect(pack(A), pack(A_DEVICE));
        graph.connect(pack(B), pack(B_DEVICE));
        (graph, blocks)
    }

    fn grid_sizes(graph: &Network) -> Vec<usize> {
        let mut sizes: Vec<usize> = graph.grids().iter().map(|g| g.nodes.len()).collect();
        sizes.sort();
        sizes
    }

    #[test]
    fn a_link_joins_two_grids_and_without_one_they_stay_apart() {
        let (mut graph, blocks) = two_grids();
        assert_eq!(grid_sizes(&graph), vec![2, 2]);
        assert!(connect_links(&mut graph, &blocks, []).is_empty(), "no links: AE2's grids untouched");
        assert_eq!(grid_sizes(&graph), vec![2, 2]);

        let made = connect_links(&mut graph, &blocks, [(A, B)]);
        assert_eq!(made, HashSet::from([(A, B)]));
        assert_eq!(grid_sizes(&graph), vec![4], "one grid: the devices on both sides share it");
        let joined = graph.grid_of(pack(A_DEVICE)).expect("grid");
        assert!(joined.nodes.contains(&pack(B_DEVICE)));
    }

    #[test]
    fn the_link_carries_dense_channels_between_its_ends() {
        let (mut graph, blocks) = two_grids();
        connect_links(&mut graph, &blocks, [(A, B)]);
        let grid = graph.grid_of(pack(A)).expect("grid");
        assert!(grid.is_active(pack(A_DEVICE), graph.kinds()) || grid.is_active(pack(B_DEVICE), graph.kinds()), "a channel crosses the link");
        assert!(graph.kinds()[&pack(A)].dense && graph.kinds()[&pack(B)].dense);
    }

    #[test]
    fn a_link_with_an_end_not_walked_joins_nothing() {
        let (mut graph, mut blocks) = two_grids();
        blocks.remove(&B);
        assert!(connect_links(&mut graph, &blocks, [(A, B), (A, [99, 64, 0])]).is_empty());
        assert_eq!(grid_sizes(&graph), vec![2, 2]);
    }

    #[test]
    fn the_same_link_twice_is_one_edge_and_several_links_chain_grids() {
        let (mut graph, blocks) = two_grids();
        let made = connect_links(&mut graph, &blocks, [(A, B), (A, B)]);
        assert_eq!(made.len(), 1);
        assert_eq!(grid_sizes(&graph), vec![4]);

        let c = [40, 64, 0];
        let (mut graph, mut blocks) = two_grids();
        graph.add_node(pack(c), NodeKind::DENSE_CABLE, c);
        blocks.insert(c, EXT.to_owned());
        assert_eq!(connect_links(&mut graph, &blocks, [(A, B), (B, c)]).len(), 2);
        assert_eq!(grid_sizes(&graph), vec![5]);
    }

    #[test]
    fn a_report_is_new_once_and_the_level_is_marked_dirty_only_for_a_change() {
        const DIM: &str = "eae3d:link_report";
        report_link(DIM, A, B);
        assert!(is_dirty(DIM), "a new link makes the grids again");
        clear_dirty(DIM);
        report_link(DIM, A, B);
        assert!(!is_dirty(DIM), "a refresh changes nothing");
        remove_link(DIM, A, B);
        assert!(is_dirty(DIM), "removed: the grids again at once");
        clear_dirty(DIM);
        remove_link(DIM, A, B);
        assert!(!is_dirty(DIM), "removing a link that is not there changes nothing");
    }

    #[test]
    fn a_link_drops_40_ticks_after_its_last_report_and_a_refresh_keeps_it() {
        const DIM: &str = "eae3d:link_expiry";
        with_ext(DIM, |e| e.tick = 100);
        report_link(DIM, A, B);
        with_ext(DIM, |e| e.tick = 130);
        report_link(DIM, A, B);
        assert!(!expire_links(DIM, 170), "40 ticks after the last report: still there");
        assert!(expire_links(DIM, 171), "41 ticks: gone");
        assert!(!expire_links(DIM, 172), "nothing left to expire");
        with_ext(DIM, |e| assert!(e.links.is_empty()));
    }

    #[test]
    fn link_up_follows_the_report_and_the_last_walk() {
        const DIM: &str = "eae3d:link_up";
        assert!(!link_up(DIM, A, B), "empty state");
        report_link(DIM, A, B);
        assert!(!link_up(DIM, A, B), "reported, but no walk has joined it yet");
        with_net(DIM, |n| n.linked.insert((A, B)));
        assert!(link_up(DIM, A, B));
        assert!(!link_up(DIM, A, [21, 64, 0]), "another pair");
        remove_link(DIM, A, B);
        assert!(!link_up(DIM, A, B), "removed: down at once, before the next walk");
        report_link(DIM, A, B);
        with_net(DIM, |n| n.linked.clear());
        assert!(!link_up(DIM, A, B), "a walk that did not join it");
        with_net(DIM, |n| n.linked.insert((A, B)));
        with_ext(DIM, |e| e.tick = 0);
        assert!(expire_links(DIM, 41));
        assert!(!link_up(DIM, A, B), "expired");
    }
}
