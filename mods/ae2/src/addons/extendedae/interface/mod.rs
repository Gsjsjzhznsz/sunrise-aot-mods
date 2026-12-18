//! The Extended ME Interface (upstream `ex_interface`): AE2's interface with 36 slots and a two-page screen.

mod screen;

use crate::api::hosts::{HostKind, HostSpec, register_host};
use mod_api::*;
use std::sync::Arc;

pub(crate) const EX_INTERFACE_MENU: &str = "extendedae:ex_interface";
pub(crate) const INTERFACE_SLOTS: usize = 36;
pub(crate) const PAGE_CELLS: usize = 18;

fn spec() -> HostSpec {
    HostSpec::new(crate::addons::extendedae::EX_INTERFACE_BLOCK, HostKind::Interface { slots: INTERFACE_SLOTS }).with_menu(EX_INTERFACE_MENU)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let spec = spec();
    if let Err(e) = register_host(r, spec) {
        panic!("extendedae: register_host {}: {e:?}", spec.id);
    }
    if let Err(e) = r.register_menu_screen(EX_INTERFACE_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_INTERFACE_MENU}: {e}");
    }
}

pub(crate) fn client_forget() {
    screen::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_a_36_slot_interface_with_its_own_menu() {
        let spec = spec();
        assert_eq!(spec, HostSpec::new("extendedae:ex_interface", HostKind::Interface { slots: 36 }).with_menu("extendedae:ex_interface"));
        assert_eq!(INTERFACE_SLOTS % PAGE_CELLS, 0);
    }
}
