//! `ItemMatterCluster.makeClusters` / `makeCluster` / `setClusterData` and `ToolHelper.collateMatterCluster`: the
//! hammer's, destroyer's and axe clearing's drops packed into Matter Clusters of at most 64 × 256 items.
//!
//! The packing (collate, split at capacity) is the tools'; the NBT is `crate::cluster`'s single codec
//! (`Contents`, Java's `clusteritems` layout in `minecraft:custom_data`), the same one the merge on pickup and the
//! Cluster Opener read.

use crate::cluster::{self as codec, Contents};
use mod_api::*;

/// `MAX_NORMAL_CAPACITY`: the most a cluster made by the tools holds.
pub(crate) const MAX_NORMAL_CAPACITY: u32 = codec::MAX_NORMAL_CAPACITY as u32;

/// `collateMatterCluster`: equal stacks (`ItemStackWrapper.equals`: item, damage and tag, here item and components)
/// summed, in the order each first came.
pub(crate) fn collate<K: Clone>(input: impl IntoIterator<Item = (K, u32)>, same: impl Fn(&K, &K) -> bool) -> Vec<(K, u32)> {
    let mut out: Vec<(K, u32)> = Vec::new();
    for (k, n) in input {
        match out.iter_mut().find(|(o, _)| same(o, &k)) {
            Some((_, total)) => *total = total.saturating_add(n),
            None => out.push((k, n)),
        }
    }
    out
}

/// `makeClusters`: fill a cluster to `MAX_NORMAL_CAPACITY`, start the next; a part-full last one too.
pub(crate) fn make_clusters<K: Clone>(collated: Vec<(K, u32)>, same: impl Fn(&K, &K) -> bool) -> Vec<Vec<(K, u32)>> {
    let mut clusters = Vec::new();
    let mut current: Vec<(K, u32)> = Vec::new();
    let mut total = 0u32;
    for (k, mut left) in collated {
        while left > 0 {
            let n = (MAX_NORMAL_CAPACITY - total).min(left);
            match current.iter_mut().find(|(o, _)| same(o, &k)) {
                Some((_, c)) => *c += n,
                None => current.push((k.clone(), n)),
            }
            total += n;
            left -= n;
            if total == MAX_NORMAL_CAPACITY {
                clusters.push(std::mem::take(&mut current));
                total = 0;
            }
        }
    }
    if total > 0 {
        clusters.push(current);
    }
    clusters
}

/// `setClusterData`'s contents: each kind (its stack NBT, the count dropped) and how many.
pub(crate) fn contents_of(entries: impl IntoIterator<Item = (Compound, u32)>) -> Contents {
    let mut c = Contents::default();
    for (nbt, n) in entries {
        let kind = codec::kind(&nbt);
        let n = n as i32;
        match c.entries.iter_mut().find(|(k, _)| *k == kind) {
            Some(e) => e.1 += n,
            None => c.entries.push((kind, n)),
        }
        c.total += n;
    }
    c
}

/// `makeCluster` + `setClusterData`: a Matter Cluster holding `contents`.
pub(crate) fn cluster_stack(host: &dyn Host, cluster: ItemKey, contents: &[(ItemStack, u32)]) -> Option<ItemStack> {
    let contents = contents_of(contents.iter().filter_map(|(stack, count)| Some((stack.to_nbt(host)?, *count))));
    codec::with_contents(&ItemStack::of(cluster), &contents)
}

