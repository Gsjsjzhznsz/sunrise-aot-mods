//! The pure farmland, conversion and till rules (MA-2 `ma-2-rust-farm`), read from Mystical Agriculture 9.0.12
//! (`InfusedFarmlandBlock`, `FarmlandConverter`, `FarmlandTillRecipe`). Nothing here names a `mod_api` type, so
//! `cargo test` runs the rules without the game; [`farmland`](crate::farmland) is their glue.

use crate::seam;
use mod_api::Registrar;

/// The rules attach nothing themselves: [`farmland`](crate::farmland) registers the Parts and the recipe kind.
pub(crate) fn register(_: &mut dyn Registrar) {}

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

/// The block an essence is used on, as `FarmlandConverter.convert` tells it apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Soil {
    /// `minecraft:farmland`.
    Farmland,
    /// An essence farmland (`IEssenceFarmland`) of the given tier.
    Essence { tier: u8 },
    /// Anything else.
    Other,
}

impl Soil {
    /// The soil a block id names.
    #[must_use]
    pub fn from_block(id: &str) -> Self {
        if id == "minecraft:farmland" {
            return Self::Farmland;
        }
        seam::TIERS
            .iter()
            .find(|tier| tier.farmland == id)
            .map_or(Self::Other, |tier| Self::Essence { tier: tier.level })
    }
}

/// What an essence does to the block it is used on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conversion {
    /// The tier whose farmland replaces the block, moisture kept.
    pub to_tier: u8,
    /// The tier whose essence pops above the block when [`pops_old_essence`] passes; `None` on vanilla farmland,
    /// where nothing is rolled.
    pub pop_old_essence_roll: Option<u8>,
}

/// The chance of the replaced farmland's essence popping out (`FarmlandConverter.convert`'s `Math.random() < 0.25`).
pub const OLD_ESSENCE_CHANCE: f64 = 0.25;

/// `FarmlandConverter.convert` for an essence of `essence_tier`: vanilla farmland and an essence farmland of another
/// tier convert (one essence spent); the same tier and every other block pass.
#[must_use]
pub fn convert(essence_tier: u8, soil: Soil) -> Option<Conversion> {
    match soil {
        Soil::Farmland => Some(Conversion {
            to_tier: essence_tier,
            pop_old_essence_roll: None,
        }),
        Soil::Essence { tier } if tier != essence_tier => Some(Conversion {
            to_tier: essence_tier,
            pop_old_essence_roll: Some(tier),
        }),
        Soil::Essence { .. } | Soil::Other => None,
    }
}

/// Whether a uniform `roll` in [0, 1) pops the old farmland's essence.
#[must_use]
pub fn pops_old_essence(roll: f64) -> bool {
    roll < OLD_ESSENCE_CHANCE
}

/// `FarmlandTillRecipe.getRemainingItems` for a damageable hoe at `damage` out of `max`: the damage it comes back with,
/// or `None` when the new damage reaches `max` and the hoe is used up.
#[must_use]
pub fn till_remainder(damage: u32, max: u32) -> Option<u32> {
    let damage = damage.saturating_add(1);
    (damage < max).then_some(damage)
}

/// `ItemStack.isDamageableItem` and `getMaxDamage` for a hoe: `None` when its own components make it unbreakable;
/// else its own positive `max_damage`; else its item's default (`None` for an item that is not damageable).
#[must_use]
pub fn hoe_max_damage(
    own_unbreakable: bool,
    own_max: Option<i64>,
    default_max: Option<u32>,
) -> Option<u32> {
    if own_unbreakable {
        return None;
    }
    match own_max {
        Some(max) => u32::try_from(max).ok().filter(|&max| max > 0),
        None => default_max,
    }
}

/// `ShapedRecipePattern.getMaxWidth() * getMaxHeight()`: the most ingredients a shapeless recipe takes.
pub const MAX_INGREDIENTS: usize = 9;

/// One accepted entry of an ingredient (`Ingredient.CODEC`'s holder set entries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// An item id.
    Item(String),
    /// An item tag id, written `#namespace:path`.
    Tag(String),
}

