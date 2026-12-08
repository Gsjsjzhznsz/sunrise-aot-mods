//! The drawer blocks' behaviour on the server (BlockDrawers, BlockCompDrawers, TileEntityDrawers):
//! placing (DrawerOrientation, ItemDrawers.placeBlockAt), right clicks (onBlockActivated: insert, insert all,
//! upgrades, keys, retrim, the screen), left clicks on the front (onBlockClicked: take a stack or one),
//! breaking (breakBlock: contents and upgrades out, a taped drawer keeps them on its item), redstone, and
//! the block state the client draws (`upgrade` overlay, the compacting front).

use crate::compacting;
use crate::config;
use crate::data::*;
use crate::util::*;
use crate::with_state;
use mod_api::*;

/// The wood names, in 1.7.10 metadata order (BlockWood), and their 26.3 ids.
pub(crate) const WOODS: [&str; 6] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"];
pub(crate) const TYPES: [&str; 5] = ["full_drawers_1", "full_drawers_2", "full_drawers_4", "half_drawers_2", "half_drawers_4"];

pub(crate) fn wood_of(block: &str) -> Option<&'static str> {
    let p = block.strip_prefix("storagedrawers:")?;
    WOODS.iter().copied().filter(|w| p.starts_with(&format!("{w}_"))).max_by_key(|w| w.len())
}

pub(crate) fn type_of(block: &str) -> Option<&'static str> {
    TYPES.iter().copied().find(|t| block.ends_with(t))
}

pub(crate) fn all_drawer_ids() -> Vec<String> {
    let mut v = Vec::new();
    for t in TYPES {
        for w in WOODS {
            v.push(format!("storagedrawers:{w}_{t}"));
        }
    }
    v.push("storagedrawers:compacting_drawers_3".to_owned());
    for t in TYPES {
        v.push(format!("storagedrawers:framed_{t}"));
    }
    v
}

pub(crate) fn is_drawer(block: &str) -> bool {
    Kind::of(block).is_some()
}

// ---- Orientation and slots

/// The drawer's front (ForgeDirection index) and spin, from its state.
pub(crate) fn orientation(host: &dyn Host, state: BlockState) -> (usize, i32) {
    let facing = state_property(host, state, "facing").map_or(2, |f| face_index(&f));
    let rot = state_property(host, state, "rotation").and_then(|r| r.parse().ok()).unwrap_or(0);
    (facing, rot)
}

/// The blockstate's turns (the model's front points north): y quarter turns and x quarter turns.
pub(crate) fn turns(facing: usize, rot: i32) -> (i32, i32) {
    match facing {
        0 => (rot.rem_euclid(4), 1),  // down: x90
        1 => (rot.rem_euclid(4), 3),  // up: x270
        3 => (2, 0),
        4 => (3, 0),
        5 => (1, 0),
        _ => (0, 0),
    }
}

/// One vanilla blockstate y quarter turn of a centred point (north becomes east).
#[allow(dead_code)]
fn turn_y(p: [f64; 3]) -> [f64; 3] {
    [-p[2], p[1], p[0]]
}
fn unturn_y(p: [f64; 3]) -> [f64; 3] {
    [p[2], p[1], -p[0]]
}
/// One vanilla blockstate x quarter turn (north becomes down).
#[allow(dead_code)]
fn turn_x(p: [f64; 3]) -> [f64; 3] {
    [p[0], p[2], -p[1]]
}
fn unturn_x(p: [f64; 3]) -> [f64; 3] {
    [p[0], -p[2], p[1]]
}

/// A point of the block (0..1 each) in the model's frame, where the front is the north face.
pub(crate) fn to_model(local: [f64; 3], facing: usize, rot: i32) -> [f64; 3] {
    let (y, x) = turns(facing, rot);
    let mut p = [local[0] - 0.5, local[1] - 0.5, local[2] - 0.5];
    for _ in 0..y {
        p = unturn_y(p);
    }
    for _ in 0..x {
        p = unturn_x(p);
    }
    [p[0] + 0.5, p[1] + 0.5, p[2] + 0.5]
}

