//! `ItemMatterCluster`: the Matter Cluster's contents, the merge on pickup (`LudicrousEvents.clusterClustererererer`)
//! and the opener's step (`TileMatterClusterOpener.updateEntity`).
//!
//! The Java NBT moves into the stack's `minecraft:custom_data`, keeping its names:
//! `{clusteritems: {items: [{item: <stack>, count: <int>}], total: <int>}}`. An entry's `item` is the 26.3 stack
//! NBT (`id`, `components`) without its count; two entries are the same kind when those are equal
//! (`ItemStackWrapper.equals`: item, damage and tag).

use mod_api::*;

pub(crate) const ITEM: &str = "avaritia:matter_cluster";
pub(crate) const FULL_MODEL: &str = "avaritia:cluster_full";
pub(crate) const MASK_TINT: &str = "avaritia:cluster_mask";
pub(crate) const CUSTOM_DATA: &str = "minecraft:custom_data";
pub(crate) const MAINTAG: &str = "clusteritems";
pub(crate) const LISTTAG: &str = "items";
pub(crate) const ITEMTAG: &str = "item";
pub(crate) const COUNTTAG: &str = "count";
pub(crate) const MAINCOUNTTAG: &str = "total";
/// `MAX_NORMAL_CAPACITY`: 64 * 256.
pub(crate) const MAX_NORMAL_CAPACITY: i32 = 64 * 256;

/// A cluster's contents: each kind (its stack NBT without the count) and how many, in saved order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Contents {
    pub entries: Vec<(Compound, i32)>,
    pub total: i32,
}

fn k(s: &str) -> JavaString {
    s.into()
}

fn data(custom: Option<&Compound>) -> Option<&Compound> {
    match custom?.get(&k(MAINTAG))? {
        Tag::Compound(main) => Some(main),
        _ => None,
    }
}

fn int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&k(key)) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

fn listed(main: &Compound) -> impl Iterator<Item = (Option<&Compound>, i32)> {
    let entries = match main.get(&k(LISTTAG)) {
        Some(Tag::List(list)) => list.as_slice(),
        _ => &[],
    };
    entries.iter().filter_map(|entry| {
        let Tag::Compound(entry) = entry else { return None };
        let item = match entry.get(&k(ITEMTAG)) {
            Some(Tag::Compound(item)) => Some(item),
            _ => None,
        };
        Some((item, int(entry, COUNTTAG)))
    })
}

/// A stack's NBT as a kind: without its count.
pub(crate) fn kind(stack_nbt: &Compound) -> Compound {
    let mut c = stack_nbt.clone();
    c.remove(&k("count"));
    c
}

impl Contents {
    /// ItemMatterCluster.java:159-168.
    pub(crate) fn single(stack_nbt: &Compound, count: i32) -> Self {
        Self { entries: vec![(kind(stack_nbt), count)], total: count }
    }

    /// `getClusterData` and `getClusterSize`, from the stack's custom data. Entries without an `item` compound are
    /// skipped (Java skips items that no longer exist).
    pub(crate) fn read(custom: Option<&Compound>) -> Contents {
        let Some(main) = data(custom) else {
            return Contents::default();
        };
        let total = int(main, MAINCOUNTTAG);
        let mut entries: Vec<(Compound, i32)> = Vec::new();
        for (item, count) in listed(main) {
            let Some(item) = item else { continue };
            let item = kind(item);
            // A map keeps one entry per kind (the last read wins, as `HashMap.put`).
            match entries.iter_mut().find(|(i, _)| *i == item) {
                Some(slot) => slot.1 = count,
                None => entries.push((item, count)),
            }
        }
        Contents { entries, total }
    }

    /// `setClusterData`: the `clusteritems` compound to put in the custom data.
    pub(crate) fn write(&self) -> Compound {
        let list: Vec<Tag> = self
            .entries
            .iter()
            .map(|(item, count)| {
                let mut item = item.clone();
                item.insert(k("count"), Tag::Int(1));
                let mut e = Compound::new();
                e.insert(k(ITEMTAG), Tag::Compound(item));
                e.insert(k(COUNTTAG), Tag::Int(*count));
                Tag::Compound(e)
            })
            .collect();
        let mut main = Compound::new();
        main.insert(k(LISTTAG), Tag::List(list.into()));
        main.insert(k(MAINCOUNTTAG), Tag::Int(self.total));
        main
    }

