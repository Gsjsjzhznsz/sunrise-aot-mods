//! Storage Delight for Horizon — barrel-like storage furniture in twelve wood
//! families.
//!
//! Ported from Storage Delight (`axperty/storagedelight`, MIT). [`runtime`] is
//! the pure truth — the twelve families, the 169 registered ids, the 27-slot
//! container shape, the screen geometry and the viewer-count rule, with its
//! tests. [`support`] is the glue: the block entity declarations, the container,
//! the screen and the `open` state. This file is the one `impl Hooks`; the
//! retired hooks' destinations are tabulated on [`support`].
//!
//! `notes.md` carries the file map, the helper→hook table, the traps and the
//! gaps.
pub mod runtime;
pub mod support;

use mod_api::{self, Hooks, ModContainerViewersEvent, Registrar, RegistrationContext, ServerHost};

/// The mod keeps no state of its own: every drawer is an ordinary container
/// block entity, and `open` lives in the block state.
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare what the game answers for every block (`EntityBlock` plus
    /// NeoForge's `RegisterCapabilitiesEvent`): a block entity type each, its
    /// 27-slot container with the three-row chest menu, and the Part that answers
    /// the empty compound and the screen.
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        support::declare(registrar, context);
    }

    /// The furniture's `open` state, as vanilla's `ContainerOpenersCounter`
    /// keeps a barrel's: more than 0 viewers opens, back to 0 closes.
    fn mod_container_viewers(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ModContainerViewersEvent<'_>,
    ) {
        support::viewers(host, event);
    }
}
