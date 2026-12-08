// SPDX-License-Identifier: GPL-3.0-or-later
//! Slot storage, insertion, shift-click semantics and comparator output.
//!
//! This is the same logic the block entity capability and the menu use, so the
//! unit tests here are the dupe/conservation tests for the game layer too.

use crate::tiers::ChestTier;

/// Player inventory slots (27 main + 9 hotbar).
pub const PLAYER_SLOTS: usize = 36;
/// Vanilla per-slot stack limit used by the domain model.
pub const MAX_STACK: u32 = 64;

/// A minimal, game-independent item stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub item: String,
    pub count: u32,
}

impl Stack {
    pub fn new(item: impl Into<String>, count: u32) -> Self {
        Self {
            item: item.into(),
            count,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

/// Storage for one chest tier.
#[derive(Clone, Debug)]
pub struct ChestInventory {
    tier: ChestTier,
    slots: Vec<Option<Stack>>,
}

impl ChestInventory {
    pub fn new(tier: ChestTier) -> Self {
        Self {
            tier,
            slots: vec![None; tier.slots()],
        }
    }

    pub fn tier(&self) -> ChestTier {
        self.tier
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn slots(&self) -> &[Option<Stack>] {
        &self.slots
    }

    pub fn slot(&self, index: usize) -> Option<&Stack> {
        self.slots.get(index).and_then(Option::as_ref)
    }

    /// Replace one slot. Refuses items the tier filters out and out-of-range slots.
    pub fn set_slot(&mut self, index: usize, stack: Option<Stack>) -> bool {
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        match stack {
            None => {
                *slot = None;
                true
            }
            Some(stack) if stack.count > 0 && self.tier.accepts_item(&stack.item) => {
                *slot = Some(stack);
                true
            }
            Some(_) => false,
        }
    }

    /// Whether `stack` may enter this chest at all.
    pub fn accepts(&self, stack: &Stack) -> bool {
        stack.count > 0 && self.tier.accepts_item(&stack.item)
    }

    /// Insert as much of `stack` as possible, merging first. Returns the remainder.
    pub fn insert(&mut self, mut stack: Stack) -> Option<Stack> {
        if !self.accepts(&stack) {
            return Some(stack);
        }
        for slot in &mut self.slots {
            if stack.count == 0 {
                break;
            }
            if let Some(held) = slot
                && held.item == stack.item
                && held.count < MAX_STACK
            {
                let moved = (MAX_STACK - held.count).min(stack.count);
                held.count += moved;
                stack.count -= moved;
            }
        }
        for slot in &mut self.slots {
            if stack.count == 0 {
                break;
            }
            if slot.is_none() {
                let moved = stack.count.min(MAX_STACK);
                *slot = Some(Stack::new(stack.item.clone(), moved));
                stack.count -= moved;
            }
        }
        (stack.count > 0).then_some(stack)
    }

    /// Remove up to `count` from one slot. Returns what was removed.
    pub fn extract(&mut self, index: usize, count: u32) -> Option<Stack> {
        let slot = self.slots.get_mut(index)?;
        let held = slot.as_mut()?;
        let moved = held.count.min(count);
        if moved == 0 {
            return None;
        }
        let out = Stack::new(held.item.clone(), moved);
        held.count -= moved;
        if held.count == 0 {
            *slot = None;
        }
        Some(out)
    }

    /// Total item count (every stack's count).
    pub fn total_items(&self) -> u32 {
        self.slots.iter().flatten().map(|stack| stack.count).sum()
    }

    /// Vanilla `Container.getRedstoneSignal` / comparator output: 0 when empty,
    /// otherwise 1 + floor(total * 14 / capacity), clamped to 15.
    pub fn comparator_signal(&self) -> u8 {
        comparator_signal(self.total_items(), self.capacity())
    }
}

/// Comparator output for a container with `total` items and `capacity` slots.
pub fn comparator_signal(total: u32, capacity: usize) -> u8 {
    if total == 0 || capacity == 0 {
        return 0;
    }
    let signal = 1 + (u64::from(total) * 14 / capacity as u64);
    signal.min(15) as u8
}

/// Move a whole chest slot into a player inventory, merging. Returns how many moved.
pub fn move_chest_to_player(
    chest: &mut ChestInventory,
    player: &mut [Option<Stack>],
    chest_slot: usize,
) -> u32 {
    let Some(stack) = chest.extract(chest_slot, MAX_STACK) else {
        return 0;
    };
    let before = stack.count;
    let remainder = insert_player(player, stack);
    let moved = before - remainder.as_ref().map_or(0, |r| r.count);
    if let Some(remainder) = remainder {
        // Put the remainder back in the same slot without losing anything.
        let slot = &mut chest.slots[chest_slot];
        *slot = Some(match slot.take() {
            Some(mut held) if held.item == remainder.item => {
                held.count += remainder.count;
                held
            }
            _ => remainder,
        });
    }
    moved
}

/// Move a whole player slot into the chest. Returns how many moved.
pub fn move_player_to_chest(
    chest: &mut ChestInventory,
    player: &mut [Option<Stack>],
    player_slot: usize,
) -> u32 {
    let Some(slot) = player.get_mut(player_slot) else {
        return 0;
    };
    let Some(stack) = slot.take() else {
        return 0;
    };
    let before = stack.count;
    let remainder = chest.insert(stack);
    let moved = before - remainder.as_ref().map_or(0, |r| r.count);
    *slot = remainder;
    moved
}

pub(crate) fn insert_player(player: &mut [Option<Stack>], mut stack: Stack) -> Option<Stack> {
    for slot in player.iter_mut() {
        if stack.count == 0 {
            break;
        }
        if let Some(held) = slot
            && held.item == stack.item
            && held.count < MAX_STACK
        {
            let moved = (MAX_STACK - held.count).min(stack.count);
            held.count += moved;
            stack.count -= moved;
        }
    }
    for slot in player.iter_mut() {
        if stack.count == 0 {
            break;
        }
        if slot.is_none() {
            let moved = stack.count.min(MAX_STACK);
            *slot = Some(Stack::new(stack.item.clone(), moved));
            stack.count -= moved;
        }
    }
    (stack.count > 0).then_some(stack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiers::ALL_TIERS;

    fn player() -> Vec<Option<Stack>> {
        vec![None; PLAYER_SLOTS]
    }

    #[test]
    fn capacities_match_the_tier_table() {
        for tier in ALL_TIERS {
            assert_eq!(ChestInventory::new(tier).capacity(), tier.slots());
        }
    }

    #[test]
    fn insert_merges_then_fills_and_reports_remainder() {
        let mut chest = ChestInventory::new(ChestTier::Iron);
        let remainder = chest.insert(Stack::new("minecraft:cobblestone", 100));
        assert!(remainder.is_none());
        assert_eq!(chest.slot(0).unwrap().count, 64);
        assert_eq!(chest.slot(1).unwrap().count, 36);
        assert_eq!(chest.total_items(), 100);
    }

    #[test]
    fn insert_respects_the_dirt_filter() {
        let mut chest = ChestInventory::new(ChestTier::Dirt);
        assert_eq!(
            chest.insert(Stack::new("minecraft:cobblestone", 1)),
            Some(Stack::new("minecraft:cobblestone", 1))
        );
        assert!(chest.insert(Stack::new("minecraft:dirt", 64)).is_none());
        assert_eq!(chest.total_items(), 64);
        assert_eq!(chest.slot(0).unwrap().count, 64);
        assert_eq!(
            chest.insert(Stack::new("minecraft:dirt", 1)),
            Some(Stack::new("minecraft:dirt", 1))
        );
    }

    #[test]
    fn extract_never_overdraws() {
        let mut chest = ChestInventory::new(ChestTier::Copper);
        let remainder = chest.insert(Stack::new("minecraft:apple", 5));
        assert!(remainder.is_none());
        assert_eq!(chest.extract(0, 2), Some(Stack::new("minecraft:apple", 2)));
        assert_eq!(chest.extract(0, 99), Some(Stack::new("minecraft:apple", 3)));
        assert_eq!(chest.extract(0, 1), None);
        assert_eq!(chest.total_items(), 0);
    }

    #[test]
    fn shift_click_conserves_items_both_ways() {
        for tier in ALL_TIERS {
            let mut chest = ChestInventory::new(tier);
            let mut inv = player();
            let total = 37u32;

            // Player -> chest.
            let item = if tier == ChestTier::Dirt {
                "minecraft:dirt"
            } else {
                "minecraft:oak_log"
            };
            inv[3] = Some(Stack::new(item, total));
            let moved = move_player_to_chest(&mut chest, &mut inv, 3);
            assert_eq!(moved, total, "{tier:?}");
            assert_eq!(chest.total_items(), total, "{tier:?}");
            assert_eq!(inv.iter().flatten().map(|s| s.count).sum::<u32>(), 0);

            // Chest -> player.
            let moved = move_chest_to_player(&mut chest, &mut inv, 0);
            assert_eq!(moved, total, "{tier:?}");
            assert_eq!(chest.total_items(), 0, "{tier:?}");
            assert_eq!(
                inv.iter().flatten().map(|s| s.count).sum::<u32>(),
                total,
                "{tier:?}"
            );
        }
    }

    #[test]
    fn shift_click_into_a_full_chest_never_deletes_items() {
        let mut chest = ChestInventory::new(ChestTier::Dirt);
        assert!(chest.insert(Stack::new("minecraft:dirt", 64)).is_none());
        let mut inv = player();
        inv[0] = Some(Stack::new("minecraft:dirt", 10));
        let moved = move_player_to_chest(&mut chest, &mut inv, 0);
        assert_eq!(moved, 0);
        assert_eq!(inv[0].as_ref().unwrap().count, 10);
        assert_eq!(chest.total_items(), 64);
    }

    #[test]
    fn shift_click_from_a_filtered_chest_keeps_the_remainder_in_the_chest() {
        // A player inventory with one free slot only.
        let mut inv = player();
        for slot in inv.iter_mut().skip(1) {
            *slot = Some(Stack::new("minecraft:stone", 64));
        }
        let mut chest = ChestInventory::new(ChestTier::Gold);
        assert!(chest.insert(Stack::new("minecraft:diamond", 40)).is_none());
        let moved = move_chest_to_player(&mut chest, &mut inv, 0);
        assert_eq!(moved, 40);
        assert_eq!(chest.total_items(), 0);
    }

    #[test]
    fn comparator_signal_is_vanilla() {
        assert_eq!(comparator_signal(0, 27), 0);
        assert_eq!(comparator_signal(1, 27), 1);
        assert_eq!(comparator_signal(14, 27), 8);
        assert_eq!(comparator_signal(27 * 64, 27), 15);
        assert_eq!(comparator_signal(64, 1), 15);
        let mut chest = ChestInventory::new(ChestTier::Diamond);
        assert_eq!(chest.comparator_signal(), 0);
        assert!(chest.insert(Stack::new("minecraft:stone", 64)).is_none());
        // 1 + floor(64 * 14 / 108) == 9
        assert_eq!(chest.comparator_signal(), 9);
        assert!(
            chest
                .insert(Stack::new("minecraft:stone", 107 * 64))
                .is_none()
        );
        assert_eq!(chest.comparator_signal(), 15);
    }
}
