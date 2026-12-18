//! The Extended Charger (`extendedae:ex_charger`): four items charged at once from a 3,200 AE buffer.

mod block;
mod items;
mod logic;
mod render;

use crate::addons::extendedae::EX_CHARGER;
use crate::addons::extendedae::machine_kit::defer;
use mod_api::*;

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let ty = r.block_entity_type(EX_CHARGER).blocks(&[EX_CHARGER]).ticker_when(|_, _, _| true).build();
    if let Err(e) = r.block_entity_part(&ty, block::ExCharger) {
        panic!("extendedae: ex charger block entity: {e}");
    }
    let all: Vec<usize> = (0..logic::SLOTS).collect();
    let key = r.block_key(EX_CHARGER);
    r.block_container(
        &key,
        ModContainer {
            slots: logic::SLOTS,
            faces: std::array::from_fn(|_| all.clone()),
            inputs: all.clone(),
            outputs: all.clone(),
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_entity_capability_before_game(&ITEMS, &ty, defer::provider(defer::sided, items::build));
    if let Err(e) = crate::api::hosts::register_crank_target(EX_CHARGER, logic::BUFFER) {
        panic!("extendedae: ex charger crank: {e:?}");
    }
}
