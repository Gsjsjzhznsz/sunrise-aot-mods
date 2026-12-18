//! Quantum Armor's config, number, filter and magnet screens on the client, over AdvancedAE's own textures.

use super::menu::{
    Button, D_CARD, D_CARDS, D_EXTRA, D_PROGRESS, D_SELECTED, D_VALUE, D_WORN, FILTER_CELLS, decode_filter, encode,
    unpack_card,
};
use super::wire::{CARDS, CONFIG_MENU, FILTER_MENU, INSTALL_TICKS, MAGNET_MENU, NUM_MENU, PIECES, Setting};
use crate::addons::advanced_ae as ids;
use crate::api::AeKey;
use crate::api::menu::{draw_key, fit_text, key_name, register_screen_scroll, translate};
use mod_api::*;
use std::sync::{Arc, Mutex};

const TEXT: u32 = 0xFF40_4040;
const HIGHLIGHT: u32 = 0x787D_53C1;
const BUTTON: u32 = 0xFF8B_8B8B;
const BUTTON_HOVER: u32 = 0xFFC6_C6C6;
const TRACK: u32 = 0xFF37_3737;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;

const CONFIG_BACKGROUND: &str = "ae2:guis/quantum_armor_config";
const SETTING_BACKGROUND: &str = "ae2:guis/quantum_armor_setting_config";
const FILTER_BACKGROUND: &str = "ae2:guis/quantum_armor_filter_config";
const MAGNET_BACKGROUND: &str = "ae2:guis/quantum_armor_magnet";
const STATES: &str = "ae2:gui/states";
const CHECKBOX: &str = "ae2:gui/checkbox";

const CONFIG_SIZE: [f32; 2] = [176.0, 195.0];
const SETTING_SIZE: [f32; 2] = [99.0, 78.0];
const FILTER_SIZE: [f32; 2] = [176.0, 184.0];
const INPUT_SLOT: [f32; 2] = [152.0, 6.0];
const PIECE_SLOTS: [f32; 2] = [152.0, 27.0];
const PROGRESS_BAR: [f32; 4] = [151.0, 5.0, 18.0, 18.0];
const LIST: [f32; 2] = [9.0, 31.0];
const ROW_HEIGHT: f32 = 16.0;
const VISIBLE_ROWS: usize = 4;
const ROW_BACKGROUND: [f32; 4] = [0.0, 195.0, 128.0, 16.0];
const SCROLLBAR: [f32; 4] = [138.0, 31.0, 6.0, 62.0];
/// A row's buttons, from the row's top left.
const CONFIGURE: [f32; 4] = [82.0, -1.0, 16.0, 16.0];
const TOGGLE: [f32; 4] = [98.0, 0.0, 14.0, 14.0];
const UNINSTALL: [f32; 4] = [110.0, -1.0, 16.0, 16.0];
const BACK_TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];
const SETTING_BACK_TAB: [f32; 4] = [77.0, 0.0, 22.0, 22.0];
const TAB_SPRITE: [f32; 4] = [160.0, 192.0, 22.0, 22.0];
const SETTING_SLIDER: [f32; 4] = [15.0, 32.0, 71.0, 20.0];
const SETTING_MINUS: [f32; 4] = [3.0, 34.0, 10.0, 16.0];
const SETTING_PLUS: [f32; 4] = [88.0, 34.0, 10.0, 16.0];
const FILTER_GRID: [f32; 2] = [62.0, 29.0];
const MAGNET_ROW: [f32; 2] = [8.0, 65.0];
const MAGNET_BLACKLIST: [f32; 4] = [7.0, 45.0, 16.0, 16.0];
const MAGNET_SLIDER: [f32; 4] = [97.0, 39.0, 70.0, 20.0];
const MAGNET_LABEL: [f32; 2] = [100.0, 29.0];

/// The cards a piece takes, in the order its screen lists them (`registerUpgrades`).
pub(crate) const PIECE_CARDS: [&[usize]; 4] = [&[6, 7, 8, 9, 15, 18, 20, 21], &[5, 10, 4, 12, 13, 14, 20, 22], &[0, 1, 17, 16, 20], &[2, 3, 11, 19, 20]];

