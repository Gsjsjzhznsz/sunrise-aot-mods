//! Camouflage, riding and the options' effects: `ElevatorBlockBase`, `ElevatorBlockEntityBase`, `ElevatorHandler` and
//! `TeleportPacket`.

use crate::{Pos, SOUND_CAMOUFLAGE, SOUND_TELEPORT, Shared, config, is_elevator, with_state};
use mod_api::text::TextStyle;
use mod_api::*;

// ---- The held state (`held_id`, the BlockState codec's Name and Properties)

fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// The camouflage as state text (`minecraft:oak_stairs[facing=north]`). An empty compound is none: an update tag only
/// adds keys, so taking it off has to be said.
pub(crate) fn held_text(nbt: &Compound) -> Option<String> {
    let Some(Tag::Compound(held)) = nbt.get(&java("held_id")) else { return None };
    let Some(Tag::String(name)) = held.get(&java("Name")) else { return None };
    let name = name.to_string_lossy();
    if name.is_empty() {
        return None;
    }
    let mut props = Vec::new();
    if let Some(Tag::Compound(p)) = held.get(&java("Properties")) {
        for (k, v) in p {
            if let Tag::String(v) = v {
                props.push(format!("{}={}", k.to_string_lossy(), v.to_string_lossy()));
            }
        }
    }
    // A compound walks in hash order now: the keys go in sorted, as the map they were read from kept them.
    props.sort();
    Some(if props.is_empty() { name } else { format!("{name}[{}]", props.join(",")) })
}

pub(crate) fn split_state(text: &str) -> (&str, Vec<(&str, &str)>) {
    let Some((name, rest)) = text.split_once('[') else { return (text, Vec::new()) };
    let props = rest.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).collect();
    (name, props)
}

pub(crate) fn held_tag(text: Option<&str>) -> Tag {
    let mut held = Compound::new();
    if let Some(text) = text {
        let (name, props) = split_state(text);
        held.insert(java("Name"), Tag::String(java(name)));
        if !props.is_empty() {
            let mut p = Compound::new();
            for (k, v) in props {
                p.insert(java(k), Tag::String(java(v)));
            }
            held.insert(java("Properties"), Tag::Compound(p));
        }
    }
    Tag::Compound(held)
}

/// `heldState.getLightEmission()`: the game's own value for the camouflage's state.
fn emission(host: &dyn Host, text: &str) -> u8 {
    host.block_state_id(text).and_then(|state| host.block_states().light_emission(state)).unwrap_or(0).min(15)
}

/// `BlockUpdateFlags` 3 (`Block.UPDATE_ALL`), as the Java mod's `setBlock(.., 3)`.
fn set_prop(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, key: &str, value: &str) {
    let _ = level.set_block_property(host, pos, key, value, BlockUpdateFlags::from_bits_retain(3));
}

fn is_redstone_block(text: Option<&str>) -> bool {
    text.is_some_and(|t| split_state(t).0 == "minecraft:redstone_block")
}

/// The camouflage's signal and whether there is one, for the hooks that ask without a world.
fn set_camo_flags(shared: &mut Shared, key: (String, Pos), camo: Option<&str>) {
    if is_redstone_block(camo) {
        shared.powered.insert(key.clone());
    } else {
        shared.powered.remove(&key);
    }
    if camo.is_some() {
        shared.camouflaged.insert(key);
    } else {
        shared.camouflaged.remove(&key);
    }
}

fn centre(pos: Pos) -> [f64; 3] {
    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5]
}

fn play(host: &mut dyn ServerHost, level: LevelRef, sound: &str, pos: Pos) {
    let _ = level.play_sound(host, sound, centre(pos), SoundSource::Blocks, 1.0, 1.0, None);
}

// ---- The block entity

/// Each server tick, in the level in place: whether this one gives a signal (a broken one stops ticking, and a block
/// that is no elevator is never asked for its signal), and its shapes once a session (a world from before they were
/// published, or a menu button's change).
pub(crate) fn tick(host: &mut dyn ServerHost, pos: Pos, camo: Option<&str>) {
    let dimension = host.dimension();
    let key = (dimension.to_owned(), pos);
    let (shaped, refit) = with_state(|s| {
        let pending = (s.shaped.contains(&key), s.refit.remove(&key));
        set_camo_flags(s, key, camo);
        pending
    });
    if shaped && !refit {
        return;
    }
    let Some(level) = host.level(dimension) else { return };
    if refit
        && let Some(text) = camo
        && let Some(fitted) = fitted_text(host, level, pos, text)
        && fitted != text
    {
        // `setHeldState` and its `setChanged`: saved, sent, light, signal and shapes again, with no sound.
        store_held(host, level, pos, Some(&fitted));
        apply_camouflage(host, level, pos, Some(&fitted), false);
        return;
    }
    if !shaped {
        publish_shapes(host, level, pos, camo);
    }
}

