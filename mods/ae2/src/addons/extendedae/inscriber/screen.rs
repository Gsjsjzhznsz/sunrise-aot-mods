//! Upstream `GuiExInscriber` over `ex_inscriber.json`: one inscription job a page, the page kept on the client.

use super::logic::{self, BTN_EXPORT, BTN_SEPARATE, BTN_STACK, CARD_FROM, CARD_SLOTS, D_EXPORT, D_SEPARATE, D_STACK, MAX_STEPS, Part, THREADS};
use super::EX_INSCRIBER_MENU;
use crate::api::menu::{side_panel, state_button, translate};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 187.0;
const TEXT: u32 = 0xFF40_4040;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const HIDDEN: [f32; 2] = [-10_000.0, -10_000.0];
const TOP: [f32; 2] = [45.0, 27.0];
const MIDDLE: [f32; 2] = [63.0, 50.0];
const BOTTOM: [f32; 2] = [45.0, 73.0];
const OUTPUT: [f32; 2] = [113.0, 51.0];
const PROGRESS_BAR: [f32; 4] = [135.0, 50.0, 6.0, 18.0];
const PROGRESS_SOURCE: [f32; 2] = [135.0, 188.0];
const TOOLBAR_X: f32 = -18.0;
const TOOLBAR_STEP: f32 = 20.0;
/// AE2's empty-slot icons in states.png (the press, the input and the upgrade slot).
const PRESS_ICON: [f32; 2] = [224.0, 32.0];
const INPUT_ICON: [f32; 2] = [224.0, 48.0];
const UPGRADE_ICON: [f32; 2] = [240.0, 208.0];
/// nicons.png: the stack buttons' icons (one, and sixty-four) and the page arrows.
const SINGLE_ICON: [f32; 2] = [0.0, 16.0];
const STACKED_ICON: [f32; 2] = [16.0, 16.0];
const NEXT_ICON: [f32; 2] = [48.0, 0.0];
const PREVIOUS_ICON: [f32; 2] = [32.0, 0.0];

static PAGE: AtomicUsize = AtomicUsize::new(0);

pub(super) fn client_forget() {
    PAGE.store(0, Ordering::Relaxed);
}

fn turned(page: usize, forward: bool) -> usize {
    (page + if forward { 1 } else { THREADS - 1 }) % THREADS
}

/// A button on the left toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Separate,
    Export,
    Stack,
    Page { forward: bool },
}