/// A model point back into the block's frame.
#[allow(dead_code)]
pub(crate) fn from_model(model: [f64; 3], facing: usize, rot: i32) -> [f64; 3] {
    let (y, x) = turns(facing, rot);
    let mut p = [model[0] - 0.5, model[1] - 0.5, model[2] - 0.5];
    for _ in 0..x {
        p = turn_x(p);
    }
    for _ in 0..y {
        p = turn_y(p);
    }
    [p[0] + 0.5, p[1] + 0.5, p[2] + 0.5]
}

/// getDrawerSlot: the slot under a front-local point (u from the viewer's left, v from the bottom).
pub(crate) fn slot_at_uv(kind: Kind, u: f64, v: f64) -> usize {
    if kind == Kind::Compacting {
        return if v > 0.5 { 0 } else if u < 0.5 { 1 } else { 2 };
    }
    match kind.drawer_count() {
        1 => 0,
        2 => usize::from(v <= 0.5),
        _ => {
            let top = v > 0.5;
            if u < 0.5 { if top { 0 } else { 1 } } else if top { 2 } else { 3 }
        }
    }
}

/// The slot hit at world point `point` on the block at `pos`.
pub(crate) fn slot_for_hit(kind: Kind, facing: usize, rot: i32, pos: Pos, point: [f64; 3]) -> usize {
    let local = [point[0] - f64::from(pos[0]), point[1] - f64::from(pos[1]), point[2] - f64::from(pos[2])];
    let m = to_model(local, facing, rot);
    slot_at_uv(kind, 1.0 - m[0], m[1])
}

/// DrawerOrientation.forEntity: the front faces the placer; looking steeply up or down, it faces down or up.
pub(crate) fn placement(yaw: f32, pitch: f32) -> (usize, i32) {
    let quadrant = (((yaw * 4.0 / 360.0) + 0.5).floor() as i32) & 3;
    let horizontal = match quadrant {
        0 => 2,
        1 => 5,
        2 => 3,
        _ => 4,
    };
    if pitch < -65.0 {
        return (0, (4 - quadrant) % 4);
    }
    if pitch > 65.0 {
        return (1, (2 - quadrant + 4) % 4);
    }
    (horizontal, 0)
}

// ---- Reading and writing a drawer in the level

pub(crate) struct At {
    pub level: LevelRef,
    pub pos: Pos,
    pub entity: BlockEntityRef,
    pub block: String,
    pub state: BlockState,
    pub kind: Kind,
}

pub(crate) fn at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<(At, Drawer)> {
    let state = level.block_state(host, pos)?;
    let block = state_name(host, state);
    let kind = Kind::of(&block)?;
    let entity = host.block_entity(level, pos)?;
    let nbt = entity.data(host).unwrap_or_default();
    let d = Drawer::load(kind, &nbt);
    Some((At { level, pos, entity, block, state, kind }, d))
}

/// Writes `after` back if it differs from `before`, then what follows from it: the client's copy, the state's
/// overlay and compacting front, and the redstone neighbours.
pub(crate) fn store(host: &mut dyn ServerHost, at: &At, before: &Drawer, after: &Drawer) {
    if before == after {
        return;
    }
    if before.upgrades != after.upgrades {
        crate::screens::write_upgrade_slots(host, at.entity, after);
    }
    let _ = at.entity.merge_data(host, after.save());
    let _ = at.entity.set_changed(host);
    let _ = at.entity.sync(host);
    update_state(host, at, after);
    if before.redstone_type().is_some() || after.redstone_type().is_some() {
        let state = at.level.block_state(&*host, at.pos).unwrap_or(at.state);
        let _ = at.level.update_neighbors(host, at.pos, state, NeighbourUpdate::Neighbours);
        let _ = at.level.update_neighbors(host, [at.pos[0], at.pos[1] - 1, at.pos[2]], state, NeighbourUpdate::Neighbours);
    }
}

