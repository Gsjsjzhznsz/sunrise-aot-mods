//! The machines' blocks (`BlockNeutronCollector`, `BlockCompressor`, `BlockMatterClusterOpener`): their front
//! faces the player who placed them (the tile entities' `facing`, set in `onBlockPlacedBy`), and using one opens
//! its menu (`onBlockActivated`). Their block entities are in `collector.rs`, `compressor.rs` and `opener.rs`.

use mod_api::*;

pub(crate) const MACHINES: [&str; 3] = ["avaritia:neutron_collector", "avaritia:neutronium_compressor", "avaritia:cluster_opener"];

/// `MathHelper.floor_double(yaw * 4 / 360 + 0.5) & 3`: 0 faces north (2), 1 east (5), 2 south (3), 3 west (4).
pub(crate) fn facing_for_yaw(yaw: f32) -> &'static str {
    ["north", "east", "south", "west"][((yaw * 4.0 / 360.0 + 0.5).floor() as i32 & 3) as usize]
}

pub(crate) fn state_for_placement(level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    let level: &dyn LevelHost = match level {
        LevelSide::Server(h) | LevelSide::Client(h) => h,
    };
    let facing = match event.context.source {
        PlacementSource::Player { yaw, .. } => facing_for_yaw(yaw),
        _ => "north",
    };
    let metadata = level.block_states();
    Some(event.state.with(&metadata, "facing", facing).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_faces_the_placer() {
        // A player looking south (yaw 0) sees a front facing north.
        assert_eq!(facing_for_yaw(0.0), "north");
        assert_eq!(facing_for_yaw(90.0), "east");
        assert_eq!(facing_for_yaw(180.0), "south");
        assert_eq!(facing_for_yaw(-90.0), "west");
        assert_eq!(facing_for_yaw(44.0), "north");
    }
}
