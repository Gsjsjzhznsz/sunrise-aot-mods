//! Apothic Spawners 2.0.1 (Shadows_of_Fire, MIT) for the arismoko/horizon fork's mod API: spawner modifiers, the
//! spawner's own stats and their rules, Silk Touch with the spawner's data, instability, Capturing, Echoing, the
//! despawn delay, movable no-AI mobs, the advancements and the W guide. Hooks and Parts only (no mixins, no
//! `[[inject]]`), so it builds against the fork's prebuilt SDK. The upstream mixin port is `../apothicspawners-horizon`.
//!
//! Where things live:
//! - `stats.rs`: the spawner's stats (the vanilla fields, and an attachment on its block entity for the rest);
//! - `modifiers.rs`: the modifier recipes, applying one, the advancement trigger, and how stats read;
//! - `spawner.rs`: activation (Ignore Players, Redstone Control), instability, the spawn checks Ignore Conditions and
//!   Ignore Light change, spawn eggs, Silk Touch;
//! - `mobs.rs`: the stats a spawned mob takes, its movable and Echoing marks, despawn delay, Echoing, Capturing;
//! - `items.rs`: the spawner item's data and tooltip; `config.rs`: `ASConfig`;
//! - `jei.rs`: JEI's Spawner Modification category; `jade.rs`: Jade's line. The W guide is pages only
//!   (`assets/apothic_spawners/ae2guide`, read by GuideME).

mod att;
mod commands_menu;
mod config;
mod items;
mod jade;
mod jei;
mod mobs;
mod modifiers;
mod spawner;
mod stats;

use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// NBT's string: a compound's keys and `Tag::String`.
pub(crate) use mod_api::JavaString;

pub(crate) fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// What the server keeps between hooks. One mod instance serves the client and the server game, so it is behind a
/// lock (hooks are `&self + Send + Sync`).
#[derive(Default)]
pub(crate) struct Shared {
    /// A spawner item a player is placing: its `block_entity_data`, by player (`use_on`, then `entity_place`).
    pub placing: Vec<(u128, Compound)>,
    /// Spawners placed from an item, to take its data at the level tick: dimension, position, data.
    pub placed: Vec<(String, [i32; 3], Compound)>,
    /// Spawners a spawn egg was used on, to finish at the level tick (`setEntityId`).
    pub eggs: Vec<(String, [i32; 3])>,
    /// A spawner being broken: its block entity data and stats, for its drop.
    pub broken: Option<([i32; 3], Compound, Option<stats::Stats>)>,
    /// Movable no-AI mobs, by entity id (mirrors the `movable` attachment for the hooks that get no host).
    pub movable: HashSet<u32>,
    /// Spawner mobs and the game time they joined, for the despawn delay.
    pub joined: HashMap<u32, i64>,
    /// Entities that left the level this tick, forgotten at its end.
    pub gone: Vec<u32>,
    /// Last tick's `gone`, forgotten at the end of this tick (a slime may split after the tick it died in).
    pub gone_prev: Vec<u32>,
    /// Movable mobs whose AI pause was refused while they were held out of the level; paused at the level tick.
    pub to_pause: Vec<u32>,
}

/// Flame and large smoke, resolved at registration.
pub(crate) static PARTICLES: std::sync::OnceLock<[ParticleKey; 2]> = std::sync::OnceLock::new();

pub(crate) static STATE: Mutex<Option<Shared>> = Mutex::new(None);

pub(crate) fn with_state<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

/// A small generator of the mod's own (the level random is only lent to level hosts), for scattering particles,
/// mobs and loot, and Capturing's roll.
pub(crate) struct Rand(u64);