/// The state's `upgrade` (the highest storage upgrade's overlay, unless retrimmed to hide it) and, for the
/// compacting drawer, `front` and `ind` (BlockCompDrawers.getIcon).
pub(crate) fn update_state(host: &mut dyn ServerHost, at: &At, d: &Drawer) {
    let level = d.max_storage_level();
    let upgrade = if level > 1 && config::render_storage_upgrades() && !d.hide_upgrade {
        STORAGE_NAMES[level as usize]
    } else {
        "none"
    };
    let flags = BlockUpdateFlags::from_bits_retain(2);
    let set = |host: &mut dyn ServerHost, k: &str, v: &str| {
        if state_property(&*host, at.level.block_state(&*host, at.pos).unwrap_or(at.state), k).as_deref() != Some(v) {
            let _ = at.level.set_block_property(host, at.pos, k, v, flags);
        }
    };
    set(host, "upgrade", upgrade);
    if at.kind == Kind::Compacting {
        let front = if d.enabled(2) && d.stack_size(2) > 0 {
            "2"
        } else if d.enabled(1) && d.stack_size(1) > 0 {
            "1"
        } else {
            "0"
        };
        let ind = match d.status_level() {
            0 => "off".to_owned(),
            lvl => {
                let max = d.max_capacity(0);
                let p = if lvl == 1 {
                    if max > 0 && d.remaining(0) == 0 { 6 } else { 0 }
                } else if max > 0 {
                    ((d.count(0) as f32 / max as f32 * 6.99) as i32).clamp(0, 6)
                } else {
                    0
                };
                p.to_string()
            }
        };
        set(host, "front", front);
        set(host, "ind", &ind);
    }
}

// ---- Placing

/// setPlacedBy (ItemDrawers.placeBlockAt, BlockDrawers.onBlockPlacedBy): the block's capacity, a taped drawer's
/// contents from its item, the item's custom name.
pub(crate) fn placed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, stack: Option<&ItemStack>) {
    let Some((at, before)) = at(&*host, level, pos) else { return };
    let mut d = Drawer::new(at.kind, config::base_storage(at.kind));
    if let Some(s) = stack {
        if let Some(tile) = custom_data(s).as_ref().and_then(|c| get_c(c, "tile").cloned()) {
            d = Drawer::load(at.kind, &tile);
            d.cap = config::base_storage(at.kind);
        }
        if let Some(c) = custom_data(s).as_ref() {
            // Framed drawers' materials (ItemCustomDrawers).
            for (k, slot) in [("MatS", 0), ("MatF", 1), ("MatT", 2)] {
                let m = get_c(c, k).and_then(stack_from_nbt).and_then(|m| with_count(&m, 1));
                match slot {
                    0 if m.is_some() => d.mat_side = m,
                    1 if m.is_some() => d.mat_front = m,
                    2 if m.is_some() => d.mat_trim = m,
                    _ => {}
                }
            }
        }
        if let Some(name) = custom_name(s) {
            d.custom_name = Some(name);
        }
    }
    d.taped = false;
    crate::network::invalidate();
    store(host, &at, &before, &d);
    update_state(host, &at, &d);
}

fn custom_name(s: &ItemStack) -> Option<String> {
    let c = s.components()?;
    match c.as_nbt().get(&java("minecraft:custom_name")) {
        Some(Tag::String(t)) => Some(t.to_string_lossy().to_string()),
        Some(Tag::Compound(t)) => get_s(t, "text"),
        _ => None,
    }
}

// ---- Right click (onBlockActivated)

/// What the held item is to a drawer.
fn upgrade_of(id: &str) -> bool {
    Upgrade::of(id).is_some()
}

pub(crate) fn is_trim_item(id: &str) -> bool {
    id.starts_with("storagedrawers:") && id.ends_with("_trim") && !id.contains("framed")
}

