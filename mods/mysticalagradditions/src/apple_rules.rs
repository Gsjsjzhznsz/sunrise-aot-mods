//! The essence apples' pure rules (upstream `util/EssenceAppleTier.java`), with no `mod_api` types.
// Nothing calls these until `maa-4-rust-apple` lands.
#![allow(dead_code)]

/// The effects in tier order; tier *t* grants the first `effect_count` of them.
pub const EFFECTS: [&str; 6] = [
    "minecraft:absorption",
    "minecraft:speed",
    "minecraft:resistance",
    "minecraft:regeneration",
    "minecraft:strength",
    "minecraft:haste",
];

/// One apple tier's food values and effect count.
pub struct Tier {
    pub name: &'static str,
    pub nutrition: i32,
    pub saturation_modifier: f32,
    pub effect_count: usize,
}

/// The six tiers, inferium to insanium (`EssenceAppleTier`).
pub const TIERS: [Tier; 6] = [
    Tier {
        name: "inferium",
        nutrition: 6,
        saturation_modifier: 0.3,
        effect_count: 1,
    },
    Tier {
        name: "prudentium",
        nutrition: 8,
        saturation_modifier: 0.4,
        effect_count: 2,
    },
    Tier {
        name: "tertium",
        nutrition: 10,
        saturation_modifier: 0.5,
        effect_count: 3,
    },
    Tier {
        name: "imperium",
        nutrition: 12,
        saturation_modifier: 0.6,
        effect_count: 4,
    },
    Tier {
        name: "supremium",
        nutrition: 16,
        saturation_modifier: 0.7,
        effect_count: 5,
    },
    Tier {
        name: "insanium",
        nutrition: 20,
        saturation_modifier: 0.8,
        effect_count: 6,
    },
];

/// `nutrition * modifier * 2.0`, the `minecraft:food` saturation.
pub fn saturation(tier: &Tier) -> f32 {
    tier.nutrition as f32 * tier.saturation_modifier * 2.0
}

/// Tier `1..=6` to its effects, `EFFECTS[..effect_count]`; any other tier has none.
pub fn effects(tier: i32) -> &'static [&'static str] {
    match usize::try_from(tier)
        .ok()
        .and_then(|t| TIERS.get(t.checked_sub(1)?))
    {
        Some(tier) => &EFFECTS[..tier.effect_count],
        None => &[],
    }
}

/// The effect's new duration in ticks: the current one plus `seconds * 20`, saturating and never below 0.
pub fn new_duration(current_ticks: i32, seconds: i32) -> i32 {
    current_ticks
        .saturating_add(seconds.saturating_mul(20))
        .max(0)
}

/// The tooltip's `m:ss` form of a duration in seconds.
pub fn tooltip_time(seconds: i32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tier_table_matches_9_0_5() {
        let rows: Vec<_> = TIERS
            .iter()
            .map(|t| (t.name, t.nutrition, t.saturation_modifier, t.effect_count))
            .collect();
        assert_eq!(
            rows,
            [
                ("inferium", 6, 0.3, 1),
                ("prudentium", 8, 0.4, 2),
                ("tertium", 10, 0.5, 3),
                ("imperium", 12, 0.6, 4),
                ("supremium", 16, 0.7, 5),
                ("insanium", 20, 0.8, 6),
            ]
        );
        assert_eq!(
            EFFECTS,
            [
                "minecraft:absorption",
                "minecraft:speed",
                "minecraft:resistance",
                "minecraft:regeneration",
                "minecraft:strength",
                "minecraft:haste",
            ]
        );
    }

    #[test]
    fn saturation_is_nutrition_times_modifier_times_two() {
        let want = [3.6_f32, 6.4, 10.0, 14.4, 22.4, 32.0];
        for (tier, want) in TIERS.iter().zip(want) {
            assert!(
                (saturation(tier) - want).abs() < 1e-4,
                "{}: {}",
                tier.name,
                saturation(tier)
            );
        }
    }

    #[test]
    fn each_tier_adds_one_effect_to_the_one_below() {
        for tier in 1..=6_i32 {
            assert_eq!(effects(tier), &EFFECTS[..tier as usize]);
            if tier > 1 {
                assert_eq!(effects(tier)[..tier as usize - 1], *effects(tier - 1));
            }
        }
    }

    #[test]
    fn a_tier_outside_one_to_six_has_no_effects() {
        for tier in [i32::MIN, -1, 0, 7, i32::MAX] {
            assert!(effects(tier).is_empty(), "tier {tier}");
        }
    }

    #[test]
    fn a_new_duration_adds_the_current_one() {
        assert_eq!(new_duration(0, 180), 3600);
        assert_eq!(new_duration(100, 180), 3700);
        assert_eq!(new_duration(100, 1), 120);
    }

    #[test]
    fn a_duration_saturates_instead_of_wrapping() {
        assert_eq!(new_duration(0, i32::MAX), i32::MAX);
        assert_eq!(new_duration(0, 107_374_183), i32::MAX);
        assert_eq!(new_duration(i32::MAX, 1), i32::MAX);
        assert_eq!(new_duration(i32::MAX, i32::MAX), i32::MAX);
        assert_eq!(new_duration(i32::MIN, 1), 0);
    }

    #[test]
    fn tooltip_time_is_minutes_and_two_digit_seconds() {
        assert_eq!(tooltip_time(180), "3:00");
        assert_eq!(tooltip_time(59), "0:59");
        assert_eq!(tooltip_time(61), "1:01");
        assert_eq!(tooltip_time(3600), "60:00");
    }
}
