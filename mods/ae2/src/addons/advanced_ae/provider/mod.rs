//! The Advanced Pattern Providers (upstream `AdvPatternProviderLogic`'s hosts): AE2 serves them, the screens are here.

mod screen;

use crate::addons::advanced_ae::wire::{PART_MENU, PROVIDER, PROVIDER_MENU, SMALL_PROVIDER, SMALL_PROVIDER_MENU, SMALL_PROVIDER_PART};
use crate::api::hosts::{HostKind, HostSpec, register_host};
use crate::api::menu::register_part_screen;
use mod_api::{Registrar, RegistrationContext};
use std::sync::Arc;

fn specs() -> [HostSpec; 3] {
    [
        HostSpec::new(SMALL_PROVIDER, HostKind::PatternProvider { slots: 9 }).with_menu(SMALL_PROVIDER_MENU),
        HostSpec::new(PROVIDER, HostKind::PatternProvider { slots: 36 }).with_menu(PROVIDER_MENU),
        HostSpec::new(SMALL_PROVIDER_PART, HostKind::PatternProviderPart { slots: 9 }).with_menu(PART_MENU),
    ]
    .map(HostSpec::with_advanced_logic)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for spec in specs() {
        if let Err(e) = register_host(r, spec) {
            panic!("advanced_ae: register_host {}: {e:?}", spec.id);
        }
    }
    for menu in [SMALL_PROVIDER_MENU, PROVIDER_MENU, PART_MENU] {
        if let Err(e) = r.register_menu_screen(menu, Arc::new(screen::menu_screen)) {
            panic!("advanced_ae: register_menu_screen {menu}: {e:?}");
        }
    }
    // A cable bus part opens the bus's menu, so its screen is registered apart from the blocks'.
    register_part_screen(PART_MENU, screen::part_screen());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_hosts_have_the_advanced_logic_and_their_own_menus() {
        let expected = [
            HostSpec::new("advanced_ae:small_adv_pattern_provider", HostKind::PatternProvider { slots: 9 })
                .with_menu("advanced_ae:small_adv_pattern_provider")
                .with_advanced_logic(),
            HostSpec::new("advanced_ae:adv_pattern_provider", HostKind::PatternProvider { slots: 36 })
                .with_menu("advanced_ae:adv_pattern_provider")
                .with_advanced_logic(),
            HostSpec::new("advanced_ae:small_adv_pattern_provider_part", HostKind::PatternProviderPart { slots: 9 })
                .with_menu("advanced_ae:small_adv_pattern_provider_part")
                .with_advanced_logic(),
        ];
        assert_eq!(specs(), expected);
        assert!(specs().iter().all(|s| s.advanced));
    }
}
