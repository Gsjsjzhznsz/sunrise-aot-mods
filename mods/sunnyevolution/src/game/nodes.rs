//! Energy nodes and the node linker in the world (04). Rules: `logic::nodes`.

use super::util::*;
use super::{green, red, tr, NODE_BLOCKS};
use crate::logic::nodes::{self as rules, Kind, LinkResult, LinkerAction, MachineLink, Mode};
use crate::logic::{Dir, Pos, Tier};
use mod_api::*;

pub(crate) struct Node;
pub(crate) struct Linker;

/// (tier, kind) of a node block id.
pub(crate) fn node_of(id: &str) -> Option<(Tier, Kind)> {
    let path = id.strip_prefix("sunnyevolution:")?.strip_suffix("_node")?;
    let (t, k) = path.split_once('_')?;
    let kind = match k {
        "relay" => Kind::Relay,
        "io" => Kind::Io,
        "wireless" => Kind::Wireless,
        _ => return None,
    };
    Some((Tier::from_name(t)?, kind))
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type("energy_node").blocks(&NODE_BLOCKS).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&ty, Node).expect("energy_node block entity");
    r.block_entity_capability_before_game(&ENERGY, &ty, |_, at, _, _, offer| offer.offer(|| Box::new(NodeEnergy(at))));
    let k = r.item_key("sunnyevolution:node_linker");
    r.item_part(k, Linker);
}

fn node_data(host: &dyn Host, level: LevelRef, p: Pos) -> Option<(Tier, Kind, Compound)> {
    let id = super::vault::block_id(host, level, p)?;
    let (t, k) = node_of(&id)?;
    Some((t, k, host.block_entity(level, arr(p))?.data(host)?))
}

fn mode_of(host: &dyn Host, level: LevelRef, p: Pos) -> Mode {
    match level.block_property(host, arr(p), "mode").as_deref() {
        Some("output") => Mode::Output,
        _ => Mode::Input,
    }
}