    /// `isClusterFull`.
    pub(crate) fn is_full(&self) -> bool {
        self.total >= MAX_NORMAL_CAPACITY
    }

    fn add(&mut self, item: &Compound, count: i32) {
        match self.entries.iter_mut().find(|(i, _)| i == item) {
            Some(e) => e.1 += count,
            None => self.entries.push((item.clone(), count)),
        }
    }
}

/// `mergeClusters(donor, recipient)`: moves what fits from `donor` into `recipient`, up to the normal capacity.
/// Returns whether anything moved. A donor left with nothing is emptied (Java sets its stack size to 0).
pub(crate) fn merge(donor: &mut Contents, recipient: &mut Contents) -> bool {
    let (mut donorcount, mut recipientcount) = (donor.total, recipient.total);
    if donorcount == 0 || donorcount >= MAX_NORMAL_CAPACITY || recipientcount >= MAX_NORMAL_CAPACITY {
        return false;
    }
    while recipientcount < MAX_NORMAL_CAPACITY && donorcount > 0 {
        let Some((item, wrapcount)) = donor.entries.first().cloned() else { break };
        let count = (MAX_NORMAL_CAPACITY - recipientcount).min(wrapcount);
        recipient.add(&item, count);
        donorcount -= count;
        recipientcount += count;
        if wrapcount - count > 0 {
            donor.entries[0].1 = wrapcount - count;
        } else {
            donor.entries.remove(0);
        }
    }
    recipient.total = recipientcount;
    donor.total = donorcount;
    if donorcount <= 0 {
        donor.entries.clear();
    }
    true
}

/// `TileMatterClusterOpener.updateEntity`'s step. `limit_of` resolves a kind to the most of it one stack holds, or
/// `None` for an item that no longer exists (a removed mod): Java's `getClusterData` skips those, and its
/// `setClusterData` then writes the cluster back without them, so they are dropped here too, once a kind that
/// resolves comes out. With none that resolves, nothing comes out and the cluster is left as it was.
///
/// Java hands out the whole count as one oversized stack; 26.3 slots refuse counts above the stack's maximum, so
/// at most that much comes out and the rest stays in the cluster for the next step. Returns the kind and the count
/// taken; `cluster` keeps the rest (empty: the cluster is used up).
pub(crate) fn take_first(cluster: &mut Contents, limit_of: impl Fn(&Compound) -> Option<i32>) -> Option<(Compound, i32)> {
    let resolved: Vec<(Compound, i32, i32)> = cluster
        .entries
        .iter()
        .filter_map(|(item, count)| Some((item.clone(), *count, limit_of(item)?)))
        .collect();
    let (item, count, limit) = resolved.first().cloned()?;
    cluster.entries = resolved.into_iter().map(|(item, count, _)| (item, count)).collect();
    let n = count.min(limit.max(1));
    if n >= count {
        cluster.entries.remove(0);
    } else {
        cluster.entries[0].1 = count - n;
    }
    // `setClusterData(clusterInput, contents, sum of the counts)`.
    cluster.total = cluster.entries.iter().map(|(_, c)| *c).sum();
    Some((item, n))
}

/// The most of `stack` one slot holds: its `minecraft:max_stack_size` component as patched on this stack, else the
/// item's default.
pub(crate) fn stack_limit(host: &dyn Host, stack: &ItemStack) -> u32 {
    let limit = ComponentId::new("minecraft:max_stack_size")
        .and_then(|id| match ItemResource::of(stack).value(host, &id) {
            Some(Tag::Int(size)) => u32::try_from(size).ok().filter(|&n| n > 0),
            _ => None,
        });
    limit.or_else(|| host.max_stack_size(stack.item())).unwrap_or(64)
}

/// The stack's custom data, if any.
pub(crate) fn custom_data(stack: &ItemStack) -> Option<&Compound> {
    match stack.components()?.as_nbt().get(&k(CUSTOM_DATA)) {
        Some(Tag::Compound(c)) => Some(c),
        _ => None,
    }
}

pub(crate) fn total(stack: &ItemStack) -> i32 {
    total_in(custom_data(stack))
}

/// The total saved in custom data (`clusteritems.total`), 0 without one.
pub(crate) fn total_in(custom: Option<&Compound>) -> i32 {
    data(custom).map_or(0, |main| int(main, MAINCOUNTTAG))
}

