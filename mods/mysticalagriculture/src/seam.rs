//! The ids and tiers add-ons such as Mystical Agradditions name this mod's content by (no Cargo dependency needed).
use crate::runtime;

/// The content namespace and the mod id dependents declare in `[dependencies]`.
pub const NAMESPACE: &str = "mysticalagriculture";

/// The tier-1 essence item.
pub const INFERIUM_ESSENCE: &str = runtime::ESSENCE;
/// The inferium seeds item, which plants [`INFERIUM_CROP`].
pub const INFERIUM_SEEDS: &str = runtime::SEEDS;
/// The inferium crop block (it has no item of its own).
pub const INFERIUM_CROP: &str = runtime::CROP;
/// The creative tab holding this mod's content.
pub const CREATIVE_TAB: &str = "mysticalagriculture:creative_tab";
/// The item tag of both infusion crystals, which an add-on's recipe may name as a remainder source.
pub const INFUSION_CRYSTALS: &str = "mysticalagriculture:infusion_crystals";
/// The recipe group farmland recipes share, an add-on's farmland included.
pub const FARMLAND_RECIPE_GROUP: &str = "mysticalagriculture:farmland";
/// The infusion recipe type and serializer id, which an add-on's seed infusion recipes name.
pub const INFUSION_RECIPE_TYPE: &str = "mysticalagriculture:infusion";
/// The Infusion Altar block.
pub const INFUSION_ALTAR: &str = "mysticalagriculture:infusion_altar";
/// The Infusion Pedestal block.
pub const INFUSION_PEDESTAL: &str = "mysticalagriculture:infusion_pedestal";
/// The Wand item, which activates the altar.
pub const WAND: &str = "mysticalagriculture:wand";
/// The resource seed base, the altar input of every resource seed infusion recipe.
pub const PROSPERITY_SEED_BASE: &str = "mysticalagriculture:prosperity_seed_base";

/// One of the parent mod's crop tiers (`CropTier.ONE` through `CropTier.FIVE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tier {
    /// The tier number, 1 (inferium) through [`MAX_TIER`] (supremium).
    pub level: u8,
    /// The tier's essence name, which prefixes its essence, farmland and ingot ids.
    pub name: &'static str,
    /// The tier's effective essence farmland block.
    pub farmland: &'static str,
    /// The tier's essence item (`CropTier.getEssenceItem`).
    pub essence: &'static str,
    /// `CropTier`'s colour, RGB (farmland block and item tint).
    pub color: u32,
    /// `CropTier`'s text colour, a Minecraft named colour.
    pub text_color: &'static str,
}

/// The highest tier this mod defines; an add-on's tiers start above it.
pub const MAX_TIER: u8 = 5;

/// The five tiers in level order.
pub const TIERS: [Tier; MAX_TIER as usize] = [
    Tier {
        level: 1,
        name: "inferium",
        farmland: "mysticalagriculture:inferium_farmland",
        essence: "mysticalagriculture:inferium_essence",
        color: 0x748E00,
        text_color: "yellow",
    },
    Tier {
        level: 2,
        name: "prudentium",
        farmland: "mysticalagriculture:prudentium_farmland",
        essence: "mysticalagriculture:prudentium_essence",
        color: 0x008C23,
        text_color: "green",
    },
    Tier {
        level: 3,
        name: "tertium",
        farmland: "mysticalagriculture:tertium_farmland",
        essence: "mysticalagriculture:tertium_essence",
        color: 0xB74900,
        text_color: "gold",
    },
    Tier {
        level: 4,
        name: "imperium",
        farmland: "mysticalagriculture:imperium_farmland",
        essence: "mysticalagriculture:imperium_essence",
        color: 0x007FDB,
        text_color: "aqua",
    },
    Tier {
        level: 5,
        name: "supremium",
        farmland: "mysticalagriculture:supremium_farmland",
        essence: "mysticalagriculture:supremium_essence",
        color: 0xC40000,
        text_color: "red",
    },
];

