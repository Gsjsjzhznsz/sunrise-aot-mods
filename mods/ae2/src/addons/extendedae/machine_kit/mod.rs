//! Helpers shared by ExtendedAE's self-contained machines (slice 3b): placement orientation, side masks, the internal
//! AE buffer, ejecting into neighbours, a deferred capability provider, and the block's click helpers.

pub(crate) mod defer;
pub(crate) mod eject;
pub(crate) mod interact;
pub(crate) mod node;
pub(crate) mod orient;
pub(crate) mod power;
