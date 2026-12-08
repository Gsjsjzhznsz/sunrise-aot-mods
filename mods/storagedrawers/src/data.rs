//! A drawer block's storage (TileEntityDrawers, TileEntityDrawersStandard, TileEntityDrawersComp, DrawerData,
//! CompDrawerData, DefaultStorageProvider), as an owned model read from and written to the block entity's compound.
//!
//! The compound keeps the 1.7.10 keys (`writeToPortableNBT`): `Cap`, `Upgrades` (`Slot` + the stack), `Lock`, `Shr`,
//! `Qua`, `Own`, `HideUp`, `Slots` (each the stored stack with its `Count`), `MatS`/`MatF`/`MatT`, `Tape`,
//! `CustomName`, and for compacting drawers `Count` (the pooled count) and `Conv0..2`. Item stacks use 26.3's item
//! NBT (`id`, `count`, `components`), with the stored amount in `Count` beside it.

use crate::config;
use crate::util::*;
use mod_api::*;

pub(crate) const LOCK_POPULATED: u8 = 1;
pub(crate) const LOCK_EMPTY: u8 = 2;

/// What kind of drawer block this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Standard { count: usize, half: bool, framed: bool },
    Compacting,
}

impl Kind {
    pub(crate) fn of(block: &str) -> Option<Kind> {
        let p = block.strip_prefix("storagedrawers:")?;
        if p == "compacting_drawers_3" {
            return Some(Kind::Compacting);
        }
        let framed = p.starts_with("framed_");
        let rest = p.strip_prefix("framed_").unwrap_or_else(|| p.split_once('_').map_or(p, |(_, r)| r));
        let rest = if !framed && rest.starts_with("oak_") { &rest[4..] } else { rest };
        let (half, n) = if let Some(n) = rest.strip_prefix("full_drawers_") {
            (false, n)
        } else if let Some(n) = rest.strip_prefix("half_drawers_") {
            (true, n)
        } else {
            return None;
        };
        let count = n.parse().ok().filter(|c| matches!(c, 1 | 2 | 4))?;
        if half && count == 1 {
            return None;
        }
        Some(Kind::Standard { count, half, framed })
    }

    pub(crate) fn drawer_count(self) -> usize {
        match self {
            Kind::Standard { count, .. } => count,
            Kind::Compacting => 3,
        }
    }

    pub(crate) fn half(self) -> bool {
        matches!(self, Kind::Standard { half: true, .. })
    }

    pub(crate) fn framed(self) -> bool {
        matches!(self, Kind::Standard { framed: true, .. })
    }

    /// The config section (`fulldrawers1` ... `compdrawers`).
    pub(crate) fn config_name(self) -> &'static str {
        match self {
            Kind::Compacting => "compdrawers",
            Kind::Standard { count: 1, .. } => "fulldrawers1",
            Kind::Standard { count: 2, half: false, .. } => "fulldrawers2",
            Kind::Standard { count: 4, half: false, .. } => "fulldrawers4",
            Kind::Standard { count: 2, half: true, .. } => "halfdrawers2",
            Kind::Standard { .. } => "halfdrawers4",
        }
    }
}

/// An upgrade item, by its 26.3 id (ItemUpgrade metas 2..8 and the others).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Upgrade {
    Storage(u8),
    Status(u8),
    Void,
    Creative(u8),
    Redstone(u8),
    Downgrade,
}

pub(crate) const STORAGE_NAMES: [&str; 9] = ["", "", "iron", "gold", "obsidian", "diamond", "emerald", "ruby", "tanzanite"];

impl Upgrade {
    pub(crate) fn of(id: &str) -> Option<Upgrade> {
        let p = id.strip_prefix("storagedrawers:upgrade_")?;
        if let Some(i) = STORAGE_NAMES.iter().position(|n| !n.is_empty() && *n == p) {
            return Some(Upgrade::Storage(i as u8));
        }
        Some(match p {
            "status_1" => Upgrade::Status(1),
            "status_2" => Upgrade::Status(2),
            "void" => Upgrade::Void,
            "creative_store" => Upgrade::Creative(0),
            "creative_vend" => Upgrade::Creative(1),
            "redstone_combined" => Upgrade::Redstone(0),
            "redstone_max" => Upgrade::Redstone(1),
            "redstone_min" => Upgrade::Redstone(2),
            "downgrade" => Upgrade::Downgrade,
            _ => return None,
        })
    }
}

