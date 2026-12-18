//! This add-on's own namespace and the Mystical Agriculture ids it names, mirroring that mod's `seam` (no Cargo dependency).

/// This add-on's own content namespace (D4: every block and item it adds lives here).
pub const NAMESPACE: &str = "mysticalagradditions";
/// The tier the six crops, insanium essence and insanium farmland belong to (`CropTier.SIX`).
pub const INSANIUM_TIER: u8 = ma::MAX_TIER + 1;
/// `CropTier.SIX`'s colour, which tints the insanium farmland block and its item (RGB; the tint adds full alpha).
pub const INSANIUM_TIER_COLOR: u32 = 0x40_00_5E;
/// `essenceAppleDuration`'s default in seconds (`ModConfigs.ESSENCE_APPLE_DURATION`).
pub const APPLE_DEFAULT_SECONDS: i32 = 180;

/// The Mystical Agriculture side: values must equal the same-named constants in its `seam` module.
pub mod ma {
    /// The parent's mod id and namespace, a required entry in `sunrise-mod.toml` `[dependencies]`.
    pub const NAMESPACE: &str = "mysticalagriculture";
    /// The lowest parent version this add-on accepts (`>=` in `sunrise-mod.toml`).
    pub const MIN_VERSION: &str = "0.3.0-alpha.1";
    /// The parent's tier-1 essence item.
    pub const INFERIUM_ESSENCE: &str = "mysticalagriculture:inferium_essence";
    /// The parent's inferium seeds item.
    pub const INFERIUM_SEEDS: &str = "mysticalagriculture:inferium_seeds";
    /// The parent's inferium crop block.
    pub const INFERIUM_CROP: &str = "mysticalagriculture:inferium_crop";
    /// The parent's fertilized essence item, the 10% harvest drop and the first fertilizer.
    pub const FERTILIZED_ESSENCE: &str = "mysticalagriculture:fertilized_essence";
    /// The parent's mystical fertilizer item, the second fertilizer.
    pub const MYSTICAL_FERTILIZER: &str = "mysticalagriculture:mystical_fertilizer";
    /// The parent's creative tab, which this add-on's seeds and essences join.
    pub const CREATIVE_TAB: &str = "mysticalagriculture:creative_tab";
    /// The parent's recipe type that the insanium farmland till recipe uses.
    pub const FARMLAND_TILL: &str = "mysticalagriculture:farmland_till";
    /// The parent's farmland recipe group, which the insanium farmland recipe joins.
    pub const FARMLAND_RECIPE_GROUP: &str = "mysticalagriculture:farmland";
    /// The parent's highest tier (supremium); this add-on's tier sits above it.
    pub const MAX_TIER: u8 = 5;
    /// The parent's prosperity ingot, the base of the insanium ingot recipe.
    pub const PROSPERITY_INGOT: &str = "mysticalagriculture:prosperity_ingot";
    /// The parent's prosperity gemstone, the base of the insanium gemstone recipe.
    pub const PROSPERITY_GEMSTONE: &str = "mysticalagriculture:prosperity_gemstone";
    /// The parent's resource seed base, the altar input of the nether star and dragon egg seed infusions.
    pub const PROSPERITY_SEED_BASE: &str = "mysticalagriculture:prosperity_seed_base";
    /// The parent's master infusion crystal, the catalyst of the insanium block combine recipe.
    pub const MASTER_INFUSION_CRYSTAL: &str = "mysticalagriculture:master_infusion_crystal";
    /// The parent's item tag of both infusion crystals.
    pub const INFUSION_CRYSTALS_TAG: &str = "mysticalagriculture:infusion_crystals";
    /// The parent's infusion recipe type and serializer id, which the seed infusion recipes name.
    pub const INFUSION_RECIPE_TYPE: &str = "mysticalagriculture:infusion";
    /// The parent's tier-5 essence (not shipped yet): the dormant insanium essence recipes need it.
    pub const SUPREMIUM_ESSENCE: &str = "mysticalagriculture:supremium_essence";
    /// The parent's tier-5 storage block (not shipped yet): the dormant insanium block combine recipe needs it.
    pub const SUPREMIUM_BLOCK: &str = "mysticalagriculture:supremium_block";
    /// The parent's blank skull (not shipped yet): the dormant dragon head recipe needs it.
    pub const BLANK_SKULL: &str = "mysticalagriculture:blank_skull";
    /// The parent's tier-2 essence (not shipped yet): the dormant prudentium coal and apple recipes need it.
    pub const PRUDENTIUM_ESSENCE: &str = "mysticalagriculture:prudentium_essence";
    /// The parent's tier-3 essence (not shipped yet): the dormant tertium coal and apple recipes need it.
    pub const TERTIUM_ESSENCE: &str = "mysticalagriculture:tertium_essence";
    /// The parent's tier-4 essence (not shipped yet): the dormant imperium coal and apple recipes need it.
    pub const IMPERIUM_ESSENCE: &str = "mysticalagriculture:imperium_essence";
    /// The parent ids above that its release does not ship yet; gated recipes name them behind `neoforge:registered`.
    pub const MA_PENDING: [&str; 6] = [
        SUPREMIUM_ESSENCE,
        SUPREMIUM_BLOCK,
        BLANK_SKULL,
        PRUDENTIUM_ESSENCE,
        TERTIUM_ESSENCE,
        IMPERIUM_ESSENCE,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime;
    use std::cmp::Ordering;
    use std::path::{Path, PathBuf};

    const MANIFEST: &str = include_str!("../sunrise-mod.toml");
    const INSANIUM_FARMLAND_RECIPE: &str =
        include_str!("../data/mysticalagradditions/recipe/insanium_farmland.json");
    const INSANIUM_FARMLAND_TILL_RECIPE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/mysticalagradditions/recipe/insanium_farmland_till.json"
    );
    const MA_ITEMS: [&str; 4] = [
        ma::INFERIUM_ESSENCE,
        ma::INFERIUM_SEEDS,
        ma::FERTILIZED_ESSENCE,
        ma::MYSTICAL_FERTILIZER,
    ];
    const MA_BLOCKS: [&str; 1] = [ma::INFERIUM_CROP];

