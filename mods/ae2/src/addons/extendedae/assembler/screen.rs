//! Upstream `GuiExMolecularAssembler` over `ex_molecular_assembler.json`: one crafting job a page.

use super::THREADS;
use crate::api::menu::{AssemblerJobView, client_assembler_jobs, draw_key, key_name, side_panel, translate};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 197.0;
const TEXT: u32 = 0xFF40_4040;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const HIDDEN: [f32; 2] = [-10_000.0, -10_000.0];
const CARDS: usize = 5;
const GRID_CELLS: usize = 9;
const OUTPUT: [f32; 2] = [126.0, 48.0];
const PROGRESS_BAR: [f32; 4] = [148.0, 48.0, 6.0, 18.0];
const PROGRESS_SOURCE: [f32; 2] = [148.0, 201.0];
const TOOLBAR: [[f32; 2]; 2] = [[-18.0, 8.0], [-18.0, 28.0]];
/// AE2's `Icon.SLOT_BACKGROUND` in states.png, which the background leaves out under the grid.
const SLOT_BACKGROUND: [f32; 4] = [192.0, 192.0, 18.0, 18.0];

static PAGE: AtomicUsize = AtomicUsize::new(0);

pub(super) fn client_forget() {
    PAGE.store(0, Ordering::Relaxed);
}

fn turned(page: usize, forward: bool) -> usize {
    (page + if forward { 1 } else { THREADS - 1 }) % THREADS
}

/// The shown page buttons, next before previous; a hidden one gives up its place in the toolbar.
fn toolbar(page: usize) -> impl Iterator<Item = ([f32; 2], bool)> {
    [(page + 1 < THREADS, true), (page > 0, false)]
        .into_iter()
        .filter_map(|(shown, forward)| shown.then_some(forward))
        .zip(TOOLBAR)
        .map(|(forward, at)| (at, forward))
}

