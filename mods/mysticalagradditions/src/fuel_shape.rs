//! Data-shape tests for the essence coal, coal blocks and apples: the files this package carries, read at test time and held to the 9.0.5 shape.

#[cfg(test)]
mod tests {
    use crate::apple_rules::{TIERS, effects, saturation};
    use crate::seam::{NAMESPACE, ma};
    use mod_api::serde_json::{self, Value};
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    const COAL_BASE_TICKS: i64 = 2400;
    const COAL_BLOCK_FACTOR: i64 = 9;
    const COOKING_FUEL: &str = "minecraft:cooking_fuel";
    const NEW_IDS: usize = 18;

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

    fn data(path: &str) -> Value {
        read_json(&root().join("data").join(path))
    }

    fn declaration(kind: &str, name: &str) -> Value {
        data(&format!("{NAMESPACE}/sunrise/{kind}/{name}.json"))
    }

    fn recipe(name: &str) -> Value {
        data(&format!("{NAMESPACE}/recipe/{name}.json"))
    }

    fn lang() -> Value {
        read_json(
            &root()
                .join("assets")
                .join(NAMESPACE)
                .join("lang/en_us.json"),
        )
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

    fn coal(tier: &str) -> String {
        format!("{tier}_coal")
    }

    fn coal_block(tier: &str) -> String {
        format!("{tier}_coal_block")
    }

    fn apple(tier: &str) -> String {
        format!("{tier}_apple")
    }

    fn tiers() -> impl Iterator<Item = &'static str> {
        TIERS.iter().map(|tier| tier.name)
    }

    fn essence(tier: &str) -> String {
        if tier == "insanium" {
            own("insanium_essence")
        } else {
            format!("{}:{tier}_essence", ma::NAMESPACE)
        }
    }

    fn burn_ticks(tier_index: u32) -> i64 {
        COAL_BASE_TICKS * 2_i64.pow(tier_index)
    }

    fn fuel(declaration: &Value) -> &Value {
        &declaration["components"][COOKING_FUEL]
    }

    #[test]
    fn the_six_coals_double_from_2400() {
        for (index, tier) in (0_u32..).zip(tiers()) {
            let item = declaration("item", &coal(tier));
            assert_eq!(
                fuel(&item)["burn_time"].as_i64(),
                Some(burn_ticks(index)),
                "{tier}"
            );
        }
        assert_eq!(burn_ticks(0), 2400);
        assert_eq!(burn_ticks(5), 76800);
    }

    #[test]
    fn a_coal_block_burns_nine_coals() {
        for (index, tier) in (0_u32..).zip(tiers()) {
            let block = declaration("block", &coal_block(tier));
            let ticks = fuel(&block)["burn_time"].as_i64();
            assert_eq!(ticks, Some(burn_ticks(index) * COAL_BLOCK_FACTOR), "{tier}");
            let coal = declaration("item", &coal(tier));
            assert_eq!(
                ticks.map(|t| t / COAL_BLOCK_FACTOR),
                fuel(&coal)["burn_time"].as_i64(),
                "{tier}"
            );
        }
    }

    #[test]
    fn coal_items_use_the_iron_ingot_template_and_a_constant_cooking_fuel() {
        for tier in tiers() {
            let item = declaration("item", &coal(tier));
            assert_eq!(item["template"], "minecraft:iron_ingot", "{tier}");
            let components = item["components"].as_object().expect("components");
            assert_eq!(components.keys().collect::<Vec<_>>(), [COOKING_FUEL]);
            let fuel = fuel(&item).as_object().expect("cooking_fuel object");
            assert_eq!(fuel.len(), 2, "{tier}: only burn_time and speed_multiplier");
            assert!(
                fuel["burn_time"].is_i64(),
                "{tier}: burn_time is a constant"
            );
            assert_eq!(fuel["speed_multiplier"].as_f64(), Some(1.0), "{tier}");
        }
    }