/// One drawer slot of a standard drawer: the stored item (count 1) and how many.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Slot {
    pub item: Option<ItemStack>,
    pub count: i32,
    /// The item's stack limit, read with the item.
    pub limit: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawer {
    pub kind: Kind,
    pub slots: Vec<Slot>,
    /// Compacting: the pooled count in the smallest unit, and each tier's conversion rate to it.
    pub pooled: i32,
    pub conv: [i32; 3],
    /// The base stacks per slot (`Cap`, setDrawerCapacity from the block's config).
    pub cap: i32,
    pub upgrades: [Option<ItemStack>; 5],
    pub upgrade_kinds: [Option<Upgrade>; 5],
    pub lock: u8,
    pub shrouded: bool,
    pub quantified: bool,
    pub owner: Option<u128>,
    pub hide_upgrade: bool,
    pub taped: bool,
    pub mat_side: Option<ItemStack>,
    pub mat_front: Option<ItemStack>,
    pub mat_trim: Option<ItemStack>,
    pub custom_name: Option<String>,
}

impl Drawer {
    pub(crate) fn new(kind: Kind, cap: i32) -> Drawer {
        Drawer {
            kind,
            slots: vec![Slot::default(); kind.drawer_count()],
            pooled: 0,
            conv: [0; 3],
            cap,
            upgrades: Default::default(),
            upgrade_kinds: [None; 5],
            lock: 0,
            shrouded: false,
            quantified: false,
            owner: None,
            hide_upgrade: false,
            taped: false,
            mat_side: None,
            mat_front: None,
            mat_trim: None,
            custom_name: None,
        }
    }

    // ---- NBT

    pub(crate) fn load(kind: Kind, nbt: &Compound) -> Drawer {
        let default_cap = config::base_storage(kind);
        let cap = if nbt.contains_key(&java("Cap")) { get_i(nbt, "Cap", default_cap) } else { default_cap };
        let mut d = Drawer::new(kind, cap.max(1));
        if let Some(Tag::List(list)) = nbt.get(&java("Upgrades")) {
            for t in list.iter() {
                if let Tag::Compound(c) = t {
                    let slot = get_i(c, "Slot", 0).clamp(0, 4) as usize;
                    if let Some(s) = stack_from_nbt(c) {
                        d.upgrade_kinds[slot] = Upgrade::of(&stack_id(&s));
                        d.upgrades[slot] = with_count(&s, 1);
                    }
                }
            }
        }
        d.lock = get_i(nbt, "Lock", 0) as u8;
        d.shrouded = get_b(nbt, "Shr");
        d.quantified = get_b(nbt, "Qua");
        d.owner = uuid_of(nbt.get(&java("Own")));
        d.hide_upgrade = get_b(nbt, "HideUp");
        d.taped = get_b(nbt, "Tape");
        d.custom_name = get_s(nbt, "CustomName").filter(|s| !s.is_empty());
        let stack = |k: &str| get_c(nbt, k).and_then(|c| stack_from_nbt(c)).and_then(|s| with_count(&s, 1));
        d.mat_side = stack("MatS");
        d.mat_front = stack("MatF");
        d.mat_trim = stack("MatT");
        if let Some(Tag::List(list)) = nbt.get(&java("Slots")) {
            for (i, t) in list.iter().enumerate().take(d.slots.len()) {
                let Tag::Compound(c) = t else { continue };
                if let Some(s) = stack_from_nbt(c) {
                    let limit = get_i(c, "Lim", 64).clamp(1, 99);
                    d.slots[i] = Slot { item: with_count(&s, 1), count: get_i(c, "Count", 0).max(0), limit };
                }
            }
        }
        if kind == Kind::Compacting {
            d.pooled = get_i(nbt, "Count", 0).max(0);
            for i in 0..3 {
                d.conv[i] = get_i(nbt, &format!("Conv{i}"), 0).max(0);
            }
            for s in &mut d.slots {
                s.count = 0;
            }
        }
        d
    }

