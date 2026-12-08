//! The drawer controller and its network (TileEntityController, TileEntitySlave, BlockController, BlockSlave,
//! BlockTrim): every networked block (drawers, trim, slaves, controllers) joined face to face within `range`
//! (Chebyshev distance 12) of the controller, at most `maxDrawers` drawers. The controller's front takes the held
//! stack (a double click: the whole inventory) into the drawers that already hold that item; the keys switch the
//! whole network; hoppers and pipes reach every drawer through the controller or a slave, emptier drawers last.

use crate::compacting;
use crate::config;
use crate::data::*;
use crate::drawers::{self, At};
use crate::util::*;
use crate::{Networked, with_state};
use mod_api::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

pub(crate) const CONTROLLER: &str = "storagedrawers:controller";
pub(crate) const SLAVE: &str = "storagedrawers:controller_slave";

pub(crate) fn is_trim(block: &str) -> bool {
    block.starts_with("storagedrawers:") && block.ends_with("_trim")
}

/// INetworked.
pub(crate) fn is_networked(block: &str) -> bool {
    drawers::is_drawer(block) || is_trim(block) || block == CONTROLLER || block == SLAVE
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type("controller").blocks(&[CONTROLLER]).build();
    r.block_entity_part(&ty, Networked).expect("storagedrawers:controller is a native block entity type");
    r.block_entity_capability_before_game(&ITEMS, &ty, |_, at, _, _, offer| {
        offer.offer(|| Box::new(NetworkItems { level: at.level, pos: at.pos, slave: false }))
    });
    let ty = r.block_entity_type("controller_slave").blocks(&[SLAVE]).build();
    r.block_entity_part(&ty, Networked).expect("storagedrawers:controller_slave is a native block entity type");
    r.block_entity_capability_before_game(&ITEMS, &ty, |_, at, _, _, offer| {
        offer.offer(|| Box::new(NetworkItems { level: at.level, pos: at.pos, slave: true }))
    });
    let trims: Vec<String> = drawers::WOODS.iter().map(|w| format!("storagedrawers:{w}_trim")).collect();
    for t in &trims {
        let k = r.block_key(t);
        r.block_part(k, Networked);
    }
    let ty = r.block_entity_type("trim").blocks(&["storagedrawers:framed_trim"]).build();
    r.block_entity_part(&ty, Networked).expect("storagedrawers:trim is a native block entity type");
}

// ---- The network cache (updateCache, every 100 ticks or after a networked block changes)

#[derive(Clone, Default)]
struct Net {
    /// When it was built (game time).
    built: i64,
    /// Every drawer slot, in search order: (position, slot).
    slots: Vec<(Pos, usize)>,
    /// `slots`' indices by priority (drawerSlots).
    sorted: Vec<usize>,
    /// The slaves this controller reached.
    slaves: Vec<Pos>,
    /// Every drawer's position (for the network keys).
    drawers: Vec<Pos>,
}

static NETS: Mutex<Option<HashMap<(LevelRef, Pos), Net>>> = Mutex::new(None);

