//! The ME Ingredient Buffer (upstream `TileIngredientBuffer`): 36 generic slots, no grid node.

mod handler;
mod menu;
mod screen;
mod slots;

use crate::addons::extendedae::INGREDIENT_BUFFER;
use crate::addons::extendedae::machine_kit::eject::remainder;
use crate::addons::extendedae::machine_kit::interact::{handled, open_menu, sneaking};
use mod_api::*;
use std::sync::Arc;

const INGREDIENT_BUFFER_MENU: &str = "extendedae:ingredient_buffer";

struct Buffer;

fn open(side: HostSide<'_>, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
    if sneaking(&*host, click.player) {
        return Some(InteractionResult::Pass);
    }
    Some(handled(open_menu(host, click)))
}

#[mod_api::sunrise_part]
impl BlockPart for Buffer {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        open(side, event.click)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        open(side, event.click)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Buffer {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(slots::compound(&slots::read(event.entity.nbt())))
    }

    /// `addAdditionalDrops`: the items drop, the fluids are lost.
    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        for stored in slots::read(event.entity.nbt()).iter().flatten() {
            if let Some(stack) = handler::item_stack(&stored.what, stored.amount) {
                let _ = event.effects.drop_slot(Some(stack));
            }
        }
    }

    fn menu_quick_move(&self, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        if event.slot < event.container_slots {
            return Flow::Continue;
        }
        let Some(stack) = event.stack.clone() else { return Flow::Continue };
        let Some((mut all, handle)) = event.subject.with_view(|v| (slots::read(v.nbt()), v.handle())) else { return Flow::Continue };
        let host = event.subject.host();
        let Some(what) = handler::item_what(&*host, &stack) else { return Flow::Continue };
        let limit = handler::capacity(&*host, &what);
        let moved = slots::insert_anywhere(&mut all, &what, stack.count(), limit);
        if moved == 0 {
            return Flow::Continue;
        }
        *event.stack = remainder(&stack, moved);
        event.subject.with_view(|mut v| v.set_nbt(JavaString::from(slots::KEY), Some(slots::write(&all))));
        let host = event.subject.host();
        let _ = handle.set_changed(host);
        let _ = handle.sync(host);
        Flow::Cancel
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let ty = r.block_entity_type(INGREDIENT_BUFFER).blocks(&[INGREDIENT_BUFFER]).build();
    if let Err(e) = r.block_entity_part(&ty, Buffer) {
        panic!("extendedae: ingredient buffer block entity: {e}");
    }
    let key = r.block_key(INGREDIENT_BUFFER);
    r.block_container(&key, ModContainer { slots: 0, menu: Some(INGREDIENT_BUFFER_MENU.to_owned()), ..Default::default() });
    r.block_entity_capability_before_game(&ITEMS, &ty, handler::provider::<ItemResource>());
    r.block_entity_capability_before_game(&FLUIDS, &ty, handler::provider::<FluidResource>());
    r.menu_part(INGREDIENT_BUFFER_MENU, menu::Clicks);
    if let Err(e) = r.register_menu_screen(INGREDIENT_BUFFER_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {INGREDIENT_BUFFER_MENU}: {e}");
    }
}
