//! Game-side glue for Bridging Mod: recompute upstream's reach-around target from the acting
//! player's eye ray, then place the held block.
//!
//! Upstream is a client-side assist that intercepts `Minecraft.startUseItem` when the crosshair
//! misses. Here the same click reaches `Hooks::right_click_item` (NeoForge's
//! `PlayerInteractEvent.RightClickItem`, immediately before `Item.use`), so the target and the
//! placement happen on the authoritative side.
//!
//! The target model itself is [`crate::runtime`]; this module only reads the game (block facts,
//! the player's box, the eye ray, the held stack) and writes the result back.

use mod_api::{
    BlockFace, BlockKey, BlockMetadata, BlockState, ClipBlock, ClipFluid, Host, HostBlockStates,
    HostTransaction, InteractionResult, ItemClick, ItemPlace, ItemResource, ItemStack, LevelRef,
    ServerHost, SoundSource, StatType, StateConstraint, Tag,
};

use crate::runtime::{
    Aabb, AxisMode, Block, Face, MIN_BRIDGE_FRACTION, REACH_FALLBACK, SNAP_STRENGTH, Settings,
    View, World, assist_target, is_torch,
};

/// The upstream defaults this slice keeps (see `BridgingConfig`).
const SETTINGS: Settings = Settings {
    min_fraction: MIN_BRIDGE_FRACTION,
    adjacency: true,
    snap: SNAP_STRENGTH,
    axis: AxisMode::Both,
    replace_non_solid: true,
};

/// A player's block interaction range (`Player.blockInteractionRange`, the
/// `minecraft:block_interaction_range` attribute).
const REACH_ATTRIBUTE: &str = "minecraft:block_interaction_range";
/// The item component naming the placed state's properties (vanilla applies it on top of the
/// block's own placement state).
const BLOCK_STATE_COMPONENT: &str = "minecraft:block_state";
/// The item component carrying a block entity's own saved data onto the placed block.
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";

/// The unit view vector of a vanilla look (`Entity.getViewVector`).
fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ]
}

/// The state properties an item's `minecraft:block_state` component names, in the component's
/// own order. Anything but a string value is ignored: the component's codec is a map of property
/// names to serialized values.
fn placement_constraints(tag: Option<&Tag>) -> Vec<(String, String)> {
    let Some(Tag::Compound(entries)) = tag else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|(name, value)| match value {
            Tag::String(text) => Some((name.to_string_lossy(), text.to_string_lossy())),
            _ => None,
        })
        .collect()
}

/// The volume and pitch vanilla plays a place sound at (`BlockItem.place`):
/// `(volume + 1) / 2` and `pitch * 0.8`.
fn place_sound_levels(volume: f32, pitch: f32) -> (f32, f32) {
    ((volume + 1.0) / 2.0, pitch * 0.8)
}

/// A runtime face as the game's `BlockFace`.
const fn block_face(face: Face) -> BlockFace {
    match face {
        Face::Down => BlockFace::Down,
        Face::Up => BlockFace::Up,
        Face::North => BlockFace::North,
        Face::South => BlockFace::South,
        Face::West => BlockFace::West,
        Face::East => BlockFace::East,
    }
}

/// Block reads for the target search: the loaded level's own states.
struct GameWorld<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl World for GameWorld<'_> {
    fn block(&self, pos: [i32; 3]) -> Option<Block> {
        if !self.level.is_loaded(self.host, pos)
            || self.level.in_world_bounds(self.host, pos) != Some(true)
        {
            return None;
        }
        let state = self.level.block_state(self.host, pos)?;
        let states = self.host.block_states();
        let name = states.name(state.block()).ok()?.to_string();
        let replaceable = states.replaceable(state).unwrap_or(false);
        let liquid = self
            .level
            .fluid_state(self.host, pos)
            .is_some_and(|fluid| !fluid.is_empty());
        Some(Block::new(name, replaceable, liquid))
    }
}

