//! AdvPatternEncoderScreen: the two slots over a scrolling list of the output's inputs, each with its face buttons.

use super::{Faces, TITLE_KEY};
use crate::addons::advanced_ae::wire::{ENC_COLS, ENC_OUT, ENCODER_MENU, enc_button, rows};
use crate::api::menu::{draw_key, key_name, translate};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

const BACKGROUND: &str = "advanced_ae:gui/adv_pattern_encoder";
const RING: &str = "advanced_ae:gui/selection_ring";
/// In `ENC_COLS`' order.
const BUTTONS: [&str; ENC_COLS.len()] = [
    "advanced_ae:gui/any_button",
    "advanced_ae:gui/north_button",
    "advanced_ae:gui/east_button",
    "advanced_ae:gui/south_button",
    "advanced_ae:gui/west_button",
    "advanced_ae:gui/up_button",
    "advanced_ae:gui/down_button",
];
const SIZE: [f32; 2] = [176.0, 204.0];
const SLOT_AT: [[f32; 2]; 2] = [[53.0, 15.0], [107.0, 15.0]];
const INVENTORY: [f32; 2] = [8.0, 122.0];
const TEXT: u32 = 0xFF40_4040;
const LIST: [f32; 2] = [20.0, 35.0];
const ROW_HEIGHT: f32 = 18.0;
const VISIBLE: usize = 4;
/// The background's slot frame, drawn behind each row's icon.
const ROW_FRAME: [f32; 4] = [7.0, 121.0, 18.0, 18.0];
const BUTTON: [f32; 2] = [13.0, 15.0];
const RING_SIZE: [f32; 2] = [15.0, 17.0];
/// Scrollbar.SMALL.
const BAR: [f32; 4] = [149.0, 35.0, 7.0, VISIBLE as f32 * ROW_HEIGHT];
const HANDLE: f32 = 15.0;
/// A button id the menu refuses, for a click the screen keeps.
const CLIENT_ONLY: i32 = -1;

static SCROLL: AtomicUsize = AtomicUsize::new(0);
/// The encoder's inventory slot as the server sent it, for the client's own slot rules.
static LOCKED: Mutex<Option<usize>> = Mutex::new(None);

