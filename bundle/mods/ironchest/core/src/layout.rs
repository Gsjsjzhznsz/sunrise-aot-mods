// SPDX-License-Identifier: GPL-3.0-or-later
//! Exact GUI geometry for every tier.
//!
//! The 12x9 chest is the hard case: 108 storage slots plus the player's 36
//! slots must fit a 520x350 GUI (a 1040x700 window at GUI scale 2) without
//! clipping or overlap. The compact pitch below meets the 232x278 budget.

use crate::tiers::ChestTier;

/// Slot pitch (16 px icon + 2 px gutter).
pub const SLOT_PITCH: f32 = 18.0;
/// Slot icon size.
pub const SLOT_SIZE: f32 = 16.0;
/// Compact title bar.
pub const TITLE_HEIGHT: f32 = 14.0;
/// Gap between the chest grid and the player inventory.
pub const GRID_GAP: f32 = 8.0;
/// Gap between player main inventory and hotbar.
pub const HOTBAR_GAP: f32 = 4.0;
/// Outer margin on every side.
pub const MARGIN: f32 = 8.0;
/// The reference GUI size (1040x700 window at scale 2).
pub const GUI_BUDGET: [f32; 2] = [520.0, 350.0];

/// An axis-aligned rectangle in GUI pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, other: &Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    pub fn overlaps(&self, other: &Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// Top-left of one slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotPos {
    pub index: usize,
    pub x: f32,
    pub y: f32,
}

impl SlotPos {
    pub const fn rect(self) -> Rect {
        Rect::new(self.x, self.y, SLOT_SIZE, SLOT_SIZE)
    }
}

/// All measured geometry for one tier.
#[derive(Clone, Debug, PartialEq)]
pub struct ChestLayout {
    pub tier: ChestTier,
    pub width: f32,
    pub height: f32,
    pub panel: Rect,
    pub chest_grid: Rect,
    pub title_label: [f32; 2],
    pub inventory_label: [f32; 2],
    pub inventory_x: f32,
    pub inventory_y: f32,
    /// Storage slots, in backing order.
    pub chest_slots: Vec<SlotPos>,
    /// 27 main inventory slots, row-major.
    pub player_main: Vec<SlotPos>,
    /// 9 hotbar slots.
    pub hotbar: Vec<SlotPos>,
}

impl ChestLayout {
    pub fn for_tier(tier: ChestTier) -> Self {
        let rows = tier.rows();
        let cols = tier.cols();
        let grid_width = (cols as f32 - 1.0) * SLOT_PITCH + SLOT_SIZE;
        let grid_height = (rows as f32 - 1.0) * SLOT_PITCH + SLOT_SIZE;

        // 9-column player inventory, centred under the chest grid.
        let player_width = 8.0 * SLOT_PITCH + SLOT_SIZE;
        let width = (grid_width + 2.0 * MARGIN).max(player_width + 2.0 * MARGIN);

        let chest_grid_x = (width - grid_width) / 2.0;
        let chest_grid_y = TITLE_HEIGHT + 2.0;
        let inventory_x = (width - player_width) / 2.0;
        let inventory_y = chest_grid_y + grid_height + GRID_GAP;
        let hotbar_y = inventory_y + 3.0 * SLOT_PITCH + HOTBAR_GAP;
        let height = hotbar_y + SLOT_SIZE + MARGIN;

        let mut chest_slots = Vec::with_capacity(tier.slots());
        for row in 0..rows {
            for col in 0..cols {
                chest_slots.push(SlotPos {
                    index: row * cols + col,
                    x: chest_grid_x + col as f32 * SLOT_PITCH,
                    y: chest_grid_y + row as f32 * SLOT_PITCH,
                });
            }
        }
        let mut player_main = Vec::with_capacity(27);
        for row in 0..3 {
            for col in 0..9 {
                player_main.push(SlotPos {
                    index: row * 9 + col,
                    x: inventory_x + col as f32 * SLOT_PITCH,
                    y: inventory_y + row as f32 * SLOT_PITCH,
                });
            }
        }
        let hotbar = (0..9)
            .map(|col| SlotPos {
                index: col,
                x: inventory_x + col as f32 * SLOT_PITCH,
                y: hotbar_y,
            })
            .collect();

        Self {
            tier,
            width,
            height,
            panel: Rect::new(0.0, 0.0, width, height),
            chest_grid: Rect::new(chest_grid_x, chest_grid_y, grid_width, grid_height),
            title_label: [8.0, 4.0],
            inventory_label: [inventory_x, inventory_y - 10.0],
            inventory_x,
            inventory_y,
            chest_slots,
            player_main,
            hotbar,
        }
    }

