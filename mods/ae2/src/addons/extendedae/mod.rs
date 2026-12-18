//! ExtendedAE (`extendedae`) Sunrise port, built on `crate::api` seams; upstream GlodBlock/ExtendedAE (upstream mod id `expatternprovider`, 1.20.1-forge, LGPL-3.0).

use mod_api::{Registrar, RegistrationContext};

pub(crate) mod assembler;
pub(crate) mod buffer;
pub(crate) mod bus;
pub(crate) mod caner;
pub(crate) mod charger;
pub(crate) mod cutter;
pub(crate) mod drive;
pub(crate) mod export_bus;
pub(crate) mod filter;
pub(crate) mod fishbig;
pub(crate) mod fixer;
pub(crate) mod infinity;
pub(crate) mod inscriber;
pub(crate) mod interface;
pub(crate) mod io_port;
pub(crate) mod machine_kit;
pub(crate) mod matrix;
pub(crate) mod matrix_rule;
pub(crate) mod matrix_screen;
pub(crate) mod modifier;
pub(crate) mod oversize;
pub(crate) mod pattern_access;
pub(crate) mod provider;
pub(crate) mod storage_bus;
pub(crate) mod tape;
pub(crate) mod terminal;
pub(crate) mod threshold;
pub(crate) mod upgrades;
pub(crate) mod wireless;
pub(crate) mod wireless_terms;
pub(crate) mod wireless_tools;

/// Manifest namespace for ExtendedAE blocks, items, menus, and assets.
pub const NS: &str = "extendedae";

/// Block id for the Extended Pattern Provider, 36 slots (slice 1).
pub const EX_PATTERN_PROVIDER_BLOCK: &str = "extendedae:ex_pattern_provider";

/// Block id for the Extended ME Interface, 36 slots (slice 1).
pub const EX_INTERFACE_BLOCK: &str = "extendedae:ex_interface";

/// Part item id for the Extended Import Bus (slice 1).
pub const EX_IMPORT_BUS_PART: &str = "extendedae:ex_import_bus_part";

/// Part item id for the Extended Export Bus (slice 1).
pub const EX_EXPORT_BUS_PART: &str = "extendedae:ex_export_bus_part";

/// Cell item id for the Infinity Cell (slice 2): a single item, with its water and cobblestone records kept as NBT on it.
pub const INFINITY_CELL: &str = "extendedae:infinity_cell";

/// Part item id for the Extended Pattern Access Terminal (slice 2).
pub const EX_PATTERN_ACCESS_PART: &str = "extendedae:ex_pattern_access_part";

/// Part item id for the Tag Storage Bus (slice 3a).
pub const TAG_STORAGE_BUS: &str = "extendedae:tag_storage_bus";

/// Part item id for the Mod Storage Bus (slice 3a).
pub const MOD_STORAGE_BUS: &str = "extendedae:mod_storage_bus";

/// Part item id for the Precise Storage Bus (slice 3a).
pub const PRECISE_STORAGE_BUS: &str = "extendedae:precise_storage_bus";

/// Part item id for the Tag Export Bus (slice 3a).
pub const TAG_EXPORT_BUS: &str = "extendedae:tag_export_bus";

/// Part item id for the Mod Export Bus (slice 3a).
pub const MOD_EXPORT_BUS: &str = "extendedae:mod_export_bus";

/// Part item id for the Precise Export Bus (slice 3a).
pub const PRECISE_EXPORT_BUS: &str = "extendedae:precise_export_bus";

/// Part item id for the Threshold Export Bus (slice 3a).
pub const THRESHOLD_EXPORT_BUS: &str = "extendedae:threshold_export_bus";

/// Part item id for the Threshold Level Emitter (slice 3a).
pub const THRESHOLD_LEVEL_EMITTER: &str = "extendedae:threshold_level_emitter";

/// Part item id for the Active Formation Plane (slice 3a).
pub const ACTIVE_FORMATION_PLANE: &str = "extendedae:active_formation_plane";

/// Block id for the Extended ME Drive, 20 cell slots (slice 3b).
pub const EX_DRIVE: &str = "extendedae:ex_drive";

/// Block id for the Extended Molecular Assembler (slice 3b).
pub const EX_MOLECULAR_ASSEMBLER: &str = "extendedae:ex_molecular_assembler";

