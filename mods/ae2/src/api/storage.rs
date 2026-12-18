//! Network storage and energy at a grid node (lane s0-seam-storage; docs/addon-api.md, seam 1).
//!
//! A grid is named by any node on it in the host's level (`host.dimension()`): a position an AE2 device, cable,
//! part (a hosted part's node position) or a reported node (`report_external_node`, `device::report_device_node`)
//! stands at. Grids spanning levels (quantum bridges) answer for all their levels, as AE2's own devices see them.
//!
//! Mirrors: `appeng.api.networking.storage.IStorageService` (getInventory, getCachedInventory),
//! `appeng.api.storage.MEStorage` (insert, extract, getAvailableStacks), `appeng.api.storage.StorageHelper`
//! (poweredInsert, poweredExtraction: the power each move costs), `appeng.api.networking.energy.IEnergyService`
//! (getStoredPower, getMaxStoredPower, extractAEPower, injectPower), `appeng.api.stacks.AEItemKey.of` /
//! `AEItemKey.toStack`, `AEKey.toTagGeneric` / `AEKey.fromTagGeneric`.

use super::{Actionable, AeKey, Pos};
use mod_api::{Host, ItemStack, Registrar, ServerHost};

/// What the node at a position is to its grid (IGridNode.isOnline / isPowered / isActive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GridStatus {
    /// The grid has a working controller (or is a controller-less ad-hoc grid within its channel limit) and power.
    pub online: bool,
    /// The node has a channel (or needs none) and its grid is online: a device works only then.
    pub active: bool,
}

/// A grid's stored energy and its capacity, in AE.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Energy {
    pub stored: f64,
    pub capacity: f64,
}

/// The node at `pos` in the host's level, if one is on a grid as of the last rebuild.
pub fn grid_status(host: &dyn Host, pos: Pos) -> Option<GridStatus> {
    let (grid, online, active) = crate::net::device_state(host.dimension(), pos);
    grid.map(|_| GridStatus { online, active })
}

/// Everything the grid of `pos` stores, most first (IStorageService.getCachedInventory). Empty off a grid or offline.
pub fn list(host: &mut dyn ServerHost, pos: Pos) -> Vec<(AeKey, i64)> {
    crate::storage::contents(host, crate::storage::Scope::Grid(pos), None)
}

/// How much of `key` the grid of `pos` stores (0 off a grid).
pub fn amount_of(host: &mut dyn ServerHost, pos: Pos, key: &AeKey) -> i64 {
    list(host, pos).into_iter().find_map(|(k, n)| (k == *key).then_some(n)).unwrap_or(0)
}

/// StorageHelper.poweredInsert: up to `amount` of `key` into the grid of `pos`, as far as its storage and power
/// allow; what went in (or, `Simulate`, what would). `Modulate` charges the grid's power for what moved, as AE2's
/// devices pay (transfer factor and `power_usage_multiplier`).
pub fn insert(host: &mut dyn ServerHost, pos: Pos, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
    if amount <= 0 {
        return 0;
    }
    match mode {
        Actionable::Modulate => crate::storage::insert(host, crate::storage::Scope::Grid(pos), None, key, amount),
        Actionable::Simulate => {
            let fits = crate::storage::simulate(host, crate::storage::Scope::Grid(pos), None, key, amount, true);
            crate::storage::power_allows(host.dimension(), pos, key, fits)
        }
    }
}

/// StorageHelper.poweredExtraction: up to `amount` of `key` out of the grid of `pos`; what came out (or would).
pub fn extract(host: &mut dyn ServerHost, pos: Pos, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
    if amount <= 0 {
        return 0;
    }
    match mode {
        Actionable::Modulate => crate::storage::extract(host, crate::storage::Scope::Grid(pos), None, key, amount),
        Actionable::Simulate => {
            let has = crate::storage::simulate(host, crate::storage::Scope::Grid(pos), None, key, amount, false);
            crate::storage::power_allows(host.dimension(), pos, key, has)
        }
    }
}

/// The grid's stored AE and capacity (IEnergyService.getStoredPower / getMaxStoredPower), with its parts in other
/// levels. None off a grid.
pub fn energy(host: &dyn Host, pos: Pos) -> Option<Energy> {
    crate::net::grid_power(host.dimension(), pos).map(|(stored, capacity)| Energy { stored, capacity })
}

/// IEnergyService.extractAEPower: up to `ae` from the grid of `pos` (an online grid only); what came (or would).
pub fn extract_energy(host: &dyn Host, pos: Pos, ae: f64, mode: Actionable) -> f64 {
    extract_energy_in(host.dimension(), pos, ae, mode)
}

pub(crate) fn extract_energy_in(dim: &'static str, pos: Pos, ae: f64, mode: Actionable) -> f64 {
    if !(ae.is_finite() && ae > 0.0) {
        return 0.0;
    }
    match mode {
        Actionable::Modulate => crate::net::extract_power(dim, pos, ae),
        Actionable::Simulate => {
            if !crate::net::device_state(dim, pos).1 {
                return 0.0;
            }
            crate::net::grid_power(dim, pos).map_or(0.0, |(stored, _)| ae.min(stored.max(0.0)))
        }
    }
}

/// IEnergyService.injectPower: up to `ae` into the grid of `pos`, as far as there is room; what went in (or would).
pub fn inject_energy(host: &dyn Host, pos: Pos, ae: f64, mode: Actionable) -> f64 {
    inject_energy_in(host.dimension(), pos, ae, mode)
}

