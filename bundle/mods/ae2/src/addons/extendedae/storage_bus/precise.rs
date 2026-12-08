//! The precise bus screen (upstream `GuiPreciseStorageBus`): AE2's config grid with amounts and the storage mode button.

use super::rules::StorageMode;
use super::screen::{
    Button, CLIENT_ONLY, TEXT, Window, bar_place, button_tooltip, button_under, data_buttons, inside, layout, on_bar,
};
use super::{PRECISE_CARD_SLOTS, PRECISE_STORAGE_BUS_MENU, STORAGE_MODE};
use crate::api::menu::{
    CONFIG_CELL, PART_CLEAR, PART_PARTITION, PartScreen, client_config, client_part_setting, client_screen_data, draw_key,
    key_name, open_set_amount, register_part_screen, register_screen_pointer, send_part_setting, translate,
};
use crate::api::{AeKey, AmountFormat};
use mod_api::*;

const WINDOW: Window = Window {
    texture: "extendedae:gui/precise_storage_bus",
    height: 256.0,
    title: ("gui.expatternprovider.precise_storage_bus", "ME Precise Storage Bus"),
    title_y: 6.0,
    cards: PRECISE_CARD_SLOTS,
};
const CELLS: usize = 63;
/// The cells the texture draws; the rows below open with capacity cards.
const BASE_CELLS: usize = 18;
/// The mode button's place on the toolbar, after clear, partition and AE2's three toggles.
const MODE_BUTTON: usize = 5;
/// Upstream `EPPIcon` in symbols.png and the lang suffix, in `StorageMode` order.
const MODES: [([f32; 2], &str, &str); 6] = [
    ([0.0, 0.0], "default", "Default"),
    ([16.0, 16.0], "greater_equal", "Show Greater or Equal"),
    ([16.0, 0.0], "greater", "Show Greater"),
    ([0.0, 16.0], "equal", "Show Equal"),
    ([32.0, 0.0], "less", "Show Less"),
    ([32.0, 16.0], "less_equal", "Show Less or Equal"),
];
const SET_AMOUNT: (&str, &str) = ("gui.expatternprovider.precise_export_bus.set_amount", "Use mouse middle click to set amount");

fn cell_position(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * (i % 9) as f32, 34.0 + 18.0 * (i / 9) as f32]
}

fn cell_under(at: [f32; 2]) -> Option<usize> {
    (0..CELLS).find(|&i| {
        let [x, y] = cell_position(i);
        inside(at, [x, y, 16.0, 16.0])
    })
}

/// Menu data 0 is the open config cells.
fn open_cells(data: &[i32]) -> usize {
    data.first().map_or(BASE_CELLS, |&n| (n.max(0) as usize).clamp(BASE_CELLS, CELLS))
}

fn cell_button(cell: usize, action: i32) -> i32 {
    CONFIG_CELL | (cell as i32) << 3 | action
}

fn filled_cell(at: [f32; 2]) -> Option<(usize, AeKey, i64)> {
    let cell = cell_under(at).filter(|&i| i < open_cells(&client_screen_data()))?;
    client_config(cell).map(|(key, amount)| (cell, key, amount))
}

fn mode() -> StorageMode {
    StorageMode::read(client_part_setting(STORAGE_MODE).as_deref())
}

fn buttons() -> [Button; 5] {
    let [report, extract, access] = data_buttons();
    [
        (PART_CLEAR, [96.0, 0.0], "Clear", "Clear Config/Settings"),
        (PART_PARTITION, [32.0, 64.0], "Partition Storage", "Configures Partition based on currently stored items."),
        report,
        extract,
        access,
    ]
}