    /// Every visible slot rectangle, storage first.
    pub fn all_slots(&self) -> impl Iterator<Item = SlotPos> + '_ {
        self.chest_slots
            .iter()
            .chain(&self.player_main)
            .chain(&self.hotbar)
            .copied()
    }

    /// The storage grid's first row centre (used for compact titles).
    pub fn title_center_y(&self) -> f32 {
        self.title_label[1] + 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiers::ALL_TIERS;

    #[test]
    fn every_tier_fits_the_budget() {
        for tier in ALL_TIERS {
            let layout = ChestLayout::for_tier(tier);
            assert!(layout.width <= 232.0, "{tier:?} width {}", layout.width);
            assert!(layout.height <= 278.0, "{tier:?} height {}", layout.height);
            assert!(layout.width <= GUI_BUDGET[0], "{tier:?}");
            assert!(layout.height <= GUI_BUDGET[1], "{tier:?}");
        }
    }

    #[test]
    fn twelve_by_nine_is_the_expected_size() {
        for tier in [ChestTier::Diamond, ChestTier::Crystal, ChestTier::Obsidian] {
            let layout = ChestLayout::for_tier(tier);
            assert_eq!(layout.chest_slots.len(), 108);
            assert_eq!(layout.width, 230.0);
            assert_eq!(layout.height, 266.0);
        }
    }

    #[test]
    fn no_slot_overlaps_any_other_for_any_tier() {
        for tier in ALL_TIERS {
            let layout = ChestLayout::for_tier(tier);
            let slots: Vec<Rect> = layout.all_slots().map(SlotPos::rect).collect();
            for (i, a) in slots.iter().enumerate() {
                for b in slots.iter().skip(i + 1) {
                    assert!(!a.overlaps(b), "{tier:?}: {a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn every_slot_is_inside_the_panel_and_the_gui_budget() {
        let budget = Rect::new(0.0, 0.0, GUI_BUDGET[0], GUI_BUDGET[1]);
        for tier in ALL_TIERS {
            let layout = ChestLayout::for_tier(tier);
            assert!(
                budget.contains(&layout.panel),
                "{tier:?} panel leaves the GUI"
            );
            for slot in layout.all_slots() {
                let rect = slot.rect();
                assert!(
                    layout.panel.contains(&rect),
                    "{tier:?} slot {slot:?} escapes the panel"
                );
                assert!(
                    budget.contains(&rect),
                    "{tier:?} slot {slot:?} escapes the GUI"
                );
            }
        }
    }

    #[test]
    fn chest_grid_and_inventory_do_not_overlap() {
        for tier in ALL_TIERS {
            let layout = ChestLayout::for_tier(tier);
            let inventory = Rect::new(
                layout.inventory_x,
                layout.inventory_y,
                8.0 * SLOT_PITCH + SLOT_SIZE,
                3.0 * SLOT_PITCH,
            );
            assert!(!layout.chest_grid.overlaps(&inventory), "{tier:?}");
            let hotbar = Rect::new(
                layout.inventory_x,
                layout.hotbar[0].y,
                8.0 * SLOT_PITCH + SLOT_SIZE,
                SLOT_SIZE,
            );
            assert!(!inventory.overlaps(&hotbar), "{tier:?}");
            assert!(layout.panel.contains(&hotbar), "{tier:?}");
        }
    }

    #[test]
    fn dirt_chest_has_one_slot_and_a_compact_panel() {
        let layout = ChestLayout::for_tier(ChestTier::Dirt);
        assert_eq!(layout.chest_slots.len(), 1);
        assert_eq!(layout.width, 176.0, "player inventory still needs 176 px");
        assert!(layout.height < 220.0);
    }
}