/// The drops kept during an area break, packed into clusters.
pub(crate) fn clusters_of(host: &dyn Host, cluster: ItemKey, drops: Vec<ItemStack>) -> Vec<ItemStack> {
    let same = |a: &ItemStack, b: &ItemStack| a.same_item(b) && a.same_components(b);
    let collated = collate(drops.into_iter().map(|s| {
        let n = s.count();
        (s, n)
    }), same);
    make_clusters(collated, same).iter().filter_map(|c| cluster_stack(host, cluster, c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eq(a: &&str, b: &&str) -> bool {
        a == b
    }

    #[test]
    fn collates_in_first_seen_order() {
        let c = collate([("cobble", 1), ("dirt", 2), ("cobble", 3)], eq);
        assert_eq!(c, vec![("cobble", 4), ("dirt", 2)]);
    }

    #[test]
    fn one_cluster_when_it_fits() {
        let cl = make_clusters(vec![("cobble", 100), ("dirt", 50)], eq);
        assert_eq!(cl, vec![vec![("cobble", 100), ("dirt", 50)]]);
    }

    #[test]
    fn splits_at_the_capacity() {
        let cl = make_clusters(vec![("cobble", MAX_NORMAL_CAPACITY - 10), ("dirt", 30)], eq);
        assert_eq!(cl.len(), 2);
        assert_eq!(cl[0], vec![("cobble", MAX_NORMAL_CAPACITY - 10), ("dirt", 10)]);
        assert_eq!(cl[1], vec![("dirt", 20)]);
        let big = make_clusters(vec![("stone", MAX_NORMAL_CAPACITY * 2)], eq);
        assert_eq!(big, vec![vec![("stone", MAX_NORMAL_CAPACITY)], vec![("stone", MAX_NORMAL_CAPACITY)]]);
        assert!(make_clusters::<&str>(vec![], eq).is_empty());
    }

    #[test]
    fn a_full_hammer_area_fits_in_one_cluster() {
        // The biggest hammer area is 16 × 16 × 16 = 4096 blocks; with fortune it may drop more.
        let cl = make_clusters(vec![("stone", 4096)], eq);
        assert_eq!(cl.len(), 1);
    }

    fn stack_nbt(id: &str, count: i32) -> Compound {
        Compound::from([("id".into(), Tag::String(id.into())), ("count".into(), Tag::Int(count))])
    }

    /// What the hammer packs is what the machines read: merged on pickup and taken out by the opener.
    #[test]
    fn hammer_clusters_merge_and_open_with_the_machines_codec() {
        let same = |a: &Compound, b: &Compound| codec::kind(a) == codec::kind(b);
        let drops = vec![(stack_nbt("minecraft:cobblestone", 1), 10_000), (stack_nbt("minecraft:dirt", 64), 200), (stack_nbt("minecraft:cobblestone", 1), 7_000)];
        let clusters = make_clusters(collate(drops, same), same);
        assert_eq!(clusters.len(), 2);
        let written: Vec<Compound> = clusters
            .iter()
            .map(|c| {
                let mut custom = Compound::new();
                custom.insert(codec::MAINTAG.into(), Tag::Compound(contents_of(c.iter().cloned()).write()));
                custom
            })
            .collect();
        let mut first = Contents::read(Some(&written[0]));
        let mut second = Contents::read(Some(&written[1]));
        assert!(first.is_full());
        assert_eq!(first.entries, vec![(codec::kind(&stack_nbt("minecraft:cobblestone", 1)), 16_384)]);
        assert_eq!(second.total, 17_200 - 16_384);
        assert_eq!(second.entries[0], (codec::kind(&stack_nbt("minecraft:cobblestone", 1)), 616));
        assert_eq!(second.entries[1], (codec::kind(&stack_nbt("minecraft:dirt", 1)), 200));

        // A full donor does not merge; the part-full one pours into a small cluster from the machines.
        let mut small = Contents::read(Some(&written[1]));
        assert!(!codec::merge(&mut first, &mut small));
        let mut recipient = contents_of([(stack_nbt("minecraft:dirt", 1), 5)]);
        assert!(codec::merge(&mut second, &mut recipient));
        assert_eq!(second.total, 0);
        assert_eq!(recipient.total, 821);
        assert_eq!(recipient.entries, vec![(codec::kind(&stack_nbt("minecraft:dirt", 1)), 205), (codec::kind(&stack_nbt("minecraft:cobblestone", 1)), 616)]);

        // The opener hands the first kind out a stack at a time.
        let (kind, n) = codec::take_first(&mut recipient, |_| Some(64)).unwrap();
        assert_eq!((kind, n), (codec::kind(&stack_nbt("minecraft:dirt", 1)), 64));
        assert_eq!(recipient.total, 821 - 64);
    }
}
