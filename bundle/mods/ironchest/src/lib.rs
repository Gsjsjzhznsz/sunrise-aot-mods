// SPDX-License-Identifier: GPL-3.0-or-later
//! IronChest for Sunrise: eight data-driven tiers, one block entity, one menu.
//!
//! Upstream: https://github.com/GTNewHorizons/IronChest (GPL-3.0-or-later).

mod datagen;
mod keys;
mod menu;
mod nbt;
mod part;
mod render;
mod upgrade;

use ironchest_core::{ALL_TIERS, ALL_UPGRADES};
use mod_api::{
    Block, BlockEntityTypeKey, BlocksEvent, BuildCreativeModeTabContentsEvent, CreativeTabOutput,
    CreativeTabPlacement, CreativeTabVisibility, DataPackFilesEvent, Flow, Hooks, HostSide, Item,
    ItemsEvent, ModContainer, Registrar, RegistrationContext, ServerHost, UseItemOnBlockEvent,
    UsePhase,
};

use crate::keys::ChestKeys;
use crate::menu::ChestMenuPart;
use crate::part::IronChestPart;

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn blocks(&self, _: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        for tier in ALL_TIERS {
            let mut block = Block::new(tier.block_id(), "minecraft:ender_chest");
            block.properties.hardness = Some(3.0);
            block.properties.explosion_resistance = Some(tier.spec().explosion_resistance);
            block.properties.requires_tool = Some(false);
            block.properties.sounds = Some("minecraft:oak_planks".to_owned());
            let _ = event.register(block);
        }
    }

    fn items(&self, _: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        for upgrade in ALL_UPGRADES {
            let _ = event.register(Item::new(upgrade.item_id, "minecraft:paper"));
        }
    }

    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let blocks = std::array::from_fn(|i| r.block_key(ALL_TIERS[i].block_id()));
        let items = std::array::from_fn(|i| r.item_key(ALL_TIERS[i].item_id()));
        let upgrades = std::array::from_fn(|i| r.item_key(ALL_UPGRADES[i].item_id));
        let dirt_item = r.item_key("minecraft:dirt");

        let block_ids: Vec<&str> = ALL_TIERS.iter().map(|tier| tier.block_id()).collect();
        let kind = r.block_entity_type("chest").blocks(&block_ids).build();

        keys::set(ChestKeys {
            blocks,
            items,
            upgrades,
            dirt_item,
        });

        let _ = r.block_entity_part(&kind, IronChestPart);

        for tier in ALL_TIERS {
            let block = blocks[tier as usize];
            let slots = tier.slots();
            let all: Vec<usize> = (0..slots).collect();
            r.block_container(
                &block,
                ModContainer {
                    slots,
                    faces: std::array::from_fn(|_| all.clone()),
                    inputs: all.clone(),
                    outputs: all,
                    insert_rules: vec![],
                    menu: Some(menu::menu_id(tier)),
                },
            );
            let menu_id = menu::menu_id(tier);
            if let Err(error) = r.register_menu_screen(&menu_id, menu::screen_factory()) {
                log::error!("ironchest: cannot register screen for {menu_id}: {error}");
            }
            r.menu_part(&menu_id, ChestMenuPart);
        }
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(datagen::files());
    }

    fn mod_container_viewers(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ModContainerViewersEvent<'_>,
    ) {
        let Some(level) = host.level(event.dimension) else {
            return;
        };
        let Some(state) = level.block_state(host, event.pos) else {
            return;
        };
        if keys::tier_of_block(state.block()).is_none() {
            return;
        }
        let Some(handle) = host.block_entity(level, event.pos) else {
            return;
        };
        let stored = handle
            .data(host)
            .map_or(0, |data| nbt::int(&data, nbt::OPEN_COUNT));
        let viewers = event.viewers.min(i32::MAX as u32) as i32;
        if stored == viewers {
            return;
        }
        let mut data = mod_api::Compound::new();
        data.insert(nbt::OPEN_COUNT.into(), mod_api::Tag::Int(viewers));
        let _ = handle.merge_data_quiet(host, data);
        let _ = handle.sync(host);
    }

    fn build_creative_mode_tab_contents(
        &self,
        _host: HostSide,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != "minecraft:functional_blocks" {
            return;
        }
        let Some(keys) = keys::get() else {
            return;
        };
        for item in keys.items {
            let _ = event.output.insert(
                CreativeTabPlacement::Last,
                mod_api::ItemStack::of(item),
                CreativeTabVisibility::Both,
            );
        }
        for item in keys.upgrades {
            let _ = event.output.insert(
                CreativeTabPlacement::Last,
                mod_api::ItemStack::of(item),
                CreativeTabVisibility::Both,
            );
        }
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        if event.phase != UsePhase::ItemBeforeBlock {
            return Flow::Continue;
        }
        let Some(stack) = event.click.stack else {
            return Flow::Continue;
        };
        let is_upgrade = match &host {
            HostSide::Server(host) => stack
                .item()
                .id(*host)
                .and_then(ironchest_core::upgrade_by_id)
                .is_some(),
            HostSide::Client(host) => stack
                .item()
                .id(*host)
                .and_then(ironchest_core::upgrade_by_id)
                .is_some(),
        };
        if !is_upgrade {
            return Flow::Continue;
        }
        let sneaking = match &host {
            HostSide::Server(host) => {
                let host: &dyn mod_api::Host = &**host;
                sneaking(host, event.click)
            }
            HostSide::Client(host) => {
                let host: &dyn mod_api::Host = &**host;
                sneaking(host, event.click)
            }
        };
        if !sneaking {
            return Flow::Continue;
        }

        let outcome = match host {
            HostSide::Server(host) => match upgrade::apply(host, event.click) {
                Ok(()) => {
                    *event.cancellation_result = mod_api::InteractionResult::Success;
                    return Flow::Cancel;
                }
                Err(refusal) => {
                    upgrade::refuse(host, event.click, &refusal);
                    *event.cancellation_result = mod_api::InteractionResult::Fail;
                    return Flow::Cancel;
                }
            },
            HostSide::Client(host) => {
                if upgrade::client_matches(host, event.click) {
                    mod_api::InteractionResult::Success
                } else {
                    mod_api::InteractionResult::Fail
                }
            }
        };
        *event.cancellation_result = outcome;
        Flow::Cancel
    }
}

fn sneaking(host: &dyn mod_api::Host, click: &mod_api::BlockClick<'_>) -> bool {
    host.player(click.player)
        .and_then(|player| player.entity().is_shift_key_down(host))
        .unwrap_or(false)
}

// Keep the type names used by the generated hook signatures discoverable.
#[allow(dead_code)]
fn _assert_hook_types(
    _: BlockEntityTypeKey,
    _: &mut dyn CreativeTabOutput,
    _: &mut dyn ServerHost,
) {
}