fn open() -> MenuScreenLayout {
    layout(WINDOW.height, WINDOW.cards)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    WINDOW.draw(host, d, o, &buttons());
    d.text_scaled(&translate(host, SET_AMOUNT.0, SET_AMOUNT.1), [o[0] + 10.0, o[1] + 24.8], 0.6, TEXT, false);
    let open = open_cells(&client_screen_data());
    for i in 0..CELLS {
        let [x, y] = cell_position(i);
        let (x, y) = (o[0] + x, o[1] + y);
        if i >= BASE_CELLS {
            d.fill([x - 1.0, y - 1.0, 18.0, 18.0], 0xFF37_3737);
            d.fill([x, y, 17.0, 17.0], 0xFFFF_FFFF);
            d.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
        }
        if i >= open {
            d.fill([x, y, 16.0, 16.0], 0x8040_4040);
        }
        if let Some((key, amount)) = client_config(i) {
            draw_key(host, d, &key, [x, y], Some(&key.format_amount(amount, AmountFormat::SlotLargeFont)));
        }
    }
    let [x, y] = bar_place(MODE_BUTTON);
    let dst = [o[0] + x, o[1] + y, 16.0, 16.0];
    let [u, v] = MODES[mode() as usize].0;
    d.sprite("ae2:gui/states", [240.0, 240.0, 16.0, 16.0], dst, None);
    d.sprite("extendedae:gui/symbols", [u, v, 16.0, 16.0], dst, None);
}

// Every press is taken, so AE2's storage bus screen under this one never sees it.
fn click(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    if on_bar(at, MODE_BUTTON) {
        send_part_setting(STORAGE_MODE, &(mode().step(right) as usize).to_string());
        return Some(Some(CLIENT_ONLY));
    }
    if let Some(cell) = cell_under(at) {
        let open = cell < open_cells(&client_screen_data());
        return Some(Some(if open { cell_button(cell, i32::from(right)) } else { CLIENT_ONLY }));
    }
    Some(button_under(&buttons(), at, right))
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    if on_bar(at, MODE_BUTTON) {
        let (_, suffix, fallback) = MODES[mode() as usize];
        lines.push(translate(host, &format!("gui.expatternprovider.precise_storage_bus.{suffix}"), fallback));
    } else if !button_tooltip(&buttons(), at, lines)
        && let Some((_, key, amount)) = filled_cell(at)
    {
        lines.push(key_name(host, &key));
        lines.push(format!("§7{}", key.format_amount(amount, AmountFormat::Full)));
        lines.push(format!("§7{}", translate(host, SET_AMOUNT.0, SET_AMOUNT.1)));
    }
    true
}

fn from_corner(screen: &ScreenView<'_>) -> [f32; 2] {
    [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]]
}

fn on_scroll(host: &mut dyn ClientHost, screen: &ScreenView<'_>, dy: f64) -> bool {
    let Some((cell, ..)) = filled_cell(from_corner(screen)).filter(|_| dy != 0.0) else { return false };
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host)) else { return false };
    menu.click_button(host, cell_button(cell, if dy > 0.0 { 2 } else { 3 }));
    true
}

fn on_drag(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>) -> bool {
    false
}

fn on_release() {}

fn on_middle(_host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> Option<i32> {
    let (cell, ..) = filled_cell(from_corner(screen))?;
    open_set_amount(cell);
    Some(CLIENT_ONLY)
}

pub(super) fn register() {
    register_part_screen(PRECISE_STORAGE_BUS_MENU, PartScreen { layout: open, draw, click, tooltip });
    register_screen_pointer(PRECISE_STORAGE_BUS_MENU, on_scroll, on_drag, on_release, on_middle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_is_seven_rows_from_upstreams_corner() {
        assert_eq!(cell_position(0), [8.0, 34.0]);
        assert_eq!(cell_position(62), [152.0, 142.0]);
        for i in 0..CELLS {
            let [x, y] = cell_position(i);
            assert_eq!(cell_under([x + 8.0, y + 8.0]), Some(i));
        }
        assert_eq!(cell_under([8.0, 161.0]), None);
    }

    #[test]
    fn capacity_cards_open_rows() {
        assert_eq!(open_cells(&[]), 18);
        assert_eq!(open_cells(&[27]), 27);
        assert_eq!(open_cells(&[99]), 63);
    }

    #[test]
    fn clicks_use_ae2s_config_button_ids() {
        assert_eq!(cell_button(62, 1), (1 << 20) | 62 << 3 | 1);
        assert_eq!(cell_button(0, 3), (1 << 20) | 3);
    }
}