/// A node's tick: balancing over its links, the IO node's push, the wireless node's machine links.
pub(crate) fn tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound) {
    let Some(id) = super::vault::block_id(&*host, level, p) else { return };
    let Some((tier, kind)) = node_of(&id) else { return };
    let cap = rules::buffer(tier);
    let mut stored = get_l(nbt, "E", 0).clamp(0, cap);
    // Node links.
    let links = get_positions(nbt, "links");
    let mut keep = Vec::new();
    let mut flows = get_ints(nbt, "flow");
    flows.resize(links.len(), 0);
    for (i, &other) in links.iter().enumerate() {
        let loaded = level.is_loaded(&*host, arr(other));
        if !loaded {
            keep.push(other);
            continue;
        }
        // A link to a portal receptacle: the node linked at its paired partner's receptacle stands in (10 "Energy
        // through paired receptacles").
        let remote = super::vault::block_id(&*host, level, other).as_deref() == Some(super::displacer_portal::RECEPTACLE);
        let (olevel, opos) = if remote {
            match super::displacer_portal::remote_node(&*host, level, other, p) {
                super::displacer_portal::RemoteNode::Gone => continue,
                super::displacer_portal::RemoteNode::Waiting => {
                    keep.push(other);
                    continue;
                }
                super::displacer_portal::RemoteNode::At(l, q) => (l, q),
            }
        } else {
            (level, other)
        };
        let Some((ot, _ok, mut on)) = node_data(&*host, olevel, opos) else {
            if remote {
                keep.push(other);
            }
            continue;
        };
        // The other end must still list us (a re-placed node starts unlinked).
        if !remote && !get_positions(&on, "links").contains(&p) {
            continue;
        }
        keep.push(other);
        let ocap = rules::buffer(ot);
        let ostored = get_l(&on, "E", 0).clamp(0, ocap);
        let t = rules::balance(stored, cap, ostored, ocap);
        if t > 0 {
            stored -= t;
            set_l(&mut on, "E", ostored + t);
            if let Some(e) = host.block_entity(olevel, arr(opos)) {
                let mut c = Compound::new();
                set_l(&mut c, "E", ostored + t);
                let _ = e.merge_data(host, c);
            }
        }
        flows[i] = t.min(i32::MAX as i64) as i32;
        let _ = on;
    }
    if keep.len() != links.len() {
        set_positions(nbt, "links", &keep);
        flows.truncate(keep.len());
    }
    set_ints(nbt, "flow", &flows);
    let mode = mode_of(&*host, level, p);
    match kind {
        Kind::Io if mode == Mode::Output => {
            if let Some(facing) = level.block_property(&*host, arr(p), "facing").and_then(|f| Dir::from_name(&f)) {
                let q = p.offset(facing);
                if let Some(other) = level.capability(host, &ENERGY, arr(q), Some(direction(facing.opposite()))) {
                    let offer = crate::logic::energy::clamp_edge(stored) as u32;
                    let took = host.transaction(|host, tx| other.insert(host, tx, offer)).unwrap_or(0).min(offer);
                    stored -= took as i64;
                }
            }
        }
        Kind::Wireless => {
            let machines = get_ints(nbt, "machines");
            let mut out = Vec::new();
            let rate = rules::machine_rate(tier);
            for m in machines.chunks_exact(7) {
                let (q, face) = (Pos::new(m[0], m[1], m[2]), m[3]);
                let mut svc = rules::LinkService { idle_ticks: m[4] as u32, failed_checks: m[5] as u32, wait: m[6] as u32 };
                let mut moved = 0i64;
                let mut ok = true;
                if svc.due() {
                    if !level.is_loaded(&*host, arr(q)) {
                        out.extend_from_slice(m);
                        continue;
                    }
                    let side = Dir::ALL.get(face as usize).copied().map(direction);
                    match level.capability(host, &ENERGY, arr(q), side) {
                        Some(other) => match mode {
                            Mode::Output => {
                                let offer = crate::logic::energy::clamp_edge(rate.min(stored)) as u32;
                                let took = host.transaction(|host, tx| other.insert(host, tx, offer)).unwrap_or(0).min(offer);
                                stored -= took as i64;
                                moved = took as i64;
                            }
                            Mode::Input => {
                                let want = crate::logic::energy::clamp_edge(rate.min(cap - stored)) as u32;
                                let got = host.transaction(|host, tx| other.extract(host, tx, want)).unwrap_or(0).min(want);
                                stored += got as i64;
                                moved = got as i64;
                            }
                        },
                        None => ok = false,
                    }
                    if !svc.done(moved, ok) {
                        continue;
                    }
                }
                out.extend_from_slice(&[q.x, q.y, q.z, face, svc.idle_ticks as i32, svc.failed_checks as i32, svc.wait as i32]);
            }
            set_ints(nbt, "machines", &out);
        }
        _ => {}
    }
    set_l(nbt, "E", stored.clamp(0, cap));
    let t = level.game_time(&*host).unwrap_or(0);
    if t % 10 == 0 {
        sync_at(host, arr(p));
    }
}

/// Whether `tick` (of a node whose block state reads `state`) would change nothing in `nbt`: no links, an IO node in
/// input mode, a wireless node with no machines, or a relay, and its energy, flows and machine list already as the
/// tick writes them. The tick's sync every 10 ticks is not part of it.
fn idle(nbt: &Compound, state: &str) -> bool {
    let Some((tier, kind)) = node_of(state_block_id(state)) else { return false };
    let output = super::devices::state_value(state, "mode").as_deref() == Some("output");
    let empty = |key: &str| matches!(nbt.get(&j(key)), Some(Tag::IntArray(a)) if a.is_empty());
    let serves = match kind {
        Kind::Relay => false,
        Kind::Io => output,
        Kind::Wireless => !empty("machines"),
    };
    !serves && get_positions(nbt, "links").is_empty() && empty("flow") && long_in(nbt, "E", 0, rules::buffer(tier)).is_some()
}

