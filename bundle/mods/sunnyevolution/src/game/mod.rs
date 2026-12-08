//! The Sunrise side of Sunny Evolution: registration, the shared server state, and the Parts that hand each hook
//! to the module that owns it.

pub(crate) mod armour;
pub(crate) mod chest;
pub(crate) mod chest_ui;
pub(crate) mod extractor;
pub(crate) mod placed;
pub(crate) mod spawner;
pub(crate) mod colour_ui;
pub(crate) mod combat;
pub(crate) mod config_ui;
pub(crate) mod despawn;
pub(crate) mod devices;
pub(crate) mod devices_fx;
pub(crate) mod devices_ui;
pub(crate) mod displacer;
pub(crate) mod displacer_fx;
pub(crate) mod displacer_portal;
pub(crate) mod displacer_ui;
pub(crate) mod ender;
pub(crate) mod grinder_ui;
pub(crate) mod fusion;
pub(crate) mod items;
pub(crate) mod machines;
pub(crate) mod field_guide;
pub(crate) mod magnet;
pub(crate) mod nodes;
pub(crate) mod guide_fx;
pub(crate) mod isle;
pub(crate) mod particle_fx;
pub(crate) mod reactor;
pub(crate) mod reactor_fx;
pub(crate) mod reactor_ui;
pub(crate) mod screens;
pub(crate) mod sky;
pub(crate) mod sleep;
pub(crate) mod souls;
pub(crate) mod tooluse;
pub(crate) mod ui;
pub(crate) mod vault_fx;
pub(crate) mod util;
pub(crate) mod vault;
pub(crate) mod warden;
pub(crate) mod warden_fx;

use crate::logic::config::Config;
use crate::logic::{vault as vault_rules, Pos};
use mod_api::text::TextStyle;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use util::*;


/// What the server keeps between hooks (one mod instance serves both sides; hooks are &self + Send + Sync).
#[derive(Default)]
pub(crate) struct Shared {
    /// Vault energy moved by pylons and links this tick: (in, out).
    pub vault_io: HashMap<(LevelRef, Pos), (i64, i64)>,
    pub meters: HashMap<(LevelRef, Pos), vault_rules::IoMeter>,
    pub builders: HashMap<(LevelRef, Pos), vault::Build>,
    pub rate: vault_rules::RateLimit,
    /// Positions being changed by the mod itself (a formed block set or reverted): their removal hooks stay quiet.
    pub quiet: HashSet<Pos>,
    /// Queued by removal hooks (which don't name their level), checked in every level on the next server tick.
    pub deactivate: Vec<Pos>,
    pub unform_large: Vec<Pos>,
    pub glass_revert: Vec<Pos>,
    pub comparator: HashMap<(LevelRef, Pos), i32>,
    pub removed_controllers: Vec<(Pos, Compound)>,
    /// Energy pushed into the vault through each pylon (input mode) since its last tick: its particle rate.
    pub pylon_moved: HashMap<(LevelRef, Pos), i64>,
    /// Craft buttons pressed, checked in the core's next tick.
    pub craft_requests: HashSet<(LevelRef, Pos)>,
}

pub(crate) static STATE: Mutex<Option<Shared>> = Mutex::new(None);

pub(crate) fn with_state<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

static CONFIG: OnceLock<Config> = OnceLock::new();

/// Particle keys looked up at registration.
pub(crate) struct Particles {
    pub end_rod: ParticleKey,
}

pub(crate) static PARTICLES: OnceLock<Particles> = OnceLock::new();

/// The config (read once from `sunnyevolution.toml` in the mod's config folder when the server starts; defaults
/// until then). A missing file is written with the defaults.
pub(crate) fn config() -> &'static Config {
    CONFIG.get_or_init(Config::default)
}

