//! The precise and threshold export buses' screen: AE2's bus screen with a 63-cell grid that keeps amounts, and a mode button.

use super::{PRECISE_EXPORT_BUS_MENU, THRESHOLD_EXPORT_BUS_MENU, WIDTH, card_slots, inside, logic};
use crate::api::AmountFormat;
use crate::api::menu::{
    CONFIG_CELL, PART_BACK, PART_CRAFT_ONLY, PART_REDSTONE, PART_SCHEDULE, PartScreen, client_config, client_part_setting, client_screen_data, draw_key,
    key_name, open_set_amount, register_part_screen, register_screen_pointer, send_part_setting, side_panel, translate,
};
use mod_api::*;
use std::sync::{Mutex, MutexGuard, PoisonError};

const HEIGHT: f32 = 251.0;
const CELLS: usize = 63;
const DEFAULT_OPEN: usize = 18;
const TEXT: u32 = 0xFF40_4040;
/// A button the server ignores: the press only had a client side.
const CLIENT_ONLY: i32 = -1;
/// Frames a pressed mode shows before the server's value is taken again.
const SHOW_PRESSED_FRAMES: u32 = 40;
const STATES: &str = "ae2:gui/states";

type Words = (&'static str, &'static str);

struct Mode {
    glyph: &'static str,
    words: Words,
}

struct Grid {
    title: Words,
    setting: &'static str,
    cards: usize,
    modes: [Mode; 2],
}

const PRECISE: usize = 0;
const THRESHOLD: usize = 1;

const GRIDS: [Grid; 2] = [
    Grid {
        title: ("gui.expatternprovider.precise_export_bus", "ME Precise Export Bus"),
        setting: logic::MODE,
        cards: 5,
        modes: [
            Mode { glyph: "=", words: ("gui.expatternprovider.precise_export_bus.exact", "Exact Amount") },
            Mode { glyph: "+", words: ("gui.expatternprovider.precise_export_bus.batch", "Batch Output") },
        ],
    },
    Grid {
        title: ("gui.expatternprovider.threshold_export_bus", "ME Threshold Export Bus"),
        setting: logic::CMOD,
        cards: 5,
        modes: [
            Mode { glyph: ">", words: ("gui.expatternprovider.threshold_export_bus.greater", "Work when above threshold") },
            Mode { glyph: "<", words: ("gui.expatternprovider.threshold_export_bus.lower", "Work when below threshold") },
        ],
    },
];

const SET_AMOUNT_HINT: Words = ("gui.expatternprovider.precise_export_bus.set_amount", "Use mouse middle click to set amount");

const REDSTONE_MODES: [&str; 3] = ["Active with signal", "Active without signal", "Active once per pulse"];
const SCHEDULING_MODES: [&str; 3] = [
    "Export the first item until the network is empty, then try the next ones.",
    "Export using round robin mode.",
    "Export items in random mode.",
];

pub(super) fn register() {
    for (menu, screen) in [
        (PRECISE_EXPORT_BUS_MENU, PartScreen { layout: layout::<PRECISE>, draw: draw::<PRECISE>, click: click::<PRECISE>, tooltip: tooltip::<PRECISE> }),
        (THRESHOLD_EXPORT_BUS_MENU, PartScreen { layout: layout::<THRESHOLD>, draw: draw::<THRESHOLD>, click: click::<THRESHOLD>, tooltip: tooltip::<THRESHOLD> }),
    ] {
        register_part_screen(menu, screen);
        register_screen_pointer(menu, on_scroll, on_drag, on_release, on_middle);
    }
}

// ---- Geometry

fn cell_position(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * (i % 9) as f32, 29.0 + 18.0 * (i / 9) as f32]
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn cell_under(at: [f32; 2]) -> Option<usize> {
    (0..CELLS).find(|&i| inside(at, square(cell_position(i))))
}

fn toolbar_place(n: usize) -> [f32; 2] {
    [-20.0, 8.0 + 20.0 * n as f32]
}

/// Menu data 0 is the open cells.
fn open_cells(data: &[i32]) -> usize {
    data.first().map_or(DEFAULT_OPEN, |&n| n.clamp(0, CELLS as i32) as usize)
}

