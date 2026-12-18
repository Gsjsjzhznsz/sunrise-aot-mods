//! The Extended ME Drive (upstream `ex_drive`, `GuiExDrive`): AE2's drive with 20 cell slots.

use crate::addons::extendedae::EX_DRIVE;
use crate::api::hosts::{HostKind, HostSpec, register_host};
use crate::api::menu::{open_priority, translate};
use mod_api::{ClientHost, DrawContext, MenuScreen, MenuScreenLayout, MenuScreenOpen, Registrar, RegistrationContext, ScreenSlot, Text};
use std::sync::Arc;

const EX_DRIVE_MENU: &str = "extendedae:ex_drive";
const CELL_SLOTS: usize = 20;

const BACKGROUND: &str = "extendedae:gui/ex_drive";
const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 199.0;
const GROUP_X: [f32; 2] = [34.0, 109.0];
const GROUP_SLOTS: usize = CELL_SLOTS / GROUP_X.len();
const CELLS_TOP: f32 = 16.0;
const TEXT: u32 = 0xFF40_4040;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const PRIORITY_TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];

fn spec() -> HostSpec {
    HostSpec::new(EX_DRIVE, HostKind::Drive { slots: CELL_SLOTS }).with_menu(EX_DRIVE_MENU)
}

/// Two groups of two columns by five rows, filled row by row.
fn slot_position(i: usize) -> [f32; 2] {
    let cell = i % GROUP_SLOTS;
    [GROUP_X[i / GROUP_SLOTS] + 18.0 * (cell % 2) as f32, CELLS_TOP + 18.0 * (cell / 2) as f32]
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..CELL_SLOTS).map(|i| Some(ScreenSlot { position: slot_position(i), no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn on_priority_tab(at: [f32; 2]) -> bool {
    let [x, y, w, h] = PRIORITY_TAB;
    at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let [x, y, w, h] = PRIORITY_TAB;
    d.sprite(BACKGROUND, [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    d.text(&translate(host, "gui.expatternprovider.ex_drive", "ME Extended Drive"), [o[0] + 8.0, o[1] + 6.0], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + HEIGHT - 93.0], TEXT, false);
    d.gui_nine_slice("widget/button", [o[0] + x, o[1] + y, w, h], 0xFFFF_FFFF);
    d.sprite("ae2:gui/states", [32.0, 64.0, 16.0, 16.0], [o[0] + x + 3.0, o[1] + y + 3.0, 16.0, 16.0], None);
}

fn click(at: [f32; 2]) -> Option<i32> {
    on_priority_tab(at).then(|| {
        open_priority();
        CLIENT_ONLY
    })
}

fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.origin))
            .with_click(|_, frame, _right| click(frame.at))
            .with_tooltip(|host, frame, slot, lines| {
                if slot.is_none() && lines.is_empty() && on_priority_tab(frame.at) {
                    lines.push((Text::literal(translate(host, "gui.ae2.Priority", "Priority")), u32::MAX));
                }
            }),
    )
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let spec = spec();
    if let Err(e) = register_host(r, spec) {
        panic!("extendedae: register_host {}: {e:?}", spec.id);
    }
    if let Err(e) = r.register_menu_screen(EX_DRIVE_MENU, Arc::new(menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_DRIVE_MENU}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_a_20_slot_drive_with_its_own_menu() {
        let expected = HostSpec::new("extendedae:ex_drive", HostKind::Drive { slots: 20 }).with_menu("extendedae:ex_drive");
        assert_eq!(spec(), expected);
    }

    #[test]
    fn layout_has_the_20_cells_where_upstream_puts_them() {
        let l = layout();
        assert_eq!(l.slots.len(), 20);
        let at = |i: usize| l.slots[i].as_ref().expect("slot shown").position;
        assert_eq!(at(0), [34.0, 16.0]);
        assert_eq!(at(1), [52.0, 16.0]);
        assert_eq!(at(2), [34.0, 34.0]);
        assert_eq!(at(9), [52.0, 88.0]);
        assert_eq!(at(10), [109.0, 16.0]);
        assert_eq!(at(19), [127.0, 88.0]);
        assert_eq!((l.width, l.height, l.inventory_x, l.inventory_y), (176.0, 199.0, 8.0, 117.0));
        assert!(l.own_labels && l.own_background);
    }

    #[test]
    fn only_the_priority_tab_takes_a_click() {
        assert!(on_priority_tab([154.0, 0.0]) && on_priority_tab([175.0, 21.0]));
        assert!(!on_priority_tab([153.0, 0.0]) && !on_priority_tab([154.0, 22.0]));
        assert_eq!(click([100.0, 50.0]), None);
    }
}
