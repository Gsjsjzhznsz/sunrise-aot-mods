//! Iron Chests (cpw; GTNewHorizons' 1.7.10 fork, GPL-3.0) for Sunrise's mod API.
//!
//! Eleven chest tiers (`IronChestType`), each a block with the game's own slots and its own sized screen; seventeen
//! upgrade items (`ChestChangerType`) that turn a chest into the next tier in place; the chest renderer with the
//! opening lid and the crystal chest's turning contents. Hoppers and comparators work as on any container.
//!
//! - `tiers.rs`: the tier and upgrade tables;
//! - `chest.rs`: the block on the server (using, the lid's open count, the crystal chest's shown stacks, the
//!   DirtChest 9000's guide book);
//! - `upgrade.rs`: the upgrade items;
//! - `render.rs`: the chest renderer and the chest items' model;
//! - `screen.rs`: the screens;
//! - `config.rs`: the Java mod's options.

mod chest;
mod config;
mod render;
mod screen;
mod tiers;
mod upgrade;

use mod_api::*;
use std::sync::{Arc, OnceLock};

/// `minecraft:dirt` and the DirtChest's block, for the slot checks that have no host.
static DIRT_KEYS: OnceLock<(ItemKey, BlockKey)> = OnceLock::new();
use tiers::{DIRT, TIERS, UPGRADES, tier_of};

#[derive(Default)]
struct Mod;

/// The chests' Part: the block, its block entity and its item.
pub(crate) struct Chest;

/// The upgrade items' Part.
pub(crate) struct Upgrade;

/// The chest menus' Part: the DirtChest's slot takes only dirt (`ValidatingSlot`).
pub(crate) struct ChestMenu;

fn container(tier: usize) -> ModContainer {
    let t = &TIERS[tier];
    let all: Vec<usize> = (0..t.size).collect();
    ModContainer {
        slots: t.size,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        insert_rules: Vec::new(),
        menu: Some(t.block.to_owned()),
        ..Default::default()
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let names: Vec<&str> = TIERS.iter().map(|t| t.block).collect();
        let kind = r.block_entity_type("chest").blocks(&names).build();
        r.block_entity_part(&kind, Chest).expect("ironchest:chest is a native block entity type");
        for (i, t) in TIERS.iter().enumerate() {
            let block = r.block_key(t.block);
            r.block_container(&block, container(i));
            r.menu_part(t.block, ChestMenu);
            let _ = r.register_menu_screen(t.block, Arc::new(screen::create));
        }
        let _ = DIRT_KEYS.set((r.item_key("minecraft:dirt"), r.block_key(TIERS[DIRT].block)));
        for (id, _, _) in UPGRADES {
            let item = r.item_key(id);
            r.item_part(item, Upgrade);
        }
    }

    fn mod_container_viewers(&self, host: &mut dyn ServerHost, event: &mut ModContainerViewersEvent<'_>) {
        chest::viewers_changed(host, event);
    }

    /// `ItemIronChest.addInformation`: the tier's `.tooltip` line.
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let Some(id) = event.stack.item().id(host) else { return };
        let Some(tier) = tier_of(id) else { return };
        let key = format!("block.{}.tooltip", TIERS[tier].block.replacen(':', ".", 1));
        if let Some(line) = host.translate(&key) {
            // 1.7 draws the lines under the name grey (`§7`).
            let _ = event.lines.push(Text::literal(line), 0xFF_AAAAAA);
        }
    }

    fn register_special_model_renderer(&self, _context: &RegistrationContext, event: &mut RegisterSpecialModelRendererEvent<'_>) {
        render::register_item_model(event);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Chest {
    /// `onBlockActivated`: the client says it's handled (nothing is placed); the server decides.
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => chest::use_chest(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // An upgrade in hand upgrades (its own `use_on`), anything else opens the chest.
        let upgrade = event.click.stack.is_some_and(|s| {
            let host: &dyn Host = match &side {
                HostSide::Server(h) => &**h,
                HostSide::Client(c) => &**c,
            };
            chest::item_id(host, s).as_deref().and_then(tiers::upgrade_of).is_some()
        });
        if upgrade {
            return None;
        }
        match side {
            HostSide::Server(host) => chest::use_chest(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    /// `onBlockPlacedBy`: the chest's front faces the placer.
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let level: &dyn LevelHost = match level {
            LevelSide::Server(h) | LevelSide::Client(h) => h,
        };
        // floor(yaw * 4 / 360 + 0.5) & 3: 0 faces north (2), 1 east (5), 2 south (3), 3 west (4).
        let facing = match event.context.source {
            PlacementSource::Player { yaw, .. } => ["north", "east", "south", "west"][((yaw * 4.0 / 360.0 + 0.5).floor() as i32 & 3) as usize],
            _ => "north",
        };
        let metadata = level.block_states();
        Some(event.state.with(&metadata, "facing", facing).ok())
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        chest::placed(host, event);
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `getComparatorInputOverride`: `Container.calcRedstoneFromInventory`.
    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        if let Some(signal) = level.container_signal([event.pos.x, event.pos.y, event.pos.z]) {
            event.output = i32::from(signal);
        }
    }


    /// The crystal chest's shown stacks follow its contents.
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        chest::contents_changed(host, event);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Chest {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    /// What clients draw: whether it's open, and the crystal chest's stacks.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let nbt = event.entity.nbt();
        let mut out = Compound::new();
        for key in ["open", "top"] {
            if let Some(v) = nbt.get(&JavaString::from(key)) {
                out.insert(JavaString::from(key), v.clone());
            }
        }
        Some(out)
    }

    /// `removeAdornments`: the DirtChest's book stays behind.
    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        if level.state_block(event.state) == Some(TIERS[DIRT].block) {
            chest::before_removal(event);
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::submit(host, event);
    }

    /// `ValidatingSlot` for hoppers and shift-clicks: the DirtChest takes only dirt.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let (dirt, chest) = DIRT_KEYS.get()?;
        (event.state.block() == *chest).then(|| event.stack.item() == *dirt)
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Upgrade {
    /// `ItemChestChanger.onItemUseFirst`: before the chest's own use, so a chest isn't opened instead.
    fn on_item_use_first(&self, side: HostSide<'_>, event: &mut OnItemUseFirstEvent<'_>) -> Option<InteractionResult> {
        upgrade::use_first(side, event)
    }
}

#[mod_api::sunrise_part]
impl MenuPart for ChestMenu {
    /// `ValidatingSlot.isItemValid`: the DirtChest's slot takes only dirt.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu == TIERS[DIRT].block
            && event.container == MenuContainer::Main
            && chest::item_id(host, event.stack).as_deref() != Some("minecraft:dirt")
        {
            event.may_place = false;
        }
    }
}
