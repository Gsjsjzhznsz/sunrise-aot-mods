//! ME Requester (`merequester`) Sunrise port, built on `crate::api` seams; upstream AlmostReliable/merequester (1.20.1-forge, LGPL-3.0-only).

use mod_api::{Registrar, RegistrationContext};

pub(crate) mod block;
pub(crate) mod compat;
pub(crate) mod logic;
pub(crate) mod terminal;
pub(crate) mod ui;

/// Manifest namespace for ME Requester blocks, items, menus, and assets.
pub const NS: &str = "merequester";

/// Block id for the ME Requester (slice 1).
pub const REQUESTER_BLOCK: &str = "merequester:requester";

/// Part item id for the ME Requester Terminal (slice 2).
pub const REQUESTER_TERMINAL_PART: &str = "merequester:requester_terminal";

/// Format a namespaced identifier under `merequester`.
pub fn id(path: &str) -> String {
    format!("{NS}:{path}")
}

/// Entry point called from `crate::addons::register` once `"merequester"` is in `RELEASED`.
pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    register_requester(r, cx);
    register_terminal(r, cx);
}

pub(crate) fn forget_all() {
    block::forget_all();
    ui::forget_all();
}

pub(crate) fn client_forget() {
    ui::client_forget();
}

pub(crate) fn player_logout(player: u128) {
    ui::player_logout(player);
}

fn register_requester(r: &mut dyn Registrar, cx: &RegistrationContext) {
    block::register(r, cx);
    ui::register(r, cx);
}

fn register_terminal(r: &mut dyn Registrar, cx: &RegistrationContext) {
    terminal::register(r, cx);
    ui::terminal::register(r, cx);
}

#[cfg(test)]
mod tests {
    use super::{NS, REQUESTER_BLOCK, REQUESTER_TERMINAL_PART, id};

    #[test]
    fn namespace_and_ids_are_consistent() {
        assert_eq!(NS, "merequester");
        assert_eq!(id("requester"), REQUESTER_BLOCK);
        assert_eq!(id("requester_terminal"), REQUESTER_TERMINAL_PART);
        assert!(crate::api::api_version().0 >= 1);
    }
}
