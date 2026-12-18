//! The ores' break experience (Cucumber `BaseOreBlock`): Sunrise samples block experience by id, so each ore answers `exp_drop`.
use crate::support::next_f64;
use mod_api::{BlockPart, ExpDropEvent, LevelHost, Registrar};

/// Each ore and its experience range, `ModBlocks.java:85-89`.
const ORES: [(&str, i32, i32); 5] = [
    ("mysticalagriculture:prosperity_ore", 2, 5),
    ("mysticalagriculture:deepslate_prosperity_ore", 2, 5),
    ("mysticalagriculture:inferium_ore", 2, 5),
    ("mysticalagriculture:deepslate_inferium_ore", 2, 5),
    ("mysticalagriculture:soulium_ore", 3, 7),
];

/// Attach each ore's experience Part; a missing ore refuses the mod.
pub(crate) fn register(r: &mut dyn Registrar) {
    for (id, min, max) in ORES {
        let ore = r.block_key(id);
        r.block_part(ore, Ore { min, max });
    }
}

/// `UniformInt.sample`: `min + floor(roll * (max - min + 1))` for a roll in [0, 1).
fn uniform(min: i32, max: i32, roll: f64) -> i32 {
    let span = f64::from(max - min + 1);
    min + ((roll * span) as i32).min(max - min)
}

struct Ore {
    min: i32,
    max: i32,
}

#[mod_api::sunrise_part]
impl BlockPart for Ore {
    /// The experience before enchantments, drawn uniformly from the ore's range.
    fn exp_drop(&self, _: &dyn LevelHost, _: &mut ExpDropEvent<'_>) -> Option<i32> {
        Some(uniform(self.min, self.max, next_f64()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_draw_covers_the_range_inclusively() {
        assert_eq!(uniform(2, 5, 0.0), 2);
        assert_eq!(uniform(2, 5, 0.2499), 2);
        assert_eq!(uniform(2, 5, 0.25), 3);
        assert_eq!(uniform(2, 5, 0.999_999), 5);
        assert_eq!(uniform(3, 7, 0.0), 3);
        assert_eq!(uniform(3, 7, 0.999_999), 7);
    }

    #[test]
    fn the_ranges_are_upstreams() {
        let ranges: Vec<_> = ORES.iter().map(|&(_, min, max)| (min, max)).collect();
        assert_eq!(ranges, [(2, 5), (2, 5), (2, 5), (2, 5), (3, 7)]);
        assert!(ORES.iter().all(|(id, ..)| id.ends_with("_ore")));
    }
}
