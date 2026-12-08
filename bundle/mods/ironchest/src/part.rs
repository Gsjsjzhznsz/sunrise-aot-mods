// SPDX-License-Identifier: GPL-3.0-or-later
//! The single parameterized block entity Part used by every tier.

use ironchest_core::{ChestTier, ItemDisplay, top_8_summary};
use mod_api::{
    BlockEntityClientTickEvent, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart, CanPlaceItemEvent, Compound, Tag,
};

use crate::{keys, nbt, render};

/// One Part attached to `ironchest:chest`; the tier comes from the block state.
#[derive(Default)]
pub struct IronChestPart;

#[mod_api::sunrise_part]
impl BlockPart for IronChestPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for IronChestPart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut BlockEntitySubmitEvent<'_>,
    ) {
        render::submit(
            host,
            event.pos,
            event.block,
            event.state,
            event.entity,
            event.draw,
        );
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((_pos, state, level, handle, raw_slots)) = event.subject.with_view(|view| {
            let slots = view.item_slots();
            let mut stacks = Vec::new();
            for slot in 0..slots.min(256) {
                if let Some(stack) = view.item_slot(slot as u32)
                    && let Some(item) = stack.item()
                {
                    stacks.push((slot, item, stack.count()));
                    if stacks.len() == 8 {
                        break;
                    }
                }
            }
            (
                view.position(),
                view.state(),
                view.level(),
                view.handle(),
                stacks,
            )
        }) else {
            return;
        };

        let Some(tier) = keys::tier_of_block(state.block()) else {
            return;
        };
        if !tier.spec().render_top_items {
            return;
        }

        let host = event.subject.host();
        let displays: Vec<ItemDisplay> = raw_slots
            .into_iter()
            .filter_map(|(slot, item, count)| {
                item.id(host).map(|id| ItemDisplay {
                    slot,
                    item: id.to_owned(),
                    count,
                })
            })
            .collect();
        let summary = top_8_summary_from(&displays);
        let now = level.game_time(event.subject.host()).unwrap_or(0);
        let stored = event
            .subject
            .with_view(|view| {
                (
                    view.nbt()
                        .get(&mod_api::JavaString::from(nbt::TOP_ITEMS))
                        .cloned(),
                    nbt::long(view.nbt(), nbt::LAST_TOP_SYNC),
                )
            })
            .unwrap_or((None, 0));

        let tag = nbt::top_items_list(&summary);
        if stored.0.as_ref() == Some(&tag) || now.saturating_sub(stored.1) < 5 {
            return;
        }
        let wrote = event
            .subject
            .with_view(|mut view| {
                view.set_nbt(nbt::TOP_ITEMS.into(), Some(tag));
                view.set_nbt(nbt::LAST_TOP_SYNC.into(), Some(Tag::Long(now)));
                true
            })
            .unwrap_or(false);
        if wrote {
            let host = event.subject.host();
            let _ = handle.set_changed(host);
            let _ = handle.sync(host);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn block_entity_client_tick(&self, event: &mut BlockEntityClientTickEvent<'_>) {
        let Some((pos, open)) = event
            .subject
            .with_view(|view| (view.position(), nbt::int(view.nbt(), nbt::OPEN_COUNT)))
        else {
            return;
        };
        render::update_lid(pos, if open > 0 { 1.0 } else { 0.0 });
    }

    fn on_chunk_unloaded(
        &self,
        _host: mod_api::HostSide<'_>,
        event: &mut mod_api::OnChunkUnloadedEvent<'_>,
    ) {
        render::forget_lid(event.pos);
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let keys = keys::get()?;
        if event.state.block() == keys.blocks[ChestTier::Dirt as usize] {
            return Some(event.stack.item() == keys.dirt_item);
        }
        None
    }
}

/// Rebuild the core's summary from owned displays (already in slot order).
fn top_8_summary_from(displays: &[ItemDisplay]) -> Vec<ItemDisplay> {
    // Reuse the core rule by converting to the inventory shape it samples.
    let mut slots: Vec<Option<ironchest_core::Stack>> = Vec::new();
    let mut max_slot = 0;
    for display in displays {
        max_slot = max_slot.max(display.slot);
    }
    slots.resize(max_slot + 1, None);
    for display in displays {
        slots[display.slot] = Some(ironchest_core::Stack::new(
            display.item.clone(),
            display.count,
        ));
    }
    top_8_summary(&slots)
}
