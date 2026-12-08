// SPDX-License-Identifier: GPL-3.0-or-later
//! In-place, atomic, dupe-safe chest upgrades.

use ironchest_core::{ChestTier, UpgradeError, UpgradeTarget, upgrade_by_id};
use mod_api::{
    BlockClick, BlockState, BlockUpdateFlags, ClientHost, HostBlockStates, HostTransaction,
    ItemPlace, ItemResource, ItemStack, ServerHost, SoundSource, StateConstraint, Text,
};

use crate::{keys, nbt};

#[derive(Clone, Debug)]
pub enum Refusal {
    DoubleChest,
    Open,
    WrongItem,
    WrongSource,
    Shrink,
    Unavailable,
    MigrateFailed,
}

impl Refusal {
    fn message(&self) -> &'static str {
        match self {
            Self::DoubleChest => "This chest is part of a double chest; single chests only.",
            Self::Open => "Close the chest before upgrading it.",
            Self::WrongItem => "That item is not a chest upgrade.",
            Self::WrongSource => "That upgrade does not fit this chest.",
            Self::Shrink => "That upgrade would lose slots.",
            Self::Unavailable => "The chest could not be upgraded here.",
            Self::MigrateFailed => "The upgrade failed; the chest was left unchanged.",
        }
    }
}

/// What an upgrade item would do to the clicked block.
#[allow(dead_code)]
pub struct Plan {
    pub old_target: UpgradeTarget,
    pub target: ChestTier,
    pub old_block: mod_api::BlockKey,
    pub facing: String,
}

/// Validate the click without touching the world. Used by both sides.
pub fn plan(host: &dyn mod_api::Host, click: &BlockClick<'_>) -> Option<Plan> {
    let stack = click.stack?;
    let upgrade_id = stack.item().id(host)?;
    let upgrade = upgrade_by_id(upgrade_id)?;

    let level = host.level(click.dimension.key().id())?;
    let old_block = level.block(host, click.pos)?;
    let old_id = old_block.id(host)?;

    let old_target = if old_id == "minecraft:chest" {
        UpgradeTarget::VanillaWood
    } else {
        UpgradeTarget::IronChest(keys::tier_of_block_id(old_id)?)
    };

    if let Err(error) = upgrade.resolve(old_target) {
        return match error {
            UpgradeError::WouldShrink => None,
            _ => None,
        };
    }
    let facing = level
        .block_property(host, click.pos, "facing")
        .unwrap_or("north")
        .to_owned();
    Some(Plan {
        old_target,
        target: upgrade.target,
        old_block,
        facing,
    })
}