/// The buttons shown on `page` in toolbar order: the three settings, then next and previous where there is a page
/// to go to; a hidden one gives up its place.
fn toolbar(page: usize) -> Vec<([f32; 2], Button)> {
    let pages = [(page + 1 < THREADS, true), (page > 0, false)].into_iter().filter_map(|(shown, forward)| shown.then_some(Button::Page { forward }));
    [Button::Separate, Button::Export, Button::Stack]
        .into_iter()
        .chain(pages)
        .enumerate()
        .map(|(i, button)| ([TOOLBAR_X, 8.0 + TOOLBAR_STEP * i as f32], button))
        .collect()
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn button_at(page: usize, at: [f32; 2]) -> Option<Button> {
    toolbar(page).into_iter().find(|(place, _)| inside(at, square(*place))).map(|(_, button)| button)
}

fn part_position(part: Part) -> [f32; 2] {
    match part {
        Part::Top => TOP,
        Part::Bottom => BOTTOM,
        Part::Middle => MIDDLE,
        Part::Output => OUTPUT,
    }
}

/// Where container slot `slot` sits with `page` shown: its thread's own on that page, off screen on the others, a
/// card in the panel beside the screen.
fn slot_position(page: usize, slot: usize) -> [f32; 2] {
    match logic::part_of(slot) {
        Some((thread, part)) if thread == page => part_position(part),
        Some(_) => HIDDEN,
        None => [WIDTH + 10.0, 8.0 + 18.0 * (slot - CARD_FROM) as f32],
    }
}

/// AE2's vertical `ProgressBar`: whole pixels of `progress` steps of 200, filled from the bottom.
fn bar_height(progress: i32) -> i32 {
    PROGRESS_BAR[3] as i32 * progress.clamp(0, MAX_STEPS) / MAX_STEPS
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..logic::SLOTS).map(|slot| Some(ScreenSlot { position: slot_position(0, slot), no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn show_page(host: &dyn ClientHost, page: usize) {
    PAGE.store(page, Ordering::Relaxed);
    for slot in 0..CARD_FROM {
        if host.set_screen_slot(EX_INSCRIBER_MENU, slot, Some(slot_position(page, slot))).is_err() {
            return;
        }
    }
}

fn flag(data: &[i32], index: usize) -> bool {
    data.get(index).copied().unwrap_or(0) != 0
}

fn single(data: &[i32]) -> bool {
    data.get(D_STACK).copied() == Some(logic::SINGLE as i32)
}

fn progress(data: &[i32], page: usize) -> i32 {
    data.get(page).copied().unwrap_or(0)
}

/// The toolbar's icon on states.png for the setting `button`, with the flags in `data`.
fn state_icon(button: Button, data: &[i32]) -> Option<[f32; 2]> {
    match button {
        Button::Separate => Some(if flag(data, D_SEPARATE) { [80.0, 96.0] } else { [96.0, 96.0] }),
        Button::Export => Some(if flag(data, D_EXPORT) { [128.0, 96.0] } else { [112.0, 96.0] }),
        Button::Stack | Button::Page { .. } => None,
    }
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    let page = PAGE.load(Ordering::Relaxed);
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/ex_inscriber", [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.expatternprovider.ex_inscriber", "Extended Inscriber"), point([8.0, 6.0]), TEXT, false);
    let number = translate(host, "gui.expatternprovider.ex_inscriber.number", "Inscription Job %s").replace("%s", &(page + 1).to_string());
    d.text(&number, point([8.0, 18.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, CARD_SLOTS);
    // An item in the slot draws over the icon of an empty one.
    let faint = Some(0x66FF_FFFF);
    let mut icon = |at: [f32; 2], from: [f32; 2]| d.sprite("ae2:gui/states", [from[0], from[1], 16.0, 16.0], place(square(at)), faint);
    icon(TOP, PRESS_ICON);
    icon(BOTTOM, PRESS_ICON);
    icon(MIDDLE, INPUT_ICON);
    for i in 0..CARD_SLOTS {
        icon(slot_position(page, CARD_FROM + i), UPGRADE_ICON);
    }
    let height = bar_height(progress(data, page)) as f32;
    if height > 0.0 {
        let [x, y, w, h] = PROGRESS_BAR;
        let skipped = h - height;
        d.sprite("extendedae:gui/ex_inscriber", [PROGRESS_SOURCE[0], PROGRESS_SOURCE[1] + skipped, w, height], place([x, y + skipped, w, height]), None);
    }
    for (at, button) in toolbar(page) {
        if let Some(icon) = state_icon(button, data) {
            state_button(d, o, at, icon);
            continue;
        }
        let icon = match button {
            Button::Stack if single(data) => SINGLE_ICON,
            Button::Stack => STACKED_ICON,
            Button::Page { forward: true } => NEXT_ICON,
            _ => PREVIOUS_ICON,
        };
        d.sprite("ae2:gui/states", [240.0, 240.0, 16.0, 16.0], place(square(at)), None);
        d.sprite("extendedae:gui/nicons", [icon[0], icon[1], 16.0, 16.0], place(square(at)), None);
    }
}

fn click(host: &dyn ClientHost, at: [f32; 2]) -> Option<i32> {
    let page = PAGE.load(Ordering::Relaxed);
    Some(match button_at(page, at)? {
        Button::Separate => BTN_SEPARATE,
        Button::Export => BTN_EXPORT,
        Button::Stack => BTN_STACK,
        Button::Page { forward } => {
            show_page(host, turned(page, forward));
            CLIENT_ONLY
        }
    })
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let page = PAGE.load(Ordering::Relaxed);
    let t = |key: &str, fallback: &str| translate(host, key, fallback);
    let setting = |title: String, value: String| vec![title, format!("§7{value}")];
    match button_at(page, at) {
        Some(Button::Separate) => {
            let value = if flag(data, D_SEPARATE) {
                t("gui.tooltips.ae2.InscriberSidenessSeparate", "Automation can access slots from specific sides. Top and bottom slots can be extracted from.")
            } else {
                t("gui.tooltips.ae2.InscriberSidenessCombined", "Automation can access any slot from any side. Input slots cannot be extracted from.")
            };
            return setting(t("gui.tooltips.ae2.InscriberSideness", "Automation Access Mode"), value);
        }
        Some(Button::Export) => {
            let value = if flag(data, D_EXPORT) {
                t("gui.tooltips.ae2.AutoExportOn", "Produced items will be auto-exported through any extraction side.")
            } else {
                t("gui.tooltips.ae2.AutoExportOff", "Produced items will be not be auto-exported.")
            };
            return setting(t("gui.tooltips.ae2.AutoExport", "Auto-Export"), value);
        }
        Some(Button::Stack) => {
            let value = if single(data) {
                t("gui.expatternprovider.ex_inscriber.unstackable", "Stack to 1")
            } else {
                t("gui.expatternprovider.ex_inscriber.stackable", "Stack to 64")
            };
            return setting(t("gui.tooltips.ae2.InscriberBufferSize", "Input Slot Stack Size"), value);
        }
        Some(Button::Page { forward: true }) => return vec![t("gui.expatternprovider.ex_inscriber.next", "Next Inscription Job")],
        Some(Button::Page { forward: false }) => return vec![t("gui.expatternprovider.ex_inscriber.pre", "Previous Inscription Job")],
        None => {}
    }
    if inside(at, PROGRESS_BAR) {
        return vec![format!("{}%", progress(data, page).clamp(0, MAX_STEPS) * 100 / MAX_STEPS)];
    }
    Vec::new()
}

pub(super) fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    PAGE.store(0, Ordering::Relaxed);
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.data, frame.origin))
            .with_click(|host, frame, _right| click(host, frame.at))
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
    fn client_forget_returns_to_the_first_job() {
        PAGE.store(3, Ordering::Relaxed);
        client_forget();
        assert_eq!(PAGE.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn pages_wrap_over_the_four_jobs() {
        let mut page = 0;
        for expected in [1, 2, 3, 0] {
            page = turned(page, true);
            assert_eq!(page, expected);
        }
        assert_eq!((turned(0, false), turned(3, false), turned(2, false)), (3, 2, 1));
    }

    #[test]
    fn the_toolbar_runs_the_settings_then_the_pages_that_exist() {
        let names = |page| toolbar(page).into_iter().map(|(_, b)| b).collect::<Vec<_>>();
        let next = Button::Page { forward: true };
        let previous = Button::Page { forward: false };
        assert_eq!(names(0), [Button::Separate, Button::Export, Button::Stack, next]);
        assert_eq!(names(2), [Button::Separate, Button::Export, Button::Stack, next, previous]);
        assert_eq!(names(3), [Button::Separate, Button::Export, Button::Stack, previous]);
        let ys: Vec<f32> = toolbar(2).into_iter().map(|(at, _)| at[1]).collect();
        assert_eq!(ys, [8.0, 28.0, 48.0, 68.0, 88.0]);
        assert!(toolbar(2).iter().all(|(at, _)| at[0] == -18.0));
    }

    #[test]
    fn a_click_finds_its_button() {
        assert_eq!(button_at(0, [-10.0, 10.0]), Some(Button::Separate));
        assert_eq!(button_at(0, [-10.0, 50.0]), Some(Button::Stack));
        assert_eq!(button_at(0, [-10.0, 70.0]), Some(Button::Page { forward: true }));
        assert_eq!(button_at(0, [-10.0, 90.0]), None, "page 0 has no previous button");
        assert_eq!(button_at(0, [-19.0, 10.0]), None);
        assert_eq!(button_at(0, [-1.0, 10.0]), None);
    }

    #[test]
    fn progress_bar_height_is_whole_pixels_of_eighteen() {
        for (steps, height) in [(-1, 0), (0, 0), (11, 0), (12, 1), (100, 9), (199, 17), (200, 18), (250, 18)] {
            assert_eq!(bar_height(steps), height, "at {steps} of 200");
        }
    }

    #[test]
    fn the_shown_page_moves_its_four_slots_in_and_the_others_out() {
        let at = |page, thread, part| slot_position(page, logic::slot(thread, part));
        assert_eq!((at(0, 0, Part::Top), at(0, 0, Part::Middle), at(0, 0, Part::Bottom), at(0, 0, Part::Output)), (TOP, MIDDLE, BOTTOM, OUTPUT));
        assert_eq!(at(0, 1, Part::Top), HIDDEN);
        assert_eq!(at(2, 2, Part::Output), OUTPUT);
        assert_eq!(at(2, 0, Part::Output), HIDDEN);
        for page in 0..THREADS {
            let shown = (0..CARD_FROM).filter(|s| slot_position(page, *s) != HIDDEN).count();
            assert_eq!(shown, 4, "page {page}");
        }
    }

    #[test]
    fn layout_places_the_twenty_container_slots() {
        let l = layout();
        let at = |i: usize| l.slots[i].as_ref().expect("slot present").position;
        assert_eq!(l.slots.len(), 20);
        assert_eq!((at(0), at(1), at(2), at(3)), ([45.0, 27.0], [45.0, 73.0], [63.0, 50.0], [113.0, 51.0]));
        assert_eq!((at(4), at(15)), (HIDDEN, HIDDEN));
        assert_eq!((at(16), at(19)), ([186.0, 8.0], [186.0, 62.0]));
        assert_eq!((l.width, l.height, l.inventory_x, l.inventory_y), (176.0, 187.0, 8.0, 105.0));
    }

    #[test]
    fn the_stack_button_shows_the_current_size() {
        assert!(single(&[0, 0, 0, 0, 0, 0, 1]));
        assert!(!single(&[0, 0, 0, 0, 0, 0, 64]));
        assert!(!single(&[]));
        assert_eq!(state_icon(Button::Separate, &[0, 0, 0, 0, 1]), Some([80.0, 96.0]));
        assert_eq!(state_icon(Button::Export, &[0; 7]), Some([112.0, 96.0]));
        assert_eq!(state_icon(Button::Stack, &[]), None);
    }
}
