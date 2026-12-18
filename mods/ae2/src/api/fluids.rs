//! World fluid looks an addon registers: NeoForge's RegisterFluidModelsEvent (IClientFluidTypeExtensions'
//! still, flowing and overlay textures).

use mod_api::FluidModel;
use std::sync::RwLock;

static FLUID_MODELS: RwLock<Vec<FluidModel>> = RwLock::new(Vec::new());

fn upsert(models: &mut Vec<FluidModel>, model: FluidModel) {
    match models.iter_mut().find(|m| m.fluid == model.fluid) {
        Some(slot) => *slot = model,
        None => models.push(model),
    }
}

/// Add (or replace, by `model.fluid`) the model AE2 gives `register_fluid_models` for an addon's world fluid.
/// Call it from the addon's `register`; it applies from the next client resource load.
pub fn register_fluid_model(model: FluidModel) {
    upsert(&mut FLUID_MODELS.write().unwrap_or_else(|e| e.into_inner()), model);
}

/// Every registered model, in registration order (one per fluid).
pub(crate) fn fluid_models() -> Vec<FluidModel> {
    FLUID_MODELS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(fluid: &str, still: &str) -> FluidModel {
        let mut m = FluidModel::default();
        m.fluid = fluid.to_string();
        m.still = Some(still.to_string());
        m
    }

    fn mine(prefix: &str) -> Vec<FluidModel> {
        fluid_models().into_iter().filter(|m| m.fluid.starts_with(prefix)).collect()
    }

    #[test]
    fn empty_registry_adds_nothing() {
        assert!(mine("unreg_fluids_empty:").is_empty());
        let mut models: Vec<FluidModel> = Vec::new();
        upsert(&mut models, model("unreg_fluids_empty:a", "t:a"));
        assert_eq!(models, vec![model("unreg_fluids_empty:a", "t:a")]);
        assert!(mine("unreg_fluids_empty:").is_empty());
    }

    #[test]
    fn two_fluids_are_listed_in_order() {
        register_fluid_model(model("unreg_fluids_order:first", "t:one"));
        register_fluid_model(model("unreg_fluids_order:second", "t:two"));
        let got = mine("unreg_fluids_order:");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], model("unreg_fluids_order:first", "t:one"));
        assert_eq!(got[1], model("unreg_fluids_order:second", "t:two"));
    }

    #[test]
    fn same_fluid_replaces_its_model() {
        register_fluid_model(model("unreg_fluids_replace:a", "t:old"));
        register_fluid_model(model("unreg_fluids_replace:b", "t:b"));
        register_fluid_model(model("unreg_fluids_replace:a", "t:new"));
        let got = mine("unreg_fluids_replace:");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], model("unreg_fluids_replace:a", "t:new"));
        assert_eq!(got[1].fluid, "unreg_fluids_replace:b");
    }

    #[test]
    fn api_version_has_fluids() {
        assert!(crate::api::api_version() >= (1, 3));
    }
}
