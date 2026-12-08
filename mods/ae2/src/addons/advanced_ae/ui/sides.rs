//! The directional-output panel: upstream `OutputDirectionScreen`'s button places, drawn over the chamber's screen.

use super::screen::{AE2_ICONS, BUTTON_FRAME, CLEAR_SMALL, ICONS, inside, offset, value};
use crate::addons::advanced_ae::REACTION_CHAMBER_BLOCK;
use crate::addons::advanced_ae::wire::{BTN_CLEAR_SIDES, BTN_SIDE, D_SIDES, RELATIVE};
use crate::api::menu::translate;
use mod_api::*;

pub(super) const PANEL: [f32; 4] = [48.0, 51.0, 79.0, 78.0];
pub(super) const BACK_BUTTON: [f32; 4] = [PANEL[0] + 59.0, PANEL[1] + 4.0, 16.0, 16.0];
const CLEAR_BUTTON: [f32; 4] = [PANEL[0] + 12.0, PANEL[1] + 51.0, 8.0, 8.0];
/// Each side's button within the panel, in `RELATIVE` order; FRONT is the centre.
const PLACES: [[f32; 2]; RELATIVE.len()] = [[27.0, 26.0], [47.0, 46.0], [27.0, 6.0], [27.0, 46.0], [47.0, 26.0], [7.0, 26.0]];
const ALLOWED: u32 = 0xA000_C000;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Press {
    Send(i32),
    Back,
    Blank,
}

pub(super) fn button(side: usize) -> [f32; 4] {
    [PANEL[0] + PLACES[side][0], PANEL[1] + PLACES[side][1], 18.0, 18.0]
}

fn side_at(at: [f32; 2]) -> Option<usize> {
    (0..RELATIVE.len()).find(|&i| inside(at, button(i)))
}

fn allowed(data: &[i32], side: usize) -> bool {
    value(data, D_SIDES) & (1 << side) != 0
}

/// Whether the panel hides any of the 18×18 slot around the item at `at`.
pub(super) fn covers([x, y]: [f32; 2]) -> bool {
    x - 1.0 < PANEL[0] + PANEL[2] && x + 17.0 > PANEL[0] && y - 1.0 < PANEL[1] + PANEL[3] && y + 17.0 > PANEL[1]
}

/// What a press at `at` does; None outside the panel.
pub(super) fn press(at: [f32; 2]) -> Option<Press> {
    if !inside(at, PANEL) {
        return None;
    }
    Some(if let Some(side) = side_at(at) {
        Press::Send(BTN_SIDE + side as i32)
    } else if inside(at, CLEAR_BUTTON) {
        Press::Send(BTN_CLEAR_SIDES)
    } else if inside(at, BACK_BUTTON) {
        Press::Back
    } else {
        Press::Blank
    })
}

fn side_name(side: usize) -> String {
    let (first, rest) = RELATIVE[side].split_at(1);
    format!("{first}{}", rest.to_ascii_lowercase())
}

pub(super) fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    d.gui_nine_slice("recipe_book/overlay_recipe", offset(o, PANEL), 0xFFFF_FFFF);
    for side in 0..RELATIVE.len() {
        let [x, y, w, h] = offset(o, button(side));
        d.sprite(AE2_ICONS, BUTTON_FRAME, [x, y, w, h], None);
        if allowed(data, side) {
            d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], ALLOWED);
        }
    }
    d.sprite(AE2_ICONS, BUTTON_FRAME, offset(o, BACK_BUTTON), None);
    d.sprite(ICONS, CLEAR_SMALL, offset(o, CLEAR_BUTTON), None);
    if let Some(chamber) = Identifier::parse(REACTION_CHAMBER_BLOCK).ok().and_then(|id| host.item_key(&id)) {
        for [x, y, w, h] in [button(0), BACK_BUTTON] {
            d.item(chamber, [o[0] + x + (w - 12.0) / 2.0, o[1] + y + (h - 12.0) / 2.0], 12.0);
        }
    }
}

pub(super) fn tooltip(host: &dyn ClientHost, at: [f32; 2]) -> Vec<String> {
    if let Some(side) = side_at(at) {
        return vec![side_name(side)];
    }
    if inside(at, CLEAR_BUTTON) {
        let hint = translate(host, "gui.tooltips.ae2addonlib.ClearSidesButtonHint", "Disable output from all sides of the machine.");
        return vec![translate(host, "gui.tooltips.ae2addonlib.ClearButton", "Clear"), format!("§7{hint}")];
    }
    if inside(at, BACK_BUTTON) {
        return vec![translate(host, "gui.advanced_ae.ReactionChamber", "Reaction Chamber")];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::wire::DATA_SLOTS;

    fn controls() -> Vec<[f32; 4]> {
        (0..RELATIVE.len()).map(button).chain([BACK_BUTTON, CLEAR_BUTTON]).collect()
    }

    #[test]
    fn the_panel_is_79_by_78_over_the_screens_centre() {
        assert_eq!(PANEL, [48.0, 51.0, 79.0, 78.0]);
        let all = controls();
        for (i, a) in all.iter().enumerate() {
            assert!(a[0] >= PANEL[0] && a[1] >= PANEL[1], "{a:?} leaves the panel");
            assert!(a[0] + a[2] <= PANEL[0] + PANEL[2] && a[1] + a[3] <= PANEL[1] + PANEL[3], "{a:?} leaves the panel");
            for b in &all[i + 1..] {
                let apart = a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn buttons_sit_where_upstream_puts_them() {
        let at = |name: &str| {
            let [x, y, ..] = button(RELATIVE.iter().position(|r| *r == name).unwrap());
            [x - PANEL[0], y - PANEL[1]]
        };
        assert_eq!(at("FRONT"), [27.0, 26.0]);
        assert_eq!(at("TOP"), [27.0, 6.0]);
        assert_eq!(at("BOTTOM"), [27.0, 46.0]);
        assert_eq!(at("RIGHT"), [7.0, 26.0]);
        assert_eq!(at("LEFT"), [47.0, 26.0]);
        assert_eq!(at("BACK"), [47.0, 46.0]);
    }

    #[test]
    fn presses_map_to_the_wire_buttons() {
        let centre = |r: [f32; 4]| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        for side in 0..RELATIVE.len() {
            assert_eq!(press(centre(button(side))), Some(Press::Send(BTN_SIDE + side as i32)));
        }
        assert_eq!(press(centre(CLEAR_BUTTON)), Some(Press::Send(BTN_CLEAR_SIDES)));
        assert_eq!(press(centre(BACK_BUTTON)), Some(Press::Back));
        assert_eq!(press([PANEL[0], PANEL[1]]), Some(Press::Blank));
        assert_eq!(press([PANEL[0] - 1.0, PANEL[1]]), None);
    }

    #[test]
    fn a_button_is_lit_by_its_own_bit() {
        let mut data = [0; DATA_SLOTS];
        data[D_SIDES] = 0b10_0001;
        let lit: Vec<String> = (0..RELATIVE.len()).filter(|&i| allowed(&data, i)).map(side_name).collect();
        assert_eq!(lit, ["Front", "Right"]);
    }

    #[test]
    fn covers_the_slots_it_would_be_drawn_under() {
        assert!(covers([60.0, 42.0]));
        assert!(covers([118.0, 43.0]));
        assert!(covers([8.0 + 18.0 * 4.0, 116.0]));
        assert!(!covers([42.0, 24.0]));
        assert!(!covers([8.0, 98.0]));
        assert!(!covers([80.0, 134.0]));
        assert!(!covers([186.0, 62.0]));
    }
}
