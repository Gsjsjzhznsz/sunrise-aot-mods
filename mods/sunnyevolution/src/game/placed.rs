//! The placed item (11 "Placed item", 13 key P, 14): the held stack set down on the face of a block (up to four
//! stacks), taking, turning and tool mode, the click and collision boxes the block entity publishes, the drops on
//! removal (Q55), and the look (item-frame style on the face). Rules: `logic::placed`.

use super::util::*;
use crate::logic::placed::{self as rules, Entry, Placed};
use crate::logic::Dir;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub(crate) const BLOCK: &str = "sunnyevolution:placed_item";
const CHANNEL: &str = "sunnyevolution:place_item";
const KEY: &str = "place_item";
const LINKER: &str = "sunnyevolution:node_linker";
const ROTATE: &str = "minecraft:entity.item_frame.rotate_item";

pub(crate) struct PlacedPart;
struct PlaceIn;

pub(crate) fn register(r: &mut dyn Registrar) {
    let t = r.block_entity_type("placed_item").blocks(&[BLOCK]).build();
    r.block_entity_part(&t, PlacedPart).expect("placed item block entity");
    r.register_key_mapping(KeyRegistration::new(KEY, "key.keyboard.p").label("key.sunnyevolution.place_item")
        .category("key.categories.sunnyevolution").context(KeyConflictContext::InGame));
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(CHANNEL.into()), Arc::new(PlaceIn));
}

/// Client tick: the P key sends a place request.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    // The key handle is kept after the first resolve (perf budget).
    static HANDLE: KeyHandle = KeyHandle::new(None);
    let pressed = key_clicked(&HANDLE, host, KEY);
    if pressed && host.observed_screen_id().is_none() {
        let _ = host.send_payload_to_server(&PayloadId(CHANNEL.into()), PayloadBytes(vec![1]));
    }
}

impl IPayloadHandler for PlaceIn {
    fn handle(&self, _payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        place(host, uuid);
        Ok(())
    }
}

// ---- The saved state -----------------------------------------------------------------------------------------------------

fn support_of(host: &dyn Host, state: BlockState) -> Dir {
    host.block_state_string(state).and_then(|s| s.split("support=").nth(1).map(|f| f.split([',', ']']).next().unwrap_or("").to_owned()))
        .and_then(|s| Dir::from_name(&s)).unwrap_or(Dir::Down)
}

fn entry_of(host: &dyn Host, s: &ItemStack, turn: u8) -> Entry {
    Entry {
        key: format!("{:?}|{:?}", s.item(), s.components().map(|c| c.as_nbt().clone())),
        count: s.count(),
        max: host.max_stack_size(s.item()).unwrap_or(64).max(1),
        block: host.item_block(s.item()).is_some(),
        tool: host.max_damage(s.item()).unwrap_or(0) > 0,
        turn,
    }
}

/// The stacks and the rules' view of them.
fn read(host: &dyn Host, nbt: &Compound, support: Dir) -> (Vec<ItemStack>, Placed) {
    let mut stacks = Vec::new();
    let mut entries = Vec::new();
    if let Some(Tag::List(l)) = nbt.get(&j("stacks")) {
        for t in l.iter() {
            let Tag::Compound(c) = t else { continue };
            if let Some(s) = ItemStack::from_nbt(host, c) {
                entries.push(entry_of(host, &s, get_i(c, "turn", 0).clamp(0, 15) as u8));
                stacks.push(s);
            }
        }
    }
    let placed = Placed { support, stacks: entries, tool_mode: get_b(nbt, "tool") };
    (stacks, placed)
}

fn write(host: &dyn Host, stacks: &[ItemStack], placed: &Placed) -> Compound {
    let list: Vec<Tag> = stacks.iter().zip(&placed.stacks).filter_map(|(s, e)| {
        let mut c = s.to_nbt(host)?;
        set_i(&mut c, "turn", i32::from(e.turn));
        Some(Tag::Compound(c))
    }).collect();
    let mut c = Compound::new();
    c.insert(j("stacks"), Tag::List(list.into()));
    set_b(&mut c, "tool", placed.tool_mode);
    c
}

