//! The Extended Molecular Assembler (upstream `ex_molecular_assembler`): eight crafting jobs at twice AE2's speed.

mod screen;

use crate::addons::extendedae::EX_MOLECULAR_ASSEMBLER;
use crate::api::hosts::{HostKind, HostSpec, register_host};
use mod_api::*;
use std::sync::Arc;

const EX_MOLECULAR_ASSEMBLER_MENU: &str = "extendedae:ex_molecular_assembler";
const THREADS: usize = 8;
const SPEED: u32 = 2;

fn spec() -> HostSpec {
    HostSpec::new(EX_MOLECULAR_ASSEMBLER, HostKind::MolecularAssembler { threads: THREADS, speed: SPEED }).with_menu(EX_MOLECULAR_ASSEMBLER_MENU)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let spec = spec();
    if let Err(e) = register_host(r, spec) {
        panic!("extendedae: register_host {}: {e:?}", spec.id);
    }
    if let Err(e) = r.register_menu_screen(EX_MOLECULAR_ASSEMBLER_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_MOLECULAR_ASSEMBLER_MENU}: {e}");
    }
}

pub(crate) fn client_forget() {
    screen::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_an_eight_thread_double_speed_assembler_with_its_own_menu() {
        let expected = HostSpec::new("extendedae:ex_molecular_assembler", HostKind::MolecularAssembler { threads: 8, speed: 2 })
            .with_menu("extendedae:ex_molecular_assembler");
        assert_eq!(spec(), expected);
    }
}
