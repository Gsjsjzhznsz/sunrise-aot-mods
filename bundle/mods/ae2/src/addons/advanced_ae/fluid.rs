//! Quantum Infusion: the world fluid, its bucket's contained fluid and its client look.

use crate::addons::advanced_ae::{
    QUANTUM_INFUSION_BLOCK, QUANTUM_INFUSION_BUCKET, QUANTUM_INFUSION_FLOWING_FLUID, QUANTUM_INFUSION_SOURCE_FLUID,
};
use mod_api::*;

const STILL: &str = "minecraft:block/water_still";
const FLOWING: &str = "minecraft:block/water_flow";
const OVERLAY: &str = "minecraft:block/water_overlay";

/// The bucket's Part: it holds Quantum Infusion, so the model's mask is drawn with its look.
struct Bucket {
    fluid: FluidKey,
}

#[mod_api::sunrise_part]
impl ItemPart for Bucket {
    fn contained_fluid(&self, _host: &dyn ClientHost, event: &mut ContainedFluidEvent<'_>) {
        *event.fluid = Some(self.fluid);
    }
}

fn world_fluid() -> WorldFluid {
    let mut fluid = WorldFluid::default();
    fluid.source_conversion = false;
    fluid.bucket = true;
    fluid.bucket_item = Some(QUANTUM_INFUSION_BUCKET.into());
    fluid.flowing = Some(QUANTUM_INFUSION_FLOWING_FLUID.into());
    fluid.block = Some(QUANTUM_INFUSION_BLOCK.into());
    fluid
}

fn fluid_model() -> FluidModel {
    let mut model = FluidModel::default();
    model.fluid = QUANTUM_INFUSION_SOURCE_FLUID.into();
    model.still = Some(STILL.into());
    model.flowing = Some(FLOWING.into());
    model.overlay = Some(OVERLAY.into());
    model
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let key = r.declare_world_fluid(QUANTUM_INFUSION_SOURCE_FLUID, world_fluid());
    let bucket = r.item_key(QUANTUM_INFUSION_BUCKET);
    r.item_part(bucket, Bucket { fluid: key });
    crate::api::fluids::register_fluid_model(fluid_model());
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: &str = include_str!("../../../data/advanced_ae/sunrise/fluid/quantum_infusion_source.json");

    #[test]
    fn world_fluid_matches_upstream() {
        let fluid = world_fluid();
        assert_eq!(fluid.check(), Ok(()));
        assert_eq!((fluid.tick_delay, fluid.drop_off, fluid.slope_find_distance), (5, 1, 4));
        assert!(!fluid.source_conversion);
        assert!(fluid.bucket);
        assert_eq!(fluid.bucket_item.as_deref(), Some("advanced_ae:quantum_infusion_bucket"));
        assert_eq!(fluid.flowing.as_deref(), Some("advanced_ae:quantum_infusion_flowing"));
        assert_eq!(fluid.block.as_deref(), Some("advanced_ae:quantum_infusion_block"));
    }

    #[test]
    fn look_tints_and_draws_the_models_still_sprite() {
        let look: mod_api::serde_json::Value = mod_api::serde_json::from_str(LOOK).unwrap();
        assert_eq!(look["tint"].as_u64(), Some(0xFF7362D3));
        assert_eq!(look["density"].as_i64(), Some(300));
        assert_eq!(look["viscosity"].as_i64(), Some(1000));
        assert_eq!(look["sprite"].as_str(), fluid_model().still.as_deref());
    }

    #[test]
    fn model_uses_vanilla_water_sprites() {
        let model = fluid_model();
        assert_eq!(model.fluid, "advanced_ae:quantum_infusion_source");
        assert_eq!(model.still.as_deref(), Some("minecraft:block/water_still"));
        assert_eq!(model.flowing.as_deref(), Some("minecraft:block/water_flow"));
        assert_eq!(model.overlay.as_deref(), Some("minecraft:block/water_overlay"));
    }
}