/// The stacks after the rules changed counts or order: each entry's count applied to the stack with its key.
fn apply(stacks: &[ItemStack], incoming: Option<&ItemStack>, placed: &Placed, keys: &[String]) -> Vec<ItemStack> {
    placed.stacks.iter().enumerate().filter_map(|(i, e)| {
        let base = keys.iter().position(|k| *k == e.key).and_then(|k| stacks.get(k)).or(incoming).or_else(|| stacks.get(i))?;
        with_count(base, e.count)
    }).collect()
}

/// Save, publish the shapes, and tell the clients.
fn commit(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], stacks: &[ItemStack], placed: &Placed) {
    let Some(e) = host.block_entity(level, at) else { return };
    let data = write(&*host, stacks, placed);
    remember(at, &data, stacks);
    let _ = e.merge_data(host, data);
    let (boxes, plate) = placed.boxes();
    let mut outline = boxes;
    outline.push(plate);
    let _ = e.set_shapes(host, Some(BlockEntityShapes { outline, collision: vec![placed.collision()] }));
    sync_at(host, at);
}

fn remove_block(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) {
    quiet(at);
    if let Some(air) = host.block_state_id("minecraft:air") {
        let _ = level.set_block(host, at, air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
    }
    unquiet(at);
}

/// Removals whose stacks are already dealt with (taken, or a creative player's break).
static QUIET: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());

fn quiet(at: [i32; 3]) {
    let mut q = QUIET.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() > 256 {
        q.clear();
    }
    q.push(at);
}

fn unquiet(at: [i32; 3]) -> bool {
    let mut q = QUIET.lock().unwrap_or_else(|e| e.into_inner());
    let n = q.len();
    q.retain(|p| *p != at);
    q.len() != n
}

/// The decoded stacks of each placed item, by position and saved list: the removal hook has no host to decode them
/// with (an explosion, a piston or a command still drops them, Q55).
static STACKS: Mutex<Option<HashMap<[i32; 3], (Tag, Vec<ItemStack>)>>> = Mutex::new(None);

fn remember(at: [i32; 3], nbt: &Compound, stacks: &[ItemStack]) {
    let tag = nbt.get(&j("stacks")).cloned().unwrap_or(Tag::List(Vec::new().into()));
    let mut g = STACKS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() > 8192 {
        map.clear();
    }
    map.insert(at, (tag, stacks.to_vec()));
}

/// Whether the stacks of `nbt` are remembered at `at`, without copying them.
fn is_remembered(at: [i32; 3], nbt: &Compound) -> bool {
    let Some(tag) = nbt.get(&j("stacks")) else { return false };
    let g = STACKS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().and_then(|m| m.get(&at)).is_some_and(|(t, _)| t == tag)
}

fn remembered(at: [i32; 3], nbt: &Compound) -> Option<Vec<ItemStack>> {
    let tag = nbt.get(&j("stacks"))?;
    let g = STACKS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref()?.get(&at).filter(|(t, _)| t == tag).map(|(_, s)| s.clone())
}

fn give(host: &mut dyn ServerHost, uuid: u128, stack: ItemStack) {
    let Some(pl) = host.player(uuid) else { return };
    if let Ok(Some(rest)) = pl.give_stack(host, stack)
        && let (Some(at), Some(level)) = (pl.entity().position(&*host), pl.level(&*host))
    {
        let _ = level.spawn_item(host, at[0], at[1], at[2], rest, 0);
    }
}

fn face_of(f: BlockFace) -> Dir {
    match f {
        BlockFace::Down => Dir::Down,
        BlockFace::Up => Dir::Up,
        BlockFace::North => Dir::North,
        BlockFace::South => Dir::South,
        BlockFace::West => Dir::West,
        _ => Dir::East,
    }
}

