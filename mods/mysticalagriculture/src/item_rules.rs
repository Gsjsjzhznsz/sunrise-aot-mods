//! The pure fertilizer (`applyFertilizer`) and crystal (`BaseReusableItem`) rules of MA-2 `ma-2-rust-items`.

use mod_api::Registrar;

use crate::seam;

/// The rules register nothing; [`crate::items`] attaches the Parts that apply them.
pub(crate) fn register(_: &mut dyn Registrar) {}

/// `ModConfigs.INFUSION_CRYSTAL_USES`: an infusion crystal's crafts before it breaks.
pub(crate) const INFUSION_CRYSTAL_USES: u32 = 1000;

/// `ModConfigs.FERTILIZED_ESSENCE_DROP_CHANCE`, which only the fertilized essence tooltip reads in this slice.
pub(crate) const FERTILIZED_ESSENCE_DROP_CHANCE: f64 = 0.1;

/// The level event both fertilizers send after a use (`levelEvent(1505, pos, 0)`): bone-meal particles.
pub(crate) const PLANT_GROWTH_EVENT: i32 = 1505;

/// Vanilla crops in `#minecraft:crops` whose last age is another block (`TorchflowerCropBlock.getStateForAge`).
const RIPENS_INTO: [(&str, &str); 1] = [("minecraft:torchflower_crop", "minecraft:torchflower")];

/// Blocks in `#minecraft:crops` that are not `CropBlock`s, so the mystical fertilizer treats them as bone meal.
pub(crate) const NOT_CROP_BLOCKS: [&str; 3] = [
    "minecraft:melon_stem",
    "minecraft:pumpkin_stem",
    "minecraft:pitcher_crop",
];

/// Which fertilizer is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fertilizer {
    /// `fertilized_essence`: bone meal that always grows mystical crops.
    Essence,
    /// `mystical_fertilizer`: ripens crops at once.
    Mystical,
}

/// The block a fertilizer is used on, as the glue classifies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target<'a> {
    /// A block in `#mysticalagriculture:crops` at `age` of `max`.
    ModCrop { age: u8, max: u8 },
    /// A vanilla `CropBlock` (`#minecraft:crops` less [`NOT_CROP_BLOCKS`]) with id `id`, at `age` of `max`.
    VanillaCrop { id: &'a str, age: u8, max: u8 },
    /// A block in `#minecraft:saplings`.
    Sapling,
    /// A block in `#mysticalagriculture:addon_crops`: another mod's crop, which answers the fertilizer itself.
    Addon,
    /// Any other block.
    Other,
}

/// What a fertilizer use does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Not a target: nothing happens and nothing is spent.
    Pass,
    /// Set the crop's `age`, spend one, send [`PLANT_GROWTH_EVENT`].
    SetAge(u8),
    /// Replace the crop with block `id`'s default state, spend one, send [`PLANT_GROWTH_EVENT`].
    Replace(&'static str),
    /// Apply bone meal through the level; spend one when it reports growth.
    BoneMeal,
}

/// `Mth.nextInt(random, 2, 5)` from a uniform draw in [0, 1): `CropBlock.getBonemealAgeIncrease`.
pub(crate) fn growth_roll(draw: f64) -> u8 {
    2 + (draw * 4.0).clamp(0.0, 3.0) as u8
}

/// `CropBlock.performBonemeal`: `age + roll`, capped at `max`.
pub(crate) fn fertilize(age: u8, max: u8, roll_2_to_5: u8) -> u8 {
    age.saturating_add(roll_2_to_5).min(max)
}

/// `crop.getStateForAge(crop.getMaxAge())`: the mystical fertilizer ripens at once.
pub(crate) fn mystical(_age: u8, max: u8) -> u8 {
    max
}

/// The block a vanilla crop becomes at its last age, when that is not the crop itself.
pub(crate) fn ripens_into(id: &str) -> Option<&'static str> {
    RIPENS_INTO
        .iter()
        .find_map(|&(crop, ripe)| (crop == id).then_some(ripe))
}

