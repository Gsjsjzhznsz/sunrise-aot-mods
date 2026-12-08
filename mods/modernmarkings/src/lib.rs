//! Modern Markings (GTNH's 1.7.10 fork, GPL-3.0) for Sunrise's mod API: thin floor and wall markings.
//!
//! The blocks, models, recipes and fuel value are data (`tools/gen.py`, from the original's `ModBlocks.java`). Both
//! kinds sit on the carpet template (flat, no waterlogging, dropped by a neighbour update when `can_survive` fails);
//! these Parts are `MarkingFloor` and `MarkingWall`:
//! - floor: turns to the placer's horizontal facing; needs a solid top surface below, on placement and after;
//! - wall: `canPlaceBlockAt` asks for a solid block ahead in the placer's *look* direction; `onBlockPlaced` faces it
//!   out of the clicked side, or, clicking a floor or ceiling, along the look direction; afterwards
//!   `onNeighborBlockChange` asks for the block behind the facing (the original's rules, quirk included: a marking
//!   placed on a floor click sits on the edge nearest the placer and drops at the first update with nothing there).

mod blocks;

use mod_api::*;

#[derive(Default)]
struct Mod;

/// The floor markings' Part.
struct Floor;

/// The wall markings' Part.
struct Wall;

/// The wall markings' item Part: `canPlaceBlockAt` is the whole placement check (`state_for_placement`), not the
/// survival rule of the state being placed.
struct WallItem;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for id in blocks::FLOOR {
            let key = r.block_key(id);
            r.block_part(key, Floor);
        }
        for id in blocks::WALL {
            let key = r.block_key(id);
            r.block_part(key, Wall);
            let item = r.item_key(id);
            r.item_part(item, WallItem);
        }
    }
}

/// `MathHelper.floor_double(yaw * 4 / 360 + 0.5) & 3` on the normalised yaw: 0 south, 1 west, 2 north, 3 east, the
/// placer's horizontal facing.
pub(crate) fn facing_from_yaw(yaw: f32) -> &'static str {
    let mut yaw = yaw % 360.0;
    if yaw < 0.0 {
        yaw += 360.0;
    }
    match ((f64::from(yaw) * 4.0 / 360.0 + 0.5).floor() as i64) & 3 {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}

fn direction_name(direction: Direction) -> Option<&'static str> {
    match direction {
        Direction::North => Some("north"),
        Direction::South => Some("south"),
        Direction::West => Some("west"),
        Direction::East => Some("east"),
        _ => None,
    }
}

/// The horizontal directions: name, step and the block face of that direction.
const SIDES: [(&str, [i32; 2], BlockFace); 4] = [
    ("north", [0, -1], BlockFace::North),
    ("south", [0, 1], BlockFace::South),
    ("west", [-1, 0], BlockFace::West),
    ("east", [1, 0], BlockFace::East),
];

fn side(name: &str) -> (&'static str, [i32; 2], BlockFace) {
    *SIDES.iter().find(|s| s.0 == name).unwrap_or(&SIDES[0])
}

fn opposite(name: &str) -> &'static str {
    match name {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        _ => "west",
    }
}

/// The placer's horizontal facing.
fn look(source: PlacementSource) -> &'static str {
    match source {
        PlacementSource::Player { yaw, .. } => facing_from_yaw(yaw),
        PlacementSource::Directional { direction } => direction_name(direction).unwrap_or("north"),
        _ => "north",
    }
}