pub(crate) const DEFAULT_CONFIG: &str = "\
# Sunny Evolution (12-config.md). Lists are [a, b, c].
armourSpeedCap = 16.0
elytraFlight = true
creativeFlight = true
bossDustDrops = 64
eggEveryDragonKill = true
vaultCapacity = [45500000, 273000000, 1640000000, 9880000000, 59300000000, 356000000000, 2140000000000, -1]
fusionRange = 16
fusionMinDistance = 2
fusionChargeTicks = [300, 220, 140, 60]
fusionCraftTicks = [300, 220, 140, 60]
grinderEnergyPerHealth = 80
grinderBlocklist = [evilcraft:vengeance_spirit, minecraft:armor_stand]
grinderHitsPlayers = false
reactorOutputMult = 1.0
reactorFuelMult = 1.0
reactorBlastScale = 1.0
reactorSmallBlastOnly = false
# Displacers and portals: blink range in blocks, blinks per ender pearl, the advanced displacer's fuel limit, the blink
# cooldown in ticks, the largest portal (blocks), how far a portal block may be from its receptacle, the advanced
# displacer's list size and name length. pedestalLabelsInverted (client): pedestal labels only while sneaking.
blinkRange = 32
blinksPerPearl = 4
displacerMaxFuel = 1024
blinkCooldownTicks = 5
portalMaxArea = 65536
portalMaxDistance = 256
displacerMaxPlaces = 256
displacerNameMaxLength = 64
pedestalLabelsInverted = false
# Eclipse Isle and the Eclipse Warden (09). isleSpacing at least 2000, isleRadius 16..400, wardenCrystalShield at least
# 20. eclipseCrystalExplosion: the blast when the eclipse crystal is broken after the fight. wardenChargeAttack: true =
# the charge phase's bite attack (150 damage), false = the original's charge that gives up at once.
isleEnabled = true
isleVoidMode = false
isleCrystalY = 80
isleSpacing = 10000
isleRadius = 160
wardenCrystalShield = 512
wardenCrystalUnstableTicks = 200
wardenHealth = 1000
wardenShield = 16000
eclipseWeaponsBreakCrystalShield = true
eclipseShardDrops = 5
eclipseCrystalExplosion = true
wardenChargeAttack = true
# Item magnets and souls (11). magnetSound: the magnet's pickup sound. A soul drops with 1 / max(1, floor(soulChance /
# m)) (animals: animalSoulChance), m = the weapon's reaper level + its Reaper enchantment level. soulEntityList: entity
# ids that never drop souls, or (soulEntityListIsAllowList = true) the only ones that do. bossSouls: bosses (c:bosses)
# drop souls too.
magnetSound = true
soulChance = 1000
animalSoulChance = 800
soulEntityList = []
soulEntityListIsAllowList = false
bossSouls = false
# The steady spawner's delays in ticks: min, max for Solarium, Corona, Radiant, Eclipse (8 entries).
spawnerDelayTicks = [200, 800, 100, 400, 50, 200, 25, 100]
# Item ids kept out of the solarium chest's main storage: an entry with a colon is matched against the full id,
# any other against the path; an id containing the entry is blocked.
chestBlockedNames = [solarium_chest, shulker_box, pouch, bag, strongbox]
# The enchant extractor's level cost: floor((20 - k) x 0.35 x this) per level (k = 0, 7 or 10 by max level).
extractorCostMultiplier = 1.0
# Misc blocks (11). skyControllerQuietSound (client): the sky controller's show sounds at normal range (volume 1)
# instead of its loud defaults.
skyControllerQuietSound = false

# Equipment (12-config.md). Order: solarium, corona, radiant, eclipse; tools: staff, sword, axe, pickaxe, shovel, hoe.
harvestSpeed = [10, 15, 25, 50]
baseDamage = [1.125, 1.25, 1.75, 2.5]
swingSpeed = [1.125, 1.25, 1.5, 2.0]
enchantability = [12, 15, 25, 35]
damageMult = [9, 7, 9, 5, 5.5, 1]
swingMult = [0.5, 1.6, 1.0, 1.2, 1.0, 4.0]
staffEfficiencyMult = 3.0
# Base energy per tier; capacity = base x energyMult (staff, tool, capacitor, chestpiece), base transfer = capacity / 64.
baseEnergy = [0, 0, 0, 0]
energyMult = [3, 1, 8, 2]
energyPerBlock = 256
energyPerDamage = 1024
energyPerShieldPoint = 8192
shieldUpkeepFactor = 0.0005
elytraEnergy = 1024
creativeFlightEnergy = 4096
# Elytra boost energy per tick per boost unit: corona, radiant, eclipse.
elytraBoostEnergy = [1024, 2048, 8192]
bowEnergyPerDamage = 1024
enderCollectEnergyPerItem = 32
nightVisionEnergy = 20