impl Rand {
    pub fn new(seed: u64) -> Self {
        Rand(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn gauss(&mut self) -> f64 {
        let (u, v) = (self.next().max(1e-12), self.next());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Debug lines on stderr while APOTHIC_DEBUG is set (tests only).
/// The mod's diagnostic log, for the in-game tests: off by default. On when `APOTHIC_DEBUG` is set or
/// `config/apothic_spawners-debug.flag` exists in the game folder; each line goes to stderr and is appended to
/// `apothic_spawners-debug.log` in the game folder (the working directory), so a test can read it back.
pub(crate) fn debug(line: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let on = *ON.get_or_init(|| {
        std::env::var_os("APOTHIC_DEBUG").is_some() || std::path::Path::new("config/apothic_spawners-debug.flag").exists()
    });
    if on {
        use std::io::Write;
        eprintln!("[apothic_spawners] {line}");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("apothic_spawners-debug.log") {
            let _ = writeln!(f, "{line}");
        }
    }
}

#[derive(Default)]
struct Mod;

/// The vanilla spawner block's Part (`ApothSpawnerBlock.useItemOn`).
pub(crate) struct SpawnerBlock;
/// The spawner item's Part (`BlockItem.place` with its data).
pub(crate) struct SpawnerItem;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// `/<ns>`: the commands menu (`commands_menu.rs`), answered on the server with the player's level.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(commands_menu::command());
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // `/<ns>` commands menu: the client's side of its channel.
        commands_menu::register_payload(r);
        // The attachments (the spawner's stats; the mobs' marks).
        stats::STATS.register(r);
        mobs::register(r);
        debug("register");
        // The modifier recipes, read with `recipes_of_type`: Sunrise refuses a recipe file whose serializer no mod
        // registered, so the type and its serializer (the files' `type`, the same id) are declared here.
        r.register_recipe_type(modifiers::RECIPE_TYPE);
        r.register_raw_recipe_serializer(modifiers::RECIPE_TYPE, modifiers::RECIPE_TYPE);
        let block = r.block_key(stats::SPAWNER);
        r.block_part(block, SpawnerBlock);
        // Jade's spawner line: the client asks with a position, the server answers with the stats (`jade`).
        r.payload_handlers().registrar("1").play_bidirectional(
            PayloadId(jade::NET_STATS.into()),
            std::sync::Arc::new(StatsFromClient),
            Some(std::sync::Arc::new(StatsFromServer)),
        );
        let item = r.item_key(stats::SPAWNER);
        r.item_part(item, SpawnerItem);
        let _ = PARTICLES.set([r.particle_key("minecraft:flame"), r.particle_key("minecraft:large_smoke")]);
    }

    fn tags_updated(&self, _context: &dyn ReloadContext, _event: &mut TagsUpdatedEvent) {
        modifiers::recipes_changed();
    }

    fn recipes_received(&self, _host: &mut dyn ClientHost, _event: &mut RecipesReceivedEvent<'_>) {
        modifiers::recipes_changed();
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            spawner::level_tick(host, event.level);
            mobs::pause_pending(host);
            mobs::end_of_tick();
        }
    }

    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        spawner::explosion(host, event.dimension, event.blocks);
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if event.state.block().id(host) == Some(stats::SPAWNER) {
            spawner::breaking(host, event.pos);
        }
        Flow::Continue
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_, '_>) {
        if event.context.block.is_some() {
            spawner::block_loot(host, event.context, event.drops);
        }
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        items::placed(host, event);
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        debug(&format!("right_click_block {:?}", event.click.pos));
        let flow = match &host {
            HostSide::Server(h) => spawner::right_click(&**h, event),
            HostSide::Client(h) => spawner::right_click(&**h, event),
        };
        flow
    }

    fn mob_spawn_placement_check(&self, host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
        spawner::placement_check(host, event);
    }

    fn mob_spawn_position_check(&self, host: &dyn Host, event: &mut MobSpawnPositionCheckEvent<'_>) {
        spawner::position_check(host, event);
    }

    /// `SpawnerLogicExt`'s `isNearPlayer`, on both sides (sunrise#6105; base newer than ba1f24e).
    #[cfg(sunrise_next)]
    fn spawner_active(&self, host: &dyn Host, event: &mut SpawnerActiveEvent<'_>) {
        spawner::active(host, event.dimension, event.spawner, &mut event.active);
    }

    fn finalize_spawn(&self, _host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        mobs::finalize(event);
        Flow::Continue
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        mobs::joined(host, event);
        Flow::Continue
    }

    fn entity_leave_level(&self, _host: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        mobs::left(event.entity);
    }

    fn mob_despawn(&self, host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
        mobs::despawn(host, event);
    }

    fn ender_entity_teleport(&self, _context: &dyn LoopContext, event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
        mobs::ender_teleport(event)
    }

    fn mob_split(&self, host: &mut dyn ServerHost, event: &mut MobSplitEvent<'_>) -> Flow {
        let _ = host;
        mobs::split(event);
        Flow::Continue
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        mobs::drops(host, event);
        Flow::Continue
    }

    #[listener(priority = 100)]
    fn living_experience_drop(&self, host: &mut dyn ServerHost, event: &mut LivingExperienceDropEvent<'_>) -> Flow {
        mobs::experience(host, event);
        Flow::Continue
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        with_state(|s| *s = Shared::default());
        stats::clear();
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        items::tooltip(host, event);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        // JEI's category and Jade's line, once the client runs (and again after a logout, for the language).
        static REGISTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !REGISTERED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            debug("client registration");
            mod_api::if_installed!(host, jei, {
                crate::jei::register(&*host);
            });
            mod_api::if_installed!(host, jade, {
                crate::jade::register();
            });
        }
        jade::client_tick(host);
    }
}

/// `apothic_spawners:stats` on the server: a client's question.
struct StatsFromClient;

impl IPayloadHandler for StatsFromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let player = cx.player().map_err(|e| PayloadHandleError::Failed(format!("{e:?}")))?.uuid();
        let host = cx.server_host().map_err(|e| PayloadHandleError::Failed(format!("{e:?}")))?;
        jade::from_client(host, player, &payload.0);
        Ok(())
    }
}

/// `apothic_spawners:stats` on the client: the server's answer.
struct StatsFromServer;

impl IPayloadHandler for StatsFromServer {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let host = cx.client_host().map_err(|e| PayloadHandleError::Failed(format!("{e:?}")))?;
        jade::from_server(&*host, &payload.0);
        Ok(())
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SpawnerBlock {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                debug(&format!("use_item_on {:?}", event.click.pos));
                spawner::use_item_on(host, event.click)
            }
            // Java answers SUCCESS on the client when a modifier matches, so the client doesn't also use the item
            // (place a held campfire or piston); the server decides and applies.
            HostSide::Client(host) => modifiers::client_claims(&*host, event.click),
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for SpawnerItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        // Server-side as before, and never claims the use.
        if let HostSide::Server(host) = host {
            items::use_on(host, event);
        }
        None
    }
}
