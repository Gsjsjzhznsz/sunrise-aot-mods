//! A full grid device node another mod's block is (lane s0-seam-storage; docs/addon-api.md, seam 5).
//!
//! `report_external_node` (above, Joeypc6's) joins a cable-like node: it carries channels and needs none. A device
//! node is what an addon machine is to AE2 (ME Requester's requester block, an ExtendedAE device without its own AE2
//! host): it takes one channel when `requires_channel` (GridFlags.REQUIRE_CHANNEL), draws its idle power, and is
//! active only with its channel and power. As with an external node, the block reports it every server tick; it joins
//! at the next rebuild and leaves 40 ticks after its last report, or at once on `remove_device_node`. A device node
//! carries no channels through itself (it ends a path, as AE2's devices do).
//!
//! The device then reaches its grid's storage, energy and crafting by its own position through `storage` and
//! `crafting`.
//!
//! Mirrors: `appeng.api.networking.GridHelper.createManagedNode`, `appeng.api.networking.IManagedGridNode`
//! (setFlags, setIdlePowerUsage, setOwningPlayer, setExposedOnSides, isActive, isPowered),
//! `appeng.api.networking.GridFlags.REQUIRE_CHANNEL`.

use super::{storage::GridStatus, Pos};
use mod_api::{Host, ServerHost};

/// The anvil name in a block entity's NBT (`components."minecraft:custom_name"`) as plain text.
pub(crate) use crate::autocraft::custom_name_in as custom_name_of;

/// A device node: AE2 builds the node from this each rebuild.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DeviceNode {
    /// The sides it connects on: bit i for side i, in Direction's 3D order down, up, north, south, west, east
    /// (IManagedGridNode.setExposedOnSides).
    pub sides: u8,
    /// AE per tick it draws while on its grid (IManagedGridNode.setIdlePowerUsage).
    pub idle_power: f64,
    /// Takes a channel and works only with one (GridFlags.REQUIRE_CHANNEL).
    pub requires_channel: bool,
    /// The player who placed it (IManagedGridNode.setOwningPlayer); kept for security terminals later.
    pub owner: Option<u128>,
}

impl DeviceNode {
    /// A device on `sides` that needs a channel and draws `idle_power` AE a tick, with no owner.
    pub fn new(sides: u8, idle_power: f64) -> Self {
        Self { sides, idle_power, requires_channel: true, owner: None }
    }

    /// The same node without the need for a channel (an addon block that only stores or relays power).
    pub fn without_channel(self) -> Self {
        Self { requires_channel: false, ..self }
    }

    /// The same node with its owner.
    pub fn owned_by(self, owner: u128) -> Self {
        Self { owner: Some(owner), ..self }
    }
}

/// The device node at `pos` in the host's level is there this tick (call it from the block's server tick).
pub fn report_device_node(host: &mut dyn ServerHost, pos: Pos, node: DeviceNode) {
    crate::net::report_device(host.dimension(), pos, node);
}

/// The device node at `pos` is gone (its block broken or unloaded): it leaves the grid at once.
pub fn remove_device_node(host: &mut dyn ServerHost, pos: Pos) {
    crate::net::remove_external(host.dimension(), pos);
}

/// What the device at `pos` is to its grid now (IManagedGridNode.isActive / isOnline); None when it isn't on one.
pub fn device_status(host: &dyn Host, pos: Pos) -> Option<GridStatus> {
    super::storage::grid_status(host, pos)
}

/// Whether `a` and `b` are on one grid as of the last rebuild (IGridNode.getGrid); false when either is on none.
pub fn same_grid(host: &dyn Host, a: Pos, b: Pos) -> bool {
    same_grid_in(host.dimension(), a, b)
}

fn same_grid_in(dimension: &'static str, a: Pos, b: Pos) -> bool {
    let grid = |pos| crate::net::device_state(dimension, pos).0;
    grid(a).is_some_and(|g| grid(b) == Some(g))
}

/// GridHelper.createConnection between two reported nodes: report every tick, gone 40 ticks later; unordered.
pub fn report_grid_link(host: &mut dyn ServerHost, a: Pos, b: Pos) {
    if let Some((a, b)) = link_ends(a, b) {
        crate::net::report_link(host.dimension(), a, b);
    }
}

/// The link is gone (an end broken, unpaired or out of range): it leaves at once.
pub fn remove_grid_link(host: &mut dyn ServerHost, a: Pos, b: Pos) {
    if let Some((a, b)) = link_ends(a, b) {
        crate::net::remove_link(host.dimension(), a, b);
    }
}

/// Whether the link joined its two nodes into one grid at the last rebuild.
pub fn grid_link_up(host: &dyn Host, a: Pos, b: Pos) -> bool {
    link_ends(a, b).is_some_and(|(a, b)| crate::net::link_up(host.dimension(), a, b))
}

/// The one key of a link: its ends in order; None for a node with itself.
fn link_ends(a: Pos, b: Pos) -> Option<(Pos, Pos)> {
    (a != b).then(|| (a.min(b), a.max(b)))
}

/// The block or hosted part at a node position, as the grid walk names it; None for air or an unloaded level.
pub fn node_block(host: &dyn Host, pos: Pos) -> Option<String> {
    let level = host.level(host.dimension())?;
    standing(crate::net::block_id(host, level, pos))
}

fn standing(block: String) -> Option<String> {
    (!matches!(block.as_str(), "" | "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")).then_some(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_node_builders() {
        let base = DeviceNode::new(0b111111, 2.5);
        assert_eq!(base.sides, 0b111111);
        assert_eq!(base.idle_power, 2.5);
        assert!(base.requires_channel);
        assert_eq!(base.owner, None);

        let passive = base.without_channel().owned_by(42);
        assert!(!passive.requires_channel);
        assert_eq!(passive.owner, Some(42));
    }

    #[test]
    fn device_status_matches_net_device_state_when_off_grid() {
        let pos = [999_999, 64, 999_999];
        let (grid, _, _) = crate::net::device_state("minecraft:overworld", pos);
        assert_eq!(grid, None);
    }

    #[test]
    fn same_grid_needs_both_nodes_on_one_grid() {
        let dim = "test:mr2_same_grid";
        let (a, b, c, off) = ([0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0]);
        assert!(!same_grid_in(dim, a, b));
        assert!(!same_grid_in(dim, off, off));
        crate::net::with_net(dim, |n| n.grid_of.extend([(a, 0), (b, 0), (c, 1)]));
        assert!(same_grid_in(dim, a, b));
        assert!(!same_grid_in(dim, a, c));
        assert!(!same_grid_in(dim, a, off));
        assert!(!same_grid_in(dim, off, a));
    }

    #[test]
    fn a_link_is_one_unordered_pair() {
        let (a, b) = ([0, 64, 0], [20, 64, 0]);
        assert_eq!(link_ends(a, b), Some((a, b)));
        assert_eq!(link_ends(b, a), Some((a, b)));
        assert_eq!(link_ends(a, a), None);
        assert!(!crate::net::link_up("test:eae3d_links", a, b));
    }

    #[test]
    fn node_block_names_nothing_for_air() {
        for air in ["", "minecraft:air", "minecraft:cave_air", "minecraft:void_air"] {
            assert_eq!(standing(air.to_owned()), None);
        }
        assert_eq!(standing("ae2:drive".to_owned()).as_deref(), Some("ae2:drive"));
    }
}