# Modules (12-config.md). true removes modules an item no longer accepts when its grid is loaded.
dropUnsupportedModules = false
# Every module value of 07 can be set with  module.<tier>_<module>.<value> = number  (true/false for flags), for
# example  module.eclipse_energy.capacity = 100000000  or  module.corona_speed.speed = 0.3.  Tiers: solarium, corona,
# radiant, eclipse. Modules: energy, energy_link, speed, damage, area, mining_stability, tree_harvest, junk_filter,
# ender_collection, proj_velocity, proj_accuracy, proj_grav_comp, proj_penetration, proj_damage, auto_fire,
# proj_anti_immune, shield_control, shield_capacity, large_shield_capacity, shield_recovery, flight, undying,
# auto_feed, night_vision, hill_step, jump, aqua_adept. Values: capacity, transfer, speed, damage, aoe, tree_range,
# tree_speed, filter_slots, velocity, accuracy, penetration, proj_damage, grav, shield_delay_s, shield_points,
# shield_recharge_s, flight_elytra, flight_creative, flight_boost, food, jump, link_activation, link_upkeep,
# link_transfer, link_any_dim; undying also heal, boost, boost_ticks, recharge_ticks, energy, invulnerable_ticks.
# An unknown module or value is reported in the server log and ignored. Commented example (spec default):
# module.eclipse_energy.capacity = 64000000
";

pub(crate) fn load_config(host: &dyn Host) {
    let text = match std::fs::read(config_file(host, "sunnyevolution.toml")) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => {
            write_config_file(host, "sunnyevolution.toml", DEFAULT_CONFIG);
            DEFAULT_CONFIG.to_owned()
        }
    };
    let (cfg, errors) = Config::parse(&text);
    for e in errors {
        log::warn!("[sunnyevolution] sunnyevolution.toml: {e}");
    }
    crate::logic::modules::set_tuning(cfg.tuning());
    let _ = CONFIG.set(cfg);
}

/// The block drop hook, one list for every module that edits it: the breaking tool's junk filter and ender
/// collection, and the saved data a broken node or grinder keeps on its item. The prepared drops are copied, edited
/// and written back only when something changed.
pub(crate) fn block_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let tool = event.tool.as_ref().and_then(|t| t.project());
    let block = level.state_block(event.state).map(str::to_owned);
    let grinder = block.as_deref() == Some(machines::GRINDER);
    let node = block.as_deref().is_some_and(|b| nodes::node_of(b).is_some());
    // M3 devices keep their settings (and the charging station its items) on the dropped item (11).
    let device = block.as_deref().is_some_and(devices::keeps_data);
    // The steady spawner (its tier), the solarium chest (everything) and the enchant extractor (its slots) (11).
    let kept3 = matches!(block.as_deref(), Some(spawner::SPAWNER | chest::CHEST | extractor::BLOCK));
    if tool.is_none() && !grinder && !node && !device && !kept3 {
        return;
    }
    let before: Vec<ItemDrop> = event.drops.iter().filter_map(|d| d.to_item_drop()).collect();
    if before.len() != event.drops.len() {
        return; // a drop that can't be copied: the list stays as the game made it
    }
    let mut drops = before.clone();
    combat::junk_filter(tool.as_ref(), &mut drops);
    let at = [event.pos.x as f64 + 0.5, event.pos.y as f64 + 0.5, event.pos.z as f64 + 0.5];
    ender::take_drops(tool.as_ref(), event.breaker, at, &mut drops);
    if grinder || node || device || kept3 {
        // The broken block entity's saved data: lent when it is already gone, else read from the resident one.
        let data = event.block_entity_data.cloned().or_else(|| event.block_entity.and_then(|e| level.block_entity_data(e)));
        if let Some(data) = data {
            if grinder {
                machines::keep_filter_on_drop(&data, &mut drops);
            } else if kept3 {
                match block.as_deref() {
                    Some(spawner::SPAWNER) => spawner::keep_on_drop(&data, &mut drops),
                    Some(chest::CHEST) => chest::keep_on_drop(&data, &mut drops),
                    _ => extractor::keep_on_drop(&data, &mut drops),
                }
            } else if device {
                devices::keep_on_drop(block.as_deref().unwrap_or(""), [event.pos.x, event.pos.y, event.pos.z], &data, &mut drops);
            } else {
                nodes::keep_on_drop(level, event.state, &data, &mut drops);
            }
        }
    }
    if drops != before {
        event.drops.clear();
        for d in drops {
            let _ = event.drops.push(d);
        }
    }
}