    fn section_value(text: &str, section: Option<&str>, key: &str) -> Option<String> {
        let mut current = None;
        text.lines().find_map(|line| {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                current = Some(name.to_owned());
                return None;
            }
            let (k, v) = line.split_once('=')?;
            (current.as_deref() == section && k.trim() == key).then(|| v.trim().to_owned())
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

    fn assert_id_in(id: &str, namespace: &str) {
        let (ns, path) = id
            .split_once(':')
            .unwrap_or_else(|| panic!("{id} is not namespace:path"));
        assert!(is_id_part(ns, false), "{id}: bad namespace");
        assert!(is_id_part(path, true), "{id}: bad path");
        assert_eq!(ns, namespace, "{id} is outside {namespace}");
    }

    const TIERS: [&str; 6] = [
        "inferium",
        "prudentium",
        "tertium",
        "imperium",
        "supremium",
        "insanium",
    ];

    /// The 18 MAA-4 ids: each tier's coal, coal block and apple.
    fn maa4_ids() -> Vec<String> {
        TIERS
            .iter()
            .flat_map(|tier| {
                ["coal", "coal_block", "apple"].map(|kind| format!("{NAMESPACE}:{tier}_{kind}"))
            })
            .collect()
    }

    fn own_ids() -> Vec<String> {
        let crops = runtime::CROPS
            .iter()
            .flat_map(|crop| [crop.block, crop.seeds, crop.essence, crop.crux]);
        let carried = crops
            .chain([
                runtime::FARMLAND,
                "mysticalagradditions:insanium_essence",
                runtime::WITHERING_SOUL,
                runtime::DRAGON_SCALE,
                "mysticalagradditions:insanium_block",
                "mysticalagradditions:insanium_ingot_block",
                "mysticalagradditions:insanium_gemstone_block",
                "mysticalagradditions:insanium_ingot",
                "mysticalagradditions:insanium_nugget",
                "mysticalagradditions:insanium_gemstone",
                "mysticalagradditions:nether_star_shard",
                "mysticalagradditions:dragon_egg_chunk",
            ])
            .map(str::to_owned);
        carried.chain(maa4_ids()).collect()
    }

    fn ma_content_file(root: &Path, kind: &str, id: &str) -> PathBuf {
        let (namespace, path) = id.split_once(':').expect("namespace:path");
        root.join("data")
            .join(namespace)
            .join("sunrise")
            .join(kind)
            .join(format!("{path}.json"))
    }

    fn semver_at_least(version: &str, min: &str) -> bool {
        fn parse(v: &str) -> (Vec<u64>, Option<Vec<&str>>) {
            let (core, pre) = match v.split_once('-') {
                Some((core, pre)) => (core, Some(pre.split('.').collect())),
                None => (v, None),
            };
            let core = core
                .split('.')
                .map(|n| n.parse().expect("numeric core"))
                .collect();
            (core, pre)
        }
        fn pre_cmp(a: &[&str], b: &[&str]) -> Ordering {
            for (x, y) in a.iter().zip(b) {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            a.len().cmp(&b.len())
        }
        let ((core, pre), (min_core, min_pre)) = (parse(version), parse(min));
        let order = core.cmp(&min_core).then_with(|| match (&pre, &min_pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => pre_cmp(a, b),
        });
        order != Ordering::Less
    }

    #[test]
    fn semver_at_least_follows_semver_precedence() {
        assert!(semver_at_least("0.1.0-alpha.1", "0.1.0-alpha.1"));
        assert!(semver_at_least("0.1.0-alpha.2", "0.1.0-alpha.1"));
        assert!(semver_at_least("0.1.0-beta", "0.1.0-alpha.1"));
        assert!(semver_at_least("0.1.0", "0.1.0-alpha.1"));
        assert!(semver_at_least("0.2.0-alpha.1", "0.1.0"));
        assert!(!semver_at_least("0.1.0-alpha", "0.1.0-alpha.1"));
        assert!(!semver_at_least("0.0.9", "0.1.0-alpha.1"));
    }

    #[test]
    fn the_manifest_id_is_this_namespace() {
        assert_eq!(
            section_value(MANIFEST, None, "id").as_deref(),
            Some(format!("\"{NAMESPACE}\"").as_str())
        );
    }

    #[test]
    fn the_parent_is_a_required_dependency_at_the_minimum_version() {
        let declared = section_value(MANIFEST, Some("dependencies"), ma::NAMESPACE);
        assert_eq!(
            declared.as_deref(),
            Some(format!("\">={}\"", ma::MIN_VERSION).as_str()),
            "a plain version string is required; an inline table could make it optional"
        );
    }

    #[test]
    fn every_parent_id_is_a_well_formed_id_in_the_parent_namespace() {
        for id in MA_ITEMS
            .into_iter()
            .chain(MA_BLOCKS)
            .chain([ma::FARMLAND_RECIPE_GROUP])
        {
            assert_id_in(id, ma::NAMESPACE);
        }
    }

    #[test]
    fn the_parent_ids_have_the_canonical_values() {
        assert_eq!(ma::INFERIUM_ESSENCE, "mysticalagriculture:inferium_essence");
        assert_eq!(ma::INFERIUM_SEEDS, "mysticalagriculture:inferium_seeds");
        assert_eq!(ma::INFERIUM_CROP, "mysticalagriculture:inferium_crop");
        assert_eq!(ma::FARMLAND_RECIPE_GROUP, "mysticalagriculture:farmland");
    }

    #[test]
    fn every_own_id_stays_in_this_namespace() {
        assert_ne!(NAMESPACE, ma::NAMESPACE);
        for id in own_ids() {
            assert_id_in(&id, NAMESPACE);
        }
    }

    #[test]
    fn insanium_is_the_tier_above_the_parent_tiers() {
        assert_eq!(ma::MAX_TIER, 5);
        assert_eq!(INSANIUM_TIER, 6);
    }

    #[test]
    fn the_new_parent_ids_are_well_formed_with_the_canonical_values() {
        for id in [
            ma::FERTILIZED_ESSENCE,
            ma::MYSTICAL_FERTILIZER,
            ma::CREATIVE_TAB,
            ma::FARMLAND_TILL,
        ] {
            assert_id_in(id, ma::NAMESPACE);
        }
        assert_eq!(
            ma::FERTILIZED_ESSENCE,
            "mysticalagriculture:fertilized_essence"
        );
        assert_eq!(
            ma::MYSTICAL_FERTILIZER,
            "mysticalagriculture:mystical_fertilizer"
        );
        assert_eq!(ma::CREATIVE_TAB, "mysticalagriculture:creative_tab");
        assert_eq!(ma::FARMLAND_TILL, "mysticalagriculture:farmland_till");
    }

    #[test]
    fn the_new_ma_ids_are_well_formed() {
        let shipped = [
            ma::PROSPERITY_INGOT,
            ma::PROSPERITY_GEMSTONE,
            ma::PROSPERITY_SEED_BASE,
            ma::MASTER_INFUSION_CRYSTAL,
            ma::INFUSION_CRYSTALS_TAG,
            ma::INFUSION_RECIPE_TYPE,
        ];
        for id in shipped.into_iter().chain(ma::MA_PENDING) {
            assert_id_in(id, ma::NAMESPACE);
        }
        assert_eq!(ma::PROSPERITY_INGOT, "mysticalagriculture:prosperity_ingot");
        assert_eq!(
            ma::PROSPERITY_GEMSTONE,
            "mysticalagriculture:prosperity_gemstone"
        );
        assert_eq!(
            ma::PROSPERITY_SEED_BASE,
            "mysticalagriculture:prosperity_seed_base"
        );
        assert_eq!(
            ma::MASTER_INFUSION_CRYSTAL,
            "mysticalagriculture:master_infusion_crystal"
        );
        assert_eq!(
            ma::INFUSION_CRYSTALS_TAG,
            "mysticalagriculture:infusion_crystals"
        );
        assert_eq!(ma::INFUSION_RECIPE_TYPE, "mysticalagriculture:infusion");
        assert_eq!(
            ma::MA_PENDING,
            [
                "mysticalagriculture:supremium_essence",
                "mysticalagriculture:supremium_block",
                "mysticalagriculture:blank_skull",
                "mysticalagriculture:prudentium_essence",
                "mysticalagriculture:tertium_essence",
                "mysticalagriculture:imperium_essence",
            ]
        );
    }

    #[test]
    fn the_ma_pending_ids_are_not_in_the_shipped_list() {
        for id in ma::MA_PENDING {
            assert!(!MA_ITEMS.contains(&id), "{id} is listed as shipped");
            assert!(!MA_BLOCKS.contains(&id), "{id} is listed as shipped");
        }
    }

    #[test]
    fn every_new_own_id_has_a_declaration_file() {
        let sunrise = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join(NAMESPACE)
            .join("sunrise");
        let declaration = |id: &str| {
            let path = id.strip_prefix("mysticalagradditions:").expect("own id");
            ["block", "item"]
                .iter()
                .any(|kind| sunrise.join(kind).join(format!("{path}.json")).is_file())
        };
        // The MAA-4 declarations arrive with `maa-4-content-materials`; once any is carried, all 18 are required.
        let maa4_carried = maa4_ids().iter().any(|id| declaration(id));
        for id in own_ids() {
            assert_id_in(&id, NAMESPACE);
            if !maa4_carried && maa4_ids().contains(&id) {
                continue;
            }
            assert!(
                declaration(&id),
                "{id} has no block or item declaration under {}",
                sunrise.display()
            );
        }
    }

    #[test]
    fn the_apple_duration_default_is_upstreams() {
        assert_eq!(APPLE_DEFAULT_SECONDS, 180);
    }

    #[test]
    fn the_maa4_ids_are_the_eighteen_coals_blocks_and_apples() {
        let ids = maa4_ids();
        assert_eq!(ids.len(), 18);
        assert_eq!(ids[0], "mysticalagradditions:inferium_coal");
        assert_eq!(ids[1], "mysticalagradditions:inferium_coal_block");
        assert_eq!(ids[17], "mysticalagradditions:insanium_apple");
    }

    #[test]
    fn the_insanium_tint_is_the_tier_six_colour() {
        assert_eq!(INSANIUM_TIER_COLOR, 0x40005E);
        assert_eq!(0xFF00_0000 | INSANIUM_TIER_COLOR, 0xFF40_005E);
        assert_eq!((0xFF00_0000 | INSANIUM_TIER_COLOR) as i32, -12_582_818);
    }

    // The recipe file arrives with `maa-2-content`; until it is merged there is nothing to read.
    #[test]
    fn the_till_recipe_uses_the_parent_kind_and_names_only_declared_ids() {
        let Ok(text) = std::fs::read_to_string(INSANIUM_FARMLAND_TILL_RECIPE) else {
            eprintln!("insanium_farmland_till.json is not carried yet; skipped");
            return;
        };
        assert!(
            text.contains(&format!("\"type\": \"{}\"", ma::FARMLAND_TILL)),
            "{text}"
        );
        let own = own_ids();
        for id in quoted_ids(&text) {
            if id == ma::FARMLAND_TILL {
                continue;
            }
            assert!(
                own.contains(&id) || id.starts_with("minecraft:") || id.starts_with('#'),
                "{id} is not declared by this package or Minecraft"
            );
        }
    }

    fn quoted_ids(text: &str) -> Vec<String> {
        text.split('"')
            .skip(1)
            .step_by(2)
            .filter(|part| part.contains(':') && !part.contains(' '))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn the_insanium_farmland_recipe_joins_the_parent_farmland_group() {
        assert!(
            INSANIUM_FARMLAND_RECIPE
                .contains(&format!("\"group\": \"{}\"", ma::FARMLAND_RECIPE_GROUP)),
            "{INSANIUM_FARMLAND_RECIPE}"
        );
        assert!(INSANIUM_FARMLAND_RECIPE.contains(&format!("\"id\": \"{}\"", runtime::FARMLAND)));
    }

    #[test]
    #[ignore = "needs a Mystical Agriculture checkout: MA_WITH=<path> cargo test -- --ignored"]
    fn the_parent_checkout_ships_every_id_this_add_on_names() {
        let root = PathBuf::from(std::env::var("MA_WITH").expect("MA_WITH is not set"));
        let manifest = std::fs::read_to_string(root.join("sunrise-mod.toml"))
            .unwrap_or_else(|e| panic!("{}: {e}", root.display()));
        assert_eq!(
            section_value(&manifest, None, "id").as_deref(),
            Some(format!("\"{}\"", ma::NAMESPACE).as_str())
        );
        let version = section_value(&manifest, None, "version").expect("parent version");
        let version = version.trim_matches('"');
        assert!(
            semver_at_least(version, ma::MIN_VERSION),
            "parent {version} is below >={}",
            ma::MIN_VERSION
        );
        for item in MA_ITEMS {
            assert!(
                ma_content_file(&root, "item", item).is_file(),
                "parent has no item {item}"
            );
        }
        for block in MA_BLOCKS {
            assert!(
                ma_content_file(&root, "block", block).is_file(),
                "parent has no block {block}"
            );
        }
        let seam = std::fs::read_to_string(root.join("src/seam.rs")).expect("parent src/seam.rs");
        assert!(seam.contains(&format!("pub const MAX_TIER: u8 = {};", ma::MAX_TIER)));
        assert!(seam.contains(&format!(
            "pub const FARMLAND_RECIPE_GROUP: &str = \"{}\";",
            ma::FARMLAND_RECIPE_GROUP
        )));
    }
}
