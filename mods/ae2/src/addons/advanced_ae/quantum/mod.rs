//! AdvancedAE's Quantum Computer multiblock (docs/addons/advanced_ae/slices/aae4.md).

use mod_api::{Registrar, RegistrationContext};

#[cfg(test)]
mod assets_tests;
pub(crate) mod blocks;
pub(crate) mod rule;
pub(crate) mod wire;

pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    blocks::register(r, cx);
}