/// The node's ENERGY: IO nodes only on their facing side; relays and wireless nodes take from any side.
pub(crate) struct NodeEnergy(pub BlockSide);

impl NodeEnergy {
    fn view(&self, host: &dyn Host) -> Option<(Tier, Kind, i64, BlockEntityRef)> {
        let p = pos(self.0.pos);
        let id = super::vault::block_id(host, self.0.level, p)?;
        let (t, k) = node_of(&id)?;
        if k == Kind::Io {
            let facing = self.0.level.block_property(host, self.0.pos, "facing").and_then(|f| Dir::from_name(&f))?;
            if self.0.side.map(dir_of) != Some(facing) {
                return None;
            }
        }
        let e = host.block_entity(self.0.level, self.0.pos)?;
        let stored = get_l(&e.data(host)?, "E", 0);
        Some((t, k, stored, e))
    }
    fn write(host: &mut dyn ServerHost, e: BlockEntityRef, v: i64) {
        let mut c = Compound::new();
        set_l(&mut c, "E", v);
        let _ = e.merge_data(host, c);
    }
}

impl EnergyHandler for NodeEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.view(&*host).map_or(0, |v| crate::logic::energy::report_edge(v.2) as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.view(&*host).map_or(0, |v| crate::logic::energy::report_edge(rules::buffer(v.0)) as u32)
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((t, k, stored, e)) = self.view(&*host) else { return Ok(0) };
        // An IO node in input mode takes from its machine; in output mode it takes nothing from outside.
        if k == Kind::Io && mode_of(&*host, self.0.level, pos(self.0.pos)) == Mode::Output {
            return Ok(0);
        }
        let n = (amount as i64).min(rules::buffer(t) - stored).max(0);
        if n > 0 {
            Self::write(host, e, stored + n);
        }
        Ok(n as u32)
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((_, k, stored, e)) = self.view(&*host) else { return Ok(0) };
        if k != Kind::Io || mode_of(&*host, self.0.level, pos(self.0.pos)) != Mode::Output {
            return Ok(0);
        }
        let n = (amount as i64).min(stored).max(0);
        if n > 0 {
            Self::write(host, e, stored - n);
        }
        Ok(n as u32)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Node {
    /// Energy, links or machines changed: a sleeping node ticks again (`sleep`).
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }

    /// A placed node item gives back its energy (capped) and mode; it starts unlinked.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let keep = get_c(&custom_data(stack), "node");
        if keep.is_empty() {
            return;
        }
        let p = pos(event.pos);
        let Some(id) = super::vault::block_id(&*host, event.level, p) else { return };
        let Some((tier, _)) = node_of(&id) else { return };
        if let Some(e) = host.block_entity(event.level, event.pos) {
            let mut c = Compound::new();
            set_l(&mut c, "E", get_l(&keep, "E", 0).clamp(0, rules::buffer(tier)));
            let _ = e.merge_data(host, c);
        }
        let mode = get_s(&keep, "mode");
        if mode == "input" || mode == "output" {
            set_prop(host, event.pos, "mode", &mode);
        }
    }

    /// Sneak + right-click (empty hand or any item but a linker): toggle the IO / wireless mode.
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        toggle_mode(host, event.click.player, pos(event.click.pos))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let stack = event.click.stack?;
        if id_of(&*host, stack) == "sunnyevolution:node_linker" {
            return None;
        }
        toggle_mode(host, event.click.player, pos(event.click.pos))
    }

    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        // IO nodes face into the block they were placed on.
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = event.context.face;
        let into = dir_of(face).opposite();
        level.state_with_property(event.state, "facing", into.name()).map(Some)
    }
}

