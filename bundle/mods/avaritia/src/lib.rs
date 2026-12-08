//! Avaritia (SpitefulFox; GT: New Horizons' 1.7.10 fork, 1.100, MIT) for Sunrise's mod API.
//!
//! - `crafting.rs`: `ExtremeCraftingManager` and its recipe classes, the 9x9 matching (pure; `cargo test`);
//! - `compressed.rs`: `BlockDoubleCraft` / `BlockTripleCraft`, the compressed crafting tables' 3x3 menu;
//! - `dire.rs`: `BlockDireCrafting` / `TileEntityDireCrafting` / `ContainerExtremeCrafting`, the Dire Crafting Table;
//! - `screen.rs`: `GUIExtremeCrafting`;
//! - `machines.rs`: the machine blocks' facing and their menus opening;
//! - `collector.rs`: `TileEntityNeutron`, the Neutron Collector;
//! - `compressor.rs`: `TileEntityCompressor` and `CompressorManager`, the Neutronium Compressor;
//! - `cluster.rs`: `ItemMatterCluster`'s contents and the merge on pickup; `opener.rs`: the cluster opener;
//! - `machine_screens.rs`: `GUINeutron`, `GUICompressor` and the opener's panel;
//! - `items.rs`: resource, Skullfire Sword, Clay Singularity, and Infinity Boots tooltips;
//! - `text.rs`: `LudicrousText` (animated rainbow / SANIC text) and COSMIC red item names;
//! - `render/`: alpha.4 rendering (`universium` world pipeline, halo + pulse special item renderer,
//!   posed Infinity armour + wings entity layer);
//! - `config.rs`: `Config`, as `config/avaritia.toml`;
//! - `gear/`: alpha.3, the Infinity tools and armour (`items/tools`, `ItemArmorInfinity`, `LudicrousEvents`);
//! - `heaven.rs`: `EntityHeavenArrow` / `EntityHeavenSubArrow`, fired by the Longbow of the Heavens (`gear/bow.rs`);
//! - `gaping_void.rs`: `ItemEndestPearl` / `EntityEndestPearl` / `EntityGapingVoid` (and its renderer);
//! - `immortal.rs`: `EntityImmortalItem`, the Infinity items' drops that never despawn.
//!
//! Recipe types: `avaritia:extreme_crafting` (serializers `avaritia:extreme_shaped`, `avaritia:extreme_shapeless`)
//! and `avaritia:compressor` (serializer `avaritia:compressor`, used by the Neutronium Compressor).

mod cluster;
mod collector;
mod compressed;
mod compressor;
mod config;
mod crafting;
mod dire;
mod fractured;
mod gear;
mod gaping_void;
pub mod heaven;
mod immortal;
mod items;
// JEI-Sunrise (the installable `jei`, 0.5.x): the cards, built for tests and for a build that links it.
#[cfg(any(test, feature = "jei"))]
#[cfg_attr(not(feature = "jei"), allow(dead_code))]
mod jei_cards;
#[cfg(feature = "jei")]
mod jei_sunrise;
// Both routes name their crate `jei`: the built-in (Sunrise Dev 814d486) or JEI-Sunrise. One build links one.
#[cfg(all(avaritia_builtin_jei, feature = "jei"))]
compile_error!("cfg(avaritia_builtin_jei) links the built-in JEI as `jei`; it cannot be combined with feature \"jei\" (JEI-Sunrise)");
mod machine_screens;
mod machines;
mod opener;
// The recipe-card layout both JEIs share, and the built-in JEI's plugin (`panel::jei_plugin`, only with
// `cfg(avaritia_builtin_jei)` and the `jei` path dependency it needs; see Cargo.toml). Without either JEI link it is
// built for tests only.
#[cfg(any(test, feature = "jei", avaritia_builtin_jei))]
mod panel;
mod panel_sync;
mod protection;
mod scatter;
mod render;
mod screen;
mod text;
mod transfer;

use mod_api::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Mod {
    void_renderer: Mutex<Option<AttachmentKey<i32>>>,
    void_render: gaping_void::VoidRenderState,
    portal: Mutex<Option<ParticleOptions>>,
    universium: render::universium::UniversiumState,
    fast_boots: AtomicBool,
    punch_hits: Mutex<heaven::PunchHits>,
    immortal_drops: immortal::ImmortalDrops,
}