/// The state the held item places: its block's default with the item's `minecraft:block_state`
/// component applied. That is the closest shape the SDK supports; vanilla's
/// `getStateForPlacement` from the fake hit has no query here (see the gaps in `notes.md`).
fn placement_state(host: &dyn Host, block: BlockKey, stack: &ItemStack) -> Option<BlockState> {
    let states = host.block_states();
    let default = BlockState::of(&states, block, &[]).ok()?;
    let properties: Vec<StateConstraint> = placement_constraints(
        stack
            .components()
            .and_then(|patch| patch.as_nbt().get(&BLOCK_STATE_COMPONENT.into())),
    )
    .into_iter()
    .map(|(name, value)| StateConstraint::new(name, value))
    .collect();
    if properties.is_empty() {
        return Some(default);
    }
    Some(BlockState::of(&states, block, &properties).unwrap_or(default))
}

/// The `minecraft:block_entity_data` compound of a stack, if it carries one.
fn block_entity_data(stack: &ItemStack) -> Option<&Tag> {
    stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&BLOCK_ENTITY_DATA.into()))
}

/// Vanilla's `server.properties` default for `spawn-protection`, and the permission level that
/// bypasses it (`Commands.LEVEL_ADMINS`).
const VANILLA_SPAWN_PROTECTION: i32 = 16;
const LEVEL_ADMINS: u8 = 2;

/// What the game answers about this player's right to place the assisted block at a
/// destination: the gate vanilla's `ServerLevel.mayInteract` and `Level.isUnobstructed` apply to
/// the player's own `BlockItem.place`, which the SDK's `place_block` write does not repeat.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EditRights {
    may_build: bool,
    may_use_at: bool,
    /// The level's world border as `[min_x, min_z, max_x, max_z]`, checked per destination.
    border: Option<[f64; 4]>,
    dedicated: bool,
    op: bool,
    spawn_protection: i32,
    spawn: Option<[i32; 3]>,
    in_overworld: bool,
    /// An entity other than the placing player shares the destination's volume.
    obstructed: bool,
}

/// Whether the assist may place at `pos`: build permission, the adventure predicate, the world
/// border, a dedicated server's spawn protection, and an unobstructed destination.
fn may_edit(pos: [i32; 3], rights: &EditRights) -> bool {
    rights.may_build
        && rights.may_use_at
        && !rights.obstructed
        && inside_border(pos, rights.border)
        && !spawn_protected(pos, rights)
}

/// `WorldBorder.isWithinBounds`: the block's own x/z against the border's edges.
fn inside_border(pos: [i32; 3], border: Option<[f64; 4]>) -> bool {
    let Some([min_x, min_z, max_x, max_z]) = border else {
        return true;
    };
    let x = f64::from(pos[0]);
    let z = f64::from(pos[2]);
    x >= min_x && x <= max_x && z >= min_z && z <= max_z
}

/// `DedicatedServer.isSpawnProtected`: a non-operator inside a positive `spawn-protection`
/// radius of the Overworld's shared spawn.
fn spawn_protected(pos: [i32; 3], rights: &EditRights) -> bool {
    if !rights.dedicated || rights.op || rights.spawn_protection <= 0 || !rights.in_overworld {
        return false;
    }
    let Some(spawn) = rights.spawn else {
        return false;
    };
    let radius = rights.spawn_protection.max(1);
    (pos[0] - spawn[0]).abs() <= radius && (pos[2] - spawn[2]).abs() <= radius
}

/// `server.properties`'s `spawn-protection`, or vanilla's default when it carries no number.
fn spawn_protection_from(properties: &str) -> i32 {
    properties
        .lines()
        .filter_map(|line| line.trim().split_once('='))
        .find(|(key, _)| key.trim() == "spawn-protection")
        .and_then(|(_, value)| value.trim().parse::<i32>().ok())
        .unwrap_or(VANILLA_SPAWN_PROTECTION)
}

/// Whether a stack's `minecraft:block_entity_data` may be applied to the placed block:
/// `BlockItem.updateCustomBlockEntityTag` only runs for a source with no player or a player
/// that `canUseGameMasterBlocks` (creative plus permission level 2). A plain creative player
/// must not write a command block's payload this way.
const fn block_entity_data_allowed(can_use_game_master: bool) -> bool {
    can_use_game_master
}

