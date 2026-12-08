//! `BlockMatterClusterOpener` and `TileMatterClusterOpener`: the Matter Cluster Decompressor.
//!
//! - Every face takes Matter Clusters into slot 0 and gives up slot 1's output. Java split this in two: vanilla
//!   hoppers saw only the input (ISidedInventory), and GTNHLib's `ItemSource` offered the output to pipes. 26.3 has
//!   one `ITEMS` capability for both, so the port takes the half that keeps the machine automatable: input in,
//!   output out. (Input-only would let a hopper below pull clusters back out unopened and leave the output stuck.)
//! - Each tick with slot 1 empty, the cluster's first kind that still exists comes out (`cluster::take_first`), at
//!   most a stack (by that stack's own limit) at a time; a used-up cluster goes. Kinds whose item no longer exists
//!   are dropped, as Java's `getClusterData` skips them.
//! - The fluid side (AE2 Fluid Crafting's fluid drops) has no 26.3 counterpart and is left out.
//! - Breaking it drops the input as-is and wraps the output back into a cluster.

use crate::cluster::{self, Contents};
use mod_api::*;
use std::sync::OnceLock;

pub(crate) const BLOCK: &str = "avaritia:cluster_opener";
pub(crate) const MENU: &str = "avaritia:cluster_opener";
pub(crate) const INPUT: usize = 0;
pub(crate) const OUTPUT: usize = 1;
// The removal hook cannot resolve an ItemKey to NBT. Keep the output's kind next to the live slot.
const OUTPUT_KIND: &str = "OutputKind";

/// The Matter Cluster's key, for `can_place_item` (which has no Host).
pub(crate) static CLUSTER: OnceLock<ItemKey> = OnceLock::new();

pub(crate) fn container() -> ModContainer {
    ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| vec![INPUT, OUTPUT]),
        inputs: vec![INPUT],
        outputs: vec![OUTPUT],
        // `getInventoryStackLimit` 1: one cluster at a time.
        insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty],
        menu: Some(MENU.to_owned()),
    }
}

/// `isItemValidForSlot(0, ...)`: only Matter Clusters go in.
pub(crate) fn can_place(event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
    if event.slot != INPUT {
        return Some(false);
    }
    Some(CLUSTER.get().is_some_and(|k| event.stack.item() == *k) && event.entity.items.get(INPUT).is_none_or(Option::is_none))
}

/// The menu's cluster slot takes only Matter Clusters, one at a time (ModularUI's slot asks
/// `isItemValidForSlot`; `getInventoryStackLimit` is 1).
pub(crate) fn slot_rules(event: &mut MenuSlotRulesEvent<'_>) {
    if event.menu == MENU && event.container == MenuContainer::Main && event.slot == INPUT {
        event.may_place &= CLUSTER.get().is_some_and(|k| event.stack.item() == *k);
        event.max_stack = event.max_stack.min(1);
    }
}

/// `updateEntity`. The cluster's remainder and the output are written in one transaction: if either slot refuses
/// its stack, neither changes.
pub(crate) fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((input, output_empty, legacy_output, handle)) = event
        .subject
        .with_view(|view| {
            let output = view.item_slot(OUTPUT as u32);
            let output_empty = output.is_none();
            let input = if output_empty { view.item_slot(INPUT as u32).and_then(|s| s.to_owned()) } else { None };
            let legacy_output = if view.nbt().get(&OUTPUT_KIND.into()).is_none() {
                output.and_then(|s| s.to_owned())
            } else {
                None
            };
            (input, output_empty, legacy_output, view.handle())
        })
    else {
        return;
    };
    if !output_empty {
        // Migrate an output saved before this mod version, leaving opaque outputs alone.
        if let Some(output) = legacy_output {
            let host = event.subject.host();
            if let Some(nbt) = output.to_nbt(host) {
                event.subject.with_view(|mut view| {
                    view.set_nbt(OUTPUT_KIND.into(), Some(Tag::Compound(cluster::kind(&nbt))));
                });
                let _ = handle.set_changed(event.subject.host());
            }
        }
        return;
    }
    let Some(input) = input else { return };
    let mut contents = Contents::read(cluster::custom_data(&input));
    let host = event.subject.host();
    let limit_of = |kind: &Compound| {
        let stack = ItemStack::from_nbt(&*host, kind)?;
        Some(cluster::stack_limit(&*host, &stack) as i32)
    };
    let Some((kind, n)) = cluster::take_first(&mut contents, limit_of) else { return };
    let Some(mut out) = ItemStack::from_nbt(&*host, &kind) else { return };
    if out.set_count(n as u32).is_err() {
        return;
    }
    let rest = if contents.entries.is_empty() {
        None
    } else {
        let Some(rest) = cluster::with_contents(&input, &contents) else { return };
        Some(rest)
    };
    let done = event.subject.transaction(|scope, _| -> Result<(), ()> {
        scope
            .with_view(|mut view| -> Result<(), ()> {
                view.set_item_slot(OUTPUT as u32, Some(out)).map_err(|_| ())?;
                view.set_item_slot(INPUT as u32, rest).map_err(|_| ())?;
                view.set_nbt(OUTPUT_KIND.into(), Some(Tag::Compound(kind)));
                Ok(())
            })
            .ok_or(())?
    });
    if done.is_ok() {
        let _ = handle.set_changed(event.subject.host());
    }
}

/// BlockMatterClusterOpener.java:64-69 and TileMatterClusterOpener.java:155-167.
pub(crate) fn before_removal(event: &mut PreRemoveSideEffectsEvent<'_>) {
    let pos = [event.pos.x, event.pos.y, event.pos.z].map(|p| f64::from(p) + 0.5);
    event.effects.set_keep_contents(true);
    if let Some(input) = event.entity.copy_item_slot(INPUT as u32)
        && event.effects.spawn_item(input.clone(), pos, None).is_err()
    {
        let _ = event.effects.drop_slot(Some(input));
    }
    if let Some(output) = event.entity.copy_item_slot(OUTPUT as u32) {
        let wrapped = match (CLUSTER.get(), event.entity.nbt().get(&OUTPUT_KIND.into())) {
            (Some(&key), Some(Tag::Compound(kind))) => {
                cluster::with_contents(&ItemStack::of(key), &Contents::single(kind, output.count() as i32))
            }
            _ => None,
        };
        if !wrapped.is_some_and(|stack| event.effects.spawn_item(stack, pos, None).is_ok()) {
            let _ = event.effects.drop_slot(Some(output));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_side_feeds_clusters_and_takes_the_output() {
        let c = container();
        assert!(c.faces.iter().all(|f| f == &vec![INPUT, OUTPUT]));
        assert_eq!(c.inputs, vec![INPUT]);
        assert_eq!(c.outputs, vec![OUTPUT]);
        assert_eq!(c.insert_rules[INPUT], ModContainerInsertRule::OnlyWhenEmpty);
    }
}