/// The highest tier whose farmland and essence ship; Parts attach to tiers 1..=this only (a Part on an undeclared id refuses the mod).
pub const SHIPPED_MAX_TIER: u8 = 3;

/// The tiers that ship, in level order.
pub fn shipped_tiers() -> impl Iterator<Item = Tier> {
    TIERS.into_iter().take(usize::from(SHIPPED_MAX_TIER))
}

impl Tier {
    /// The tier numbered `level`, or `None` outside 1 through [`MAX_TIER`].
    #[must_use]
    pub fn by_level(level: u8) -> Option<Self> {
        TIERS.iter().copied().find(|tier| tier.level == level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Ground;

    const MANIFEST: &str = include_str!("../sunrise-mod.toml");

    fn manifest_value(key: &str) -> Option<&'static str> {
        MANIFEST
            .lines()
            .take_while(|line| !line.starts_with('['))
            .find_map(|line| {
                let (k, v) = line.split_once('=')?;
                (k.trim() == key).then(|| v.trim().trim_matches('"'))
            })
    }

    fn is_id_part(part: &str, allow_slash: bool) -> bool {
        !part.is_empty()
            && part.chars().all(|c| {
                c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || matches!(c, '_' | '-' | '.')
                    || (allow_slash && c == '/')
            })
    }

    fn assert_own_id(id: &str) {
        let (namespace, path) = id
            .split_once(':')
            .unwrap_or_else(|| panic!("{id} is not namespace:path"));
        assert!(is_id_part(namespace, false), "{id}: bad namespace");
        assert!(is_id_part(path, true), "{id}: bad path");
        assert_eq!(namespace, NAMESPACE, "{id} is outside {NAMESPACE}");
    }

    fn content_file(kind: &str, id: &str) -> std::path::PathBuf {
        let (namespace, path) = id.split_once(':').expect("namespace:path");
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(namespace)
            .join("sunrise")
            .join(kind)
            .join(format!("{path}.json"))
    }

    #[test]
    fn namespace_and_version_match_the_manifest() {
        assert_eq!(manifest_value("id"), Some(NAMESPACE));
        assert_eq!(manifest_value("version"), Some(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn every_id_is_a_well_formed_id_in_this_namespace() {
        let tier_ids = TIERS.iter().flat_map(|tier| [tier.farmland, tier.essence]);
        for id in [
            INFERIUM_ESSENCE,
            INFERIUM_SEEDS,
            INFERIUM_CROP,
            FARMLAND_RECIPE_GROUP,
            CREATIVE_TAB,
            INFUSION_CRYSTALS,
            INFUSION_RECIPE_TYPE,
            INFUSION_ALTAR,
            INFUSION_PEDESTAL,
            WAND,
            PROSPERITY_SEED_BASE,
        ]
        .into_iter()
        .chain(tier_ids)
        {
            assert_own_id(id);
        }
    }

    #[test]
    fn the_ids_have_the_canonical_values() {
        assert_eq!(INFERIUM_ESSENCE, "mysticalagriculture:inferium_essence");
        assert_eq!(INFERIUM_SEEDS, "mysticalagriculture:inferium_seeds");
        assert_eq!(INFERIUM_CROP, "mysticalagriculture:inferium_crop");
        assert_eq!(FARMLAND_RECIPE_GROUP, "mysticalagriculture:farmland");
        assert_eq!(CREATIVE_TAB, "mysticalagriculture:creative_tab");
        assert_eq!(INFUSION_CRYSTALS, "mysticalagriculture:infusion_crystals");
        assert_eq!(INFUSION_RECIPE_TYPE, "mysticalagriculture:infusion");
        assert_eq!(INFUSION_ALTAR, "mysticalagriculture:infusion_altar");
        assert_eq!(INFUSION_PEDESTAL, "mysticalagriculture:infusion_pedestal");
        assert_eq!(WAND, "mysticalagriculture:wand");
        assert_eq!(
            PROSPERITY_SEED_BASE,
            "mysticalagriculture:prosperity_seed_base"
        );
    }

    #[test]
    fn the_items_and_the_crop_ship_as_content() {
        for item in [INFERIUM_ESSENCE, INFERIUM_SEEDS] {
            assert!(
                content_file("item", item).is_file(),
                "no item file for {item}"
            );
        }
        assert!(
            content_file("block", INFERIUM_CROP).is_file(),
            "no block file for {INFERIUM_CROP}"
        );
    }

    #[test]
    fn the_seeds_plant_the_crop() {
        let seeds = std::fs::read_to_string(content_file("item", INFERIUM_SEEDS)).unwrap();
        assert!(
            seeds.contains(&format!("\"block\": \"{INFERIUM_CROP}\"")),
            "{INFERIUM_SEEDS} does not place {INFERIUM_CROP}: {seeds}"
        );
    }

    #[test]
    fn tiers_run_one_through_max_in_order() {
        for (index, tier) in TIERS.iter().enumerate() {
            assert_eq!(usize::from(tier.level), index + 1);
            assert_eq!(tier.farmland, format!("{NAMESPACE}:{}_farmland", tier.name));
        }
        assert_eq!(TIERS.last().map(|tier| tier.level), Some(MAX_TIER));
        assert_eq!(
            INFERIUM_ESSENCE,
            format!("{NAMESPACE}:{}_essence", TIERS[0].name)
        );
    }

    #[test]
    fn tier_lookup_covers_exactly_one_through_max() {
        assert_eq!(Tier::by_level(0), None);
        assert_eq!(Tier::by_level(MAX_TIER + 1), None);
        for level in 1..=MAX_TIER {
            assert_eq!(Tier::by_level(level).map(|tier| tier.level), Some(level));
        }
    }

    #[test]
    fn the_drop_rules_read_each_tier_farmland_as_that_tier() {
        for tier in TIERS {
            assert_eq!(
                Ground::from_block(tier.farmland),
                Ground::Essence { tier: tier.level }
            );
        }
    }

    #[test]
    fn each_tier_essence_is_its_own_well_formed_id() {
        for tier in TIERS {
            assert_eq!(tier.essence, format!("{NAMESPACE}:{}_essence", tier.name));
            assert_own_id(tier.essence);
        }
        assert_eq!(TIERS[0].essence, INFERIUM_ESSENCE);
    }

    #[test]
    fn tier_colors_match_the_crop_tiers_and_have_no_alpha() {
        let colors = TIERS.map(|tier| tier.color);
        assert_eq!(
            colors,
            [0x74_8E00, 0x00_8C23, 0xB7_4900, 0x00_7FDB, 0xC4_0000]
        );
        assert!(colors.iter().all(|color| color >> 24 == 0));
    }

    #[test]
    fn tier_text_colors_are_named_colors() {
        let texts = TIERS.map(|tier| tier.text_color);
        assert_eq!(texts, ["yellow", "green", "gold", "aqua", "red"]);
    }

    #[test]
    fn shipped_tiers_are_one_through_the_shipped_max() {
        let levels: Vec<u8> = shipped_tiers().map(|tier| tier.level).collect();
        assert_eq!(levels, [1, 2, 3]);
        const { assert!(SHIPPED_MAX_TIER <= MAX_TIER) };
    }

    #[test]
    fn every_shipped_tier_ships_its_farmland_and_essence() {
        for tier in TIERS {
            let shipped = tier.level <= SHIPPED_MAX_TIER;
            assert_eq!(
                content_file("block", tier.farmland).is_file(),
                shipped,
                "{}: block file presence must equal shipped ({shipped})",
                tier.farmland
            );
            assert_eq!(
                content_file("item", tier.essence).is_file(),
                shipped,
                "{}: item file presence must equal shipped ({shipped})",
                tier.essence
            );
        }
    }
}