/// The camouflage `text` fitted to the blocks around `pos` (`updateShape` for each side, as `setChanged` runs it).
fn fitted_text(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: &str) -> Option<String> {
    let state = host.block_state_id(text)?;
    let fitted = level.update_from_neighbour_shapes(host, pos, state).ok()?;
    if fitted == state { Some(text.to_owned()) } else { host.block_state_string(fitted) }
}

// ---- Drawing the camouflage and its particles (`camo.rs`)

// ---- Using the block (`ElevatorBlockBase.useItemOn`)

fn player_of(host: &dyn Host, uuid: u128) -> Option<(PlayerRef, LevelRef)> {
    let player = host.player(uuid)?;
    let level = player.level(host)?;
    Some((player, level))
}

fn block_name(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<String> {
    level.block(host, pos).and_then(|b| b.id(host)).map(str::to_owned)
}

/// The blocks whose render shape is `INVISIBLE` in 26.3 (and the moving piston), which `isValidState` refuses.
const INVISIBLE: [&str; 11] = [
    "minecraft:air", "minecraft:cave_air", "minecraft:void_air", "minecraft:barrier", "minecraft:light",
    "minecraft:structure_void", "minecraft:water", "minecraft:lava", "minecraft:bubble_column", "minecraft:end_portal",
    "minecraft:end_gateway",
];

/// `ElevatorBlockEntityBase.isValidState`: not air or another elevator, of render shape `MODEL` (a furnace or a chest
/// is), and with a collision box.
fn valid_camouflage(host: &dyn Host, level: LevelRef, state: BlockState, pos: Pos) -> bool {
    let Some(text) = host.block_state_string(state) else { return false };
    let name = split_state(&text).0;
    if is_elevator(name) || INVISIBLE.contains(&name) || name == "minecraft:moving_piston" {
        return false;
    }
    !shape(host, level, state, pos, BlockShapeKind::Collision).is_empty()
}

/// `handBlock.getStateForPlacement(new FakeUseContext(player, hand, hit))`: the game's own rule for the held block,
/// with the click and the player's look. `FakeUseContext` puts the block where the click was (`getClickedPos` is the
/// hit's block), so the elevator's own cell is the destination.
fn placed_state(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    item: ItemKey,
    hit: &BlockHit,
    pos: Pos,
) -> Option<BlockState> {
    let block = host.item_block(item)?;
    let face = match hit.face {
        [0, 1, 0] => Direction::Up,
        [0, -1, 0] => Direction::Down,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        _ => Direction::East,
    };
    let rotation = player.entity().rotation(&*host).unwrap_or([0.0, 0.0]);
    let at = BlockPos::new(pos[0], pos[1], pos[2]);
    let mut context = PlacementContext::new(at, face, Some(item));
    context.hit = hit.point;
    context.inside = hit.inside;
    context.source = PlacementSource::Player { yaw: rotation[0], pitch: rotation[1], sneaking: sneaking(&*host, player) };
    // `BlockPlaceContext(UseOnContext)`: `replaceClicked` is whether the elevator could be replaced, which it can't
    // (`canBeReplaced` is false).
    context.replace_clicked = false;
    level.state_for_placement(host, block, &context).ok().flatten()
}

/// `player.isSecondaryUseActive()`: the shift key as the server last heard it, or the crouching pose.
fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    let entity = player.entity();
    entity.is_shift_key_down(host).unwrap_or(false) || entity.is_crouching(host).unwrap_or(false)
}

