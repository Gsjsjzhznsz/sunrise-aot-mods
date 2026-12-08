//! JEI-Sunrise's Rust API (`jei::api`, Joeypc6/JEI-Sunrise 0.5.x): only what files can't say. Compiled only with
//! the Cargo feature `jei`, which `cargo sunrise-mod` turns on when the build links JEI-Sunrise as the optional
//! dependency `jei` (`sunrise-mod.toml`). At Sunrise Dev 814d486 the crate `jei` is the built-in JEI instead
//! (`panel.rs`), the feature is never on, and none of this is built. See `jei_cards.rs` for what each route says.

use crate::jei_cards::{self, CardDef};
use crate::transfer::Plan;
use jei::api::{ExtraStack, RecipeDef, TransferCell, TransferState};
use mod_api::*;

/// Red over a cell nothing fills (JEI's missing-ingredient highlight).
const MISSING: u32 = 0x80FF_0000;
/// The cost under the compressor's arrow, JEI-Sunrise's card text colour.
const COST: u32 = 0xFF40_4040;

/// Called once a client joins (`client_player_logging_in`, under `if_installed!(host, jei, ..)`). Every call below
/// replaces or skips what an earlier join registered, so a second join changes nothing.
pub(crate) fn register() {
    jei::api::register_recipes("avaritia", recipes);
    jei::api::register_subtype(crate::fractured::ITEM, jei_cards::FRACTURED_SUBTYPE);
    jei::api::register_extra_stacks("avaritia", crate::fractured::ITEM, fractured);
    jei::api::register_transfer(crate::dire::MENU, crate::panel::EXTREME);
    jei::api::register_transfer_state(crate::dire::MENU, transfer_state);
}

fn recipes(host: &dyn Host) -> Vec<(String, RecipeDef)> {
    jei_cards::cards(host).into_iter().map(|(category, card)| (category.to_owned(), def(&card))).collect()
}

fn def(card: &CardDef) -> RecipeDef {
    let mut d = RecipeDef::new(&card.id, card.size);
    for (at, specs) in &card.inputs {
        let items: Vec<(&str, u32)> = specs.iter().map(|s| (s.as_str(), 1)).collect();
        d = d.input(at[0], at[1], &items);
    }
    let (at, spec, count) = &card.output;
    d = d.output(at[0], at[1], &[(spec.as_str(), *count)]).arrow(card.arrow[0], card.arrow[1]);
    if card.shapeless {
        d = d.shapeless();
    }
    if let Some((at, text)) = &card.centered {
        d = d.text_centered(at[0], at[1], text, COST);
    }
    d
}

fn fractured(host: &dyn ClientHost) -> Vec<ExtraStack> {
    jei_cards::fractured_entries(host).iter().map(|(item, components)| ExtraStack::new(item, components)).collect()
}

/// "+" on an Xtreme card over an open Dire Crafting Table: the cells nothing in the grid or inventory fills are
/// marked and "+" is blocked, as the built-in JEI's `MissingSlots`. None (plain "+") when JEI gives no cells.
fn transfer_state(host: &dyn ClientHost, _menu: &str, _category: &str, cells: &[TransferCell]) -> Option<TransferState> {
    let cells: Vec<(u32, Vec<ItemKey>)> = cells.iter().map(|c| (c.cell, c.items.clone())).collect();
    let line = |key: &str| host.translate(key).unwrap_or_else(|| key.to_owned());
    Some(match jei_cards::dire_dry_run(host, &cells)? {
        Plan::Moves { .. } => TransferState::default(),
        Plan::Missing(missing) => TransferState {
            blocked: true,
            marks: missing.into_iter().map(|c| (c, MISSING)).collect(),
            lines: vec![line("jei.tooltip.error.recipe.transfer.missing")],
            tint: None,
        },
        Plan::NoRoom => TransferState {
            blocked: true,
            lines: vec![line("jei.tooltip.error.recipe.transfer.inventory.full")],
            ..TransferState::default()
        },
    })
}
