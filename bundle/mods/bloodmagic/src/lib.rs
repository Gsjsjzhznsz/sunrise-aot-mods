//! Blood Magic: Alchemical Wizardry (WayofTime, CC BY 4.0) for Sunrise, milestone 1: the Blood Altar (its six
//! tiers, runes, crafting, LP storage, charging and comparator output), the Sacrificial Dagger and self-sacrifice,
//! the Soul Network (each player's LP, kept by the world so it fills while they are offline), the five blood orbs
//! and binding, and the first sigils (Divination, Water, Lava, Void, Green Grove). A port of the 1.20.1 branch,
//! class by class, against Hooks and Parts only.
//!
//! - `altar.rs`: BloodAltar's state and maths; `tiers.rs`: AltarTier, its components and the rune types;
//!   `altar_block.rs`: BlockAltar and TileAltar in the world.
//! - `network.rs`: SoulNetwork and BMWorldSavedData; `orbs.rs`: the orbs, IngredientBloodOrb and binding.
//! - `dagger.rs`: ItemSacrificialDagger; `sigils.rs`: the sigils.
//! - `array.rs` (milestone 2): Arcane Ashes and the alchemy array, its crafting and its circle.
//! - `ritual.rs` (milestone 3): ritual stones, inscription tools, activation crystals, the Master Ritual Stone and
//!   the first rituals.
//! - `will.rs` and `forge.rs` (milestone 3): demon will (souls, tartaric gems, the Soul Snare) and the Hellfire Forge.
//! - `incense.rs` (milestone 2): the Incense Altar, path blocks, tranquility and the held sacrifice.
//! - `table.rs` (milestone 2): the Alchemy Table, its two blocks, recipes, side settings, menu and screen.
//! - `assets/`, `data/`: written from the Java mod's resources by `tools/make_fork_content.py`.

mod altar;
mod xptome;
mod hud;
mod flask;
mod tau;
mod charges;
mod anoint;
mod anoint_flasks;
mod arc;
mod altar_block;
mod array;
mod aura;
mod crystal;
mod teleposer;
mod bloodlight;
mod dagger;
mod effects;
mod forge;
mod gauge;
mod holding;
mod incense;
mod living;
#[rustfmt::skip]
mod living_data;
mod network;
mod orbs;
mod ritual;
mod routing;
mod sigils;
mod spectral;
mod table;
mod sentient;
mod tiers;
mod util;
mod will;

use crate::util::*;
use mod_api::*;
use std::sync::OnceLock;

/// Keys looked up at registration.
pub(crate) struct Keys {
    pub dust: ParticleKey,
    pub large_smoke: ParticleKey,
    pub flame: ParticleKey,
    pub smoke: ParticleKey,
    pub explosion: ParticleKey,
    pub witch: ParticleKey,
    pub haste: EffectKey,
    pub speed: EffectKey,
    pub poison: EffectKey,
    pub nausea: EffectKey,
    pub regeneration: EffectKey,
    pub fire_resistance: EffectKey,
    pub soul_snare: EffectKey,
    pub happy_villager: ParticleKey,
    pub logs: TagKey<BlockKey>,
    pub leaves: TagKey<BlockKey>,
    pub ores: TagKey<ItemKey>,
    pub cactus: TagKey<BlockKey>,
    pub sugar_cane: TagKey<BlockKey>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

pub(crate) fn keys() -> Option<&'static Keys> {
    KEYS.get()
}

/// The overworld attachment that keeps the networks (BMWorldSavedData's "BloodMagic-SoulNetworks").
static NETWORK_DATA: OnceLock<AttachmentKey<Compound>> = OnceLock::new();

const NETWORK_CODEC: AttachmentCodec<Compound> = AttachmentCodec {
    encode: |c, _| Ok(Some(c.clone())),
    decode: |c, _| Ok(c.clone()),
};

#[derive(Default)]
struct Mod;

