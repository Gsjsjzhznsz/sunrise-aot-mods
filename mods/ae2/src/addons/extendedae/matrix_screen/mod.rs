//! The Assembler Matrix menu screen (upstream `GuiAssemblerMatrix`): the core serves the menu, this draws and clicks it.

mod screen;
mod search;

use crate::api::menu::{register_screen_input, register_screen_pointer};
use mod_api::{Registrar, RegistrationContext};
use std::sync::Arc;

/// The menu id the matrix rule opens (upstream registers it as `ae2:assembler_matrix`).
pub(crate) const MATRIX_MENU: &str = "extendedae:assembler_matrix";

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = r.register_menu_screen(MATRIX_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {MATRIX_MENU}: {e:?}");
    }
    register_screen_input(MATRIX_MENU, screen::on_key, screen::on_char, None);
    register_screen_pointer(MATRIX_MENU, screen::on_scroll, screen::on_drag, screen::on_release, screen::on_middle);
}

pub(crate) fn client_forget() {
    screen::forget();
}