pub(crate) fn inject_energy_in(dim: &'static str, pos: Pos, ae: f64, mode: Actionable) -> f64 {
    if !(ae.is_finite() && ae > 0.0) {
        return 0.0;
    }
    match mode {
        Actionable::Modulate => crate::net::inject_power(dim, pos, ae),
        Actionable::Simulate => crate::net::grid_power(dim, pos).map_or(0.0, |(stored, cap)| ae.min((cap - stored).max(0.0))),
    }
}

static BATTERIES: std::sync::RwLock<Vec<(&'static str, f64, f64)>> = std::sync::RwLock::new(Vec::new());

/// An addon's powered item (`appeng.items.tools.powered.powersink.AEBasePoweredItem`): its AE `capacity` and the
/// charger's `charge_rate` a tick. AE2's charger takes it, it shows AE2's charge bar, and other mods charge it
/// through its FE capability. Energy Cards do not raise its capacity. Call it after registering the item.
pub fn register_powered_item(r: &mut dyn Registrar, item: &'static str, capacity: f64, charge_rate: f64) {
    if record_powered(item, capacity, charge_rate) {
        crate::powered::attach(r, item);
    }
}

/// False for AE2's own ids and for an item already recorded.
pub(crate) fn record_powered(item: &'static str, capacity: f64, charge_rate: f64) -> bool {
    let mut batteries = BATTERIES.write().unwrap_or_else(|e| e.into_inner());
    if item.starts_with("ae2:") || batteries.iter().any(|b| b.0 == item) {
        return false;
    }
    batteries.push((item, capacity, charge_rate));
    true
}

pub(crate) fn registered_battery(item: &str) -> Option<(f64, f64)> {
    BATTERIES.read().unwrap_or_else(|e| e.into_inner()).iter().find(|b| b.0 == item).map(|b| (b.1, b.2))
}

/// IAEItemPowerStorage.getAECurrentPower.
pub fn item_power(stack: &ItemStack) -> f64 {
    crate::world::item_power(stack)
}

/// Stores `ae` as the item's charge; the caller keeps it within the capacity.
pub fn set_item_power(stack: &mut ItemStack, ae: f64) {
    crate::world::set_item_power(stack, ae);
}

/// AE per FE (AEConfig `PowerRatios`): what one FE that a block's FE face took is worth in AE.
pub fn ae_per_fe() -> f64 {
    crate::net::ae_per_fe()
}

/// AEConfig `PowerRatios.UsageMultiplier` (PowerMultiplier.CONFIG): every AE a machine asks for is multiplied by it.
pub fn power_usage_multiplier() -> f64 {
    crate::config::config().power_usage_multiplier
}

/// IEnergyService.getIdlePowerUsage: the AE a tick the grid of `pos` draws idle (nodes and channels), its parts in
/// other levels included, as of the last rebuild. None off a grid.
pub fn idle_power(host: &dyn Host, pos: Pos) -> Option<f64> {
    crate::net::grid_idle(host.dimension(), pos)
}

/// AEItemKey.of: the key of an item stack (its id, damage, and other components).
pub fn key_of_stack(host: &dyn Host, stack: &ItemStack) -> AeKey {
    crate::cells::key_of(host, stack)
}

/// AEItemKey.toStack: `count` of an item key's item; None for another key type or an unknown item.
pub fn stack_of_key(host: &dyn Host, key: &AeKey, count: u32) -> Option<ItemStack> {
    crate::cells::stack_of(host, key, count)
}

/// AEKey.toTagGeneric as AE2-Sunrise saves keys: one string (an addon saves its keys with this, as AE2's cells do).
pub fn key_to_string(key: &AeKey) -> String {
    crate::cells::key_to_string(key)
}

/// AEKey.fromTagGeneric: a key saved with `key_to_string`; None for a malformed string or a key type not registered.
pub fn key_from_string(s: &str) -> Option<AeKey> {
    crate::cells::key_from_string(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_ratios_are_aes_defaults() {
        assert_eq!(ae_per_fe(), 2.0);
        assert_eq!(power_usage_multiplier(), 1.0);
    }

    #[test]
    fn a_registered_powered_item_has_its_battery() {
        assert_eq!(crate::world::item_battery("probe:battery"), None);
        assert!(record_powered("probe:battery", 500.0, 20.0));
        assert_eq!(crate::world::item_battery("probe:battery"), Some((500.0, 20.0)));
        assert!(!record_powered("probe:battery", 1.0, 1.0));
        assert!(!record_powered("ae2:stick", 1.0, 1.0));
        assert_eq!(crate::world::item_battery("ae2:stick"), None);
    }

    #[test]
    fn key_string_round_trip_matches_cells() {
        let item = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let encoded = key_to_string(&item);
        assert_eq!(encoded, crate::cells::key_to_string(&item));
        assert_eq!(key_from_string(&encoded), Some(item));

        let fluid = AeKey::fluid("minecraft:water", "");
        let f_encoded = key_to_string(&fluid);
        assert_eq!(f_encoded, crate::cells::key_to_string(&fluid));
        assert_eq!(key_from_string(&f_encoded), Some(fluid));

        assert_eq!(key_from_string(""), None);
        assert_eq!(key_from_string("^unknown:type^foo|0|0|"), None);
    }
}
