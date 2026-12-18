//! `ITEMS` through a side: one item a slot, only what the charger charges goes in, only what is done comes out.

use super::logic::Held;
use crate::api::machines::{charger_result, item_charge};
use mod_api::*;

pub(super) fn held(host: &dyn Host, stack: &ItemStack) -> Held {
    if let Some((stored, max, rate)) = item_charge(stack) {
        return Held::Powered { stored, max, rate };
    }
    match stack.item().id(host).and_then(|id| charger_result(host, id)) {
        Some(_) => Held::Raw,
        None => Held::Other,
    }
}

struct Items {
    inner: Capability<dyn ResourceHandler<ItemResource>>,
}

/// The rules over the block's own container (what the unsided capability answers).
pub(super) fn build(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let inner = at.level.capability(host, &ITEMS, at.pos, None)?;
    Some(Box::new(Items { inner }))
}

impl ResourceHandler<ItemResource> for Items {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner.size(host)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.inner.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        self.inner.capacity(host, index, resource).min(1)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, _: usize, resource: &ItemResource) -> bool {
        held(&*host, resource.as_stack()).accepted()
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !self.is_valid(host, index, resource) || self.inner.amount(host, index) > 0 {
            return Ok(0);
        }
        self.inner.insert_at(host, tx, index, resource, amount.min(1))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let done = self.inner.resource(host, index).is_some_and(|r| held(&*host, r.as_stack()).done());
        if !done {
            return Ok(0);
        }
        self.inner.extract_at(host, tx, index, resource, amount)
    }
}