/// Server-side execution. Returns `Ok(())` when the chest was upgraded.
pub fn apply(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Result<(), Refusal> {
    let stack = click.stack.ok_or(Refusal::WrongItem)?;
    let upgrade_id = stack.item().id(host).ok_or(Refusal::WrongItem)?;
    let upgrade = upgrade_by_id(upgrade_id).ok_or(Refusal::WrongItem)?;

    let level = host
        .level(click.dimension.key().id())
        .ok_or(Refusal::Unavailable)?;
    let old_block = level.block(host, click.pos).ok_or(Refusal::Unavailable)?;
    let old_id = old_block.id(host).ok_or(Refusal::Unavailable)?;

    let old_target = if old_id == "minecraft:chest" {
        if matches!(
            level.block_property(host, click.pos, "type"),
            Some("left" | "right")
        ) {
            return Err(Refusal::DoubleChest);
        }
        UpgradeTarget::VanillaWood
    } else {
        UpgradeTarget::IronChest(keys::tier_of_block_id(old_id).ok_or(Refusal::WrongItem)?)
    };

    let target = upgrade.resolve(old_target).map_err(|error| match error {
        UpgradeError::WrongSource => Refusal::WrongSource,
        UpgradeError::AlreadyAtLeast => Refusal::WrongSource,
        UpgradeError::WouldShrink => Refusal::Shrink,
    })?;

    if let Some(handle) = host.block_entity(level, click.pos) {
        let open = handle
            .viewers(host)
            .is_some_and(|players| !players.is_empty())
            || handle
                .data(host)
                .is_some_and(|data| nbt::int(&data, nbt::OPEN_COUNT) > 0);
        if open {
            return Err(Refusal::Open);
        }
    }

    let facing = level
        .block_property(host, click.pos, "facing")
        .unwrap_or("north")
        .to_owned();
    let old_capacity = match old_target {
        UpgradeTarget::VanillaWood => 27,
        UpgradeTarget::IronChest(tier) => tier.slots(),
    };
    let old_name = host
        .block_entity(level, click.pos)
        .and_then(|handle| handle.name(host));

    // Snapshot every stack before the old block entity is removed.
    let mut captured: Vec<Option<ItemStack>> = Vec::with_capacity(old_capacity);
    for slot in 0..old_capacity {
        let place = ItemPlace::BlockEntity {
            level,
            pos: click.pos,
            side: None,
            slot,
        };
        captured.push(place.with_stack(host, |view| view.project()).flatten());
    }

    let Some(keys) = keys::get() else {
        return Err(Refusal::Unavailable);
    };
    let new_block = keys.blocks[target as usize];
    let new_state = BlockState::of(
        &host.block_states(),
        new_block,
        &[StateConstraint::new("facing", facing.clone())],
    )
    .map_err(|_| Refusal::Unavailable)?;

    // The old contents are in `captured`; suppress the vanilla container spill.
    let flags = BlockUpdateFlags::NEIGHBORS
        | BlockUpdateFlags::CLIENTS
        | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS;
    if !level
        .set_block(host, click.pos, new_state, flags)
        .map_err(|_| Refusal::Unavailable)?
    {
        return Err(Refusal::Unavailable);
    }

    if insert_all(host, level, click.pos, &captured).is_err() {
        // Best-effort rollback: put the old block back and restore its contents.
        if let Ok(old_state) = BlockState::of(
            &host.block_states(),
            old_block,
            &[StateConstraint::new("facing", facing)],
        ) {
            let _ = level.set_block(host, click.pos, old_state, flags);
            let _ = insert_all(host, level, click.pos, &captured);
        }
        return Err(Refusal::MigrateFailed);
    }

    if let Some(handle) = host.block_entity(level, click.pos) {
        let _ = handle.set_name(host, old_name.as_deref());
        let _ = handle.set_changed(host);
        let _ = handle.sync(host);
    }

    if !host
        .player(click.player)
        .and_then(|player| player.is_creative(host))
        .unwrap_or(false)
    {
        consume_one(host, click);
    }

    let at = [
        f64::from(click.pos[0]) + 0.5,
        f64::from(click.pos[1]) + 0.5,
        f64::from(click.pos[2]) + 0.5,
    ];
    let player = host.player(click.player);
    let _ = level.play_sound(
        host,
        "minecraft:block.anvil.use",
        at,
        SoundSource::Blocks,
        0.8,
        1.15,
        player,
    );
    Ok(())
}

fn insert_all(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    captured: &[Option<ItemStack>],
) -> Result<(), ()> {
    host.transaction(|host, tx| -> Result<(), ()> {
        for (slot, stack) in captured.iter().enumerate() {
            let Some(stack) = stack else {
                continue;
            };
            let place = ItemPlace::Strict(Box::new(ItemPlace::BlockEntity {
                level,
                pos,
                side: None,
                slot,
            }));
            let resource = ItemResource::of(stack);
            let count = stack.count();
            let moved = place.insert(host, tx, &resource, count).map_err(|_| ())?;
            if moved != count {
                return Err(());
            }
        }
        Ok(())
    })
    .map_err(|_| ())
}

fn consume_one(host: &mut dyn ServerHost, click: &BlockClick<'_>) {
    let Some(player) = host.player(click.player) else {
        return;
    };
    let slot = if click.hand == mod_api::Hand::Main {
        player.selected_slot(host).unwrap_or(0) as u32
    } else {
        40
    };
    let current = player
        .with_inventory(host, |view| {
            view.get(slot).and_then(|stack| stack.project())
        })
        .flatten();
    if let Some(stack) = current {
        let _ = player.set_inventory_slot(host, slot, stack.shrink(1));
    }
}

/// Tell the clicking player why the upgrade was refused.
pub fn refuse(host: &mut dyn ServerHost, click: &BlockClick<'_>, refusal: &Refusal) {
    if let Some(player) = host.player(click.player) {
        let _ = player.action_bar(host, Text::literal(refusal.message()));
    }
}

/// A client-side pre-check so the click is not predicted as a chest opening.
pub fn client_matches(host: &dyn ClientHost, click: &BlockClick<'_>) -> bool {
    plan(host, click).is_some()
}