/// `ElevatorBlockBase.useItemOn`, on the server: a block in hand becomes the camouflage; otherwise crouching takes the
/// camouflage off, and otherwise the options open. The game asks only when the player isn't sneaking with an item in
/// hand (`isSecondaryUseActive`), so the crouching case is an empty main hand with something in the other.
pub(crate) fn use_item_on(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let (player, level) = player_of(&*host, click.player)?;
    let pos = click.pos;
    let entity = host.block_entity(level, pos)?;
    let camo = entity.data(&*host).as_ref().and_then(held_text);
    if let Some(stack) = click.stack
        && let Some(state) = placed_state(host, level, player, stack.item(), &click.hit, pos)
        && let Some(text) = host.block_state_string(state)
        && camo.as_deref() != Some(text.as_str())
        && valid_camouflage(&*host, level, state, pos)
    {
        set_camouflage(host, level, pos, Some(&text));
        return Some(InteractionResult::SuccessServer);
    }
    if player.entity().is_crouching(&*host).unwrap_or(false) && camo.is_some() {
        set_camouflage(host, level, pos, None);
        return Some(InteractionResult::SuccessServer);
    }
    match player.open_menu(host, entity) {
        Ok(_) => Some(InteractionResult::SuccessServer),
        Err(_) => Some(InteractionResult::Pass),
    }
}

/// An empty hand: the Java mod's `useItemOn` answers it too (vanilla asks `useItemOn` with the empty stack first), so
/// it is the same rule with no block to apply.
pub(crate) fn use_without_item(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    use_item_on(host, click)
}

/// `tile.setCamoAndUpdate`: the camouflage, its light, its signal, then the sound.
/// The held state is fitted to its neighbours first (`setChanged` runs `updateShape` for each side, which fits it).
fn set_camouflage(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: Option<&str>) {
    let fitted = text.map(|t| fitted_text(host, level, pos, t).unwrap_or_else(|| t.to_owned()));
    let text = fitted.as_deref();
    if !store_held(host, level, pos, text) {
        return;
    }
    apply_camouflage(host, level, pos, text, true);
}

/// Writes `held_id` on the elevator's block entity.
fn store_held(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: Option<&str>) -> bool {
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let mut data = entity.data(host).unwrap_or_default();
    data.insert(java("held_id"), held_tag(text));
    entity.replace_data(host, data).is_ok()
}

fn apply_camouflage(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: Option<&str>, sound: bool) {
    // The signal first, then the state change that tells the neighbours to look; a camouflage that swaps one block for
    // another changes no property, so the neighbours are told outright too (`setChanged`'s `updateNeighborsAt`).
    let dimension = host.dimension();
    with_state(|s| set_camo_flags(s, (dimension.to_owned(), pos), text));
    let light = text.map_or(0, |t| emission(&*host, t));
    set_prop(host, level, pos, "light", &light.to_string());
    set_prop(host, level, pos, "camo", if text.is_some() { "true" } else { "false" });
    if let Some(state) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    }
    publish_shapes(host, level, pos, text);
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.sync(host);
    }
    if sound {
        play(host, level, SOUND_CAMOUFLAGE, pos);
    }
}

/// The boxes of `state`'s shape of `kind` at `pos`, block-local.
pub(crate) fn shape(host: &dyn Host, level: LevelRef, state: BlockState, pos: Pos, kind: BlockShapeKind) -> Vec<[f64; 6]> {
    let mut boxes = Vec::new();
    let _ = level.visit_block_shape(host, state, pos, kind, &mut |b| {
        boxes.push(b);
        std::ops::ControlFlow::Continue(())
    });
    boxes
}

/// `getShape` and `getCollisionShape` of a camouflaged elevator are its camouflage's: published on the block entity,
/// which the game saves and sends. None puts the elevator's own full cube back. A block entity that is out of the world
/// (a menu button's) is published at its next tick (`tick`).
pub(crate) fn publish_shapes(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: Option<&str>) -> bool {
    let shapes = text.and_then(|t| host.block_state_id(t)).map(|state| BlockEntityShapes {
        outline: shape(&*host, level, state, pos, BlockShapeKind::Outline),
        collision: shape(&*host, level, state, pos, BlockShapeKind::Collision),
    });
    let Some(entity) = host.block_entity(level, pos) else { return false };
    let done = entity.set_shapes(host, shapes).is_ok();
    with_state(|s| {
        let key = (host.dimension().to_owned(), pos);
        if done { s.shaped.insert(key) } else { s.shaped.remove(&key) }
    });
    done
}

// ---- The options screen's buttons (`ElevatorContainer`'s handlers)

pub(crate) const BUTTON_DIRECTIONAL: i32 = 0;
pub(crate) const BUTTON_ARROW: i32 = 1;
pub(crate) const BUTTON_RESET: i32 = 2;
/// Then one for each of `FACINGS`.
pub(crate) const BUTTON_FACING: i32 = 3;
/// Direction's 2D values: south, west, north, east.
pub(crate) const FACINGS: [&str; 4] = ["south", "west", "north", "east"];