// ---- Placing (key P) ----------------------------------------------------------------------------------------------------

/// The P key (11 "Placing"): the main-hand stack (the off-hand one when the main hand is empty) goes whole onto the
/// looked-at placed item, the one on the hit face, or a new one on the hit face.
fn place(host: &mut dyn ServerHost, uuid: u128) {
    let Some(pl) = host.player(uuid) else { return };
    let Some(level) = pl.level(&*host) else { return };
    let main = main_hand(&*host, pl);
    let (hand, stack) = match main {
        Some(s) => (Hand::Main, s),
        None => {
            let place = ItemPlace::PlayerHand { player: uuid, hand: Hand::Off };
            let Some(s) = place.owned(host) else { return };
            (Hand::Off, s)
        }
    };
    let e = pl.entity();
    let (Some(eye), Some(look)) = (e.eye_position(&*host), e.view_vector(&*host)) else { return };
    let end = [eye[0] + look[0] * 5.0, eye[1] + look[1] * 5.0, eye[2] + look[2] * 5.0];
    let Some(hit) = clip_hit(level, &*host, eye, end, ClipBlock::Outline, ClipFluid::None) else { return };
    if pl.may_use_item_at(&*host, hit.block, hit.face, &stack) != Some(true) {
        return;
    }
    let face = face_of(hit.face);
    let next = arr(pos(hit.block).offset(face));
    for at in [hit.block, next] {
        if super::vault::block_id(&*host, level, pos(at)).as_deref() != Some(BLOCK) {
            continue;
        }
        let Some(nbt) = host.block_entity(level, at).and_then(|b| b.data(&*host)) else { continue };
        let Some(state) = level.block_state(&*host, at) else { continue };
        let (stacks, mut placed) = read(&*host, &nbt, support_of(&*host, state));
        let keys: Vec<String> = placed.stacks.iter().map(|e| e.key.clone()).collect();
        let incoming = entry_of(&*host, &stack, 0);
        if !placed.fits(&incoming) {
            continue;
        }
        if !take_hand(host, uuid, hand, &stack) {
            return;
        }
        placed.add(incoming);
        let all = apply(&stacks, Some(&stack), &placed, &keys);
        commit(host, level, at, &all, &placed);
        return;
    }
    // A new placed item on the hit face, attached to it.
    let air = level.block_state(&*host, next).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
    if !air {
        return;
    }
    let support = face.opposite();
    let Some(state) = host.block_state_id(&format!("{BLOCK}[support={}]", support.name())) else { return };
    if pl.place_canceled(host, next, hit.face, state) != Some(false) {
        return;
    }
    if !take_hand(host, uuid, hand, &stack) {
        return;
    }
    if level.set_block(host, next, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS).is_err() {
        give(host, uuid, stack);
        return;
    }
    let placed = Placed::new(support, entry_of(&*host, &stack, 0));
    commit(host, level, next, &[stack], &placed);
}

fn take_hand(host: &mut dyn ServerHost, uuid: u128, hand: Hand, stack: &ItemStack) -> bool {
    let place = ItemPlace::PlayerHand { player: uuid, hand };
    let res = ItemResource::of(stack);
    let n = stack.count();
    host.transaction(|host, tx| if place.extract(host, tx, &res, n) == Ok(n) { Ok(()) } else { Err(()) }).is_ok()
}

// ---- Use, attack, removal --------------------------------------------------------------------------------------------------

fn rotate_sound(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) {
    let pitch = 0.9 + ((at[0] ^ at[2]).rem_euclid(21)) as f32 / 100.0;
    let _ = level.play_sound(host, ROTATE, centre(pos(at)), SoundSource::Blocks, 1.0, pitch, None);
}

