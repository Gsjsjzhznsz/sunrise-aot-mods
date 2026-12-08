//! `GUIExtremeCrafting`: the table's screen, `dire_crafting_gui.png` drawn from its corner. The Java screen is
//! 238 by 256 and draws a 256-square region of its texture (`drawTexturedModalRect(x, y, 0, 0, ySize, ySize)`); it
//! draws no title or inventory label.

use crate::dire::MENU;
use mod_api::*;

const GUI: &str = "avaritia:gui/dire_crafting_gui";
pub(crate) const WIDTH: f32 = 238.0;
pub(crate) const HEIGHT: f32 = 256.0;

/// `ContainerExtremeCrafting`'s slots: the result at (210, 80), the grid from (12, 8) in 18-pixel steps, the
/// player's inventory from (39, 174) and the hotbar at y 232.
pub(crate) fn slot_positions() -> Vec<[f32; 2]> {
    let mut out = vec![[210.0, 80.0]];
    for row in 0..9 {
        for col in 0..9 {
            out.push([12.0 + col as f32 * 18.0, 8.0 + row as f32 * 18.0]);
        }
    }
    out
}

pub(crate) fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: slot_positions().into_iter().map(|p| Some(ScreenSlot { position: p, ..Default::default() })).collect(),
        inventory_x: 39.0,
        inventory_y: 174.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    Some(MenuScreen::new(layout()).with_draw(move |_host, frame, draw| {
        draw.sprite(GUI, [0.0, 0.0, HEIGHT, HEIGHT], [frame.origin[0], frame.origin[1], HEIGHT, HEIGHT], None);
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dire::SLOTS;

    #[test]
    fn every_slot_has_its_java_place() {
        let p = slot_positions();
        assert_eq!(p.len(), SLOTS);
        assert_eq!(p[0], [210.0, 80.0]);
        assert_eq!(p[1], [12.0, 8.0]);
        assert_eq!(p[81], [12.0 + 8.0 * 18.0, 8.0 + 8.0 * 18.0]);
    }
}