fn styled(text: Text, colour: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(colour.to_owned());
    text.with_style(style)
}

pub(crate) fn red(t: Text) -> Text {
    styled(t, "red")
}

pub(crate) fn green(t: Text) -> Text {
    styled(t, "green")
}

pub(crate) fn tr_args(key: &str, args: &[&str]) -> Text {
    Text::translate(key, args.iter().map(|a| Text::literal(*a)).collect())
}

pub(crate) fn tr(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// Every block with a block entity, by its block entity type.
pub(crate) const NODE_BLOCKS: [&str; 9] = [
    "sunnyevolution:solarium_relay_node", "sunnyevolution:corona_relay_node", "sunnyevolution:radiant_relay_node",
    "sunnyevolution:solarium_io_node", "sunnyevolution:corona_io_node", "sunnyevolution:radiant_io_node",
    "sunnyevolution:solarium_wireless_node", "sunnyevolution:corona_wireless_node", "sunnyevolution:radiant_wireless_node",
];
pub(crate) const INJECTORS: [&str; 4] = [
    "sunnyevolution:solarium_fusion_injector", "sunnyevolution:corona_fusion_injector",
    "sunnyevolution:radiant_fusion_injector", "sunnyevolution:eclipse_fusion_injector",
];

/// The block entity Parts.
pub(crate) struct Controller;
pub(crate) struct Formed;
pub(crate) struct Stabilizer;
pub(crate) struct Pylon;

pub(crate) fn register(r: &mut dyn Registrar) {
    // Test diagnostics only (SUNNY_DIAG set): every panic's message and place goes to sunnyevolution-diag.log, since a
    // panic the engine catches in a hook is otherwise silent in the test games.
    if std::env::var_os("SUNNY_DIAG").is_some() {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            util::diag(&format!("Sunny Evolution: PANIC {info}"));
            prev(info);
        }));
    }
    let _ = PARTICLES.set(Particles { end_rod: r.particle_key("minecraft:end_rod") });
    combat::register_particles(r);
    particle_fx::register(r);
    r.register_recipe_type("sunnyevolution:fusion_crafting");
    r.register_raw_recipe_serializer("sunnyevolution:fusion_crafting", "sunnyevolution:fusion_crafting");

    let controller = r.block_entity_type("energy_vault").blocks(&[vault::CONTROLLER]).build();
    r.block_entity_part(&controller, Controller).expect("energy_vault block entity");
    let formed = r.block_entity_type("formed_block").blocks(&[vault::FORMED]).build();
    r.block_entity_part(&formed, Formed).expect("formed_block block entity");
    let stab = r.block_entity_type("vault_stabilizer").blocks(&[vault::STABILIZER]).build();
    r.block_entity_part(&stab, Stabilizer).expect("vault_stabilizer block entity");
    let pylon = r.block_entity_type("vault_pylon").blocks(&[vault::PYLON]).build();
    r.block_entity_part(&pylon, Pylon).expect("vault_pylon block entity");
    r.block_entity_capability_before_game(&ENERGY, &pylon, |_, at, _, _, offer| offer.offer(|| Box::new(vault::PylonEnergy(at))));
    let creative = r.block_entity_type("creative_energy_source").blocks(&["sunnyevolution:creative_energy_source"]).ticker_when(sleep::ticks).build();
    r.block_entity_part(&creative, machines::CreativeSource).expect("creative source block entity");
    r.block_entity_capability_before_game(&ENERGY, &creative, |_, at, _, _, offer| offer.offer(|| Box::new(machines::Infinite(at))));

    let vault_block = r.block_key(vault::CONTROLLER);
    r.block_container(&vault_block, ModContainer {
        slots: 0,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        menu: Some("sunnyevolution:energy_vault".to_owned()),
    });

    nodes::register(r);
    fusion::register(r);
    machines::register(r);
    items::register(r);
    screens::register(r);
    ui::register(r);
    reactor::register(r);
    displacer::register(r);
    isle::register(r);
    warden::register(r);
    // M3 storage and spawning blocks (11).
    spawner::register(r);
    chest::register(r);
    extractor::register(r);
    placed::register(r);
    devices::register(r);
    devices_fx::register(r);
    devices_ui::register(r);
    sky::register(r);
    magnet::register(r);
    souls::register(r);
    field_guide::register(r);

    // Ores (01 "World generation"): their biome modifiers are data files (`data/sunnyevolution/neoforge/biome_modifier/`,
    // written by tools/make_content.py and checked by validate_worldgen.py). Declaring them here too made the game
    // refuse the whole mod ("duplicate biome modifier", 2026-11-28 game test).
    for b in ["sunnyevolution:solarium_block", "sunnyevolution:radiant_solarium_block"] {
        let k = r.block_key(b);
        r.block_part(k, EnchantPower);
    }
    for b in ["sunnyevolution:solarium_ore", "sunnyevolution:deepslate_solarium_ore", "sunnyevolution:nether_solarium_ore",
              "sunnyevolution:end_solarium_ore"] {
        let k = r.block_key(b);
        r.block_part(k, Ore);
    }
}