impl Choice {
    /// Read `#tag` or an item id. A bare path takes `minecraft:` (`Identifier.parse`); a malformed id is refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        match text.strip_prefix('#') {
            Some(tag) => Ok(Self::Tag(identifier(tag)?)),
            None => Ok(Self::Item(identifier(text)?)),
        }
    }

    /// The text [`parse`](Self::parse) reads back.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Item(id) => id.clone(),
            Self::Tag(id) => format!("#{id}"),
        }
    }
}

/// `text` as a full `namespace:path` id, as `Identifier.parse` reads it.
fn identifier(text: &str) -> Result<String, String> {
    let (namespace, path) = text.split_once(':').unwrap_or(("minecraft", text));
    let valid = |part: &str, slash: bool| {
        !part.is_empty()
            && part.chars().all(|c| {
                c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || matches!(c, '_' | '-' | '.')
                    || (slash && c == '/')
            })
    };
    if valid(namespace, false) && valid(path, true) {
        Ok(format!("{namespace}:{path}"))
    } else {
        Err(format!("{text:?} is not a valid id"))
    }
}

/// `CraftingInput.ingredientCount() == inputs.size()` and NeoForge's `RecipeMatcher.findMatches`: whether the
/// `inputs` filled cells and the `ingredients` pair up one to one, `fits(input, ingredient)` saying which pairs may.
pub fn shapeless_match(
    inputs: usize,
    ingredients: usize,
    fits: impl Fn(usize, usize) -> bool,
) -> bool {
    if inputs != ingredients {
        return false;
    }
    let mut owner: Vec<Option<usize>> = vec![None; ingredients];
    (0..inputs).all(|input| {
        let mut seen = vec![false; ingredients];
        augment(input, &fits, &mut owner, &mut seen)
    })
}