/// Upstream's `UpgradeType` names; a card's row is `gui.upgrades.advanced_ae.<name without spaces>Upgrade`.
const NAMES: [&str; 23] = [
    "Walk Speed",
    "Sprint Speed",
    "Step Assist",
    "Jump Height",
    "Lava Immunity",
    "Flight",
    "Water Breathing",
    "Auto Feed",
    "Auto Stock",
    "Magnet",
    "HP Buffer",
    "Evasion",
    "Regeneration",
    "Strength",
    "Attack Speed",
    "Luck Boost",
    "Reach Boost",
    "Swim Speed",
    "Night Vision",
    "No Flight Drift",
    "ME Recharging",
    "Portable Workbench",
    "Pick-Craft",
];

// ---- What the client keeps between frames

#[derive(Default)]
struct Ui {
    /// The open filter screen's keys, as the server last sent them: it may arrive before the screen is built.
    filter: Vec<(AeKey, i64)>,
    scroll: usize,
}

static UI: Mutex<Ui> = Mutex::new(Ui { filter: Vec::new(), scroll: 0 });

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    f(&mut UI.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn client_forget() {
    with_ui(|u| *u = Ui::default());
}

pub(crate) fn receive_filter(bytes: &[u8]) -> Result<(), PayloadHandleError> {
    let filter = std::str::from_utf8(bytes)
        .ok()
        .and_then(decode_filter)
        .ok_or_else(|| PayloadHandleError::Failed(format!("{}: malformed filter payload", super::menu::NET_FILTER)))?;
    with_ui(|u| u.filter = filter);
    Ok(())
}

// ---- Geometry and rules

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn offset(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn value(data: &[i32], slot: usize) -> i32 {
    data.get(slot).copied().unwrap_or(0)
}

fn piece_slot(i: usize) -> [f32; 4] {
    [PIECE_SLOTS[0], PIECE_SLOTS[1] + 18.0 * i as f32, 16.0, 16.0]
}

fn row_top(row: usize) -> f32 {
    LIST[1] + ROW_HEIGHT * row as f32
}

fn is_worn(data: &[i32], piece: usize) -> bool {
    value(data, D_WORN) & (1 << piece) != 0
}

/// The selected piece, if the menu has said one.
pub(crate) fn selected(data: &[i32]) -> Option<usize> {
    usize::try_from(value(data, D_SELECTED)).ok().filter(|i| *i < PIECES.len())
}

/// The cards installed on the selected piece, in the order its screen lists them.
pub(crate) fn installed_rows(data: &[i32]) -> Vec<usize> {
    let Some(piece) = selected(data) else { return Vec::new() };
    PIECE_CARDS[piece].iter().copied().filter(|c| unpack_card(value(data, D_CARDS + c)).is_some()).collect()
}

/// The scroll position kept within the rows there are.
fn clamp_scroll(scroll: usize, rows: usize) -> usize {
    scroll.min(rows.saturating_sub(VISIBLE_ROWS))
}

pub(crate) fn name_key(card: usize) -> String {
    format!("gui.upgrades.advanced_ae.{}Upgrade", NAMES[card].replace(' ', ""))
}

fn card_name(host: &dyn ClientHost, card: usize) -> String {
    translate(host, &name_key(card), NAMES[card])
}

/// A card's value as its screen shows it: scaled by the card's multiplier.
pub(crate) fn format_value(card: usize, value: i32) -> String {
    let mult = CARDS[card].mult;
    if (mult - 1.0).abs() < f32::EPSILON {
        value.to_string()
    } else {
        format!("{:.1}", value as f32 * mult)
    }
}

/// The value a press at `x` along a slider `width` wide picks.
pub(crate) fn slider_value(card: usize, x: f32, width: f32) -> i32 {
    let spec = &CARDS[card];
    let fraction = (x / width).clamp(0.0, 1.0);
    (spec.min + (fraction * (spec.max - spec.min) as f32).round() as i32).clamp(spec.min, spec.max)
}

fn slider_handle(card: usize, value: i32) -> f32 {
    let spec = &CARDS[card];
    if spec.max == spec.min { 0.0 } else { (value - spec.min).clamp(0, spec.max - spec.min) as f32 / (spec.max - spec.min) as f32 }
}

fn send(button: Button) -> Option<i32> {
    Some(encode(button))
}

pub(crate) fn config_click(data: &[i32], scroll: usize, at: [f32; 2]) -> Option<i32> {
    if let Some(i) = (0..PIECES.len()).find(|i| inside(at, piece_slot(*i))) {
        return if is_worn(data, i) { send(Button::Select(i)) } else { Some(CLIENT_ONLY) };
    }
    let rows = installed_rows(data);
    let scroll = clamp_scroll(scroll, rows.len());
    for (row, card) in rows.iter().skip(scroll).take(VISIBLE_ROWS).enumerate() {
        let origin = [LIST[0], row_top(row)];
        let hit = |r: [f32; 4]| inside(at, [origin[0] + r[0], origin[1] + r[1], r[2], r[3]]);
        if CARDS[*card].setting != Setting::None && hit(CONFIGURE) {
            return send(Button::Configure(*card));
        }
        if hit(TOGGLE) {
            return send(Button::Toggle(*card));
        }
        if hit(UNINSTALL) {
            return send(Button::Uninstall(*card));
        }
    }
    None
}

pub(crate) fn setting_click(data: &[i32], at: [f32; 2]) -> Option<i32> {
    let card = sub_card(data)?;
    if inside(at, SETTING_BACK_TAB) {
        return send(Button::Back);
    }
    let now = value(data, D_VALUE);
    if inside(at, SETTING_SLIDER) {
        return send(Button::SetValue(slider_value(card, at[0] - SETTING_SLIDER[0], SETTING_SLIDER[2])));
    }
    if inside(at, SETTING_MINUS) {
        return send(Button::SetValue(now - 1));
    }
    inside(at, SETTING_PLUS).then(|| encode(Button::SetValue(now + 1)))
}

fn cell_origin(magnet: bool, cell: usize) -> [f32; 2] {
    if magnet {
        [MAGNET_ROW[0] + 18.0 * cell as f32, MAGNET_ROW[1]]
    } else {
        [FILTER_GRID[0] + 18.0 * (cell % 3) as f32, FILTER_GRID[1] + 18.0 * (cell / 3) as f32]
    }
}

fn cell_at(magnet: bool, at: [f32; 2]) -> Option<usize> {
    (0..FILTER_CELLS).find(|c| {
        let [x, y] = cell_origin(magnet, *c);
        inside(at, [x, y, 16.0, 16.0])
    })
}

pub(crate) fn filter_click(magnet: bool, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    if inside(at, BACK_TAB) {
        return send(Button::Back);
    }
    if let Some(cell) = cell_at(magnet, at) {
        return send(if right { Button::FilterRight(cell) } else { Button::FilterLeft(cell) });
    }
    if !magnet {
        return None;
    }
    if inside(at, MAGNET_BLACKLIST) {
        return send(Button::SetExtra(value(data, D_EXTRA) == 0));
    }
    let card = sub_card(data)?;
    inside(at, MAGNET_SLIDER).then(|| encode(Button::SetValue(slider_value(card, at[0] - MAGNET_SLIDER[0], MAGNET_SLIDER[2]))))
}

// ---- Drawing

fn tab(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], at: [f32; 4], piece: Option<usize>) {
    d.sprite(STATES, TAB_SPRITE, offset(o, at), None);
    if let Some(piece) = piece {
        draw_key(host, d, &AeKey::item(PIECES[piece].0, "", 0, 0), [o[0] + at[0] + 3.0, o[1] + at[1] + 3.0], None);
    }
}

fn small_button(d: &mut dyn DrawContext, rect: [f32; 4], label: &str, hover: bool) {
    d.fill([rect[0], rect[1], rect[2], rect[3]], if hover { BUTTON_HOVER } else { BUTTON });
    let x = rect[0] + (rect[2] - d.text_width(label)) / 2.0;
    d.text(label, [x, rect[1] + (rect[3] - 8.0) / 2.0], TEXT, false);
}

fn draw_config(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2], at: [f32; 2], scroll: usize) {
    d.sprite(CONFIG_BACKGROUND, [0.0, 0.0, CONFIG_SIZE[0], CONFIG_SIZE[1]], offset(o, [0.0, 0.0, CONFIG_SIZE[0], CONFIG_SIZE[1]]), None);
    d.text(&translate(host, "gui.advanced_ae.QuantumArmorConfig", "Quantum Armor Config"), [o[0] + 10.0, o[1] + 8.0], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 102.0], TEXT, false);
    let chosen = selected(data);
    for (i, (item, ..)) in PIECES.iter().enumerate() {
        let rect = piece_slot(i);
        if is_worn(data, i) {
            draw_key(host, d, &AeKey::item(item, "", 0, 0), [o[0] + rect[0], o[1] + rect[1]], None);
        }
        if chosen == Some(i) {
            d.fill(offset(o, rect), HIGHLIGHT);
        }
    }
    let progress = value(data, D_PROGRESS);
    if progress >= 0 {
        let height = (PROGRESS_BAR[3] as i32 * progress / INSTALL_TICKS).clamp(0, 18) as f32;
        let [x, y, w, h] = PROGRESS_BAR;
        d.sprite(CONFIG_BACKGROUND, [176.0, h - height, w, height], offset(o, [x, y + h - height, w, height]), None);
    }
    let rows = installed_rows(data);
    let scroll = clamp_scroll(scroll, rows.len());
    for (row, card) in rows.iter().skip(scroll).take(VISIBLE_ROWS).enumerate() {
        let origin = [LIST[0], row_top(row)];
        d.sprite(
            CONFIG_BACKGROUND,
            ROW_BACKGROUND,
            [o[0] + origin[0], o[1] + origin[1] - 1.0, ROW_BACKGROUND[2], ROW_BACKGROUND[3]],
            None,
        );
        d.text(&fit_text(d, &card_name(host, *card), 78.0), [o[0] + origin[0] + 2.0, o[1] + origin[1] + 4.0], TEXT, false);
        let over = |r: [f32; 4]| inside(at, [origin[0] + r[0], origin[1] + r[1], r[2], r[3]]);
        let abs = |r: [f32; 4]| [o[0] + origin[0] + r[0], o[1] + origin[1] + r[1], r[2], r[3]];
        if CARDS[*card].setting != Setting::None {
            small_button(d, abs(CONFIGURE), "*", over(CONFIGURE));
        }
        let on = unpack_card(value(data, D_CARDS + card)).is_some_and(|(toggle, _)| toggle);
        let [x, y, ..] = abs(TOGGLE);
        d.sprite(CHECKBOX, [if over(TOGGLE) { 14.0 } else { 0.0 }, if on { 14.0 } else { 0.0 }, 14.0, 14.0], [x, y, 14.0, 14.0], None);
        small_button(d, abs(UNINSTALL), "x", over(UNINSTALL));
    }
    if rows.len() > VISIBLE_ROWS {
        let [x, y, w, h] = SCROLLBAR;
        d.fill(offset(o, SCROLLBAR), TRACK);
        let span = (rows.len() - VISIBLE_ROWS) as f32;
        let handle = h * VISIBLE_ROWS as f32 / rows.len() as f32;
        d.fill([o[0] + x, o[1] + y + (h - handle) * scroll as f32 / span, w, handle], BUTTON_HOVER);
    }
}