/// Solarium blocks count as 4 enchanting power (01).
pub(crate) struct EnchantPower;

#[mod_api::sunrise_part]
impl BlockPart for EnchantPower {
    fn enchant_power_bonus(&self, _host: &dyn Host, event: &mut EnchantPowerBonusEvent) {
        event.power = 4.0;
    }
}

/// Ores drop 5..12 XP without Silk Touch (01).
pub(crate) struct Ore;

#[mod_api::sunrise_part]
impl BlockPart for Ore {
    fn exp_drop(&self, _level: &dyn LevelHost, event: &mut ExpDropEvent<'_>) -> Option<i32> {
        if event.tool.is_some_and(items::has_silk_touch) {
            return Some(0);
        }
        let seed = (event.pos.x as i64 * 31 + event.pos.y as i64 * 17 + event.pos.z as i64) as u64;
        Some(crate::logic::Rng(seed ^ 0x5EED).range(5, 12) as i32)
    }
}

// ---- The vault controller --------------------------------------------------------------------------------------

fn open_menu_at(host: &mut dyn ServerHost, player: u128, level: LevelRef, p: Pos) -> bool {
    let Some(pl) = host.player(player) else { return false };
    let Some(e) = host.block_entity(level, arr(p)) else { return false };
    matches!(pl.open_menu(host, e), Ok(true))
}