/// Block id for the Extended Inscriber (slice 3b).
pub const EX_INSCRIBER: &str = "extendedae:ex_inscriber";

/// Block id for the Extended Charger (slice 3b).
pub const EX_CHARGER: &str = "extendedae:ex_charger";

/// Block id for the Extended ME IO Port (slice 3b).
pub const EX_IO_PORT: &str = "extendedae:ex_io_port";

/// Block id for the Crystal Fixer (slice 3b).
pub const CRYSTAL_FIXER: &str = "extendedae:crystal_fixer";

/// Block id for the ME Caner (slice 3b).
pub const CANER: &str = "extendedae:caner";

/// Block id for the Circuit Cutter (slice 3b).
pub const CIRCUIT_CUTTER: &str = "extendedae:circuit_cutter";

/// Block id for the ME Ingredient Buffer (slice 3b).
pub const INGREDIENT_BUFFER: &str = "extendedae:ingredient_buffer";

/// Id for the ME Wireless Connector block (slice 3d/3e).
pub const WIRELESS_CONNECT: &str = "extendedae:wireless_connect";

/// Id for the ME Wireless Hub block (slice 3d/3e).
pub const WIRELESS_HUB: &str = "extendedae:wireless_hub";

/// Id for the Wireless Setup Tool item (slice 3d/3e).
pub const WIRELESS_TOOL: &str = "extendedae:wireless_tool";

/// Id for the Advanced Wireless Setup Tool item (slice 3d/3e).
pub const WIRELESS_ADVANCED_TOOL: &str = "extendedae:wireless_advanced_tool";

/// Id for the ME Packing Tape item (slice 3d/3e).
pub const ME_PACKING_TAPE: &str = "extendedae:me_packing_tape";

/// Id for the Packaged device item (slice 3d/3e).
pub const PACKAGE: &str = "extendedae:package";

/// Id for the Pattern Modifier item (slice 3d/3e).
pub const PATTERN_MODIFIER: &str = "extendedae:pattern_modifier";

/// Id for the Extended Crafting Terminal part (slice 3d/3e).
pub const EX_CRAFTING_TERMINAL: &str = "extendedae:ex_crafting_terminal";

/// Id for the Wireless Extended Crafting Terminal item (slice 3d/3e).
pub const WIRELESS_EX_CT: &str = "extendedae:wireless_ex_ct";

/// Id for the Wireless Extended Pattern Access Terminal item (slice 3d/3e).
pub const WIRELESS_EX_PAT: &str = "extendedae:wireless_ex_pat";

/// Id for the ME Oversize Interface block (slice 3d/3e).
pub const OVERSIZE_INTERFACE: &str = "extendedae:oversize_interface";

/// Id for the Silicon Block (slice 3d/3e).
pub const SILICON_BLOCK: &str = "extendedae:silicon_block";

/// Id for the Fishbig decorative block (slice 3d/3e).
pub const FISHBIG: &str = "extendedae:fishbig";

/// Every canonical id the port plans to register, grouped by slice.
#[cfg(test)]
const SLICE_IDS: [&[&str]; 5] = [
    &[EX_PATTERN_PROVIDER_BLOCK, EX_INTERFACE_BLOCK, EX_IMPORT_BUS_PART, EX_EXPORT_BUS_PART],
    &[
        INFINITY_CELL,
        EX_PATTERN_ACCESS_PART,
        upgrades::PATTERN_PROVIDER_UPGRADE,
        upgrades::INTERFACE_UPGRADE,
        upgrades::IO_BUS_UPGRADE,
        upgrades::PATTERN_TERMINAL_UPGRADE,
    ],
    &[
        TAG_STORAGE_BUS,
        MOD_STORAGE_BUS,
        PRECISE_STORAGE_BUS,
        TAG_EXPORT_BUS,
        MOD_EXPORT_BUS,
        PRECISE_EXPORT_BUS,
        THRESHOLD_EXPORT_BUS,
        THRESHOLD_LEVEL_EMITTER,
        ACTIVE_FORMATION_PLANE,
    ],
    &[
        EX_DRIVE,
        upgrades::DRIVE_UPGRADE,
        EX_MOLECULAR_ASSEMBLER,
        EX_INSCRIBER,
        EX_CHARGER,
        EX_IO_PORT,
        CRYSTAL_FIXER,
        CANER,
        CIRCUIT_CUTTER,
        INGREDIENT_BUFFER,
    ],
    &[
        WIRELESS_CONNECT,
        WIRELESS_HUB,
        WIRELESS_TOOL,
        WIRELESS_ADVANCED_TOOL,
        ME_PACKING_TAPE,
        PACKAGE,
        PATTERN_MODIFIER,
        EX_CRAFTING_TERMINAL,
        WIRELESS_EX_CT,
        WIRELESS_EX_PAT,
        OVERSIZE_INTERFACE,
        SILICON_BLOCK,
        FISHBIG,
    ],
];