fn draw_slider(d: &mut dyn DrawContext, o: [f32; 2], rect: [f32; 4], card: usize, now: i32) {
    let [x, y, w, h] = offset(o, rect);
    d.fill([x, y + h / 2.0 - 2.0, w, 4.0], TRACK);
    d.fill([x + (w - 4.0) * slider_handle(card, now), y + 2.0, 4.0, h - 4.0], BUTTON_HOVER);
    let label = format_value(card, now);
    d.text(&label, [x + (w - d.text_width(&label)) / 2.0, y + h + 2.0], TEXT, false);
}

fn draw_setting(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2], at: [f32; 2]) {
    d.sprite(SETTING_BACKGROUND, [0.0, 0.0, SETTING_SIZE[0], SETTING_SIZE[1]], offset(o, [0.0, 0.0, SETTING_SIZE[0], SETTING_SIZE[1]]), None);
    d.text(&translate(host, "gui.advanced_ae.QuantumArmorSetting", "Setting Config"), [o[0] + 4.0, o[1] + 4.0], TEXT, false);
    tab(host, d, o, SETTING_BACK_TAB, None);
    let Some(card) = sub_card(data) else { return };
    d.text(&fit_text(d, &card_name(host, card), 70.0), [o[0] + 4.0, o[1] + 16.0], TEXT, false);
    draw_slider(d, o, SETTING_SLIDER, card, value(data, D_VALUE));
    small_button(d, offset(o, SETTING_MINUS), "-", inside(at, SETTING_MINUS));
    small_button(d, offset(o, SETTING_PLUS), "+", inside(at, SETTING_PLUS));
}