    #[test]
    fn coal_block_declarations_match_9_0_5() {
        for tier in tiers() {
            let block = declaration("block", &coal_block(tier));
            assert_eq!(block["template"], "minecraft:stone", "{tier}");
            let properties = &block["properties"];
            assert_eq!(properties["hardness"].as_f64(), Some(5.0), "{tier}");
            assert_eq!(
                properties["explosion_resistance"].as_f64(),
                Some(6.0),
                "{tier}"
            );
            assert_eq!(properties["requires_tool"], Value::Bool(false), "{tier}");
            assert_eq!(block["item"], Value::Bool(true), "{tier}");
            assert_eq!(
                fuel(&block)["speed_multiplier"].as_f64(),
                Some(1.0),
                "{tier}"
            );
            assert!(fuel(&block)["burn_time"].is_i64(), "{tier}");
        }
    }

    #[test]
    fn apple_declarations_carry_food_glint_and_no_consume_effect() {
        for (index, tier) in (1_i64..).zip(tiers()) {
            let item = declaration("item", &apple(tier));
            assert_eq!(item["template"], "minecraft:golden_apple", "{tier}");
            let components = &item["components"];
            assert_eq!(
                components["minecraft:enchantment_glint_override"],
                Value::Bool(true),
                "{tier}"
            );
            assert!(components["minecraft:food"].is_object(), "{tier}: food");
            // The buffs come from `apple::on_use_item_finish`; an empty list drops the golden apple's own.
            let applied = components["minecraft:consumable"]["on_consume_effects"]
                .as_array()
                .unwrap_or_else(|| panic!("{tier}: on_consume_effects"));
            assert!(applied.is_empty(), "{tier}");
            assert_eq!(
                effects(i32::try_from(index).expect("tier")).len(),
                TIERS[usize::try_from(index - 1).expect("index")].effect_count,
                "{tier}"
            );
        }
    }

    #[test]
    fn apple_food_matches_the_table() {
        for tier in &TIERS {
            let item = declaration("item", &apple(tier.name));
            let food = &item["components"]["minecraft:food"];
            assert_eq!(
                food["nutrition"].as_i64(),
                Some(tier.nutrition.into()),
                "{}",
                tier.name
            );
            assert_eq!(food["can_always_eat"], Value::Bool(true), "{}", tier.name);
            let want = f64::from(saturation(tier));
            let got = food["saturation"].as_f64().expect("saturation");
            assert!((got - want).abs() < 1e-4, "{}: {got} != {want}", tier.name);
        }
    }

    #[test]
    fn coal_recipes_are_coal_plus_two_essence() {
        for tier in tiers() {
            let recipe = recipe(&coal(tier));
            assert_eq!(recipe["type"], "minecraft:crafting_shapeless", "{tier}");
            let mut ingredients = strings(&recipe["ingredients"], "ingredients");
            ingredients.sort_unstable();
            let essence = essence(tier);
            let mut want = vec!["minecraft:coal", essence.as_str(), essence.as_str()];
            want.sort_unstable();
            assert_eq!(ingredients, want, "{tier}");
            assert_eq!(recipe["result"]["id"], own(&coal(tier)), "{tier}");
            assert!(recipe["result"].get("count").is_none(), "{tier}");
        }
    }

    #[test]
    fn coal_block_recipes_pack_and_uncraft_nine() {
        for tier in tiers() {
            let pack = recipe(&coal_block(tier));
            assert_eq!(pack["type"], "minecraft:crafting_shaped", "{tier}");
            assert_eq!(
                strings(&pack["pattern"], "pattern"),
                ["EEE", "EEE", "EEE"],
                "{tier}"
            );
            assert_eq!(pack["key"].as_object().expect("key").len(), 1, "{tier}");
            assert_eq!(pack["key"]["E"], own(&coal(tier)), "{tier}");
            assert_eq!(pack["result"]["id"], own(&coal_block(tier)), "{tier}");
            assert!(pack["result"].get("count").is_none(), "{tier}");

            let uncraft = recipe(&format!("{}_uncraft", coal_block(tier)));
            assert_eq!(uncraft["type"], "minecraft:crafting_shapeless", "{tier}");
            assert_eq!(
                strings(&uncraft["ingredients"], "ingredients"),
                [own(&coal_block(tier))],
                "{tier}"
            );
            assert_eq!(uncraft["result"]["id"], own(&coal(tier)), "{tier}");
            assert_eq!(uncraft["result"]["count"].as_i64(), Some(9), "{tier}");
        }
    }

