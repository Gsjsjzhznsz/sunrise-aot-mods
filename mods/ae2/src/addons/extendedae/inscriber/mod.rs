//! The Extended Inscriber (upstream `ex_inscriber`): four inscription jobs at once, each AE2's inscriber, on one
//! 1,600 AE buffer, with four speed cards, a crank, auto-export and an input stack size.

mod block;
mod host;
mod items;
mod logic;
mod menu;
mod render;
mod screen;

use crate::addons::extendedae::EX_INSCRIBER;
use crate::addons::extendedae::machine_kit::defer;
use crate::api::hosts::register_crank_target;
use mod_api::*;
use std::sync::Arc;

const EX_INSCRIBER_MENU: &str = "extendedae:ex_inscriber";

/// The container the menu shows: every thread's top, bottom, middle and output, then the speed cards.
fn container() -> ModContainer {
    let inputs = (0..logic::THREADS).flat_map(|t| [logic::Part::Top, logic::Part::Bottom, logic::Part::Middle].map(|p| logic::slot(t, p))).collect();
    let outputs = (0..logic::THREADS).map(|t| logic::slot(t, logic::Part::Output)).collect();
    ModContainer {
        slots: logic::SLOTS,
        faces: std::array::from_fn(|_| (0..logic::CARD_FROM).collect()),
        inputs,
        outputs,
        insert_rules: Vec::new(),
        menu: Some(EX_INSCRIBER_MENU.to_owned()),
    }
}

/// AE2's FE face on the machine: what comes in fills its own AE buffer.
fn energy() -> ModEnergyBuffer {
    ModEnergyBuffer { capacity: logic::FE_BUFFER, max_insert: logic::FE_BUFFER, max_extract: 0, insert_faces: [true; 6], extract_faces: [false; 6] }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let ty = r.block_entity_type(EX_INSCRIBER).blocks(&[EX_INSCRIBER]).ticker_when(|_, _, _| true).build();
    if let Err(e) = r.block_entity_part(&ty, block::ExInscriber) {
        panic!("extendedae: extended inscriber block entity: {e}");
    }
    let key = r.block_key(EX_INSCRIBER);
    r.block_container(&key, container());
    r.block_energy(&key, energy());
    r.block_entity_capability_before_game(&ITEMS, &ty, defer::provider(defer::always, items::build));
    r.menu_part(EX_INSCRIBER_MENU, menu::ExInscriber);
    if let Err(e) = r.register_menu_screen(EX_INSCRIBER_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_INSCRIBER_MENU}: {e}");
    }
    if let Err(e) = register_crank_target(EX_INSCRIBER, logic::INTERNAL_MAX) {
        panic!("extendedae: register_crank_target {EX_INSCRIBER}: {e:?}");
    }
}

pub(crate) fn client_forget() {
    render::forget();
    screen::client_forget();
}

pub(crate) fn forget_all() {
    host::forget();
    render::forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_has_the_menus_twenty_slots_and_its_result_slots() {
        let c = container();
        assert_eq!((c.slots, c.menu.as_deref()), (20, Some("extendedae:ex_inscriber")));
        assert_eq!(c.outputs, [3, 7, 11, 15]);
        assert_eq!(c.inputs.len(), 12);
        assert!(c.inputs.iter().all(|s| s % 4 != 3 && *s < 16));
        assert!(c.faces.iter().all(|f| f.len() == 16 && !f.contains(&16)), "the cards are not reached from outside");
    }

    #[test]
    fn the_menu_json_matches_the_slot_constants() {
        let json: mod_api::serde_json::Value = mod_api::serde_json::from_str(include_str!("../../../../data/extendedae/sunrise/menu/ex_inscriber.json")).expect("json");
        assert_eq!(json["slots"], logic::SLOTS);
        assert_eq!(json["data_slots"], logic::DATA_SLOTS);
        assert_eq!(json["results"], mod_api::serde_json::json!([3, 7, 11, 15]));
    }

    #[test]
    fn the_fe_buffer_holds_the_1600_ae_the_inscriber_buffers() {
        let e = energy();
        assert_eq!((e.capacity, e.max_insert, e.max_extract), (800, 800, 0));
        assert_eq!(f64::from(e.capacity) * 2.0, logic::INTERNAL_MAX);
        assert!(e.insert_faces.iter().all(|f| *f) && e.extract_faces.iter().all(|f| !f));
    }

    #[test]
    fn the_crank_target_is_the_internal_buffer() {
        assert_eq!(logic::INTERNAL_MAX, 1600.0);
        assert_eq!(register_crank_target("thost:ex_inscriber_probe", logic::INTERNAL_MAX), Ok(()));
        assert_eq!(crate::api::hosts::crank_max("thost:ex_inscriber_probe"), Some(1600.0));
    }
}