fn nets<T>(f: impl FnOnce(&mut HashMap<(LevelRef, Pos), Net>) -> T) -> T {
    let mut g = NETS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// A networked block was placed or removed: every cache rebuilds on its next use.
pub(crate) fn invalidate() {
    nets(|n| n.clear());
}

const PRI_VOID: u8 = 0;
const PRI_LOCKED: u8 = 1;
const PRI_NORMAL: u8 = 2;
const PRI_EMPTY: u8 = 3;
const PRI_LOCKED_EMPTY: u8 = 4;
const PRI_DISABLED: u8 = 5;

fn priority(d: &Drawer, slot: usize) -> u8 {
    if !d.enabled(slot) {
        return PRI_DISABLED;
    }
    if d.is_empty(slot) {
        return if d.is_locked(LOCK_EMPTY) { PRI_LOCKED_EMPTY } else { PRI_EMPTY };
    }
    if d.is_void() {
        return PRI_VOID;
    }
    if d.is_locked(LOCK_POPULATED) {
        return PRI_LOCKED;
    }
    PRI_NORMAL
}

/// populateNodes from the controller at `root`.
fn build(host: &dyn Host, level: LevelRef, root: Pos) -> Net {
    let range = config::controller_range();
    let max = config::controller_max_drawers();
    let mut net = Net { built: level.game_time(host).unwrap_or(0), ..Net::default() };
    let mut queue = VecDeque::from([root]);
    let mut seen = HashSet::from([root]);
    let mut count = 0;
    let mut pri: Vec<u8> = Vec::new();
    while let Some(p) = queue.pop_front() {
        let depth = (p[0] - root[0]).abs().max((p[1] - root[1]).abs()).max((p[2] - root[2]).abs());
        if depth > range {
            continue;
        }
        let block = block_name(host, level, p);
        if !is_networked(&block) {
            continue;
        }
        if block == SLAVE {
            net.slaves.push(p);
        } else if drawers::is_drawer(&block) {
            count += 1;
            if count > max {
                break;
            }
            if let Some((_, d)) = drawers::at(host, level, p) {
                net.drawers.push(p);
                for s in 0..d.slots.len() {
                    net.slots.push((p, s));
                    pri.push(priority(&d, s));
                }
            }
        }
        for i in 0..6 {
            let n = step(p, i);
            if seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    let mut order: Vec<usize> = (0..net.slots.len()).collect();
    order.sort_by_key(|i| pri[*i]);
    net.sorted = order;
    net
}

fn net_of(host: &dyn Host, level: LevelRef, controller: Pos) -> Net {
    let now = level.game_time(host).unwrap_or(0);
    if let Some(n) = nets(|m| m.get(&(level, controller)).cloned())
        && now - n.built < 100
        && now >= n.built
    {
        return n;
    }
    let n = build(host, level, controller);
    for s in &n.slaves {
        with_state(|st| st.slave_of.insert((level, *s), controller));
    }
    nets(|m| m.insert((level, controller), n.clone()));
    n
}

/// The controller a slave answers for (TileEntitySlave.getController): the one whose network reached it, else the
/// nearest controller joined to it.
fn controller_of_slave(host: &dyn Host, level: LevelRef, slave: Pos) -> Option<Pos> {
    if let Some(c) = with_state(|s| s.slave_of.get(&(level, slave)).copied())
        && block_name(host, level, c) == CONTROLLER
    {
        return Some(c);
    }
    let range = config::controller_range();
    let mut queue = VecDeque::from([slave]);
    let mut seen = HashSet::from([slave]);
    while let Some(p) = queue.pop_front() {
        let depth = (p[0] - slave[0]).abs().max((p[1] - slave[1]).abs()).max((p[2] - slave[2]).abs());
        if depth > range * 2 {
            continue;
        }
        let block = block_name(host, level, p);
        if block == CONTROLLER {
            let net = net_of(host, level, p);
            if net.slaves.contains(&slave) {
                return Some(p);
            }
        }
        if !is_networked(&block) {
            continue;
        }
        for i in 0..6 {
            let n = step(p, i);
            if seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    None
}

// ---- Inserting (insertItems, enumerateDrawersForInsertion)

/// A loaded set of the network's drawers, written back together.
struct Loaded {
    map: HashMap<Pos, (At, Drawer, Drawer)>,
}

impl Loaded {
    fn new() -> Self {
        Loaded { map: HashMap::new() }
    }
    fn get(&mut self, host: &dyn Host, level: LevelRef, p: Pos) -> Option<&mut Drawer> {
        if !self.map.contains_key(&p) {
            let (at, d) = drawers::at(host, level, p)?;
            self.map.insert(p, (at, d.clone(), d));
        }
        self.map.get_mut(&p).map(|e| &mut e.2)
    }
    fn store(self, host: &mut dyn ServerHost) {
        for (_, (at, before, after)) in self.map {
            drawers::store(host, &at, &before, &after);
        }
    }
}

/// The slots `stack` goes into, in order: the drawers holding it (search order), then all by priority.
fn insertion_order(host: &dyn Host, level: LevelRef, net: &Net, loaded: &mut Loaded, stack: &ItemStack) -> Vec<(Pos, usize)> {
    let mut out = Vec::new();
    for (p, s) in &net.slots {
        if let Some(d) = loaded.get(host, level, *p)
            && d.proto(*s).is_some_and(|x| same(x, stack))
            && d.enabled(*s)
            && d.can_store(*s, stack)
            && (d.remaining(*s) > 0 || d.is_void())
        {
            out.push((*p, *s));
        }
    }
    for i in &net.sorted {
        let (p, s) = net.slots[*i];
        if out.contains(&(p, s)) {
            continue;
        }
        if let Some(d) = loaded.get(host, level, p)
            && d.enabled(s)
        {
            out.push((p, s));
        }
    }
    out
}

/// insertItemsIntoDrawer: how many of `n` the slot took (a compacting tier above the smallest keeps one back
/// while it has a remainder).
fn insert_into(d: &mut Drawer, slot: usize, n: i32) -> i32 {
    let mut storable = d.max_capacity(slot) - d.count(slot);
    if d.kind == Kind::Compacting && !d.is_smallest_unit(slot) && d.remainder(slot) > 0 {
        storable -= 1;
    }
    if storable <= 0 {
        return 0;
    }
    let add = n.min(storable);
    let c = d.count(slot);
    d.set_count(slot, c + add);
    add
}

/// The player's insert (insertItems): only into drawers that hold the item; stops at the first empty one.
fn player_insert(host: &dyn Host, level: LevelRef, net: &Net, loaded: &mut Loaded, stack: &ItemStack, n: i32, player: u128) -> i32 {
    let mut left = n;
    for (p, s) in insertion_order(host, level, net, loaded, stack) {
        let Some(d) = loaded.get(host, level, p) else { continue };
        if !crate::security::has_access(d, player) {
            continue;
        }
        if d.is_empty(s) {
            break;
        }
        if !d.can_store(s, stack) {
            continue;
        }
        let took = insert_into(d, s, left);
        left -= took;
        if d.is_void() {
            left = 0;
        }
        if left == 0 {
            break;
        }
    }
    n - left
}

/// The automation insert (StorageInventory through the controller): drawers holding it first, then empty ones.
fn auto_insert(host: &dyn Host, level: LevelRef, net: &Net, loaded: &mut Loaded, stack: &ItemStack, n: i32) -> i32 {
    let mut left = n;
    for (p, s) in insertion_order(host, level, net, loaded, stack) {
        let Some(d) = loaded.get(host, level, p) else { continue };
        if d.taped || (d.is_empty(s) && d.is_locked(LOCK_EMPTY)) {
            continue;
        }
        let took = drawers::put_items(d, s, stack, left, &mut |x| compacting::tiers(host, x));
        left -= took;
        if left <= 0 {
            break;
        }
    }
    n - left.max(0)
}

// ---- The controller's block

pub(crate) fn use_controller(host: &mut dyn ServerHost, click: &BlockClick<'_>, state: BlockState) -> Option<InteractionResult> {
    let player = host.player(click.player)?;
    let level = player.level(&*host)?;
    let pos = click.pos;
    let held = click.stack.cloned().filter(|s| s.count() > 0);
    let id = held.as_ref().map(stack_id).unwrap_or_default();
    let net = net_of(&*host, level, pos);
    match id.as_str() {
        "storagedrawers:shroud_key" => {
            toggle(host, level, &net, click.player, |d| d.shrouded, |d, v| d.shrouded = v);
            return Some(InteractionResult::Success);
        }
        "storagedrawers:quantify_key" => {
            toggle(host, level, &net, click.player, |d| d.quantified, |d, v| d.quantified = v);
            return Some(InteractionResult::Success);
        }
        "storagedrawers:upgrade_lock" => {
            toggle(
                host,
                level,
                &net,
                click.player,
                |d| d.is_locked(LOCK_POPULATED),
                |d, v| d.lock = if v { LOCK_POPULATED | LOCK_EMPTY } else { 0 },
            );
            return Some(InteractionResult::Success);
        }
        "storagedrawers:personal_key" => {
            // toggleProtection: only drawers the player owns or nobody does; the first decides.
            let mut loaded = Loaded::new();
            let mut template: Option<bool> = None;
            for p in &net.drawers {
                let Some(d) = loaded.get(&*host, level, *p) else { continue };
                if !d.owner.is_none_or(|o| o == click.player) {
                    continue;
                }
                let set = *template.get_or_insert(d.owner.is_none());
                d.owner = set.then_some(click.player);
            }
            loaded.store(host);
            return Some(InteractionResult::Success);
        }
        _ => {}
    }
    let facing = state_property(&*host, state, "facing").map_or(2, |f| face_index(&f));
    if face_of_normal(click.hit.face) != facing {
        return Some(InteractionResult::Pass);
    }
    // interactPutItemsIntoInventory.
    let now = level.game_time(&*host).unwrap_or(0);
    let key = (level, pos);
    let dump = with_state(|s| s.controller_click.get(&key).is_some_and(|(t, p)| now - *t < 10 && *p == click.player));
    with_state(|s| s.controller_click.insert(key, (now, click.player)));
    let places: Vec<ItemPlace> = if dump {
        (0..36).map(|i| ItemPlace::PlayerSlot { player: click.player, slot: i }).collect()
    } else {
        vec![held_place(&*host, player, click.hand)]
    };
    let mut loaded = Loaded::new();
    let mut extract: Vec<(ItemPlace, ItemResource, u32)> = Vec::new();
    for place in places {
        let Some(res) = place.resource(host) else { continue };
        let have = place.amount(host) as i32;
        if have <= 0 {
            continue;
        }
        let n = player_insert(&*host, level, &net, &mut loaded, res.as_stack(), have, click.player);
        if n > 0 {
            extract.push((place, res, n as u32));
        }
    }
    let _ = host.transaction(|host, tx| {
        for (place, res, n) in &extract {
            let _ = place.extract(host, tx, res, *n);
        }
        Ok::<(), ()>(())
    });
    loaded.store(host);
    Some(InteractionResult::Success)
}

/// The network keys (toggleShroud, toggleQuantify, toggleLock): the first reachable drawer's state, flipped, for
/// every drawer the player may use.
fn toggle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    net: &Net,
    player: u128,
    get: impl Fn(&Drawer) -> bool,
    set: impl Fn(&mut Drawer, bool),
) {
    let mut loaded = Loaded::new();
    let mut template: Option<bool> = None;
    for p in &net.drawers {
        let Some(d) = loaded.get(&*host, level, *p) else { continue };
        if !crate::security::has_access(d, player) {
            continue;
        }
        let v = *template.get_or_insert(!get(d));
        set(d, v);
    }
    loaded.store(host);
}

// ---- The controller's and slave's item handler

pub(crate) struct NetworkItems {
    pub level: LevelRef,
    pub pos: Pos,
    pub slave: bool,
}

impl NetworkItems {
    fn net(&self, host: &dyn Host) -> Option<Net> {
        let c = if self.slave { controller_of_slave(host, self.level, self.pos)? } else { self.pos };
        Some(net_of(host, self.level, c))
    }
    /// Index 0 takes anything the network takes; index i > 0 is the (i-1)th slot by priority.
    fn slot(&self, net: &Net, index: usize) -> Option<(Pos, usize)> {
        if index == 0 {
            return None;
        }
        net.sorted.get(index - 1).map(|i| net.slots[*i])
    }
}

impl ResourceHandler<ItemResource> for NetworkItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.net(&*host).map_or(0, |n| n.sorted.len() + 1)
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let net = self.net(&*host)?;
        let (p, s) = self.slot(&net, index)?;
        let (_, d) = drawers::at(&*host, self.level, p)?;
        (d.enabled(s) && d.count(s) > 0).then(|| d.proto(s).map(ItemResource::of)).flatten()
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let Some(net) = self.net(&*host) else { return 0 };
        let Some((p, s)) = self.slot(&net, index) else { return 0 };
        drawers::at(&*host, self.level, p).map_or(0, |(_, d)| if d.enabled(s) { d.count(s).max(0) as u32 } else { 0 })
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, _resource: Option<&ItemResource>) -> u32 {
        if index == 0 {
            return u32::MAX;
        }
        let Some(net) = self.net(&*host) else { return 0 };
        let Some((p, s)) = self.slot(&net, index) else { return 0 };
        drawers::at(&*host, self.level, p).map_or(0, |(_, d)| d.max_capacity(s).max(0) as u32)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        let Some(net) = self.net(&*host) else { return false };
        if index == 0 {
            return true;
        }
        let Some((p, s)) = self.slot(&net, index) else { return false };
        drawers::at(&*host, self.level, p).is_some_and(|(_, d)| d.enabled(s) && d.can_store(s, resource.as_stack()))
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        let Some(net) = self.net(&*host) else { return Ok(0) };
        if index != 0 {
            return Ok(0);
        }
        let mut loaded = Loaded::new();
        let n = auto_insert(&*host, self.level, &net, &mut loaded, resource.as_stack(), amount.min(i32::MAX as u32) as i32);
        loaded.store(host);
        Ok((n.max(0) as u32).min(amount))
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        let Some(net) = self.net(&*host) else { return Ok(0) };
        let Some((p, s)) = self.slot(&net, index) else { return Ok(0) };
        let Some((at, before)) = drawers::at(&*host, self.level, p) else { return Ok(0) };
        if !before.enabled(s) || !before.proto(s).is_some_and(|x| same(x, resource.as_stack())) {
            return Ok(0);
        }
        let mut d = before.clone();
        let n = amount.min(d.count(s).max(0) as u32);
        if !d.is_vending() {
            let c = d.count(s);
            d.set_count(s, c - n as i32);
        }
        drawers::store(host, &at, &before, &d);
        Ok(n)
    }
}

// ---- The trims', controller's and slave's Part

#[mod_api::sunrise_part]
impl BlockPart for Networked {
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        controller_use(side, event.click, event.state)
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        controller_use(side, event.click, event.state)
    }

    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        if level.state_block(event.state)? != CONTROLLER {
            return None;
        }
        let (yaw, pitch) = match event.context.source {
            PlacementSource::Player { yaw, pitch, .. } => (yaw, pitch),
            _ => (180.0, 0.0),
        };
        let (facing, _) = drawers::placement(yaw, pitch);
        Some(level.state_with_property(event.state, "facing", FACE_NAMES[facing]))
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        invalidate();
        // A framed trim's materials from its item (ItemCustomTrim).
        if let Some(s) = event.stack
            && let Some(c) = custom_data(s)
            && let Some(e) = host.block_entity(event.level, event.pos)
        {
            let mut out = Compound::new();
            for k in ["MatS", "MatT"] {
                if let Some(m) = get_c(&c, k) {
                    out.insert(java(k), Tag::Compound(m.clone()));
                }
            }
            if !out.is_empty() {
                let _ = e.merge_data(host, out);
                let _ = e.sync(host);
            }
        }
    }
}

fn controller_use(side: HostSide<'_>, click: &BlockClick<'_>, state: BlockState) -> Option<InteractionResult> {
    match side {
        HostSide::Server(host) => {
            if state_name(&*host, state) != CONTROLLER {
                return None;
            }
            use_controller(host, click, state)
        }
        HostSide::Client(host) => {
            if state_name(&*host, state) != CONTROLLER {
                return None;
            }
            let id = click.stack.map(stack_id).unwrap_or_default();
            let keys = ["storagedrawers:shroud_key", "storagedrawers:quantify_key", "storagedrawers:upgrade_lock", "storagedrawers:personal_key"];
            let facing = state_property(&*host, state, "facing").map_or(2, |f| face_index(&f));
            if keys.contains(&id.as_str()) || face_of_normal(click.hit.face) == facing {
                Some(InteractionResult::Success)
            } else {
                None
            }
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Networked {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        crate::render::submit_trim(host, event);
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, _event: &mut PreRemoveSideEffectsEvent<'_>) {
        invalidate();
    }
}
