//! Fishbig (`BlockFishbig`): a decorative, waterloggable block that faces whoever places it.

use super::FISHBIG;
use super::machine_kit::orient;
use mod_api::*;

struct Fishbig {
    water: FluidKey,
}

#[mod_api::sunrise_part]
impl BlockPart for Fishbig {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        let state = orient::placement_horizontal(level, event)?;
        let water = event.fluid.source && event.fluid.fluid == self.water;
        Some(Some(level.state_with_property(state, "waterlogged", if water { "true" } else { "false" })?))
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let water = r.fluid_key("minecraft:water");
    let key = r.block_key(FISHBIG);
    r.block_part(key, Fishbig { water });
}