fn name_key(total: i32) -> &'static str {
    match total.cmp(&MAX_NORMAL_CAPACITY) {
        std::cmp::Ordering::Less => "item.avaritia.matter_cluster",
        std::cmp::Ordering::Equal => "item.avaritia.matter_cluster.full",
        std::cmp::Ordering::Greater => "item.avaritia.matter_cluster.veryfull",
    }
}

fn capacity(total: i32) -> i32 {
    if total > MAX_NORMAL_CAPACITY { i32::MAX } else { MAX_NORMAL_CAPACITY }
}

pub(crate) fn mask_opacity(total: i32) -> f32 {
    (total as f32 / MAX_NORMAL_CAPACITY as f32).clamp(0.0, 1.0)
}

pub(crate) fn mask_tint(total: i32) -> u32 {
    let alpha = (255.0 * mask_opacity(total)).round() as u32;
    (alpha << 24) | 0x00FF_FFFF
}

/// ToolHelper.java:190-214.
fn stack_counts(count: i32, limit: u32) -> impl Iterator<Item = u32> {
    let count = count.max(0) as u32;
    let limit = limit.max(1);
    (0..count).step_by(limit as usize).map(move |offset| (count - offset).min(limit))
}

pub(crate) struct MatterCluster;

#[mod_api::sunrise_part]
impl ItemPart for MatterCluster {
    /// ItemMatterCluster.java:66-69, 320-329.
    fn item_name(&self, _cx: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        let count = event.stack.project().as_ref().map_or(0, total);
        let mut name = Text::translate(name_key(count), Vec::new());
        name.style.color = Some("red".to_owned());
        *event.name = Some(name);
    }

    /// ItemMatterCluster.java:269-288 and ToolHelper.java:176-184.
    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if total(event.stack) > MAX_NORMAL_CAPACITY {
            return Some(InteractionResult::Pass);
        }
        let HostSide::Server(host) = side else { return Some(InteractionResult::Consume) };
        let player = host.player(event.player)?;
        let level = host.level(host.dimension())?;
        let origin = player.entity().position(host)?.map(f64::floor);
        let slot = match event.hand {
            Hand::Main => player.selected_slot(host)? as u32,
            Hand::Off => 40,
        };
        let contents = Contents::read(custom_data(event.stack));
        // Refuse inconsistent saved counts that could spill a super-critical cluster through the normal path.
        if contents.entries.iter().map(|(_, count)| i64::from((*count).max(0))).sum::<i64>() > i64::from(MAX_NORMAL_CAPACITY) {
            return Some(InteractionResult::Fail);
        }
        // Java empties the cluster, then spawns each stack and does not take it back if a spawn fails
        // (ItemMatterCluster.java:279-288). Spawns are not undone with a transaction, so the slot is emptied first,
        // on its own: rolling the slot back after some drops had spawned would duplicate them.
        if player.set_inventory_slot(host, slot, None).is_err() {
            return Some(InteractionResult::Fail);
        }
        for (kind, count) in &contents.entries {
            let Some(mut drop) = ItemStack::from_nbt(host, kind) else { continue };
            for size in stack_counts(*count, stack_limit(host, &drop)) {
                if drop.set_count(size).is_err() {
                    continue;
                }
                let f = 0.7_f32;
                let Some([x, y, z]) = level.with_random(host, |rng| {
                    origin.map(|p| p + f64::from(rng.next_float() * f) + f64::from(1.0 - f) * 0.5)
                }) else {
                    continue;
                };
                let _ = level.spawn_item(host, x, y, z, drop.clone(), 10);
            }
        }
        Some(InteractionResult::Consume)
    }
}