fn draw_cells(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], magnet: bool, stock: bool) {
    for (cell, (key, amount)) in with_ui(|u| u.filter.clone()).iter().take(FILTER_CELLS).enumerate() {
        let [x, y] = cell_origin(magnet, cell);
        let label = (stock && *amount > 1).then(|| amount.to_string());
        draw_key(host, d, key, [o[0] + x, o[1] + y], label.as_deref());
    }
}

fn is_stock(data: &[i32]) -> bool {
    sub_card(data).is_some_and(|card| CARDS[card].id == ids::AUTO_STOCK_CARD)
}

/// The card a sub-menu configures, once its data has arrived.
fn sub_card(data: &[i32]) -> Option<usize> {
    data.get(D_CARD).and_then(|card| usize::try_from(*card).ok()).filter(|card| *card < CARDS.len())
}

fn draw_filter(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    d.sprite(FILTER_BACKGROUND, [0.0, 0.0, FILTER_SIZE[0], FILTER_SIZE[1]], offset(o, [0.0, 0.0, FILTER_SIZE[0], FILTER_SIZE[1]]), None);
    d.text(&translate(host, "gui.advanced_ae.QuantumArmorSetting", "Setting Config"), [o[0] + 10.0, o[1] + 8.0], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 92.0], TEXT, false);
    tab(host, d, o, BACK_TAB, None);
    draw_cells(host, d, o, false, is_stock(data));
}