/// Format a namespaced identifier under `extendedae`.
pub(crate) fn id(path: &str) -> String {
    format!("{NS}:{path}")
}

/// Entry point called from `crate::addons::register` once `"extendedae"` is in `RELEASED`.
pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    register_slice1(r, cx);
    register_slice2(r, cx);
    register_slice3(r, cx);
    register_slice3b(r, cx);
    register_slice3c(r, cx);
    register_slice3d(r, cx);
}

fn register_slice1(r: &mut dyn Registrar, cx: &RegistrationContext) {
    provider::register(r, cx);
    interface::register(r, cx);
    bus::register(r, cx);
}

fn register_slice2(r: &mut dyn Registrar, cx: &RegistrationContext) {
    infinity::register(r, cx);
    pattern_access::register(r, cx);
    upgrades::register(r, cx);
}

pub(crate) fn client_forget() {
    pattern_access::client_forget();
    filter::forget();
    inscriber::client_forget();
    caner::client_forget();
    cutter::client_forget();
    matrix_screen::client_forget();
    wireless::client_forget();
    modifier::client_forget();
    interface::client_forget();
    oversize::client_forget();
    assembler::client_forget();
    threshold::client_forget();
    storage_bus::client_forget();
    export_bus::client_forget();
}

/// Drops the server-side caches that depend on the loaded world and tags.
pub(crate) fn forget_all() {
    filter::forget();
    inscriber::forget_all();
    caner::forget_all();
    cutter::forget_all();
    wireless::forget_all();
    modifier::forget_all();
}

pub(crate) fn player_logout(player: u128) {
    caner::player_logout(player);
    cutter::player_logout(player);
    wireless::player_logout(player);
}

fn register_slice3(r: &mut dyn Registrar, cx: &RegistrationContext) {
    storage_bus::register(r, cx);
    export_bus::register(r, cx);
    threshold::register(r, cx);
}

fn register_slice3b(r: &mut dyn Registrar, cx: &RegistrationContext) {
    drive::register(r, cx);
    io_port::register(r, cx);
    assembler::register(r, cx);
    inscriber::register(r, cx);
    charger::register(r, cx);
    fixer::register(r, cx);
    caner::register(r, cx);
    cutter::register(r, cx);
    buffer::register(r, cx);
}

fn register_slice3c(r: &mut dyn Registrar, cx: &RegistrationContext) {
    matrix_rule::register(r, cx);
    matrix::register(r, cx);
    matrix_screen::register(r, cx);
}

