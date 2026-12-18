//! Slot contents as the game's stacks, and the `ITEMS` and `FLUIDS` handlers over the one slot list.

use super::slots::{self, FLUID_CAPACITY, Kind, SLOTS, Slots, What};
use mod_api::*;
use std::marker::PhantomData;

const MAX_ITEM_CAPACITY: u32 = 99;

pub(super) fn item_what(host: &dyn Host, stack: &ItemStack) -> Option<What> {
    let mut nbt = stack.to_nbt(host)?;
    let Some(Tag::String(id)) = nbt.get(&JavaString::from("id")) else { return None };
    let id = id.to_string_lossy();
    let components = match nbt.remove(&JavaString::from("components")) {
        Some(Tag::Compound(patch)) => patch,
        _ => Compound::new(),
    };
    Some(What { kind: Kind::Item, id, components })
}

/// Needs no host, so the block's removal can drop what it holds.
pub(super) fn item_stack(what: &What, count: u32) -> Option<ItemStack> {
    if what.kind != Kind::Item {
        return None;
    }
    let key = CodecContext::empty().item_key(&Identifier::parse(&what.id).ok()?)?;
    let mut stack = ItemStack::new(key, count)?;
    if !what.components.is_empty() {
        stack.set_components(what.components.clone()).ok()?;
    }
    Some(stack)
}

pub(super) fn fluid_what(host: &dyn Host, stack: &FluidStack) -> Option<What> {
    let id = stack.key()?.id(host)?.to_owned();
    let components = stack.components.as_deref().map(|c| c.as_nbt().clone()).unwrap_or_default();
    Some(What { kind: Kind::Fluid, id, components })
}

fn fluid_stack(what: &What, amount: u32) -> Option<FluidStack> {
    if what.kind != Kind::Fluid {
        return None;
    }
    let mut stack = FluidStack::new(FluidIdentity::of_name(&what.id)?.key()?, amount);
    stack.components = (!what.components.is_empty()).then(|| Box::new(Components::from(what.components.clone())));
    Some(stack)
}

/// A slot's limit for `what`: the item's stack size, or 64 buckets of a fluid.
pub(super) fn capacity(host: &dyn Host, what: &What) -> u32 {
    if what.kind == Kind::Fluid {
        return FLUID_CAPACITY;
    }
    match what.components.get(&JavaString::from("minecraft:max_stack_size")) {
        Some(Tag::Int(n)) => u32::try_from(*n).unwrap_or(0),
        _ => item_stack(what, 1).and_then(|s| host.max_stack_size(s.item())).unwrap_or(0),
    }
}

/// One side of the slot list: items or fluids.
pub(super) trait Resource: Sized + 'static {
    const KIND: Kind;
    const GENERAL_CAPACITY: u32;
    fn what(&self, host: &dyn Host) -> Option<What>;
    fn of_what(what: &What) -> Option<Self>;
}

impl Resource for ItemResource {
    const KIND: Kind = Kind::Item;
    const GENERAL_CAPACITY: u32 = MAX_ITEM_CAPACITY;
    fn what(&self, host: &dyn Host) -> Option<What> {
        item_what(host, self.as_stack())
    }
    fn of_what(what: &What) -> Option<Self> {
        item_stack(what, 1).map(|s| ItemResource::of(&s))
    }
}

impl Resource for FluidResource {
    const KIND: Kind = Kind::Fluid;
    const GENERAL_CAPACITY: u32 = FLUID_CAPACITY;
    fn what(&self, host: &dyn Host) -> Option<What> {
        fluid_what(host, &self.to_stack(1))
    }
    fn of_what(what: &What) -> Option<Self> {
        fluid_stack(what, 1).map(|s| FluidResource::of(&s))
    }
}

fn load(host: &dyn Host, entity: BlockEntityRef) -> Option<Slots> {
    entity.data(host).map(|nbt| slots::read(&nbt))
}

struct Handler<R> {
    entity: BlockEntityRef,
    side: PhantomData<fn() -> R>,
}

impl<R: Resource> Handler<R> {
    /// One slot write, journaled by the open transaction; what `edit` moved, or 0 when it could not be saved.
    fn write(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, edit: impl FnOnce(&mut Option<slots::Stored>, &What, u32) -> u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let Some(what) = resource.what(&*host) else { return Ok(0) };
        let Some(mut all) = load(&*host, self.entity) else { return Ok(0) };
        let Some(slot) = all.get_mut(index) else { return Ok(0) };
        let limit = capacity(&*host, &what);
        let moved = edit(slot, &what, limit);
        if moved == 0 || self.entity.merge_data(host, slots::compound(&all)) != Ok(true) {
            return Ok(0);
        }
        Ok(moved)
    }
}

impl<R: Resource> ResourceHandler<R> for Handler<R> {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        SLOTS
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        let all = load(&*host, self.entity)?;
        R::of_what(&all.get(index)?.as_ref()?.what)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        load(&*host, self.entity).and_then(|all| all.get(index)?.as_ref().filter(|s| R::of_what(&s.what).is_some()).map(|s| s.amount)).unwrap_or(0)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&R>) -> u32 {
        let Some(all) = load(&*host, self.entity) else { return 0 };
        match all.get(index) {
            None => 0,
            Some(Some(s)) if s.what.kind != R::KIND => 0,
            Some(_) => match resource {
                Some(r) => r.what(&*host).map_or(0, |w| capacity(&*host, &w)),
                None => R::GENERAL_CAPACITY,
            },
        }
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.write(host, tx, index, resource, |slot, what, limit| slots::insert(slot, what, amount, limit))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.write(host, tx, index, resource, |slot, what, _| slots::extract(slot, what, amount))
    }
}

pub(super) fn provider<R: Resource>() -> impl Fn(&dyn LevelHost, BlockSide, BlockState, BlockEntityRef, &mut BlockCapabilityOffer<'_, dyn ResourceHandler<R>>) + Send + Sync + 'static {
    |_, _, _, entity, offer| offer.offer(move || Box::new(Handler::<R> { entity, side: PhantomData }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fluid_slot_is_no_item() {
        let lava = What { kind: Kind::Fluid, id: "minecraft:lava".to_owned(), components: Compound::new() };
        assert!(item_stack(&lava, 1).is_none());
        assert!(<ItemResource as Resource>::of_what(&lava).is_none());
    }
}