pub(crate) fn menu_button(host: &mut dyn ServerHost, player: u128, pos: Pos, id: i32, cleared: bool) {
    let Some((_, level)) = player_of(host, player) else { return };
    if !block_name(host, level, pos).is_some_and(|b| is_elevator(&b)) {
        return;
    }
    let toggled = |host: &dyn Host, key: &str, default: bool| {
        let now = level.block_property(host, pos, key).map_or(default, |v| v == "true");
        if now { "false" } else { "true" }
    };
    match id {
        BUTTON_DIRECTIONAL => {
            let value = toggled(host, "directional", false);
            set_prop(host, level, pos, "directional", value);
        }
        BUTTON_ARROW => {
            let value = toggled(host, "show_arrow", true);
            set_prop(host, level, pos, "show_arrow", value);
        }
        BUTTON_RESET => {
            if cleared {
                apply_camouflage(host, level, pos, None, true);
            }
        }
        n if (BUTTON_FACING..BUTTON_FACING + 4).contains(&n) => {
            set_prop(host, level, pos, "facing", FACINGS[(n - BUTTON_FACING) as usize]);
        }
        _ => {}
    }
}

// ---- Going up and down (`ElevatorHandler`, `TeleportPacket`)

fn elevator_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<&str> {
    level.block(host, pos).and_then(|block| block.id(host)).filter(|name| is_elevator(name))
}

/// `ElevatorBlockBase.isValidSpawn` for the elevator at `pos`, for a mob of `kind` (its entity type id): the `mobSpawn`
/// option, then the camouflage's own rule (`BlockStates::is_valid_spawn`, the game's `BlockState.isValidSpawn`). A plain
/// elevator, or a camouflage the API cannot answer for, keeps the game's `default`.
pub(crate) fn valid_spawn_on(host: &dyn Host, level: LevelRef, pos: Pos, kind: &str, default: bool) -> bool {
    if !config::get(host).mob_spawn {
        return false;
    }
    let Some(camo) = host.block_entity(level, pos).and_then(|e| e.data(host)).as_ref().and_then(held_text) else {
        return true;
    };
    let Some(state) = host.block_state_id(&camo) else { return true };
    host.block_states().is_valid_spawn(state, kind).unwrap_or(default)
}

/// Whether block-relative `boxes` cover the whole block.
fn full_cube(boxes: &[[f64; 6]]) -> bool {
    boxes.iter().any(|b| b[0] <= 0.0 && b[1] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[4] >= 1.0 && b[5] >= 1.0)
}

/// `TeleportPacket.isValidPos`: what stands above an elevator mustn't be suffocating (`BlockState.isSuffocating`). An
/// elevator above suffocates when its collision shape (its camouflage's) is a full cube, whatever the camouflage is made
/// of: Java keeps the default rule and asks `isCollisionShapeFullBlock` of the held state. Any other block answers as
/// the game does; shapes decide the few states whose answer needs a position.
fn valid_pos(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    let above = [pos[0], pos[1] + 1, pos[2]];
    let Some(state) = level.block_state(host, above) else { return true };
    let full = || full_cube(&shape(host, level, state, above, BlockShapeKind::Collision));
    if elevator_at(host, level, above).is_some() {
        return !full();
    }
    !host.block_states().is_suffocating(state).unwrap_or_else(full)
}

fn colour(block: &str) -> &str {
    block.strip_prefix(crate::PREFIX).unwrap_or("")
}

/// The y of the first elevator `matches` accepts going `step` (1 up, -1 down) from `from_y`, within `range` blocks and
/// the world's band; `None` past them.
pub(crate) fn next_elevator_y(from_y: i32, step: i32, range: i32, mut matches: impl FnMut(i32) -> bool) -> Option<i32> {
    let step = step.signum();
    if step == 0 {
        return None;
    }
    let mut y = i64::from(from_y);
    for _ in 0..range.max(0) {
        y += i64::from(step);
        if !(-2048..=4096).contains(&y) {
            return None;
        }
        if matches(y as i32) {
            return Some(y as i32);
        }
    }
    None
}