/// Right-click (11 "Use"): a stack goes to the player (the block goes with the last one); the base plate drops every
/// stack at the player's feet; sneaking turns the stack +22.5 degrees; a node linker toggles tool mode.
fn used(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let uuid = click.player;
    let pl = host.player(uuid)?;
    let level = pl.level(&*host)?;
    let at = click.pos;
    let nbt = host.block_entity(level, at)?.data(&*host)?;
    let state = level.block_state(&*host, at)?;
    let (stacks, mut placed) = read(&*host, &nbt, support_of(&*host, state));
    let keys: Vec<String> = placed.stacks.iter().map(|e| e.key.clone()).collect();
    let local = [click.hit.point[0] - at[0] as f64, click.hit.point[1] - at[1] as f64, click.hit.point[2] - at[2] as f64];
    let hit = placed.stack_at(local);
    if click.stack.is_some_and(|s| id_of(&*host, s) == LINKER) {
        if placed.toggle_tool_mode(false) {
            commit(host, level, at, &stacks, &placed);
            rotate_sound(host, level, at);
        }
        return Some(InteractionResult::SuccessServer);
    }
    if sneaking(&*host, pl) {
        if let Some(i) = hit {
            placed.turn(i, 1);
            commit(host, level, at, &stacks, &placed);
            rotate_sound(host, level, at);
        }
        return Some(InteractionResult::SuccessServer);
    }
    match hit {
        Some(i) => {
            placed.take(i);
            let mut rest: Vec<ItemStack> = stacks.clone();
            let taken = rest.remove(i);
            let _ = keys;
            give(host, uuid, taken);
            if placed.stacks.is_empty() {
                remove_block(host, level, at);
            } else {
                commit(host, level, at, &rest, &placed);
            }
        }
        None => {
            let feet = pl.entity().position(&*host)?;
            remove_block(host, level, at);
            for s in stacks {
                let _ = level.spawn_item(host, feet[0], feet[1], feet[2], s, 0);
            }
        }
    }
    Some(InteractionResult::SuccessServer)
}

/// Sneak + left-click (11): a single non-block stack toggles tool mode, otherwise the looked-at stack turns -22.5
/// degrees; the click does not start breaking. True = handled (the click is cancelled).
pub(crate) fn left_click(host: &mut dyn ServerHost, at: [i32; 3]) -> bool {
    let Some(pl) = host.players().acting_player() else { return false };
    if !sneaking(&*host, pl) {
        return false;
    }
    let Some(level) = pl.level(&*host) else { return false };
    if super::vault::block_id(&*host, level, pos(at)).as_deref() != Some(BLOCK) {
        return false;
    }
    let Some(nbt) = host.block_entity(level, at).and_then(|b| b.data(&*host)) else { return false };
    let Some(state) = level.block_state(&*host, at) else { return false };
    let (stacks, mut placed) = read(&*host, &nbt, support_of(&*host, state));
    if !placed.toggle_tool_mode(true) {
        let e = pl.entity();
        let (Some(eye), Some(look)) = (e.eye_position(&*host), e.view_vector(&*host)) else { return true };
        let from = [eye[0] - at[0] as f64, eye[1] - at[1] as f64, eye[2] - at[2] as f64];
        let Some(i) = placed.stack_on_ray(from, look) else { return true };
        placed.turn(i, -1);
    }
    commit(host, level, at, &stacks, &placed);
    rotate_sound(host, level, at);
    true
}

