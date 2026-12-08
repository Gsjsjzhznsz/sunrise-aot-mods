//! The drawers' item handler for hoppers, pipes and other mods (TileEntityDrawers' ISidedInventory through
//! StorageInventory, and its DrawerItemIO): one index per drawer slot, holding the slot's whole count. An empty
//! slot takes any item (not while locked empty, not in a compacting drawer before it has tiers, where the first
//! insert sets them up), a void upgrade swallows what doesn't fit, a vending drawer gives without end and takes
//! back its own item. A taped drawer has no slots.

use crate::compacting;
use crate::data::*;
use crate::drawers::{self, put_items};
use crate::util::*;
use mod_api::*;

pub(crate) struct DrawerItems {
    pub level: LevelRef,
    pub pos: Pos,
}

impl DrawerItems {
    fn read(&self, host: &mut dyn ServerHost) -> Option<(drawers::At, Drawer)> {
        drawers::at(&*host, self.level, self.pos)
    }

    fn accepts(d: &Drawer, index: usize, resource: &ItemResource) -> bool {
        if d.taped || index >= d.slots.len() {
            return false;
        }
        if d.kind == Kind::Compacting && d.conv[0] == 0 {
            return !d.is_locked(LOCK_EMPTY);
        }
        if d.is_locked(LOCK_EMPTY) && d.is_empty(index) {
            return false;
        }
        d.enabled(index) && d.can_store(index, resource.as_stack())
    }
}

impl ResourceHandler<ItemResource> for DrawerItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.read(host).map_or(0, |(_, d)| if d.taped { 0 } else { d.slots.len() })
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let (_, d) = self.read(host)?;
        if !d.enabled(index) || d.count(index) <= 0 {
            return None;
        }
        d.proto(index).map(ItemResource::of)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.read(host).map_or(0, |(_, d)| if d.enabled(index) { d.count(index).max(0) as u32 } else { 0 })
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        let Some((_, d)) = self.read(host) else { return 0 };
        if !d.enabled(index) && !(d.kind == Kind::Compacting && d.conv[0] == 0 && index == 0) {
            return 0;
        }
        let c = match resource {
            Some(r) => d.max_capacity_for(index, r.as_stack(), stack_limit(r.as_stack())),
            None if d.is_empty(index) => 64i32.saturating_mul(d.cap),
            None => d.max_capacity(index),
        };
        if d.is_void() { u32::MAX } else { c.max(0) as u32 }
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        let Some((_, d)) = self.read(host) else { return false };
        Self::accepts(&d, index, resource)
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if amount == 0 {
            return Ok(0);
        }
        let Some((at, before)) = self.read(host) else { return Ok(0) };
        if !Self::accepts(&before, index, resource) {
            return Ok(0);
        }
        let mut d = before.clone();
        let stack = resource.as_stack().clone();
        // The vending drawer takes its own item back without keeping it.
        if d.is_vending() && d.proto(index).is_some_and(|p| same(p, &stack)) {
            return Ok(amount);
        }
        let n = put_items(&mut d, index, &stack, amount.min(i32::MAX as u32) as i32, &mut |s| compacting::tiers(&*host, s));
        drawers::store(host, &at, &before, &d);
        Ok((n.max(0) as u32).min(amount))
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        _tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        let Some((at, before)) = self.read(host) else { return Ok(0) };
        if before.taped || !before.enabled(index) || !before.proto(index).is_some_and(|p| same(p, resource.as_stack())) {
            return Ok(0);
        }
        let mut d = before.clone();
        let have = d.count(index).max(0) as u32;
        let n = amount.min(have);
        if n == 0 {
            return Ok(0);
        }
        if !d.is_vending() {
            let now = d.count(index);
            d.set_count(index, now - n as i32);
        }
        drawers::store(host, &at, &before, &d);
        Ok(n)
    }
}