/// One fertilizer use on `target`. `draw` is asked once, and only when the essence grows a mystical crop.
pub(crate) fn plan<'a>(
    fertilizer: Fertilizer,
    target: Target<'a>,
    draw: impl FnOnce() -> f64,
) -> Action {
    match (fertilizer, target) {
        (_, Target::Addon) => Action::Pass,
        (_, Target::ModCrop { age, max }) if age >= max => Action::Pass,
        (Fertilizer::Essence, Target::ModCrop { age, max }) => {
            Action::SetAge(fertilize(age, max, growth_roll(draw())))
        }
        (Fertilizer::Mystical, Target::ModCrop { age, max }) => Action::SetAge(mystical(age, max)),
        (Fertilizer::Mystical, Target::VanillaCrop { id, age, max }) => match ripens_into(id) {
            Some(ripe) => Action::Replace(ripe),
            None if age >= max => Action::Pass,
            None => Action::SetAge(mystical(age, max)),
        },
        // D-MA2-A (a): the engine cannot grow a tree on demand, so the mystical fertilizer leaves saplings alone.
        (Fertilizer::Mystical, Target::Sapling) => Action::Pass,
        (Fertilizer::Essence, Target::VanillaCrop { .. } | Target::Sapling)
        | (_, Target::Other) => Action::BoneMeal,
    }
}

/// A crystal's crafting remainder; either way the stack is bare, with every other component dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Remainder {
    /// A fresh crystal, damage 0.
    Fresh,
    /// A crystal at this damage.
    Damaged(u32),
}

/// `getCraftingRemainder`: unbreakable or a `roll` above `1F / (unbreaking + 1)` is fresh (D-MA2-B), else damage + 1.
pub(crate) fn crystal_remainder(
    damage: u32,
    max: u32,
    unbreaking: u32,
    unbreakable: bool,
    roll: impl FnOnce() -> f64,
) -> Option<Remainder> {
    if unbreakable {
        return Some(Remainder::Fresh);
    }
    // Java divides in float and widens the quotient for the comparison with the double.
    let keep = f64::from(1.0_f32 / (unbreaking as f32 + 1.0));
    if roll() > keep {
        return Some(Remainder::Fresh);
    }
    let damage = damage.saturating_add(1);
    (damage <= max).then_some(Remainder::Damaged(damage))
}

/// The uses-left tooltip number, `max − damage + 1`.
pub(crate) fn uses_left(damage: u32, max: u32) -> u32 {
    (max + 1).saturating_sub(damage)
}

/// The tooltip's drop chance as a whole percent, `(int) (chance * 100)`.
pub(crate) fn percent(chance: f64) -> i32 {
    (chance * 100.0) as i32
}

/// The highest value of an integer `age` property, from its legal values.
pub(crate) fn max_age<'a>(values: impl IntoIterator<Item = &'a str>) -> Option<u8> {
    values
        .into_iter()
        .filter_map(|value| value.parse().ok())
        .max()
}