/// The player's right to place the assisted block at `pos`: the inputs of [`may_edit`].
/// Unreadable answers refuse, so a stale handle never places.
fn edit_rights(
    host: &dyn ServerHost,
    player: mod_api::PlayerRef,
    level: LevelRef,
    stack: &ItemStack,
    face: BlockFace,
    pos: [i32; 3],
) -> EditRights {
    let dedicated = host.dist() == mod_api::Dist::DedicatedServer;
    let view: &dyn Host = host;
    let obstructed = obstructed(host, level, player, pos);
    EditRights {
        may_build: player.may_build(view).unwrap_or(false),
        may_use_at: player
            .may_use_item_at(view, pos, face, stack)
            .unwrap_or(false),
        border: level.world_border(view),
        dedicated,
        op: player.permission_level(view).unwrap_or(0) >= LEVEL_ADMINS,
        spawn_protection: if dedicated {
            spawn_protection_radius(host)
        } else {
            0
        },
        spawn: level.respawn_data(view).map(|data| data.pos),
        in_overworld: level
            .dimension()
            .id(view)
            .is_some_and(|id| id == "minecraft:overworld"),
        obstructed,
    }
}

/// `Level.isUnobstructed`'s entity half: whether an entity other than the placing player
/// shares the destination block's volume. The placer is excluded, as his own box is where he
/// stands and vanilla lets him place at his feet.
fn obstructed(
    host: &dyn ServerHost,
    level: LevelRef,
    player: mod_api::PlayerRef,
    pos: [i32; 3],
) -> bool {
    let origin = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    let Some(entities) = level.entities_in(host, origin, [1.0, 1.0, 1.0]) else {
        // A level that cannot answer the query has nothing loaded there, and nothing loaded
        // means nothing standing in the cell: the write itself refuses an unloaded position.
        return false;
    };
    let placer = player.entity();
    // The placer's own body is not an obstruction: a player bridges beside himself, and
    // vanilla lets a placement happen at his feet.
    entities.into_iter().any(|entity| {
        entity != placer && entity.is_passenger_of_same_vehicle(host, placer) != Some(true)
    })
}

/// The server's `spawn-protection`, read beside the world directory.
fn spawn_protection_radius(host: &dyn ServerHost) -> i32 {
    let Some(root) = host
        .world_dir()
        .and_then(|dir| dir.parent().map(std::path::Path::to_path_buf))
    else {
        return VANILLA_SPAWN_PROTECTION;
    };
    match std::fs::read_to_string(root.join("server.properties")) {
        Ok(text) => spawn_protection_from(&text),
        Err(_) => VANILLA_SPAWN_PROTECTION,
    }
}

