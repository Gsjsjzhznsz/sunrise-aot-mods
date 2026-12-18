//! The pure harvest plan for a broken tier-6 crop and the mod's process-global roll source.
//!
//! `MysticalCropBlock.getDrops` (Mystical Agriculture 9.0.12): the tier's essence and seeds from
//! [`runtime::harvest`], then, for a ripe crop only, `Math.random() < fertilizedEssenceChance` adds one
//! `mysticalagriculture:fertilized_essence`. No `mod_api` types, so `cargo test` covers it.

use std::hash::{BuildHasher, RandomState};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::runtime;

/// The parent's `fertilizedEssenceChance` default; MA does not publish its config to add-ons (D-MAA2-B).
pub(crate) const FERTILIZED_ESSENCE_CHANCE: f64 = 0.1;

/// Which item a planned stack is; the glue maps each to its resolved key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drop {
    /// The crop's own essence.
    Essence,
    /// The crop's own seeds.
    Seeds,
    /// The parent's fertilized essence.
    Fertilized,
}

/// The stacks a broken crop leaves, in drop order, each with a count above zero.
pub(crate) type Stacks = Vec<(Drop, u32)>;

/// `MysticalCropBlock.getDrops` for a tier-6 crop of `age`: essence, then seeds, then one fertilized
/// essence when the crop is ripe and the single `roll` (drawn only then) is below `chance`.
pub(crate) fn plan(age: u8, roll: impl FnOnce() -> f64, chance: f64) -> Stacks {
    let harvest = runtime::harvest(age);
    let fertilized = u32::from(runtime::is_ripe(age) && roll() < chance);
    [
        (Drop::Essence, harvest.essence),
        (Drop::Seeds, harvest.seeds),
        (Drop::Fertilized, fertilized),
    ]
    .into_iter()
    .filter(|&(_, count)| count > 0)
    .collect()
}

/// SplitMix64's golden-ratio increment.
const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// The mod's one process-global random source, like upstream's `Math.random()`: seeded once per process.
static SEED: OnceLock<AtomicU64> = OnceLock::new();

/// A uniform draw in [0, 1) from the top 53 bits of the next SplitMix64 output, lock-free.
pub(crate) fn next_f64() -> f64 {
    let state = SEED.get_or_init(|| AtomicU64::new(RandomState::new().hash_one(0u8)));
    let mut z = state
        .fetch_add(GOLDEN_GAMMA, Ordering::Relaxed)
        .wrapping_add(GOLDEN_GAMMA);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const RIPE: u8 = runtime::MAX_AGE;

    #[test]
    fn a_ripe_crop_adds_a_fertilized_essence_below_the_chance() {
        for roll in [0.0, 0.05, 0.099_999] {
            assert_eq!(
                plan(RIPE, || roll, FERTILIZED_ESSENCE_CHANCE),
                [(Drop::Essence, 1), (Drop::Seeds, 1), (Drop::Fertilized, 1)],
                "roll {roll}"
            );
        }
    }

    #[test]
    fn a_ripe_crop_adds_none_at_or_above_the_chance() {
        for roll in [FERTILIZED_ESSENCE_CHANCE, 0.5, 0.999] {
            assert_eq!(
                plan(RIPE, || roll, FERTILIZED_ESSENCE_CHANCE),
                [(Drop::Essence, 1), (Drop::Seeds, 1)],
                "roll {roll}"
            );
        }
        assert_eq!(
            plan(RIPE, || 0.0, 0.0),
            [(Drop::Essence, 1), (Drop::Seeds, 1)]
        );
    }

    #[test]
    fn a_young_crop_never_rolls_the_chance() {
        for age in 0..RIPE {
            assert_eq!(
                plan(age, || panic!("a young crop drew a roll"), 1.0),
                [(Drop::Seeds, 1)],
                "age {age}"
            );
        }
    }

    #[test]
    fn the_roll_is_drawn_once_and_only_for_a_ripe_crop() {
        for age in 0..=RIPE {
            let draws = Cell::new(0);
            let _ = plan(
                age,
                || {
                    draws.set(draws.get() + 1);
                    0.5
                },
                FERTILIZED_ESSENCE_CHANCE,
            );
            assert_eq!(draws.get(), u32::from(age == RIPE), "age {age}");
        }
    }

    #[test]
    fn the_stacks_are_essence_then_seeds_then_fertilized() {
        let order: Vec<Drop> = plan(RIPE, || 0.0, 1.0)
            .into_iter()
            .map(|(drop, _)| drop)
            .collect();
        assert_eq!(order, [Drop::Essence, Drop::Seeds, Drop::Fertilized]);
    }

    #[test]
    fn the_chance_is_the_parents_default() {
        assert_eq!(FERTILIZED_ESSENCE_CHANCE, 0.1);
    }

    #[test]
    fn the_random_source_stays_in_the_unit_interval_and_moves() {
        let draws: Vec<f64> = (0..10_000).map(|_| next_f64()).collect();
        assert!(draws.iter().all(|draw| (0.0..1.0).contains(draw)));
        assert!(draws.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(draws.iter().any(|&draw| draw < 0.5));
        assert!(draws.iter().any(|&draw| draw >= 0.5));
    }
}