pub(crate) fn use_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let player = host.player(click.player)?;
    let level = player.level(&*host)?;
    let (at, before) = at(&*host, level, click.pos)?;
    let mut d = before.clone();
    if !crate::security::has_access(&d, click.player) {
        return Some(InteractionResult::Pass);
    }
    let held = click.stack.cloned().filter(|s| s.count() > 0);
    let held_id = held.as_ref().map(stack_id).unwrap_or_default();
    let sneak = sneaking(&*host, player);
    let creative = creative(&*host, player);
    let face = face_of_normal(click.hit.face);
    let (facing, rot) = orientation(&*host, at.state);
    if let Some(item) = &held {
        if is_trim_item(&held_id) && sneak {
            if !retrim(host, &at, &mut d, &held_id) {
                return Some(InteractionResult::Pass);
            }
            if !creative {
                consume_held(host, player, click.hand, 1);
            }
            return Some(InteractionResult::Success);
        }
        if upgrade_of(&held_id) {
            if !d.add_upgrade(item) {
                let _ = player.tell(host, tr("storagedrawers.msg.maxUpgrades", vec![], None));
                return Some(InteractionResult::Pass);
            }
            store(host, &at, &before, &d);
            if !creative {
                consume_held(host, player, click.hand, 1);
            }
            return Some(InteractionResult::Success);
        }
        if let Some(r) = use_key(host, &at, &mut d, &before, click.player, &held_id, face, facing, rot, click.hit.point) {
            return Some(r);
        }
    } else if sneak {
        if d.taped {
            d.taped = false;
            store(host, &at, &before, &d);
            return Some(InteractionResult::Success);
        } else if config::drawer_ui() {
            let _ = player.open_menu(host, at.entity);
            return Some(InteractionResult::Success);
        }
    }
    if facing != face || d.taped {
        return Some(InteractionResult::Pass);
    }
    let slot = slot_for_hit(at.kind, facing, rot, at.pos, click.hit.point);
    if slot >= d.slots.len() {
        return Some(InteractionResult::Success);
    }
    interact_put(host, &at, &mut d, slot, player, click.hand);
    store(host, &at, &before, &d);
    Some(InteractionResult::Success)
}

/// useKey: the lock, shroud, quantify and personal keys (the tape is the item's own use).
#[allow(clippy::too_many_arguments)]
fn use_key(
    host: &mut dyn ServerHost,
    at: &At,
    d: &mut Drawer,
    before: &Drawer,
    player: u128,
    id: &str,
    face: usize,
    facing: usize,
    rot: i32,
    point: [f64; 3],
) -> Option<InteractionResult> {
    match id {
        "storagedrawers:upgrade_lock" => {
            let locked = d.is_locked(LOCK_POPULATED);
            if locked && face == facing {
                let slot = slot_for_hit(at.kind, facing, rot, at.pos, point);
                if slot < d.slots.len() && d.proto(slot).is_some() && d.count(slot) == 0 {
                    if d.kind == Kind::Compacting {
                        d.clear_comp();
                    } else {
                        d.slots[slot] = Slot::default();
                    }
                    store(host, at, before, d);
                    return Some(InteractionResult::Success);
                }
            }
            d.lock = if locked { 0 } else { LOCK_POPULATED | LOCK_EMPTY };
        }
        "storagedrawers:shroud_key" => d.shrouded = !d.shrouded,
        "storagedrawers:quantify_key" => d.quantified = !d.quantified,
        "storagedrawers:personal_key" => {
            if d.owner.is_none() {
                d.owner = Some(player);
            } else if d.owner == Some(player) {
                d.owner = None;
            } else {
                return Some(InteractionResult::Pass);
            }
        }
        _ => return None,
    }
    store(host, at, before, d);
    Some(InteractionResult::Success)
}

