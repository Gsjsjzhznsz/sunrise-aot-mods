//! Upstream `GuiExIOPort` over AE2's `io_port.json`: AE2's 12 cell slots and toolbar, a five-slot card panel and its own title.

use super::CARD_SLOTS;
use crate::api::menu::{IO_PORT_DIRECTION, IO_PORT_FULLNESS, IO_PORT_REDSTONE, side_panel, state_button, translate};
use mod_api::*;

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 166.0;
const TEXT: u32 = 0xFF40_4040;
const CELLS: usize = 6;
const DIRECTION_AT: [f32; 2] = [80.0, 17.0];
const UPGRADE_ICON: [f32; 2] = [240.0, 208.0];
const FULLNESS_ICONS: [[f32; 2]; 3] = [[0.0, 80.0], [16.0, 80.0], [32.0, 80.0]];
const REDSTONE_ICONS: [[f32; 2]; 4] = [[48.0, 0.0], [0.0, 0.0], [16.0, 0.0], [32.0, 0.0]];

fn input_slot(i: usize) -> [f32; 2] {
    [19.0 + 18.0 * (i % 2) as f32, 17.0 + 18.0 * (i / 2) as f32]
}

fn output_slot(i: usize) -> [f32; 2] {
    [122.0 + 18.0 * (i % 2) as f32, 17.0 + 18.0 * (i / 2) as f32]
}

fn card_slot(i: usize) -> [f32; 2] {
    [WIDTH + 10.0, 8.0 + 18.0 * i as f32]
}

