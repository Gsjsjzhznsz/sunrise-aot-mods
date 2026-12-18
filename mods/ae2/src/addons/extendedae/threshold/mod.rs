//! The ME Threshold Level Emitter and ME Active Formation Plane (upstream `PartThresholdLevelEmitter`, `PartActiveFormationPlane`).

mod emitter;
mod emitter_screen;
mod plane;
mod plane_screen;
mod toolbar;

use super::{ACTIVE_FORMATION_PLANE, THRESHOLD_LEVEL_EMITTER};
use crate::api::hosts::{BusLogic, HostKind, HostSpec, register_bus_logic, register_host};
use crate::api::menu::{register_part_screen, register_screen_input};
use mod_api::{Registrar, RegistrationContext};

pub(crate) const THRESHOLD_LEVEL_EMITTER_MENU: &str = "extendedae:threshold_level_emitter";
pub(crate) const ACTIVE_FORMATION_PLANE_MENU: &str = "extendedae:active_formation_plane";

const CAPACITY_CARD: &str = "ae2:capacity_card";
const FUZZY_CARD: &str = "ae2:fuzzy_card";
const INVERTER_CARD: &str = "ae2:inverter_card";

// A zero entry refuses a card the AE2 base part takes.
const EMITTER_CARDS: &[(&str, usize)] = &[(FUZZY_CARD, 1), ("ae2:crafting_card", 0)];
const PLANE_CARDS: &[(&str, usize)] =
    &[(CAPACITY_CARD, 5), (FUZZY_CARD, 1), (INVERTER_CARD, 1), ("ae2:speed_card", 4), ("ae2:void_card", 0)];

fn emitter_spec() -> HostSpec {
    HostSpec::new(THRESHOLD_LEVEL_EMITTER, HostKind::LevelEmitter)
        .with_menu(THRESHOLD_LEVEL_EMITTER_MENU)
        .with_extra_cards(EMITTER_CARDS)
}

fn plane_spec() -> HostSpec {
    HostSpec::new(ACTIVE_FORMATION_PLANE, HostKind::FormationPlane)
        .with_menu(ACTIVE_FORMATION_PLANE_MENU)
        .with_extra_cards(PLANE_CARDS)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let parts: [(HostSpec, &'static dyn BusLogic); 2] = [(emitter_spec(), &emitter::LOGIC), (plane_spec(), &plane::LOGIC)];
    for (spec, logic) in parts {
        if let Err(e) = register_host(r, spec) {
            panic!("extendedae: register_host {}: {e:?}", spec.id);
        }
        if let Err(e) = register_bus_logic(spec.id, logic) {
            panic!("extendedae: register_bus_logic {}: {e:?}", spec.id);
        }
    }
    register_part_screen(THRESHOLD_LEVEL_EMITTER_MENU, emitter_screen::SCREEN);
    register_screen_input(
        THRESHOLD_LEVEL_EMITTER_MENU,
        emitter_screen::on_key,
        emitter_screen::on_char,
        Some(emitter_screen::on_tick),
    );
    register_part_screen(ACTIVE_FORMATION_PLANE_MENU, plane_screen::SCREEN);
}

pub(crate) fn client_forget() {
    emitter_screen::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::hosts::{extra_card_limit, part_view, record_host};

    #[test]
    fn specs_are_ae2_parts_with_their_own_menus() {
        assert_eq!(THRESHOLD_LEVEL_EMITTER_MENU, "extendedae:threshold_level_emitter");
        assert_eq!(ACTIVE_FORMATION_PLANE_MENU, "extendedae:active_formation_plane");
        assert_eq!(emitter_spec().id, "extendedae:threshold_level_emitter");
        assert_eq!(emitter_spec().kind, HostKind::LevelEmitter);
        assert_eq!(emitter_spec().menu, Some(THRESHOLD_LEVEL_EMITTER_MENU));
        assert_eq!(plane_spec().id, "extendedae:active_formation_plane");
        assert_eq!(plane_spec().kind, HostKind::FormationPlane);
        assert_eq!(plane_spec().menu, Some(ACTIVE_FORMATION_PLANE_MENU));
    }

    #[test]
    fn card_tables_are_upstreams() {
        for spec in [emitter_spec(), plane_spec()] {
            assert!(record_host(spec).is_ok());
        }
        let limit = |id: &str, card: &str| extra_card_limit(id, card);
        assert_eq!(limit(THRESHOLD_LEVEL_EMITTER, "ae2:fuzzy_card"), Some(1));
        assert_eq!(limit(THRESHOLD_LEVEL_EMITTER, "ae2:crafting_card"), Some(0));
        assert_eq!(limit(ACTIVE_FORMATION_PLANE, "ae2:capacity_card"), Some(5));
        assert_eq!(limit(ACTIVE_FORMATION_PLANE, "ae2:fuzzy_card"), Some(1));
        assert_eq!(limit(ACTIVE_FORMATION_PLANE, "ae2:inverter_card"), Some(1));
        assert_eq!(limit(ACTIVE_FORMATION_PLANE, "ae2:speed_card"), Some(4));
        assert_eq!(limit(ACTIVE_FORMATION_PLANE, "ae2:void_card"), Some(0));
    }

    #[test]
    fn registered_logics_read_a_fresh_part() {
        assert!(record_host(emitter_spec()).is_ok());
        assert!(record_host(plane_spec()).is_ok());
        assert_eq!(register_bus_logic(THRESHOLD_LEVEL_EMITTER, &emitter::LOGIC), Ok(()));
        assert_eq!(register_bus_logic(ACTIVE_FORMATION_PLANE, &plane::LOGIC), Ok(()));
        let fields = Default::default();
        let emitter = part_view(THRESHOLD_LEVEL_EMITTER, &fields);
        assert_eq!(emitter::LOGIC.emits(&emitter, 0, false), Some(true));
        assert_eq!(part_view(ACTIVE_FORMATION_PLANE, &fields).config().len(), 18);
    }
}