/// retrimBlock: a sneaking use with a trim of another wood turns the drawer into that wood's (same type, same
/// contents); the same wood hides the upgrade overlay.
fn retrim(host: &mut dyn ServerHost, at: &At, d: &mut Drawer, trim_id: &str) -> bool {
    let Kind::Standard { framed: false, .. } = at.kind else { return false };
    let Some(wood) = trim_id.strip_prefix("storagedrawers:").and_then(|p| p.strip_suffix("_trim")) else { return false };
    let Some(ty) = type_of(&at.block) else { return false };
    let new_block = format!("storagedrawers:{wood}_{ty}");
    if new_block == at.block {
        if d.hide_upgrade {
            return false;
        }
        let before = d.clone();
        d.hide_upgrade = true;
        store(host, at, &before, d);
        return true;
    }
    let Some(text) = host.block_state_string(at.state) else { return false };
    let props = text.split_once('[').map_or(String::new(), |(_, p)| format!("[{p}"));
    let Some(new_state) = host.block_state_id(&format!("{new_block}{props}")) else { return false };
    let saved = d.save();
    // The new block's entity takes the old one's contents (createNewTileEntity + readFromNBT).
    with_state(|s| s.retrimming.insert((at.level, at.pos), saved.clone()));
    let flags = BlockUpdateFlags::from_bits_retain(3);
    if at.level.set_block(host, at.pos, new_state, flags).is_err() {
        with_state(|s| s.retrimming.remove(&(at.level, at.pos)));
        return false;
    }
    with_state(|s| s.retrimming.remove(&(at.level, at.pos)));
    if let Some(entity) = host.block_entity(at.level, at.pos) {
        let _ = entity.merge_data(host, saved);
        let _ = entity.sync(host);
    }
    true
}

/// interactPutItemsIntoSlot: the held stack, or every matching stack of the inventory on a second click within
/// 10 ticks by the same player.
fn interact_put(host: &mut dyn ServerHost, at: &At, d: &mut Drawer, slot: usize, player: PlayerRef, hand: Hand) {
    let now = at.level.game_time(&*host).unwrap_or(0);
    let key = (at.level, at.pos);
    let double = with_state(|s| s.last_click.get(&key).is_some_and(|(t, p)| now - *t < 10 && *p == player.uuid()));
    with_state(|s| s.last_click.insert(key, (now, player.uuid())));
    if double {
        if d.is_empty(slot) {
            return;
        }
        for i in 0..36 {
            let place = ItemPlace::PlayerSlot { player: player.uuid(), slot: i };
            put_from_place(host, d, slot, &place);
        }
    } else {
        let place = held_place(&*host, player, hand);
        put_from_place(host, d, slot, &place);
    }
}

/// putItemsIntoSlot from one inventory place: as many as fit (all with a void upgrade).
pub(crate) fn put_from_place(host: &mut dyn ServerHost, d: &mut Drawer, slot: usize, place: &ItemPlace) -> i32 {
    let Some(res) = place.resource(host) else { return 0 };
    let have = place.amount(host) as i32;
    if have <= 0 {
        return 0;
    }
    let stack = res.as_stack().clone();
    let n = put_items(d, slot, &stack, have, &mut |s| compacting::tiers(&*host, s));
    if n <= 0 {
        return 0;
    }
    let taken = host.transaction(|host, tx| Ok::<u32, ()>(place.extract(host, tx, &res, n as u32).unwrap_or(0))).unwrap_or(0) as i32;
    if taken < n {
        // Put back what the place didn't give.
        let s = d.count(slot);
        d.set_count(slot, s - (n - taken));
    }
    taken
}

