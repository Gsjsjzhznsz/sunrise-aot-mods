//! The caner's capabilities: the tank over `stuff` (`GenericStackFluidStorage`) and the one-item container slot.

use super::logic::{self, STUFF, TANK_MB, Tank};
use crate::api::AeKey;
use mod_api::*;

/// The id of a plain fluid resource; None for one with data the tank would drop.
pub(super) fn plain_fluid(host: &dyn Host, resource: &FluidResource) -> Option<AeKey> {
    let FluidIdentity::Resolved(key) = resource.fluid() else { return None };
    let id = key.id(host)?;
    (*resource == resource_of(host, id)?).then(|| AeKey::fluid(id, ""))
}

pub(super) fn resource_of(host: &dyn Host, id: &str) -> Option<FluidResource> {
    Some(FluidResource::of(&FluidStack::new(host.fluid_key(id)?, 1)))
}

struct TankHandler {
    level: LevelRef,
    pos: [i32; 3],
}

impl TankHandler {
    fn tank(&self, host: &dyn Host) -> Option<(BlockEntityRef, Tank)> {
        let entity = host.block_entity(self.level, self.pos)?;
        let tank = logic::read_tank(&entity.data(host)?);
        Some((entity, tank))
    }

    /// Journaled in the open transaction: an abort puts the tank back.
    fn write(host: &mut dyn ServerHost, entity: BlockEntityRef, tank: &Tank) -> bool {
        let mut data = Compound::new();
        data.insert(JavaString::from(STUFF), logic::tank_tag(tank));
        matches!(entity.merge_data_quiet(host, data), Ok(true))
    }
}

impl ResourceHandler<FluidResource> for TankHandler {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let (_, tank) = self.tank(&*host).filter(|_| index == 0)?;
        resource_of(&*host, tank?.0.id())
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let held = self.tank(&*host).filter(|_| index == 0).and_then(|(_, t)| t);
        held.map_or(0, |(_, n)| n.clamp(0, i64::from(u32::MAX)) as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&FluidResource>) -> u32 {
        if index != 0 || resource.is_some_and(|r| plain_fluid(&*host, r).is_none()) {
            return 0;
        }
        TANK_MB as u32
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let Some(fluid) = plain_fluid(&*host, resource).filter(|_| index == 0) else { return Ok(0) };
        let Some((entity, tank)) = self.tank(&*host) else { return Ok(0) };
        let moved = i64::from(amount).min(logic::room(&tank, &fluid));
        if moved == 0 || !Self::write(host, entity, &logic::filled(&tank, &fluid, moved)) {
            return Ok(0);
        }
        Ok(moved as u32)
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let Some(fluid) = plain_fluid(&*host, resource).filter(|_| index == 0) else { return Ok(0) };
        let Some((entity, tank)) = self.tank(&*host) else { return Ok(0) };
        let held = tank.as_ref().filter(|(k, _)| *k == fluid).map_or(0, |t| t.1);
        let moved = i64::from(amount).min(held);
        if moved == 0 || !Self::write(host, entity, &logic::drained(&tank, moved)) {
            return Ok(0);
        }
        Ok(moved as u32)
    }
}

pub(super) fn fluids(_host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    Some(Box::new(TankHandler { level: at.level, pos: at.pos }))
}

/// `AppEngInternalInventory(this, 1, 1)`: the game's own slot, one item at most.
struct OneItem(Capability<dyn ResourceHandler<ItemResource>>);

impl ResourceHandler<ItemResource> for OneItem {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.0.size(host)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.0.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.0.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        self.0.capacity(host, index, resource).min(1)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.0.is_valid(host, index, resource)
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if self.0.amount(host, index) > 0 {
            return Ok(0);
        }
        self.0.insert_at(host, tx, index, resource, amount.min(1))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.0.extract_at(host, tx, index, resource, amount)
    }
}

/// ITEMS through a side; asked with none, the game's own container answers.
pub(super) fn items(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    at.side?;
    Some(Box::new(OneItem(at.level.capability(host, &ITEMS, at.pos, None)?)))
}