/// The elevator a ride from `from` goes to: the next one in range, of the same colour when the option asks, with room
/// to stand.
fn destination(host: &dyn Host, level: LevelRef, from: Pos, step: i32) -> Option<Pos> {
    let from_block = elevator_at(host, level, from)?;
    let config = config::get(host);
    let y = next_elevator_y(from[1], step, config.range, |y| {
        let to = [from[0], y, from[2]];
        elevator_at(host, level, to).is_some_and(|to_block| {
            valid_pos(host, level, to) && (!config.same_color || colour(from_block) == colour(to_block))
        })
    })?;
    Some([from[0], y, from[2]])
}

/// `ElevatorHandler.handleInput`, each client tick: a key's press, not its hold. The client names the elevator it
/// stands on and the direction; the server does the rest.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    let playing = host.playing() && host.local_player().is_some();
    let (sneak_press, jump_press) = with_state(|s| {
        let sneak = playing && held(host, &mut s.sneak_key, "key.sneak");
        let jump = playing && held(host, &mut s.jump_key, "key.jump");
        let pressed = (sneak && !s.last_sneak, jump && !s.last_jump);
        s.last_sneak = sneak;
        s.last_jump = jump;
        pressed
    });
    for (pressed, step) in [(sneak_press, -1), (jump_press, 1)] {
        if !pressed {
            continue;
        }
        let Some(from) = origin_elevator(host) else { return };
        if let Some(token) = crate::TELEPORT.get() {
            let message = crate::Teleport { x: from[0], y: from[1], z: from[2], step };
            let _ = token.send(host, &message);
        }
    }
}

/// Whether a vanilla key mapping is held (`KeyMapping.isDown`), resolving its handle once and again when the client
/// that gave it is replaced.
fn held(host: &dyn ClientHost, cached: &mut Option<VanillaKeyMappingRef>, name: &str) -> bool {
    if cached.is_none() {
        *cached = host.vanilla_key_mapping(name).ok();
    }
    let Some(mapping) = *cached else { return false };
    match mapping.is_down(host) {
        Ok(down) => down,
        Err(MappingError::Stale) => {
            *cached = None;
            false
        }
        Err(_) => false,
    }
}

/// The elevator under the player, within `activationRange` blocks.
fn origin_elevator(host: &dyn ClientHost) -> Option<Pos> {
    let player = host.local_player()?;
    let at = player.entity().position(host)?;
    let level = host.level(host.dimension())?;
    let mut pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    for _ in 0..config::get(host).activation_range {
        if elevator_at(host, level, pos).is_some() {
            return Some(pos);
        }
        pos[1] -= 1;
    }
    None
}

/// Whether a client's origin is one it may ride from: near its player (by blocks, in i64 so far-off numbers can't
/// overflow).
pub(crate) fn origin_near(at: [f64; 3], from: Pos, activation_range: i32) -> bool {
    let at = at.map(|v| if v.is_finite() { v.floor() as i64 } else { i64::MAX / 4 });
    let distance: i64 = (0..3).map(|i| (at[i] - i64::from(from[i])).abs()).sum();
    distance <= i64::from(activation_range)
}

/// `getPlayerExperienceProgress`: `Math.round(experienceProgress * getXpNeededForNextLevel())`.
pub(crate) fn progress_points(level: i32, progress: f32) -> i64 {
    let needed = if level >= 30 {
        112 + (level - 30) * 9
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    };
    (f64::from(progress) * f64::from(needed)).round() as i64
}

/// A player's message: `TeleportPacket.isBadTeleportPacket`, then `handle`. The client names its origin and a
/// direction; the server checks the origin and finds the destination itself.
pub(crate) fn from_client(host: &mut dyn ServerHost, uuid: u128, message: &crate::Teleport) {
    teleport(host, uuid, [message.x, message.y, message.z], message.step.signum());
}

