//! Upstream `ContainerPatternModifier`'s actions over the menu's slots.

use super::{BLANKS, CLONE, PATTERNS, REPLACE, TARGET, WITH};
use crate::api::AeKey;
use crate::api::crafting::{PatternCells, PatternMode};

const MAX_UNITS: i64 = 999_999;

type Cell = Option<(AeKey, i64)>;

/// What the actions ask of the game.
pub(super) trait Patterns {
    type Stack: Clone;
    fn is_encoded(&self, stack: &Self::Stack) -> bool;
    /// Whether `decodePattern` would read it.
    fn decodes(&self, stack: &Self::Stack) -> bool;
    fn is_blank(&self, stack: &Self::Stack) -> bool;
    fn blank(&self) -> Option<Self::Stack>;
    fn one_less(&self, stack: Self::Stack) -> Option<Self::Stack>;
    fn key(&self, stack: &Self::Stack) -> AeKey;
    fn cells(&self, stack: &Self::Stack) -> Option<PatternCells>;
    fn encode(&self, cells: &PatternCells) -> Option<Self::Stack>;
    /// The id of the crafting recipe the grid makes.
    fn recipe(&self, cells: &PatternCells) -> Option<String>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Multiply(i64),
    Divide(i64),
    Clear,
    Replace,
    Clone,
}

/// `AEProcessingPattern.getOutputs`: equal keys added up, in the order each first appears.
fn condensed(outputs: &[Cell]) -> Vec<Cell> {
    let mut out: Vec<(AeKey, i64)> = Vec::new();
    for (key, n) in outputs.iter().flatten() {
        match out.iter_mut().find(|(k, _)| k == key) {
            Some((_, total)) => *total = total.saturating_add(*n),
            None => out.push((key.clone(), *n)),
        }
    }
    out.into_iter().map(Some).collect()
}

/// A processing pattern with every amount scaled; None when any amount can't be.
fn scaled(cells: &PatternCells, factor: i64, divide: bool) -> Option<PatternCells> {
    if cells.mode != PatternMode::Processing {
        return None;
    }
    let scale = |cell: &Cell| -> Option<Cell> {
        let Some((key, n)) = cell else { return Some(None) };
        let n = if divide {
            (n % factor == 0).then(|| n / factor)?
        } else {
            let most = MAX_UNITS * key.key_type().amount_per_unit().max(1);
            n.checked_mul(factor).filter(|&n| n <= most)?
        };
        Some(Some((key.clone(), n)))
    };
    Some(PatternCells {
        inputs: cells.inputs.iter().map(scale).collect::<Option<_>>()?,
        outputs: condensed(&cells.outputs).iter().map(scale).collect::<Option<_>>()?,
        ..cells.clone()
    })
}

/// `from` swapped for `with` (or removed); None when it isn't there or upstream leaves the kind alone.
fn replaced(cells: &PatternCells, from: &AeKey, with: Option<&AeKey>) -> Option<PatternCells> {
    let outputs = match cells.mode {
        PatternMode::Processing => condensed(&cells.outputs),
        PatternMode::Crafting => cells.outputs.clone(),
        PatternMode::Smithing | PatternMode::Stonecutting => return None,
    };
    if !cells.inputs.iter().chain(&outputs).flatten().any(|(k, _)| k == from) {
        return None;
    }
    let swap = |cell: &Cell| match cell {
        Some((key, n)) if key == from => with.map(|w| (w.clone(), *n)),
        other => other.clone(),
    };
    Some(PatternCells { inputs: cells.inputs.iter().map(swap).collect(), outputs: outputs.iter().map(swap).collect(), ..cells.clone() })
}

fn rewrite<S>(slots: &mut [Option<S>], change: impl Fn(&S) -> Option<S>) {
    for slot in &mut slots[PATTERNS] {
        if let Some(new) = slot.as_ref().and_then(&change) {
            *slot = Some(new);
        }
    }
}

