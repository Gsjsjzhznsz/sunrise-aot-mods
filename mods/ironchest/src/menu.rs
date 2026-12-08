// SPDX-License-Identifier: GPL-3.0-or-later
//! The single parameterized menu Part and screen factory.

use std::sync::Arc;

use ironchest_core::{ALL_TIERS, ChestLayout, ChestTier, tier_by_block_id};
use mod_api::{
    ClientHost, MenuContainer, MenuPart, MenuScreen, MenuScreenFactory, MenuScreenLayout,
    MenuScreenOpen, MenuSlotRulesEvent, ScreenSlot,
};

/// Server-side slot policy shared by all tiers. The dirt menu accepts dirt only.
#[derive(Default)]
pub struct ChestMenuPart;

#[mod_api::sunrise_part]
impl MenuPart for ChestMenuPart {
    fn menu_slot_rules(&self, host: &dyn mod_api::Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != dirt_menu_id() || event.container != MenuContainer::Main {
            return;
        }
        let allowed = event
            .stack
            .item()
            .id(host)
            .is_some_and(|id| id == "minecraft:dirt");
        if !allowed {
            event.may_place = false;
        }
    }
}

pub fn menu_id(tier: ChestTier) -> String {
    format!("ironchest:{}", tier.spec().texture)
}

pub fn dirt_menu_id() -> String {
    "ironchest:dirt_chest".to_owned()
}

/// One closure builds the screen for every tier.
pub fn screen_factory() -> Arc<dyn MenuScreenFactory> {
    Arc::new(|_: &dyn ClientHost, open: MenuScreenOpen<'_>| {
        let tier = menu_tier(open.menu)?;
        if open.backing_slots != tier.slots() {
            return None;
        }
        let layout = ChestLayout::for_tier(tier);
        Some(MenuScreen::new(MenuScreenLayout {
            width: layout.width,
            height: layout.height,
            slots: layout
                .chest_slots
                .iter()
                .map(|slot| {
                    Some(ScreenSlot {
                        position: [slot.x, slot.y],
                        no_item_icon: None,
                    })
                })
                .collect(),
            inventory_x: layout.inventory_x,
            inventory_y: layout.inventory_y,
            title_label: Some(layout.title_label),
            inventory_label: Some(layout.inventory_label),
            ..MenuScreenLayout::default()
        }))
    })
}

fn menu_tier(menu: &str) -> Option<ChestTier> {
    let path = menu.split_once(':').map_or(menu, |(_, path)| path);
    ALL_TIERS
        .into_iter()
        .find(|tier| tier.spec().texture == path)
        .or_else(|| tier_by_block_id(path))
}
