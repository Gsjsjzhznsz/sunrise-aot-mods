//! The extended crafting terminal's modes beyond AE2's crafting: stonecutting, smithing and anvil.

use super::anvil;
use super::pay::HostFunds;
use super::slots;
use crate::api::Pos;
use crate::api::hosts::TerminalModes;
use mod_api::item::menu::AnvilUpdateInputs;
use mod_api::{Host, Identifier, ItemStack, LevelRef, RecipeInput, RecipeRule, ServerHost};

pub(super) const CRAFTING: u8 = 0;
pub(super) const STONECUTTING: u8 = 1;
pub(super) const SMITHING: u8 = 2;
pub(super) const ANVIL: u8 = 3;

/// Upstream's `craftingMode` values, in order.
const MODES: u8 = 4;

const STONECUTTER_INPUTS: &[usize] = &[1];
const SMITHING_INPUTS: &[usize] = &[1, 2, 3];
const ANVIL_INPUTS: &[usize] = &[1, 2];

pub(super) struct ExModes;

pub(super) static MODES_IMPL: ExModes = ExModes;

/// The stonecutting recipe `selected` names, when it takes the stack, else None.
fn stonecut_choice(host: &dyn Host, input: &ItemStack, selected: Option<&str>) -> Option<ItemStack> {
    let selected = selected?;
    let recipes = host.recipes_of_type("minecraft:stonecutting");
    let recipe = recipes.iter().find(|r| r.id == selected)?;
    let (ingredient, result) = match &recipe.rule {
        Some(RecipeRule::Stonecutting { input, result }) => (input, result),
        _ => (recipe.ingredients.first()?, recipe.results.first()?),
    };
    ingredient.test(host, input).then(|| result.clone())
}

fn smithing_result(host: &dyn Host, level: LevelRef, grid: &[Option<ItemStack>]) -> Option<ItemStack> {
    let at = |n| slots::at(grid, n).cloned();
    slots::at(grid, 2)?;
    let kind = Identifier::parse("minecraft:smithing").ok()?;
    let input = RecipeInput::Smithing { template: at(1), base: at(2), addition: at(3) };
    Some(level.recipe_for(host, &kind, &input).ok()??.output)
}

impl TerminalModes for ExModes {
    fn modes(&self) -> u8 {
        MODES
    }

    fn inputs(&self, mode: u8) -> &'static [usize] {
        match mode {
            STONECUTTING => STONECUTTER_INPUTS,
            SMITHING => SMITHING_INPUTS,
            ANVIL => ANVIL_INPUTS,
            _ => &[],
        }
    }

    fn result(
        &self,
        host: &dyn Host,
        level: LevelRef,
        mode: u8,
        grid: &[Option<ItemStack>],
        selected: Option<&str>,
        name: Option<&str>,
    ) -> Option<ItemStack> {
        match mode {
            STONECUTTING => stonecut_choice(host, slots::at(grid, 1)?, selected),
            SMITHING => smithing_result(host, level, grid),
            ANVIL => Some(anvil::craft(host, grid, name)?.output),
            _ => None,
        }
    }

    fn take(
        &self,
        host: &mut dyn ServerHost,
        pos: Pos,
        player: u128,
        mode: u8,
        grid: &mut [Option<ItemStack>],
        selected: Option<&str>,
        name: Option<&str>,
    ) -> bool {
        match mode {
            STONECUTTING => {
                if slots::at(grid, 1).and_then(|s| stonecut_choice(&*host, s, selected)).is_none() {
                    return false;
                }
                slots::take_one(grid, STONECUTTER_INPUTS);
                true
            }
            SMITHING => {
                let Some(level) = host.level(host.dimension()) else { return false };
                if smithing_result(&*host, level, grid).is_none() {
                    return false;
                }
                slots::take_one(grid, SMITHING_INPUTS);
                true
            }
            ANVIL => take_anvil(host, pos, player, grid, name),
            _ => false,
        }
    }
}

/// The anvil craft: other mods' `anvil_update` listeners may change its cost and material, or cancel it.
fn take_anvil(
    host: &mut dyn ServerHost,
    pos: Pos,
    player: u128,
    grid: &mut [Option<ItemStack>],
    name: Option<&str>,
) -> bool {
    let Some(craft) = anvil::craft(&*host, grid, name) else { return false };
    let Some(who) = host.player(player) else { return false };
    let inputs = AnvilUpdateInputs {
        left: &craft.left,
        right: craft.right.as_ref(),
        name: name.filter(|n| !n.is_empty()),
        vanilla_output: Some(&craft.output),
        vanilla_xp_cost: craft.outcome.cost,
        vanilla_material_cost: i32::try_from(craft.outcome.material).unwrap_or(i32::MAX),
    };
    let Some(edits) = who.anvil_update(host, pos, &inputs) else { return false };
    let (cost, material) = (edits.xp_cost.max(0), u32::try_from(edits.material_cost.max(0)).unwrap_or(0));
    let mut funds = HostFunds { host, pos, player: who };
    anvil::settle(grid, cost, material, &mut funds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_has_upstreams_four_modes_and_each_ones_inputs() {
        assert_eq!(ExModes.modes(), 4);
        assert_eq!(ExModes.inputs(STONECUTTING), [1]);
        assert_eq!(ExModes.inputs(SMITHING), [1, 2, 3]);
        assert_eq!(ExModes.inputs(ANVIL), [1, 2]);
        assert!(ExModes.inputs(CRAFTING).is_empty());
        assert!(ExModes.inputs(9).is_empty());
    }

    #[test]
    fn every_input_is_a_grid_slot() {
        for mode in 1..MODES {
            assert!(ExModes.inputs(mode).iter().all(|n| (1..=9).contains(n)), "mode {mode}");
        }
    }

    #[test]
    fn the_smithing_inputs_are_template_base_addition() {
        let mut grid = slots::tests::grid(&[
            (1, slots::tests::Fake("template", 1)),
            (2, slots::tests::Fake("sword", 1)),
            (3, slots::tests::Fake("ingot", 2)),
            (4, slots::tests::Fake("kept", 1)),
        ]);
        slots::take_one(&mut grid, ExModes.inputs(SMITHING));
        assert_eq!(
            grid,
            slots::tests::grid(&[(3, slots::tests::Fake("ingot", 1)), (4, slots::tests::Fake("kept", 1))])
        );
    }

    #[test]
    fn stonecutting_takes_one_from_the_first_slot_only() {
        let mut grid = slots::tests::grid(&[(1, slots::tests::Fake("stone", 8)), (2, slots::tests::Fake("kept", 8))]);
        slots::take_one(&mut grid, ExModes.inputs(STONECUTTING));
        assert_eq!(
            grid,
            slots::tests::grid(&[(1, slots::tests::Fake("stone", 7)), (2, slots::tests::Fake("kept", 8))])
        );
    }
}