/// The left toolbar's places, 16 pixels with 4 between.
fn toolbar(i: usize) -> [f32; 2] {
    [-20.0, 8.0 + 20.0 * i as f32]
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn layout() -> MenuScreenLayout {
    let slot = |position| Some(ScreenSlot { position, no_item_icon: None });
    let slots = (0..CELLS).map(input_slot).chain((0..CELLS).map(output_slot)).chain((0..CARD_SLOTS).map(card_slot));
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: slots.map(slot).collect(),
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// Menu data is `[active, mode, full, redstone]`; the redstone entry is negative without a Redstone Card.
fn value(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}

fn has_redstone(data: &[i32]) -> bool {
    data.get(3).is_some_and(|&r| r >= 0)
}

fn button_at(data: &[i32], at: [f32; 2]) -> Option<i32> {
    if inside(at, square(DIRECTION_AT)) {
        Some(IO_PORT_DIRECTION)
    } else if inside(at, square(toolbar(0))) {
        Some(IO_PORT_FULLNESS)
    } else if has_redstone(data) && inside(at, square(toolbar(1))) {
        Some(IO_PORT_REDSTONE)
    } else {
        None
    }
}

fn item_icon(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    let key = host.item_keys().into_iter().find(|k| k.id(host) == Some(id))?;
    ItemStack::new(key, 1)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("ae2:gui/io_port", [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    side_panel(d, o, WIDTH, CARD_SLOTS);
    d.text(&translate(host, "gui.expatternprovider.ex_io_port", "ME Extended IO Port"), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, 73.0]), TEXT, false);
    for i in 0..CELLS {
        d.sprite("ae2:gui/states", square([240.0, 0.0]), place(square(input_slot(i))), Some(0x66FF_FFFF));
    }
    for i in 0..CARD_SLOTS {
        d.sprite("ae2:gui/states", square(UPGRADE_ICON), place(square(card_slot(i))), Some(0x66FF_FFFF));
    }
    // A cell and a drive either side of the direction button.
    for (id, x) in [("ae2:item_storage_cell_1k", 58.0), ("ae2:drive", 102.0)] {
        if let Some(stack) = item_icon(host, id) {
            d.gui_draw_item_with(&stack, point([x, 17.0]), None);
        }
    }
    state_button(d, o, DIRECTION_AT, if value(data, 1) == 1 { [48.0, 48.0] } else { [32.0, 48.0] });
    state_button(d, o, toolbar(0), FULLNESS_ICONS[value(data, 2).clamp(0, 2) as usize]);
    if has_redstone(data) {
        state_button(d, o, toolbar(1), REDSTONE_ICONS[value(data, 3).clamp(0, 3) as usize]);
    }
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let t = |k: &str, f: &str| translate(host, k, f);
    let (title, word) = match button_at(data, at) {
        Some(IO_PORT_DIRECTION) => (
            t("gui.tooltips.ae2.TransferDirection", "Transfer Direction"),
            if value(data, 1) == 1 { t("gui.tooltips.ae2.TransferToStorageCell", "Transfer data to Storage Cell") } else { t("gui.tooltips.ae2.TransferToNetwork", "Transfer data to Network") },
        ),
        Some(IO_PORT_FULLNESS) => (
            "Fullness Mode".to_owned(),
            match value(data, 2) {
                1 => t("gui.tooltips.ae2.MoveWhenWorkIsDone", "Move to output when work is done."),
                2 => t("gui.tooltips.ae2.MoveWhenFull", "Move to output when full."),
                _ => t("gui.tooltips.ae2.MoveWhenEmpty", "Move to output when empty."),
            },
        ),
        Some(IO_PORT_REDSTONE) => (
            t("gui.tooltips.ae2.RedstoneMode", "Redstone Mode"),
            match value(data, 3) {
                1 => t("gui.tooltips.ae2.ActiveWithoutSignal", "Active without signal"),
                2 => t("gui.tooltips.ae2.ActiveWithSignal", "Active with signal"),
                3 => t("gui.tooltips.ae2.ActiveOnPulse", "Activate once per pulse"),
                _ => t("gui.tooltips.ae2.AlwaysActive", "Always active"),
            },
        ),
        _ => return Vec::new(),
    };
    vec![title, format!("§7{word}")]
}

pub(super) fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.data, frame.origin))
            .with_click(|_host, frame, _right| button_at(frame.data, frame.at))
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
    use crate::addons::extendedae::io_port::EX_IO_PORT_MENU;

    fn centre(p: [f32; 2]) -> [f32; 2] {
        [p[0] + 8.0, p[1] + 8.0]
    }

    #[test]
    fn layout_has_17_slots_in_menu_order() {
        let l = layout();
        assert_eq!(l.slots.len(), 12 + CARD_SLOTS);
        let at = |i: usize| l.slots[i].as_ref().map(|s| s.position);
        assert_eq!(at(0), Some([19.0, 17.0]));
        assert_eq!(at(5), Some([37.0, 53.0]));
        assert_eq!(at(6), Some([122.0, 17.0]));
        assert_eq!(at(11), Some([140.0, 53.0]));
        assert_eq!(at(12), Some([186.0, 8.0]));
        assert_eq!(at(16), Some([186.0, 80.0]));
        assert_eq!(EX_IO_PORT_MENU, "extendedae:ex_io_port");
    }

    #[test]
    fn card_panel_slots_do_not_overlap_cells() {
        for i in 0..CARD_SLOTS {
            assert!(card_slot(i)[0] > WIDTH);
        }
    }

    #[test]
    fn buttons_map_to_the_io_port_ids() {
        let with = [1, 0, 0, 0];
        assert_eq!(button_at(&with, centre(DIRECTION_AT)), Some(IO_PORT_DIRECTION));
        assert_eq!(button_at(&with, centre(toolbar(0))), Some(IO_PORT_FULLNESS));
        assert_eq!(button_at(&with, centre(toolbar(1))), Some(IO_PORT_REDSTONE));
        assert_eq!(button_at(&with, [50.0, 50.0]), None);
    }

    #[test]
    fn redstone_button_needs_a_redstone_card() {
        let without = [1, 0, 0, -1];
        assert_eq!(button_at(&without, centre(toolbar(1))), None);
        assert_eq!(button_at(&without, centre(toolbar(0))), Some(IO_PORT_FULLNESS));
        assert_eq!(button_at(&[], centre(toolbar(1))), None);
    }
}