fn clone_target<P: Patterns>(game: &P, slots: &mut [Option<P::Stack>]) {
    let Some(target) = slots[TARGET].clone().filter(|t| game.decodes(t)) else { return };
    match &slots[CLONE] {
        Some(held) if game.is_encoded(held) => slots[CLONE] = Some(target),
        Some(_) => {}
        None => {
            let Some(i) = BLANKS.into_iter().find(|&i| slots[i].as_ref().is_some_and(|s| game.is_blank(s))) else { return };
            slots[i] = slots[i].take().and_then(|s| game.one_less(s));
            slots[CLONE] = Some(target);
        }
    }
}

pub(super) fn apply<P: Patterns>(game: &P, slots: &mut [Option<P::Stack>], action: Action) {
    let scale = |stack: &P::Stack, factor, divide| scaled(&game.cells(stack)?, factor, divide).and_then(|c| game.encode(&c));
    match action {
        Action::Multiply(factor) => rewrite(slots, |s| scale(s, factor, false)),
        Action::Divide(factor) => rewrite(slots, |s| scale(s, factor, true)),
        Action::Clear => rewrite(slots, |s| game.is_encoded(s).then(|| game.blank()).flatten()),
        Action::Replace => {
            let Some(from) = slots[REPLACE].as_ref().map(|s| game.key(s)) else { return };
            let with = slots[WITH].as_ref().map(|s| game.key(s));
            rewrite(slots, |s| {
                let old = game.cells(s)?;
                let new = replaced(&old, &from, with.as_ref())?;
                // Upstream re-encodes through the pattern's own recipe: another recipe's match is no match.
                if new.mode == PatternMode::Crafting && game.recipe(&new) != Some(game.recipe(&old)?) {
                    return None;
                }
                game.encode(&new)
            });
        }
        Action::Clone => clone_target(game, slots),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::extendedae::modifier::SLOTS;

    #[derive(Clone, Debug, PartialEq)]
    enum Stack {
        Pattern(PatternCells),
        Blank(u32),
        Item(&'static str),
    }

    /// Crafting recipes: all oak planks make `door`, all birch planks `birch_door`, any planks `stick`.
    struct Fake;

    impl Patterns for Fake {
        type Stack = Stack;
        fn is_encoded(&self, stack: &Stack) -> bool {
            matches!(stack, Stack::Pattern(_))
        }
        fn decodes(&self, stack: &Stack) -> bool {
            self.is_encoded(stack)
        }
        fn is_blank(&self, stack: &Stack) -> bool {
            matches!(stack, Stack::Blank(_))
        }
        fn blank(&self) -> Option<Stack> {
            Some(Stack::Blank(1))
        }
        fn one_less(&self, stack: Stack) -> Option<Stack> {
            match stack {
                Stack::Blank(n) if n > 1 => Some(Stack::Blank(n - 1)),
                _ => None,
            }
        }
        fn key(&self, stack: &Stack) -> AeKey {
            match stack {
                Stack::Item(id) => item(id),
                _ => item("ae2:blank_pattern"),
            }
        }
        fn cells(&self, stack: &Stack) -> Option<PatternCells> {
            match stack {
                Stack::Pattern(cells) => Some(cells.clone()),
                _ => None,
            }
        }
        fn encode(&self, cells: &PatternCells) -> Option<Stack> {
            let ready = match cells.mode {
                PatternMode::Processing => cells.inputs.iter().any(Option::is_some) && cells.outputs.first().is_some_and(Option::is_some),
                _ => self.recipe(cells).is_some(),
            };
            ready.then(|| Stack::Pattern(cells.clone()))
        }
        fn recipe(&self, cells: &PatternCells) -> Option<String> {
            let ids: Vec<&str> = cells.inputs.iter().flatten().map(|(k, _)| k.id()).collect();
            let all = |id: &str| ids.iter().all(|i| *i == id);
            let name = match ids.len() {
                2 if ids.iter().all(|i| i.ends_with("_planks")) => "stick",
                6 if all("minecraft:oak_planks") => "door",
                6 if all("minecraft:birch_planks") => "birch_door",
                _ => return None,
            };
            Some(name.to_owned())
        }
    }

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn cells(mode: PatternMode, inputs: &[Cell], outputs: &[Cell]) -> PatternCells {
        PatternCells { mode, inputs: inputs.to_vec(), outputs: outputs.to_vec(), substitute: false, fluid_substitute: true, stonecut_recipe: None }
    }

    fn processing(inputs: &[(AeKey, i64)], outputs: &[(AeKey, i64)]) -> Stack {
        let some = |list: &[(AeKey, i64)]| list.iter().cloned().map(Some).collect::<Vec<_>>();
        Stack::Pattern(cells(PatternMode::Processing, &some(inputs), &some(outputs)))
    }

    fn crafting(planks: &str, n: usize) -> Stack {
        Stack::Pattern(cells(PatternMode::Crafting, &vec![Some((item(planks), 1)); n], &[]))
    }

    fn menu(filled: &[(usize, Stack)]) -> Vec<Option<Stack>> {
        let mut slots = vec![None; SLOTS];
        for (i, stack) in filled {
            slots[*i] = Some(stack.clone());
        }
        slots
    }

    fn after(stack: Stack, action: Action) -> Stack {
        let mut slots = menu(&[(0, stack)]);
        apply(&Fake, &mut slots, action);
        slots[0].take().unwrap()
    }

    #[test]
    fn multiply_stops_at_999999_units() {
        let iron = item("minecraft:iron_ingot");
        let gold = item("minecraft:gold_ingot");
        let water = AeKey::fluid("minecraft:water", "");
        for (key, most) in [(iron.clone(), 999_999), (water, 999_999_000)] {
            let fits = processing(&[(key.clone(), most / 2)], &[(gold.clone(), 1)]);
            assert_eq!(after(fits, Action::Multiply(2)), processing(&[(key.clone(), most / 2 * 2)], &[(gold.clone(), 2)]));
            let over = processing(&[(key.clone(), most / 2 + 1)], &[(gold.clone(), 1)]);
            assert_eq!(after(over.clone(), Action::Multiply(2)), over);
        }
        let exact = processing(&[(iron.clone(), 1)], &[(gold.clone(), 333_333)]);
        assert_eq!(after(exact, Action::Multiply(3)), processing(&[(iron.clone(), 3)], &[(gold.clone(), 999_999)]));
        let output_over = processing(&[(iron.clone(), 1)], &[(gold, 500_000)]);
        assert_eq!(after(output_over.clone(), Action::Multiply(2)), output_over);
    }

    #[test]
    fn divide_needs_every_amount_divisible() {
        let (iron, gold) = (item("minecraft:iron_ingot"), item("minecraft:gold_ingot"));
        let pattern = processing(&[(iron.clone(), 20)], &[(gold.clone(), 10)]);
        let halved = after(pattern, Action::Divide(2));
        assert_eq!(halved, processing(&[(iron.clone(), 10)], &[(gold.clone(), 5)]));
        assert_eq!(after(halved.clone(), Action::Divide(2)), halved);
        let condensed = processing(&[(iron.clone(), 2)], &[(gold.clone(), 3), (gold.clone(), 3)]);
        assert_eq!(after(condensed, Action::Divide(2)), processing(&[(iron, 1)], &[(gold, 3)]));
    }

    #[test]
    fn scaling_leaves_crafting_patterns() {
        let stick = crafting("minecraft:oak_planks", 2);
        assert_eq!(after(stick.clone(), Action::Multiply(2)), stick);
    }

    #[test]
    fn replace_swaps_inputs_and_outputs_and_removes_with_nothing() {
        let (iron, coal, gold) = (item("minecraft:iron_ingot"), item("minecraft:coal"), item("minecraft:gold_ingot"));
        let pattern = processing(&[(iron.clone(), 2), (coal.clone(), 1)], &[(gold.clone(), 1), (iron.clone(), 4)]);

        let mut slots = menu(&[(0, pattern.clone()), (REPLACE, Stack::Item("minecraft:iron_ingot")), (WITH, Stack::Item("minecraft:coal"))]);
        apply(&Fake, &mut slots, Action::Replace);
        assert_eq!(slots[0], Some(processing(&[(coal.clone(), 2), (coal.clone(), 1)], &[(gold.clone(), 1), (coal.clone(), 4)])));

        let mut slots = menu(&[(0, pattern.clone()), (REPLACE, Stack::Item("minecraft:iron_ingot"))]);
        apply(&Fake, &mut slots, Action::Replace);
        let removed = cells(PatternMode::Processing, &[None, Some((coal, 1))], &[Some((gold, 1)), None]);
        assert_eq!(slots[0], Some(Stack::Pattern(removed)));

        let mut slots = menu(&[(0, pattern.clone()), (REPLACE, Stack::Item("minecraft:gold_ingot"))]);
        apply(&Fake, &mut slots, Action::Replace);
        assert_eq!(slots[0], Some(pattern), "removing the primary output makes no pattern");
    }

    #[test]
    fn invalid_crafting_replace_leaves_the_pattern() {
        let replace = |pattern: &Stack, with: &'static str| {
            let mut slots = menu(&[(0, pattern.clone()), (REPLACE, Stack::Item("minecraft:oak_planks")), (WITH, Stack::Item(with))]);
            apply(&Fake, &mut slots, Action::Replace);
            slots[0].take().unwrap()
        };
        let stick = crafting("minecraft:oak_planks", 2);
        assert_eq!(replace(&stick, "minecraft:birch_planks"), crafting("minecraft:birch_planks", 2));
        assert_eq!(replace(&stick, "minecraft:oak_log"), stick, "no recipe");
        let door = crafting("minecraft:oak_planks", 6);
        assert_eq!(replace(&door, "minecraft:birch_planks"), door, "another recipe");
    }

    #[test]
    fn clear_blanks_encoded_patterns_only() {
        let mut slots = menu(&[(0, crafting("minecraft:oak_planks", 2)), (26, Stack::Item("minecraft:stick")), (TARGET, crafting("minecraft:oak_planks", 2))]);
        apply(&Fake, &mut slots, Action::Clear);
        assert_eq!(slots[0], Some(Stack::Blank(1)));
        assert_eq!(slots[26], Some(Stack::Item("minecraft:stick")));
        assert_eq!(slots[TARGET], Some(crafting("minecraft:oak_planks", 2)));
    }

    #[test]
    fn clone_uses_one_blank_only_for_an_empty_output() {
        let target = crafting("minecraft:oak_planks", 2);
        let mut slots = menu(&[(TARGET, target.clone()), (29, Stack::Blank(2))]);
        apply(&Fake, &mut slots, Action::Clone);
        assert_eq!((&slots[TARGET], &slots[CLONE], &slots[29]), (&Some(target.clone()), &Some(target.clone()), &Some(Stack::Blank(1))));

        let other = crafting("minecraft:birch_planks", 2);
        slots[TARGET] = Some(other.clone());
        apply(&Fake, &mut slots, Action::Clone);
        assert_eq!((&slots[CLONE], &slots[29]), (&Some(other), &Some(Stack::Blank(1))));

        slots[CLONE] = None;
        apply(&Fake, &mut slots, Action::Clone);
        assert_eq!(slots[29], None);
        slots[CLONE] = None;
        apply(&Fake, &mut slots, Action::Clone);
        assert_eq!(slots[CLONE], None, "no blank left");
    }
}
