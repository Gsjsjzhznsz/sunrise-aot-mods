//! The Pattern Modifier (upstream `pattern_modifier`): an item menu that scales, edits, blanks and copies patterns.

mod actions;
mod inventory;
mod menu;
mod screen;

use actions::Action;
use mod_api::*;
use std::ops::Range;
use std::sync::Arc;

const ITEM: &str = "extendedae:pattern_modifier";
const MENU: &str = "extendedae:pattern_modifier";

const PATTERNS: Range<usize> = 0..27;
const TARGET: usize = 27;
const BLANKS: Range<usize> = 28..32;
const CLONE: usize = 32;
const REPLACE: usize = 33;
const WITH: usize = 34;
const SLOTS: usize = 35;

const MULTIPLY_PAGE: u8 = 0;
const REPLACE_PAGE: u8 = 1;
const CLONE_PAGE: u8 = 2;
const PAGES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    Page,
    Act(Action),
}

/// A button's menu button id is its index here.
const BUTTONS: [Button; 8] = [
    Button::Page,
    Button::Act(Action::Multiply(2)),
    Button::Act(Action::Multiply(10)),
    Button::Act(Action::Divide(2)),
    Button::Act(Action::Divide(10)),
    Button::Act(Action::Clear),
    Button::Act(Action::Replace),
    Button::Act(Action::Clone),
];

impl Button {
    fn id(self) -> Option<i32> {
        BUTTONS.iter().position(|&b| b == self).and_then(|i| i32::try_from(i).ok())
    }

    fn from_id(id: i32) -> Option<Self> {
        usize::try_from(id).ok().and_then(|i| BUTTONS.get(i)).copied()
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let item = r.item_key(ITEM);
    r.item_part(item, menu::ModifierItem);
    r.menu_part(MENU, menu::ModifierMenu);
    if let Err(e) = r.register_menu_screen(MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {MENU}: {e}");
    }
    crate::api::menu::register_server_tick(menu::tick);
}

pub(crate) fn forget_all() {
    menu::forget_all();
}

pub(crate) fn client_forget() {
    menu::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{Value, from_str};

    #[test]
    fn button_ids_round_trip() {
        for button in BUTTONS {
            assert_eq!(button.id().and_then(Button::from_id), Some(button));
        }
        assert_eq!(Button::from_id(-1), None);
        assert_eq!(Button::from_id(BUTTONS.len() as i32), None);
    }

    #[test]
    fn menu_type_has_the_slot_layout() {
        let menu: Value = from_str(include_str!("../../../../data/extendedae/sunrise/menu/pattern_modifier.json")).unwrap();
        assert_eq!(menu["slots"], SLOTS);
        assert_eq!(menu["data_slots"], 1);
        let limits = menu["owned_slots"].as_array().unwrap();
        assert_eq!(limits.len(), SLOTS);
        for (i, limit) in limits.iter().enumerate() {
            assert_eq!(*limit, if BLANKS.contains(&i) { 64 } else { 1 }, "slot {i}");
        }
    }
}