/// TileEntityDrawers.putItemsIntoSlot (TileEntityDrawersComp's first): how many of `count` the slot took.
pub(crate) fn put_items(
    d: &mut Drawer,
    slot: usize,
    stack: &ItemStack,
    count: i32,
    tiers: &mut dyn FnMut(&ItemStack) -> Vec<(ItemStack, i32)>,
) -> i32 {
    if slot >= d.slots.len() || !d.enabled(slot) && !(d.kind == Kind::Compacting && d.conv[0] == 0) {
        return 0;
    }
    let mut slot = slot;
    if d.kind == Kind::Compacting {
        if d.conv[0] == 0 {
            if d.is_locked(LOCK_EMPTY) {
                return 0;
            }
            let t = tiers(stack);
            d.populate_comp(&t);
        }
        match (0..3).find(|i| d.proto(*i).is_some_and(|p| same(p, stack))) {
            Some(i) => slot = i,
            None => return 0,
        }
    } else if d.is_empty(slot) {
        if !d.can_store(slot, stack) {
            return 0;
        }
        d.set_item(slot, Some(stack), 0);
    }
    if !d.can_store(slot, stack) {
        return 0;
    }
    let mut added = count;
    if !d.is_void() {
        added = added.min(d.remaining(slot));
    }
    let now = d.count(slot);
    d.set_count(slot, now.saturating_add(added));
    added.max(0)
}

fn consume_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, n: u32) {
    let place = held_place(&*host, player, hand);
    if let Some(res) = place.resource(host) {
        let _ = host.transaction(|host, tx| Ok::<u32, ()>(place.extract(host, tx, &res, n).unwrap_or(0)));
    }
}

// ---- Left click on the front (onBlockClicked, from the client's BlockClickMessage)

pub(crate) fn clicked(host: &mut dyn ServerHost, player: PlayerRef, pos: Pos, face: usize, point: [f64; 3], invert: bool, holding: bool) {
    let Some(level) = player.level(&*host) else { return };
    let Some((at, before)) = at(&*host, level, pos) else { return };
    let (facing, rot) = orientation(&*host, at.state);
    if facing != face {
        return;
    }
    let local = [point[0] - f64::from(pos[0]), point[1] - f64::from(pos[1]), point[2] - f64::from(pos[2])];
    if local.iter().any(|v| !(-0.001..=1.001).contains(v)) {
        return;
    }
    if let Some(eye) = player.entity().eye_position(&*host) {
        let c = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) - 1.0, f64::from(pos[2]) + 0.5];
        let dist = (0..3).map(|i| (eye[i] - c[i]).powi(2)).sum::<f64>();
        if dist > 8.0 * 8.0 {
            return;
        }
    }
    if !crate::security::has_access(&before, player.uuid()) || before.taped {
        return;
    }
    let slot = slot_for_hit(at.kind, facing, rot, pos, point);
    let mut d = before.clone();
    if slot >= d.slots.len() || !d.enabled(slot) || d.is_empty(slot) {
        return;
    }
    // takeItemsFromSlot's hold countdown: 6 ticks, then a little sooner each time, down to every tick.
    let key = (level, pos);
    if holding {
        let go = with_state(|s| {
            let e = s.holding.entry(key).or_insert((6.0, 6));
            e.1 -= 1;
            if e.1 > 0 {
                return false;
            }
            e.0 = (e.0 - 0.2f32).max(1.0);
            e.1 = e.0 as i32;
            true
        });
        if !go {
            return;
        }
    } else {
        with_state(|s| s.holding.insert(key, (6.0, 6)));
    }
    let take_all = sneaking(&*host, player) != invert;
    let amount = if take_all { d.stack_size(slot) } else { 1 };
    let Some(stack) = take(&mut d, slot, amount) else { return };
    store(host, &at, &before, &d);
    // handleItemTransfer: into the inventory (a pop), else dropped in front of the face.
    let total = stack.count();
    let left = give(host, player, stack.clone());
    if left < total {
        let at_c = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        let pitch = ((rand01() - rand01()) * 0.7 + 1.0) * 2.0;
        let _ = level.play_sound(host, "minecraft:entity.item.pickup", at_c, SoundSource::Players, 0.2, pitch, None);
    }
    if left > 0
        && let Some(rest) = with_count(&stack, left)
    {
        let o = step([0, 0, 0], face);
        let _ = level.spawn_item(
            host,
            f64::from(pos[0] + o[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2] + o[2]) + 0.5,
            rest,
            10,
        );
    }
}