/// BlockAltar and TileAltar.
struct AltarPart;
/// The rune blocks' items (BlockBloodRune.appendHoverText).
struct RuneItem;
/// ItemBloodOrb.
struct OrbItem(orbs::Orb);
/// ItemSacrificialDagger.
struct DaggerItem;
/// The sigils.
struct SigilItem(sigils::Sigil, i32);
/// BlockAlchemyArray and TileAlchemyArray.
struct ArrayPart;
/// ItemArcaneAshes.
struct AshesItem;
/// BlockAlchemyTable and TileAlchemyTable.
struct TablePart;
/// ItemBlockAlchemyTable.
struct TableItem;
/// ContainerAlchemyTable.
struct TableMenu;
/// BlockIncenseAltar and TileIncenseAltar.
struct IncensePart;
/// ItemDaggerOfSacrifice.
struct SacrificeDaggerItem;
/// BlockMasterRitualStone and TileMasterRitualStone.
struct MasterStonePart;
/// ItemInscriptionTool.
struct InscriptionTool(ritual::Rune);
/// ItemRitualDiviner (the dusk one when true).
struct DivinerItem(bool);
/// ItemMonsterSoul and ItemSoulGem.
struct WillItem;
/// BlockSoulForge and TileSoulForge.
struct ForgePart;
/// ContainerSoulForge.
struct ForgeMenu;
/// BlockDemonCrucible and TileDemonCrucible.
struct CruciblePart;
/// BlockDemonCrystal and TileDemonCrystal (all five clusters).
struct ClusterPart;
/// A cluster's block item (BlockDemonCrystal.getStateForPlacement).
struct ClusterItem(will::WillType);
/// TileDemonCrystallizer.
struct CrystallizerPart;
/// TileDemonPylon.
struct PylonPart;
/// BlockTeleposer and TileTeleposer.
struct TeleposerPart;
/// ContainerTeleposer.
struct TeleposerMenu;
/// ItemTeleposerFocus.
struct FocusItem;
/// ItemSentientSword, ItemSentientAxe, ItemSentientPickaxe, ItemSentientShovel and ItemSentientScythe.
struct SentientItem(sentient::Tool);
/// ItemDemonWillGauge.
struct GaugeItem;
/// ItemLivingArmor.
struct LivingItem;
/// BlockRoutingNode and TileRoutingNode's kinds, and TileMasterRoutingNode.
struct RoutingPart(routing::Kind);
/// ContainerItemRoutingNode, ContainerMasterRoutingNode and ContainerFilter.
struct RoutingMenu;
/// ItemNodeRouter.
struct RouterItem;
/// ItemStandardFilter.
struct FilterItem;
/// ItemSigilHolding.
struct HoldingItem;
/// ContainerHolding.
struct HoldingMenu;
/// SigilHoldingPacket.
struct HoldingPayload;
/// The filter screen's buttons.
struct FilterPayload;
/// BlockSpectral and TileSpectral.
struct SpectralPart;
/// ItemRitualReader (the Ritual Tinkerer).
struct TinkererItem;
/// PotionSoftFall, PotionFireFuse and PotionSacrificialLamb (their ticks run in the entity's: see `effects.rs`).
struct TickingEffect;
/// BlockBloodLight.
struct BloodLightPart;
/// BlockAlchemicalReactionChamber / TileAlchemicalReactionChamber.
struct ArcPart;
/// ContainerAlchemicalReactionChamber's slot rules.
struct ArcMenu;
/// ItemARCToolBase's tooltip.
struct ArcToolItem;
/// ItemAnointmentProvider / ItemBowAnointmentProvider.
struct AnointItem;
/// An anointed tool's tooltip (AnointmentHolder.appendAnointmentTooltip).
struct AnointedTool;
/// The explosive charges.
struct ChargePart;
/// BlockTau (weak or strong).
struct TauPart(bool);
/// ItemAlchemyFlask and its splash and lingering forms.
struct FlaskItem;
/// ItemLivingTome.
struct TomeItem;
/// ItemExperienceBook.
struct XpTomeItem;
/// ItemLivingTomeScrap's tooltip.
struct ScrapItem;
/// BlockPillarCap: FACING is the clicked face.
struct PillarCapPart(&'static str);

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The altar recipes (RecipeBloodAltar), read with `recipes_of_type`.
        r.register_recipe_type("bloodmagic:altar");
        r.register_raw_recipe_serializer("bloodmagic:altar", "bloodmagic:altar");

        let altar = r.block_entity_type("altar").blocks(&["altar"]).build();
        r.block_entity_part(&altar, AltarPart).expect("bloodmagic:altar is a native block entity type");
        // TileAltar's fluid capability (VariableSizeFluidHandler), before the game's.
        r.block_entity_capability_before_game(&FLUIDS, &altar, |_, at, _, _, offer| offer.offer(|| Box::new(altar_block::AltarFluids(at))));
        let altar_block = r.block_key(altar_block::ALTAR);
        // TileInventory(1): one slot, reached from every side (hoppers put in and take out, as InvWrapper does).
        r.block_container(
            &altar_block,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![0],
                insert_rules: Vec::new(),
                menu: None,
            },
        );

        // The alchemy array: its recipes (RecipeAlchemyArray), its block entity and its two slots (TileInventory(2),
        // reached from every side as the altar's).
        r.register_recipe_type("bloodmagic:array");
        r.register_raw_recipe_serializer("bloodmagic:array", "bloodmagic:array");
        let array = r.block_entity_type("alchemyarray").blocks(&["alchemyarray"]).build();
        r.block_entity_part(&array, ArrayPart).expect("bloodmagic:alchemyarray is a native block entity type");
        let array_block = r.block_key(array::ARRAY);
        r.block_container(
            &array_block,
            ModContainer {
                slots: 2,
                faces: std::array::from_fn(|_| vec![0, 1]),
                inputs: vec![0, 1],
                outputs: vec![0, 1],
                insert_rules: Vec::new(),
                menu: None,
            },
        );
        let ashes = r.item_key("bloodmagic:arcaneashes");
        r.item_part(ashes, AshesItem);

        // The Alchemy Table: its recipes (RecipeAlchemyTable), its block entity on both halves (only the visible one
        // ticks), its eight slots with their menu and screen, and its side settings for hoppers and pipes.
        r.register_recipe_type("bloodmagic:alchemytable");
        r.register_raw_recipe_serializer("bloodmagic:alchemytable", "bloodmagic:alchemytable");
        let table = r
            .block_entity_type("alchemytable")
            .blocks(&["alchemytable"])
            .ticker_when(|blocks, state, _side| state.property(blocks, "invisible") == Ok(Some("false")))
            .build();
        r.block_entity_part(&table, TablePart).expect("bloodmagic:alchemytable is a native block entity type");
        let table_block = r.block_key(table::TABLE);
        r.block_container(
            &table_block,
            ModContainer {
                slots: table::SLOTS,
                faces: std::array::from_fn(|_| (0..table::SLOTS).collect()),
                inputs: (0..table::OUTPUT_SLOT).collect(),
                outputs: vec![table::OUTPUT_SLOT],
                insert_rules: Vec::new(),
                menu: Some(table::MENU.into()),
            },
        );
        r.block_entity_capability_before_game(&ITEMS, &table, |_, at, _, _, offer| offer.offer(|| Box::new(table::TableItems(at))));
        r.menu_part(table::MENU, TableMenu);
        let _ = r.register_menu_screen(table::MENU, std::sync::Arc::new(table::screen));
        let table_item = r.item_key(table::TABLE);
        r.item_part(table_item, TableItem);

        for (id, _, _) in tiers::RUNE_BLOCKS {
            let key = r.item_key(id);
            r.item_part(key, RuneItem);
        }
        for orb in orbs::ORBS {
            let key = r.item_key(orb.id);
            r.item_part(key, OrbItem(orb));
        }
        // Demon will: souls and gems; the Hellfire Forge with its recipes, menu and screen.
        for id in will::SOULS.iter().map(|(id, _)| *id).chain(will::GEMS.iter().map(|(id, _, _)| *id)) {
            let key = r.item_key(id);
            r.item_part(key, WillItem);
        }
        r.register_recipe_type("bloodmagic:soulforge");
        r.register_raw_recipe_serializer("bloodmagic:soulforge", "bloodmagic:soulforge");
        let forge = r.block_entity_type("soulforge").blocks(&["soulforge"]).build();
        r.block_entity_part(&forge, ForgePart).expect("bloodmagic:soulforge is a native block entity type");
        let forge_block = r.block_key(forge::FORGE);
        r.block_container(
            &forge_block,
            ModContainer {
                slots: forge::SLOTS,
                faces: std::array::from_fn(|_| (0..forge::SLOTS).collect()),
                inputs: (0..forge::OUTPUT_SLOT).collect(),
                outputs: (0..forge::SLOTS).collect(),
                insert_rules: Vec::new(),
                menu: Some(forge::MENU.into()),
            },
        );
        r.menu_part(forge::MENU, ForgeMenu);
        // The Alchemical Reaction Chamber: its recipes (RecipeARC), block entity, nine slots, two tanks and menu.
        r.register_recipe_type("bloodmagic:arc");
        r.register_raw_recipe_serializer("bloodmagic:arc", "bloodmagic:arc");
        arc::register_tags(r);
        let arc_type = r.block_entity_type("alchemicalreactionchamber").blocks(&["alchemicalreactionchamber"]).build();
        r.block_entity_part(&arc_type, ArcPart).expect("bloodmagic:alchemicalreactionchamber is a native block entity type");
        r.block_entity_capability_before_game(&FLUIDS, &arc_type, |_, at, _, _, offer| offer.offer(|| Box::new(arc::ArcFluids(at))));
        let arc_block = r.block_key(arc::ARC);
        r.block_container(
            &arc_block,
            ModContainer {
                slots: arc::SLOTS,
                faces: [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East]
                    .map(arc::face_slots),
                inputs: vec![arc::TOOL_SLOT, arc::INPUT_SLOT, arc::INPUT_BUCKET_SLOT, arc::OUTPUT_BUCKET_SLOT],
                outputs: (arc::OUTPUT_SLOT..arc::OUTPUT_SLOT + arc::NUM_OUTPUTS).collect(),
                insert_rules: Vec::new(),
                menu: Some(arc::MENU.into()),
            },
        );
        r.menu_part(arc::MENU, ArcMenu);
        // The explosive charges: one block entity type for all nine.
        charges::register_tags(r);
        let charge_names: Vec<&str> = charges::CHARGES.iter().map(|(id, _)| id.trim_start_matches("bloodmagic:")).collect();
        let charge_type = r.block_entity_type("explosive_charge").blocks(&charge_names).build();
        r.block_entity_part(&charge_type, ChargePart).expect("bloodmagic:explosive_charge is a native block entity type");
        // The Weak and Strong Tau.
        for (id, strong) in [(tau::WEAK, false), (tau::STRONG, true)] {
            let key = r.block_key(id);
            r.block_part(key, TauPart(strong));
        }
        // RecipeLivingDowngrade: the Penance ritual's key items (read by `ritual.rs`).
        r.register_recipe_type("bloodmagic:livingdowngrade");
        r.register_raw_recipe_serializer("bloodmagic:livingdowngrade", "bloodmagic:livingdowngrade");
        // Alchemy flasks and their table recipes.
        for t in flask::TYPES {
            r.register_recipe_type(t);
            r.register_raw_recipe_serializer(t, t);
        }
        for id in flask::FLASKS {
            let key = r.item_key(id);
            r.item_part(key, FlaskItem);
        }
        // The Tome of Peritia.
        let xp_tome = r.item_key(xptome::TOME);
        r.item_part(xp_tome, XpTomeItem);
        // The Living Armour upgrade tome.
        let tome = r.item_key("bloodmagic:upgradetome");
        r.item_part(tome, TomeItem);
        let scraps = r.item_key("bloodmagic:upgradescraps");
        r.item_part(scraps, ScrapItem);
        // Anointments: the flasks, and the holder's tooltip on every tool and bow.
        anoint::register_tags(r);
        for (name, ..) in anoint::PROVIDERS {
            let key = r.item_key(&format!("bloodmagic:{name}"));
            r.item_part(key, AnointItem);
        }
        for tag in anoint::TOOL_TAG_IDS.iter().chain(anoint::BOW_TAG_IDS.iter()) {
            r.item_part_tag(tag, AnointedTool);
        }
        for id in [
            "bloodmagic:explosivepowder",
            "bloodmagic:primitive_explosive_cell",
            "bloodmagic:hellforged_explosive_cell",
            "bloodmagic:resonator",
            "bloodmagic:primitive_crystalline_resonator",
            "bloodmagic:hellforged_resonator",
            "bloodmagic:basiccuttingfluid",
            "bloodmagic:intermediatecuttingfluid",
            "bloodmagic:advancedcuttingfluid",
            "bloodmagic:furnacecell_primitive",
            "bloodmagic:primitive_hydration_cell",
            "bloodmagic:sanguinereverter",
        ] {
            let key = r.item_key(id);
            r.item_part(key, ArcToolItem);
        }
        // The chunks' will aura and the Demon Crucible.
        aura::register(r);
        let crucible = r.block_entity_type("demoncrucible").blocks(&["demoncrucible"]).build();
        r.block_entity_part(&crucible, CruciblePart).expect("bloodmagic:demoncrucible is a native block entity type");
        let crucible_block = r.block_key(aura::CRUCIBLE);
        // The crystals, the crystallizer and the pylon.
        let cluster_names: Vec<&str> = crystal::CLUSTERS.iter().map(|c| c.0.trim_start_matches("bloodmagic:")).collect();
        let clusters = r.block_entity_type("demoncrystal").blocks(&cluster_names).build();
        r.block_entity_part(&clusters, ClusterPart).expect("bloodmagic:demoncrystal is a native block entity type");
        for (id, kind, _) in crystal::CLUSTERS {
            let item = r.item_key(id);
            r.item_part(item, ClusterItem(kind));
        }
        let crystallizer = r.block_entity_type("demoncrystallizer").blocks(&["demoncrystallizer"]).build();
        r.block_entity_part(&crystallizer, CrystallizerPart).expect("bloodmagic:demoncrystallizer is a native block entity type");
        let pylon = r.block_entity_type("demonpylon").blocks(&["demonpylon"]).build();
        r.block_entity_part(&pylon, PylonPart).expect("bloodmagic:demonpylon is a native block entity type");
        // The sentient tools.
        for (key, tool) in sentient::register(r) {
            r.item_part(key, SentientItem(tool));
        }
        // The will gauge.
        gauge::register(r);
        let gauge_item = r.item_key(gauge::GAUGE);
        r.item_part(gauge_item, GaugeItem);
        let tinkerer = r.item_key("bloodmagic:ritualtinkerer");
        r.item_part(tinkerer, TinkererItem);
        for key in effects::register(r) {
            let _ = r.mob_effect_part(&key, TickingEffect);
        }
        // The Blood Light.
        bloodlight::register(r);
        ritual::register_tags(r);
        // Item routing: the nodes (their block entities, filter slots and menus), the master, the router, the filter.
        for (name, kind, slots) in [
            ("itemroutingnode", routing::Kind::Relay, 1usize),
            ("inputroutingnode", routing::Kind::Input, 6),
            ("outputroutingnode", routing::Kind::Output, 6),
            ("masterroutingnode", routing::Kind::Master, 2),
        ] {
            let ty = r.block_entity_type(name).blocks(&[name]).build();
            r.block_entity_part(&ty, RoutingPart(kind)).expect("a routing node is a native block entity type");
            let block = r.block_key(&format!("bloodmagic:{name}"));
            let menu = match kind {
                routing::Kind::Master => Some(routing::MASTER_MENU.into()),
                routing::Kind::Input | routing::Kind::Output => Some(routing::NODE_MENU.into()),
                routing::Kind::Relay => None,
            };
            r.block_container(
                &block,
                ModContainer { slots, faces: std::array::from_fn(|_| Vec::new()), inputs: Vec::new(), outputs: Vec::new(), insert_rules: Vec::new(), menu },
            );
        }
        for menu in [routing::NODE_MENU, routing::MASTER_MENU, routing::FILTER_MENU] {
            r.menu_part(menu, RoutingMenu);
            let _ = r.register_menu_screen(menu, std::sync::Arc::new(routing::screen));
        }
        let router = r.item_key(routing::ROUTER);
        r.item_part(router, RouterItem);
        for id in routing::FILTERS {
            let filter = r.item_key(id);
            r.item_part(filter, FilterItem);
        }
        // Living Armour.
        for key in living::register(r) {
            r.item_part(key, LivingItem);
        }
        // The Sigil of Holding: its item, menu and screen, keys and packet.
        let holding_item = r.item_key(holding::HOLDING);
        r.item_part(holding_item, HoldingItem);
        r.menu_part(holding::MENU, HoldingMenu);
        let _ = r.register_menu_screen(holding::MENU, std::sync::Arc::new(holding::screen));
        for (id, label) in holding::KEYS {
            r.register_key_mapping(
                KeyRegistration::new(id, "key.keyboard.unknown").label(label).category("key.bloodmagic.category").context(KeyConflictContext::InGame),
            );
        }
        {
            let mut payloads = r.payload_handlers();
            let mut reg = payloads.registrar("1");
            reg.play_to_server(PayloadId(holding::CHANNEL.into()), std::sync::Arc::new(HoldingPayload));
            reg.play_to_server(PayloadId(routing::FILTER_CHANNEL.into()), std::sync::Arc::new(FilterPayload));
        }
        // The Sigil of Suppression's spectral block.
        let spectral = r.block_entity_type("spectral").blocks(&["spectral"]).build();
        r.block_entity_part(&spectral, SpectralPart).expect("bloodmagic:spectral is a native block entity type");
        let light = r.block_key(bloodlight::LIGHT);
        r.block_part(light, BloodLightPart);
        for id in PILLAR_CAPS {
            let cap = r.block_key(id);
            r.block_part(cap, PillarCapPart(id));
        }
        // The Teleposer, its menu and the foci.
        teleposer::register(r);
        let teleposer_type = r.block_entity_type("teleposer").blocks(&["teleposer"]).build();
        r.block_entity_part(&teleposer_type, TeleposerPart).expect("bloodmagic:teleposer is a native block entity type");
        let teleposer_block = r.block_key(teleposer::TELEPOSER);
        r.block_container(
            &teleposer_block,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![0],
                insert_rules: Vec::new(),
                menu: Some(teleposer::MENU.into()),
            },
        );
        r.menu_part(teleposer::MENU, TeleposerMenu);
        let _ = r.register_menu_screen(teleposer::MENU, std::sync::Arc::new(teleposer::screen));
        for (id, _) in teleposer::FOCI {
            let key = r.item_key(id);
            r.item_part(key, FocusItem);
        }
        r.block_container(
            &crucible_block,
            ModContainer { slots: 1, faces: std::array::from_fn(|_| vec![0]), inputs: vec![0], outputs: vec![0], insert_rules: Vec::new(), menu: None },
        );
        let _ = r.register_menu_screen(forge::MENU, std::sync::Arc::new(forge::screen));
        let _ = r.register_menu_screen(arc::MENU, std::sync::Arc::new(arc::screen));

        // Rituals: the Master Ritual Stone's block entity, the inscription tools.
        let master = r.block_entity_type("masterritualstone").blocks(&["masterritualstone"]).build();
        r.block_entity_part(&master, MasterStonePart).expect("bloodmagic:masterritualstone is a native block entity type");
        for (id, dusk) in ritual::DIVINERS {
            let key = r.item_key(id);
            r.item_part(key, DivinerItem(dusk));
        }
        for (id, rune) in ritual::TOOLS {
            let key = r.item_key(id);
            r.item_part(key, InscriptionTool(rune));
        }

        // The Incense Altar and the player's incense; the Dagger of Sacrifice.
        incense::register(r);
        let incense_altar = r.block_entity_type("incensealtar").blocks(&["incensealtar"]).build();
        r.block_entity_part(&incense_altar, IncensePart).expect("bloodmagic:incensealtar is a native block entity type");
        let sacrifice = r.item_key("bloodmagic:daggerofsacrifice");
        r.item_part(sacrifice, SacrificeDaggerItem);

        let dagger = r.item_key("bloodmagic:sacrificialdagger");
        r.item_part(dagger, DaggerItem);
        for (id, kind, cost) in sigils::SIGILS {
            let key = r.item_key(id);
            r.item_part(key, SigilItem(kind, cost));
        }

        if let Ok(key) = r.register_attachment_type(
            AttachmentDescriptor::new("bloodmagic:soul_networks", Compound::new).serialize(NETWORK_CODEC),
        ) {
            let _ = NETWORK_DATA.set(key);
        }

        let _ = KEYS.set(Keys {
            dust: r.particle_key("minecraft:dust"),
            large_smoke: r.particle_key("minecraft:large_smoke"),
            flame: r.particle_key("minecraft:flame"),
            smoke: r.particle_key("minecraft:smoke"),
            explosion: r.particle_key("minecraft:explosion"),
            witch: r.particle_key("minecraft:witch"),
            haste: r.effect_key("minecraft:haste"),
            speed: r.effect_key("minecraft:speed"),
            poison: r.effect_key("minecraft:poison"),
            nausea: r.effect_key("minecraft:nausea"),
            regeneration: r.effect_key("minecraft:regeneration"),
            fire_resistance: r.effect_key("minecraft:fire_resistance"),
            soul_snare: r.effect_key("bloodmagic:soulsnare"),
            happy_villager: r.particle_key("minecraft:happy_villager"),
            logs: r.tag_key("minecraft:logs").typed::<BlockKey>(),
            leaves: r.tag_key("minecraft:leaves").typed::<BlockKey>(),
            ores: r.tag_key("c:ores").typed::<ItemKey>(),
            cactus: r.tag_key("sunrise:class/cactus").typed::<BlockKey>(),
            sugar_cane: r.tag_key("sunrise:class/sugar_cane").typed::<BlockKey>(),
        });
    }

    /// IngredientBloodOrb (`bloodmagic:bloodorb`, `orb_tier`): any blood orb of that tier or higher.
    fn ingredient(&self, _context: &dyn DataLoadContext, event: &mut IngredientEvent<'_>) -> Option<IngredientDefinition> {
        // Forge's partial_nbt on a water bottle (`{Potion:"minecraft:water"}`): a potion whose contents are water.
        if event.kind == "bloodmagic:water_bottle" {
            return Some(IngredientDefinition::new(vec!["minecraft:potion".to_owned()], |_, stack| {
                match stack.stored_component("minecraft:potion_contents") {
                    Some(Tag::String(p)) => p.to_string().is_ok_and(|p| p == "minecraft:water"),
                    Some(Tag::Compound(c)) => matches!(c.get(&java("potion")), Some(Tag::String(p)) if p.to_string().is_ok_and(|p| p == "minecraft:water")),
                    _ => false,
                }
            }));
        }
        if event.kind != "bloodmagic:bloodorb" {
            return None;
        }
        let tier = match event.data.get(&java("orb_tier"))? {
            Tag::Byte(n) => i32::from(*n),
            Tag::Short(n) => i32::from(*n),
            Tag::Int(n) => *n,
            Tag::Long(n) => *n as i32,
            _ => return None,
        };
        Some(IngredientDefinition::new(orbs::orbs_down_to(tier), |_, _| true))
    }

    /// The item models' `bloodmagic:active` (ItemSigilToggleable's `activated`) and `bloodmagic:incense` (the
    /// dagger under incense, which needs the Incense Altar: never yet).
    /// The will gauge's HUD element (ElementDemonAura).
    fn register_gui_layers(&self, _context: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.register(
            "bloodmagic:demon_will_aura".to_owned(),
            GuiLayerPlacement::AboveAll,
            Box::new(|host, draw| gauge::hud(host, draw)),
        );
        event.layers.register("bloodmagic:hud".to_owned(), GuiLayerPlacement::AboveAll, Box::new(|host, draw| hud::draw(host, draw)));
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        gauge::client_tick(host);
        hud::client_tick(host);
        effects::client_tick(host);
        holding::client_tick(host);
        routing::filter_client_tick(host);
    }

    /// ClientEvents.onMouseEvent: a sneaking scroll cycles the held Sigil of Holding.
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if holding::scrolled(host, event.scroll[1]) { Flow::Cancel } else { Flow::Continue }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        if let HostSide::Server(host) = host
            && let Some(player) = event.player.entity().uuid(host)
        {
            holding::player_tick(host, player);
            routing::filter_player_tick(host, player);
            living::player_tick(host, player);
            anoint::player_tick(host, player);
        }
    }

    /// GenericHandler.onLivingHurt: Living Armour's protections, and the damage left trains them.
    fn living_incoming_damage(&self, _level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        // The attacker's anointments (melee damage, holy water) first, as GenericHandler adds them to the hurt.
        if let Some(weapon) = event.weapon.and_then(|w| w.project()) {
            let extra = anoint::extra_damage(&anoint::read(&weapon), event.kind);
            if extra > 0.0 {
                let damage = event.container.new_damage() + extra as f32;
                let _ = event.container.set_new_damage(damage);
            }
        }
        if let Ok(entity) = u32::try_from(event.entity)
            && let Some(damage) = living::hurt(entity, event.source.damage_type, event.container.new_damage())
        {
            let _ = event.container.set_new_damage(damage);
        }
        // Obsidian Cloak.
        if let Ok(entity) = u32::try_from(event.entity)
            && let Some(damage) = effects::cloak(entity, event.source.damage_type, event.container.new_damage())
        {
            let _ = event.container.set_new_damage(damage);
        }
        Flow::Continue
    }

    /// onLivingFall: Heavy Heart and Bounce.
    fn living_fall(&self, _context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        if effects::fall(event.entity, &mut event.distance, &mut event.multiplier) { Flow::Cancel } else { Flow::Continue }
    }

    /// Spectral Sight's outlines.
    fn entity_outline(&self, host: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        if event.outline.is_none() && effects::spectral(host, event.entity_id) {
            *event.outline = Some(0xFF_FFFF);
        }
    }

    /// Passivity: the mob takes no target.
    fn living_change_target(&self, _host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
        if event.new_target.is_some() && effects::passive(event.mob.entity().id()) {
            *event.new_target = None;
        }
        Flow::Continue
    }

    /// GenericHandler.onHeal: slow heal, and the heal trains health.
    fn living_heal(&self, _context: &dyn LoopContext, event: &mut LivingHealEvent) -> Flow {
        if let Some(amount) = living::heal(event.entity, event.amount) {
            event.amount = amount;
        }
        Flow::Continue
    }

    /// GenericHandler.onJump: the jump trains jump.
    fn living_jump(&self, _context: &dyn LoopContext, event: &mut LivingJumpEvent<'_>) {
        living::jumped(event.entity);
    }

    /// GenericHandler.onBreakBlock: digging; and a routing node broken leaves its network.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        if let Some(level) = host.players().acting_player().and_then(|p| p.level(&*host)) {
            routing::removed(host, level, event.pos);
        }
        if let Some(player) = host.players().acting_player().and_then(|p| p.entity().uuid(host)) {
            living::broke(host, player);
            anoint::broke(host, player, event.exp_to_drop);
        }
        Flow::Continue
    }

    /// FortuneModifier: the Fortune anointment's level added to the tool's Fortune.
    fn enchanted_block_loot(&self, _level: &dyn LevelHost, event: &mut EnchantedBlockLootEvent<'_>) {
        event.level += anoint::extra_level(event.tool, &event.enchantment.to_string());
    }

    /// LootingLevelEvent: the Looting anointment's level added.
    fn enchanted_entity_loot(&self, host: &mut dyn ServerHost, event: &mut EnchantedEntityLootEvent<'_>) {
        if event.enchantment.to_string() != "minecraft:looting" {
            return;
        }
        let Some(attacker) = event.attacker else { return };
        let Some(player) = attacker.uuid(host) else { return };
        if host.player(player).is_none() {
            return;
        }
        let held = orbs::held(host, player, Hand::Main);
        event.level += anoint::extra_level(held.as_ref(), "minecraft:looting");
    }

    /// SilkTouchModifier, SmeltingModifier and VoidingModifier on a block broken with an anointed tool.
    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_, '_>) {
        let (Some(tool), Some((_, state))) = (event.context.tool, event.context.block) else { return };
        if anoint::read(tool).is_empty() {
            return;
        }
        let mut drops: Vec<ItemStack> = event.drops.iter().collect();
        anoint::block_drops(&*host, tool, state, &mut drops);
        event.drops.clear();
        for d in drops {
            let _ = event.drops.push(d);
        }
    }

    /// ItemAlchemyFlask.finishUsingItem: the flask stays, a drink taken (not in creative).
    fn living_entity_use_item_finish(&self, host: HostSide, event: &mut LivingEntityUseItemFinishEvent<'_>) {
        let (id, creative) = match host {
            HostSide::Server(h) => {
                let player = event.entity.and_then(|e| h.entity(e as u32)).and_then(|e| e.uuid(h)).and_then(|u| h.player(u));
                let creative = player.is_some_and(|p| p.is_creative(&*h).unwrap_or(false));
                (id_of(&*h, event.stack.item()), creative)
            }
            HostSide::Client(h) => (id_of(&*h, event.stack.item()), false),
        };
        if id == flask::FLASK {
            *event.result = Some(flask::drunk(event.stack, creative));
        }
    }

    /// onEntityUseTick: Quick Draw.
    fn living_entity_use_item_tick(&self, _host: HostSide, event: &mut LivingEntityUseItemTickEvent<'_>) -> Flow {
        if let Some(entity) = event.entity {
            anoint::use_tick(entity, event.stack, &mut event.duration);
        }
        Flow::Continue
    }

    /// onEntityFinishUse: a use of the drawn bow's on-use anointments.
    fn living_entity_use_item_stop(&self, host: HostSide, event: &mut LivingEntityUseItemStopEvent<'_>) -> Flow {
        if let HostSide::Server(host) = host
            && let Some(entity) = event.entity.and_then(|e| host.entity(e as u32))
            && let Some(player) = entity.uuid(host)
            && host.player(player).is_some()
        {
            anoint::use_stop(host, player, event.hand);
        }
        Flow::Continue
    }

    /// onEntityJoin: a player's new arrow takes the bow's Power and Velocity anointments.
    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if !event.loaded_from_disk && matches!(event.kind, "minecraft:arrow" | "minecraft:spectral_arrow") {
            anoint::arrow_shot(host, event.subject);
        }
        // Storm trooper: the full-set player's arrows and thrown things go astray.
        if !event.loaded_from_disk
            && matches!(
                event.kind,
                "minecraft:arrow"
                    | "minecraft:spectral_arrow"
                    | "minecraft:snowball"
                    | "minecraft:egg"
                    | "minecraft:ender_pearl"
                    | "minecraft:splash_potion"
                    | "minecraft:lingering_potion"
                    | "minecraft:experience_bottle"
            )
            && let Some(owner) = host.projectile(event.subject).and_then(|p| p.owner(&*host))
        {
            living::storm_trooper(host, event.subject, owner.id());
        }
        Flow::Continue
    }

    /// GenericHandler.onEntityInteract: gold for a piglin trains gilded.
    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        if event.kind == "minecraft:piglin"
            && event.stack.is_some_and(|s| id_of(&*host, s.item()) == "minecraft:gold_ingot")
            && let Some(p) = host.players().acting_player()
        {
            living::piglin_gift(p.entity().id());
        }
        None
    }

    fn player_container_open(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
        if event.menu_type == routing::FILTER_MENU
            && let Some(menu) = event.menu
        {
            routing::filter_opened(host, event.player, menu);
        }
        if event.menu_type == holding::MENU
            && let Some(menu) = event.menu
        {
            holding::opened(host, event.player, menu);
        }
    }

    /// IMultiWillTool's `bloodmagic:type` (sentient tools and gems): the will type's ordinal, for a range_dispatch.
    fn register_range_select_item_model_property(
        &self,
        _context: &RegistrationContext,
        event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>,
    ) {
        let Ok(id) = Identifier::parse("bloodmagic:type") else { return };
        event.register(id, |_config| {
            Ok(|_host: &dyn ClientHost, input: &ItemModelPropertyInput<'_>| {
                let t = sentient::current_type(&util::custom_data(input.stack));
                will::TYPES.iter().position(|&k| k == t).unwrap_or(0) as f32
            })
        });
    }

    fn item_model_property(&self, _host: &dyn ClientHost, event: &mut ItemModelPropertyEvent<'_>) {
        match event.property {
            "bloodmagic:active" => event.value = sigils::activated(event.stack),
            "bloodmagic:incense" => event.value = dagger::prepared(event.stack),
            _ => {}
        }
    }

    /// GenericHandler.onInteract: binding and the network's orb tier, before the item's own use.
    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        if let Ok(entity) = u32::try_from(event.click.player_entity_id) {
            let item = match &host {
                HostSide::Server(h) => id_of(&**h, event.click.stack.item()),
                HostSide::Client(h) => id_of(&**h, event.click.stack.item()),
            };
            if living::refuses(entity, event.click.hand, &item) {
                return Flow::Cancel;
            }
        }
        if let HostSide::Server(host) = host {
            orbs::on_right_click(host, event.click.player, event.click.hand);
        }
        Flow::Continue
    }

    /// GenericHandler.onLivingDamage: Living Armour's damage dealt.
    fn living_damage_post(&self, _level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
        if let Ok(causing) = u32::try_from(event.source.causing)
            && causing != 0
        {
            living::dealt(causing, event.source.damage_type, event.container.new_damage());
            anoint::hit_by(causing);
        }
    }

    /// WillHandler.onItemPickup: souls into the player's gems.
    fn item_picked_up(&self, host: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
        will::on_pickup(host, event.player, event.item, event.can_pickup);
    }

    /// EntitySoulSnare.onHitEntity.
    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        if event.kind == "bloodmagic:soulsnare"
            && let Some(target) = event.entity
        {
            will::snare_hit(host, event.projectile, event.owner, target);
        }
        // EntityBloodLight: a light where it lands.
        if event.kind == bloodlight::ENTITY && event.entity.is_none() {
            bloodlight::impact(host, event.dimension, event.block, event.face);
        }
        Flow::Continue
    }

    /// WillHandler.onLivingDrops: the Soul Snare's will, and a sentient tool's.
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        will::snare_drops(host, event.entity, event.drops);
        if let Some(player) = event.player {
            sentient::drops(host, player, event.entity, event.kind, event.drops);
        }
        Flow::Continue
    }

    /// The sentient tools' getAttributeModifiers.
    fn item_attribute_modifier(&self, event: &mut ItemAttributeModifierEvent<'_>) {
        sentient::attribute_modifiers(&event.stack, event.modifiers);
        living::attribute_modifiers(&event.stack, event.modifiers);
    }

    /// A sentient tool's onLeftClickEntity.
    fn attack_entity(&self, host: &mut dyn ServerHost, _event: &mut AttackEntityEvent<'_>) -> Flow {
        sentient::attack(host);
        Flow::Continue
    }

    /// The sentient digging tools' getDestroySpeed.
    fn player_break_speed(&self, host: HostSide, event: &mut PlayerBreakSpeedEvent) -> Flow {
        if let HostSide::Server(host) = host {
            sentient::break_speed(host, event.player, event.pos, event.original_speed, &mut event.new_speed);
            living::break_speed(event.player, &mut event.new_speed);
        }
        Flow::Continue
    }

    /// The networks' storage: read from the overworld when it first ticks, written back after a change.
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        tau::level_tick(host, event.level);
        if host.dimension() != "minecraft:overworld" {
            return;
        }
        let Some(key) = NETWORK_DATA.get() else { return };
        let loaded = network::with_networks(|n| n.loaded);
        if !loaded {
            let saved = key.get_existing(host, Holder::Level, |v| v.cloned()).ok().flatten().unwrap_or_default();
            network::with_networks(|n| n.merge_loaded(network::Networks::read(&saved)));
        }
        let data = network::with_networks(|n| {
            let dirty = n.dirty;
            n.dirty = false;
            dirty.then(|| n.write())
        });
        if let Some(data) = data {
            let _ = key.set(host, Holder::Level, data);
        }
    }

    /// The Alchemy Table's states, for `update_shape` (which gets only a level).
    fn server_starting(&self, host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        table::cache_states(&*host);
        will::remember_items(&*host);
        crystal::remember_items(&*host);
        crystal::cache_states(&*host);
    }

    /// NetworkHelper.resetDatahandler, and the altars' in-memory state.
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        *network::NETWORKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        altar_block::forget_world();
        array::forget_world();
        ritual::forget_world();
        effects::forget_world();
        living::forget_world();
    }

    fn entity_tick_post(&self, host: HostSide, event: &mut EntityTickPostEvent<'_>) {
        if let HostSide::Server(host) = host {
            effects::entity_tick(host, event.entity);
        }
    }

    fn tags_updated(&self, _context: &dyn ReloadContext, _event: &mut TagsUpdatedEvent) {
        altar_block::forget_recipes();
        array::forget_recipes();
        table::forget_recipes();
        forge::forget_recipes();
        arc::forget_recipes();
        flask::forget_recipes();
    }
}

