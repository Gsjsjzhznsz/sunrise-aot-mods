// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure-Rust domain logic shared by the IronChest Sunrise mod.
//!
//! Nothing in this crate knows about Sunrise, Minecraft or the game API, so the
//! whole ruleset runs under plain `cargo test` in milliseconds.

pub mod crystal;
pub mod inventory;
pub mod layout;
pub mod tiers;
pub mod upgrades;

pub use crystal::{ItemDisplay, TopItemsTracker, top_8_summary};
pub use inventory::{
    ChestInventory, PLAYER_SLOTS, Stack, comparator_signal, move_chest_to_player,
    move_player_to_chest,
};
pub use layout::{ChestLayout, Rect, SlotPos};
pub use tiers::{ALL_TIERS, ChestTier, TierSpec, tier_by_block_id, tier_by_id};
pub use upgrades::{ALL_UPGRADES, ChestUpgrade, UpgradeError, UpgradeTarget, upgrade_by_id};