    pub(crate) fn save(&self) -> Compound {
        let mut nbt = Compound::new();
        set_i(&mut nbt, "Cap", self.cap);
        let mut ups = Vec::new();
        for (i, u) in self.upgrades.iter().enumerate() {
            if let Some(s) = u
                && let Some(mut c) = stack_to_nbt(s)
            {
                c.insert(java("Slot"), Tag::Byte(i as i8));
                ups.push(Tag::Compound(c));
            }
        }
        nbt.insert(java("Upgrades"), Tag::List(ups.into()));
        set_i(&mut nbt, "Lock", i32::from(self.lock));
        set_b(&mut nbt, "Shr", self.shrouded);
        set_b(&mut nbt, "Qua", self.quantified);
        match self.owner {
            Some(o) => {
                nbt.insert(java("Own"), uuid_tag(o));
            }
            None => {
                nbt.insert(java("Own"), Tag::IntArray(Vec::new().into()));
            }
        }
        set_b(&mut nbt, "HideUp", self.hide_upgrade);
        set_b(&mut nbt, "Tape", self.taped);
        set_s(&mut nbt, "CustomName", self.custom_name.as_deref().unwrap_or(""));
        let mut slots = Vec::new();
        for s in &self.slots {
            let mut c = s.item.as_ref().and_then(|i| stack_to_nbt(i)).unwrap_or_default();
            if s.item.is_some() {
                set_i(&mut c, "Lim", s.limit);
                if self.kind != Kind::Compacting {
                    set_i(&mut c, "Count", s.count);
                }
            }
            slots.push(Tag::Compound(c));
        }
        nbt.insert(java("Slots"), Tag::List(slots.into()));
        for (k, m) in [("MatS", &self.mat_side), ("MatF", &self.mat_front), ("MatT", &self.mat_trim)] {
            let c = m.as_ref().and_then(|s| stack_to_nbt(s)).unwrap_or_default();
            nbt.insert(java(k), Tag::Compound(c));
        }
        if self.kind == Kind::Compacting {
            set_i(&mut nbt, "Count", self.pooled);
            for i in 0..3 {
                set_i(&mut nbt, &format!("Conv{i}"), self.conv[i]);
            }
        }
        nbt
    }

    // ---- Upgrades (TileEntityDrawers)

    fn has(&self, f: impl Fn(Upgrade) -> bool) -> bool {
        self.upgrade_kinds.iter().flatten().any(|u| f(*u))
    }

    pub(crate) fn max_storage_level(&self) -> u8 {
        self.upgrade_kinds.iter().flatten().filter_map(|u| if let Upgrade::Storage(l) = u { Some(*l) } else { None }).max().unwrap_or(1).max(1)
    }

    pub(crate) fn effective_storage_multiplier(&self) -> i32 {
        let m: i32 = self
            .upgrade_kinds
            .iter()
            .flatten()
            .filter_map(|u| if let Upgrade::Storage(l) = u { Some(config::storage_multiplier(*l)) } else { None })
            .sum();
        if m == 0 { config::storage_multiplier(1) } else { m }
    }

    /// The last status upgrade's level (getEffectiveStatusLevel).
    pub(crate) fn status_level(&self) -> u8 {
        let mut level = 0;
        for u in self.upgrade_kinds.iter().flatten() {
            if let Upgrade::Status(l) = u {
                level = *l;
            }
        }
        level
    }

    pub(crate) fn is_void(&self) -> bool {
        self.has(|u| u == Upgrade::Void)
    }
    pub(crate) fn is_unlimited(&self) -> bool {
        self.has(|u| matches!(u, Upgrade::Creative(_)))
    }
    pub(crate) fn is_vending(&self) -> bool {
        self.has(|u| u == Upgrade::Creative(1))
    }
    pub(crate) fn is_downgraded(&self) -> bool {
        self.has(|u| u == Upgrade::Downgrade)
    }
    pub(crate) fn redstone_type(&self) -> Option<u8> {
        self.upgrade_kinds.iter().flatten().find_map(|u| if let Upgrade::Redstone(t) = u { Some(*t) } else { None })
    }
    pub(crate) fn is_locked(&self, attr: u8) -> bool {
        self.lock & attr != 0
    }

    pub(crate) fn next_upgrade_slot(&self) -> Option<usize> {
        self.upgrades.iter().position(Option::is_none)
    }

    pub(crate) fn set_upgrade(&mut self, slot: usize, stack: Option<ItemStack>) {
        let slot = slot.min(4);
        self.upgrade_kinds[slot] = stack.as_ref().and_then(|s| Upgrade::of(&stack_id(s)));
        self.upgrades[slot] = stack.and_then(|s| with_count(&s, 1));
    }

    /// addUpgrade: into the next free slot.
    pub(crate) fn add_upgrade(&mut self, stack: &ItemStack) -> bool {
        let Some(slot) = self.next_upgrade_slot() else { return false };
        self.set_upgrade(slot, Some(stack.clone()));
        true
    }

    pub(crate) fn drawer_capacity(&self) -> i32 {
        if self.is_downgraded() { 1 } else { self.cap }
    }

    // ---- Slots (IDrawer)