fn toggle_mode(host: &mut dyn ServerHost, player: u128, p: Pos) -> Option<InteractionResult> {
    let pl = host.player(player)?;
    if !sneaking(&*host, pl) {
        return None;
    }
    let level = pl.level(&*host)?;
    let id = super::vault::block_id(&*host, level, p)?;
    let (_, kind) = node_of(&id)?;
    if kind == Kind::Relay {
        return None;
    }
    let next = if mode_of(&*host, level, p) == Mode::Output { "input" } else { "output" };
    set_prop(host, arr(p), "mode", next);
    Some(InteractionResult::SuccessServer)
}

/// A broken node's drops (`data`, its saved compound; `state`, its block state): our node item among them keeps its
/// energy and mode (Q9), only when it holds something worth keeping; links are lost.
pub(crate) fn keep_on_drop(level: &dyn LevelHost, state: BlockState, data: &Compound, drops: &mut [ItemDrop]) {
    let mut keep = Compound::new();
    set_l(&mut keep, "E", get_l(data, "E", 0));
    let state = level.state_string(state).unwrap_or_default();
    if let Some(mode) = state.split("mode=").nth(1).map(|m| m.split([',', ']']).next().unwrap_or("").to_owned()) {
        set_s(&mut keep, "mode", &mode);
    }
    for d in drops.iter_mut() {
        let is_node = cached_item_id(d.stack.item()).is_some_and(|id| node_of(id).is_some());
        if is_node && (get_l(&keep, "E", 0) > 0 || !get_s(&keep, "mode").is_empty()) {
            let mut c = custom_data(&d.stack);
            set_c(&mut c, "node", keep.clone());
            set_custom_data(&mut d.stack, c);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Node {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): no links and nothing to push or serve, so only the every-10-ticks sync is left. That
        // sync sends what changed since the last one; after it nothing changes until the node's data or a property
        // does, so it sleeps on a sync tick and wakes on those (and on a load) (`sleep`).
        if let Some((at, state)) = event.subject.with_view(|v| (v.position(), v.state())) {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else { return };
            if let Some(text) = state_text(&*host, state)
                && event.subject.with_view(|v| idle(v.nbt(), &text)) == Some(true)
            {
                let host = event.subject.host();
                if level.game_time(&*host).unwrap_or(0) % 10 == 0 {
                    sync_at(host, at);
                    super::sleep::doze(host, level, at);
                }
                return;
            }
        }
        tick_on_fields(&mut event.subject, |host, p, fields| {
            let Some(level) = host.level(host.dimension()) else { return };
            tick(host, level, p, &mut fields.nbt);
        });
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::screens::render_node(host, event);
    }

    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        super::screens::node_bounds(event);
    }
}

// ---- The linker ---------------------------------------------------------------------------------------------------

fn linker_target(stack: &ItemStack) -> Option<(Pos, String)> {
    let d = custom_data(stack);
    Some((get_pos(&d, "node")?, get_s(&d, "dim")))
}

fn set_linker(host: &mut dyn ServerHost, player: u128, hand: Hand, target: Option<(Pos, &str)>) {
    let slot = match hand {
        Hand::Off => -106,
        _ => host.player(player).and_then(|p| p.selected_slot(&*host)).unwrap_or(0) as i32,
    };
    let place = ItemPlace::PlayerSlot { player, slot };
    let _ = host.transaction(|host, tx| {
        place.edit(host, tx, |ed| {
            let Some(mut s) = ed.original().project() else { return };
            let mut d = custom_data(&s);
            match target {
                Some((p, dim)) => {
                    set_pos(&mut d, "node", Some(p));
                    set_s(&mut d, "dim", dim);
                }
                None => {
                    remove(&mut d, "node");
                    remove(&mut d, "dim");
                }
            }
            set_custom_data(&mut s, d);
            let _ = super::items::apply_stack(ed, &s);
        }).map_err(|_| ())
    });
}