fn grid_position(i: usize) -> [f32; 2] {
    [29.0 + 18.0 * (i % 3) as f32, 30.0 + 18.0 * (i / 3) as f32]
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// AE2's vertical `ProgressBar`: whole pixels of `progress` percent, filled from the bottom.
fn bar_height(progress: i32) -> i32 {
    PROGRESS_BAR[3] as i32 * progress.clamp(0, 100) / 100
}

/// The container's slots: the pattern (not on this screen), the cards, the grid and the output.
fn layout() -> MenuScreenLayout {
    let slots = [HIDDEN]
        .into_iter()
        .chain((0..CARDS).map(|i| [WIDTH + 10.0, 8.0 + 18.0 * i as f32]))
        .chain((0..GRID_CELLS).map(grid_position))
        .chain([OUTPUT])
        .map(|position| Some(ScreenSlot { position, no_item_icon: None }))
        .collect();
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots,
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn shown_job(page: usize) -> Option<AssemblerJobView> {
    client_assembler_jobs().into_iter().nth(page).flatten()
}

fn cell_key(job: Option<&AssemblerJobView>, cell: usize) -> Option<&crate::api::AeKey> {
    job?.grid.iter().find(|(i, _)| *i == cell).map(|(_, key)| key)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let page = PAGE.load(Ordering::Relaxed);
    let job = shown_job(page);
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/ex_molecular_assembler", [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.expatternprovider.ex_molecular_assembler", "Extended Molecular Assembler"), point([8.0, 6.0]), TEXT, false);
    let number = translate(host, "gui.expatternprovider.ex_molecular_assembler.number", "Crafting Job %s").replace("%s", &(page + 1).to_string());
    d.text(&number, point([8.0, 18.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, CARDS);
    for cell in 0..GRID_CELLS {
        let at = grid_position(cell);
        let key = cell_key(job.as_ref(), cell);
        let tint = if key.is_some() { 0xFFFF_FFFF } else { 0x66FF_FFFF };
        d.sprite("ae2:gui/states", SLOT_BACKGROUND, place([at[0] - 1.0, at[1] - 1.0, 18.0, 18.0]), Some(tint));
        if let Some(key) = key {
            draw_key(host, d, key, point(at), None);
        }
    }
    let height = bar_height(job.map_or(0, |j| j.progress)) as f32;
    if height > 0.0 {
        let [x, y, w, h] = PROGRESS_BAR;
        let skipped = h - height;
        d.sprite(
            "extendedae:gui/ex_molecular_assembler",
            [PROGRESS_SOURCE[0], PROGRESS_SOURCE[1] + skipped, w, height],
            place([x, y + skipped, w, height]),
            None,
        );
    }
    for (at, forward) in toolbar(page) {
        let arrow = if forward { [48.0, 0.0, 16.0, 16.0] } else { [32.0, 0.0, 16.0, 16.0] };
        d.sprite("ae2:gui/states", [240.0, 240.0, 16.0, 16.0], place(square(at)), None);
        d.sprite("extendedae:gui/nicons", arrow, place(square(at)), None);
    }
}

fn click(at: [f32; 2]) -> Option<i32> {
    let page = PAGE.load(Ordering::Relaxed);
    let (_, forward) = toolbar(page).find(|(button, _)| inside(at, square(*button)))?;
    PAGE.store(turned(page, forward), Ordering::Relaxed);
    Some(CLIENT_ONLY)
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2]) -> Vec<String> {
    let page = PAGE.load(Ordering::Relaxed);
    if let Some((_, forward)) = toolbar(page).find(|(button, _)| inside(at, square(*button))) {
        return vec![if forward {
            translate(host, "gui.expatternprovider.ex_molecular_assembler.next", "Next Crafting Job")
        } else {
            translate(host, "gui.expatternprovider.ex_molecular_assembler.pre", "Previous Crafting Job")
        }];
    }
    if inside(at, PROGRESS_BAR) {
        return vec![format!("{}%", shown_job(page).map_or(0, |j| j.progress))];
    }
    let Some(cell) = (0..GRID_CELLS).find(|&i| inside(at, square(grid_position(i)))) else { return Vec::new() };
    cell_key(shown_job(page).as_ref(), cell).map(|key| key_name(host, key)).into_iter().collect()
}

pub(super) fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    PAGE.store(0, Ordering::Relaxed);
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.origin))
            .with_click(|_, frame, _right| click(frame.at))
            .with_tooltip(|host, frame, _slot, lines| {
                // A filled card slot arrives with its item's lines, which stay as they are.
                if lines.is_empty() {
                    lines.extend(tooltip(host, frame.at).into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_forget_returns_to_the_first_job() {
        PAGE.store(5, Ordering::Relaxed);
        client_forget();
        assert_eq!(PAGE.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn pages_wrap_over_the_eight_jobs() {
        let mut page = 0;
        for expected in [1, 2, 3, 4, 5, 6, 7, 0] {
            page = turned(page, true);
            assert_eq!(page, expected);
        }
        assert_eq!(turned(0, false), 7);
        assert_eq!(turned(7, false), 6);
    }

    #[test]
    fn end_pages_hide_a_button_and_close_the_gap() {
        let shown = |page| toolbar(page).collect::<Vec<_>>();
        assert_eq!(shown(0), [([-18.0, 8.0], true)]);
        assert_eq!(shown(3), [([-18.0, 8.0], true), ([-18.0, 28.0], false)]);
        assert_eq!(shown(7), [([-18.0, 8.0], false)]);
    }

    #[test]
    fn progress_bar_height_is_whole_pixels_of_eighteen() {
        for (progress, height) in [(-1, 0), (0, 0), (5, 0), (6, 1), (50, 9), (99, 17), (100, 18), (101, 18)] {
            assert_eq!(bar_height(progress), height, "at {progress}%");
        }
    }

    #[test]
    fn layout_places_the_16_container_slots() {
        let l = layout();
        let at = |i: usize| l.slots[i].as_ref().expect("slot present").position;
        assert_eq!(l.slots.len(), 16);
        assert_eq!(at(0), HIDDEN);
        assert_eq!((at(1), at(5)), ([186.0, 8.0], [186.0, 80.0]));
        assert_eq!((at(6), at(8), at(14)), ([29.0, 30.0], [65.0, 30.0], [65.0, 66.0]));
        assert_eq!(at(15), [126.0, 48.0]);
        assert_eq!((l.width, l.height, l.inventory_x, l.inventory_y), (176.0, 197.0, 8.0, 115.0));
    }
}