// ---- The toolbar

#[derive(Debug, PartialEq)]
enum Action {
    Button(i32),
    Mode(i64),
}

#[derive(Debug, PartialEq)]
enum Icon {
    State([f32; 2]),
    Glyph(&'static str),
}

enum Value {
    Plain(&'static str),
    Lang(Words),
}

struct Item {
    action: Action,
    icon: Icon,
    title: &'static str,
    value: Value,
}

/// IOBusScreen's buttons that show with these menu data (redstone, crafting, scheduling), then the mode.
fn toolbar(grid: &Grid, data: &[i32], mode: i64) -> Vec<Item> {
    let at = |i: usize| data.get(i).copied().unwrap_or(-1);
    let mut items = Vec::new();
    if at(1) >= 0 {
        let v = at(1).clamp(0, 2) as usize;
        items.push(Item {
            action: Action::Button(PART_REDSTONE),
            icon: Icon::State([[16.0, 0.0], [0.0, 0.0], [32.0, 0.0]][v]),
            title: "Redstone Mode",
            value: Value::Plain(REDSTONE_MODES[v]),
        });
    }
    if at(4) >= 0 {
        let only = at(4) != 0;
        items.push(Item {
            action: Action::Button(PART_CRAFT_ONLY),
            icon: Icon::State(if only { [48.0, 16.0] } else { [32.0, 16.0] }),
            title: "Crafting Behavior",
            value: Value::Plain(if only { "Do not use stocked items, only craft items while exporting." } else { "Use stocked items, or craft items while exporting." }),
        });
    }
    let v = at(2).clamp(0, 2) as usize;
    items.push(Item {
        action: Action::Button(PART_SCHEDULE),
        icon: Icon::State([[0.0, 240.0], [16.0, 240.0], [32.0, 240.0]][v]),
        title: "Scheduling Mode",
        value: Value::Plain(SCHEDULING_MODES[v]),
    });
    let now = usize::from(mode == 1);
    items.push(Item { action: Action::Mode(1 - now as i64), icon: Icon::Glyph(grid.modes[now].glyph), title: grid.title.1, value: Value::Lang(grid.modes[now].words) });
    items
}

fn toolbar_hit(items: &[Item], at: [f32; 2]) -> Option<&Item> {
    items.iter().enumerate().find(|(n, _)| inside(at, square(toolbar_place(*n)))).map(|(_, item)| item)
}

// ---- The mode as the player last pressed it

struct Pressed {
    value: i64,
    frames: u32,
}

static PRESSED: Mutex<Option<Pressed>> = Mutex::new(None);

fn pressed() -> MutexGuard<'static, Option<Pressed>> {
    PRESSED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn client_forget() {
    *pressed() = None;
}

fn parse_mode(setting: Option<String>) -> Option<i64> {
    setting.and_then(|v| v.trim().parse().ok())
}

/// The mode to show: the player's press until the server's value agrees with it or the press is old.
fn shown_mode(streamed: Option<i64>, pressed: &mut Option<Pressed>, frame: bool) -> i64 {
    if let Some(p) = pressed.as_mut() {
        if streamed == Some(p.value) || p.frames == 0 {
            *pressed = None;
        } else if frame {
            p.frames -= 1;
        }
    }
    pressed.as_ref().map(|p| p.value).or(streamed).unwrap_or(0)
}

fn current_mode(grid: &Grid, frame: bool) -> i64 {
    shown_mode(parse_mode(client_part_setting(grid.setting)), &mut pressed(), frame)
}

// ---- The screen

fn layout<const K: usize>() -> MenuScreenLayout {
    *pressed() = None;
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: card_slots(GRIDS[K].cards),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn draw_slot(d: &mut dyn DrawContext, [x, y]: [f32; 2]) {
    d.fill([x - 1.0, y - 1.0, 18.0, 18.0], 0xFF37_3737);
    d.fill([x, y, 17.0, 17.0], 0xFFFF_FFFF);
    d.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
}

fn amount(key: &crate::api::AeKey, n: i64) -> String {
    key.format_amount(n, AmountFormat::SlotLargeFont)
}

fn draw<const K: usize>(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let grid = &GRIDS[K];
    let data = client_screen_data();
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("ae2:gui/storagebus", [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    for i in DEFAULT_OPEN..CELLS {
        draw_slot(d, point(cell_position(i)));
    }
    for i in open_cells(&data)..CELLS {
        d.fill([point(cell_position(i))[0], point(cell_position(i))[1], 16.0, 16.0], 0x8040_4040);
    }
    side_panel(d, o, WIDTH, grid.cards);
    d.text(&translate(host, grid.title.0, grid.title.1), point([8.0, 6.0]), TEXT, false);
    d.text_scaled(&translate(host, SET_AMOUNT_HINT.0, SET_AMOUNT_HINT.1), point([10.0, 17.0]), 0.6, TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    for i in 0..CELLS {
        if let Some((key, n)) = client_config(i) {
            draw_key(host, d, &key, point(cell_position(i)), Some(&amount(&key, n)));
        }
    }
    for (n, item) in toolbar(grid, &data, current_mode(grid, true)).iter().enumerate() {
        let place = toolbar_place(n);
        match item.icon {
            Icon::State(icon) => crate::api::menu::state_button(d, o, place, icon),
            Icon::Glyph(glyph) => {
                d.sprite(STATES, [240.0, 240.0, 16.0, 16.0], [o[0] + place[0], o[1] + place[1], 16.0, 16.0], None);
                d.text(glyph, [o[0] + place[0] + (16.0 - d.text_width(glyph)) / 2.0, o[1] + place[1] + 4.0], TEXT, false);
            }
        }
    }
}

fn click<const K: usize>(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    press::<K>(&client_screen_data(), current_mode(&GRIDS[K], false), at, right)
}

/// A press at `at`: a button for the server, `Some(None)` for one only the client acts on, `None` for one it passes.
fn press<const K: usize>(data: &[i32], mode: i64, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let grid = &GRIDS[K];
    if let Some(item) = toolbar_hit(&toolbar(grid, data, mode), at) {
        return Some(match item.action {
            Action::Button(id) => Some(if right { id | PART_BACK } else { id }),
            Action::Mode(next) => {
                *pressed() = Some(Pressed { value: next, frames: SHOW_PRESSED_FRAMES });
                send_part_setting(grid.setting, &next.to_string());
                None
            }
        });
    }
    let cell = cell_under(at)?;
    Some((cell < open_cells(data)).then_some(CONFIG_CELL | ((cell as i32) << 3) | i32::from(right)))
}

fn tooltip<const K: usize>(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let grid = &GRIDS[K];
    let data = client_screen_data();
    if let Some(item) = toolbar_hit(&toolbar(grid, &data, current_mode(grid, false)), at) {
        let value = match item.value {
            Value::Plain(text) => text.to_owned(),
            Value::Lang(words) => translate(host, words.0, words.1),
        };
        match item.icon {
            Icon::Glyph(_) => lines.push(value),
            Icon::State(_) => lines.extend([item.title.to_owned(), format!("§7{value}")]),
        }
        return true;
    }
    let Some(cell) = cell_under(at).filter(|&i| i < open_cells(&data)) else { return false };
    let Some((key, n)) = client_config(cell) else { return false };
    lines.extend([key_name(host, &key), format!("§7{}", key.format_amount(n, AmountFormat::Full)), format!("§7{}", translate(host, SET_AMOUNT_HINT.0, SET_AMOUNT_HINT.1))]);
    true
}

// ---- Pointer input

fn on_scroll(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, _dy: f64) -> bool {
    false
}

fn on_drag(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>) -> bool {
    false
}

fn on_release() {}

/// The middle button over a configured cell opens the set-amount screen, as upstream's pick-item hotkey does.
fn on_middle(_host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> Option<i32> {
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    let cell = cell_under(at).filter(|&i| i < open_cells(&client_screen_data()) && client_config(i).is_some())?;
    open_set_amount(cell);
    Some(CLIENT_ONLY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(p: [f32; 2]) -> [f32; 2] {
        [p[0] + 8.0, p[1] + 8.0]
    }

    /// Menu data of an export bus with a Redstone and a Crafting Card, 27 cells open.
    const FULL: [i32; 9] = [27, 1, 2, 0, 1, -1, 0, 0, 0];
    /// Menu data of an export bus with no card but its 18 cells.
    const BARE: [i32; 9] = [18, -1, 0, 0, -1, -1, 0, 0, 0];

    fn serial() -> MutexGuard<'static, ()> {
        static GUARD: Mutex<()> = Mutex::new(());
        GUARD.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn the_layout_is_ae2s_251_pixel_bus_screen_with_five_card_slots() {
        let _serial = serial();
        for k in [layout::<PRECISE>(), layout::<THRESHOLD>()] {
            assert_eq!((k.width, k.height, k.inventory_y, k.inventory_x), (176.0, 251.0, 169.0, 8.0));
            assert_eq!(k.slots.len(), 5);
            assert_eq!(k.slots[4].as_ref().unwrap().position, [186.0, 80.0]);
        }
    }

    #[test]
    fn cells_sit_in_nine_columns_from_8_29() {
        assert_eq!((cell_position(0), cell_position(8), cell_position(9), cell_position(62)), ([8.0, 29.0], [152.0, 29.0], [8.0, 47.0], [152.0, 137.0]));
        for i in 0..CELLS {
            assert_eq!(cell_under(centre(cell_position(i))), Some(i));
        }
        assert_eq!(cell_under([7.0, 29.0]), None);
        assert_eq!(cell_under([24.0, 29.0]), None);
        assert_eq!(cell_under([8.0, 154.0]), None);
    }

    #[test]
    fn open_cells_come_from_menu_data_zero() {
        assert_eq!((open_cells(&[]), open_cells(&[27]), open_cells(&[63]), open_cells(&[99]), open_cells(&[-4])), (18, 27, 63, 63, 0));
    }

    #[test]
    fn the_toolbar_shows_the_redstone_and_crafting_buttons_only_with_their_cards() {
        let kinds = |data: &[i32]| toolbar(&GRIDS[PRECISE], data, 0).into_iter().map(|i| i.action).collect::<Vec<_>>();
        assert_eq!(kinds(&FULL), [Action::Button(PART_REDSTONE), Action::Button(PART_CRAFT_ONLY), Action::Button(PART_SCHEDULE), Action::Mode(1)]);
        assert_eq!(kinds(&BARE), [Action::Button(PART_SCHEDULE), Action::Mode(1)]);
        assert_eq!(kinds(&[]), [Action::Button(PART_SCHEDULE), Action::Mode(1)]);
        assert_eq!(kinds(&[18, 0, 0, 0, -1])[0], Action::Button(PART_REDSTONE));
    }

    #[test]
    fn toolbar_icons_follow_ae2s_settings() {
        let icons = |data: &[i32]| toolbar(&GRIDS[THRESHOLD], data, 0).into_iter().map(|i| i.icon).collect::<Vec<_>>();
        assert_eq!(icons(&FULL), [Icon::State([0.0, 0.0]), Icon::State([48.0, 16.0]), Icon::State([32.0, 240.0]), Icon::Glyph(">")]);
        assert_eq!(icons(&[18, 0, 1, 0, 0]), [Icon::State([16.0, 0.0]), Icon::State([32.0, 16.0]), Icon::State([16.0, 240.0]), Icon::Glyph(">")]);
    }

    #[test]
    fn the_mode_button_shows_the_mode_and_writes_the_other() {
        let mode_of = |grid: usize, mode: i64| {
            let item = toolbar(&GRIDS[grid], &BARE, mode).pop().unwrap();
            let Value::Lang(words) = item.value else { panic!("a mode is worded by the lang") };
            (item.icon, item.action, words.1)
        };
        assert_eq!(mode_of(PRECISE, 0), (Icon::Glyph("="), Action::Mode(1), "Exact Amount"));
        assert_eq!(mode_of(PRECISE, 1), (Icon::Glyph("+"), Action::Mode(0), "Batch Output"));
        assert_eq!(mode_of(THRESHOLD, 0), (Icon::Glyph(">"), Action::Mode(1), "Work when above threshold"));
        assert_eq!(mode_of(THRESHOLD, 1), (Icon::Glyph("<"), Action::Mode(0), "Work when below threshold"));
        assert_eq!(mode_of(THRESHOLD, 7).1, Action::Mode(1));
    }

    #[test]
    fn the_modes_write_the_settings_their_logic_declares() {
        use crate::api::hosts::BusLogic;
        assert_eq!([GRIDS[PRECISE].setting], logic::PreciseBus.settings());
        assert_eq!([GRIDS[THRESHOLD].setting], logic::ThresholdBus.settings());
    }

    #[test]
    fn presses_on_the_toolbar_send_ae2s_buttons_and_right_presses_the_one_before() {
        let _serial = serial();
        let at = |n: usize| centre(toolbar_place(n));
        assert_eq!(press::<PRECISE>(&FULL, 0, at(0), false), Some(Some(PART_REDSTONE)));
        assert_eq!(press::<PRECISE>(&FULL, 0, at(0), true), Some(Some(PART_REDSTONE | PART_BACK)));
        assert_eq!(press::<PRECISE>(&FULL, 0, at(1), false), Some(Some(PART_CRAFT_ONLY)));
        assert_eq!(press::<PRECISE>(&FULL, 0, at(2), true), Some(Some(PART_SCHEDULE | PART_BACK)));
        assert_eq!(press::<PRECISE>(&BARE, 0, at(0), false), Some(Some(PART_SCHEDULE)));
        assert_eq!(press::<PRECISE>(&BARE, 0, [-21.0, 8.0], false), None);
        assert_eq!(press::<PRECISE>(&BARE, 0, [-20.0, 28.0 + 16.0], false), None);
    }

    #[test]
    fn the_mode_press_is_the_clients_and_shows_at_once() {
        let _serial = serial();
        layout::<THRESHOLD>();
        assert_eq!(press::<THRESHOLD>(&BARE, 0, centre(toolbar_place(1)), false), Some(None));
        assert_eq!(pressed().as_ref().map(|p| p.value), Some(1));
        assert_eq!(shown_mode(Some(0), &mut pressed(), false), 1);
        assert_eq!(shown_mode(Some(1), &mut pressed(), false), 1);
        assert!(pressed().is_none());
        assert_eq!(shown_mode(Some(0), &mut pressed(), false), 0);
    }

    #[test]
    fn client_forget_drops_a_pressed_mode() {
        let _serial = serial();
        *pressed() = Some(Pressed { value: 1, frames: SHOW_PRESSED_FRAMES });
        client_forget();
        assert!(pressed().is_none());
    }

    #[test]
    fn a_press_the_server_never_took_expires() {
        let mut held = Some(Pressed { value: 1, frames: 2 });
        assert_eq!(shown_mode(Some(0), &mut held, true), 1);
        assert_eq!(shown_mode(Some(0), &mut held, true), 1);
        assert_eq!(shown_mode(Some(0), &mut held, true), 0);
        assert!(held.is_none());
        assert_eq!(shown_mode(None, &mut None, true), 0);
        assert_eq!((parse_mode(Some(" 1 ".to_owned())), parse_mode(Some("x".to_owned())), parse_mode(None)), (Some(1), None, None));
    }

    #[test]
    fn a_press_on_an_open_cell_is_ae2s_config_cell_button() {
        let _serial = serial();
        let cell = |i: usize| centre(cell_position(i));
        assert_eq!(press::<PRECISE>(&FULL, 0, cell(0), false), Some(Some(CONFIG_CELL)));
        assert_eq!(press::<PRECISE>(&FULL, 0, cell(26), true), Some(Some(CONFIG_CELL | 26 << 3 | 1)));
        assert_eq!(press::<PRECISE>(&FULL, 0, cell(27), false), Some(None));
        assert_eq!(press::<PRECISE>(&FULL, 0, cell(62), false), Some(None));
        assert_eq!(press::<PRECISE>(&FULL, 0, [100.0, 200.0], false), None);
        assert_eq!(press::<PRECISE>(&[63], 0, cell(62), false), Some(Some(CONFIG_CELL | 62 << 3)));
    }
}
