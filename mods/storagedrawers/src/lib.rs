//! Storage Drawers (Justin Aquadro, GTNH Team; LGPL-3.0) for Sunrise: a 1:1 port of the GTNH 1.7.10 fork.
//!
//! - `data`: a drawer's storage model, read from and written to its block entity (TileEntityDrawers' NBT);
//! - `drawers`: placing, right and left clicks, upgrades, keys, retrim, breaking, redstone;
//! - `compacting`: the compacting drawer's tiers from the crafting recipes;
//! - `caps`: the drawers' item handler (hoppers, pipes); `network`: the controller, its slave and the trim;
//! - `render`: the drawer fronts (items, counts, indicators, locks), framed drawers' materials;
//! - `screens`: the drawer screen (upgrade slots) and the framing table.

mod caps;
mod compacting;
mod config;
mod data;
mod drawers;
mod framing;
mod network;
mod render;
mod screens;
mod security;
mod util;

use crate::data::Kind;
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// What both sides keep between hooks.
#[derive(Default)]
pub(crate) struct Shared {
    /// A drawer being turned into another wood's (retrimBlock), by level and position: its contents.
    pub retrimming: HashMap<(LevelRef, Pos), Compound>,
    /// The last right click on each drawer (interactPutItemsIntoSlot's double click): game time, player.
    pub last_click: HashMap<(LevelRef, Pos), (i64, u128)>,
    /// The last right click on each controller.
    pub controller_click: HashMap<(LevelRef, Pos), (i64, u128)>,
    /// takeItemsFromSlot's countdown while a left click is held: (interval, countdown).
    pub holding: HashMap<(LevelRef, Pos), (f32, i32)>,
    /// Server: each framing table's inputs and the result made for them.
    pub framing: HashMap<(LevelRef, Pos), (Vec<Option<ItemStack>>, Option<ItemStack>)>,
    /// Server: the controller each slave was last reached by.
    pub slave_of: HashMap<(LevelRef, Pos), Pos>,
}

pub(crate) static STATE: Mutex<Option<Shared>> = Mutex::new(None);

pub(crate) fn with_state<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

pub(crate) const NET_CLICK: &str = "storagedrawers:block_click";

#[derive(Default)]
struct Mod;

/// The drawers' Part.
pub(crate) struct Drawers;
/// The controller's, slave's and trims' Part.
pub(crate) struct Networked;
/// The tape's and keys' Part.
pub(crate) struct Tools;
/// The drawer items' Part (tooltips).
pub(crate) struct DrawerItem;

/// BlockClickMessage, from the client: a left click on a drawer's front.
struct ClickPayload;
impl IPayloadHandler for ClickPayload {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let Ok(host) = cx.server_host() else { return Ok(()) };
        if let Some(m) = parse_click(&payload.0) {
            drawers::clicked(host, player, m.0, m.1, m.2, m.3, m.4);
        }
        Ok(())
    }
}

