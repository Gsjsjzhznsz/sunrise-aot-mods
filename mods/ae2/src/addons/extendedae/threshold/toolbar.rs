//! What both screens share: AE2's left toolbar and its hit tests.

use crate::api::menu::{PART_BACK, PART_FUZZY, state_button};
use mod_api::{DrawContext, ScreenSlot};

pub(super) const TEXT: u32 = 0xFF40_4040;

/// AE2's fuzzy mode icons in states.png and their words, in `FuzzyMode` order.
const FUZZY_MODES: [([f32; 2], &str); 5] = [
    ([64.0, 96.0], "Match Any"),
    ([48.0, 96.0], "Split Damaged Items"),
    ([32.0, 96.0], "Split Damage at 75%"),
    ([16.0, 96.0], "Split Damage at 50%"),
    ([0.0, 96.0], "Split Damage at 25%"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Button {
    pub id: i32,
    pub icon: [f32; 2],
    pub title: &'static str,
    pub value: &'static str,
}

/// The fuzzy button for a menu data slot, which is negative without a Fuzzy Card.
pub(super) fn fuzzy(mode: i32) -> Option<Button> {
    let (icon, value) = *FUZZY_MODES.get(usize::try_from(mode).ok()?)?;
    Some(Button { id: PART_FUZZY, icon, title: "Fuzzy Comparison", value })
}

pub(super) fn place(i: usize) -> [f32; 2] {
    [-20.0, 8.0 + 20.0 * i as f32]
}

pub(super) fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

pub(super) fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

/// The `i`-th upgrade slot in the panel beside a 176 wide screen.
pub(super) fn card_slot(i: usize) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: [186.0, 8.0 + 18.0 * i as f32], no_item_icon: None })
}

fn under(buttons: &[Button], at: [f32; 2]) -> Option<&Button> {
    buttons.iter().enumerate().find(|(i, _)| inside(at, square(place(*i)))).map(|(_, b)| b)
}

pub(super) fn draw(d: &mut dyn DrawContext, o: [f32; 2], buttons: &[Button]) {
    for (i, button) in buttons.iter().enumerate() {
        state_button(d, o, place(i), button.icon);
    }
}

/// The id to send for a press on a button; a right press asks for the setting before.
pub(super) fn click(buttons: &[Button], at: [f32; 2], right: bool) -> Option<i32> {
    under(buttons, at).map(|b| if right { b.id | PART_BACK } else { b.id })
}

pub(super) fn tooltip(buttons: &[Button], at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let Some(button) = under(buttons, at) else { return false };
    lines.push(button.title.to_owned());
    lines.push(format!("§7{}", button.value));
    true
}
