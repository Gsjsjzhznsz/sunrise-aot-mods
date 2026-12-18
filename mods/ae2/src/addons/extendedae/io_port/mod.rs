//! The Extended ME IO Port (upstream `ex_io_port`): AE2's IO port with five card slots and a faster transfer budget.

mod screen;

use crate::addons::extendedae::EX_IO_PORT;
use crate::api::hosts::{HostKind, HostSpec, register_host};
use mod_api::*;
use std::sync::Arc;

pub(crate) const EX_IO_PORT_MENU: &str = "extendedae:ex_io_port";
/// Upstream `TileExIOPort`: speed and redstone cards share five slots.
pub(crate) const CARD_SLOTS: usize = 5;
/// Items a tick by acceleration cards installed: `2048 × [1, 2, 8, 32, 128, 512]`.
pub(crate) const BUDGET: [i64; 6] = [2048, 4096, 16384, 65536, 262144, 1048576];

fn spec() -> HostSpec {
    HostSpec::new(EX_IO_PORT, HostKind::IoPort { card_slots: CARD_SLOTS, budget: BUDGET }).with_menu(EX_IO_PORT_MENU)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let spec = spec();
    if let Err(e) = register_host(r, spec) {
        panic!("extendedae: register_host {}: {e:?}", spec.id);
    }
    if let Err(e) = r.register_menu_screen(EX_IO_PORT_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_IO_PORT_MENU}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_a_five_card_io_port_with_its_own_menu() {
        let spec = spec();
        assert_eq!(spec, HostSpec::new("extendedae:ex_io_port", HostKind::IoPort { card_slots: 5, budget: BUDGET }).with_menu("extendedae:ex_io_port"));
    }

    #[test]
    fn budget_is_2048_times_the_upstream_speed_table() {
        let table: [i64; 6] = [1, 2, 8, 32, 128, 512];
        assert_eq!(BUDGET, table.map(|n| 2048 * n));
        assert!(BUDGET.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn menu_data_file_has_the_seventeen_slots_and_four_data_slots() {
        let data = include_str!("../../../../data/extendedae/sunrise/menu/ex_io_port.json");
        assert!(data.contains(&format!("\"slots\": {}", 12 + CARD_SLOTS)));
        assert!(data.contains("\"data_slots\": 4"));
    }
}