/// `{"type": "avaritia:config", "option": "endStone", "value": true}`: the recipe loads only while the option has
/// that value (the Java mod registered the recipe, or its other form, from `Config`).
struct ConfigCondition(PathBuf);

impl LoadCondition for ConfigCondition {
    fn test(&self, args: &mod_api::serde_json::Value) -> Result<bool, ConditionError> {
        let cfg = config::load_at(&self.0);
        let option = args.get("option").and_then(|v| v.as_str()).ok_or_else(|| ConditionError::new("avaritia:config needs `option`"))?;
        let value = args.get("value").and_then(|v| v.as_bool()).ok_or_else(|| ConditionError::new("avaritia:config needs a true/false `value`"))?;
        let now = cfg.option(option).ok_or_else(|| ConditionError::new(format!("avaritia:config has no option `{option}`")))?;
        Ok(now == value)
    }
}

/// The Dire Crafting Table: block, block entity and menu.
pub(crate) struct DireTable;

/// The compressed crafting tables: block, block entity and menu.
pub(crate) struct CompressedTable;

/// The machines' blocks.
pub(crate) struct Machine;

struct MetalBlock;

/// The machines' block entities.
pub(crate) struct Collector;
pub(crate) struct Compressor;
pub(crate) struct Opener;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        let dir = cx.instance_dir().and_then(|d| d.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        let cfg = config::load_at(&dir);
        render::halo::set_flashy_animations(cfg.flashy_animations);
        self.fast_boots.store(cfg.fast, Ordering::Relaxed);
        r.register_load_condition("avaritia:config", ConfigCondition(dir));
        panel_sync::register(r);
        dire::register_transfer(r);
        *self.void_renderer.lock().unwrap() = Some(gaping_void::register(r));
        *self.portal.lock().unwrap() = Some(ParticleOptions::simple(r.particle_key("minecraft:portal")));
        self.immortal_drops.register(r);

        // ExtremeCraftingManager's recipes and CompressorManager's: Avaritia's own types, read by this mod.
        r.register_recipe_type(dire::RECIPE_TYPE);
        r.register_raw_recipe_serializer("avaritia:extreme_shaped", dire::RECIPE_TYPE);
        r.register_raw_recipe_serializer("avaritia:extreme_shapeless", dire::RECIPE_TYPE);
        r.register_recipe_type("avaritia:compressor");
        r.register_raw_recipe_serializer("avaritia:compressor", "avaritia:compressor");

        let kind = r.block_entity_type("dire_crafting").blocks(&[dire::BLOCK]).build();
        r.block_entity_part(&kind, DireTable).expect("avaritia:dire_crafting is a native block entity type");
        let block = r.block_key(dire::BLOCK);
        r.block_container(&block, dire::container());
        r.menu_part(dire::MENU, DireTable);
        let _ = r.register_menu_screen(dire::MENU, Arc::new(screen::create));

        let kind = r.block_entity_type("compressed_crafting").blocks(&compressed::BLOCKS).build();
        r.block_entity_part(&kind, CompressedTable).expect("avaritia:compressed_crafting is a native block entity type");
        for id in compressed::BLOCKS {
            let key = r.block_key(id);
            r.block_container(&key, compressed::container());
        }
        r.menu_part(compressed::MENU, CompressedTable);
        let _ = r.register_menu_screen(compressed::MENU, Arc::new(compressed::create));

        for id in ["avaritia:neutronium_block", "avaritia:infinity_block"] {
            let key = r.block_key(id);
            r.block_part(key, MetalBlock);
        }
        for id in machines::MACHINES {
            let key = r.block_key(id);
            r.block_part(key, Machine);
        }
        let kind = r.block_entity_type("neutron_collector").blocks(&[collector::BLOCK]).build();
        r.block_entity_part(&kind, Collector).expect("avaritia:neutron_collector is a native block entity type");
        let kind = r.block_entity_type("neutronium_compressor").blocks(&[compressor::BLOCK]).build();
        r.block_entity_part(&kind, Compressor).expect("avaritia:neutronium_compressor is a native block entity type");
        let kind = r.block_entity_type("cluster_opener").blocks(&[opener::BLOCK]).build();
        r.block_entity_part(&kind, Opener).expect("avaritia:cluster_opener is a native block entity type");
        for (block, container) in [
            (collector::BLOCK, collector::container()),
            (compressor::BLOCK, compressor::container()),
            (opener::BLOCK, opener::container()),
        ] {
            let key = r.block_key(block);
            r.block_container(&key, container);
        }
        r.menu_part(opener::MENU, Opener);
        for menu in [collector::MENU, compressor::MENU, opener::MENU] {
            let _ = r.register_menu_screen(menu, Arc::new(machine_screens::create));
        }
        let cluster_key = r.item_key(cluster::ITEM);
        let _ = opener::CLUSTER.set(cluster_key);
        r.item_part(cluster_key, cluster::MatterCluster);

        gear::register(r);
        fractured::register(r);

        // COSMIC rarity items get EnumChatFormatting.RED names (LudicrousItems.cosmic).
        for &(id, lang_key) in &text::COSMIC_ITEMS {
            let key = r.item_key(id);
            r.item_part(key, text::CosmicItemName(lang_key));
        }
    }

    /// `NEIAvaritiaConfig.loadConfig`: the Xtreme Crafting, Xtreme Shapeless and Neutronium Compressor categories,
    /// asked each time JEI rebuilds (joining, recipes arriving, a resource reload) while JEI is switched on.
    /// Only with the built-in JEI linked (`cfg(avaritia_builtin_jei)`, Sunrise Dev 814d486 and older; off in release
    /// builds, see Cargo.toml): a build that links JEI-Sunrise as `jei` has no such event, and registers through
    /// `jei_sunrise` instead (`client_player_logging_in`).
    #[cfg(avaritia_builtin_jei)]
    #[subscribe]
    fn on_jei_plugins(&self, host: &mut dyn ClientHost, event: &mut jei::RegisterJeiPluginsEvent) {
        event.register(Arc::new(panel::plugin(host)));
    }

    /// The client's recipe categories show the server's extreme and compressor recipes, the ones its config let
    /// load, not the window's own.
    fn datapack_sync(&self, _host: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        for kind in [dire::RECIPE_TYPE, compressor::RECIPE_TYPE] {
            if !event.recipe_types.iter().any(|t| t == kind) {
                event.recipe_types.push(kind.to_owned());
            }
        }
    }

    fn register_configuration_tasks(&self, host: &mut dyn ServerHost, event: &mut RegisterConfigurationTasksEvent<'_>) {
        panel_sync::register_task(host, event);
    }

    /// JEI-Sunrise's Rust API (`jei_sunrise.rs`), when the build links it and it is installed. Not subscribed at all
    /// in a build without it (Sunrise Dev 814d486's built-in JEI).
    #[cfg(feature = "jei")]
    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingInEvent) {
        mod_api::if_installed!(host, jei, {
            jei_sunrise::register();
        });
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        panel_sync::disconnect();
    }

    /// Every join that reaches configuration (a new server, a transfer; not a play-to-configuration switch) starts
    /// from the client's own panel config until that server's task sends its own. Gives no identity (abstains).
    fn client_identity(&self, _context: &dyn ClientIdentityHost, _event: &mut ClientIdentityEvent) -> Option<ClientIdentity> {
        panel_sync::disconnect();
        None
    }

    fn item_crafted(&self, host: &mut dyn ServerHost, event: &mut ItemCraftedEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            dire::award_catalyst(host, player, event.stack);
        }
    }

    fn item_picked_up(&self, host: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
        cluster::on_pickup(host, event);
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        items::tooltip(host, event, self.fast_boots.load(Ordering::Relaxed));
    }

    fn item_model_property(&self, _host: &dyn ClientHost, event: &mut ItemModelPropertyEvent<'_>) {
        if event.property == cluster::FULL_MODEL {
            event.value = cluster::total(event.stack) >= cluster::MAX_NORMAL_CAPACITY;
        }
        fractured::item_model_property(event);
    }

    fn register_item_tint_sources(&self, _: &RegistrationContext, event: &mut RegisterItemTintSourcesEvent<'_>) {
        event.register(Identifier::parse(cluster::MASK_TINT).unwrap(), |_| {
            Ok(|_: &dyn ClientHost, input: &ItemTintInput<'_>| cluster::mask_tint(cluster::total(input.stack)))
        });
        fractured::register_tint_source(event);
    }

    fn register_select_item_model_property(&self, _: &RegistrationContext, event: &mut RegisterSelectItemModelPropertyEvent<'_>) {
        fractured::register_select_property(event);
    }

    fn register_render_pipelines(&self, _cx: &RegistrationContext, event: &mut RegisterRenderPipelinesEvent<'_>) {
        self.universium.register_pipeline(event);
        self.void_render.register_pipelines(event);
    }

    fn register_special_model_renderer(&self, _cx: &RegistrationContext, event: &mut RegisterSpecialModelRendererEvent<'_>) {
        render::halo::register(event);
    }

    fn ingredient(&self, _cx: &dyn DataLoadContext, event: &mut IngredientEvent<'_>) -> Option<IngredientDefinition> {
        fractured::ingredient(event)
    }

    fn register_gui_layers(&self, _cx: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        gaping_void::register_fade_layer(event);
    }

    fn register_layer_definitions(&self, _cx: &RegistrationContext, event: &mut RegisterLayerDefinitionsEvent<'_>) {
        render::armor::register_layer_definitions(event);
    }

    fn register_render_state_modifiers(&self, _cx: &RegistrationContext, event: &mut RegisterRenderStateModifiersEvent<'_>) {
        render::armor::register_state_modifiers(event);
        self.universium.register_state_modifiers(event);
    }

    fn register_entity_layers(&self, _cx: &RegistrationContext, event: &mut RegisterEntityLayersEvent<'_>) {
        render::armor::register_entity_layers(event);
    }

    fn client_setup(&self, context: &mut dyn ClientSetupContext, _event: &mut ClientSetupEvent) {
        self.universium.resolve(context.render_assets());
        self.void_render.resolve(context.render_assets());
    }

    fn client_resources_reloaded(&self, context: &dyn ClientReloadHost, _event: &mut ClientResourcesReloadedEvent) {
        self.universium.resolve(context.render_assets());
        self.void_render.resolve(context.render_assets());
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        gaping_void::submit_world_voids(host, event, &self.void_render);
        self.universium.submit_world_drops(host, event);
    }

    // ---- alpha.3: the Infinity gear (`gear/`)

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        gear::tools::break_block(host, event)
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        gear::tools::block_drops(level, event)
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(h) = host {
            gear::tools::level_tick(h, event.level);
            self.punch_hits.lock().unwrap().flush(h, event.level);
        }
    }

    fn player_break_speed(&self, host: HostSide, event: &mut PlayerBreakSpeedEvent) -> Flow {
        match host {
            HostSide::Server(h) => gear::tools::break_speed(&*h, event),
            HostSide::Client(h) => gear::tools::break_speed(&*h, event),
        }
        Flow::Continue
    }

    fn player_harvest_check(&self, host: HostSide, event: &mut PlayerHarvestCheckEvent) {
        match host {
            HostSide::Server(h) => gear::tools::harvest_check(&*h, event),
            HostSide::Client(h) => gear::tools::harvest_check(&*h, event),
        }
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        gear::tools::left_click_block(host, event)
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        gear::sword::living_drops(host, event);
        Flow::Continue
    }

    fn living_incoming_damage(&self, _level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        gear::armor::incoming_damage(event)
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        gear::armor::living_death(host, event)
    }

    fn living_entity_use_item_stop(&self, _host: HostSide, event: &mut LivingEntityUseItemStopEvent<'_>) -> Flow {
        gear::bow::use_item_stop(event)
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        match host {
            HostSide::Server(h) => {
                gear::tools::cache_items(&*h);
                fractured::cache_blocks(&*h);
                gear::armor::server_tick(h, event.player);
            }
            HostSide::Client(h) => {
                gear::armor::client_tick(&mut *h, event.player);
                if h.local_player().is_some_and(|p| p.uuid() == event.player.uuid()) {
                    gear::armor::refresh_flying_near(&mut *h, event.player);
                }
                gaping_void::client_tick(h, event.player);
            }
        }
    }

    fn movement_input_update(&self, _host: &dyn ClientHost, event: &mut MovementInputUpdateEvent<'_>) {
        gear::armor::movement_input(event);
    }

    // ---- alpha.5: the Gaping Void, Heaven arrows and immortal items

    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        if event.kind == gaping_void::PEARL {
            let portal = self.portal.lock().unwrap().clone();
            if let Some(portal) = portal {
                gaping_void::impact(host, event, &portal);
            }
        } else if !event.cancelled {
            self.punch_hits.lock().unwrap().impact(host, event);
        }
        Flow::Continue
    }

    fn living_damage_post(&self, host: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
        self.punch_hits.lock().unwrap().damage_post(host, event);
    }

    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        gaping_void::filter_collapse(host, event);
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind == immortal::ITEM {
            self.immortal_drops.refresh(host, event.subject);
        }
        Flow::Continue
    }

    fn entity_leave_level(&self, side: HostSide<'_>, event: &mut EntityLeaveLevelEvent<'_>) {
        if matches!(side, HostSide::Server(_)) && event.kind == immortal::ITEM {
            self.immortal_drops.leave(event.entity);
        }
    }

    fn entity_tick_pre(&self, side: HostSide<'_>, event: &mut EntityTickPreEvent<'_>) -> Flow {
        // Commands and mods may replace a resident drop's stack without respawning it.
        if event.kind == immortal::ITEM
            && let HostSide::Server(host) = side
            && let Some(entity) = host.entity(event.entity)
        {
            self.immortal_drops.refresh(host, entity);
        }
        Flow::Continue
    }

    fn entity_invulnerability_check(&self, level: LevelSide<'_>, event: &mut EntityInvulnerabilityCheckEvent<'_>) {
        if event.kind == immortal::ITEM
            && matches!(level, LevelSide::Server(_))
            && self.immortal_drops.blocks_damage(event.entity as u32, event.source.damage_type)
        {
            event.invulnerable = true;
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        self.immortal_drops.clear();
        gear::tools::forget_fellings();
    }

    /// A `/reload` can change which items the tag holds: the cached verdicts are asked again.
    fn tags_updated(&self, _context: &dyn ReloadContext, _event: &mut TagsUpdatedEvent) {
        self.immortal_drops.tags_changed();
    }

    fn entity_tick_post(&self, side: HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
        if let HostSide::Server(host) = side {
            heaven::tick(host, event);
        }
    }

    fn register_entity_renderers(&self, _: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        let age = self.void_renderer.lock().unwrap().clone();
        if let Some(age) = age {
            event.renderers.register(gaping_void::VOID.into(), Arc::new(gaping_void::Renderer(age)));
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for DireTable {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => dire::open(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => dire::open(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DireTable {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        dire::before_removal(level, event);
    }

    fn menu_quick_move(&self, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        dire::quick_move(event)
    }
}

#[mod_api::sunrise_part]
impl MenuPart for DireTable {
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        dire::slots_changed(host, event);
    }

    fn menu_slot_take(&self, event: &mut MenuSlotTakeEvent<'_>) {
        dire::result_taken(event);
    }

    /// A recipe viewer's "+" on the table's screen (JEI's recipe transfer into the 9x9 grid).
    fn menu_transfer(&self, host: &mut dyn ServerHost, event: &mut MenuTransferEvent<'_>) -> Option<RecipeTransferResult> {
        dire::transfer(host, event)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CompressedTable {
    /// `onBlockActivated`: `openGui(Avaritia.instance, 0, ...)`, a crafting table's menu.
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => compressed::open(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => compressed::open(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CompressedTable {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
}

#[mod_api::sunrise_part]
impl MenuPart for CompressedTable {
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        compressed::closed(host, event);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for MetalBlock {
    fn sound_type(&self, _level: LevelSide<'_>, event: &mut SoundTypeEvent<'_>) {
        // 1.7's soundTypeMetal selects stone with base volume 1 and pitch 1.5.
        event.sound.pitch = 1.5;
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Machine {
    fn sound_type(&self, level: LevelSide<'_>, event: &mut SoundTypeEvent<'_>) {
        MetalBlock.sound_type(level, event);
    }

    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        machines::state_for_placement(level, event)
    }

    /// `onBlockActivated`: the machine's menu opens.
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => dire::open(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => dire::open(host, event.click),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Collector {}

#[mod_api::sunrise_part]
impl BlockEntityPart for Collector {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        collector::tick(event);
    }

    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        collector::before_removal(level, event);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Compressor {}

#[mod_api::sunrise_part]
impl BlockEntityPart for Compressor {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        compressor::tick(event);
    }

    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        compressor::before_removal(level, event);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        compressor::update_tag(event)
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        compressor::can_place(event)
    }

    fn menu_quick_move(&self, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        compressor::quick_move(event)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Opener {}

#[mod_api::sunrise_part]
impl BlockEntityPart for Opener {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        opener::tick(event);
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        opener::can_place(event)
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        opener::before_removal(event);
    }
}

#[mod_api::sunrise_part]
impl MenuPart for Opener {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        opener::slot_rules(event);
    }
}