#[mod_api::sunrise_part]
impl BlockPart for PlacedPart {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        used(host, event.click)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        used(host, event.click)
    }

    /// A creative player's break deletes the stacks (1:1); any other removal drops them (Q55).
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        if host.player(event.player).and_then(|p| p.is_creative(&*host)).unwrap_or(false) {
            quiet(event.pos);
        }
        None
    }

    /// Pick-block: a copy (count 1) of the looked-at stack.
    fn clone_item_stack(&self, host: &dyn Host, event: &mut CloneItemStackEvent<'_>) -> Option<ItemStack> {
        let level = host.level(host.dimension())?;
        let at = [event.pos.x, event.pos.y, event.pos.z];
        let nbt = host.block_entity(level, at)?.data(host)?;
        let (stacks, placed) = read(host, &nbt, support_of(host, event.state));
        let e = event.player.entity();
        let (eye, look) = (e.eye_position(host)?, e.view_vector(host)?);
        let i = placed.stack_on_ray([eye[0] - at[0] as f64, eye[1] - at[1] as f64, eye[2] - at[2] as f64], look).unwrap_or(0);
        stacks.get(i).and_then(|s| with_count(s, 1))
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for PlacedPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    /// Keeps the decoded stacks at hand for the removal hook.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // The fields are copied only when the stacks are not remembered yet (perf budget).
        let Some(Some((at, nbt))) = event.subject.with_view(|v| (!is_remembered(v.position(), v.nbt())).then(|| (v.position(), v.nbt().clone())))
        else {
            return;
        };
        let host = event.subject.host();
        let (stacks, _) = read(&*host, &nbt, Dir::Down);
        remember(at, &nbt, &stacks);
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let at = [event.pos.x, event.pos.y, event.pos.z];
        if unquiet(at) {
            return;
        }
        for stack in remembered(at, event.entity.nbt()).unwrap_or_default() {
            let _ = event.effects.drop_slot(Some(stack));
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render(host, event);
    }
}

// ---- The look -------------------------------------------------------------------------------------------------------------

/// What the render decoded for a placed item: read again only when its state or fields change (perf budget: no stack
/// decode, key text or state text per frame).
struct Look {
    state: BlockState,
    nbt: Compound,
    support: Dir,
    stacks: Vec<ItemStack>,
    placed: Placed,
}

static LOOKS: Mutex<Option<HashMap<[i32; 3], Arc<Look>>>> = Mutex::new(None);

fn look_of(host: &dyn ClientHost, at: [i32; 3], state: BlockState, nbt: &Compound) -> Arc<Look> {
    let mut g = LOOKS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(l) = m.get(&at)
        && l.state == state
        && l.nbt == *nbt
    {
        return l.clone();
    }
    let support = support_of(host, state);
    let (stacks, placed) = read(host, nbt, support);
    let l = Arc::new(Look { state, nbt: nbt.clone(), support, stacks, placed });
    if m.len() > 4096 {
        m.clear();
    }
    m.insert(at, l.clone());
    l
}

/// Each stack lies on the attached face like an item in an item frame: normal items flat at 7/16 (14/16 in tool
/// mode), block items as a 3/8 block resting on the face; positions and turns as the rules place them.
fn render(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let look = look_of(host, event.pos, event.state, event.entity.nbt());
    let (support, stacks, placed) = (look.support, &look.stacks, &look.placed);
    let draw = &mut *event.draw;
    draw.level_light();
    let centres = rules::layout(stacks.len());
    for (k, (s, (e, [u, v]))) in stacks.iter().zip(placed.stacks.iter().zip(centres)).enumerate() {
        let big = placed.tool_mode && stacks.len() == 1 && !e.block;
        let lift = if e.block { 3.0 / 16.0 } else { 0.4 / 16.0 };
        let p = rules::to_block(support, u, v, lift);
        draw.push();
        draw.translate([p[0] as f32, p[1] as f32, p[2] as f32]);
        // Turn the item's front (+z) to point away from the face it lies on.
        match support {
            Dir::Down => draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]),
            Dir::Up => draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]),
            Dir::North => {}
            Dir::South => draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]),
            Dir::West => draw.rotate_about([0.0, 1.0, 0.0], 90.0, [0.0; 3]),
            Dir::East => draw.rotate_about([0.0, 1.0, 0.0], -90.0, [0.0; 3]),
        }
        draw.rotate_about([0.0, 0.0, 1.0], -22.5 * f32::from(e.turn), [0.0; 3]);
        let scale = if e.block { 0.75 } else if big { 14.0 / 16.0 } else { 7.0 / 16.0 };
        draw.scale([scale, scale, scale]);
        let _ = draw.item(s, ItemDisplayContext::Fixed, None, k as i32);
        draw.pop();
    }
}
