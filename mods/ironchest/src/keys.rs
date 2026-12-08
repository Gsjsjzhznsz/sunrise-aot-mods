// SPDX-License-Identifier: GPL-3.0-or-later
//! Registration identities retained for hooks that run later.
//!
//! `register` runs once per process; every other hook resolves keys through
//! these statics instead of parsing ids again.

use std::sync::OnceLock;

use ironchest_core::{ALL_TIERS, ChestTier};
use mod_api::{BlockKey, ItemKey};

pub struct ChestKeys {
    pub blocks: [BlockKey; 8],
    pub items: [ItemKey; 8],
    pub upgrades: [ItemKey; 9],
    pub dirt_item: ItemKey,
}

static KEYS: OnceLock<ChestKeys> = OnceLock::new();

pub fn set(keys: ChestKeys) {
    let _ = KEYS.set(keys);
}

pub fn get() -> Option<&'static ChestKeys> {
    KEYS.get()
}

/// The tier of a block key, if it is one of our chest blocks.
pub fn tier_of_block(block: BlockKey) -> Option<ChestTier> {
    let keys = get()?;
    ALL_TIERS
        .into_iter()
        .find(|tier| keys.blocks[*tier as usize] == block)
}

/// The tier of a canonical block id (`ironchest:iron_chest`).
pub fn tier_of_block_id(id: &str) -> Option<ChestTier> {
    ironchest_core::tier_by_block_id(id)
}
