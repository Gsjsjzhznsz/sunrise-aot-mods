//! Data-shape tests for the MAA-3 content: the files this package carries, read at test time and held to the 9.0.5 shape.

#[cfg(test)]
mod tests {
    use crate::seam::{NAMESPACE, ma};
    use mod_api::serde_json::{self, Value};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};

    const RECIPE_TYPES: [&str; 4] = [
        "minecraft:crafting_shaped",
        "minecraft:crafting_shapeless",
        ma::INFUSION_RECIPE_TYPE,
        ma::FARMLAND_TILL,
    ];
    const DORMANT: [&str; 12] = [
        "insanium_essence",
        "insanium_essence_uncraft",
        "insanium_block_combine",
        "dragon_head",
        "prudentium_coal",
        "prudentium_apple",
        "tertium_coal",
        "tertium_apple",
        "imperium_coal",
        "imperium_apple",
        "supremium_coal",
        "supremium_apple",
    ];
    const UNCRAFT: [&str; 5] = [
        "insanium_block_uncraft",
        "insanium_ingot_block_uncraft",
        "insanium_gemstone_block_uncraft",
        "insanium_ingot_uncraft",
        "insanium_essence_uncraft",
    ];
    const SEED_INFUSIONS: [(&str, &str, &str); 2] = [
        (
            "nether_star_seeds_infusion",
            "minecraft:nether_star",
            "mysticalagradditions:nether_star_essence",
        ),
        (
            "dragon_egg_seeds_infusion",
            "mysticalagradditions:dragon_scale",
            "mysticalagradditions:dragon_egg_essence",
        ),
    ];
    const STORAGE_BLOCKS: [(&str, &str); 9] = [
        ("insanium_essence", "insanium_block"),
        ("insanium_ingot", "insanium_ingot_block"),
        ("insanium_gemstone", "insanium_gemstone_block"),
        ("inferium_coal", "inferium_coal_block"),
        ("prudentium_coal", "prudentium_coal_block"),
        ("tertium_coal", "tertium_coal_block"),
        ("imperium_coal", "imperium_coal_block"),
        ("supremium_coal", "supremium_coal_block"),
        ("insanium_coal", "insanium_coal_block"),
    ];
    const NEW_BLOCKS: [&str; 3] = [
        "insanium_block",
        "insanium_ingot_block",
        "insanium_gemstone_block",
    ];
    const NEW_ITEMS: [&str; 5] = [
        "insanium_ingot",
        "insanium_nugget",
        "insanium_gemstone",
        "nether_star_shard",
        "dragon_egg_chunk",
    ];
    const CREATIVE_TAB: [&str; 36] = [
        "insanium_block",
        "insanium_ingot_block",
        "insanium_gemstone_block",
        "insanium_farmland",
        "inferium_coal_block",
        "prudentium_coal_block",
        "tertium_coal_block",
        "imperium_coal_block",
        "supremium_coal_block",
        "insanium_coal_block",
        "nether_star_crux",
        "dragon_egg_crux",
        "gaia_spirit_crux",
        "awakened_draconium_crux",
        "neutronium_crux",
        "nitro_crystal_crux",
        "insanium_essence",
        "insanium_ingot",
        "insanium_nugget",
        "insanium_gemstone",
        "nether_star_shard",
        "withering_soul",
        "dragon_egg_chunk",
        "dragon_scale",
        "inferium_coal",
        "prudentium_coal",
        "tertium_coal",
        "imperium_coal",
        "supremium_coal",
        "insanium_coal",
        "inferium_apple",
        "prudentium_apple",
        "tertium_apple",
        "imperium_apple",
        "supremium_apple",
        "insanium_apple",
    ];

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn own(path: &str) -> String {
        format!("{NAMESPACE}:{path}")
    }

    fn read_json(path: &Path) -> Value {
        let text =
            std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn json_files(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(current) = pending.pop() {
            let entries = std::fs::read_dir(&current)
                .unwrap_or_else(|e| panic!("{}: {e}", current.display()));
            for entry in entries {
                let path = entry.expect("directory entry").path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|ext| ext == "json") {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    fn relative_id(base: &Path, path: &Path) -> String {
        path.strip_prefix(base)
            .expect("under base")
            .with_extension("")
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn stem(id: &str) -> &str {
        id.rsplit('/').next().expect("non-empty id")
    }

    fn strings<'a>(value: &'a Value, what: &str) -> Vec<&'a str> {
        value
            .as_array()
            .unwrap_or_else(|| panic!("{what} is not an array"))
            .iter()
            .map(|v| {
                v.as_str()
                    .unwrap_or_else(|| panic!("{what}: {v} is not a string"))
            })
            .collect()
    }

    fn recipe_dir() -> PathBuf {
        root().join("data").join(NAMESPACE).join("recipe")
    }

    fn recipes() -> BTreeMap<String, Value> {
        let dir = recipe_dir();
        json_files(&dir)
            .into_iter()
            .map(|path| (relative_id(&dir, &path), read_json(&path)))
            .collect()
    }

    fn recipe<'a>(all: &'a BTreeMap<String, Value>, name: &str) -> &'a Value {
        all.iter()
            .find_map(|(id, value)| (stem(id) == name).then_some(value))
            .unwrap_or_else(|| panic!("no recipe file named {name}"))
    }

    fn sunrise_declarations(kind: &str) -> BTreeMap<String, Value> {
        let dir = root()
            .join("data")
            .join(NAMESPACE)
            .join("sunrise")
            .join(kind);
        json_files(&dir)
            .into_iter()
            .map(|path| (own(&relative_id(&dir, &path)), read_json(&path)))
            .collect()
    }

    fn declared_blocks_with_items() -> BTreeSet<String> {
        sunrise_declarations("block")
            .into_iter()
            .filter(|(_, block)| block["item"] == Value::Bool(true))
            .map(|(id, _)| id)
            .collect()
    }

    fn declared_ids() -> BTreeSet<String> {
        let mut ids: BTreeSet<String> = sunrise_declarations("item").into_keys().collect();
        ids.extend(sunrise_declarations("block").into_keys());
        ids
    }

    fn ma_shipped() -> Vec<&'static str> {
        vec![
            ma::INFERIUM_ESSENCE,
            ma::INFERIUM_SEEDS,
            ma::INFERIUM_CROP,
            ma::FERTILIZED_ESSENCE,
            ma::MYSTICAL_FERTILIZER,
            ma::PROSPERITY_INGOT,
            ma::PROSPERITY_GEMSTONE,
            ma::PROSPERITY_SEED_BASE,
            ma::MASTER_INFUSION_CRYSTAL,
        ]
    }

    fn is_known_tag(reference: &str) -> bool {
        reference.starts_with("#minecraft:")
            || reference.starts_with("#c:")
            || reference.strip_prefix('#') == Some(ma::INFUSION_CRYSTALS_TAG)
    }

    fn recipe_refs(recipe: &Value) -> Vec<&str> {
        let mut refs = Vec::new();
        if let Some(input) = recipe.get("input") {
            refs.push(input.as_str().expect("input is a string"));
        }
        if let Some(ingredients) = recipe.get("ingredients") {
            refs.extend(strings(ingredients, "ingredients"));
        }
        if let Some(key) = recipe.get("key") {
            let key = key.as_object().expect("key is an object");
            for (symbol, value) in key {
                refs.push(
                    value
                        .as_str()
                        .unwrap_or_else(|| panic!("key {symbol}: {value} is not a bare id")),
                );
            }
        }
        refs.push(recipe["result"]["id"].as_str().expect("result.id"));
        refs
    }

    fn conditions(recipe: &Value) -> Vec<(&str, &str, &str)> {
        let Some(list) = recipe.get("neoforge:conditions") else {
            return Vec::new();
        };
        list.as_array()
            .expect("neoforge:conditions is an array")
            .iter()
            .map(|c| {
                (
                    c["type"].as_str().expect("condition type"),
                    c["registry"].as_str().expect("condition registry"),
                    c["value"].as_str().expect("condition value"),
                )
            })
            .collect()
    }

    #[test]
    fn every_recipe_file_is_valid_json_with_a_known_type() {
        let all = recipes();
        assert!(!all.is_empty(), "no recipe files");
        let mut stems = BTreeSet::new();
        for (id, recipe) in &all {
            let kind = recipe["type"]
                .as_str()
                .unwrap_or_else(|| panic!("{id}: no type"));
            assert!(RECIPE_TYPES.contains(&kind), "{id}: unknown type {kind}");
            assert!(
                stems.insert(stem(id)),
                "{id}: file name {} is used twice",
                stem(id)
            );
            assert!(recipe["result"]["id"].is_string(), "{id}: no result.id");
            if kind == "minecraft:crafting_shaped" {
                let key = recipe["key"].as_object().expect("shaped key");
                let rows = strings(&recipe["pattern"], "pattern");
                for symbol in rows
                    .iter()
                    .flat_map(|row| row.chars())
                    .filter(|c| *c != ' ')
                {
                    assert!(
                        key.contains_key(&symbol.to_string()),
                        "{id}: pattern uses unkeyed {symbol}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_unconditioned_recipe_names_only_ids_that_exist() {
        let declared = declared_ids();
        let shipped = ma_shipped();
        for (id, recipe) in recipes() {
            if recipe.get("neoforge:conditions").is_some() {
                continue;
            }
            for reference in recipe_refs(&recipe) {
                let exists = declared.contains(reference)
                    || reference.starts_with("minecraft:")
                    || shipped.contains(&reference)
                    || is_known_tag(reference);
                assert!(
                    exists,
                    "{id}: {reference} is not own, minecraft: or shipped by the parent"
                );
            }
        }
    }

    #[test]
    fn a_recipe_naming_an_unshipped_ma_id_carries_a_registered_condition_for_it() {
        for (id, recipe) in recipes() {
            let named = conditions(&recipe);
            for reference in recipe_refs(&recipe) {
                if ma::MA_PENDING.contains(&reference) {
                    assert!(
                        named.contains(&("neoforge:registered", "minecraft:item", reference)),
                        "{id}: names unshipped {reference} without a registered condition for it"
                    );
                }
            }
            for (kind, registry, value) in named {
                assert_eq!(kind, "neoforge:registered", "{id}");
                assert_eq!(registry, "minecraft:item", "{id}");
                assert!(
                    ma::MA_PENDING.contains(&value),
                    "{id}: gates on {value}, which the parent ships"
                );
            }
        }
    }

    #[test]
    fn the_dormant_files_are_exactly_the_expected_set() {
        let gated: Vec<String> = recipes()
            .into_iter()
            .filter(|(_, recipe)| recipe.get("neoforge:conditions").is_some())
            .map(|(id, _)| stem(&id).to_owned())
            .collect();
        let mut gated = gated;
        gated.sort();
        let mut expected: Vec<String> = DORMANT.iter().map(|s| (*s).to_owned()).collect();
        expected.sort();
        assert_eq!(gated, expected);
    }

    #[test]
    fn seed_infusion_files_have_the_seed_base_and_eight_alternating_ingredients() {
        let all = recipes();
        let found: BTreeSet<&str> = all
            .keys()
            .map(|id| stem(id))
            .filter(|name| name.ends_with("_seeds_infusion"))
            .collect();
        assert_eq!(
            found,
            SEED_INFUSIONS.iter().map(|(name, ..)| *name).collect()
        );
        for (name, material, essence) in SEED_INFUSIONS {
            let recipe = recipe(&all, name);
            assert_eq!(recipe["type"], ma::INFUSION_RECIPE_TYPE, "{name}");
            assert_eq!(recipe["input"], ma::PROSPERITY_SEED_BASE, "{name}");
            let ingredients = strings(&recipe["ingredients"], "ingredients");
            assert_eq!(ingredients.len(), 8, "{name}");
            for (index, ingredient) in ingredients.iter().enumerate() {
                let want = if index % 2 == 0 { material } else { essence };
                assert_eq!(*ingredient, want, "{name}: ingredient {index}");
            }
            let seeds = name.trim_end_matches("_infusion");
            assert_eq!(recipe["result"]["id"], own(seeds), "{name}");
        }
    }

    #[test]
    fn the_horizon_grid_seed_recipes_are_gone() {
        let all = recipes();
        for gone in ["nether_star_seeds", "dragon_egg_seeds"] {
            assert!(
                !all.keys().any(|id| stem(id) == gone),
                "{gone}.json is still a recipe file"
            );
        }
        for (id, recipe) in &all {
            let kind = recipe["type"].as_str().expect("type");
            let result = recipe["result"]["id"].as_str().expect("result.id");
            assert!(
                kind == ma::INFUSION_RECIPE_TYPE || !result.ends_with("_seeds"),
                "{id}: a {kind} recipe still makes {result}"
            );
        }
    }

    #[test]
    fn uncraft_counts_are_nine_except_the_essence_uncraft_of_four() {
        let all = recipes();
        let found: BTreeSet<&str> = all
            .keys()
            .map(|id| stem(id))
            .filter(|name| name.ends_with("_uncraft") && !name.ends_with("_coal_block_uncraft"))
            .collect();
        assert_eq!(found, UNCRAFT.iter().copied().collect());
        for name in UNCRAFT {
            let want = if name == "insanium_essence_uncraft" {
                4
            } else {
                9
            };
            assert_eq!(recipe(&all, name)["result"]["count"], want, "{name}");
        }
    }

    #[test]
    fn block_declarations_match_9_0_5() {
        let blocks = sunrise_declarations("block");
        let block = &blocks[&own("insanium_block")];
        assert_eq!(block["template"], "minecraft:stone");
        assert_eq!(block["properties"]["hardness"].as_f64(), Some(4.0));
        assert_eq!(
            block["properties"]["explosion_resistance"].as_f64(),
            Some(6.0)
        );
        for name in ["insanium_ingot_block", "insanium_gemstone_block"] {
            let block = &blocks[&own(name)];
            assert_eq!(block["template"], "minecraft:iron_block", "{name}");
            for (key, upstream) in [("hardness", 5.0), ("explosion_resistance", 6.0)] {
                let set = block["properties"].get(key);
                assert!(
                    set.is_none_or(|v| v.as_f64() == Some(upstream)),
                    "{name}: {key} is not {upstream}"
                );
            }
        }
        for name in NEW_BLOCKS {
            let block = &blocks[&own(name)];
            assert_eq!(
                block["properties"]["requires_tool"],
                Value::Bool(false),
                "{name}"
            );
            assert_eq!(block["item"], Value::Bool(true), "{name}");
        }
        let items = sunrise_declarations("item");
        for (name, template) in [
            ("insanium_ingot", "minecraft:iron_ingot"),
            ("insanium_nugget", "minecraft:iron_nugget"),
            ("insanium_gemstone", "minecraft:iron_nugget"),
            ("nether_star_shard", "minecraft:iron_nugget"),
            ("dragon_egg_chunk", "minecraft:iron_nugget"),
        ] {
            assert_eq!(items[&own(name)]["template"], template, "{name}");
        }
    }

    #[test]
    fn loot_tables_drop_the_block_itself_in_the_26_3_shape() {
        for name in NEW_BLOCKS {
            let path = root()
                .join("data")
                .join(NAMESPACE)
                .join("loot_table/blocks")
                .join(format!("{name}.json"));
            let table = read_json(&path);
            assert_eq!(table["type"], "minecraft:block", "{name}");
            let pools = table["pools"].as_array().expect("pools");
            assert_eq!(pools.len(), 1, "{name}");
            let pool = &pools[0];
            assert_eq!(pool["rolls"].as_i64(), Some(1), "{name}: rolls");
            assert_eq!(
                pool["condition"]["type"], "minecraft:survives_explosion",
                "{name}"
            );
            let entries = pool["entries"].as_array().expect("entries");
            assert_eq!(entries.len(), 1, "{name}");
            assert_eq!(entries[0]["type"], "minecraft:item", "{name}");
            assert_eq!(entries[0]["name"], own(name), "{name}");
            let text = std::fs::read_to_string(&path).expect("loot table text");
            assert!(
                !text.contains("\"conditions\""),
                "{name}: 1.21 plural conditions"
            );
            assert!(!text.contains("bonus_rolls"), "{name}: bonus_rolls");
        }
    }

    struct Tag {
        kind: String,
        id: String,
        values: Vec<String>,
    }

    fn tags() -> Vec<Tag> {
        let data = root().join("data");
        let mut found = Vec::new();
        for namespace in std::fs::read_dir(&data).expect("data dir") {
            let namespace = namespace.expect("namespace entry").path();
            for kind in ["block", "item"] {
                let dir = namespace.join("tags").join(kind);
                if !dir.is_dir() {
                    continue;
                }
                let ns = namespace
                    .file_name()
                    .expect("name")
                    .to_string_lossy()
                    .into_owned();
                for path in json_files(&dir) {
                    let tag = read_json(&path);
                    assert_eq!(
                        tag["replace"],
                        Value::Bool(false),
                        "{}: replace",
                        path.display()
                    );
                    found.push(Tag {
                        kind: kind.to_owned(),
                        id: format!("{ns}:{}", relative_id(&dir, &path)),
                        values: strings(&tag["values"], "values")
                            .into_iter()
                            .map(str::to_owned)
                            .collect(),
                    });
                }
            }
        }
        found
    }

    fn tag<'a>(all: &'a [Tag], kind: &str, id: &str) -> &'a Tag {
        all.iter()
            .find(|t| t.kind == kind && t.id == id)
            .unwrap_or_else(|| panic!("no {kind} tag {id}"))
    }

    #[test]
    fn tags_name_only_declared_or_shipped_ids() {
        let all = tags();
        let blocks: BTreeSet<String> = sunrise_declarations("block").into_keys().collect();
        let mut items: BTreeSet<String> = sunrise_declarations("item").into_keys().collect();
        items.extend(declared_blocks_with_items());
        let shipped = ma_shipped();
        for t in &all {
            let own_ids = if t.kind == "block" { &blocks } else { &items };
            for value in &t.values {
                let ok = if let Some(reference) = value.strip_prefix('#') {
                    all.iter()
                        .any(|other| other.kind == t.kind && other.id == reference)
                        || reference.starts_with("minecraft:")
                } else {
                    own_ids.contains(value)
                        || value.starts_with("minecraft:")
                        || shipped.contains(&value.as_str())
                };
                assert!(
                    ok,
                    "{} tag {}: {value} is neither declared nor shipped",
                    t.kind, t.id
                );
            }
        }
    }

    #[test]
    fn storage_block_tags_pair_the_item_and_the_block_tree() {
        let all = tags();
        for kind in ["item", "block"] {
            let parent = tag(&all, kind, "c:storage_blocks");
            for (leaf, block) in STORAGE_BLOCKS {
                let leaf_id = format!("c:storage_blocks/{leaf}");
                assert!(
                    parent.values.contains(&format!("#{leaf_id}")),
                    "{kind} c:storage_blocks lacks #{leaf_id}"
                );
                assert_eq!(
                    tag(&all, kind, &leaf_id).values,
                    [own(block)],
                    "{kind} {leaf_id}"
                );
            }
        }
        let leaves = |kind: &str| -> BTreeSet<String> {
            all.iter()
                .filter(|t| {
                    t.kind == kind
                        && t.id.starts_with("c:storage_blocks/")
                        && t.values.iter().all(|v| v.starts_with(&own("")))
                })
                .map(|t| t.id.clone())
                .collect()
        };
        assert_eq!(leaves("item"), leaves("block"));
        assert_eq!(leaves("item").len(), STORAGE_BLOCKS.len());
    }

    #[test]
    fn the_creative_tab_lists_the_36_ids_in_order() {
        let path = root()
            .join("data")
            .join(NAMESPACE)
            .join("sunrise/creative_tab/creative_tab.json");
        let tab = read_json(&path);
        let listed = strings(&tab["items"], "items");
        let expected: Vec<String> = CREATIVE_TAB.iter().map(|name| own(name)).collect();
        assert_eq!(listed, expected);
        let declared = declared_ids();
        for id in listed {
            assert!(declared.contains(id), "{id} is listed but not declared");
        }
    }

    #[test]
    fn lang_names_every_new_id() {
        let lang = read_json(
            &root()
                .join("assets")
                .join(NAMESPACE)
                .join("lang/en_us.json"),
        );
        let name = |key: String| -> String {
            lang[&key]
                .as_str()
                .unwrap_or_else(|| panic!("lang has no {key}"))
                .to_owned()
        };
        for (block, want) in [
            ("insanium_block", "Insanium Block"),
            ("insanium_ingot_block", "Insanium Ingot Block"),
            ("insanium_gemstone_block", "Insanium Gemstone Block"),
        ] {
            assert_eq!(name(format!("block.{NAMESPACE}.{block}")), want);
        }
        for (item, want) in [
            ("insanium_ingot", "Insanium Ingot"),
            ("insanium_nugget", "Insanium Nugget"),
            ("insanium_gemstone", "Insanium Gemstone"),
            ("nether_star_shard", "Nether Star Shard"),
            ("dragon_egg_chunk", "Dragon Egg Chunk"),
        ] {
            assert_eq!(name(format!("item.{NAMESPACE}.{item}")), want);
        }
        assert_eq!(NEW_ITEMS.len() + NEW_BLOCKS.len(), 8);
        for id in sunrise_declarations("block").keys() {
            assert!(
                !name(format!("block.{NAMESPACE}.{}", &id[NAMESPACE.len() + 1..])).is_empty(),
                "{id}"
            );
        }
        for id in sunrise_declarations("item").keys() {
            assert!(
                !name(format!("item.{NAMESPACE}.{}", &id[NAMESPACE.len() + 1..])).is_empty(),
                "{id}"
            );
        }
    }

    fn model_refs<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    match child {
                        Value::String(id) if key == "model" => found.push(id),
                        _ => model_refs(child, found),
                    }
                }
            }
            Value::Array(list) => list.iter().for_each(|child| model_refs(child, found)),
            _ => {}
        }
    }

    fn own_path(reference: &str) -> Option<&str> {
        reference.strip_prefix(NAMESPACE)?.strip_prefix(':')
    }

    fn check_model(assets: &Path, model_id: &str, seen: &mut BTreeSet<String>) {
        let Some(path) = own_path(model_id) else {
            return;
        };
        if !seen.insert(model_id.to_owned()) {
            return;
        }
        let file = assets.join("models").join(format!("{path}.json"));
        assert!(file.is_file(), "{model_id}: {} is missing", file.display());
        let model = read_json(&file);
        if let Some(parent) = model["parent"].as_str() {
            check_model(assets, parent, seen);
        }
        for (slot, texture) in model["textures"].as_object().into_iter().flatten() {
            let texture = texture
                .as_str()
                .unwrap_or_else(|| panic!("{model_id}: {slot} is not a string"));
            if let Some(path) = own_path(texture) {
                let file = assets.join("textures").join(format!("{path}.png"));
                assert!(
                    file.is_file(),
                    "{model_id}: texture {texture} has no {}",
                    file.display()
                );
            }
        }
    }

    #[test]
    fn every_item_definition_resolves_to_a_model_and_every_model_to_a_texture() {
        let assets = root().join("assets").join(NAMESPACE);
        let mut needed: BTreeSet<String> = sunrise_declarations("item").into_keys().collect();
        needed.extend(declared_blocks_with_items());
        let mut seen = BTreeSet::new();
        for id in &needed {
            let file = assets
                .join("items")
                .join(format!("{}.json", &id[NAMESPACE.len() + 1..]));
            assert!(
                file.is_file(),
                "{id} has no item definition {}",
                file.display()
            );
            let definition = read_json(&file);
            let mut refs = Vec::new();
            model_refs(&definition, &mut refs);
            assert!(!refs.is_empty(), "{id}: the item definition names no model");
            for model in refs {
                check_model(&assets, model, &mut seen);
            }
        }
        for path in json_files(&assets.join("blockstates")) {
            let mut refs = Vec::new();
            let state = read_json(&path);
            model_refs(&state, &mut refs);
            for model in refs {
                check_model(&assets, model, &mut seen);
            }
        }
    }
}
