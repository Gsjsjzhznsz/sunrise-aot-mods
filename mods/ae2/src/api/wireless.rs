//! Items linked to a grid at a Wireless Access Point, and that grid's storage and energy from any level
//! (docs/addon-api.md §14).
//!
//! Mirrors: `appeng.api.features.IGridLinkableHandler` / `GridLinkables.register`, and
//! `appeng.items.tools.powered.WirelessTerminalItem.getLinkedGrid`.

use super::{Actionable, AeKey, Pos};
use mod_api::{Host, ItemStack, ServerHost};
use std::sync::RwLock;

static LINKABLES: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

/// GridLinkables.register: the Wireless Access Point's link slot takes `item` and links it.
pub fn register_linkable(item: &'static str) {
    let mut items = LINKABLES.write().unwrap_or_else(|e| e.into_inner());
    if !items.contains(&item) {
        items.push(item);
    }
}

pub(crate) fn linkable(item: &str) -> bool {
    crate::powered::is_wireless_terminal(item) || LINKABLES.read().unwrap_or_else(|e| e.into_inner()).iter().any(|i| *i == item)
}

/// The access point a linked item names: its level's id and position.
pub fn link_of(stack: &ItemStack) -> Option<(String, Pos)> {
    crate::wireless::link_of(stack)
}

/// A loaded access point on a grid, in any level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkedNode {
    pub(crate) dim: &'static str,
    pub(crate) pos: Pos,
}

/// getLinkedGrid: the grid of the access point `link` (from `link_of`) names; None when its level is not loaded or
/// no access point on a grid stands there. Range and booster rules are the caller's.
pub fn linked_node(host: &dyn Host, link: &(String, Pos)) -> Option<LinkedNode> {
    let level = host.level(&link.0)?;
    let (dim, pos) = (crate::net::known_dim(&link.0)?, link.1);
    node_at(dim, pos, &crate::net::block_id(host, level, pos), crate::net::device_state(dim, pos).0.is_some())
}

fn node_at(dim: &'static str, pos: Pos, block: &str, on_grid: bool) -> Option<LinkedNode> {
    (block == crate::wireless::WAP && on_grid).then_some(LinkedNode { dim, pos })
}

/// Everything the linked grid stores, most first.
pub fn linked_list(host: &mut dyn ServerHost, node: LinkedNode) -> Vec<(AeKey, i64)> {
    crate::storage::contents_in(host, node.dim, crate::storage::Scope::Grid(node.pos), None)
}

/// StorageHelper.poweredInsert into the linked grid, as `storage::insert`.
pub fn linked_insert(host: &mut dyn ServerHost, node: LinkedNode, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
    if amount <= 0 {
        return 0;
    }
    let scope = crate::storage::Scope::Grid(node.pos);
    match mode {
        Actionable::Modulate => crate::storage::insert_in(host, node.dim, scope, None, key, amount),
        Actionable::Simulate => {
            let fits = crate::storage::simulate_in(host, node.dim, scope, None, key, amount, true);
            crate::storage::power_allows(node.dim, node.pos, key, fits)
        }
    }
}

/// StorageHelper.poweredExtraction from the linked grid, as `storage::extract`.
pub fn linked_extract(host: &mut dyn ServerHost, node: LinkedNode, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
    if amount <= 0 {
        return 0;
    }
    let scope = crate::storage::Scope::Grid(node.pos);
    match mode {
        Actionable::Modulate => crate::storage::extract_in(host, node.dim, scope, None, key, amount),
        Actionable::Simulate => {
            let has = crate::storage::simulate_in(host, node.dim, scope, None, key, amount, false);
            crate::storage::power_allows(node.dim, node.pos, key, has)
        }
    }
}

/// IEnergyService.extractAEPower on the linked grid, as `storage::extract_energy`.
pub fn linked_extract_energy(_host: &dyn Host, node: LinkedNode, ae: f64, mode: Actionable) -> f64 {
    super::storage::extract_energy_in(node.dim, node.pos, ae, mode)
}

/// IEnergyService.injectPower on the linked grid, as `storage::inject_energy`.
pub fn linked_inject_energy(_host: &dyn Host, node: LinkedNode, ae: f64, mode: Actionable) -> f64 {
    super::storage::inject_energy_in(node.dim, node.pos, ae, mode)
}

/// ICraftingService.isCraftable on the linked grid.
pub fn linked_is_craftable(_host: &dyn Host, node: LinkedNode, key: &AeKey) -> bool {
    crate::autocraft::craftables(node.dim, node.pos).0.contains(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Unloaded;
    impl Host for Unloaded {}
    mod_api::impl_host_areas!(Unloaded, except(entities));
    impl mod_api::prelude::EntitiesHost for Unloaded {
        fn entity(&self, _id: u32) -> Option<mod_api::EntityRef> {
            None
        }
        fn level(&self, _dimension: &str) -> Option<mod_api::LevelRef> {
            None
        }
    }

    #[test]
    fn the_access_point_links_a_registered_item_and_ae2s_terminals_alone() {
        let step = |item: &str| {
            let (mut input, mut output) = (Some(item.to_owned()), None);
            crate::wireless::link_step(&mut input, &mut output, |s: &String| linkable(s), |s| s.push_str(" linked"));
            output
        };
        assert_eq!(step("ae2:wireless_terminal").as_deref(), Some("ae2:wireless_terminal linked"));
        assert_eq!(step("probe:linkable"), None);
        register_linkable("probe:linkable");
        assert_eq!(step("probe:linkable").as_deref(), Some("probe:linkable linked"));
    }

    #[test]
    fn no_node_for_an_unloaded_level_or_another_block() {
        assert_eq!(linked_node(&Unloaded, &("minecraft:the_nether".to_owned(), [0, 64, 0])), None);
        assert_eq!(node_at("minecraft:overworld", [0, 64, 0], "minecraft:stone", true), None);
        assert_eq!(node_at("minecraft:overworld", [0, 64, 0], crate::wireless::WAP, false), None);
        assert!(node_at("minecraft:overworld", [0, 64, 0], crate::wireless::WAP, true).is_some());
    }
}
