//! The ME Oversize Interface (upstream `oversize_interface`): the Extended ME Interface with 16 times the capacity a slot.

mod screen;

use crate::api::hosts::{HostKind, HostSpec, register_host};
use mod_api::{Registrar, RegistrationContext};
use std::sync::Arc;

const OVERSIZE_INTERFACE: &str = "extendedae:oversize_interface";
const OVERSIZE_INTERFACE_MENU: &str = "extendedae:oversize_interface";
const INTERFACE_SLOTS: usize = 36;
const PAGE_CELLS: usize = 18;
/// `EPPConfig.oversizeMultiplier`'s default.
const MULTIPLIER: u32 = 16;
const CARDS: &[(&str, usize)] = &[("ae2:fuzzy_card", 1), ("ae2:crafting_card", 1)];

fn spec() -> HostSpec {
    HostSpec::new(OVERSIZE_INTERFACE, HostKind::Interface { slots: INTERFACE_SLOTS })
        .with_menu(OVERSIZE_INTERFACE_MENU)
        .with_stack_multiplier(MULTIPLIER)
        .with_extra_cards(CARDS)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let spec = spec();
    if let Err(e) = register_host(r, spec) {
        panic!("extendedae: register_host {}: {e:?}", spec.id);
    }
    if let Err(e) = r.register_menu_screen(OVERSIZE_INTERFACE_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {OVERSIZE_INTERFACE_MENU}: {e}");
    }
}

pub(crate) fn client_forget() {
    screen::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::hosts::{extra_card_limit, record_host};

    #[test]
    fn spec_is_a_36_slot_interface_holding_16_times_ae2s() {
        let spec = spec();
        assert_eq!(spec.id, "extendedae:oversize_interface");
        assert_eq!(spec.kind, HostKind::Interface { slots: 36 });
        assert_eq!(spec.menu, Some("extendedae:oversize_interface"));
        assert_eq!(spec.stack_multiplier, 16);
        assert_eq!(spec.extra_cards, [("ae2:fuzzy_card", 1), ("ae2:crafting_card", 1)]);
        assert_eq!(INTERFACE_SLOTS % PAGE_CELLS, 0);
    }

    #[test]
    fn host_registry_takes_the_spec_and_its_cards() {
        assert!(record_host(spec()).is_ok());
        assert_eq!(extra_card_limit(OVERSIZE_INTERFACE, "ae2:fuzzy_card"), Some(1));
        assert_eq!(extra_card_limit(OVERSIZE_INTERFACE, "ae2:crafting_card"), Some(1));
        assert_eq!(extra_card_limit(OVERSIZE_INTERFACE, "ae2:speed_card"), None);
    }
}