fn open_vault(host: &mut dyn ServerHost, player: u128, level: LevelRef, c: Pos) -> Option<InteractionResult> {
    if let Some(e) = host.block_entity(level, arr(c))
        && let Some(mut nbt) = e.data(&*host)
    {
        vault::revalidate(host, level, c, &mut nbt);
        let _ = e.replace_data(host, nbt);
        sync_at(host, arr(c));
    }
    open_menu_at(host, player, level, c).then_some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockPart for Controller {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let level = host.player(event.click.player)?.level(&*host)?;
        open_vault(host, event.click.player, level, pos(event.click.pos))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let player = host.player(event.click.player)?;
        if sneaking(&*host, player) {
            return None; // the item's (an energy link module's link)
        }
        let level = player.level(&*host)?;
        open_vault(host, event.click.player, level, pos(event.click.pos))
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Controller {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        set_i(&mut c, "tier", 1);
        Some(c)
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, |host, p, fields| {
            let Some(level) = host.level(host.dimension()) else { return };
            vault::controller_tick(host, level, p, &mut fields.nbt, &mut fields.data);
        });
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in ["tier", "active", "guide", "legacy", "custom", "colours", "target", "fill", "stabs", "ok_structure", "ok_stabs", "needs_large"] {
            if let Some(v) = event.entity.nbt().get(&j(key)) {
                tag.insert(j(key), v.clone());
            }
        }
        Some(tag)
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        // The controller goes: its shell and stabilizers are released on the next server tick (Q6: nothing is kept).
        let p = pos([event.pos.x, event.pos.y, event.pos.z]);
        let nbt = event.entity.nbt().clone();
        with_state(|s| s.removed_controllers.push((p, nbt)));
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        screens::render_vault(host, event);
    }

    fn block_entity_render_bounding_box(&self, _host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        screens::vault_bounds(event);
    }
}

// ---- Formed blocks -----------------------------------------------------------------------------------------------

fn formed_owner(host: &dyn Host, level: LevelRef, p: Pos) -> Option<(String, Pos)> {
    let d = host.block_entity(level, arr(p))?.data(host)?;
    Some((get_s(&d, "kind"), get_pos(&d, "owner")?))
}

#[mod_api::sunrise_part]
impl BlockPart for Formed {
    /// Right-clicking a formed block acts on its controller: vault screen, pylon mode, large stabilizer's vault.
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        formed_use(host, event.click.player, pos(event.click.pos), false)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let player = host.player(event.click.player)?;
        if sneaking(&*host, player) {
            return None;
        }
        formed_use(host, event.click.player, pos(event.click.pos), true)
    }
}

