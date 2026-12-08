//! `BlockDoubleCraft` / `BlockTripleCraft` and `ContainerCustomWorkbench`: the compressed crafting tables open a
//! vanilla 3x3 crafting table (`GuiCrafting`), as Java's `openGui(Avaritia.instance, 0, ...)` does.
//!
//! Sunrise opens its own crafting menu for `minecraft:crafting_table` alone, so the tables carry a block entity
//! whose menu (`avaritia:compressed_crafting`) declares a crafting grid: slots 0 to 8 are the grid, which crafts as
//! `CraftingMenu` does, and 9 is the result. As `ContainerWorkbench.onContainerClosed`, closing the menu hands the
//! grid back to the player (dropped where the inventory is full); the block entity keeps nothing between opens.

use mod_api::*;
use std::cell::RefCell;
use std::collections::HashMap;

pub(crate) const BLOCKS: [&str; 2] = ["avaritia:double_craft", "avaritia:triple_craft"];
pub(crate) const MENU: &str = "avaritia:compressed_crafting";
/// The grid's nine slots, then the result (the menu's, never stored).
pub(crate) const GRID: u32 = 9;
pub(crate) const SLOTS: usize = GRID as usize + 1;

const GUI: &str = "minecraft:gui/container/crafting_table";
const LABEL: u32 = 0xFF_404040;

/// The block entity's slots: the grid and the result's place, none reachable from a side (a crafting table has no
/// inventory to pipe into).
pub(crate) fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
        ..Default::default()
    }
}

thread_local! {
    /// The table each player has open (server thread), for handing the grid back on close.
    static OPEN: RefCell<HashMap<u128, BlockEntityRef>> = RefCell::new(HashMap::new());
}

/// `onBlockActivated`: the table's crafting menu opens.
pub(crate) fn open(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let player = host.player(click.player)?;
    let entity = host.block_entity(level, click.pos)?;
    if player.open_menu(host, entity) == Ok(true) {
        OPEN.with(|o| o.borrow_mut().insert(click.player, entity));
    }
    Some(InteractionResult::SuccessServer)
}

/// `ContainerWorkbench.onContainerClosed`: the grid goes back to the player, what doesn't fit dropped by them.
pub(crate) fn closed(host: &mut dyn ServerHost, event: &MenuRemovedEvent<'_>) {
    let Some(entity) = OPEN.with(|o| o.borrow_mut().remove(&event.uuid)) else { return };
    // A player gone mid-teardown leaves the grid in the table; breaking it drops them.
    let Some(player) = event.player else { return };
    let stacks: Vec<ItemStack> = (0..GRID).filter_map(|s| entity.item_slot(host, s).ok().flatten()).collect();
    if stacks.is_empty() {
        return;
    }
    let cleared = host.transaction(|host, tx| {
        for s in 0..GRID {
            entity.set_item_slot(host, tx, s, None).map_err(|_| ())?;
        }
        Ok::<(), ()>(())
    });
    if cleared.is_err() {
        return;
    }
    for stack in stacks {
        let _ = player.give_stack(host, stack);
    }
}

/// `GuiCrafting`: vanilla's crafting table texture, the grid from (30, 17), the result at (124, 35), the title
/// at (28, 6) and the inventory label at (8, 72).
pub(crate) fn layout() -> MenuScreenLayout {
    let mut slots: Vec<Option<ScreenSlot>> = (0..9)
        .map(|i| Some(ScreenSlot { position: [30.0 + (i % 3) as f32 * 18.0, 17.0 + (i / 3) as f32 * 18.0], no_item_icon: None }))
        .collect();
    slots.push(Some(ScreenSlot { position: [124.0, 35.0], no_item_icon: None }));
    MenuScreenLayout {
        width: 176.0,
        height: 166.0,
        slots,
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn label(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    Some(MenuScreen::new(layout()).with_draw(|host, frame, draw| {
        let [x, y] = frame.origin;
        draw.sprite(GUI, [0.0, 0.0, 176.0, 166.0], [x, y, 176.0, 166.0], None);
        draw.text(&label(host, "container.crafting"), [x + 28.0, y + 6.0], LABEL, false);
        draw.text(&label(host, "container.inventory"), [x + 8.0, y + 72.0], LABEL, false);
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_and_result_sit_where_container_workbench_puts_them() {
        let l = layout();
        assert_eq!(l.slots.len(), SLOTS);
        assert_eq!(l.slots[0].as_ref().unwrap().position, [30.0, 17.0]);
        assert_eq!(l.slots[8].as_ref().unwrap().position, [66.0, 53.0]);
        assert_eq!(l.slots[9].as_ref().unwrap().position, [124.0, 35.0]);
    }
}
