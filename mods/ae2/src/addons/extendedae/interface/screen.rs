//! Upstream `GuiExInterface` over `ex_interface.json`: two pages of 18 config ghosts, each above its storage slot.

use super::{EX_INTERFACE_MENU, INTERFACE_SLOTS, PAGE_CELLS};
use crate::api::menu::{CONFIG_CELL, INTERFACE_FUZZY, client_config, draw_key, key_name, open_priority, open_set_amount, side_panel, state_button, translate};
use crate::api::{AeKey, AmountFormat};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const PAGES: usize = INTERFACE_SLOTS / PAGE_CELLS;
const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 251.0;
const TEXT: u32 = 0xFF40_4040;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const HIDDEN: [f32; 2] = [-10_000.0, -10_000.0];
const WRENCH_Y: [f32; 2] = [35.0, 95.0];
const CONFIG_Y: [f32; 2] = [53.0, 113.0];
const STORAGE_Y: [f32; 2] = [71.0, 131.0];
const CARD_SLOT: [f32; 2] = [WIDTH + 10.0, 8.0];
const FUZZY_BUTTON: [f32; 2] = [-18.0, 8.0];
const PAGE_BUTTON: [f32; 2] = [-18.0, 28.0];
const PRIORITY_TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];
/// AE2's fuzzy mode icons in states.png and their words, in `FuzzyMode` order.
const FUZZY_MODES: [([f32; 2], &str); 5] = [
    ([64.0, 96.0], "Match Any"),
    ([48.0, 96.0], "Split Damaged Items"),
    ([32.0, 96.0], "Split Damage at 75%"),
    ([16.0, 96.0], "Split Damage at 50%"),
    ([0.0, 96.0], "Split Damage at 25%"),
];

static PAGE: AtomicUsize = AtomicUsize::new(0);

pub(super) fn client_forget() {
    PAGE.store(0, Ordering::Relaxed);
}

fn cell_at(page: usize, j: usize) -> usize {
    page * PAGE_CELLS + j
}

fn cell_position(j: usize, rows: [f32; 2]) -> [f32; 2] {
    [8.0 + 18.0 * (j % 9) as f32, rows[j / 9]]
}

