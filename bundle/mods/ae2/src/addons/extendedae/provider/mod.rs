//! The Extended Pattern Provider (upstream `ex_pattern_provider`): AE2's pattern provider with 36 pattern slots.

use crate::api::hosts::{HostKind, HostSpec, register_host};
use crate::api::menu::{
    PROVIDER_BLOCKING, PROVIDER_LOCK, PROVIDER_SHOW_IN_ACCESS_TERMINAL, open_priority, state_button, translate,
};
use mod_api::{ClientHost, MenuScreen, MenuScreenLayout, MenuScreenOpen, Registrar, RegistrationContext, ScreenSlot, Text};
use std::sync::Arc;

/// The menu id the block opens (upstream registers it as `ae2:ex_pattern_provider`).
pub(crate) const EX_PATTERN_PROVIDER_MENU: &str = "extendedae:ex_pattern_provider";
/// Pattern slots, `0..PATTERN_SLOTS` of the container.
pub(crate) const PATTERN_SLOTS: usize = 36;
/// Return slots, `PATTERN_SLOTS..PATTERN_SLOTS + RETURN_SLOTS` of the container.
pub(crate) const RETURN_SLOTS: usize = 9;

const BACKGROUND: &str = "extendedae:gui/ex_pattern_provider";
const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 243.0;
const COLUMNS: usize = 9;
const PATTERNS_TOP: f32 = 42.0;
const RETURNS_TOP: f32 = 127.0;
const INVENTORY_Y: f32 = HEIGHT - 82.0;
const TEXT: u32 = 0xFF40_4040;
const CLIENT_ONLY: i32 = -1;
const TOOLBAR: [[f32; 2]; 3] = [[-18.0, 8.0], [-18.0, 28.0], [-18.0, 48.0]];
const PRIORITY_TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];
const LOCK_ICONS: [[f32; 2]; 5] = [[160.0, 0.0], [16.0, 0.0], [0.0, 0.0], [32.0, 0.0], [112.0, 0.0]];

fn spec() -> HostSpec {
    HostSpec::new(crate::addons::extendedae::EX_PATTERN_PROVIDER_BLOCK, HostKind::PatternProvider { slots: PATTERN_SLOTS })
        .with_menu(EX_PATTERN_PROVIDER_MENU)
}

/// The slot's top left: patterns in four rows of nine, then the return row.
fn slot_position(i: usize) -> [f32; 2] {
    if i < PATTERN_SLOTS {
        [8.0 + 18.0 * (i % COLUMNS) as f32, PATTERNS_TOP + 18.0 * (i / COLUMNS) as f32]
    } else {
        [8.0 + 18.0 * (i - PATTERN_SLOTS) as f32, RETURNS_TOP]
    }
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..PATTERN_SLOTS + RETURN_SLOTS)
            .map(|i| Some(ScreenSlot { position: slot_position(i), no_item_icon: None }))
            .collect(),
        inventory_x: 8.0,
        inventory_y: INVENTORY_Y,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn toolbar_rect(i: usize) -> [f32; 4] {
    [TOOLBAR[i][0], TOOLBAR[i][1], 16.0, 16.0]
}

