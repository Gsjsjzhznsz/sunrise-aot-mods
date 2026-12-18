//! Pure infusion-recipe rules: shapeless perfect matching and the ingredient-count check (`ma-3-rust-recipe`).
use crate::altar_wire::MAX_INGREDIENTS;

/// The assignment stack → ingredient when every stack and every ingredient is used exactly once, from
/// `fits[stack][ingredient]`.
pub(crate) fn perfect_match(fits: &[Vec<bool>]) -> Option<Vec<usize>> {
    let size = fits.len();
    if fits.iter().any(|row| row.len() != size) {
        return None;
    }
    let mut owner: Vec<Option<usize>> = vec![None; size];
    for stack in 0..size {
        let mut seen = vec![false; size];
        if !augment(fits, stack, &mut seen, &mut owner) {
            return None;
        }
    }
    let mut assignment = vec![0; size];
    for (ingredient, stack) in owner.into_iter().enumerate() {
        assignment[stack?] = ingredient;
    }
    Some(assignment)
}

/// Kuhn's augmenting path from `stack`; `owner[ingredient]` is the stack holding it.
fn augment(
    fits: &[Vec<bool>],
    stack: usize,
    seen: &mut [bool],
    owner: &mut [Option<usize>],
) -> bool {
    for ingredient in 0..fits[stack].len() {
        if !fits[stack][ingredient] || seen[ingredient] {
            continue;
        }
        seen[ingredient] = true;
        let free = match owner[ingredient] {
            None => true,
            Some(other) => augment(fits, other, seen, owner),
        };
        if free {
            owner[ingredient] = Some(stack);
            return true;
        }
    }
    false
}

/// `Err` with upstream's message when an infusion recipe names 0 or more than 8 ingredients.
pub(crate) fn validate_shape(ingredients: usize) -> Result<(), String> {
    if ingredients == 0 {
        Err("No ingredients for infusion recipe".to_owned())
    } else if ingredients > MAX_INGREDIENTS {
        Err(format!(
            "Too many ingredients for infusion recipe. The maximum is: {MAX_INGREDIENTS}"
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_permutation(assignment: &[usize]) -> bool {
        let mut sorted = assignment.to_vec();
        sorted.sort_unstable();
        sorted == (0..assignment.len()).collect::<Vec<_>>()
    }

    /// Every assigned pair fits.
    fn respects(fits: &[Vec<bool>], assignment: &[usize]) -> bool {
        assignment
            .iter()
            .enumerate()
            .all(|(stack, &ingredient)| fits[stack][ingredient])
    }

    #[test]
    fn an_identity_matrix_matches_each_stack_to_its_own_ingredient() {
        let fits: Vec<Vec<bool>> = (0..8)
            .map(|stack| (0..8).map(|ingredient| stack == ingredient).collect())
            .collect();
        assert_eq!(perfect_match(&fits), Some((0..8).collect()));
    }

    #[test]
    fn two_stacks_that_fit_only_the_first_ingredient_do_not_match() {
        let fits = vec![vec![true, false], vec![true, false]];
        assert_eq!(perfect_match(&fits), None);
    }

    #[test]
    fn a_shuffled_order_matches_as_a_permutation() {
        let order = [3, 0, 7, 1, 6, 2, 5, 4];
        let fits: Vec<Vec<bool>> = order
            .iter()
            .map(|&wanted| (0..8).map(|ingredient| ingredient == wanted).collect())
            .collect();
        let assignment = perfect_match(&fits).expect("a permutation matches");
        assert!(is_permutation(&assignment));
        assert_eq!(assignment, order.to_vec());
    }

    #[test]
    fn a_greedy_first_choice_is_undone_by_an_augmenting_path() {
        let fits = vec![vec![true, true], vec![true, false]];
        assert_eq!(perfect_match(&fits), Some(vec![1, 0]));
    }

    #[test]
    fn different_sizes_do_not_match() {
        assert_eq!(perfect_match(&[vec![true, true]]), None);
        assert_eq!(perfect_match(&[vec![true], vec![true]]), None);
        assert_eq!(perfect_match(&[vec![true, true], vec![true]]), None);
    }

    #[test]
    fn nothing_against_nothing_is_an_empty_match() {
        assert_eq!(perfect_match(&[]), Some(vec![]));
    }

    #[test]
    fn the_shape_takes_one_through_eight_ingredients() {
        assert_eq!(
            validate_shape(0),
            Err("No ingredients for infusion recipe".to_owned())
        );
        assert_eq!(
            validate_shape(9),
            Err("Too many ingredients for infusion recipe. The maximum is: 8".to_owned())
        );
        assert_eq!(validate_shape(1), Ok(()));
        assert_eq!(validate_shape(8), Ok(()));
    }

    #[test]
    fn the_dirt_essence_alternation_matches_from_any_pedestal_order() {
        let dirt_essence = [true, false, true, false, true, false, true, false];
        let orders: [[bool; 8]; 4] = [
            [true, false, true, false, true, false, true, false],
            [false, true, false, true, false, true, false, true],
            [true, true, true, true, false, false, false, false],
            [false, false, true, false, true, true, false, true],
        ];
        for stacks in orders {
            let fits: Vec<Vec<bool>> = stacks
                .iter()
                .map(|&dirt| dirt_essence.iter().map(|&want| want == dirt).collect())
                .collect();
            let assignment = perfect_match(&fits).expect("four of each always match");
            assert!(is_permutation(&assignment));
            assert!(respects(&fits, &assignment));
        }
        let five_dirt = [true, true, true, true, true, false, false, false];
        let fits: Vec<Vec<bool>> = five_dirt
            .iter()
            .map(|&dirt| dirt_essence.iter().map(|&want| want == dirt).collect())
            .collect();
        assert_eq!(perfect_match(&fits), None);
    }
}
