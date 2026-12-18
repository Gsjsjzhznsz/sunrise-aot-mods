//! The pure insanium farmland rules, read from Mystical Agradditions 9.0.5 (`InfusedFarmlandBlock` with
//! `ModCropTiers.SIX`, `EssenceItem.useOn` → `FarmlandConverter.convert`). Nothing here names a `mod_api` type, so
//! `cargo test` runs the rules without the game; [`farmland`](crate::farmland) is their glue. The moisture rules
//! equal Mystical Agriculture's `farm_rules` (copied: D4 forbids a Cargo link).

use crate::{runtime, seam};

/// `FarmlandBlock.MOISTURE`'s highest value.
pub const MAX_MOISTURE: u8 = 7;

/// How far `FarmlandBlock.isNearWater` looks on each horizontal axis.
const WATER_REACH: i32 = 4;

/// The cells `FarmlandBlock.isNearWater` scans around `pos`: `BlockPos.betweenClosed(pos.offset(-4, 0, -4),
/// pos.offset(4, 1, 4))`, x fastest, then y (0 and 1), then z.
pub fn water_scan(pos: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    let [x, y, z] = pos;
    (z - WATER_REACH..=z + WATER_REACH).flat_map(move |cz| {
        (y..=y + 1)
            .flat_map(move |cy| (x - WATER_REACH..=x + WATER_REACH).map(move |cx| [cx, cy, cz]))
    })
}

/// `InfusedFarmlandBlock.randomTick`: the moisture to write, or `None` to leave the block alone. Away from water and
/// rain it dries one step at a time and stops at 0 (it never turns to dirt); near either it goes straight to 7.
#[must_use]
pub fn farmland_tick(moisture: u8, near_water: bool, raining: bool) -> Option<u8> {
    if !near_water && !raining {
        (moisture > 0).then(|| moisture - 1)
    } else {
        (moisture < MAX_MOISTURE).then_some(MAX_MOISTURE)
    }
}

/// The tier-6 essence, the one this add-on converts farmland with (`ModItems.INSANIUM_ESSENCE`).
pub const INSANIUM_ESSENCE: &str = "mysticalagradditions:insanium_essence";

/// The tier-1 vanilla farmland every essence converts.
pub const VANILLA_FARMLAND: &str = "minecraft:farmland";

/// An essence farmland (`IEssenceFarmland`): its block, its tier and the essence a conversion may pop from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EssenceFarmland {
    /// The farmland block id.
    pub block: &'static str,
    /// Its `CropTier` level.
    pub tier: u8,
    /// Its tier's essence item id (`CropTier.getEssence`).
    pub essence: &'static str,
}

/// Every essence farmland this add-on knows: Mystical Agriculture's five tiers (their ids as its `seam::TIERS`
/// names them) and the insanium farmland.
pub const ESSENCE_FARMLANDS: [EssenceFarmland; 6] = [
    EssenceFarmland {
        block: "mysticalagriculture:inferium_farmland",
        tier: 1,
        essence: seam::ma::INFERIUM_ESSENCE,
    },
    EssenceFarmland {
        block: "mysticalagriculture:prudentium_farmland",
        tier: 2,
        essence: "mysticalagriculture:prudentium_essence",
    },
    EssenceFarmland {
        block: "mysticalagriculture:tertium_farmland",
        tier: 3,
        essence: "mysticalagriculture:tertium_essence",
    },
    EssenceFarmland {
        block: "mysticalagriculture:imperium_farmland",
        tier: 4,
        essence: "mysticalagriculture:imperium_essence",
    },
    EssenceFarmland {
        block: "mysticalagriculture:supremium_farmland",
        tier: 5,
        essence: "mysticalagriculture:supremium_essence",
    },
    EssenceFarmland {
        block: runtime::FARMLAND,
        tier: seam::INSANIUM_TIER,
        essence: INSANIUM_ESSENCE,
    },
];

/// The block an essence is used on, as `FarmlandConverter.convert` tells it apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Soil {
    /// `minecraft:farmland`.
    Farmland,
    /// An essence farmland of some tier.
    Essence(EssenceFarmland),
    /// Anything else.
    Other,
}

impl Soil {
    /// The soil a block id names.
    #[must_use]
    pub fn from_block(id: &str) -> Self {
        if id == VANILLA_FARMLAND {
            return Self::Farmland;
        }
        ESSENCE_FARMLANDS
            .iter()
            .find(|farmland| farmland.block == id)
            .map_or(Self::Other, |farmland| Self::Essence(*farmland))
    }
}

/// What the insanium essence does to the block it is used on: it becomes [`runtime::FARMLAND`], moisture kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conversion {
    /// The essence that pops above the block when [`pops_old_essence`] passes; `None` on vanilla farmland, where
    /// nothing is rolled.
    pub pop_old_essence_roll: Option<&'static str>,
}

/// The chance of the replaced farmland's essence popping out (`FarmlandConverter.convert`'s `Math.random() < 0.25`).
pub const OLD_ESSENCE_CHANCE: f64 = 0.25;