fn draw_magnet(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2], at: [f32; 2]) {
    d.sprite(MAGNET_BACKGROUND, [0.0, 0.0, FILTER_SIZE[0], FILTER_SIZE[1]], offset(o, [0.0, 0.0, FILTER_SIZE[0], FILTER_SIZE[1]]), None);
    d.text(&translate(host, "gui.advanced_ae.QuantumArmorSetting", "Setting Config"), [o[0] + 10.0, o[1] + 8.0], TEXT, false);
    d.text(&translate(host, "gui.advanced_ae.MagnetRangeSlider", "Pickup Range"), [o[0] + MAGNET_LABEL[0], o[1] + MAGNET_LABEL[1]], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 92.0], TEXT, false);
    tab(host, d, o, BACK_TAB, None);
    let blacklist = value(data, D_EXTRA) != 0;
    small_button(d, offset(o, MAGNET_BLACKLIST), if blacklist { "B" } else { "W" }, inside(at, MAGNET_BLACKLIST));
    let mode = if blacklist { translate(host, "gui.advanced_ae.Blacklist", "Blacklist") } else { translate(host, "gui.advanced_ae.Whitelist", "Whitelist") };
    d.text(&mode, [o[0] + 8.0, o[1] + 34.0], TEXT, false);
    if let Some(card) = sub_card(data) {
        draw_slider(d, o, MAGNET_SLIDER, card, value(data, D_VALUE));
    }
    draw_cells(host, d, o, true, false);
}

// ---- Tooltips

fn config_tooltip(host: &dyn ClientHost, data: &[i32], scroll: usize, at: [f32; 2]) -> Vec<String> {
    if let Some(i) = (0..PIECES.len()).find(|i| inside(at, piece_slot(*i)) && is_worn(data, *i)) {
        return vec![key_name(host, &AeKey::item(PIECES[i].0, "", 0, 0))];
    }
    let rows = installed_rows(data);
    let scroll = clamp_scroll(scroll, rows.len());
    for (row, card) in rows.iter().skip(scroll).take(VISIBLE_ROWS).enumerate() {
        let hit = |r: [f32; 4]| inside(at, [LIST[0] + r[0], row_top(row) + r[1], r[2], r[3]]);
        if CARDS[*card].setting != Setting::None && hit(CONFIGURE) {
            return vec![translate(host, "gui.advanced_ae.ConfigureUpgrade", "Configure")];
        }
        if hit(TOGGLE) {
            return vec![translate(host, "gui.advanced_ae.ToggleUpgrade", "Enable / Disable")];
        }
        if hit(UNINSTALL) {
            return vec![translate(host, "gui.advanced_ae.UninstallUpgrade", "Uninstall")];
        }
    }
    Vec::new()
}

