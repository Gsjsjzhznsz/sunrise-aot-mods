//! What the three storage bus screens share: the window, upgrade panel and AE2's storage bus toolbar.

use crate::api::menu::{
    PART_ACCESS, PART_BACK, PART_EXTRACT_FILTER, PART_REPORT, client_screen_data, side_panel, state_button, translate,
};
use mod_api::*;

pub(super) const WIDTH: f32 = 176.0;
pub(super) const TEXT: u32 = 0xFF40_4040;
/// A press the client keeps: the server ignores negative button ids.
pub(super) const CLIENT_ONLY: i32 = -1;

/// A toolbar button: id, states.png icon, title and value, in AE2's words.
pub(super) type Button = (i32, [f32; 2], &'static str, &'static str);

pub(super) fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

pub(super) fn bar_place(i: usize) -> [f32; 2] {
    [-20.0, 8.0 + 20.0 * i as f32]
}

pub(super) fn on_bar(at: [f32; 2], i: usize) -> bool {
    let [x, y] = bar_place(i);
    inside(at, [x, y, 16.0, 16.0])
}

fn card_slot(i: usize) -> [f32; 2] {
    [WIDTH + 10.0, 8.0 + 18.0 * i as f32]
}

pub(super) fn layout(height: f32, cards: usize) -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height,
        slots: (0..cards).map(|i| Some(ScreenSlot { position: card_slot(i), no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: height - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// Upstream's storage filter, filter-on-extract and access toggles, from AE2's storage bus data slots 8, 7 and 6.
pub(super) fn bus_buttons(data: &[i32]) -> [Button; 3] {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    let report = if d(8) != 0 {
        (PART_REPORT, [96.0, 48.0], "Report Inaccessible Items", "Yes: Items that cannot be extracted will be visible.")
    } else {
        (PART_REPORT, [80.0, 48.0], "Report Inaccessible Items", "No: Only extractable items will be visible.")
    };
    let extract = if d(7) != 0 {
        (PART_EXTRACT_FILTER, [176.0, 48.0], "Filtered Operations", "Filter on insertion only.")
    } else {
        (PART_EXTRACT_FILTER, [160.0, 48.0], "Filtered Operations", "Filter on insert and extract.")
    };
    let mode = d(6).clamp(0, 2) as usize;
    let access = (
        PART_ACCESS,
        [[32.0, 144.0], [16.0, 144.0], [0.0, 144.0]][mode],
        "Input/Output Mode",
        ["Bi-Directional", "Extract Only", "Insert Only"][mode],
    );
    [report, extract, access]
}

pub(super) fn button_under(buttons: &[Button], at: [f32; 2], right: bool) -> Option<i32> {
    let i = (0..buttons.len()).find(|&i| on_bar(at, i))?;
    Some(buttons[i].0 | if right { PART_BACK } else { 0 })
}

pub(super) fn button_tooltip(buttons: &[Button], at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let Some(i) = (0..buttons.len()).find(|&i| on_bar(at, i)) else { return false };
    lines.push(buttons[i].2.to_owned());
    lines.push(format!("§7{}", buttons[i].3));
    true
}

pub(super) struct Window {
    pub(super) texture: &'static str,
    pub(super) height: f32,
    pub(super) title: (&'static str, &'static str),
    pub(super) title_y: f32,
    pub(super) cards: usize,
}

impl Window {
    pub(super) fn draw(&self, host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], buttons: &[Button]) {
        d.sprite(self.texture, [0.0, 0.0, WIDTH, self.height], [o[0], o[1], WIDTH, self.height], None);
        d.text(&translate(host, self.title.0, self.title.1), [o[0] + 8.0, o[1] + self.title_y], TEXT, false);
        d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + self.height - 93.0], TEXT, false);
        side_panel(d, o, WIDTH, self.cards);
        for (i, button) in buttons.iter().enumerate() {
            state_button(d, o, bar_place(i), button.1);
        }
    }
}

pub(super) fn data_buttons() -> [Button; 3] {
    bus_buttons(&client_screen_data())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_follows_the_data_slots() {
        let ids = bus_buttons(&[]).map(|b| b.0);
        assert_eq!(ids, [PART_REPORT, PART_EXTRACT_FILTER, PART_ACCESS]);
        let set = bus_buttons(&[18, -1, 0, 0, -1, -1, 2, 1, 1]);
        assert_eq!(set.map(|b| b.1), [[96.0, 48.0], [176.0, 48.0], [0.0, 144.0]]);
        assert_eq!(button_under(&set, [-12.0, 36.0], false), Some(PART_EXTRACT_FILTER));
        assert_eq!(button_under(&set, [-12.0, 56.0], true), Some(PART_ACCESS | PART_BACK));
        assert_eq!(button_under(&set, [-12.0, 76.0], false), None);
    }

    #[test]
    fn card_slots_sit_in_the_side_panel() {
        let slots = layout(207.0, 2).slots;
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[1].as_ref().map(|s| s.position), Some([186.0, 26.0]));
        assert_eq!(layout(256.0, 4).inventory_y, 174.0);
    }
}