#[mod_api::sunrise_part]
impl BlockPart for AltarPart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(altar_block::use_with_item(host, event.click)),
            // The client predicts the altar's answer so it doesn't go on to use the item in the air.
            HostSide::Client(host) => Some(client_answer(&*host, event.click.player)),
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(altar_block::use_without_item(host, event.click)),
            HostSide::Client(host) => Some(client_answer(&*host, event.click.player)),
        }
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.output = altar_block::comparator(event.dimension.key().id(), pos);
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    /// getSignal: 15 for the tick after a craft over a redstone lamp; getDirectSignal: 0.
    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.signal = if !event.direct && altar_block::powered(event.dimension.key().id(), pos) { 15 } else { 0 };
    }
}

/// BlockAltar.use's answer as the client can tell it: FAIL when sneaking, else SUCCESS.
fn client_answer(host: &dyn ClientHost, player: u128) -> InteractionResult {
    let sneaking = host.player(player).and_then(|p| p.entity().is_shift_key_down(host)).unwrap_or(false);
    if sneaking { InteractionResult::Fail } else { InteractionResult::Success }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for AltarPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, altar_block::tick);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(altar_block::update_tag(event.entity.nbt()))
    }

    /// RenderAltar.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        altar_block::submit(host, event.entity.nbt(), event.draw);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ArrayPart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(array::use_on_array(host, event.click)),
            HostSide::Client(host) => Some(client_answer(&*host, event.click.player)),
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(array::use_on_array(host, event.click)),
            HostSide::Client(host) => Some(client_answer(&*host, event.click.player)),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ArrayPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, array::server_tick);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(array::update_tag(event.entity.nbt()))
    }

    fn block_entity_client_tick(&self, event: &mut BlockEntityClientTickEvent<'_>) {
        if let Some((pos, nbt)) = event.subject.with_view(|view| (view.position(), view.nbt().clone())) {
            array::client_tick(pos, &nbt);
        }
    }

    fn block_entity_submit(&self, _host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        array::submit(event.pos, event.entity.nbt(), event.draw);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for TablePart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(table::open(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(table::open(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let _ = level;
        table::update_shape(event.state, event.direction, event.neighbour)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for TablePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, table::server_tick);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for TableItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => table::place(host, event.player, event.hand, event.pos, event.face),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for TableMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.block == Some(table::TABLE) && (0..(table::SLOTS * 6) as i32).contains(&event.id) { Flow::Cancel } else { Flow::Continue }
    }

    /// AlchemyTableButtonPacket: a face of a slot turned on or off.
    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        event.subject.with_view(|mut view| {
            if let Some(changed) = table::menu_button(id, view.nbt()) {
                for (key, value) in changed {
                    view.set_nbt(key, Some(value));
                }
            }
        });
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu == table::MENU && event.container == MenuContainer::Main {
            event.may_place &= table::slot_may_place(host, event.slot, event.stack);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for AshesItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => array::use_ashes(host, event.player, event.hand, event.pos, event.face),
            HostSide::Client(host) => array::ashes_client_answer(&*host, event.player, event.pos, event.face),
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = sigils::gray(Text::translate("tooltip.bloodmagic.arcaneAshes", Vec::new()));
        let _ = event.lines.push((line, u32::MAX));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for RuneItem {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = sigils::gray(Text::translate("tooltip.bloodmagic.decoration.safe", Vec::new()));
        let _ = event.lines.push((line, u32::MAX));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for OrbItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        orbs::use_orb(host, event.player, event.hand, self.0)
    }

    /// getCraftingRemainingItem: the orb stays in the grid.
    fn crafting_remainder(&self, _host: &dyn Host, event: &mut CraftingRemainderEvent<'_>) {
        if let Some(mut stack) = event.stack.project()
            && stack.set_count(1).is_ok()
        {
            *event.remainder = Some(stack);
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = vec![sigils::gray(Text::translate("tooltip.bloodmagic.orb.desc", Vec::new()))];
        if event.context.advanced {
            lines.push(sigils::gray(Text::translate("tooltip.bloodmagic.orb.owner", vec![Text::literal(self.0.id)])));
        }
        if let Some(binding) = orbs::Binding::of(event.stack) {
            lines.push(sigils::gray(Text::translate("tooltip.bloodmagic.currentOwner", vec![Text::literal(binding.name)])));
        }
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for IncensePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for IncensePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, incense::tick);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for MasterStonePart {
    /// BlockMasterRitualStone.use: with an activation crystal, the ritual starts; the answer is always FAIL.
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(ritual::use_crystal(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Fail),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for MasterStonePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, ritual::tick);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for WillItem {
    /// ItemSoulGem.use: a tenth shared out to the other gems.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        if will::gem_of(&*host, event.stack).is_some() {
            will::gem_use(host, event.player, event.hand);
        }
        None
    }

    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        if let Some(gem) = will::gem_of(host, event.stack) {
            let (width, color) = will::gem_bar(&gem);
            *event.bar = Some((width, color));
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        will::tooltip(host, event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ForgePart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        Some(forge_open(host, event.click))
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        Some(forge_open(host, event.click))
    }
}

/// BlockSoulForge.use: the forge's menu (sneaking passes).
fn forge_open(host: HostSide, click: &BlockClick<'_>) -> InteractionResult {
    let HostSide::Server(host) = host else { return InteractionResult::Success };
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    match host.block_entity(level, click.pos) {
        Some(entity) => {
            let _ = p.open_menu(host, entity);
            InteractionResult::Success
        }
        None => InteractionResult::Fail,
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ForgePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, forge::server_tick);
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot != forge::OUTPUT_SLOT && (event.slot != forge::SOUL_SLOT || will::stack_will_by_id(event.stack)))
    }

    fn can_take_item_through_face(&self, _host: &dyn Host, event: &mut CanTakeItemThroughFaceEvent<'_>) -> Option<bool> {
        Some(forge::may_take(event.slot, event.face))
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ArcPart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let click = event.click;
        let p = host.player(click.player)?;
        let level = p.level(&*host)?;
        if arc::use_bucket(host, p, click.hand, level, click.pos) {
            return Some(InteractionResult::Success);
        }
        Some(forge_open(HostSide::Server(host), click))
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        Some(forge_open(host, event.click))
    }

    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let PlacementSource::Player { yaw, .. } = event.context.source else { return None };
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        arc::placement_state(level, yaw).map(Some)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ArcPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, arc::server_tick);
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let slot = event.slot;
        Some(!(arc::OUTPUT_SLOT..arc::OUTPUT_SLOT + arc::NUM_OUTPUTS).contains(&slot))
    }

    fn can_take_item_through_face(&self, _host: &dyn Host, event: &mut CanTakeItemThroughFaceEvent<'_>) -> Option<bool> {
        Some(arc::may_take(event.slot))
    }
}

#[mod_api::sunrise_part]
impl MenuPart for ArcMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu == arc::MENU && event.container == MenuContainer::Main {
            event.may_place &= arc::may_place(host, event.slot, event.stack);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for ArcToolItem {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        for line in arc::tool_tooltip(host, event.stack) {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for TauPart {
    /// BlockTau.randomTick (carried out in the level's tick, `tau.rs`); the wheat template's own growth is skipped.
    fn random_tick(&self, _level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        tau::random_tick(event.dimension.key().id(), [event.pos.x, event.pos.y, event.pos.z], self.0);
        Flow::Cancel
    }

    /// isBonemealSuccess: never.
    fn is_bonemeal_success(&self, _level: &mut dyn LevelRandomHost, event: &mut IsBonemealSuccessEvent) {
        event.success = false;
    }
}

#[mod_api::sunrise_part]
impl ItemPart for FlaskItem {
    /// use: a spent flask does nothing; a splash or lingering flask is thrown (a drinkable one drinks through its
    /// potion template).
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let id = match &host {
            HostSide::Server(h) => id_of(&**h, event.stack.item()),
            HostSide::Client(h) => id_of(&**h, event.stack.item()),
        };
        let spent = match &host {
            HostSide::Server(h) => flask::spent(&**h, event.stack),
            HostSide::Client(h) => flask::spent(&**h, event.stack),
        };
        if spent {
            return Some(InteractionResult::Pass);
        }
        if id == flask::FLASK {
            return None;
        }
        match host {
            HostSide::Server(host) => flask::throw(host, event.player, event.hand, id == flask::LINGERING),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((flask::tooltip(host, event.stack), u32::MAX));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for XpTomeItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => xptome::use_tome(host, event.player, event.hand),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        for line in xptome::tooltip(event.stack) {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for TomeItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => living::tome_use(host, event.player, event.hand),
            HostSide::Client(_) => None,
        }
    }

    /// ILivingContainer.appendLivingTooltip.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        living::tooltip(event.stack, host.modifiers().shift(), &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for ScrapItem {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let points = get_i(&custom_data(event.stack), "storedPoints");
        let _ = event.lines.push((sigils::gray(Text::translate("tooltip.bloodmagic.livingtomescrap.desc", Vec::new())), u32::MAX));
        let mut line = Text::translate("tooltip.bloodmagic.livingtomescrap.points", vec![Text::literal(points.to_string())]);
        line.style.color = Some("gold".into());
        let _ = event.lines.push((line, u32::MAX));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for AnointItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => anoint::use_flask(host, event.player, event.hand),
            HostSide::Client(_) => None,
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for AnointedTool {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let shift = host.modifiers().shift();
        for line in anoint::tooltip(event.stack, shift) {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ChargePart {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let block = event.state.block();
        let (id, _) = charges::CHARGES
            .iter()
            .find(|(id, _)| level.block_state_id(&format!("{id}[attached=up]")).is_some_and(|s| s.block() == block))?;
        charges::placement_state(level, id, event.context.face).map(Some)
    }

    /// playerWillDestroy: the charge drops itself.
    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        let level = host.player(event.player).and_then(|p| p.level(&*host))?;
        let item = host.block_item(event.state.block())?;
        let stack = ItemStack::new(item, 1)?;
        let _ = level.pop_resource(host, event.pos, stack);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ChargePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, charges::server_tick);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CruciblePart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(aura::crucible_use(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(aura::crucible_use(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CruciblePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, aura::crucible_tick);
    }

    /// canPlaceItemThroughFace: a gem or a crystal, into an empty crucible.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let will = will::gem_by_id(event.stack) || crystal::crystal_type(event.stack).is_some();
        Some(will && event.entity.items.first().is_none_or(|s| s.is_none()))
    }
}

#[mod_api::sunrise_part]
impl BlockPart for ClusterPart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => crystal::cluster_use(host, event.click),
            HostSide::Client(_) => None,
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => crystal::cluster_use(host, event.click),
            HostSide::Client(_) => None,
        }
    }

    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let at = |p: BlockPos| [p.x, p.y, p.z];
        crystal::update_shape(&*level, event.state, event.direction, at(event.neighbour_pos), event.neighbour)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ClusterPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, crystal::cluster_tick);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for ClusterItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => crystal::place(host, event.player, event.hand, event.pos, event.face, self.0),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CrystallizerPart {}

#[mod_api::sunrise_part]
impl BlockPart for PylonPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for CrystallizerPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, crystal::crystallizer_tick);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for PylonPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, crystal::pylon_tick);
    }
}