fn draw(host: &dyn ClientHost, data: &[i32], d: &mut dyn mod_api::DrawContext, o: [f32; 2]) {
    d.sprite(BACKGROUND, [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    let label = |d: &mut dyn mod_api::DrawContext, key: &str, fallback: &str, y: f32| {
        d.text(&translate(host, key, fallback), [o[0] + 8.0, o[1] + y], TEXT, false);
    };
    label(d, "gui.expatternprovider.ex_pattern_provider", "ME Extended Pattern Provider", 6.0);
    label(d, "gui.ae2.Patterns", "Patterns", 31.0);
    label(d, "gui.ae2.ReturnInventory", "Return Inventory", 116.0);
    label(d, "container.inventory", "Inventory", HEIGHT - 93.0);
    // RestrictedInputSlot ENCODED_PATTERN's background icon (an item in the slot covers it).
    for i in 0..PATTERN_SLOTS {
        let at = slot_position(i);
        d.sprite("ae2:gui/states", [240.0, 112.0, 16.0, 16.0], [o[0] + at[0], o[1] + at[1], 16.0, 16.0], Some(0x60FF_FFFF));
    }
    let blocking = data.first().copied().unwrap_or(0) != 0;
    state_button(d, o, TOOLBAR[0], if blocking { [80.0, 16.0] } else { [64.0, 16.0] });
    state_button(d, o, TOOLBAR[1], LOCK_ICONS[data.get(1).copied().unwrap_or(0).clamp(0, 4) as usize]);
    let shown = data.get(3).copied().unwrap_or(0) != 0;
    state_button(d, o, TOOLBAR[2], if shown { [80.0, 80.0] } else { [64.0, 80.0] });
    d.gui_nine_slice("widget/button", [o[0] + PRIORITY_TAB[0], o[1] + PRIORITY_TAB[1], 22.0, 22.0], 0xFFFF_FFFF);
    d.sprite("ae2:gui/states", [32.0, 64.0, 16.0, 16.0], [o[0] + PRIORITY_TAB[0] + 3.0, o[1] + PRIORITY_TAB[1] + 3.0, 16.0, 16.0], None);
}

fn click(at: [f32; 2]) -> Option<i32> {
    let buttons = [PROVIDER_BLOCKING, PROVIDER_LOCK, PROVIDER_SHOW_IN_ACCESS_TERMINAL];
    if let Some(i) = (0..buttons.len()).find(|&i| inside(at, toolbar_rect(i))) {
        return Some(buttons[i]);
    }
    if inside(at, PRIORITY_TAB) {
        open_priority();
        return Some(CLIENT_ONLY);
    }
    None
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2]) -> Vec<String> {
    let tr = |key: &str, fallback: &str| translate(host, key, fallback);
    if inside(at, toolbar_rect(0)) {
        return vec![
            tr("gui.tooltips.ae2.InterfaceBlockingMode", "Blocking Mode"),
            "§7Do not push new inputs while a machine still holds a pattern's input".to_owned(),
        ];
    }
    if inside(at, toolbar_rect(1)) {
        return vec![tr("gui.tooltips.ae2.LockCraftingMode", "Lock Crafting")];
    }
    if inside(at, toolbar_rect(2)) {
        return vec![
            tr("gui.ae2.PatternAccessTerminal", "Pattern Access Terminal"),
            format!("§7{}", tr("gui.ae2.PatternAccessTerminalHint", "Show Or Hide on Pattern Access Terminal.")),
        ];
    }
    if inside(at, PRIORITY_TAB) {
        return vec![tr("gui.ae2.Priority", "Priority")];
    }
    Vec::new()
}

fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != EX_PATTERN_PROVIDER_MENU {
        return None;
    }
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, frame.data, d, frame.origin))
            .with_click(|_, frame, _right| click(frame.at))
            .with_tooltip(|host, frame, slot, lines| {
                if slot.is_none() && lines.is_empty() {
                    lines.extend(tooltip(host, frame.at).into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = register_host(r, spec()) {
        panic!("extendedae: register_host {}: {e:?}", spec().id);
    }
    if let Err(e) = r.register_menu_screen(EX_PATTERN_PROVIDER_MENU, Arc::new(menu_screen)) {
        panic!("extendedae: register_menu_screen {EX_PATTERN_PROVIDER_MENU}: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_is_a_36_slot_provider_with_its_own_menu() {
        let expected = HostSpec::new("extendedae:ex_pattern_provider", HostKind::PatternProvider { slots: 36 })
            .with_menu("extendedae:ex_pattern_provider");
        assert_eq!(spec(), expected);
    }

    #[test]
    fn layout_has_the_45_container_slots_where_upstream_puts_them() {
        let l = layout();
        assert_eq!(l.slots.len(), PATTERN_SLOTS + RETURN_SLOTS);
        assert_eq!(l.slots.len(), 45);
        let at = |i: usize| l.slots[i].as_ref().expect("slot shown").position;
        assert_eq!(at(0), [8.0, 42.0]);
        assert_eq!(at(35), [152.0, 96.0]);
        assert_eq!(at(36), [8.0, 127.0]);
        assert_eq!(at(44), [152.0, 127.0]);
        assert_eq!((l.width, l.height, l.inventory_x, l.inventory_y), (176.0, 243.0, 8.0, 161.0));
        assert!(l.own_labels && l.own_background);
    }

    #[test]
    fn slots_are_disjoint_and_inside_the_panel_above_the_inventory() {
        let rects: Vec<[f32; 2]> = (0..PATTERN_SLOTS + RETURN_SLOTS).map(slot_position).collect();
        for (i, a) in rects.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[0] + 16.0 <= WIDTH, "slot {i} leaves the panel sideways");
            assert!(a[1] >= 0.0 && a[1] + 16.0 <= HEIGHT - 83.0, "slot {i} reaches the inventory");
            for (j, b) in rects.iter().enumerate().skip(i + 1) {
                assert!(a[0] + 16.0 <= b[0] || b[0] + 16.0 <= a[0] || a[1] + 16.0 <= b[1] || b[1] + 16.0 <= a[1], "slots {i} and {j} overlap");
            }
        }
    }

    #[test]
    fn toolbar_and_priority_tab_clicks_send_the_ae2_button_ids() {
        assert_eq!(click([-10.0, 15.0]), Some(PROVIDER_BLOCKING));
        assert_eq!(click([-10.0, 35.0]), Some(PROVIDER_LOCK));
        assert_eq!(click([-10.0, 55.0]), Some(PROVIDER_SHOW_IN_ACCESS_TERMINAL));
        assert_eq!(click([-10.0, 70.0]), None);
        assert_eq!(click([100.0, 100.0]), None);
    }
}
