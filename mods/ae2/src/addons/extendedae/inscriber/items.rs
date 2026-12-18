//! The inscriber's item capability (`getExposedInventoryForSide`): each face reaches the slots its setting says, each
//! slot under `AutomationFilter` and `BaseFilter`. Asked before the game's own container, so these rules are the only
//! way in for hoppers and pipes.

use super::logic::{self, Part, Settings, Thread};
use crate::addons::extendedae::machine_kit::eject::remainder;
use crate::api::machines::{InscriberSlot, inscriber_accepts};
use mod_api::*;

/// A face's handler over the machine at `at`; what it reaches is read from the entity at every call.
pub(super) struct Face {
    be: BlockEntityRef,
    side: Option<Direction>,
}

/// The `ITEMS` handler for `at`; None when no block entity is there.
pub(super) fn build(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let be = host.block_entity(at.level, at.pos)?;
    Some(Box::new(Face { be, side: at.side }))
}

fn inscriber_slot(part: Part) -> Option<InscriberSlot> {
    match part {
        Part::Top => Some(InscriberSlot::Top),
        Part::Bottom => Some(InscriberSlot::Bottom),
        Part::Middle => Some(InscriberSlot::Middle),
        Part::Output => None,
    }
}

impl Face {
    fn settings(&self, host: &dyn Host) -> (Settings, Compound) {
        let nbt = self.be.data(host).unwrap_or_default();
        (Settings::from_nbt(&nbt), nbt)
    }

    /// The container slot a handler index stands for.
    fn slot(&self, host: &dyn Host, index: usize) -> Option<usize> {
        logic::face_slots(self.settings(host).0.separate_sides, self.side).get(index).copied()
    }

    fn stack(&self, host: &dyn Host, slot: usize) -> Option<ItemStack> {
        self.be.item_slot(host, slot as u32).ok().flatten()
    }

    /// The most of `stack` the slot holds after an insert; 0 when it takes none.
    fn insert_limit(&self, host: &dyn Host, slot: usize, stack: &ItemStack) -> u32 {
        let Some((thread, part)) = logic::part_of(slot) else { return 0 };
        let Some(kind) = inscriber_slot(part) else { return 0 };
        let (settings, nbt) = self.settings(host);
        let held = |p: Part| self.stack(host, logic::slot(thread, p));
        let (top, middle, bottom) = (held(Part::Top), held(Part::Middle), held(Part::Bottom));
        let accepts = inscriber_accepts(host, kind, stack, [top.as_ref(), middle.as_ref(), bottom.as_ref()]);
        let max = host.max_stack_size(stack.item()).unwrap_or(64).max(1);
        logic::insert_limit(&settings, &Thread::from_nbt(&nbt, thread), part, accepts, max)
    }

    fn may_extract(&self, host: &dyn Host, slot: usize) -> bool {
        let Some((thread, part)) = logic::part_of(slot) else { return false };
        let (settings, nbt) = self.settings(host);
        logic::may_extract(settings.separate_sides, &Thread::from_nbt(&nbt, thread), part)
    }
}

impl ResourceHandler<ItemResource> for Face {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        logic::face_slots(self.settings(&*host).0.separate_sides, self.side).len()
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        let slot = self.slot(&*host, index)?;
        self.stack(&*host, slot).map(|s| ItemResource::of(&s))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(&*host, index).and_then(|slot| self.stack(&*host, slot)).map_or(0, |s| s.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        let Some(slot) = self.slot(&*host, index) else { return 0 };
        match resource {
            Some(r) => self.insert_limit(&*host, slot, r.as_stack()),
            None if slot < logic::CARD_FROM => self.settings(&*host).0.stack_size,
            None => 0,
        }
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.capacity(host, index, Some(resource)) > 0
    }

    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(slot) = self.slot(&*host, index) else { return Ok(0) };
        if amount == 0 {
            return Ok(0);
        }
        let limit = self.insert_limit(&*host, slot, resource.as_stack());
        let have = match self.stack(&*host, slot) {
            Some(c) if !resource.matches(&c) => return Ok(0),
            Some(c) => c.count(),
            None => 0,
        };
        let n = amount.min(limit.saturating_sub(have));
        let Some(new) = (n > 0).then(|| resource.to_stack(have + n)).flatten() else { return Ok(0) };
        Ok(if self.be.set_item_slot(host, tx, slot as u32, Some(new)).is_ok() { n } else { 0 })
    }

    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(slot) = self.slot(&*host, index) else { return Ok(0) };
        if amount == 0 || !self.may_extract(&*host, slot) {
            return Ok(0);
        }
        let Some(current) = self.stack(&*host, slot).filter(|c| resource.matches(c)) else { return Ok(0) };
        let n = amount.min(current.count());
        Ok(if self.be.set_item_slot(host, tx, slot as u32, remainder(&current, n)).is_ok() { n } else { 0 })
    }
}