fn rand01() -> f32 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static S: AtomicU64 = AtomicU64::new(0x2545_F491_4F6C_DD1D);
    let mut x = S.load(Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    S.store(x, Ordering::Relaxed);
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// getItemsFromSlot + the count taken off: up to `count`, at most a stack.
pub(crate) fn take(d: &mut Drawer, slot: usize, count: i32) -> Option<ItemStack> {
    if d.is_empty(slot) || count <= 0 {
        return None;
    }
    let proto = d.proto(slot)?.clone();
    let n = count.min(d.stack_size(slot)).min(d.count(slot));
    if n <= 0 {
        return None;
    }
    let now = d.count(slot);
    d.set_count(slot, now - n);
    with_count(&proto, n as u32)
}

/// Inventory.addItemStackToInventory: what didn't fit.
pub(crate) fn give(host: &mut dyn ServerHost, player: PlayerRef, stack: ItemStack) -> u32 {
    let res = ItemResource::of(&stack);
    let total = stack.count();
    let uuid = player.uuid();
    let selected = player.selected_slot(&*host).unwrap_or(0) as i32;
    let order: Vec<i32> = [selected, -106].into_iter().chain(0..36).collect();
    let now: Vec<(i32, Option<ItemStack>)> =
        order.iter().map(|s| (*s, (ItemPlace::PlayerSlot { player: uuid, slot: *s }).with_stack(host, |v| v.project()).flatten())).collect();
    let went = host
        .transaction(|host, tx| {
            let mut left = total;
            for pass in 0..2 {
                for (slot, there) in &now {
                    if left == 0 {
                        break;
                    }
                    let fits = match there {
                        Some(s) => pass == 0 && s.is_stackable_with(&stack),
                        None => pass == 1 && *slot != -106,
                    };
                    if fits {
                        left -= (ItemPlace::PlayerSlot { player: uuid, slot: *slot }).insert(host, tx, &res, left).unwrap_or(0).min(left);
                    }
                }
            }
            Ok::<u32, ()>(total - left)
        })
        .unwrap_or(0);
    total - went
}

// ---- Breaking (breakBlock)

/// What a drawer leaving the world drops beside its own item: its upgrades (not creative ones) and its contents,
/// split into stacks (dropAllStacksOfDrawer), unless it is taped (its item keeps them) or vending.
pub(crate) fn removal_drops(nbt: &Compound, kind: Kind) -> Vec<ItemStack> {
    let mut d = Drawer::load(kind, nbt);
    let mut out = Vec::new();
    if d.taped {
        return out;
    }
    for (u, k) in d.upgrades.iter().zip(d.upgrade_kinds.iter()) {
        if let Some(s) = u
            && !matches!(k, Some(Upgrade::Creative(_)))
        {
            out.push(s.clone());
        }
    }
    if d.is_vending() {
        return out;
    }
    let mode = config::drop_mode();
    if mode == "destroy" {
        let max = 4096 / d.slots.len().max(1) as i32;
        for i in 0..d.slots.len() {
            if d.enabled(i) && d.count(i) > max {
                d.set_count(i, max);
            }
        }
    }
    for i in 0..d.slots.len() {
        if !d.enabled(i) {
            continue;
        }
        let mut guard = 0;
        while d.count(i) > 0 && guard < 100_000 {
            guard += 1;
            let size = d.stack_size(i);
            match take(&mut d, i, size) {
                Some(s) => out.push(s),
                None => break,
            }
        }
    }
    out
}

/// getDrops: a taped drawer's item carries its saved contents (`tile`).
pub(crate) fn sealed_item_data(nbt: &Compound, kind: Kind) -> Option<Compound> {
    let d = Drawer::load(kind, nbt);
    if !d.taped {
        // Framed drawers keep their materials on the item either way (BlockDrawersCustom.getMainDrop).
        if kind.framed() {
            let mut c = Compound::new();
            for (k, m) in [("MatS", &d.mat_side), ("MatF", &d.mat_front), ("MatT", &d.mat_trim)] {
                if let Some(s) = m.as_ref().and_then(stack_to_nbt) {
                    c.insert(java(k), Tag::Compound(s));
                }
            }
            return (!c.is_empty()).then_some(c);
        }
        return None;
    }
    let mut c = Compound::new();
    c.insert(java("tile"), Tag::Compound(d.save()));
    if kind.framed() {
        for (k, m) in [("MatS", &d.mat_side), ("MatF", &d.mat_front), ("MatT", &d.mat_trim)] {
            if let Some(s) = m.as_ref().and_then(stack_to_nbt) {
                c.insert(java(k), Tag::Compound(s));
            }
        }
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_round_trip() {
        for facing in 0..6 {
            for rot in 0..4 {
                let p = [0.1, 0.7, 0.3];
                let m = to_model(p, facing, rot);
                let back = from_model(m, facing, rot);
                for i in 0..3 {
                    assert!((back[i] - p[i]).abs() < 1e-9, "{facing} {rot}");
                }
            }
        }
    }

    #[test]
    fn fronts_map_to_north() {
        // The centre of each facing's front face lands on the model's north face (z = 0).
        let centres = [[0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [0.5, 0.5, 0.0], [0.5, 0.5, 1.0], [0.0, 0.5, 0.5], [1.0, 0.5, 0.5]];
        for facing in 0..6 {
            let m = to_model(centres[facing], facing, 0);
            assert!(m[2].abs() < 1e-9, "facing {facing}: {m:?}");
        }
    }

    #[test]
    fn horizontal_slots_match_java() {
        let k4 = Kind::Standard { count: 4, half: false, framed: false };
        // North face (Java direction 2): u = 1 - hitX, v = hitY.
        assert_eq!(slot_for_hit(k4, 2, 0, [0, 0, 0], [0.9, 0.9, 0.0]), 0);
        assert_eq!(slot_for_hit(k4, 2, 0, [0, 0, 0], [0.1, 0.9, 0.0]), 2);
        assert_eq!(slot_for_hit(k4, 2, 0, [0, 0, 0], [0.9, 0.1, 0.0]), 1);
        // East face (5): u = 1 - hitZ.
        assert_eq!(slot_for_hit(k4, 5, 0, [0, 0, 0], [1.0, 0.9, 0.9]), 0);
        // South (3): u = hitX.
        assert_eq!(slot_for_hit(k4, 3, 0, [0, 0, 0], [0.1, 0.9, 1.0]), 0);
        // West (4): u = hitZ.
        assert_eq!(slot_for_hit(k4, 4, 0, [0, 0, 0], [0.0, 0.9, 0.1]), 0);
    }

    #[test]
    fn placement_faces_the_player() {
        assert_eq!(placement(0.0, 0.0), (2, 0));
        assert_eq!(placement(90.0, 0.0), (5, 0));
        assert_eq!(placement(180.0, 0.0), (3, 0));
        assert_eq!(placement(270.0, 0.0), (4, 0));
        assert_eq!(placement(0.0, 80.0).0, 1);
        assert_eq!(placement(0.0, -80.0).0, 0);
    }

    #[test]
    fn kinds() {
        assert_eq!(Kind::of("storagedrawers:oak_full_drawers_2"), Some(Kind::Standard { count: 2, half: false, framed: false }));
        assert_eq!(Kind::of("storagedrawers:dark_oak_half_drawers_4"), Some(Kind::Standard { count: 4, half: true, framed: false }));
        assert_eq!(Kind::of("storagedrawers:framed_full_drawers_1"), Some(Kind::Standard { count: 1, half: false, framed: true }));
        assert_eq!(Kind::of("storagedrawers:compacting_drawers_3"), Some(Kind::Compacting));
        assert_eq!(Kind::of("storagedrawers:oak_trim"), None);
        assert_eq!(wood_of("storagedrawers:dark_oak_full_drawers_1"), Some("dark_oak"));
        assert_eq!(wood_of("storagedrawers:oak_full_drawers_1"), Some("oak"));
    }
}
