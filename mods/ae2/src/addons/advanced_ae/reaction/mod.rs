//! The Reaction Chamber (`advanced_ae:reaction_chamber`): block, block entity, server menu and in-world render
//! (`ReactionChamberBlock`, `ReactionChamberEntity`, `ReactionChamberMenu`, `ReactionChamberRenderer`).

mod block;
mod host;
pub(crate) mod logic;
mod menu;
mod render;

use crate::addons::advanced_ae::REACTION_CHAMBER_BLOCK;
use crate::addons::advanced_ae::wire::{
    REACTION_CHAMBER_MENU, SLOTS, TANK_IN, TANK_MB, TANK_OUT, INPUTS, OUTPUT,
};
use mod_api::*;

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let ty = r
        .block_entity_type(REACTION_CHAMBER_BLOCK)
        .blocks(&[REACTION_CHAMBER_BLOCK])
        .ticker_when(|_, _, _| true)
        .build();
    if let Err(e) = r.block_entity_part(&ty, block::Chamber) {
        panic!("advanced_ae: reaction chamber block entity: {e}");
    }
    let key = r.block_key(REACTION_CHAMBER_BLOCK);
    r.block_container(
        &key,
        ModContainer {
            slots: SLOTS,
            faces: std::array::from_fn(|_| (0..=OUTPUT).collect()),
            inputs: INPUTS.collect(),
            outputs: vec![OUTPUT],
            insert_rules: Vec::new(),
            menu: Some(REACTION_CHAMBER_MENU.to_owned()),
        },
    );
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![TANK_MB; 2];
    tanks.faces = std::array::from_fn(|_| vec![TANK_OUT, TANK_IN]);
    tanks.inputs = vec![TANK_IN];
    tanks.outputs = vec![TANK_OUT];
    r.block_fluids(&key, tanks);
    r.block_energy(
        &key,
        ModEnergyBuffer {
            capacity: logic::FE_BUFFER,
            max_insert: logic::FE_BUFFER,
            max_extract: 0,
            insert_faces: [true; 6],
            extract_faces: [false; 6],
        },
    );
    r.menu_part(REACTION_CHAMBER_MENU, menu::Chamber);
    crate::api::menu::register_server_tick(menu::sync_viewers);
    render::register(r);
}

pub(crate) fn forget_all() {
    host::forget();
    menu::forget();
}
