//! The ME Extended Crafting Terminal (upstream `ex_crafting_terminal`): AE2's crafting terminal plus stonecutting, smithing and anvil modes.

mod anvil;
mod modes;
mod pay;
mod slots;

use crate::api::hosts::{HostKind, HostSpec, register_host, register_terminal_modes};
use mod_api::{Registrar, RegistrationContext};

/// The part item id; AE2 serves the menu under the same id.
pub(crate) const EX_CRAFTING_TERMINAL: &str = "extendedae:ex_crafting_terminal";

/// The menu id the terminal opens, and the id the wireless extended crafting terminal's menu is named after.
pub(crate) const EX_CRAFTING_TERMINAL_MENU: &str = "extendedae:ex_crafting_terminal";

fn spec() -> HostSpec {
    HostSpec::new(EX_CRAFTING_TERMINAL, HostKind::CraftingTerminal).with_menu(EX_CRAFTING_TERMINAL_MENU)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = register_host(r, spec()) {
        panic!("extendedae: register_host {EX_CRAFTING_TERMINAL}: {e:?}");
    }
    if let Err(e) = register_terminal_modes(EX_CRAFTING_TERMINAL, &modes::MODES_IMPL) {
        panic!("extendedae: register_terminal_modes {EX_CRAFTING_TERMINAL}: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_a_crafting_terminal_with_its_own_menu() {
        let expected = HostSpec::new("extendedae:ex_crafting_terminal", HostKind::CraftingTerminal)
            .with_menu("extendedae:ex_crafting_terminal");
        assert_eq!(spec(), expected);
    }

    #[test]
    fn ids_share_the_namespace() {
        for id in [EX_CRAFTING_TERMINAL, EX_CRAFTING_TERMINAL_MENU] {
            assert_eq!(id, crate::addons::extendedae::id("ex_crafting_terminal"));
        }
    }
}