    #[test]
    fn apple_recipes_are_the_plus_shape_around_a_golden_apple() {
        for tier in tiers() {
            let recipe = recipe(&apple(tier));
            assert_eq!(recipe["type"], "minecraft:crafting_shaped", "{tier}");
            assert_eq!(
                strings(&recipe["pattern"], "pattern"),
                [" E ", "EAE", " E "],
                "{tier}"
            );
            assert_eq!(recipe["key"].as_object().expect("key").len(), 2, "{tier}");
            assert_eq!(recipe["key"]["E"], essence(tier), "{tier}");
            assert_eq!(recipe["key"]["A"], "minecraft:golden_apple", "{tier}");
            assert_eq!(recipe["result"]["id"], own(&apple(tier)), "{tier}");
            assert!(recipe["result"].get("count").is_none(), "{tier}");
        }
    }

    #[test]
    fn exactly_the_tier_gated_coal_and_apple_files_carry_registered_conditions() {
        let gated: BTreeSet<String> = tiers()
            .filter(|tier| ma::MA_PENDING.contains(&essence(tier).as_str()))
            .flat_map(|tier| [coal(tier), apple(tier)])
            .collect();
        assert_eq!(
            gated.len(),
            8,
            "the seam's pending essences gate eight files"
        );
        for tier in tiers() {
            let files = [
                coal(tier),
                coal_block(tier),
                format!("{}_uncraft", coal_block(tier)),
                apple(tier),
            ];
            for name in files {
                let recipe = recipe(&name);
                if gated.contains(&name) {
                    let conditions = recipe["neoforge:conditions"]
                        .as_array()
                        .unwrap_or_else(|| panic!("{name}: no neoforge:conditions"));
                    assert_eq!(conditions.len(), 1, "{name}");
                    assert_eq!(conditions[0]["type"], "neoforge:registered", "{name}");
                    assert_eq!(conditions[0]["registry"], "minecraft:item", "{name}");
                    assert_eq!(conditions[0]["value"], essence(tier), "{name}");
                } else {
                    assert!(
                        recipe.get("neoforge:conditions").is_none(),
                        "{name}: carries a condition but its essence ships"
                    );
                }
            }
        }
    }

    #[test]
    fn coal_block_loot_tables_drop_the_block_in_the_26_3_shape() {
        for tier in tiers() {
            let name = coal_block(tier);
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
            assert_eq!(entries[0]["name"], own(&name), "{name}");
            let text = std::fs::read_to_string(&path).expect("loot table text");
            assert!(
                !text.contains("\"conditions\""),
                "{name}: 1.21 plural conditions"
            );
            assert!(!text.contains("bonus_rolls"), "{name}: bonus_rolls");
        }
    }

    #[test]
    fn coal_block_tags_pair_item_and_block_and_join_the_pickaxe_tag() {
        let blocks: Vec<String> = tiers().map(|tier| own(&coal_block(tier))).collect();
        for kind in ["item", "block"] {
            let parent = data(&format!("c/tags/{kind}/storage_blocks.json"));
            let parent_values = strings(&parent["values"], "values");
            for tier in tiers() {
                let leaf = format!("c:storage_blocks/{}", coal(tier));
                assert!(
                    parent_values.contains(&format!("#{leaf}").as_str()),
                    "{kind} c:storage_blocks lacks #{leaf}"
                );
                let tag = data(&format!("c/tags/{kind}/storage_blocks/{}.json", coal(tier)));
                assert_eq!(tag["replace"], Value::Bool(false), "{kind} {leaf}");
                assert_eq!(
                    strings(&tag["values"], "values"),
                    [own(&coal_block(tier))],
                    "{kind} {leaf}"
                );
            }
        }
        let pickaxe = data("minecraft/tags/block/mineable/pickaxe.json");
        let listed = strings(&pickaxe["values"], "values");
        for block in &blocks {
            assert_eq!(
                listed.iter().filter(|id| **id == block).count(),
                1,
                "pickaxe tag lists {block} exactly once"
            );
        }
        for entry in listed {
            assert!(!entry.contains("needs_"), "{entry}");
        }
    }