fn cell_tooltip(host: &dyn ClientHost, magnet: bool, stock: bool, at: [f32; 2]) -> Vec<String> {
    let Some(cell) = cell_at(magnet, at) else { return Vec::new() };
    let Some((key, amount)) = with_ui(|u| u.filter.get(cell).cloned()) else { return Vec::new() };
    let mut lines = vec![key_name(host, &key)];
    if stock {
        lines.push(format!("§7{}: {amount}", translate(host, "gui.advanced_ae.StockAmount", "Amount")));
    }
    lines
}

// ---- The screens

fn plain_layout(size: [f32; 2]) -> MenuScreenLayout {
    MenuScreenLayout { width: size[0], height: size[1], slots: Vec::new(), inventory_y: 0.0, inventory_x: 0.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() }
}

fn with_inventory(size: [f32; 2]) -> MenuScreenLayout {
    MenuScreenLayout { inventory_x: 8.0, inventory_y: size[1] - 82.0, ..plain_layout(size) }
}

fn config_layout() -> MenuScreenLayout {
    MenuScreenLayout { slots: vec![Some(ScreenSlot { position: INPUT_SLOT, no_item_icon: None })], ..with_inventory(CONFIG_SIZE) }
}

fn own_lines(lines: &mut Vec<(Text, u32)>, own: Vec<String>) {
    if lines.is_empty() {
        lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
    }
}

fn config_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    with_ui(|u| u.scroll = 0);
    Some(
        MenuScreen::new(config_layout())
            .with_draw(|host, frame, d| {
                let rows = installed_rows(frame.data).len();
                let scroll = with_ui(|u| {
                    u.scroll = clamp_scroll(u.scroll, rows);
                    u.scroll
                });
                draw_config(host, d, frame.data, frame.origin, frame.at, scroll);
            })
            .with_click(|_host, frame, _right| config_click(frame.data, with_ui(|u| u.scroll), frame.at))
            .with_tooltip(|host, frame, _slot, lines| {
                let own = config_tooltip(host, frame.data, with_ui(|u| u.scroll), frame.at);
                own_lines(lines, own);
            }),
    )
}

fn num_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(plain_layout(SETTING_SIZE))
            .with_draw(|host, frame, d| draw_setting(host, d, frame.data, frame.origin, frame.at))
            .with_click(|_host, frame, _right| setting_click(frame.data, frame.at)),
    )
}

fn filter_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(with_inventory(FILTER_SIZE))
            .with_draw(|host, frame, d| draw_filter(host, d, frame.data, frame.origin))
            .with_click(|_host, frame, right| filter_click(false, frame.data, frame.at, right))
            .with_tooltip(|host, frame, _slot, lines| {
                let own = cell_tooltip(host, false, is_stock(frame.data), frame.at);
                own_lines(lines, own);
            }),
    )
}

fn magnet_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(with_inventory(FILTER_SIZE))
            .with_draw(|host, frame, d| draw_magnet(host, d, frame.data, frame.origin, frame.at))
            .with_click(|_host, frame, right| filter_click(true, frame.data, frame.at, right))
            .with_tooltip(|host, frame, _slot, lines| {
                let own = cell_tooltip(host, true, false, frame.at);
                own_lines(lines, own);
            }),
    )
}

