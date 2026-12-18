//! The Circuit Cutter (upstream `circuit_cutter`, shown as "Circuit Slicer"): `extendedae:circuit_cutter` recipes cut
//! from one input slot and a 16,000 mB tank, 200 progress a cut, four speed cards (`BlockCircuitCutter`,
//! `TileCircuitCutter`, `ContainerCircuitCutter`, `GuiCircuitCutter`).

mod block;
mod host;
pub(crate) mod logic;
mod menu;
pub(crate) mod recipe;
mod screen;

use crate::addons::extendedae::CIRCUIT_CUTTER;
use mod_api::*;
use std::ops::Range;

const CUTTER_MENU: &str = "extendedae:circuit_cutter";
/// Recipe type and serializer.
const RECIPE_TYPE: &str = "extendedae:circuit_cutter";
/// Server to client payload (the tank's fluid id).
const NET_TANK: &str = "extendedae:circuit_cutter";

pub(crate) const INPUT: usize = 0;
pub(crate) const OUTPUT: usize = 1;
pub(crate) const CARDS: Range<usize> = 2..6;
pub(crate) const SLOTS: usize = 6;

/// The tank holds 16,000 mB (`16 * FluidType.BUCKET_VOLUME`).
pub(crate) const TANK_MB: i32 = 16_000;
/// A cut takes 200 progress.
pub(crate) const MAX_STEPS: i32 = 200;

pub(crate) const D_PROGRESS: usize = 0;
/// Bit 0 auto-export, bit 1 working.
pub(crate) const D_FLAGS: usize = 1;
pub(crate) const D_TANK_MB: usize = 2;
pub(crate) const DATA_SLOTS: usize = 3;
pub(crate) const FLAG_AUTO_EXPORT: i32 = 1 << 0;
pub(crate) const FLAG_WORKING: i32 = 1 << 1;

pub(crate) const BTN_AUTO_EXPORT: i32 = 1;

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    recipe::register(r);
    let ty = r.block_entity_type(CIRCUIT_CUTTER).blocks(&[CIRCUIT_CUTTER]).ticker_when(|_, _, _| true).build();
    if let Err(e) = r.block_entity_part(&ty, block::Cutter) {
        panic!("extendedae: circuit cutter block entity: {e}");
    }
    let key = r.block_key(CIRCUIT_CUTTER);
    r.block_container(
        &key,
        ModContainer {
            slots: SLOTS,
            faces: std::array::from_fn(|_| vec![INPUT, OUTPUT]),
            inputs: vec![INPUT],
            outputs: vec![OUTPUT],
            insert_rules: Vec::new(),
            menu: Some(CUTTER_MENU.to_owned()),
        },
    );
    let mut tank = ModFluidTanks::default();
    tank.tanks = vec![TANK_MB];
    tank.faces = std::array::from_fn(|_| vec![0]);
    tank.inputs = vec![0];
    r.block_fluids(&key, tank);
    r.menu_part(CUTTER_MENU, menu::Menu);
    crate::api::menu::register_server_tick(menu::sync_viewers);
    screen::register(r);
}

/// Drops the server-side caches that depend on the loaded world and its recipes.
pub(crate) fn forget_all() {
    recipe::forget_all();
    menu::forget();
}

pub(crate) fn client_forget() {
    screen::client_forget();
}

pub(crate) fn player_logout(player: u128) {
    menu::player_logout(player);
}

#[cfg(test)]
pub(crate) use menu::{has_sent, seed_sent};

#[cfg(test)]
mod tests;