/// ItemMatterCluster.java:73-99. The tooltip uses the saved list, including deleted items.
pub(crate) fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    let Some(stack) = event.stack.project() else { return };
    let Some(main) = data(custom_data(&stack)) else { return };
    let total = int(main, MAINCOUNTTAG);
    let counter = Text::literal(format!("{total}/{} ", capacity(total)))
        .append(Text::translate("tooltip.matter_cluster.counter", Vec::new()));
    let _ = event.lines.push(counter, u32::MAX);
    let _ = event.lines.push(Text::literal(""), u32::MAX);
    if host.modifiers().shift() {
        for (kind, count) in listed(main) {
            let name = kind.and_then(|kind| ItemStack::from_nbt(host, kind)).and_then(|stack| {
                let mut name = host.hover_name(&stack).ok()?;
                if name.style.color.is_none() {
                    let rarity = ComponentId::new("minecraft:rarity")
                        .and_then(|id| ItemResource::of(&stack).value(host, &id));
                    let color = match rarity {
                        Some(Tag::String(rarity)) => match rarity.to_string_lossy().as_str() {
                            "epic" => "light_purple",
                            "rare" => "aqua",
                            "uncommon" => "yellow",
                            _ => "white",
                        },
                        _ => "white",
                    };
                    name.style.color = Some(color.to_owned());
                }
                Some(name)
            });
            let name = name.unwrap_or_else(|| {
                let mut deleted = Text::literal("DELETED");
                deleted.style.color = Some("red".to_owned());
                deleted
            });
            let mut suffix = Text::literal(format!(" x {count}"));
            suffix.style.color = Some("gray".to_owned());
            let _ = event.lines.push(Text::literal("").append(name).append(suffix), u32::MAX);
        }
    } else {
        for key in ["tooltip.matter_cluster.desc", "tooltip.matter_cluster.desc3", "tooltip.matter_cluster.desc2"] {
            let mut hint = Text::translate(key, Vec::new());
            hint.style.color = Some("dark_gray".to_owned());
            hint.style.italic = Some(key.ends_with("desc2"));
            let _ = event.lines.push(hint, u32::MAX);
        }
    }
}

/// The stack with `contents` as its cluster data (other custom data kept).
pub(crate) fn with_contents(stack: &ItemStack, contents: &Contents) -> Option<ItemStack> {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut custom = match patch.get(&k(CUSTOM_DATA)) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    };
    custom.insert(k(MAINTAG), Tag::Compound(contents.write()));
    patch.insert(k(CUSTOM_DATA), Tag::Compound(custom));
    let mut out = stack.clone();
    out.set_components(patch).ok()?;
    Some(out)
}

/// Whether this touch would pick the item up, as `ItemEntity.playerTouch` decides after the hook: an earlier
/// listener's `True`/`False` wins, else the delay must be zero and the target unset or this player.
pub(crate) fn pickup_allowed(answer: TriState, delay: Option<i32>, target: Option<u128>, player: u128) -> bool {
    match answer {
        TriState::False => false,
        TriState::True => true,
        _ => delay == Some(0) && target.is_none_or(|t| t == player),
    }
}