/// Kuhn's augmenting path: seat `input` on a free ingredient, moving earlier inputs along where they have room.
fn augment(
    input: usize,
    fits: &impl Fn(usize, usize) -> bool,
    owner: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for ingredient in 0..owner.len() {
        if seen[ingredient] || !fits(input, ingredient) {
            continue;
        }
        seen[ingredient] = true;
        let free = match owner[ingredient] {
            None => true,
            Some(other) => augment(other, fits, owner, seen),
        };
        if free {
            owner[ingredient] = Some(input);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_scan_is_nine_by_two_by_nine_with_x_fastest() {
        let cells: Vec<[i32; 3]> = water_scan([10, 64, -3]).collect();
        assert_eq!(cells.len(), 9 * 2 * 9);
        assert_eq!(cells[0], [6, 64, -7]);
        assert_eq!(cells[1], [7, 64, -7]);
        assert_eq!(cells[9], [6, 65, -7]);
        assert_eq!(cells[18], [6, 64, -6]);
        assert_eq!(cells.last(), Some(&[14, 65, 1]));
        assert!(cells.iter().all(|&[x, y, z]| (6..=14).contains(&x)
            && (64..=65).contains(&y)
            && (-7..=1).contains(&z)));
        let mut unique = cells.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), cells.len());
    }

    #[test]
    fn dry_farmland_loses_one_moisture_a_tick_and_never_goes_below_zero() {
        for moisture in 1..=MAX_MOISTURE {
            assert_eq!(farmland_tick(moisture, false, false), Some(moisture - 1));
        }
        assert_eq!(farmland_tick(0, false, false), None);
    }

    #[test]
    fn water_or_rain_moistens_to_the_top_at_once() {
        for (near_water, raining) in [(true, false), (false, true), (true, true)] {
            for moisture in 0..MAX_MOISTURE {
                assert_eq!(
                    farmland_tick(moisture, near_water, raining),
                    Some(MAX_MOISTURE)
                );
            }
            assert_eq!(farmland_tick(MAX_MOISTURE, near_water, raining), None);
        }
    }

    #[test]
    fn soils_are_told_apart_by_block_id() {
        assert_eq!(Soil::from_block("minecraft:farmland"), Soil::Farmland);
        for tier in seam::TIERS {
            assert_eq!(
                Soil::from_block(tier.farmland),
                Soil::Essence { tier: tier.level }
            );
        }
        for other in [
            "minecraft:dirt",
            "minecraft:grass_block",
            "mysticalagriculture:inferium_crop",
            "farmland",
        ] {
            assert_eq!(Soil::from_block(other), Soil::Other);
        }
    }

    #[test]
    fn essence_converts_vanilla_farmland_without_a_roll() {
        assert_eq!(
            convert(1, Soil::Farmland),
            Some(Conversion {
                to_tier: 1,
                pop_old_essence_roll: None
            })
        );
    }

    #[test]
    fn essence_converts_another_tier_and_rolls_that_tier_essence() {
        assert_eq!(
            convert(1, Soil::Essence { tier: 3 }),
            Some(Conversion {
                to_tier: 1,
                pop_old_essence_roll: Some(3)
            })
        );
        assert_eq!(
            convert(5, Soil::Essence { tier: 1 }),
            Some(Conversion {
                to_tier: 5,
                pop_old_essence_roll: Some(1)
            })
        );
    }

    #[test]
    fn essence_passes_on_its_own_tier_and_on_other_blocks() {
        for tier in 1..=seam::MAX_TIER {
            assert_eq!(convert(tier, Soil::Essence { tier }), None);
            assert_eq!(convert(tier, Soil::Other), None);
        }
    }

    #[test]
    fn the_new_tiers_convert_across_tiers_both_ways() {
        let conversion = |to_tier, pop_old_essence_roll| {
            Some(Conversion {
                to_tier,
                pop_old_essence_roll,
            })
        };
        assert_eq!(convert(2, Soil::Farmland), conversion(2, None));
        assert_eq!(
            convert(2, Soil::Essence { tier: 1 }),
            conversion(2, Some(1))
        );
        assert_eq!(
            convert(1, Soil::Essence { tier: 3 }),
            conversion(1, Some(3))
        );
        assert_eq!(
            convert(3, Soil::Essence { tier: 2 }),
            conversion(3, Some(2))
        );
        assert_eq!(convert(3, Soil::Essence { tier: 3 }), None);
    }

    #[test]
    fn the_shipped_farmlands_name_their_tiers() {
        let tiers: Vec<Soil> = [
            "mysticalagriculture:inferium_farmland",
            "mysticalagriculture:prudentium_farmland",
            "mysticalagriculture:tertium_farmland",
        ]
        .map(Soil::from_block)
        .into();
        let expected: Vec<Soil> = seam::shipped_tiers()
            .map(|tier| Soil::Essence { tier: tier.level })
            .collect();
        assert_eq!(tiers, expected);
        assert_eq!(expected.len(), 3);
    }

    #[test]
    fn the_old_essence_pops_on_a_quarter_of_rolls() {
        assert!(pops_old_essence(0.0));
        assert!(pops_old_essence(0.249_999));
        assert!(!pops_old_essence(0.25));
        assert!(!pops_old_essence(0.999));
    }

    #[test]
    fn a_hoe_takes_one_damage_and_breaks_when_it_reaches_max() {
        assert_eq!(till_remainder(0, 59), Some(1));
        assert_eq!(till_remainder(57, 59), Some(58));
        assert_eq!(till_remainder(58, 59), None);
        assert_eq!(till_remainder(59, 59), None);
        assert_eq!(till_remainder(0, 1), None);
        assert_eq!(till_remainder(u32::MAX, u32::MAX), None);
    }

    #[test]
    fn a_hoe_own_components_decide_its_durability_before_its_item() {
        assert_eq!(hoe_max_damage(false, None, Some(59)), Some(59));
        assert_eq!(hoe_max_damage(false, Some(5), Some(59)), Some(5));
        assert_eq!(hoe_max_damage(false, Some(5), None), Some(5));
        assert_eq!(hoe_max_damage(true, None, Some(59)), None);
        assert_eq!(hoe_max_damage(true, Some(5), Some(59)), None);
        assert_eq!(hoe_max_damage(false, None, None), None);
        assert_eq!(hoe_max_damage(false, Some(0), Some(59)), None);
        assert_eq!(hoe_max_damage(false, Some(-1), Some(59)), None);
    }

    #[test]
    fn choices_read_ids_and_tags_as_identifier_parse_does() {
        assert_eq!(
            Choice::parse("#minecraft:hoes"),
            Ok(Choice::Tag("minecraft:hoes".into()))
        );
        assert_eq!(
            Choice::parse("minecraft:dirt"),
            Ok(Choice::Item("minecraft:dirt".into()))
        );
        assert_eq!(
            Choice::parse("dirt"),
            Ok(Choice::Item("minecraft:dirt".into()))
        );
        assert_eq!(
            Choice::parse("#c:tools/hoe"),
            Ok(Choice::Tag("c:tools/hoe".into()))
        );
        for bad in [
            "",
            "#",
            "Minecraft:dirt",
            "minecraft:",
            ":dirt",
            "a b:c",
            "ns/x:y",
        ] {
            assert!(Choice::parse(bad).is_err(), "{bad:?} parsed");
        }
    }

    #[test]
    fn choices_write_back_what_they_read() {
        for text in [
            "#minecraft:hoes",
            "minecraft:dirt",
            "mysticalagriculture:inferium_essence",
        ] {
            assert_eq!(Choice::parse(text).map(|c| c.text()), Ok(text.to_owned()));
        }
    }

    /// `fits` over a table: `table[input]` lists the ingredients that input may fill.
    fn by_table(table: &[&[usize]]) -> impl Fn(usize, usize) -> bool {
        let table: Vec<Vec<usize>> = table.iter().map(|row| row.to_vec()).collect();
        move |input, ingredient| table[input].contains(&ingredient)
    }

    #[test]
    fn a_shapeless_match_needs_the_same_count() {
        assert!(shapeless_match(2, 2, |_, _| true));
        assert!(!shapeless_match(1, 2, |_, _| true));
        assert!(!shapeless_match(3, 2, |_, _| true));
        assert!(shapeless_match(0, 0, |_, _| true));
    }

    #[test]
    fn a_shapeless_match_pairs_every_input_with_its_own_ingredient() {
        assert!(shapeless_match(2, 2, by_table(&[&[0], &[1]])));
        assert!(shapeless_match(2, 2, by_table(&[&[1], &[0]])));
        assert!(!shapeless_match(2, 2, by_table(&[&[0], &[0]])));
        assert!(!shapeless_match(2, 2, by_table(&[&[0, 1], &[]])));
    }

    #[test]
    fn a_greedy_first_pick_is_moved_to_make_room() {
        assert!(shapeless_match(2, 2, by_table(&[&[0, 1], &[0]])));
        assert!(shapeless_match(
            3,
            3,
            by_table(&[&[0, 1, 2], &[0, 1], &[0]])
        ));
        assert!(!shapeless_match(
            3,
            3,
            by_table(&[&[0, 1], &[0, 1], &[0, 1]])
        ));
    }

    #[test]
    fn the_till_recipes_match_in_any_order() {
        let hoe = Choice::Tag("minecraft:hoes".into());
        let essence = Choice::Item("mysticalagriculture:inferium_essence".into());
        let dirt = Choice::Item("minecraft:dirt".into());
        let recipe = [hoe.clone(), essence.clone(), dirt.clone()];
        let fits_in = |grid: &[Choice]| {
            let grid = grid.to_vec();
            let recipe = recipe.clone();
            shapeless_match(grid.len(), recipe.len(), move |i, j| grid[i] == recipe[j])
        };
        assert!(fits_in(&[dirt.clone(), hoe.clone(), essence.clone()]));
        assert!(fits_in(&[essence.clone(), dirt.clone(), hoe.clone()]));
        assert!(!fits_in(&[dirt.clone(), dirt.clone(), hoe.clone()]));
        assert!(!fits_in(&[essence, dirt]));
    }
}