/// `x y z face hx hy hz invert holding`, as text.
fn parse_click(bytes: &[u8]) -> Option<(Pos, usize, [f64; 3], bool, bool)> {
    let s = std::str::from_utf8(bytes).ok()?;
    let v: Vec<&str> = s.split(' ').collect();
    if v.len() != 9 {
        return None;
    }
    let i = |n: usize| v[n].parse::<i32>().ok();
    let f = |n: usize| v[n].parse::<f64>().ok().filter(|x| x.is_finite());
    let face = v[3].parse::<usize>().ok().filter(|f| *f < 6)?;
    Some(([i(0)?, i(1)?, i(2)?], face, [f(4)?, f(5)?, f(6)?], v[7] == "1", v[8] == "1"))
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let ids = drawers::all_drawer_ids();
        let names: Vec<&str> = ids.iter().map(String::as_str).collect();
        let ty = r.block_entity_type("drawers").blocks(&names).build();
        r.block_entity_part(&ty, Drawers).expect("storagedrawers:drawers is a native block entity type");
        r.block_entity_capability_before_game(&ITEMS, &ty, |_, at, _, _, offer| {
            offer.offer(|| Box::new(caps::DrawerItems { level: at.level, pos: at.pos }))
        });
        network::register(r);
        framing::register(r);
        screens::register(r);
        for id in ids.iter() {
            let k = r.item_key(id);
            r.item_part(k, DrawerItem);
        }
        for id in ["storagedrawers:tape"] {
            let k = r.item_key(id);
            r.item_part(k, Tools);
        }
        // The other items' and blocks' tooltips.
        let mut more: Vec<String> = [
            "upgrade_iron", "upgrade_gold", "upgrade_obsidian", "upgrade_diamond", "upgrade_emerald", "upgrade_ruby",
            "upgrade_tanzanite", "upgrade_status_1", "upgrade_status_2", "upgrade_void", "upgrade_creative_store",
            "upgrade_creative_vend", "upgrade_redstone_combined", "upgrade_redstone_max", "upgrade_redstone_min",
            "upgrade_downgrade", "upgrade_lock", "shroud_key", "quantify_key", "personal_key", "controller", "framed_trim",
        ]
        .iter()
        .map(|s| format!("storagedrawers:{s}"))
        .collect();
        more.retain(|m| !ids.contains(m));
        for id in &more {
            let k = r.item_key(id);
            r.item_part(k, DrawerItem);
        }
        r.payload_handlers().registrar("1").play_to_server(PayloadId(NET_CLICK.into()), Arc::new(ClickPayload));
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        learn_items(&*host);
        config::init(&*host);
    }

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingInEvent) {
        learn_items(&*host);
        config::init(&*host);
    }

    /// The attack key on a drawer's front (MixinPlayerControllerMP): a slot holding items is taken from instead of
    /// dug; a creative player's click on the front never breaks the drawer.
    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        if event.key != InteractionKey::Attack || event.cancelled {
            return Flow::Continue;
        }
        if render::front_click(host, event.attempt == InteractionAttempt::Held) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The server's side of the same: a creative player's dig on the front is refused (ForgeEventHandler).
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        let block = state_name(&*host, event.state);
        if !drawers::is_drawer(&block) {
            return Flow::Continue;
        }
        let (facing, _) = drawers::orientation(&*host, event.state);
        if face_of_normal(event.face) != facing {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        if creative(&*host, player) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(block) = level.state_block(event.state).map(str::to_owned) else { return Flow::Continue };
        let Some(kind) = Kind::of(&block) else { return Flow::Continue };
        let Some(saved) = event.block_entity_data.cloned().or_else(|| event.block_entity.and_then(|e| level.block_entity_data(e))) else {
            return Flow::Continue;
        };
        let Some(extra) = drawers::sealed_item_data(&saved, kind) else { return Flow::Continue };
        let own = key_of(&block);
        for i in 0..event.drops.len() {
            let Some(mut d) = event.drops.get_mut(i) else { continue };
            let Some(mut stack) = d.stack().and_then(|s| s.project()) else { continue };
            if Some(stack.item()) == own {
                let mut c = custom_data(&stack).unwrap_or_default();
                for (k, v) in extra.iter() {
                    c.insert(k.clone(), v.clone());
                }
                set_custom_data(&mut stack, Some(c));
                let _ = d.set_stack(stack);
            }
        }
        Flow::Continue
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Drawers {
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => drawers::use_block(host, event.click),
            HostSide::Client(host) => render::client_use(&*host, event.click, event.state),
        }
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => drawers::use_block(host, event.click),
            HostSide::Client(host) => render::client_use(&*host, event.click, event.state),
        }
    }

    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let (yaw, pitch) = match event.context.source {
            PlacementSource::Player { yaw, pitch, .. } => (yaw, pitch),
            _ => (180.0, 0.0),
        };
        let (facing, rot) = drawers::placement(yaw, pitch);
        let s = level.state_with_property(event.state, "facing", FACE_NAMES[facing])?;
        Some(level.state_with_property(s, "rotation", &rot.to_string()))
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        drawers::placed(host, event.level, event.pos, event.stack);
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    /// isProvidingWeakPower / isProvidingStrongPower (strong only upward).
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let p = [event.pos.x, event.pos.y, event.pos.z];
        let Some(e) = level.block_entity(p) else { return };
        let Some(nbt) = level.block_entity_data(e) else { return };
        let Some(block) = level.state_block(event.state).map(str::to_owned) else { return };
        let Some(kind) = Kind::of(&block) else { return };
        let d = data::Drawer::load(kind, &nbt);
        if d.redstone_type().is_none() {
            event.signal = 0;
            return;
        }
        let s = d.redstone_level();
        event.signal = if event.direct { if event.face == Direction::Up { s } else { 0 } } else { s };
    }

    /// getExplosionResistance: an obsidian storage upgrade makes it 1000.
    /// The upgrade slots changed through the screen.
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        let Some(level) = here(&*host) else { return };
        screens::sync_upgrades(host, level, [event.pos.x, event.pos.y, event.pos.z]);
    }

    fn explosion_resistance(&self, level: &dyn LevelHost, event: &mut ExplosionResistanceEvent<'_>) -> Option<f32> {
        let p = [event.pos.x, event.pos.y, event.pos.z];
        let e = level.block_entity(p)?;
        let nbt = level.block_entity_data(e)?;
        let block = level.state_block(event.state)?.to_owned();
        let d = data::Drawer::load(Kind::of(&block)?, &nbt);
        d.hardness_bonus().then_some(1000.0)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Drawers {
    fn block_entity(&self, _level: LevelSide, event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let kind = Kind::of(event.block)?;
        let d = data::Drawer::new(kind, config::base_storage(kind));
        Some(d.save())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::submit(host, event);
    }

    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let Some(block) = level.state_block(event.state).map(str::to_owned) else { return };
        let Some(kind) = Kind::of(&block) else { return };
        if with_state(|s| s.retrimming.keys().any(|(_, p)| *p == [event.pos.x, event.pos.y, event.pos.z])) {
            return;
        }
        // The upgrade slots scatter from the saved copy (creative upgrades stay behind), not the container.
        event.effects.set_keep_contents(true);
        crate::network::invalidate();
        for s in drawers::removal_drops(event.entity.nbt(), kind) {
            let _ = event.effects.drop_slot(Some(s));
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for Drawers {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        screens::slot_rules(host, event);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Tools {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        render::item_tooltip(host, event);
    }

    /// ItemTape.onItemUse: seals an unsealed drawer its user may own, taking one use.
    fn use_on(&self, side: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let (at, before) = drawers::at(&*host, level, event.pos)?;
        if before.taped || !before.owner.is_none_or(|o| o == event.player) {
            return Some(InteractionResult::Pass);
        }
        let mut d = before.clone();
        d.taped = true;
        drawers::store(host, &at, &before, &d);
        if !creative(&*host, player) {
            // stack.damageItem(1): the eighth use breaks the roll.
            let place = held_place(&*host, player, event.hand);
            let dmg = event.stack.damage() + 1;
            if dmg >= 8 {
                let res = ItemResource::of(event.stack);
                let _ = host.transaction(|host, tx| Ok::<u32, ()>(place.extract(host, tx, &res, 1).unwrap_or(0)));
            } else {
                let _ = host.transaction(|host, tx| place.edit(host, tx, |ed| ed.set_damage(dmg)).map_err(|_| ()));
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl ItemPart for DrawerItem {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        render::tooltip(host, event);
    }
}