/// `LudicrousEvents.clusterClustererererer` (Forge's `EntityItemPickupEvent`, which fires once the pickup delay is
/// over): a Matter Cluster picked up first pours what fits into the clusters in the player's main inventory, in slot
/// order; a cluster poured out entirely goes.
///
/// Sunrise inserts the stack it captured before this hook, whatever the hook leaves on the entity, so a merge that
/// moved anything vetoes this pickup: the remainder stays on the ground (with the merged-out part gone) and is
/// picked up as usual on a later touch, once no held cluster has room for it.
pub(crate) fn on_pickup(host: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
    let item = event.item;
    let Some(cluster_key) = crate::opener::CLUSTER.get().copied() else { return };
    if !pickup_allowed(*event.can_pickup, item.pickup_delay(&*host), item.target(&*host), event.player) {
        return;
    }
    let Some(ground) = item.with_stack(&*host, |s| s.project()).flatten() else { return };
    if ground.item() != cluster_key {
        return;
    }
    let mut donor = Contents::read(custom_data(&ground));
    if donor.is_full() {
        return;
    }
    let Some(player) = host.player(event.player) else { return };
    let held: Vec<(i32, ItemStack)> = player
        .with_inventory(&*host, |inv| {
            inv.iter()
                .take_while(|(slot, _)| *slot < 36)
                .filter(|(_, s)| s.item() == cluster_key)
                .filter_map(|(slot, s)| Some((slot as i32, s.project()?)))
                .collect()
        })
        .unwrap_or_default();
    let mut writes = Vec::new();
    for (slot, stack) in held {
        if donor.total <= 0 {
            break;
        }
        let mut recipient = Contents::read(custom_data(&stack));
        if merge(&mut donor, &mut recipient) {
            if let Some(new) = with_contents(&stack, &recipient) {
                writes.push((slot, new));
            }
        }
    }
    if writes.is_empty() {
        return;
    }
    let rest = if donor.total <= 0 { None } else { with_contents(&ground, &donor) };
    let uuid = event.player;
    let merged = host.transaction(|host, tx| {
        for (slot, new) in &writes {
            let place = ItemPlace::PlayerSlot { player: uuid, slot: *slot };
            if place.exchange(host, tx, &ItemResource::of(new), 1) != Ok(1) {
                return Err(());
            }
        }
        item.set_stack(host, rest.clone()).map_err(|_| ())
    });
    if merged.is_ok() {
        *event.can_pickup = TriState::False;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> Compound {
        let mut c = Compound::new();
        c.insert(k("id"), Tag::String(id.into()));
        c
    }

    fn cluster(entries: &[(&str, i32)]) -> Contents {
        let mut c = Contents::default();
        for (id, n) in entries {
            c.add(&item(id), *n);
            c.total += n;
        }
        c
    }

    #[test]
    fn contents_round_trip_through_the_custom_data() {
        let c = cluster(&[("minecraft:cobblestone", 3000), ("minecraft:dirt", 12)]);
        let mut custom = Compound::new();
        custom.insert(k(MAINTAG), Tag::Compound(c.write()));
        assert_eq!(Contents::read(Some(&custom)), c);
        assert_eq!(Contents::read(None), Contents::default());
        assert_eq!(Contents::read(Some(&Compound::new())).total, 0);
    }

    #[test]
    fn merging_fills_the_recipient_to_capacity() {
        let mut donor = cluster(&[("a", 10_000), ("b", 2_000)]);
        let mut recipient = cluster(&[("b", 6_000)]);
        assert!(merge(&mut donor, &mut recipient));
        assert_eq!(recipient.total, MAX_NORMAL_CAPACITY);
        assert_eq!(recipient.entries, vec![(item("b"), 6_384), (item("a"), 10_000)]);
        assert_eq!(donor.total, 12_000 - 10_384);
        assert_eq!(donor.entries, vec![(item("b"), 1_616)]);
    }

    #[test]
    fn a_small_donor_is_used_up() {
        let mut donor = cluster(&[("a", 5), ("c", 7)]);
        let mut recipient = cluster(&[("a", 1)]);
        assert!(merge(&mut donor, &mut recipient));
        assert_eq!(donor.total, 0);
        assert!(donor.entries.is_empty());
        assert_eq!(recipient.total, 13);
        assert_eq!(recipient.entries, vec![(item("a"), 6), (item("c"), 7)]);
    }

    #[test]
    fn full_clusters_do_not_merge() {
        let mut full = cluster(&[("a", MAX_NORMAL_CAPACITY)]);
        let mut small = cluster(&[("b", 3)]);
        assert!(!merge(&mut full, &mut small));
        assert!(!merge(&mut small, &mut full));
        let mut empty = Contents::default();
        assert!(!merge(&mut empty, &mut small));
        assert_eq!(small.total, 3);
    }

    #[test]
    fn names_icons_and_counters_switch_at_the_java_thresholds() {
        let max = MAX_NORMAL_CAPACITY;
        assert_eq!(name_key(max - 1), "item.avaritia.matter_cluster");
        assert_eq!(name_key(max), "item.avaritia.matter_cluster.full");
        assert_eq!(name_key(max + 1), "item.avaritia.matter_cluster.veryfull");
        assert_eq!(capacity(max), max);
        assert_eq!(capacity(max + 1), i32::MAX);
        assert_eq!(mask_tint(0), 0x00FF_FFFF);
        assert_eq!(mask_tint(max / 2), 0x80FF_FFFF);
        assert_eq!(mask_tint(max), u32::MAX);
        assert_eq!(mask_tint(i32::MAX), u32::MAX);
    }

    #[test]
    fn a_rewrapped_output_keeps_components_and_the_count_remaining_at_break() {
        let mut output = item("minecraft:diamond_pickaxe");
        let components = Compound::from([(k("minecraft:damage"), Tag::Int(45))]);
        output.insert(k("components"), Tag::Compound(components.clone()));
        output.insert(k("count"), Tag::Int(1));
        let wrapped = Contents::single(&output, 17);
        let custom = Compound::from([(k(MAINTAG), Tag::Compound(wrapped.write()))]);
        let contents = Contents::read(Some(&custom));
        assert_eq!(contents.total, 17);
        assert_eq!(contents.entries, vec![(kind(&output), 17)]);
        assert_eq!(contents.entries[0].0.get(&k("components")), Some(&Tag::Compound(components)));
    }

    #[test]
    fn right_click_splits_contents_by_their_own_stack_limit() {
        assert_eq!(stack_counts(130, 64).collect::<Vec<_>>(), [64, 64, 2]);
        assert_eq!(stack_counts(32, 16).collect::<Vec<_>>(), [16, 16]);
        assert_eq!(stack_counts(3, 1).collect::<Vec<_>>(), [1, 1, 1]);
        assert_eq!(stack_counts(0, 64).next(), None);
    }

    #[test]
    fn tooltip_reads_each_saved_entry_even_when_the_item_is_gone() {
        let mut missing = Compound::new();
        missing.insert(k(COUNTTAG), Tag::Int(7));
        let mut main = cluster(&[("a", 1), ("a", 2)]).write();
        let Some(Tag::List(list)) = main.get_mut(&k(LISTTAG)) else { panic!("missing cluster list") };
        list.push(list[0].clone());
        list.push(Tag::Compound(missing));
        let listed: Vec<_> = listed(&main).map(|(item, count)| (item.is_some(), count)).collect();
        assert_eq!(listed, [(true, 3), (true, 3), (false, 7)]);
        let mut custom = Compound::new();
        custom.insert(k(MAINTAG), Tag::Compound(main));
        assert_eq!(Contents::read(Some(&custom)).entries, [(item("a"), 3)]);
    }

    #[test]
    fn the_opener_takes_a_stack_at_a_time() {
        let mut c = cluster(&[("a", 130), ("b", 3)]);
        let max = |_: &Compound| Some(64);
        assert_eq!(take_first(&mut c, max), Some((item("a"), 64)));
        assert_eq!(c.total, 69);
        assert_eq!(take_first(&mut c, max), Some((item("a"), 64)));
        assert_eq!(take_first(&mut c, max), Some((item("a"), 2)));
        assert_eq!(take_first(&mut c, max), Some((item("b"), 3)));
        assert_eq!(c.total, 0);
        assert_eq!(take_first(&mut c, max), None);
    }

    #[test]
    fn the_opener_drops_kinds_that_no_longer_exist() {
        let mut c = cluster(&[("gone", 10), ("a", 20), ("gone2", 5), ("b", 3)]);
        let limit = |i: &Compound| (*i == item("a") || *i == item("b")).then_some(16);
        assert_eq!(take_first(&mut c, limit), Some((item("a"), 16)));
        assert_eq!(c.entries, vec![(item("a"), 4), (item("b"), 3)]);
        assert_eq!(c.total, 7);
        let mut lost = cluster(&[("gone", 10)]);
        let before = lost.clone();
        assert_eq!(take_first(&mut lost, limit), None);
        assert_eq!(lost, before);
    }

    #[test]
    fn the_opener_uses_each_kinds_own_limit() {
        let mut c = cluster(&[("pearl", 40)]);
        assert_eq!(take_first(&mut c, |_| Some(16)), Some((item("pearl"), 16)));
        assert_eq!(take_first(&mut c, |_| Some(0)), Some((item("pearl"), 1)));
        assert_eq!(c.total, 23);
    }

    #[test]
    fn pickup_follows_the_answer_delay_and_target() {
        let me = 7u128;
        assert!(pickup_allowed(TriState::Default, Some(0), None, me));
        assert!(pickup_allowed(TriState::Default, Some(0), Some(me), me));
        assert!(!pickup_allowed(TriState::Default, Some(0), Some(8), me));
        assert!(!pickup_allowed(TriState::Default, Some(5), None, me));
        assert!(!pickup_allowed(TriState::Default, None, None, me));
        assert!(!pickup_allowed(TriState::False, Some(0), None, me));
        assert!(pickup_allowed(TriState::True, Some(5), Some(8), me));
    }

    #[test]
    fn kinds_ignore_the_count() {
        let mut a = item("x");
        a.insert(k("count"), Tag::Int(5));
        assert_eq!(kind(&a), item("x"));
    }
}