fn formed_use(host: &mut dyn ServerHost, player: u128, p: Pos, _item: bool) -> Option<InteractionResult> {
    let level = host.player(player)?.level(&*host)?;
    let (kind, owner) = formed_owner(&*host, level, p)?;
    match kind.as_str() {
        "vault" => open_vault(host, player, level, owner),
        "stabilizer" => stabilizer_use(host, player, level, owner),
        "pylon" => {
            let mode = level.block_property(&*host, arr(owner), "mode").unwrap_or_else(|| "output".into());
            let next = if mode == "output" { "input" } else { "output" };
            set_prop(host, arr(owner), "mode", next);
            Some(InteractionResult::SuccessServer)
        }
        _ => None,
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Formed {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let p = pos([event.pos.x, event.pos.y, event.pos.z]);
        if with_state(|s| s.quiet.contains(&p)) {
            return;
        }
        let nbt = event.entity.nbt().clone();
        vault::formed_removed(p, &nbt);
        // A broken formed block gives back the block it stands for.
        if let Some(stack) = vault::formed_drop_level(&*level, &nbt) {
            let _ = event.effects.drop_slot(Some(stack));
        }
    }

    // No `block_entity_submit`: formed blocks draw nothing of their own (their structure does), so the type does
    // not listen for it and costs no render call per frame (perf budget).
}

// ---- Stabilizers -------------------------------------------------------------------------------------------------

fn stabilizer_use(host: &mut dyn ServerHost, player: u128, level: LevelRef, p: Pos) -> Option<InteractionResult> {
    match vault::stabilizer_vault(&*host, level, p) {
        Some(v) => open_vault(host, player, level, v),
        None => {
            let pl = host.player(player)?;
            let _ = pl.tell(host, red(tr("msg.sunnyevolution.vault.no_vault")));
            Some(InteractionResult::SuccessServer)
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Stabilizer {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let level = host.player(event.click.player)?.level(&*host)?;
        stabilizer_use(host, event.click.player, level, pos(event.click.pos))
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else { return };
        vault::stabilizer_placed(host, level, pos(event.pos));
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Stabilizer {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let p = pos([event.pos.x, event.pos.y, event.pos.z]);
        if with_state(|s| s.quiet.contains(&p)) {
            return;
        }
        let large = level.state_string(event.state).is_some_and(|s| s.contains("large=true"));
        vault::stabilizer_removed(p, event.entity.nbt(), large);
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        screens::render_stabilizer(host, event);
    }
}

// ---- Pylons ------------------------------------------------------------------------------------------------------

#[mod_api::sunrise_part]
impl BlockPart for Pylon {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let player = host.player(event.click.player)?;
        let level = player.level(&*host)?;
        let cycle = sneaking(&*host, player);
        let p = pos(event.click.pos);
        let e = host.block_entity(level, arr(p))?;
        let mut nbt = e.data(&*host)?;
        vault::pylon_validate(host, level, p, &mut nbt, cycle);
        // The client draws the link beam (violet orbs to the vault) each time this counter moves.
        if get_pos(&nbt, "vault").is_some() {
            let n = get_i(&nbt, "link", 0).wrapping_add(1);
            set_i(&mut nbt, "link", n);
        }
        let _ = e.replace_data(host, nbt);
        sync_at(host, arr(p));
        Some(InteractionResult::SuccessServer)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let key = [event.pos.x, event.pos.y, event.pos.z];
        event.output = with_state(|s| s.comparator.iter().find(|((_, p), _)| arr(*p) == key).map(|(_, v)| *v)).unwrap_or(0);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Pylon {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): checked once, no glass and no vault, so between the 40-tick checks the tick does
        // nothing.
        let unlinked = event.subject.with_view(|v| {
            let n = v.nbt();
            n.contains_key(&j("checked")) && crate::logic::Dir::from_name(&get_s(n, "glass")).is_none() && get_pos(n, "vault").is_none()
        });
        if unlinked == Some(true) {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else { return };
            if level.game_time(&*host).unwrap_or(0) % 40 != 0 {
                return;
            }
        }
        tick_on_fields(&mut event.subject, |host, p, fields| {
            let Some(level) = host.level(host.dimension()) else { return };
            vault::pylon_tick(host, level, p, &mut fields.nbt);
        });
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt().clone())
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let p = pos([event.pos.x, event.pos.y, event.pos.z]);
        // Its glass goes back to plain glass.
        if let Some(d) = crate::logic::Dir::from_name(&get_s(event.entity.nbt(), "glass")) {
            with_state(|s| s.glass_revert.push(p.offset(d)));
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        screens::render_pylon(host, event);
    }
}

/// Server tick: deferred structure changes.
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    // Before anything else: the sleeping block entities a load or a refused write left to wake.
    sleep::server_tick(host);
    let removed = with_state(|s| std::mem::take(&mut s.removed_controllers));
    if !removed.is_empty() {
        for level in all_levels(&*host) {
            for (c, nbt) in &removed {
                if vault::block_id(&*host, level, *c).as_deref() != Some(vault::CONTROLLER) {
                    vault::controller_removed(host, level, *c, nbt);
                }
            }
        }
    }
    vault::run_pending(host);
    reactor::server_tick(host);
    displacer::server_tick(host);
    displacer_portal::server_tick(host);
    warden::server_tick(host);
    chest::server_tick(host);
    devices::server_tick(host);
}

#[cfg(test)]
mod tests {
    use crate::logic::config::Config;

    /// The config file written on first start parses with no errors to exactly the spec defaults (12-config.md),
    /// enchantability included.
    #[test]
    fn default_config_file_is_the_spec_defaults() {
        let (parsed, errors) = Config::parse(super::DEFAULT_CONFIG);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(parsed, Config::default());
        assert_eq!(parsed.enchantability, [12, 15, 25, 35]);
    }
}
