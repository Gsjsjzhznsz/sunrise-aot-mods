//! `ItemChestChanger.onItemUseFirst` and `TileEntityIronChest.applyUpgradeItem`: an upgrade used on its source chest
//! (a vanilla chest for the wood upgrades) turns it into the target tier in place, keeping its contents and facing.
//! Nobody may have it open; what the new chest has no room for drops above it (`dropContent(newSize, ...)`). The
//! upgrade is used up.

use crate::chest::{Pos, item_id};
use crate::tiers::{TIERS, WOOD, is_wooden_chest, tier_of, upgrade_of};
use mod_api::*;

/// What an upgrade does at `pos`: (source slots, target tier, source tier name), or None when it doesn't apply.
fn plan(host: &dyn Host, item: &str, level: LevelRef, pos: Pos) -> Option<(usize, usize, &'static str)> {
    let (from, to) = upgrade_of(item)?;
    let block = level.block(host, pos)?.id(host)?.to_owned();
    let (slots, from_name) = if from == WOOD {
        if !is_wooden_chest(&block) {
            return None;
        }
        (27, "WOOD")
    } else {
        if tier_of(&block) != Some(from) {
            return None;
        }
        (TIERS[from].size, TIERS[from].name)
    };
    if crate::config::upgrade_blocked(from_name, TIERS[to].name) {
        return None;
    }
    Some((slots, to, from_name))
}

pub(crate) fn use_first(side: HostSide<'_>, event: &OnItemUseFirstEvent<'_>) -> Option<InteractionResult> {
    let host = match side {
        HostSide::Server(h) => h,
        HostSide::Client(c) => {
            // The same read-only check: the hand swings and nothing else happens on the client.
            let level = c.level(c.dimension())?;
            let item = item_id(c, event.stack)?;
            return plan(c, &item, level, event.click.pos).map(|_| InteractionResult::Success);
        }
    };
    crate::config::load(&*host);
    let level = host.level(host.dimension())?;
    let pos = event.click.pos;
    let item = item_id(&*host, event.stack)?;
    let (slots, to, from) = plan(&*host, &item, level, pos)?;
    let entity = host.block_entity(level, pos)?;
    if entity.lock(&*host).is_some_and(|lock| !lock.is_empty()) {
        return Some(InteractionResult::Fail);
    }
    // `numUsingPlayers > 0` (a vanilla chest's `numPlayersUsing`): no upgrade while it is open.
    if entity.viewers(&*host).is_some_and(|v| !v.is_empty()) {
        return Some(InteractionResult::Fail);
    }
    let wooden = from == "WOOD";
    if wooden && matches!(level.block_property(&*host, pos, "type"), Some("left" | "right")) {
        // Vanilla opens the two halves together. Replacing one must not let the
        // player take its contents out of a locked pair.
        let Some(items) = level.capability(host, &ITEMS, pos, None) else {
            return Some(InteractionResult::Fail);
        };
        let halves = [0, 27].map(|i| items.backing(host, i));
        let other = halves.into_iter().flatten().find(|slot| slot.level == level && slot.pos != pos);
        if other.and_then(|slot| host.block_entity(level, slot.pos)).is_none_or(|half| {
            half.lock(&*host).is_some_and(|lock| !lock.is_empty())
                || half.viewers(&*host).is_some_and(|viewers| !viewers.is_empty())
        }) {
            return Some(InteractionResult::Fail);
        }
    }
    let facing = level.block_property(&*host, pos, "facing").unwrap_or("north").to_owned();
    let target = &TIERS[to];
    let state = host.block_state_id(&format!("{}[facing={facing}]", target.block))?;
    let original = entity.data(&*host);
    let contents: Vec<Option<ItemStack>> = if wooden {
        // A vanilla chest: its contents from its saved `Items`, then taken out of it the same way.
        let data = entity.data(&*host)?;
        let mut out = vec![None; slots];
        if let Some(Tag::List(items)) = data.get(&JavaString::from("Items")) {
            for t in items {
                let Tag::Compound(c) = t else { continue };
                let slot = match c.get(&JavaString::from("Slot")) {
                    Some(Tag::Byte(b)) => *b as u8 as usize,
                    _ => continue,
                };
                if slot < slots {
                    out[slot] = ItemStack::from_nbt(&*host, c);
                }
            }
        }
        let mut emptied = data.clone();
        emptied.remove(&JavaString::from("Items"));
        if entity.replace_data(host, emptied).is_err() {
            return Some(InteractionResult::Fail);
        }
        out
    } else {
        let contents: Vec<Option<ItemStack>> = (0..slots as u32).map(|i| entity.item_slot(&*host, i).ok().flatten()).collect();
        // The old chest gives up its contents first, so it drops nothing as it goes.
        let cleared = host.transaction(|host, tx| {
            for (i, s) in contents.iter().enumerate() {
                if s.is_some() {
                    entity.set_item_slot(host, tx, i as u32, None).map_err(|_| ())?;
                }
            }
            Ok::<(), ()>(())
        });
        if cleared.is_err() {
            return Some(InteractionResult::Fail);
        }
        contents
    };
    if !matches!(level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS), Ok(true)) {
        // Put everything back where it was.
        if wooden {
            if let Some(d) = original {
                let _ = entity.replace_data(host, d);
            }
            return Some(InteractionResult::Fail);
        }
        let _ = host.transaction(|host, tx| {
            for (i, s) in contents.iter().enumerate() {
                entity.set_item_slot(host, tx, i as u32, s.clone()).map_err(|_| ())?;
            }
            Ok::<(), ()>(())
        });
        return Some(InteractionResult::Fail);
    }
    let Some(new_entity) = host.block_entity(level, pos) else { return Some(InteractionResult::Fail) };
    let keep = target.size.min(slots);
    let _ = host.transaction(|host, tx| {
        for (i, s) in contents.iter().enumerate().take(keep) {
            if s.is_some() {
                new_entity.set_item_slot(host, tx, i as u32, s.clone()).map_err(|_| ())?;
            }
        }
        Ok::<(), ()>(())
    });
    // dropContent(newSize, ...): the rest one block up.
    for s in contents.into_iter().skip(keep).flatten() {
        let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.5, f64::from(pos[2]) + 0.5, s, 10);
    }
    let _ = new_entity.set_changed(host);
    // stack.stackSize = 0
    if let Some(player) = host.player(event.click.player) {
        let _ = LivingRef::new(player.entity()).set_hand_item(host, event.click.hand, None);
    }
    Some(InteractionResult::SuccessServer)
}