fn say(host: &mut dyn ServerHost, player: u128, ok: bool, key: &str) {
    if let Some(p) = host.player(player) {
        let t = tr(&format!("msg.sunnyevolution.linker.{key}"));
        let _ = p.tell(host, if ok { green(t) } else { red(t) });
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Linker {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let dim = host.dimension().to_owned();
        let p = pos(event.pos);
        let main_also = event.hand == Hand::Off && host.player(event.player)
            .and_then(|pl| ItemPlace::PlayerHand { player: event.player, hand: Hand::Main }.owned(host).map(|s| (pl, s)))
            .is_some_and(|(_, s)| id_of(&*host, &s) == "sunnyevolution:node_linker");
        let block = super::vault::block_id(&*host, level, p).unwrap_or_default();
        let node = node_of(&block);
        let bound = linker_target(event.stack);
        let sneak = sneaking(&*host, player);
        match rules::linker_action(event.hand == Hand::Off, main_also, sneak, node.is_some(), bound.is_some()) {
            LinkerAction::Ignore => Some(InteractionResult::Pass),
            LinkerAction::Remember => {
                set_linker(host, event.player, event.hand, Some((p, &dim)));
                say(host, event.player, true, "saved");
                Some(InteractionResult::SuccessServer)
            }
            LinkerAction::NotBoundHint => {
                say(host, event.player, false, "not_bound");
                Some(InteractionResult::SuccessServer)
            }
            LinkerAction::LinkLogic => {
                let (a_pos, a_dim) = bound?;
                link_logic(host, event.player, level, &a_dim, a_pos, &dim, p, face_dir(event.face));
                Some(InteractionResult::SuccessServer)
            }
            LinkerAction::Rotate => {
                let facing = level.block_property(&*host, arr(p), "facing")?;
                let d = Dir::from_name(&facing)?;
                let next = d.rotate_cw();
                if next == d {
                    return None;
                }
                set_prop(host, arr(p), "facing", next.name());
                Some(InteractionResult::SuccessServer)
            }
        }
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        // Sneak + right-click air: clear.
        let HostSide::Server(host) = host else { return None };
        let player = host.player(event.player)?;
        if !sneaking(&*host, player) {
            return None;
        }
        set_linker(host, event.player, event.hand, None);
        say(host, event.player, true, "cleared");
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        if let Some((p, dim)) = linker_target(event.stack) {
            let _ = event.lines.push((Text::literal(format!("{} {} {} ({dim})", p.x, p.y, p.z)), 0xAAAAAA));
        }
    }
}

fn view(host: &dyn Host, level: LevelRef, p: Pos, dim: &str) -> Option<rules::NodeView> {
    let (tier, kind, nbt) = node_data(host, level, p)?;
    Some(rules::NodeView { pos: p, dim: dim.to_owned(), tier, kind, links: get_positions(&nbt, "links") })
}

#[allow(clippy::too_many_arguments)]
fn link_logic(host: &mut dyn ServerHost, player: u128, level: LevelRef, a_dim: &str, a: Pos, b_dim: &str, b: Pos, face: Option<Dir>) {
    let a_view = (a_dim == b_dim).then(|| view(&*host, level, a, a_dim)).flatten();
    let b_view = view(&*host, level, b, b_dim);
    // A wireless node bound, a machine clicked: machine link.
    if let Some(av) = &a_view
        && av.kind == Kind::Wireless
        && b_view.is_none()
        && a_dim == b_dim
    {
        let face = face.unwrap_or(Dir::Up);
        let Some(nbt) = host.block_entity(level, arr(a)).and_then(|e| e.data(&*host)) else { return };
        let machines = get_ints(&nbt, "machines");
        let links: Vec<(Pos, u8)> = machines.chunks_exact(7).map(|m| (Pos::new(m[0], m[1], m[2]), m[3] as u8)).collect();
        let cap = level.capability(host, &ENERGY, arr(b), Some(direction(face)));
        let (has, recv, extr) = match &cap {
            Some(c) => {
                let r = matches!(host.transaction(|host, tx| Err::<(), u32>(c.insert(host, tx, 1).unwrap_or(0))), Err(TransactionError::Aborted(n)) if n > 0)
                    || c.amount(host) < c.capacity(host);
                let x = matches!(host.transaction(|host, tx| Err::<(), u32>(c.extract(host, tx, 1).unwrap_or(0))), Err(TransactionError::Aborted(n)) if n > 0);
                (true, r, x)
            }
            None => (false, false, false),
        };
        let mode = mode_of(&*host, level, a);
        let r = rules::machine_link(a, av.tier, mode, &links, b, face as u8, has, recv, extr);
        match r {
            MachineLink::Added | MachineLink::Removed => {
                let mut m = machines.clone();
                if r == MachineLink::Removed {
                    let mut out = Vec::new();
                    for c in m.chunks_exact(7) {
                        if Pos::new(c[0], c[1], c[2]) != b {
                            out.extend_from_slice(c);
                        }
                    }
                    m = out;
                } else {
                    m.extend_from_slice(&[b.x, b.y, b.z, face as i32, 0, 0, 0]);
                }
                if let Some(e) = host.block_entity(level, arr(a)) {
                    let mut c = Compound::new();
                    set_ints(&mut c, "machines", &m);
                    let _ = e.merge_data(host, c);
                }
                say(host, player, true, if r == MachineLink::Added { "machine_linked" } else { "unlinked" });
            }
            MachineLink::NotValidDevice => say(host, player, false, "not_valid_device"),
            MachineLink::CannotReceive => say(host, player, false, "cannot_receive"),
            MachineLink::CannotExtract => say(host, player, false, "cannot_extract"),
            MachineLink::MaxReceivers => say(host, player, false, "max_receivers"),
            MachineLink::OutOfRange => say(host, player, false, "out_of_range"),
        }
        return;
    }
    // A node and a portal receptacle: one link at most, range 32 (10 "Energy through paired receptacles").
    if let Some(av) = &a_view
        && super::vault::block_id(&*host, level, b).as_deref() == Some(super::displacer_portal::RECEPTACLE)
    {
        let held = super::displacer_portal::receptacle_node(&*host, level, b);
        let r = if av.links.contains(&b) || held == Some(a) {
            LinkResult::Unlinked
        } else if held.is_some() {
            LinkResult::ClickedFull
        } else if av.links.len() >= rules::max_links(av.tier, av.kind) {
            LinkResult::RememberedFull
        } else if (a.dist_sq(b) as f64).sqrt() > 32.0_f64.min(rules::range(av.tier)) {
            LinkResult::OutOfRange
        } else {
            LinkResult::Linked
        };
        if r.ok() {
            if let Some(e) = host.block_entity(level, arr(a))
                && let Some(nbt) = e.data(&*host)
            {
                let mut links = get_positions(&nbt, "links");
                links.retain(|q| *q != b);
                if r == LinkResult::Linked {
                    links.push(b);
                }
                let mut c = Compound::new();
                set_positions(&mut c, "links", &links);
                let _ = e.merge_data(host, c);
                sync_at(host, arr(a));
            }
            super::displacer_portal::set_receptacle_node(host, level, b, (r == LinkResult::Linked).then_some(a));
        }
        say(host, player, r.ok(), r.key());
        return;
    }
    if b_view.is_none() && a_view.is_some() {
        say(host, player, false, "not_valid_device");
        return;
    }
    let r = rules::link(a_dim, a_view.as_ref(), b_dim, b, b_view.as_ref(), a);
    if matches!(r, LinkResult::Linked | LinkResult::Unlinked) {
        for (me, other) in [(a, b), (b, a)] {
            if let Some(e) = host.block_entity(level, arr(me))
                && let Some(nbt) = e.data(&*host)
            {
                let mut links = get_positions(&nbt, "links");
                if r == LinkResult::Linked {
                    links.push(other);
                } else {
                    links.retain(|q| *q != other);
                }
                let mut c = Compound::new();
                set_positions(&mut c, "links", &links);
                let _ = e.merge_data(host, c);
                sync_at(host, arr(me));
            }
        }
    }
    say(host, player, r.ok(), r.key());
}
