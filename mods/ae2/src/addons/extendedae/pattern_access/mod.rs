//! The ME Extended Pattern Access Terminal (upstream `ex_pattern_access_part`): its own screen; AE2 serves the menu.

mod highlight;
mod screen;
mod search;

use crate::api::hosts::{HostKind, HostSpec, register_host};
use crate::api::menu::{
    PartScreen, register_part_screen, register_screen_input, register_screen_pointer, register_world_overlay,
};
use mod_api::{Registrar, RegistrationContext};
use std::sync::Arc;

/// The menu id the terminal opens (upstream registers it as `ae2:ex_pattern_access_terminal`).
pub(crate) const EX_PATTERN_ACCESS_MENU: &str = "extendedae:ex_pattern_access_terminal";

fn spec() -> HostSpec {
    HostSpec::new(crate::addons::extendedae::EX_PATTERN_ACCESS_PART, HostKind::PatternAccessTerminal)
        .with_menu(EX_PATTERN_ACCESS_MENU)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = register_host(r, spec()) {
        panic!("extendedae: register_host {}: {e:?}", spec().id);
    }
    if let Err(e) = r.register_menu_screen(EX_PATTERN_ACCESS_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_PATTERN_ACCESS_MENU}: {e:?}");
    }
    // A cable bus part opens the bus's menu, so its screen is registered apart from the flat block's.
    register_part_screen(
        EX_PATTERN_ACCESS_MENU,
        PartScreen { layout: screen::layout, draw: screen::draw, click: screen::click, tooltip: screen::tooltip },
    );
    register_input(EX_PATTERN_ACCESS_MENU);
    register_world_overlay(highlight::draw);
}

/// Keyboard and pointer handlers the pattern editor's search and scrolling need, for any menu that shows it.
pub(crate) fn register_input(menu: &'static str) {
    register_screen_input(menu, screen::on_key, screen::on_char, Some(highlight::tick));
    register_screen_pointer(menu, screen::on_scroll, screen::on_drag, screen::on_release, screen::on_middle);
}

pub(crate) fn client_forget() {
    screen::forget();
    highlight::forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_an_access_terminal_with_its_own_menu() {
        let expected = HostSpec::new("extendedae:ex_pattern_access_part", HostKind::PatternAccessTerminal)
            .with_menu("extendedae:ex_pattern_access_terminal");
        assert_eq!(spec(), expected);
    }
}