/// A right click in the air: fill the gap the player looks into, if any.///
/// `Some(SuccessServer)` claims the use (the server swings the hand); `None` lets vanilla's own
/// item use run, so a click this mod cannot bridge behaves exactly as it would without it.
pub fn on_right_click(
    host: &mut dyn ServerHost,
    click: &ItemClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack;
    let player = host.player(click.player)?;
    if player.is_spectator(host) == Some(true) {
        return None;
    }
    let level = player.level(host)?;
    let entity = player.entity();
    let eye = entity.eye_position(host)?;
    let [yaw, pitch] = entity.rotation(host)?;
    let look = view_vector(yaw, pitch);
    let reach = host
        .living(entity)
        .and_then(|living| living.attribute_value(host, REACH_ATTRIBUTE))
        .unwrap_or(REACH_FALLBACK);
    // Upstream bridges only when the crosshair misses: a click on a block is vanilla placement.
    // `Entity.pick` is the same eye ray out to the block interaction range, so a miss here is the
    // check.
    let far = [
        eye[0] + look[0] * reach,
        eye[1] + look[1] * reach,
        eye[2] + look[2] * reach,
    ];
    if !level
        .clip(host, eye, far, ClipBlock::Outline, ClipFluid::None)?
        .miss
    {
        return None;
    }
    let block = host.item_block(stack.item())?;
    if host.block_states().name(block).is_ok_and(is_torch) {
        return None;
    }
    let [min, max] = entity.bounding_box(host)?;
    let view = View { eye, look, reach };
    let assist = {
        let world = GameWorld {
            host: &*host,
            level,
        };
        assist_target(&world, &view, Aabb::new(min, max), &SETTINGS)
    };
    // TEMPORARY diagnostic: what the assist saw, for `/bridgingmod last`.
    let Some(assist) = assist else {
        record("no target", eye, look, reach);
        return None;
    };
    let pos = assist.pos;
    let state = placement_state(host, block, stack)?;
    // The whole player-placement gate, not just the item-use predicate the 0.1.0 check read:
    // build permission, the world border, a dedicated server's spawn protection and an
    // unobstructed destination (the review finding). `may_use_item_at` is part of it.
    let rights = edit_rights(host, player, level, stack, block_face(assist.face), pos);
    if !may_edit(pos, &rights) {
        record(&format!("refused: {rights:?} at {pos:?}"), eye, look, reach);
        return None;
    }
    // The write, with `setPlacedBy` run in the player's turn (a bed's head, a door's top half).
    if let Err(refusal) = player.place_block(host, level, pos, state, true) {
        record(
            &format!("place refused: {refusal:?} at {pos:?}"),
            eye,
            look,
            reach,
        );
        return None;
    }
    record(&format!("placed at {pos:?}"), eye, look, reach);
    if let Some(sound) = host.block_states().sound(state) {
        let (volume, pitch) = place_sound_levels(sound.volume, sound.pitch);
        level.play_sound(
            host,
            sound.place.as_ref(),
            [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            volume,
            pitch,
        );
    }
    // `BlockItem.place`'s tail: the block entity's own data from the stack, then the item's
    // `used` statistic and one consumed item (none in creative). The stack's data is a
    // game-master payload in vanilla and is applied only for a source that may use one.
    let may_use_game_master = player.can_use_game_master_blocks(host).unwrap_or(false);
    if block_entity_data_allowed(may_use_game_master)
        && host.block_states().has_block_entity(state) == Some(true)
        && let Some(Tag::Compound(data)) = block_entity_data(stack)
        && let Some(entity) = host.block_entity(level, pos)
    {
        let _ = entity.merge_data(host, data.clone());
    }
    let item_id = stack.item().id(host).to_string();
    player.award_stat(host, StatType::Used, &item_id, 1);
    let resource = ItemResource::of(stack);
    let hand = ItemPlace::PlayerHand {
        player: click.player,
        hand: click.hand,
    };
    let _ = host.transaction(|host, tx| {
        // A creative player's hand gives without losing any, as vanilla's creative use does.
        hand.extract(host, tx, &resource, 1);
        Ok::<(), ()>(())
    });
    Some(InteractionResult::SuccessServer)
}

/// TEMPORARY: the last click the assist saw, for `/bridgingmod last`.
static LAST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn record(what: &str, eye: [f64; 3], look: [f64; 3], reach: f64) {
    let line = format!(
        "eye {:.2},{:.2},{:.2} look {:.2},{:.2},{:.2} reach {reach:.2}: {what}",
        eye[0], eye[1], eye[2], look[0], look[1], look[2]
    );
    *LAST
        .lock()
        .expect("the diagnostic lock is never held across a panic") = Some(line);
}

/// TEMPORARY: the diagnostic line.
pub fn last_line() -> String {
    LAST.lock()
        .expect("the diagnostic lock is never held across a panic")
        .clone()
        .unwrap_or_else(|| "no click seen".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: [f64; 3], want: [f64; 3]) -> bool {
        (0..3).all(|i| (got[i] - want[i]).abs() < 1e-9)
    }
    #[test]
    fn view_vector_faces_south_at_zero_angles() {
        assert!(near(view_vector(0.0, 0.0), [0.0, 0.0, 1.0]));
    }

    #[test]
    fn view_vector_turns_with_yaw_and_pitch() {
        // Yaw 90 looks west; pitch 90 looks straight down (`Entity.getViewVector`).
        assert!(near(view_vector(90.0, 0.0), [-1.0, 0.0, 0.0]));
        assert!(near(view_vector(0.0, 90.0), [0.0, -1.0, 0.0]));
    }

    #[test]
    fn placement_constraints_read_the_string_properties() {
        let tag = Tag::Compound(
            [("facing".into(), Tag::String("east".into()))]
                .into_iter()
                .collect(),
        );
        assert_eq!(
            placement_constraints(Some(&tag)),
            vec![("facing".to_string(), "east".to_string())]
        );
    }

    #[test]
    fn placement_constraints_ignore_a_missing_or_non_compound_component() {
        assert!(placement_constraints(None).is_empty());
        assert!(placement_constraints(Some(&Tag::Int(3))).is_empty());
    }

    #[test]
    fn place_sound_levels_are_vanillas_volume_and_pitch() {
        assert_eq!(place_sound_levels(1.0, 1.0), (1.0, 0.8));
        assert_eq!(place_sound_levels(0.0, 0.5), (0.5, 0.4));
    }

    /// The review finding: a stack's `minecraft:block_entity_data` is a game-master payload.
    /// Vanilla only applies it in `BlockItem.updateCustomBlockEntityTag`, which runs when there
    /// is no player or `player.canUseGameMasterBlocks()`; a non-operator creative player must
    /// not write a command block's data through assisted placement.
    #[test]
    fn only_a_game_master_may_apply_a_stacks_block_entity_data() {
        assert!(!block_entity_data_allowed(false), "a plain creative player");
        assert!(block_entity_data_allowed(true), "an operator");
    }

    fn rights() -> EditRights {
        EditRights {
            may_build: true,
            may_use_at: true,
            border: None,
            dedicated: false,
            op: false,
            spawn_protection: 0,
            spawn: Some([0, 64, 0]),
            in_overworld: true,
            obstructed: false,
        }
    }

    /// The second review finding: the assist ran the item-use check only for game mode and the
    /// adventure predicate, so it could place past the world border, inside a dedicated
    /// server's spawn protection, or inside an entity.
    #[test]
    fn the_assist_placement_passes_every_player_placement_check() {
        assert!(may_edit([1000, 100, 1000], &rights()), "outside everything");

        let mut spectator = rights();
        spectator.may_build = false;
        assert!(!may_edit([1000, 100, 1000], &spectator));
        let mut adventure = rights();
        adventure.may_use_at = false;
        assert!(!may_edit([1000, 100, 1000], &adventure));

        let mut bordered = rights();
        bordered.border = Some([-100.0, -100.0, 100.0, 100.0]);
        assert!(may_edit([0, 100, 0], &bordered));
        assert!(may_edit([100, 100, 100], &bordered), "on the edge");
        assert!(!may_edit([101, 100, 0], &bordered), "past x");
        assert!(!may_edit([0, 100, -101], &bordered), "past z");

        let mut server = rights();
        server.dedicated = true;
        server.spawn_protection = 16;
        assert!(!may_edit([4, 100, 4], &server), "inside the radius");
        assert!(may_edit([17, 100, 4], &server), "one block outside");
        let mut op = server;
        op.op = true;
        assert!(may_edit([4, 100, 4], &op), "an operator is exempt");
        let mut nether = server;
        nether.in_overworld = false;
        assert!(may_edit([4, 100, 4], &nether), "another dimension");
        let mut integrated = server;
        integrated.dedicated = false;
        assert!(may_edit([4, 100, 4], &integrated), "an integrated server");

        let mut blocked = rights();
        blocked.obstructed = true;
        assert!(!may_edit([1000, 100, 1000], &blocked), "an entity is there");

        assert_eq!(
            spawn_protection_from("spawn-protection=8\n"),
            8,
            "the server's own radius"
        );
        assert_eq!(
            spawn_protection_from("max-players=2\n"),
            VANILLA_SPAWN_PROTECTION
        );
    }
}
