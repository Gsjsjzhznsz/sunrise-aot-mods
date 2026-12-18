//! The ME Caner (upstream `caner`, `TileCaner`): fills or empties one container per pushed processing pattern.

mod handlers;
mod logic;
mod machine;
mod menu;
mod screen;
mod wire;

use crate::addons::extendedae::CANER;
use crate::addons::extendedae::machine_kit::defer;
use crate::api::hosts::register_crafting_machine;
use crate::api::menu::{PROTOCOL, register_server_tick};
use mod_api::*;
use std::sync::Arc;
use wire::{CANER_MENU, NET_CANER};

static MACHINE: machine::Machine = machine::Machine;

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let ty = r.block_entity_type(CANER).blocks(&[CANER]).ticker_when(|_, _, _| true).build();
    let water = r.fluid_key("minecraft:water");
    if let Err(e) = r.block_entity_part(&ty, machine::Caner { water }) {
        panic!("extendedae: caner block entity: {e}");
    }
    let key = r.block_key(CANER);
    r.block_container(
        &key,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![0],
            insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty],
            menu: Some(CANER_MENU.to_owned()),
        },
    );
    r.block_entity_capability_before_game(&ITEMS, &ty, defer::provider(defer::sided, handlers::items));
    r.block_entity_capability_before_game(&FLUIDS, &ty, defer::provider(defer::always, handlers::fluids));
    if let Err(e) = register_crafting_machine(CANER, &MACHINE) {
        panic!("extendedae: register_crafting_machine {CANER}: {e}");
    }
    r.menu_part(CANER_MENU, menu::Menu);
    register_server_tick(menu::sync_viewers);
    if let Err(e) = r.register_menu_screen(CANER_MENU, Arc::new(screen::menu_screen)) {
        panic!("extendedae: register_menu_screen {CANER_MENU}: {e}");
    }
    let mut payloads = r.payload_handlers();
    payloads.registrar(PROTOCOL).play_to_client(PayloadId(NET_CANER.into()), Some(Arc::new(screen::FromServer)));
}

/// Drops what the server remembers about open screens.
pub(crate) fn forget_all() {
    menu::forget();
}

/// Drops the tank the client was last sent.
pub(crate) fn client_forget() {
    screen::forget();
}

pub(crate) fn player_logout(player: u128) {
    menu::player_logout(player);
}

#[cfg(test)]
pub(crate) use menu::{has_sent, seed_sent};