/// The wheel scrolls the config screen's list.
fn on_scroll(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, dy: f64) -> bool {
    with_ui(|u| u.scroll = if dy > 0.0 { u.scroll.saturating_sub(1) } else { u.scroll + 1 });
    true
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let screens: [(&str, fn(&dyn ClientHost, MenuScreenOpen<'_>) -> Option<MenuScreen>); 4] =
        [(CONFIG_MENU, config_screen), (NUM_MENU, num_screen), (FILTER_MENU, filter_screen), (MAGNET_MENU, magnet_screen)];
    for (menu, factory) in screens {
        if let Err(e) = r.register_menu_screen(menu, Arc::new(factory)) {
            panic!("advanced_ae: register_menu_screen {menu}: {e}");
        }
    }
    register_screen_scroll(CONFIG_MENU, on_scroll);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::armor::menu::{CONFIG_DATA, SUB_DATA, config_data, sub_data};
    use crate::addons::advanced_ae::armor::wire::Installed;
    use crate::addons::advanced_ae::armor::wire::Piece;

    fn centre(r: [f32; 4]) -> [f32; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    fn data_with(selected: usize, worn: [bool; 4], cards: &[usize]) -> Vec<i32> {
        let held: Vec<_> = cards.iter().map(|c| (*c, Installed::fresh(*c))).collect();
        config_data(Some(selected), -1, worn, &held)
    }

    #[test]
    fn each_piece_lists_exactly_the_cards_it_takes() {
        let pieces = [Piece::Head, Piece::Chest, Piece::Legs, Piece::Feet];
        for (list, piece) in PIECE_CARDS.iter().zip(pieces) {
            let mut have: Vec<usize> = list.to_vec();
            have.sort_unstable();
            let want: Vec<usize> = (0..CARDS.len()).filter(|c| CARDS[*c].pieces.contains(&piece)).collect();
            assert_eq!(have, want, "{piece:?}");
        }
    }

    #[test]
    fn card_rows_are_upstreams_translation_keys() {
        assert_eq!(name_key(0), "gui.upgrades.advanced_ae.WalkSpeedUpgrade");
        assert_eq!(name_key(10), "gui.upgrades.advanced_ae.HPBufferUpgrade");
        assert_eq!(name_key(19), "gui.upgrades.advanced_ae.NoFlightDriftUpgrade");
        assert_eq!(name_key(20), "gui.upgrades.advanced_ae.MERechargingUpgrade");
        assert_eq!(name_key(22), "gui.upgrades.advanced_ae.Pick-CraftUpgrade");
        assert_eq!(NAMES.len(), CARDS.len());
    }

    #[test]
    fn the_list_shows_the_selected_pieces_installed_cards_in_screen_order() {
        let data = data_with(0, [true; 4], &[9, 6, 20, 0]);
        assert_eq!(installed_rows(&data), [6, 9, 20]);
        assert_eq!(installed_rows(&data_with(2, [true; 4], &[0, 20])), [0, 20]);
        assert!(installed_rows(&vec![0; CONFIG_DATA]).is_empty() || selected(&vec![0; CONFIG_DATA]).is_some());
        assert!(installed_rows(&config_data(None, -1, [false; 4], &[])).is_empty());
    }

    #[test]
    fn a_worn_piece_is_selected_by_a_press_and_a_missing_one_is_kept() {
        let data = data_with(0, [true, false, true, false], &[]);
        assert_eq!(config_click(&data, 0, centre(piece_slot(2))), send(Button::Select(2)));
        assert_eq!(config_click(&data, 0, centre(piece_slot(1))), Some(CLIENT_ONLY));
        assert_eq!(config_click(&data, 0, [1.0, 1.0]), None);
    }

    #[test]
    fn a_rows_buttons_send_that_cards_button() {
        let data = data_with(0, [true; 4], &[9, 6]);
        let hit = |row: usize, r: [f32; 4]| centre([LIST[0] + r[0], row_top(row) + r[1], r[2], r[3]]);
        assert_eq!(config_click(&data, 0, hit(0, TOGGLE)), send(Button::Toggle(6)));
        assert_eq!(config_click(&data, 0, hit(0, UNINSTALL)), send(Button::Uninstall(6)));
        assert_eq!(config_click(&data, 0, hit(0, CONFIGURE)), None, "water breathing has no setting");
        assert_eq!(config_click(&data, 0, hit(1, CONFIGURE)), send(Button::Configure(9)));
        assert_eq!(config_click(&data, 0, hit(2, TOGGLE)), None);
    }

    #[test]
    fn the_list_scrolls_by_whole_rows_within_its_length() {
        assert_eq!([0, 3, 9].map(|s| clamp_scroll(s, 3)), [0, 0, 0]);
        assert_eq!([0, 2, 9].map(|s| clamp_scroll(s, 6)), [0, 2, 2]);
        let data = data_with(1, [true; 4], &[5, 10, 4, 12, 13, 14]);
        let first = centre([LIST[0] + TOGGLE[0], row_top(0), TOGGLE[2], TOGGLE[3]]);
        assert_eq!(config_click(&data, 0, first), send(Button::Toggle(5)));
        assert_eq!(config_click(&data, 2, first), send(Button::Toggle(4)));
        assert_eq!(config_click(&data, 99, first), send(Button::Toggle(4)));
    }

    #[test]
    fn the_slider_maps_the_track_onto_the_cards_range() {
        let walk = 0;
        assert_eq!([0.0, 35.5, 71.0, 90.0, -3.0].map(|x| slider_value(walk, x, 71.0)), [1, 31, 60, 60, 1]);
        let drift = 19;
        assert_eq!([0.0, 35.5, 71.0].map(|x| slider_value(drift, x, 71.0)), [0, 50, 100]);
        assert_eq!([1, 30, 60].map(|v| slider_handle(walk, v)), [0.0, 29.0 / 59.0, 1.0]);
        assert_eq!(slider_handle(4, 1), 0.0);
        assert_eq!(format_value(0, 60), "6.0");
        assert_eq!(format_value(19, 50), "50");
        assert_eq!(format_value(17, 80), "8.0");
    }

    #[test]
    fn the_number_screen_sets_steps_and_goes_back() {
        let data = sub_data(0, &Installed { value: 30, ..Installed::fresh(0) });
        assert_eq!(setting_click(&data, centre(SETTING_BACK_TAB)), send(Button::Back));
        assert_eq!(setting_click(&data, centre(SETTING_MINUS)), send(Button::SetValue(29)));
        assert_eq!(setting_click(&data, centre(SETTING_PLUS)), send(Button::SetValue(31)));
        assert_eq!(setting_click(&data, [SETTING_SLIDER[0] + 71.0 - 0.5, 40.0]), send(Button::SetValue(60)));
        assert_eq!(setting_click(&data, [1.0, 70.0]), None);
        assert_eq!(setting_click(&[0; 0], centre(SETTING_PLUS)), None, "no card yet");
    }

    #[test]
    fn filter_cells_send_each_buttons_press_and_the_grid_matches_the_texture() {
        assert_eq!(cell_origin(false, 0), [62.0, 29.0]);
        assert_eq!(cell_origin(false, 8), [98.0, 65.0]);
        assert_eq!(cell_origin(true, 8), [152.0, 65.0]);
        let data = sub_data(7, &Installed::fresh(7));
        let at = |cell: usize| {
            let [x, y] = cell_origin(false, cell);
            [x + 8.0, y + 8.0]
        };
        assert_eq!(filter_click(false, &data, at(4), false), send(Button::FilterLeft(4)));
        assert_eq!(filter_click(false, &data, at(4), true), send(Button::FilterRight(4)));
        assert_eq!(filter_click(false, &data, centre(BACK_TAB), false), send(Button::Back));
        assert_eq!(filter_click(false, &data, [1.0, 1.0], false), None);
        assert_eq!(filter_click(false, &data, centre(MAGNET_BLACKLIST), false), None, "only the magnet has a switch");
    }

    #[test]
    fn the_magnet_screen_has_a_switch_and_a_range() {
        let magnet = ids::MAGNET_CARD;
        let card = CARDS.iter().position(|c| c.id == magnet).unwrap();
        let on = sub_data(card, &Installed::fresh(card));
        assert_eq!(filter_click(true, &on, centre(MAGNET_BLACKLIST), false), send(Button::SetExtra(false)));
        let off = sub_data(card, &Installed { extra: false, ..Installed::fresh(card) });
        assert_eq!(filter_click(true, &off, centre(MAGNET_BLACKLIST), false), send(Button::SetExtra(true)));
        assert_eq!(filter_click(true, &on, [MAGNET_SLIDER[0] + 0.5, 45.0], false), send(Button::SetValue(3)));
        assert_eq!(filter_click(true, &on, [MAGNET_SLIDER[0] + 69.5, 45.0], false), send(Button::SetValue(12)));
        assert_eq!(SUB_DATA, on.len());
    }

    #[test]
    fn the_filter_payload_feeds_the_screen_state() {
        let filter = vec![(AeKey::item("minecraft:bread", "", 0, 0), 16)];
        receive_filter(crate::addons::advanced_ae::armor::menu::NET_FILTER.as_bytes()).unwrap_err();
        let text: String = filter.iter().map(|(k, a)| format!("{a}\t{}\n", crate::api::storage::key_to_string(k))).collect();
        receive_filter(text.as_bytes()).expect("decodes");
        assert_eq!(with_ui(|u| u.filter.clone()), filter);
        assert!(receive_filter(&[0xFF]).is_err());
        assert_eq!(with_ui(|u| u.filter.len()), 1);
        client_forget();
        assert!(with_ui(|u| u.filter.is_empty()));
    }
}
