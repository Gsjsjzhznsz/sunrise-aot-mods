//! `GUIChest`: each tier's screen, its texture drawn at its size (`drawTexturedModalRect(x, y, 0, 0, xSize, ySize)`;
//! the Netherite and Dark Steel screens stretch their whole 292x256 texture). Like the Java screen, it draws no title
//! or inventory label.

use crate::tiers::{TIERS, tier_of};
use mod_api::*;

pub(crate) fn layout(t: &crate::tiers::Tier) -> MenuScreenLayout {
    let [inv_x, inv_y] = t.inventory_at();
    MenuScreenLayout {
        width: t.gui_w,
        height: t.gui_h,
        slots: t.slot_positions().into_iter().map(|p| Some(ScreenSlot { position: p, ..Default::default() })).collect(),
        inventory_y: inv_y,
        inventory_x: inv_x,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// The screen for one opening of a chest's menu: the menu id is the chest's block id.
pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let tier = tier_of(open.menu)?;
    let t = &TIERS[tier];
    let (gui, w, h) = (t.gui, t.gui_w, t.gui_h);
    Some(MenuScreen::new(layout(t)).with_draw(move |_host, frame, draw| {
        draw.sprite(gui, [0.0, 0.0, w, h], [frame.origin[0], frame.origin[1], w, h], None);
    }))
}