pub(super) fn locked_slot() -> Option<usize> {
    *LOCKED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn client_forget() {
    SCROLL.store(0, Ordering::Relaxed);
    *LOCKED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn most(count: usize) -> usize {
    count.saturating_sub(VISIBLE)
}

fn top(count: usize) -> usize {
    SCROLL.load(Ordering::Relaxed).min(most(count))
}

fn wheel(top: usize, count: usize, dy: f64) -> usize {
    if dy > 0.0 {
        top.saturating_sub(1)
    } else if dy < 0.0 {
        (top + 1).min(most(count))
    } else {
        top
    }
}

fn bar_row(y: f32, count: usize) -> usize {
    let at = ((y - BAR[1] - HANDLE / 2.0) / (BAR[3] - HANDLE)).clamp(0.0, 1.0);
    (at * most(count) as f32).round() as usize
}

fn row_at(line: usize) -> [f32; 2] {
    [LIST[0], LIST[1] + line as f32 * ROW_HEIGHT]
}

fn button_rect(line: usize, col: usize) -> [f32; 4] {
    let [x, y] = row_at(line);
    let col = col as f32;
    [x + 1.0 + 18.0 + (col + 1.0) * 2.0 + col * BUTTON[0], y + 1.0, BUTTON[0], BUTTON[1]]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// The face button under `at` with `count` rows scrolled to `top`.
fn button_at(at: [f32; 2], top: usize, count: usize) -> Option<i32> {
    let lines = count.saturating_sub(top).min(VISIBLE);
    (0..lines).find_map(|line| {
        (0..ENC_COLS.len()).find(|col| inside(at, button_rect(line, *col))).map(|col| enc_button(top + line, col))
    })
}

fn client_rows(host: &dyn ClientHost) -> Faces {
    let output = host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.slot(host, ENC_OUT)).flatten();
    output.map(|stack| rows(&stack)).unwrap_or_default()
}

pub(super) fn on_scroll(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, dy: f64) -> bool {
    let count = client_rows(&*host).len();
    if most(count) == 0 {
        return false;
    }
    SCROLL.store(wheel(top(count), count, dy), Ordering::Relaxed);
    true
}

fn click(host: &dyn ClientHost, at: [f32; 2]) -> Option<i32> {
    let count = client_rows(host).len();
    if inside(at, BAR) {
        SCROLL.store(bar_row(at[1], count), Ordering::Relaxed);
        return Some(CLIENT_ONLY);
    }
    button_at(at, top(count), count)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let point = |at: [f32; 2]| [o[0] + at[0], o[1] + at[1]];
    let rect = |at: [f32; 2], size: [f32; 2]| [o[0] + at[0], o[1] + at[1], size[0], size[1]];
    d.sprite(BACKGROUND, [0.0, 0.0, SIZE[0], SIZE[1]], rect([0.0, 0.0], SIZE), None);
    d.text(&translate(host, TITLE_KEY, "Advanced Pattern Encoder"), point([10.0, 5.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([INVENTORY[0], INVENTORY[1] - 11.0]), TEXT, false);

    let faces = client_rows(host);
    let top = top(faces.len());
    for (line, (key, face)) in faces.iter().skip(top).take(VISIBLE).enumerate() {
        let [x, y] = row_at(line);
        d.sprite(BACKGROUND, ROW_FRAME, rect([x, y], [ROW_FRAME[2], ROW_FRAME[3]]), None);
        draw_key(host, d, key, point([x + 1.0, y + 1.0]), None);
        for (col, (sprite, direction)) in BUTTONS.iter().zip(ENC_COLS).enumerate() {
            let [x, y, w, h] = button_rect(line, col);
            d.sprite(sprite, [0.0, 0.0, w, h], rect([x, y], [w, h]), None);
            if direction == *face {
                d.sprite(RING, [0.0, 0.0, RING_SIZE[0], RING_SIZE[1]], rect([x - 1.0, y - 1.0], RING_SIZE), None);
            }
        }
    }

    let (u, dy) = match most(faces.len()) {
        0 => (249.0, 0.0),
        most => (242.0, ((BAR[3] - HANDLE) * top as f32 / most as f32).floor()),
    };
    d.sprite("ae2:gui/pattern_modes", [u, 0.0, BAR[2], HANDLE], rect([BAR[0], BAR[1] + dy], [BAR[2], HANDLE]), None);

    if let Some(i) = locked_slot().filter(|i| *i < 36) {
        let at = if i < 9 {
            [INVENTORY[0] + 18.0 * i as f32, INVENTORY[1] + 58.0]
        } else {
            [INVENTORY[0] + 18.0 * ((i - 9) % 9) as f32, INVENTORY[1] + 18.0 * ((i - 9) / 9) as f32]
        };
        d.fill(rect(at, [16.0, 16.0]), 0x8020_2020);
    }
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2]) -> Option<String> {
    let faces = client_rows(host);
    let top = top(faces.len());
    faces.iter().skip(top).take(VISIBLE).enumerate().find_map(|(line, (key, _))| {
        let [x, y] = row_at(line);
        inside(at, [x, y, 18.0, ROW_HEIGHT]).then(|| key_name(host, key))
    })
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: SIZE[0],
        height: SIZE[1],
        slots: SLOT_AT.map(|position| Some(ScreenSlot { position, ..Default::default() })).to_vec(),
        inventory_x: INVENTORY[0],
        inventory_y: INVENTORY[1],
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

pub(super) fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != ENCODER_MENU {
        return None;
    }
    let locked = <[u8; 4]>::try_from(open.extra).ok().map(|b| u32::from_le_bytes(b) as usize);
    *LOCKED.lock().unwrap_or_else(PoisonError::into_inner) = locked;
    SCROLL.store(0, Ordering::Relaxed);
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.origin))
            .with_click(|host, frame, _right| click(host, frame.at))
            .with_tooltip(|host, frame, _slot, lines| {
                if lines.is_empty()
                    && let Some(name) = tooltip(host, frame.at)
                {
                    lines.push((Text::literal(name), u32::MAX));
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::wire::enc_decode;

    fn centre(r: [f32; 4]) -> [f32; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn leaving_the_world_resets_the_scroll_and_the_locked_slot() {
        SCROLL.store(5, Ordering::Relaxed);
        *LOCKED.lock().unwrap() = Some(3);
        crate::addons::advanced_ae::encoder::client_forget();
        assert_eq!((top(12), locked_slot()), (0, None));
    }

    #[test]
    fn layout_matches_upstream() {
        let layout = layout();
        assert_eq!((layout.width, layout.height), (176.0, 204.0));
        let slots: Vec<[f32; 2]> = layout.slots.iter().map(|s| s.as_ref().expect("a slot").position).collect();
        assert_eq!(slots, [[53.0, 15.0], [107.0, 15.0]]);
        assert_eq!((layout.inventory_x, layout.inventory_y), (8.0, 122.0));
    }

    #[test]
    fn buttons_sit_at_upstreams_columns_inside_the_list() {
        assert_eq!(button_rect(0, 0), [41.0, 36.0, 13.0, 15.0]);
        assert_eq!(button_rect(3, 6), [131.0, 90.0, 13.0, 15.0]);
        let last = button_rect(VISIBLE - 1, ENC_COLS.len() - 1);
        assert!(last[0] + last[2] < BAR[0] && last[1] + last[3] <= BAR[1] + BAR[3]);
    }

    #[test]
    fn a_click_names_the_scrolled_row_and_column() {
        for line in 0..VISIBLE {
            for col in 0..ENC_COLS.len() {
                let id = button_at(centre(button_rect(line, col)), 5, 12).expect("a button");
                assert_eq!(enc_decode(id), Some((5 + line, col)));
            }
        }
        assert_eq!(button_at([40.0, 40.0], 0, 4), None);
        assert_eq!(button_at(centre(button_rect(2, 0)), 0, 2), None);
        assert_eq!(button_at(centre(button_rect(0, 0)), 0, 0), None);
    }

    #[test]
    fn scrolling_stays_within_the_rows() {
        assert_eq!((most(0), most(4), most(12)), (0, 0, 8));
        assert_eq!(wheel(0, 12, 1.0), 0);
        assert_eq!(wheel(0, 12, -1.0), 1);
        assert_eq!(wheel(8, 12, -1.0), 8);
        assert_eq!(wheel(3, 12, 0.0), 3);
        assert_eq!(bar_row(BAR[1], 12), 0);
        assert_eq!(bar_row(BAR[1] + BAR[3], 12), 8);
        assert_eq!(bar_row(BAR[1] + BAR[3], 3), 0);
        assert_eq!(enc_decode(CLIENT_ONLY), None);
    }
}