fn teleport(host: &mut dyn ServerHost, uuid: u128, from: Pos, step: i32) {
    let Some((player, level)) = player_of(host, uuid) else { return };
    let entity = player.entity();
    if LivingRef::new(entity).health(host).unwrap_or(0.0) <= 0.0 || player.is_spectator(host).unwrap_or(true) {
        return;
    }
    let config = config::get(host);
    let Some(at) = entity.position(host) else { return };
    if step == 0 || !origin_near(at, from, config.activation_range) || !valid_pos(host, level, from) {
        return;
    }
    let Some(to) = destination(host, level, from, step) else { return };
    // XP: `getPlayerExperienceProgress(player) - xpCost < 0 && experienceLevel <= 0` refuses, else
    // `giveExperiencePoints(-xpCost)`.
    if config.use_xp && !player.is_creative(&*host).unwrap_or(false) {
        let cost = config.xp_points;
        let (progress, levels) = player.experience(&*host).map_or((0, 0), |x| (progress_points(x.level, x.progress), i64::from(x.level)));
        if progress - i64::from(cost) < 0 && levels <= 0 {
            let mut style = TextStyle::default();
            style.color = Some("red".to_owned());
            let line = Text::translate("elevatorid.message.missing_xp", Vec::new()).with_style(style);
            let _ = player.action_bar(host, line);
            return;
        }
        player.give_experience_points(host, -cost);
    }
    let (x, z) = if config.precision_target {
        (f64::from(to[0]) + 0.5, f64::from(to[2]) + 0.5)
    } else {
        (at[0], at[2])
    };
    // `getBlockSupportShape(..).max(Y)`: the top of what the player stands on, the camouflage's when there is one (its
    // shapes are published on the block entity).
    let top = level
        .block_state(&*host, to)
        .map(|state| shape(&*host, level, state, to, BlockShapeKind::Collision))
        .map_or(1.0, |boxes| boxes.iter().map(|b| b[4]).fold(0.0, f64::max));
    let y = f64::from(to[1]) + top.max(0.0);
    let directional = level.block_property(host, to, "directional") == Some("true");
    let rotation = entity.rotation(host).unwrap_or([0.0, 0.0]);
    let yaw = if directional {
        match level.block_property(host, to, "facing") {
            Some("south") => 0.0,
            Some("west") => 90.0,
            Some("east") => -90.0,
            _ => 180.0,
        }
    } else {
        rotation[0]
    };
    let reset = if directional { config.reset_pitch_directional } else { config.reset_pitch_normal };
    let pitch = if reset { 0.0 } else { rotation[1] };
    if entity.teleport_to(host, [x, y, z], Some([yaw, pitch])) {
        // `setDeltaMovement(getDeltaMovement().multiply(1, 0, 1))`.
        if let Some(v) = entity.delta_movement(&*host)
            && entity.set_delta_movement(host, [v[0], 0.0, v[2]]).is_ok()
        {
            let _ = entity.sync_velocity(host);
        }
        play(host, level, SOUND_TELEPORT, to);
    }
}

#[cfg(test)]
mod tests {
    use super::{next_elevator_y, origin_near, progress_points, split_state};

    #[test]
    fn dye_map_colours_match_the_declarations() {
        assert_eq!(crate::dye_map_color("elevatorid:elevator_white[camo=false]"), Some(8));
        assert_eq!(crate::dye_map_color("elevatorid:elevator_orange"), Some(15));
        assert_eq!(crate::dye_map_color("elevatorid:elevator_black"), Some(29));
        assert_eq!(crate::dye_map_color("minecraft:stone"), None);
    }

    #[test]
    fn experience_progress_is_in_points() {
        assert_eq!(progress_points(0, 0.5), 4);
        assert_eq!(progress_points(0, 0.0), 0);
        assert_eq!(progress_points(20, 0.5), 31);
        assert_eq!(progress_points(31, 1.0), 121);
    }

    #[test]
    fn the_next_elevator_in_range_is_taken() {
        let at = |y| [0, 5, 9, 20].contains(&y);
        assert_eq!(next_elevator_y(0, 1, 384, at), Some(5));
        assert_eq!(next_elevator_y(20, -1, 384, at), Some(9));
        assert_eq!(next_elevator_y(0, -1, 384, at), None);
        assert_eq!(next_elevator_y(0, 15, 384, at), Some(5));
        assert_eq!(next_elevator_y(10, 1, 384, |y| y == 500), None);
        assert_eq!(next_elevator_y(i32::MAX, 1, i32::MAX, |_| true), None);
    }

    #[test]
    fn far_origins_are_refused() {
        assert!(origin_near([0.5, 64.0, 0.5], [0, 63, 0], 6));
        assert!(!origin_near([0.5, 64.0, 0.5], [0, 50, 0], 6));
        assert!(!origin_near([f64::NAN, 64.0, 0.5], [0, 63, 0], 6));
        assert!(!origin_near([0.5, 64.0, 0.5], [i32::MIN, i32::MIN, i32::MIN], 6));
    }

    #[test]
    fn states_split() {
        assert_eq!(split_state("minecraft:stone"), ("minecraft:stone", vec![]));
        assert_eq!(split_state("a:b[x=1,y=2]"), ("a:b", vec![("x", "1"), ("y", "2")]));
    }
}