fn storage_position(page: usize, slot: usize) -> [f32; 2] {
    if slot / PAGE_CELLS == page { cell_position(slot % PAGE_CELLS, STORAGE_Y) } else { HIDDEN }
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn under(page: usize, rows: [f32; 2], at: [f32; 2]) -> Option<usize> {
    (0..PAGE_CELLS).find(|&j| inside(at, square(cell_position(j, rows)))).map(|j| cell_at(page, j))
}

fn cell_under(page: usize, at: [f32; 2]) -> Option<usize> {
    under(page, CONFIG_Y, at)
}

fn cell_button(cell: usize, right: bool) -> i32 {
    CONFIG_CELL | (cell as i32) << 3 | i32::from(right)
}

/// Menu data 1 is the fuzzy mode, negative without a Fuzzy Card.
fn fuzzy_mode(data: &[i32]) -> Option<([f32; 2], &'static str)> {
    let mode = usize::try_from(*data.get(1)?).ok()?;
    FUZZY_MODES.get(mode).copied()
}

fn layout() -> MenuScreenLayout {
    let slot = |position| Some(ScreenSlot { position, no_item_icon: None });
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..INTERFACE_SLOTS).map(|i| slot(storage_position(0, i))).chain([slot(CARD_SLOT)]).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn show_page(host: &dyn ClientHost, page: usize) {
    PAGE.store(page, Ordering::Relaxed);
    for slot in 0..INTERFACE_SLOTS {
        if host.set_screen_slot(EX_INTERFACE_MENU, slot, Some(storage_position(page, slot))).is_err() {
            return;
        }
    }
}

fn amount(key: &AeKey, n: i64) -> String {
    key.format_amount(n, AmountFormat::SlotLargeFont)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    let page = PAGE.load(Ordering::Relaxed);
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/ex_interface", [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.expatternprovider.ex_interface", "ME Extended Interface"), point([8.0, 6.0]), TEXT, false);
    let config = translate(host, "gui.expatternprovider.ex_interface.config", "Config Page %s").replace("%s", &(page + 1).to_string());
    d.text(&config, point([8.0, 24.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, 1);
    for j in 0..PAGE_CELLS {
        let Some((key, n)) = client_config(cell_at(page, j)) else { continue };
        draw_key(host, d, &key, point(cell_position(j, CONFIG_Y)), Some(&amount(&key, n)));
        d.sprite("ae2:gui/states", [48.0, 64.0, 16.0, 16.0], place(square(cell_position(j, WRENCH_Y))), None);
    }
    if let Some((icon, _)) = fuzzy_mode(data) {
        state_button(d, o, FUZZY_BUTTON, icon);
    }
    let arrow = if page == 0 { [48.0, 0.0, 16.0, 16.0] } else { [32.0, 0.0, 16.0, 16.0] };
    d.sprite("ae2:gui/states", [240.0, 240.0, 16.0, 16.0], place(square(PAGE_BUTTON)), None);
    d.sprite("extendedae:gui/nicons", arrow, place(square(PAGE_BUTTON)), None);
    d.gui_nine_slice("widget/button", place(PRIORITY_TAB), 0xFFFF_FFFF);
    d.sprite("ae2:gui/states", [32.0, 64.0, 16.0, 16.0], place(square([157.0, 3.0])), None);
}

fn click(host: &dyn ClientHost, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    let page = PAGE.load(Ordering::Relaxed);
    if inside(at, PRIORITY_TAB) {
        open_priority();
        return Some(CLIENT_ONLY);
    }
    if fuzzy_mode(data).is_some() && inside(at, square(FUZZY_BUTTON)) {
        return Some(INTERFACE_FUZZY);
    }
    if inside(at, square(PAGE_BUTTON)) {
        show_page(host, (page + 1) % PAGES);
        return Some(CLIENT_ONLY);
    }
    if let Some(cell) = under(page, WRENCH_Y, at).filter(|&i| client_config(i).is_some()) {
        open_set_amount(cell);
        return Some(CLIENT_ONLY);
    }
    cell_under(page, at).map(|cell| cell_button(cell, right))
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let page = PAGE.load(Ordering::Relaxed);
    if inside(at, PRIORITY_TAB) {
        return vec![translate(host, "gui.ae2.Priority", "Priority")];
    }
    if let Some((_, word)) = fuzzy_mode(data).filter(|_| inside(at, square(FUZZY_BUTTON))) {
        return vec!["Fuzzy Comparison".to_owned(), format!("§7{word}")];
    }
    if inside(at, square(PAGE_BUTTON)) {
        return vec![if page == 0 {
            translate(host, "gui.expatternprovider.ex_interface.next", "Next Page")
        } else {
            translate(host, "gui.expatternprovider.ex_interface.pre", "Previous Page")
        }];
    }
    match cell_under(page, at).and_then(client_config) {
        Some((key, n)) => vec![key_name(host, &key), format!("§7{}", key.format_amount(n, AmountFormat::Full))],
        None => Vec::new(),
    }
}

pub(super) fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    PAGE.store(0, Ordering::Relaxed);
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.data, frame.origin))
            .with_click(|host, frame, right| click(host, frame.data, frame.at, right))
            .with_tooltip(|host, frame, _slot, lines| {
                // A filled slot arrives with its item's lines, which stay as they are.
                if lines.is_empty() {
                    lines.extend(tooltip(host, frame.data, frame.at).into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(p: [f32; 2]) -> [f32; 2] {
        [p[0] + 8.0, p[1] + 8.0]
    }

    #[test]
    fn client_forget_returns_to_the_first_page() {
        PAGE.store(1, Ordering::Relaxed);
        client_forget();
        assert_eq!(PAGE.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn page_cells_map_to_config_cells() {
        assert_eq!(PAGES, 2);
        assert_eq!(cell_at(0, 0), 0);
        assert_eq!(cell_at(1, 0), 18);
        assert_eq!(cell_at(1, 17), 35);
    }

    #[test]
    fn cell_under_round_trips_all_36_cells() {
        for cell in 0..INTERFACE_SLOTS {
            let at = centre(cell_position(cell % PAGE_CELLS, CONFIG_Y));
            assert_eq!(cell_under(cell / PAGE_CELLS, at), Some(cell));
        }
        assert_eq!(cell_under(0, [8.0, 53.0]), Some(0));
        assert_eq!(cell_under(1, [152.0, 113.0]), Some(35));
        assert_eq!(cell_under(0, centre([8.0, STORAGE_Y[0]])), None);
        assert_eq!(cell_under(0, centre([8.0, WRENCH_Y[0]])), None);
    }

    #[test]
    fn config_clicks_use_ae2_button_ids() {
        assert_eq!(cell_button(35, true), (1 << 20) | 35 << 3 | 1);
        assert_eq!(cell_button(18, false), (1 << 20) | 18 << 3);
    }

    #[test]
    fn only_the_shown_page_has_storage_slots_on_screen() {
        let slots = layout().slots;
        assert_eq!(slots.len(), 37);
        let at = |i: usize| slots[i].as_ref().unwrap().position;
        assert_eq!(at(0), [8.0, 71.0]);
        assert_eq!(at(17), [152.0, 131.0]);
        assert_eq!(at(36), [186.0, 8.0]);
        for j in 0..PAGE_CELLS {
            assert_eq!(at(cell_at(1, j)), HIDDEN);
            assert_eq!(storage_position(1, cell_at(1, j)), at(j));
            assert_eq!(storage_position(1, j), HIDDEN);
        }
    }

    #[test]
    fn fuzzy_button_shows_only_with_a_mode() {
        assert_eq!(fuzzy_mode(&[]), None);
        assert_eq!(fuzzy_mode(&[1, -1]), None);
        assert_eq!(fuzzy_mode(&[1, 0]), Some(FUZZY_MODES[0]));
        assert_eq!(fuzzy_mode(&[1, 4]), Some(FUZZY_MODES[4]));
    }
}
