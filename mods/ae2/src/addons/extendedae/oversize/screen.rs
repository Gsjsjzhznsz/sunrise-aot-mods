//! Upstream `GuiExInterface` over `ex_interface.json` under the oversize title: two pages of 18 config ghosts, each over
//! its stored cell (kept in the block's NBT, so the container's own slots are hidden).

use super::{INTERFACE_SLOTS, PAGE_CELLS};
use crate::api::menu::{CONFIG_CELL, INTERFACE_FUZZY, STORAGE_CELL, client_config, client_storage, draw_key, key_name, open_priority, open_set_amount, side_panel, state_button, translate};
use crate::api::{AeKey, AmountFormat};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const TITLE: (&str, &str) = ("gui.expatternprovider.oversize_interface", "ME Oversize Interface");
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

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn under(page: usize, rows: [f32; 2], at: [f32; 2]) -> Option<usize> {
    (0..PAGE_CELLS).find(|&j| inside(at, square(cell_position(j, rows)))).map(|j| cell_at(page, j))
}

fn cell_button(cell: usize, right: bool) -> i32 {
    CONFIG_CELL | (cell as i32) << 3 | i32::from(right)
}

/// `flags`: bit 0 right-click, bit 1 shift.
fn storage_button(cell: usize, right: bool, shift: bool) -> i32 {
    STORAGE_CELL | (cell as i32) << 3 | i32::from(right) | i32::from(shift) << 1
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
        slots: (0..INTERFACE_SLOTS).map(|_| slot(HIDDEN)).chain([slot(CARD_SLOT)]).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// A slot's short amount: 1,024 items read `1K`, 64,000 mB reads `64` buckets.
fn amount(key: &AeKey, n: i64) -> String {
    key.format_amount(n, AmountFormat::SlotLargeFont)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    let page = PAGE.load(Ordering::Relaxed);
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/ex_interface", [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, TITLE.0, TITLE.1), point([8.0, 6.0]), TEXT, false);
    let config = translate(host, "gui.expatternprovider.ex_interface.config", "Config Page %s").replace("%s", &(page + 1).to_string());
    d.text(&config, point([8.0, 24.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, 1);
    for j in 0..PAGE_CELLS {
        let Some((key, n)) = client_config(cell_at(page, j)) else { continue };
        draw_key(host, d, &key, point(cell_position(j, CONFIG_Y)), Some(&amount(&key, n)));
        d.sprite("ae2:gui/states", [48.0, 64.0, 16.0, 16.0], place(square(cell_position(j, WRENCH_Y))), None);
    }
    for j in 0..PAGE_CELLS {
        let Some((key, n)) = client_storage(cell_at(page, j)) else { continue };
        draw_key(host, d, &key, point(cell_position(j, STORAGE_Y)), Some(&amount(&key, n)));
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
        PAGE.store((page + 1) % PAGES, Ordering::Relaxed);
        return Some(CLIENT_ONLY);
    }
    if let Some(cell) = under(page, WRENCH_Y, at).filter(|&i| client_config(i).is_some()) {
        open_set_amount(cell);
        return Some(CLIENT_ONLY);
    }
    if let Some(cell) = under(page, STORAGE_Y, at) {
        let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
        return Some(storage_button(cell, right, shift));
    }
    under(page, CONFIG_Y, at).map(|cell| cell_button(cell, right))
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
    let held = |cell: Option<usize>, read: fn(usize) -> Option<(AeKey, i64)>| cell.and_then(read);
    match held(under(page, STORAGE_Y, at), client_storage).or_else(|| held(under(page, CONFIG_Y, at), client_config)) {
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

    #[test]
    fn client_forget_returns_to_the_first_page() {
        PAGE.store(1, Ordering::Relaxed);
        client_forget();
        assert_eq!(PAGE.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn title_is_upstreams_oversize_key() {
        assert_eq!(TITLE.0, "gui.expatternprovider.oversize_interface");
        let lang = include_str!("../../../../assets/extendedae/lang/en_us.json");
        assert!(lang.contains(&format!("\"{}\": \"{}\"", TITLE.0, TITLE.1)));
    }

    #[test]
    fn full_oversize_amounts_fit_a_slot() {
        let item = AeKey::item("minecraft:cobblestone", "", 0, 0);
        let fluid = AeKey::fluid("minecraft:water", "");
        assert_eq!(amount(&item, 999), "999");
        assert_eq!(amount(&item, 1024), "1K");
        assert_eq!(amount(&fluid, 64_000), "64");
    }

    #[test]
    fn both_pages_reach_all_36_cells() {
        assert_eq!(PAGES, 2);
        for cell in 0..INTERFACE_SLOTS {
            let [x, y] = cell_position(cell % PAGE_CELLS, CONFIG_Y);
            assert_eq!(under(cell / PAGE_CELLS, CONFIG_Y, [x + 8.0, y + 8.0]), Some(cell));
        }
        assert_eq!(cell_button(35, true), CONFIG_CELL | 35 << 3 | 1);
    }

    #[test]
    fn the_container_slots_are_hidden_but_the_card_slot() {
        let slots = layout().slots;
        assert_eq!(slots.len(), 37);
        assert!(slots[..INTERFACE_SLOTS].iter().all(|s| s.as_ref().map(|s| s.position) == Some(HIDDEN)));
        assert_eq!(slots[INTERFACE_SLOTS].as_ref().map(|s| s.position), Some(CARD_SLOT));
    }

    #[test]
    fn a_stored_cell_click_names_its_cell_and_flags() {
        assert_eq!(storage_button(35, true, true), STORAGE_CELL | 35 << 3 | 3);
        assert_eq!(storage_button(0, false, false), STORAGE_CELL);
        assert_eq!(under(1, STORAGE_Y, [8.0 + 8.0, STORAGE_Y[0] + 8.0]), Some(PAGE_CELLS));
    }
}
