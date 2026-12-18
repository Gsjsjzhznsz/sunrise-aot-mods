//! A capability provider whose handler is built on first use from the server host (the addon cannot reach the
//! core's `capdefer`): the provider decides presence from the read-only level, the builder runs once.

use mod_api::*;
use std::sync::OnceLock;

/// A server-side builder: the handler at `at`, or None to answer as empty.
pub(crate) type Build<T> = fn(&mut dyn ServerHost, BlockSide) -> Option<Box<T>>;

/// Whether the provider answers at all, from the read-only level.
pub(crate) type Present = fn(&dyn LevelHost, &BlockSide, BlockState, BlockEntityRef) -> bool;

/// Every side, and none.
pub(crate) fn always(_: &dyn LevelHost, _: &BlockSide, _: BlockState, _: BlockEntityRef) -> bool {
    true
}

/// Only through a side (asked with none, the game's own container answers).
pub(crate) fn sided(_: &dyn LevelHost, at: &BlockSide, _: BlockState, _: BlockEntityRef) -> bool {
    at.side.is_some()
}

/// A handler built from `build` at its first use; one that refused answers as empty.
pub(crate) struct Deferred<T: ?Sized> {
    at: BlockSide,
    build: Build<T>,
    built: OnceLock<Option<Box<T>>>,
}

impl<T: ?Sized> Deferred<T> {
    pub(crate) fn new(at: BlockSide, build: Build<T>) -> Self {
        Self { at, build, built: OnceLock::new() }
    }

    fn get(&self, host: &mut dyn ServerHost) -> Option<&T> {
        if self.built.get().is_none() {
            let made = (self.build)(host, self.at);
            let _ = self.built.set(made);
        }
        self.built.get()?.as_deref()
    }
}

impl<R> ResourceHandler<R> for Deferred<dyn ResourceHandler<R>> {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.get(host).map_or(0, |h| h.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        self.get(host)?.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.get(host).map_or(0, |h| h.amount(host, index))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&R>) -> u32 {
        self.get(host).map_or(0, |h| h.capacity(host, index, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> bool {
        self.get(host).is_some_and(|h| h.is_valid(host, index, resource))
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.get(host).map_or(Ok(0), |h| h.insert_at(host, tx, index, resource, amount))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.get(host).map_or(Ok(0), |h| h.extract_at(host, tx, index, resource, amount))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        match self.get(host) {
            Some(h) => h.insert(host, tx, resource, amount),
            None => Ok(0),
        }
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        match self.get(host) {
            Some(h) => h.extract(host, tx, resource, amount),
            None => Ok(0),
        }
    }
}

/// The provider for `build` (`ITEMS` or `FLUIDS`), answering where `present` says.
pub(crate) fn provider<R: 'static>(
    present: Present,
    build: Build<dyn ResourceHandler<R>>,
) -> impl Fn(&dyn LevelHost, BlockSide, BlockState, BlockEntityRef, &mut BlockCapabilityOffer<'_, dyn ResourceHandler<R>>) + Send + Sync + 'static {
    move |level, at, state, be, offer| {
        if present(level, &at, state, be) {
            offer.offer(|| Box::new(Deferred::new(at, build)));
        }
    }
}
