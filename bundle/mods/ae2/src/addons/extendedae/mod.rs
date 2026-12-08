//! ExtendedAE (`extendedae`) Sunrise port, built on `crate::api` seams; upstream GlodBlock/ExtendedAE (upstream mod id `expatternprovider`, 1.20.1-forge, LGPL-3.0).

use mod_api::{Registrar, RegistrationContext};

pub(crate) mod bus;
pub(crate) mod export_bus;
pub(crate) mod filter;
pub(crate) mod infinity;
pub(crate) mod interface;
pub(crate) mod pattern_access;
pub(crate) mod provider;
pub(crate) mod storage_bus;
pub(crate) mod threshold;
pub(crate) mod upgrades;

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

/// Every canonical id the port plans to register, grouped by slice.
#[cfg(test)]
const SLICE_IDS: [&[&str]; 3] = [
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
}

/// Drops the server-side caches that depend on the loaded world and tags.
pub(crate) fn forget_all() {
    filter::forget();
}

fn register_slice3(r: &mut dyn Registrar, cx: &RegistrationContext) {
    storage_bus::register(r, cx);
    export_bus::register(r, cx);
    threshold::register(r, cx);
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
        assert!(crate::api::api_version().0 >= 1);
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