    #[test]
    fn lang_names_every_new_id_and_tooltip_key() {
        let lang = lang();
        let name = |key: String| -> String {
            lang[&key]
                .as_str()
                .unwrap_or_else(|| panic!("lang has no {key}"))
                .to_owned()
        };
        let mut checked = 0;
        for tier in tiers() {
            let title = format!("{}{}", tier[..1].to_uppercase(), &tier[1..]);
            assert_eq!(
                name(format!("block.{NAMESPACE}.{}", coal_block(tier))),
                format!("{title} Coal Block")
            );
            assert_eq!(
                name(format!("item.{NAMESPACE}.{}", coal(tier))),
                format!("{title} Coal")
            );
            assert_eq!(
                name(format!("item.{NAMESPACE}.{}", apple(tier))),
                format!("{title} Apple")
            );
            checked += 3;
        }
        assert_eq!(checked, NEW_IDS);
        assert_eq!(
            name("tooltip.cucumber.hold_shift_for_info".to_owned()),
            "Hold \u{a7}e\u{a7}oSHIFT \u{a7}r\u{a7}7for info"
        );
        assert_eq!(
            name(format!("tooltip.{NAMESPACE}.gives_buffs")),
            "Gives Buffs:"
        );
        assert_eq!(
            name(format!("tooltip.{NAMESPACE}.buff_line")),
            " - %s %s (%s)"
        );
    }

    fn model_ids(definition: &Value) -> Vec<&str> {
        let mut found = Vec::new();
        let mut pending = vec![definition];
        while let Some(value) = pending.pop() {
            match value {
                Value::Object(map) => {
                    for (key, child) in map {
                        match child {
                            Value::String(id) if key == "model" => found.push(id.as_str()),
                            _ => pending.push(child),
                        }
                    }
                }
                Value::Array(list) => pending.extend(list),
                _ => {}
            }
        }
        found
    }

    fn own_path(reference: &str) -> &str {
        reference
            .strip_prefix(NAMESPACE)
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or_else(|| panic!("{reference} is not in {NAMESPACE}"))
    }

    #[test]
    fn every_new_item_definition_resolves_to_a_model_and_texture() {
        let assets = root().join("assets").join(NAMESPACE);
        let names: Vec<String> = tiers()
            .flat_map(|tier| [coal(tier), coal_block(tier), apple(tier)])
            .collect();
        assert_eq!(names.len(), NEW_IDS);
        for name in names {
            let file = assets.join("items").join(format!("{name}.json"));
            assert!(file.is_file(), "{name}: no item definition");
            let definition = read_json(&file);
            let models = model_ids(&definition);
            assert_eq!(models.len(), 1, "{name}: one model");
            let model_file = assets
                .join("models")
                .join(format!("{}.json", own_path(models[0])));
            assert!(model_file.is_file(), "{name}: {} is missing", models[0]);
            let model = read_json(&model_file);
            let textures = model["textures"].as_object().expect("textures");
            assert_eq!(textures.len(), 1, "{name}");
            for texture in textures.values() {
                let texture = texture.as_str().expect("texture id");
                let png = assets
                    .join("textures")
                    .join(format!("{}.png", own_path(texture)));
                assert!(png.is_file(), "{name}: texture {texture} is missing");
            }
            if name.ends_with("_coal_block") {
                let state = read_json(&assets.join("blockstates").join(format!("{name}.json")));
                assert_eq!(model_ids(&state), [models[0]], "{name}: blockstate model");
            }
        }
    }
}