/// Slices 3d and 3e; `silicon_block` is a plain data block and needs no code.
fn register_slice3d(r: &mut dyn Registrar, cx: &RegistrationContext) {
    wireless::register(r, cx);
    wireless_tools::register(r, cx);
    tape::register(r, cx);
    modifier::register(r, cx);
    terminal::register(r, cx);
    oversize::register(r, cx);
    fishbig::register(r);
    // Its item hosts name the terminal and pattern access hosts, so it runs after both.
    wireless_terms::register(r, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_and_ids_are_consistent() {
        assert_eq!(NS, "extendedae");
        assert_eq!(id("ex_pattern_provider"), EX_PATTERN_PROVIDER_BLOCK);
        assert_eq!(id("ex_interface"), EX_INTERFACE_BLOCK);
        assert_eq!(id("ex_import_bus_part"), EX_IMPORT_BUS_PART);
        assert_eq!(id("ex_export_bus_part"), EX_EXPORT_BUS_PART);
        assert_eq!(id("infinity_cell"), INFINITY_CELL);
        assert_eq!(id("ex_pattern_access_part"), EX_PATTERN_ACCESS_PART);
        assert_eq!(id("pattern_provider_upgrade"), upgrades::PATTERN_PROVIDER_UPGRADE);
        assert_eq!(id("interface_upgrade"), upgrades::INTERFACE_UPGRADE);
        assert_eq!(id("io_bus_upgrade"), upgrades::IO_BUS_UPGRADE);
        assert_eq!(id("pattern_terminal_upgrade"), upgrades::PATTERN_TERMINAL_UPGRADE);
        assert_eq!(id("tag_storage_bus"), TAG_STORAGE_BUS);
        assert_eq!(id("mod_storage_bus"), MOD_STORAGE_BUS);
        assert_eq!(id("precise_storage_bus"), PRECISE_STORAGE_BUS);
        assert_eq!(id("tag_export_bus"), TAG_EXPORT_BUS);
        assert_eq!(id("mod_export_bus"), MOD_EXPORT_BUS);
        assert_eq!(id("precise_export_bus"), PRECISE_EXPORT_BUS);
        assert_eq!(id("threshold_export_bus"), THRESHOLD_EXPORT_BUS);
        assert_eq!(id("threshold_level_emitter"), THRESHOLD_LEVEL_EMITTER);
        assert_eq!(id("active_formation_plane"), ACTIVE_FORMATION_PLANE);
        assert_eq!(id("ex_drive"), EX_DRIVE);
        assert_eq!(id("drive_upgrade"), upgrades::DRIVE_UPGRADE);
        assert_eq!(id("ex_molecular_assembler"), EX_MOLECULAR_ASSEMBLER);
        assert_eq!(id("ex_inscriber"), EX_INSCRIBER);
        assert_eq!(id("ex_charger"), EX_CHARGER);
        assert_eq!(id("ex_io_port"), EX_IO_PORT);
        assert_eq!(id("crystal_fixer"), CRYSTAL_FIXER);
        assert_eq!(id("caner"), CANER);
        assert_eq!(id("circuit_cutter"), CIRCUIT_CUTTER);
        assert_eq!(id("ingredient_buffer"), INGREDIENT_BUFFER);
        assert_eq!(id("wireless_connect"), WIRELESS_CONNECT);
        assert_eq!(id("wireless_hub"), WIRELESS_HUB);
        assert_eq!(id("wireless_tool"), WIRELESS_TOOL);
        assert_eq!(id("wireless_advanced_tool"), WIRELESS_ADVANCED_TOOL);
        assert_eq!(id("me_packing_tape"), ME_PACKING_TAPE);
        assert_eq!(id("package"), PACKAGE);
        assert_eq!(id("pattern_modifier"), PATTERN_MODIFIER);
        assert_eq!(id("ex_crafting_terminal"), EX_CRAFTING_TERMINAL);
        assert_eq!(id("wireless_ex_ct"), WIRELESS_EX_CT);
        assert_eq!(id("wireless_ex_pat"), WIRELESS_EX_PAT);
        assert_eq!(id("oversize_interface"), OVERSIZE_INTERFACE);
        assert_eq!(id("silicon_block"), SILICON_BLOCK);
        assert_eq!(id("fishbig"), FISHBIG);
        assert_eq!(terminal::EX_CRAFTING_TERMINAL, EX_CRAFTING_TERMINAL);
        assert!(crate::api::api_version().0 >= 1);
    }

    #[test]
    fn logout_drops_only_that_players_menu_rows() {
        const LEFT: u128 = 0xEAE0_0001;
        const STAYED: u128 = 0xEAE0_0002;
        for player in [LEFT, STAYED] {
            caner::seed_sent(player);
            cutter::seed_sent(player);
            wireless::seed_sent(player);
        }
        player_logout(LEFT);
        assert_eq!([caner::has_sent(LEFT), cutter::has_sent(LEFT), wireless::has_sent(LEFT)], [false; 3]);
        assert_eq!([caner::has_sent(STAYED), cutter::has_sent(STAYED), wireless::has_sent(STAYED)], [true; 3]);
        player_logout(STAYED);
    }

    #[test]
    fn planned_ids_are_unique_and_namespaced() {
        let all: Vec<&str> = SLICE_IDS.iter().flat_map(|s| s.iter().copied()).collect();
        for (i, one) in all.iter().enumerate() {
            assert!(one.starts_with("extendedae:"), "{one} is outside the extendedae namespace");
            assert!(!all[..i].contains(one), "{one} is planned twice");
        }
    }
}