/// `InfusedFarmlandBlock.appendHoverText`: the tier name's translation key and text colour, `None` for an unknown tier.
pub(crate) fn tier_tooltip(level: u8) -> Option<(String, &'static str)> {
    let tier = seam::Tier::by_level(level)?;
    Some((
        format!("cropTier.{}.{}", seam::NAMESPACE, tier.level),
        tier.text_color,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `InfusionCrystalItem.getMaxDamage`: uses − 1, the damage of the crystal's last use.
    const INFUSION_CRYSTAL_MAX_DAMAGE: u32 = INFUSION_CRYSTAL_USES - 1;

    fn no_draw() -> f64 {
        panic!("an unplanned draw")
    }

    #[test]
    fn the_growth_roll_maps_the_unit_interval_onto_two_through_five() {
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

    #[test]
    fn fertilizing_adds_the_roll_and_stops_at_the_last_age() {
        assert_eq!(fertilize(0, 7, 2), 2);
        assert_eq!(fertilize(0, 7, 5), 5);
        assert_eq!(fertilize(3, 7, 4), 7);
        assert_eq!(fertilize(5, 7, 2), 7);
        assert_eq!(fertilize(6, 7, 5), 7);
        assert_eq!(fertilize(u8::MAX, 7, 5), 7);
    }

    #[test]
    fn the_mystical_rule_always_answers_the_last_age() {
        for age in 0..=7 {
            assert_eq!(mystical(age, 7), 7);
        }
        assert_eq!(mystical(0, 3), 3);
    }

    #[test]
    fn the_essence_grows_a_young_mystical_crop_by_one_draw() {
        let crop = Target::ModCrop { age: 0, max: 7 };
        assert_eq!(plan(Fertilizer::Essence, crop, || 0.0), Action::SetAge(2));
        assert_eq!(plan(Fertilizer::Essence, crop, || 0.99), Action::SetAge(5));
        let late = Target::ModCrop { age: 5, max: 7 };
        assert_eq!(plan(Fertilizer::Essence, late, || 0.0), Action::SetAge(7));
    }

    #[test]
    fn a_ripe_mystical_crop_is_not_a_target_and_draws_nothing() {
        let ripe = Target::ModCrop { age: 7, max: 7 };
        assert_eq!(plan(Fertilizer::Essence, ripe, no_draw), Action::Pass);
        assert_eq!(plan(Fertilizer::Mystical, ripe, no_draw), Action::Pass);
    }

    #[test]
    fn the_mystical_fertilizer_ripens_mod_and_vanilla_crops_without_a_draw() {
        let crop = Target::ModCrop { age: 0, max: 7 };
        assert_eq!(plan(Fertilizer::Mystical, crop, no_draw), Action::SetAge(7));
        let wheat = Target::VanillaCrop {
            id: "minecraft:wheat",
            age: 0,
            max: 7,
        };
        assert_eq!(
            plan(Fertilizer::Mystical, wheat, no_draw),
            Action::SetAge(7)
        );
        let beetroots = Target::VanillaCrop {
            id: "minecraft:beetroots",
            age: 1,
            max: 3,
        };
        assert_eq!(
            plan(Fertilizer::Mystical, beetroots, no_draw),
            Action::SetAge(3)
        );
    }

    #[test]
    fn a_ripe_vanilla_crop_is_not_a_mystical_target() {
        let ripe = Target::VanillaCrop {
            id: "minecraft:carrots",
            age: 7,
            max: 7,
        };
        assert_eq!(plan(Fertilizer::Mystical, ripe, no_draw), Action::Pass);
    }

    #[test]
    fn the_torchflower_crop_ripens_into_the_torchflower_from_any_age() {
        for age in 0..=1 {
            let crop = Target::VanillaCrop {
                id: "minecraft:torchflower_crop",
                age,
                max: 1,
            };
            assert_eq!(
                plan(Fertilizer::Mystical, crop, no_draw),
                Action::Replace("minecraft:torchflower")
            );
        }
        assert_eq!(ripens_into("minecraft:wheat"), None);
    }

    #[test]
    fn saplings_are_left_alone_by_the_mystical_fertilizer_and_bone_mealed_by_the_essence() {
        assert_eq!(
            plan(Fertilizer::Mystical, Target::Sapling, no_draw),
            Action::Pass
        );
        assert_eq!(
            plan(Fertilizer::Essence, Target::Sapling, no_draw),
            Action::BoneMeal
        );
    }

    #[test]
    fn an_addon_crop_is_left_to_its_owner_by_both_fertilizers_without_a_draw() {
        for fertilizer in [Fertilizer::Essence, Fertilizer::Mystical] {
            assert_eq!(plan(fertilizer, Target::Addon, no_draw), Action::Pass);
        }
    }

    #[test]
    fn everything_else_is_bone_meal_for_both_fertilizers() {
        let wheat = Target::VanillaCrop {
            id: "minecraft:wheat",
            age: 0,
            max: 7,
        };
        assert_eq!(plan(Fertilizer::Essence, wheat, no_draw), Action::BoneMeal);
        for fertilizer in [Fertilizer::Essence, Fertilizer::Mystical] {
            assert_eq!(plan(fertilizer, Target::Other, no_draw), Action::BoneMeal);
        }
    }

    #[test]
    fn the_crystal_has_one_thousand_uses() {
        assert_eq!(INFUSION_CRYSTAL_MAX_DAMAGE, 999);
        let mut damage = 0;
        let mut crafts = 0;
        while let Some(Remainder::Damaged(next)) =
            crystal_remainder(damage, INFUSION_CRYSTAL_MAX_DAMAGE, 0, false, || 0.5)
        {
            damage = next;
            crafts += 1;
        }
        assert_eq!(crafts + 1, INFUSION_CRYSTAL_USES);
    }

    #[test]
    fn a_crystal_takes_one_damage_per_craft_and_breaks_past_its_maximum() {
        let max = INFUSION_CRYSTAL_MAX_DAMAGE;
        assert_eq!(
            crystal_remainder(0, max, 0, false, || 0.0),
            Some(Remainder::Damaged(1))
        );
        assert_eq!(
            crystal_remainder(998, max, 0, false, || 0.0),
            Some(Remainder::Damaged(999))
        );
        assert_eq!(crystal_remainder(999, max, 0, false, || 0.0), None);
    }

    #[test]
    fn without_unbreaking_no_roll_saves_the_crystal() {
        let max = INFUSION_CRYSTAL_MAX_DAMAGE;
        for roll in [0.0, 0.5, 0.999_999_999_999] {
            assert_eq!(
                crystal_remainder(10, max, 0, false, || roll),
                Some(Remainder::Damaged(11))
            );
        }
    }

    #[test]
    fn an_unbreaking_skip_returns_a_fresh_crystal_whatever_its_damage() {
        let max = INFUSION_CRYSTAL_MAX_DAMAGE;
        assert_eq!(
            crystal_remainder(500, max, 3, false, || 0.3),
            Some(Remainder::Fresh)
        );
        assert_eq!(
            crystal_remainder(999, max, 3, false, || 0.3),
            Some(Remainder::Fresh)
        );
        assert_eq!(
            crystal_remainder(500, max, 3, false, || 0.2),
            Some(Remainder::Damaged(501))
        );
        assert_eq!(crystal_remainder(999, max, 3, false, || 0.2), None);
        assert_eq!(
            crystal_remainder(500, max, 3, false, || 0.25),
            Some(Remainder::Damaged(501))
        );
    }

    #[test]
    fn the_unbreaking_threshold_is_the_float_quotient() {
        let max = INFUSION_CRYSTAL_MAX_DAMAGE;
        // 1.0F / 3 widens to 0.3333333432674408, above the double 1/3.
        let between = 0.333_333_34;
        assert!(between > 1.0 / 3.0);
        assert!(between < f64::from(1.0_f32 / 3.0));
        assert_eq!(
            crystal_remainder(7, max, 2, false, || between),
            Some(Remainder::Damaged(8))
        );
        assert_eq!(
            crystal_remainder(7, max, 2, false, || 0.34),
            Some(Remainder::Fresh)
        );
    }

    #[test]
    fn the_master_crystal_always_returns_fresh_without_a_draw() {
        for damage in [0, 500, 999, u32::MAX] {
            assert_eq!(
                crystal_remainder(damage, 0, 0, true, no_draw),
                Some(Remainder::Fresh)
            );
        }
        assert_eq!(
            crystal_remainder(0, 0, 3, true, no_draw),
            Some(Remainder::Fresh)
        );
    }

    #[test]
    fn uses_left_counts_the_last_use() {
        let max = INFUSION_CRYSTAL_MAX_DAMAGE;
        assert_eq!(uses_left(0, max), 1000);
        assert_eq!(uses_left(998, max), 2);
        assert_eq!(uses_left(999, max), 1);
        assert_eq!(uses_left(1200, max), 0);
    }

    #[test]
    fn the_drop_chance_reads_ten_percent() {
        assert_eq!(percent(FERTILIZED_ESSENCE_DROP_CHANCE), 10);
        assert_eq!(percent(0.0), 0);
        assert_eq!(percent(1.0), 100);
    }

    #[test]
    fn the_last_age_is_the_highest_legal_value() {
        assert_eq!(max_age(["0", "1", "2", "3", "4", "5", "6", "7"]), Some(7));
        assert_eq!(max_age(["0", "1", "2", "3"]), Some(3));
        assert_eq!(max_age(["true", "false"]), None);
        assert_eq!(max_age([]), None);
    }

    #[test]
    fn the_non_crop_blocks_are_vanilla_ids() {
        for id in NOT_CROP_BLOCKS
            .iter()
            .chain(RIPENS_INTO.iter().flat_map(|(a, b)| [a, b]))
        {
            assert!(id.starts_with("minecraft:"), "{id}");
        }
    }

    #[test]
    fn the_tier_tooltip_names_the_tier_in_its_text_color() {
        let key = |level: u8| format!("cropTier.mysticalagriculture.{level}");
        assert_eq!(tier_tooltip(1), Some((key(1), "yellow")));
        assert_eq!(tier_tooltip(2), Some((key(2), "green")));
        assert_eq!(tier_tooltip(3), Some((key(3), "gold")));
        assert_eq!(tier_tooltip(4), Some((key(4), "aqua")));
        assert_eq!(tier_tooltip(5), Some((key(5), "red")));
        assert_eq!(tier_tooltip(0), None);
        assert_eq!(tier_tooltip(6), None);
    }
}