/// Forge 1.7.10's `isSideSolid`: a face of an opaque full cube, with its cases for slabs, stairs, snow, hoppers and
/// farmland. See-through blocks (glass, ice, leaves), glowstone, TNT and the redstone block give no solid face.
fn solid(level: &dyn LevelHost, pos: [i32; 3], face: BlockFace) -> Option<bool> {
    let state = level.block_state(pos)?;
    let id = level.state_block(state)?;
    if id == "minecraft:hopper" && face == BlockFace::Up {
        return Some(true);
    }
    if id == "minecraft:farmland" && !matches!(face, BlockFace::Up | BlockFace::Down) {
        return Some(true);
    }
    if !level.block_face_sturdy(pos, face, SupportType::Full)? {
        return Some(false);
    }
    if matches!(id, "minecraft:redstone_block" | "minecraft:glowstone" | "minecraft:tnt") {
        return Some(false);
    }
    if id.ends_with("_slab") || id.ends_with("_stairs") || id == "minecraft:snow" {
        return Some(true);
    }
    level.block_states().is_solid_render(state)
}

#[mod_api::sunrise_part]
impl BlockPart for Floor {
    /// `onBlockPlacedBy`: the placer's facing. Both sides answer it alike, so the client's prediction is the server's.
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        level.state_with_property(event.state, "facing", look(event.context.source)).map(Some)
    }

    /// `canPlaceBlockAt` and `onNeighborBlockChange`: `World.doesBlockHaveSolidTopSurface` below. The carpet template
    /// asks it on placement and on every neighbour change, and drops the marking when it is false.
    fn can_survive(&self, level: LevelSide<'_>, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        solid(level, [event.pos.x, event.pos.y - 1, event.pos.z], BlockFace::Up)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Wall {
    /// `canPlaceBlockAt` (refuse without a solid block ahead of the placer) then `onBlockPlaced`.
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let ahead = look(event.context.source);
        let (_, step, face) = side(ahead);
        let pos = event.context.pos;
        // getDirectionFromPlacedPlayer + isSideSolid(x + offset, y, z + offset, dir): the face named like the look
        // direction, as the original asks it.
        if !solid(level, [pos.x + step[0], pos.y, pos.z + step[1]], face)? {
            return Some(None);
        }
        let facing = direction_name(event.context.face).unwrap_or(ahead);
        level.state_with_property(event.state, "facing", facing).map(Some)
    }

    /// `onNeighborBlockChange`: the block behind the marking, on its face in `meta.getOpposite()`.
    fn can_survive(&self, level: LevelSide<'_>, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let facing = SIDES
            .iter()
            .find(|s| level.state_with_property(event.state, "facing", s.0) == Some(event.state))?
            .0;
        let (_, step, face) = side(opposite(facing));
        solid(level, [event.pos.x + step[0], event.pos.y, event.pos.z + step[1]], face)
    }
}

#[mod_api::sunrise_part]
impl ItemPart for WallItem {
    fn must_survive(&self, _level: LevelSide<'_>, _event: &mut MustSurviveEvent<'_>) -> Option<bool> {
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::facing_from_yaw;

    #[test]
    fn yaw_to_facing_matches_the_original() {
        // Minecraft yaw: 0 looks south (+z), 90 west, 180 north, 270 east.
        assert_eq!(facing_from_yaw(0.0), "south");
        assert_eq!(facing_from_yaw(44.9), "south");
        assert_eq!(facing_from_yaw(45.1), "west");
        assert_eq!(facing_from_yaw(90.0), "west");
        assert_eq!(facing_from_yaw(180.0), "north");
        assert_eq!(facing_from_yaw(-90.0), "east");
        assert_eq!(facing_from_yaw(270.0), "east");
        assert_eq!(facing_from_yaw(-180.0), "north");
        assert_eq!(facing_from_yaw(725.0), "south");
    }

    #[test]
    fn sides_and_their_opposites() {
        for (name, step, _) in super::SIDES {
            let (_, back, _) = super::side(super::opposite(name));
            assert_eq!([step[0] + back[0], step[1] + back[1]], [0, 0], "{name}");
        }
    }

    #[test]
    fn block_lists_are_the_originals() {
        assert_eq!(super::blocks::FLOOR.len(), 87);
        assert_eq!(super::blocks::WALL.len(), 83);
    }
}
