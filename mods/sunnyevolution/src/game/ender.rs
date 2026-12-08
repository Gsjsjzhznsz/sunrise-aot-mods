//! Ender collection (07 "Junk filter / ender collection"): drops of blocks broken with the tool go into the
//! player's ender chest, 32 E per item; what doesn't fit or can't be paid drops normally. The radiant module has a
//! 9-slot filter (only matching items are sent) with its own on/off setting (default off = send everything).
//!
//! The drop hook has no server host, so the drops it takes are queued here and stored on the next server tick.

use super::util::*;
use crate::logic::modules::Kind;
use mod_api::*;
use std::sync::Mutex;

/// (player, where the block was, stacks taken from the drops).
static QUEUE: Mutex<Vec<(u128, [f64; 3], Vec<ItemStack>)>> = Mutex::new(Vec::new());

/// The drop hook: take what the tool's ender collection module would send.
pub(crate) fn take_drops(tool: Option<&ItemStack>, breaker: Option<u128>, at: [f64; 3], drops: &mut Vec<ItemDrop>) {
    let (Some(tool), Some(player)) = (tool, breaker) else { return };
    let Some(g) = super::items::grid_cached(tool) else { return };
    let Some(mo) = g.of(Kind::EnderCollection).next() else { return };
    let filter_on = mo.state.settings.iter().any(|(k, v)| k == "filter" && *v != 0.0);
    let filters = mo.state.filters.clone();
    let mut taken = Vec::new();
    drops.retain(|d| {
        let id = cached_item_id(d.stack.item()).unwrap_or("");
        let send = !filter_on || filters.iter().any(|f| f == id);
        if send {
            taken.push(d.stack.clone());
        }
        !send
    });
    if !taken.is_empty() {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push((player, at, taken));
    }
}

/// Server tick: put the queued stacks into ender chests, paying 32 E per item from the main-hand tool.
pub(crate) fn tick(host: &mut dyn ServerHost) {
    let list = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    for (uuid, at, stacks) in list {
        let Some(player) = host.player(uuid) else { continue };
        let creative = player.is_creative(&*host).unwrap_or(false);
        let per = super::config().ender_collect_energy_per_item;
        let slot = player.selected_slot(&*host).unwrap_or(0) as i32;
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let mut spent = 0i64;
        let mut energy = place.owned(host).map_or(0, |s| super::items::energy(&s));
        let mut leftover: Vec<ItemStack> = Vec::new();
        for stack in stacks {
            // How many can be paid for.
            let afford = if creative { stack.count() as i64 } else { (energy / per.max(1)).min(stack.count() as i64) };
            let mut send = afford as u32;
            let rest = stack.count() - send;
            if send > 0 {
                send = insert_ender(host, player, &stack, send);
            }
            if !creative {
                energy -= send as i64 * per;
                spent += send as i64 * per;
            }
            let back = rest + (afford as u32 - send);
            if back > 0
                && let Some(s) = with_count(&stack, back)
            {
                leftover.push(s);
            }
        }
        if spent > 0
            && let Some(s) = place.owned(host)
            && let Some(g) = super::items::grid(&*host, &s)
        {
            let e = super::items::energy(&s);
            super::items::edit_at(host, &place, |st| super::items::write_grid(st, &g, (e - spent).max(0)));
        }
        if let Some(level) = player.level(&*host) {
            for s in leftover {
                let _ = level.spawn_item(host, at[0], at[1], at[2], s, 10);
            }
        }
    }
}

/// Merge up to `count` of `stack` into the player's ender chest (existing stacks first, then empty slots).
/// Returns how many went in.
fn insert_ender(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack, count: u32) -> u32 {
    let max = host.max_stack_size(stack.item()).unwrap_or(64).clamp(1, 64);
    let slots: Vec<Option<ItemStack>> = player
        .with_ender_chest(&*host, |view| (0..27u32).map(|i| view.get(i).and_then(|s| s.project())).collect())
        .unwrap_or_default();
    if slots.is_empty() {
        return 0;
    }
    let mut left = count;
    let mut writes: Vec<(u32, ItemStack)> = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        if left == 0 {
            break;
        }
        if let Some(have) = s
            && have.is_stackable_with(stack)
            && have.count() < max
        {
            let n = (max - have.count()).min(left);
            if let Some(next) = with_count(have, have.count() + n) {
                writes.push((i as u32, next));
                left -= n;
            }
        }
    }
    for (i, s) in slots.iter().enumerate() {
        if left == 0 {
            break;
        }
        if s.is_none() {
            let n = max.min(left);
            if let Some(next) = with_count(stack, n) {
                writes.push((i as u32, next));
                left -= n;
            }
        }
    }
    let mut stored = 0;
    for (i, s) in writes {
        let n = s.count() - slots[i as usize].as_ref().map_or(0, |h| h.count());
        if player.set_ender_chest_slot(host, i, Some(s)).is_ok() {
            stored += n;
        }
    }
    stored
}