/// The five dungeon pillar caps (BloodMagicBlocks.DUNGEON_PILLAR_CAP and its will-type twins).
const PILLAR_CAPS: [&str; 5] = [
    "bloodmagic:dungeon_pillar_cap",
    "bloodmagic:dungeon_pillar_cap_corrosive",
    "bloodmagic:dungeon_pillar_cap_destructive",
    "bloodmagic:dungeon_pillar_cap_steadfast",
    "bloodmagic:dungeon_pillar_cap_vengeful",
];

#[mod_api::sunrise_part]
impl BlockPart for PillarCapPart {
    /// BlockPillarCap.getStateForPlacement: defaultBlockState().setValue(FACING, context.getClickedFace()).
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let face = match event.context.face {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        };
        let id = format!("{}[facing={face}]", self.0);
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        level.block_state_id(&id).map(Some)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for BloodLightPart {
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        bloodlight::animate(host, [event.pos.x, event.pos.y, event.pos.z], event.random);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for TeleposerPart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(teleposer::open(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => Some(teleposer::open(host, event.click)),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for TeleposerPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, teleposer::tick);
    }
}

#[mod_api::sunrise_part]
impl MenuPart for TeleposerMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu == teleposer::MENU && event.container == MenuContainer::Main {
            event.may_place &= teleposer::may_place(host, event.stack);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for FocusItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => teleposer::link_use_on(host, event.player, event.hand, event.pos, false),
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        teleposer::link_tooltip(event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for ForgeMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu == forge::MENU && event.container == MenuContainer::Main {
            event.may_place &= forge::may_place(host, event.slot, event.stack);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for DivinerItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        ritual::diviner_use(host, event.player, event.hand, self.0)
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        ritual::diviner_use_on(host, event.player, event.hand, event.pos, self.0)
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(stack) = event.place.with_stack(host, |s| s.project()).flatten() else { return };
        ritual::diviner_tick(host, event.place, &stack, self.0);
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        ritual::diviner_tooltip(event.stack, host.modifiers().shift(), &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for InscriptionTool {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        ritual::inscribe(host, event.player, event.hand, event.pos, self.0)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = sigils::gray(Text::translate("tooltip.bloodmagic.inscriber.desc", Vec::new()));
        let _ = event.lines.push((line, u32::MAX));
    }
}

impl IPayloadHandler for FilterPayload {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Ok(player) = cx.player() {
            routing::filter_from_client(player.uuid(), &payload.0);
        }
        Ok(())
    }
}

impl IPayloadHandler for HoldingPayload {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Ok(player) = cx.player() {
            holding::from_client(player.uuid(), &payload.0);
        }
        Ok(())
    }
}

#[mod_api::sunrise_part]
impl BlockPart for RoutingPart {
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        if self.0 == routing::Kind::Master {
            return None;
        }
        routing::update_shape(&*level, event.state, event.direction, [event.pos.x, event.pos.y, event.pos.z])
    }

    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        if self.0 != routing::Kind::Master {
            routing::on_place(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for RoutingPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        match self.0 {
            routing::Kind::Master => tick_on_fields(&mut event.subject, routing::master_tick),
            routing::Kind::Input | routing::Kind::Output => tick_on_fields(&mut event.subject, routing::node_tick),
            routing::Kind::Relay => {}
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for RoutingMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.menu == routing::NODE_MENU && (0..12).contains(&event.id) { Flow::Cancel } else { Flow::Continue }
    }

    /// ItemRoutingNodeButtonPacket: a face's priority up or down.
    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        if event.menu != routing::NODE_MENU {
            return;
        }
        let id = event.context.id;
        event.subject.with_view(|mut view| {
            if let Some(changed) = routing::node_button(id, view.nbt()) {
                for (key, value) in changed {
                    view.set_nbt(key, Some(value));
                }
            }
        });
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main {
            event.may_place &= routing::may_place(host, event.menu, event.slot, event.stack);
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        if event.menu == routing::FILTER_MENU && routing::filter_clicked(host, event.uuid, event.slot, event.button) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        if event.menu == routing::FILTER_MENU {
            routing::filter_closed(host, event.uuid, event.opening_hand.unwrap_or(Hand::Main), event.owned_slots);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for RouterItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => routing::router_use_on(host, event.player, event.hand, event.pos),
            HostSide::Client(_) => Some(InteractionResult::Pass),
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        routing::router_tooltip(event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for FilterItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        routing::open_filter(host, event.player, event.hand)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        routing::filter_tooltip(host, event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for LivingItem {
    /// ItemLivingArmor.makesPiglinsNeutral: gilded.
    fn makes_piglins_neutral(&self, _host: &dyn Host, event: &mut MakesPiglinsNeutralEvent<'_>) {
        if living::gilded(event.wearer.entity().id()) {
            event.neutral = true;
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        living::tooltip(event.stack, host.modifiers().shift(), &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for HoldingItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        holding::use_holding(host, event.player, event.hand)
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        holding::use_on(host, event.player, event.hand, event.pos)
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        holding::inventory_tick(host, event.place);
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        let mut desc = sigils::gray(Text::translate("tooltip.bloodmagic.sigil.holding.desc", Vec::new()));
        desc.style.italic = Some(true);
        lines.push(desc);
        if let Some(binding) = orbs::Binding::of(event.stack) {
            lines.push(sigils::gray(Text::translate("tooltip.bloodmagic.currentOwner", vec![Text::literal(binding.name)])));
        }
        holding::tooltip(host, event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for HoldingMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != holding::MENU {
            return;
        }
        match event.container {
            MenuContainer::Main => event.may_place &= holding::may_place(host, event.stack),
            // SlotDisabled: the hand's own slot.
            MenuContainer::Player => {
                let selected = event.context.player.and_then(|u| host.player(u)).and_then(|p| p.selected_slot(host));
                if selected == Some(event.slot) {
                    event.may_place = false;
                    event.may_pickup = false;
                }
            }
            _ => {}
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        if event.menu == holding::MENU {
            holding::closed(host, event.uuid, event.opening_hand.unwrap_or(Hand::Main), event.owned_slots);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SpectralPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for SpectralPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, spectral::tick);
    }
}

#[mod_api::sunrise_part]
impl MobEffectPart for TickingEffect {
    fn on_effect_added(&self, host: &mut dyn ServerHost, event: &mut OnEffectAddedEvent) {
        effects::added(host, event.effect, event.entity);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for TinkererItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        ritual::tinkerer_use(host, event.player, event.hand)
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        ritual::tinkerer_use_on(host, event.player, event.hand, event.pos)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        ritual::tinkerer_tooltip(event.stack, host.modifiers().shift(), &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for GaugeItem {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        gauge::inventory_tick(host, event.place);
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = sigils::gray(Text::translate("tooltip.bloodmagic.willGauge", Vec::new()));
        let _ = event.lines.push((line, u32::MAX));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for SentientItem {
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        sentient::hurt_enemy(host, event.entity);
    }

    /// onEntitySwing: the scythe's strike ahead (server only; the swing itself goes on).
    fn on_entity_swing(&self, host: HostSide, event: &mut OnEntitySwingEvent<'_>) -> Flow {
        if let (HostSide::Server(host), Some(entity)) = (host, event.entity) {
            sentient::swing(host, entity);
        }
        Flow::Continue
    }

    /// use: recalculatePowers, then the item's own use.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            sentient::recalculate(host, event.player, event.hand);
        }
        None
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        sentient::tooltip(host, self.0, event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for SacrificeDaggerItem {
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        dagger::dagger_of_sacrifice(host, event.entity, event.kind);
    }
}

#[mod_api::sunrise_part]
impl ItemPart for DaggerItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => dagger::use_dagger(host, event.player, event.hand),
            // Held under incense: the client starts using it too.
            HostSide::Client(_) if dagger::prepared(event.stack) => Some(InteractionResult::Success),
            HostSide::Client(_) => None,
        }
    }

    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = 72000;
    }

    fn use_animation(&self, _host: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Bow;
    }

    fn release_using(&self, host: HostSide, event: &mut ReleaseUsingEvent<'_>) {
        if let HostSide::Server(host) = host {
            dagger::release(host, event.entity);
        }
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(stack) = event.place.with_stack(host, |s| s.project()).flatten() else { return };
        dagger::inventory_tick(host, event.place, &stack);
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = sigils::gray(Text::translate("tooltip.bloodmagic.sacrificialdagger.desc", Vec::new()));
        let _ = event.lines.push((line, u32::MAX));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for SigilItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        sigils::use_sigil(host, event.player, event.hand, self.0, self.1)
    }

    /// ItemSigilToggleable.useOn: the Green Grove's bone meal on the block clicked; the Teleposition Sigil's link.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        match self.0 {
            sigils::Sigil::GreenGrove => sigils::green_grove_use_on(host, event.player, event.hand, event.pos),
            sigils::Sigil::Teleposition => teleposer::link_use_on(host, event.player, event.hand, event.pos, true),
            _ => None,
        }
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if self.0 == sigils::Sigil::BloodLight {
            if let Some(stack) = event.place.with_stack(host, |s| s.project()).flatten() {
                bloodlight::inventory_tick(host, event.place, &stack);
            }
            return;
        }
        if !sigils::toggleable(self.0) {
            return;
        }
        let Some(stack) = event.place.with_stack(host, |s| s.project()).flatten() else { return };
        if !sigils::activated(&stack) {
            return;
        }
        let Some(player) = host.players().acting_player().and_then(|p| p.entity().uuid(host)) else { return };
        sigils::toggled_tick(host, player, event.place, &stack, self.0);
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        sigils::tooltip(self.0, event.stack, &mut lines);
        if self.0 == sigils::Sigil::Teleposition {
            teleposer::link_tooltip(event.stack, &mut lines);
        }
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

/// A block entity tick on an owned copy of its fields (the saved compound and the item slots): `tick` runs with
/// the host, the level and position and the copy; what it changed is written back and the chunk marked to save
/// (`setChanged`). A block entity gone between the two loans keeps nothing.
fn tick_on_fields<F: FnOnce(&mut dyn ServerHost, LevelRef, Pos, &mut item::containers::ModBlockEntityFields)>(
    subject: &mut BlockEntityScope<'_>,
    tick: F,
) {
    let Some((handle, level, pos, before)) =
        subject.with_view(|view| (view.handle(), view.level(), view.position(), fields_of(&view)))
    else {
        return;
    };
    let mut after = before.clone();
    tick(subject.host(), level, pos, &mut after);
    if after == before {
        return;
    }
    if subject.with_view(|mut view| write_fields(&mut view, &before, &after)) == Some(true) {
        let _ = handle.set_changed(subject.host());
    }
}

fn fields_of(view: &BlockEntityView<'_>) -> item::containers::ModBlockEntityFields {
    item::containers::ModBlockEntityFields {
        nbt: view.nbt().clone(),
        items: (0..view.item_slots() as u32).map(|i| view.item_slot(i).and_then(|s| s.to_owned())).collect(),
        data: view.data_slots().to_vec(),
    }
}

fn write_fields(
    view: &mut BlockEntityView<'_>,
    before: &item::containers::ModBlockEntityFields,
    after: &item::containers::ModBlockEntityFields,
) -> bool {
    let mut wrote = false;
    for (key, value) in &after.nbt {
        if before.nbt.get(key) != Some(value) {
            wrote |= view.set_nbt(key.clone(), Some(value.clone()));
        }
    }
    for key in before.nbt.keys() {
        if !after.nbt.contains_key(key) {
            wrote |= view.set_nbt(key.clone(), None);
        }
    }
    for (slot, stack) in after.items.iter().enumerate().take(view.item_slots()) {
        if before.items.get(slot) != Some(stack) {
            wrote |= view.set_item_slot(slot as u32, stack.clone()).unwrap_or(false);
        }
    }
    // The menu's data slots are transient: written, but no reason to save.
    if after.data != before.data {
        view.set_data_slots(&after.data);
    }
    wrote
}
