//! The wireless extended terminals (upstream `wireless_ex_ct`, `wireless_ex_pat`): AE2 serves their menus and screens.

use crate::addons::extendedae::terminal::EX_CRAFTING_TERMINAL;
use crate::addons::extendedae::{EX_PATTERN_ACCESS_PART, pattern_access};
use crate::api::hosts::{ItemHostSpec, register_item_host};
use mod_api::{Registrar, RegistrationContext};

// Each menu id equals its item id: AE2's screen looks an item menu's crafting grid and modes up by that id.
const WIRELESS_EX_CT: &str = "extendedae:wireless_ex_ct";
const WIRELESS_EX_PAT: &str = "extendedae:wireless_ex_pat";

const EX_CT: ItemHostSpec = ItemHostSpec {
    id: WIRELESS_EX_CT,
    base: "ae2:wireless_crafting_terminal",
    menu: WIRELESS_EX_CT,
    own_slots: 9,
    terminal: EX_CRAFTING_TERMINAL,
};

const EX_PAT: ItemHostSpec = ItemHostSpec {
    id: WIRELESS_EX_PAT,
    base: "ae2:wireless_terminal",
    menu: WIRELESS_EX_PAT,
    own_slots: 0,
    terminal: EX_PATTERN_ACCESS_PART,
};

/// Runs after `terminal` and `pattern_access`, whose hosts the specs name.
pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for spec in [EX_CT, EX_PAT] {
        if let Err(e) = register_item_host(r, spec) {
            panic!("extendedae: register_item_host {}: {e:?}", spec.id);
        }
    }
    pattern_access::register_input(EX_PAT.menu);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{Value, from_str};

    #[test]
    fn the_crafting_terminal_is_a_wireless_crafting_terminal_with_its_grid() {
        assert_eq!(
            EX_CT,
            ItemHostSpec {
                id: "extendedae:wireless_ex_ct",
                base: "ae2:wireless_crafting_terminal",
                menu: "extendedae:wireless_ex_ct",
                own_slots: 9,
                terminal: "extendedae:ex_crafting_terminal",
            }
        );
    }

    #[test]
    fn the_pattern_terminal_is_a_wireless_terminal_with_no_slots_of_its_own() {
        assert_eq!(
            EX_PAT,
            ItemHostSpec {
                id: "extendedae:wireless_ex_pat",
                base: "ae2:wireless_terminal",
                menu: "extendedae:wireless_ex_pat",
                own_slots: 0,
                terminal: "extendedae:ex_pattern_access_part",
            }
        );
    }

    #[test]
    fn each_menu_holds_the_items_slots_and_two_cards() {
        let menus = [
            (EX_CT, include_str!("../../../../data/extendedae/sunrise/menu/wireless_ex_ct.json")),
            (EX_PAT, include_str!("../../../../data/extendedae/sunrise/menu/wireless_ex_pat.json")),
        ];
        for (spec, json) in menus {
            let menu: Value = from_str(json).unwrap();
            let owned = menu["owned_slots"].as_array().unwrap().len();
            assert_eq!(owned, spec.own_slots + 2, "{}", spec.menu);
            assert_eq!(menu["slots"].as_u64(), Some(owned as u64), "{}", spec.menu);
        }
    }
}
