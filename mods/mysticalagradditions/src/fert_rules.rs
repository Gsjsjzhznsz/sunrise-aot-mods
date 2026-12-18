//! The pure rules of Mystical Agriculture's two fertilizers on a tier-6 crop
//! (`FertilizedEssenceItem.applyFertilizer`, `MysticalFertilizerItem.applyFertilizer`); [`crate::fertilizers`] applies them.

use crate::runtime;

/// The level event both fertilizers send after a use (`levelEvent(1505, pos, 0)`): bone-meal particles.
pub(crate) const PLANT_GROWTH_EVENT: i32 = 1505;

/// Which of the parent's fertilizers is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fertilizer {
    /// `fertilized_essence`: `CropBlock.performBonemeal`, an age increase of `nextInt(2, 5)`.
    Essence,
    /// `mystical_fertilizer`: `getStateForAge(getMaxAge())`.
    Mystical,
}

/// What one use on a tier-6 crop does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Not a bone-meal target (no crux, or ripe): nothing happens and nothing is spent.
    Pass,
    /// A target the tier does not let grow: spend one and send [`PLANT_GROWTH_EVENT`].
    Spend,
    /// Set the crop's `age`, spend one and send [`PLANT_GROWTH_EVENT`].
    Grow(u8),
}

/// `Mth.nextInt(random, 2, 5)` from a uniform draw in [0, 1): `CropBlock.getBonemealAgeIncrease`.
pub(crate) fn growth_roll(draw: f64) -> u8 {
    2 + (draw * 4.0).clamp(0.0, 3.0) as u8
}

/// `MysticalCropBlock.isValidBonemealTarget`: `canGrow && !isMaxAge`.
pub(crate) fn is_target(age: u8, can_grow: bool) -> bool {
    can_grow && !runtime::is_ripe(age)
}

/// One use on a tier-6 crop at `age`. `can_grow` is `MysticalCropBlock.canGrow`, `fertilizable` is
/// `fertilizableTier6Crops`. `draw` is asked once, and only when the essence grows the crop.
pub(crate) fn plan(
    fertilizer: Fertilizer,
    age: u8,
    can_grow: bool,
    fertilizable: bool,
    draw: impl FnOnce() -> f64,
) -> Action {
    if !is_target(age, can_grow) {
        return Action::Pass;
    }
    if !fertilizable {
        return Action::Spend;
    }
    let grown = match fertilizer {
        Fertilizer::Essence => age.saturating_add(growth_roll(draw())),
        Fertilizer::Mystical => runtime::MAX_AGE,
    };
    Action::Grow(grown.min(runtime::MAX_AGE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [Fertilizer; 2] = [Fertilizer::Essence, Fertilizer::Mystical];

    fn no_draw() -> f64 {
        panic!("an unplanned draw")
    }

    #[test]
    fn default_config_spends_one_and_does_not_grow() {
        for fertilizer in BOTH {
            for age in 0..runtime::MAX_AGE {
                assert_eq!(plan(fertilizer, age, true, false, no_draw), Action::Spend);
            }
        }
    }

    #[test]
    fn no_crux_or_ripe_is_not_spent() {
        for fertilizer in BOTH {
            for fertilizable in [false, true] {
                for age in 0..=runtime::MAX_AGE {
                    assert_eq!(
                        plan(fertilizer, age, false, fertilizable, no_draw),
                        Action::Pass
                    );
                }
                assert_eq!(
                    plan(fertilizer, runtime::MAX_AGE, true, fertilizable, no_draw),
                    Action::Pass
                );
            }
        }
    }

    #[test]
    fn fertilizable_essence_adds_two_to_five_and_caps_at_seven() {
        let essence = |age, draw| plan(Fertilizer::Essence, age, true, true, || draw);
        assert_eq!(essence(0, 0.0), Action::Grow(2));
        assert_eq!(essence(0, 0.999), Action::Grow(5));
        assert_eq!(essence(1, 0.5), Action::Grow(5));
        assert_eq!(essence(5, 0.0), Action::Grow(7));
        assert_eq!(essence(6, 0.999), Action::Grow(7));
        let mut draws = 0;
        let _ = plan(Fertilizer::Essence, 3, true, true, || {
            draws += 1;
            0.5
        });
        assert_eq!(draws, 1);
    }

    #[test]
    fn fertilizable_mystical_ripens_at_once() {
        for age in 0..runtime::MAX_AGE {
            assert_eq!(
                plan(Fertilizer::Mystical, age, true, true, no_draw),
                Action::Grow(runtime::MAX_AGE)
            );
        }
    }

    #[test]
    fn growth_roll_matches_nextint_2_5() {
        assert_eq!(growth_roll(0.0), 2);
        assert_eq!(growth_roll(0.249_999), 2);
        assert_eq!(growth_roll(0.25), 3);
        assert_eq!(growth_roll(0.5), 4);
        assert_eq!(growth_roll(0.75), 5);
        assert_eq!(growth_roll(0.999_999_999), 5);
        let rolls: Vec<u8> = (0..1000)
            .map(|i| growth_roll(f64::from(i) / 1000.0))
            .collect();
        for value in 2..=5 {
            assert_eq!(rolls.iter().filter(|&&roll| roll == value).count(), 250);
        }
    }
}