/// `FarmlandConverter.convert` for the insanium essence: vanilla farmland and an essence farmland of another tier
/// convert (one essence spent); the insanium farmland and every other block pass.
#[must_use]
pub fn convert(soil: Soil) -> Option<Conversion> {
    match soil {
        Soil::Farmland => Some(Conversion {
            pop_old_essence_roll: None,
        }),
        Soil::Essence(farmland) if farmland.tier != seam::INSANIUM_TIER => Some(Conversion {
            pop_old_essence_roll: Some(farmland.essence),
        }),
        Soil::Essence(_) | Soil::Other => None,
    }
}

/// Whether a uniform `roll` in [0, 1) pops the old farmland's essence.
#[must_use]
pub fn pops_old_essence(roll: f64) -> bool {
    roll < OLD_ESSENCE_CHANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_scan_covers_9_by_2_by_9_in_upstream_order() {
        let cells: Vec<[i32; 3]> = water_scan([10, 64, -3]).collect();
        assert_eq!(cells.len(), 9 * 2 * 9);
        assert_eq!(cells[0], [6, 64, -7]);
        assert_eq!(cells[1], [7, 64, -7]);
        assert_eq!(cells[9], [6, 65, -7]);
        assert_eq!(cells[18], [6, 64, -6]);
        assert_eq!(cells.last(), Some(&[14, 65, 1]));
        let mut unique = cells.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), cells.len());
    }

    #[test]
    fn a_dry_farmland_loses_one_moisture_and_stops_at_zero() {
        for moisture in 1..=MAX_MOISTURE {
            assert_eq!(farmland_tick(moisture, false, false), Some(moisture - 1));
        }
        assert_eq!(farmland_tick(0, false, false), None);
    }

    #[test]
    fn water_or_rain_sets_moisture_seven() {
        for (near_water, raining) in [(true, false), (false, true), (true, true)] {
            for moisture in 0..MAX_MOISTURE {
                assert_eq!(
                    farmland_tick(moisture, near_water, raining),
                    Some(MAX_MOISTURE)
                );
            }
        }
    }

    #[test]
    fn a_wet_farmland_is_left_alone() {
        for (near_water, raining) in [(true, false), (false, true), (true, true)] {
            assert_eq!(farmland_tick(MAX_MOISTURE, near_water, raining), None);
        }
    }

    #[test]
    fn the_essence_farmlands_are_the_five_parent_tiers_then_insanium() {
        let tiers: Vec<u8> = ESSENCE_FARMLANDS.iter().map(|f| f.tier).collect();
        assert_eq!(tiers, [1, 2, 3, 4, 5, 6]);
        for farmland in &ESSENCE_FARMLANDS[..5] {
            let name = farmland
                .block
                .strip_prefix("mysticalagriculture:")
                .and_then(|path| path.strip_suffix("_farmland"))
                .expect("a parent farmland id");
            assert_eq!(
                farmland.essence,
                format!("mysticalagriculture:{name}_essence")
            );
        }
        assert_eq!(ESSENCE_FARMLANDS[5].block, runtime::FARMLAND);
        assert_eq!(ESSENCE_FARMLANDS[5].essence, INSANIUM_ESSENCE);
        assert!(
            runtime::CROPS
                .iter()
                .all(|crop| crop.essence != INSANIUM_ESSENCE)
        );
    }

    #[test]
    fn soils_are_told_apart_by_block_id() {
        assert_eq!(Soil::from_block(VANILLA_FARMLAND), Soil::Farmland);
        for farmland in ESSENCE_FARMLANDS {
            assert_eq!(Soil::from_block(farmland.block), Soil::Essence(farmland));
        }
        for other in [
            "minecraft:dirt",
            "minecraft:grass_block",
            "mysticalagradditions:nether_star_crop",
            "farmland",
        ] {
            assert_eq!(Soil::from_block(other), Soil::Other);
        }
    }

    #[test]
    fn insanium_essence_converts_vanilla_farmland_without_a_roll() {
        assert_eq!(
            convert(Soil::Farmland),
            Some(Conversion {
                pop_old_essence_roll: None
            })
        );
    }

    #[test]
    fn insanium_essence_converts_every_parent_tier_and_rolls_its_essence() {
        for farmland in &ESSENCE_FARMLANDS[..5] {
            assert_eq!(
                convert(Soil::Essence(*farmland)),
                Some(Conversion {
                    pop_old_essence_roll: Some(farmland.essence)
                })
            );
        }
    }

    #[test]
    fn insanium_essence_passes_on_insanium_farmland_and_other_blocks() {
        assert_eq!(convert(Soil::Essence(ESSENCE_FARMLANDS[5])), None);
        assert_eq!(convert(Soil::from_block(runtime::FARMLAND)), None);
        assert_eq!(convert(Soil::Other), None);
    }

    #[test]
    fn the_old_essence_pops_on_a_quarter_of_rolls() {
        assert!(pops_old_essence(0.0));
        assert!(pops_old_essence(0.249_999));
        assert!(!pops_old_essence(0.25));
        assert!(!pops_old_essence(0.999));
    }
}