    /// isDrawerEnabled.
    pub(crate) fn enabled(&self, slot: usize) -> bool {
        if self.taped {
            return false;
        }
        if self.kind.framed() && self.mat_side.is_none() {
            return false;
        }
        if self.kind == Kind::Compacting && slot > 0 && self.conv.get(slot).copied().unwrap_or(0) == 0 {
            return false;
        }
        slot < self.slots.len()
    }

    pub(crate) fn proto(&self, slot: usize) -> Option<&ItemStack> {
        self.slots.get(slot)?.item.as_ref()
    }

    pub(crate) fn is_empty(&self, slot: usize) -> bool {
        self.proto(slot).is_none()
    }

    /// getStoredItemStackSize.
    pub(crate) fn stack_size(&self, slot: usize) -> i32 {
        match self.slots.get(slot) {
            Some(s) if s.item.is_some() => {
                if self.kind == Kind::Compacting && self.conv[slot] == 0 {
                    0
                } else {
                    s.limit
                }
            }
            _ => 0,
        }
    }

    /// getStoredItemCount.
    pub(crate) fn count(&self, slot: usize) -> i32 {
        if self.is_empty(slot) {
            return 0;
        }
        if self.kind == Kind::Compacting {
            if self.conv[slot] == 0 {
                return 0;
            }
            if self.is_vending() {
                return i32::MAX;
            }
            return self.pooled / self.conv[slot];
        }
        if self.is_vending() {
            return i32::MAX;
        }
        self.slots[slot].count
    }

    fn slot_stack_capacity(&self) -> i32 {
        self.effective_storage_multiplier().saturating_mul(self.drawer_capacity())
    }

    /// getMaxCapacity for what the slot holds.
    pub(crate) fn max_capacity(&self, slot: usize) -> i32 {
        if self.kind == Kind::Compacting {
            if self.is_empty(slot) || self.is_empty(0) || self.conv[slot] == 0 {
                return 0;
            }
            if self.is_unlimited() || self.is_vending() {
                return i32::MAX / self.conv[slot];
            }
            return self.slots[0].limit.saturating_mul(self.comp_stack_capacity(slot));
        }
        let Some(s) = self.slots.get(slot) else { return 0 };
        if s.item.is_none() {
            return 0;
        }
        if self.is_unlimited() || self.is_vending() {
            return i32::MAX;
        }
        s.limit.saturating_mul(self.slot_stack_capacity())
    }

    /// getMaxCapacity(itemPrototype): for an item of stack limit `limit`.
    pub(crate) fn max_capacity_for(&self, slot: usize, stack: &ItemStack, limit: i32) -> i32 {
        if self.kind == Kind::Compacting {
            if self.is_unlimited() || self.is_vending() {
                if self.is_empty(slot) || self.conv[slot] == 0 {
                    return i32::MAX;
                }
                return i32::MAX / self.conv[slot];
            }
            if self.is_empty(0) || self.conv[0] == 0 {
                return limit.saturating_mul(self.comp_base_capacity());
            }
            if self.proto(slot).is_some_and(|p| same(p, stack)) {
                return self.max_capacity(slot);
            }
            return 0;
        }
        if self.is_unlimited() || self.is_vending() {
            return i32::MAX;
        }
        limit.saturating_mul(self.slot_stack_capacity())
    }

    pub(crate) fn remaining(&self, slot: usize) -> i32 {
        if self.is_empty(slot) {
            return 0;
        }
        if self.is_vending() {
            return i32::MAX;
        }
        self.max_capacity(slot) - self.count(slot)
    }

    fn comp_base_capacity(&self) -> i32 {
        self.effective_storage_multiplier().saturating_mul(self.drawer_capacity())
    }

    fn comp_stack_capacity(&self, slot: usize) -> i32 {
        if self.conv[slot] == 0 {
            return 0;
        }
        let limit = self.conv[0].saturating_mul(self.comp_base_capacity());
        limit / self.conv[slot]
    }

    /// canItemBeStored.
    pub(crate) fn can_store(&self, slot: usize, stack: &ItemStack) -> bool {
        match self.proto(slot) {
            None => !self.is_locked(LOCK_EMPTY) && self.kind != Kind::Compacting,
            Some(p) => same(p, stack),
        }
    }

    /// The remainder of a compacting tier above the next (getStoredItemRemainder).
    pub(crate) fn remainder(&self, slot: usize) -> i32 {
        let mut count = self.count(slot);
        if slot > 0 && self.conv[slot] > 0 && self.conv[slot - 1] > 0 {
            count -= self.count(slot - 1) * (self.conv[slot - 1] / self.conv[slot]);
        }
        count
    }

