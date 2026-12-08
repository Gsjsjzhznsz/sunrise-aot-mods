//! Extended Industrialization for Horizon — slice 1, the electric canning machine.
//!
//! One flat SDK package (mod API 0.2): the carried block, model, texture, lang, loot table, tag
//! and creative tab are this package's `assets/` and `data/`, and the behaviour is the one
//! `impl mod_api::Hooks` below plus the block-entity Part in [`support`]. The rules themselves live
//! in [`runtime`], which knows nothing about the game.
//!
//! # Where the retired container's hooks went
//!
//! The 2026-11-17 mod-API merge (#16941, launcher ≥ 0.2.70) retired `.hnmod`: the plan, the
//! injection points and the per-hook helper files are gone. A hook is a typed method here, a
//! moment that belongs to one block or block entity is a **Part** attached to it, and what
//! upstream registers as a capability is a `Registrar` declaration.
//!
//! | retired `.hnmod` injection (API) | here |
//! |---|---|
//! | `embedded-content` (`content_root` HEAD) | gone: one flat `.hmod` carries `assets/` and `data/` itself |
//! | `block-entity` (15) | the block entity **type** declared in [`Mod::register`] |
//! | `block-entity-ticks` (15) | `BlockEntityPart::block_entity_ticks` |
//! | `block-entity-container` (16) | `Registrar::block_container` (2 input slots, 2 output slots) |
//! | `block-entity-fluids` (54) | `Registrar::block_fluids` (the two 16,000 mB tanks) |
//! | `block-entity-energy` (142) | `Registrar::block_energy` (the 32,000 FE buffer) |
//! | `block-entity-tick` (17) | `BlockEntityPart::block_entity_tick` |
//! | `register-commands` (8) | [`Mod::register_commands`] |
//! | `perform-command` (8) | [`Mod::run_mod_command`] |
pub mod runtime;
pub mod support;

use mod_api::{
    self, ComponentTypesEvent, Flow, Hooks, RegisterCommandsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost,
};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the machine: a block entity type with its Part, the container, the two tanks and
    /// the buffer. Keyed by the block, so another mod's machine is another key.
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        support::declare(registrar, context);
    }

    /// `/extended_industrialization info|energy|fluid|drain`: the readout and the harness controls.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::declare_commands(event);
    }

    /// The two data component types the photovoltaic cells carry. A content item may only set a
    /// type a native mod registered (`docs/mods.md`), and this is the one moment to register them.
    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        support::declare_component_types(event);
    }

    /// The command body: the parsed position, then one line about the machine there.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run_command(host, event)
    }
}