    pub(crate) fn is_smallest_unit(&self, slot: usize) -> bool {
        self.kind == Kind::Compacting && !self.is_empty(slot) && self.conv[slot] == 1
    }

    /// setStoredItemCount, with the lock rule (an emptied drawer forgets its item unless locked).
    pub(crate) fn set_count(&mut self, slot: usize, amount: i32) {
        if self.is_vending() || slot >= self.slots.len() {
            return;
        }
        if self.kind == Kind::Compacting {
            if self.conv[slot] == 0 {
                return;
            }
            let mut pooled = (self.pooled % self.conv[slot]) + self.conv[slot].saturating_mul(amount.max(0));
            let pool_max = self.max_capacity(0).saturating_mul(self.conv[0]);
            if pooled > pool_max {
                pooled = pool_max;
            }
            self.pooled = pooled;
            if self.pooled == 0 && !self.is_locked(LOCK_POPULATED) {
                self.clear_comp();
            }
            return;
        }
        let max = self.max_capacity(slot);
        let s = &mut self.slots[slot];
        s.count = amount.min(max).max(0);
        if amount <= 0 && !self.is_locked(LOCK_POPULATED) {
            self.slots[slot] = Slot::default();
        }
    }

    /// setStoredItem for a standard slot.
    pub(crate) fn set_item(&mut self, slot: usize, stack: Option<&ItemStack>, amount: i32) {
        if slot >= self.slots.len() {
            return;
        }
        match stack {
            None => self.slots[slot] = Slot::default(),
            Some(s) => {
                self.slots[slot] = Slot { item: with_count(s, 1), count: 0, limit: stack_limit(s) };
                self.set_count(slot, amount);
                if amount == 0 {
                    // Keep the prototype even at 0 (setStoredItem with 0 doesn't clear).
                    if self.slots[slot].item.is_none() {
                        self.slots[slot] = Slot { item: with_count(s, 1), count: 0, limit: stack_limit(s) };
                    }
                }
            }
        }
    }

    pub(crate) fn clear_comp(&mut self) {
        for s in &mut self.slots {
            *s = Slot::default();
        }
        self.conv = [0; 3];
        self.pooled = 0;
    }

    /// The compacting drawer's tiers for `stack` (populateSlots), from the tier chain `crate::compacting` found.
    pub(crate) fn populate_comp(&mut self, tiers: &[(ItemStack, i32)]) {
        self.clear_comp();
        for (i, (s, c)) in tiers.iter().enumerate().take(3) {
            self.slots[i] = Slot { item: with_count(s, 1), count: 0, limit: stack_limit(s) };
            self.conv[i] = *c;
        }
    }

    // ---- Redstone (getRedstoneLevel)

    fn ratio(&self, slot: usize) -> Option<f32> {
        let max = self.max_capacity(slot);
        (max > 0).then(|| self.count(slot) as f32 / max as f32)
    }

    pub(crate) fn redstone_level(&self) -> i32 {
        let n = self.slots.len();
        match self.redstone_type() {
            Some(0) => {
                let mut active = 0;
                let mut fill = 0.0f32;
                for i in (0..n).filter(|i| self.enabled(*i)) {
                    if let Some(r) = self.ratio(i) {
                        fill += r;
                    }
                    active += 1;
                }
                if active == 0 {
                    0
                } else if fill == active as f32 {
                    15
                } else {
                    ((fill / active as f32) * 14.0).ceil() as i32
                }
            }
            Some(1) => {
                let mut max = 0.0f32;
                for i in (0..n).filter(|i| self.enabled(*i)) {
                    if let Some(r) = self.ratio(i) {
                        max = max.max(r);
                    }
                }
                if max == 1.0 { 15 } else { (max * 14.0).ceil() as i32 }
            }
            Some(2) => {
                let mut min = 2.0f32;
                for i in (0..n).filter(|i| self.enabled(*i)) {
                    min = min.min(self.ratio(i).unwrap_or(0.0));
                }
                if min > 1.0 {
                    0
                } else if min == 1.0 {
                    15
                } else {
                    (min * 14.0).ceil() as i32
                }
            }
            _ => 0,
        }
    }

    pub(crate) fn hardness_bonus(&self) -> bool {
        // getExplosionResistance: an obsidian storage upgrade (meta 4) makes the drawer blast-proof.
        self.upgrade_kinds.iter().flatten().any(|u| *u == Upgrade::Storage(4))
    }
}
