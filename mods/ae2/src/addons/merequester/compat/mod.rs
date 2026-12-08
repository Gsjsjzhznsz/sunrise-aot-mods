//! Content and compatibility checks for the ME Requester Terminal (slice 2).
//!
//! The JEI ghost-ingredient target of upstream's request rows is engine-blocked: Sunrise Dev `814d486` has no `jei`
//! feature and AE2's own JEI code is not built (sunrise#8081), so this module writes no JEI code. REI is absent from
//! Sunrise. The tests below pin the shipped assets and data files to the ids the Rust side registers.

#[cfg(test)]
mod tests {
    use crate::addons::merequester::{REQUESTER_BLOCK, REQUESTER_TERMINAL_PART};

    const BLOCKSTATE: &str = include_str!("../../../../assets/merequester/blockstates/requester_terminal.json");
    const ITEM_DEF: &str = include_str!("../../../../assets/merequester/items/requester_terminal.json");
    const LANG: &str = include_str!("../../../../assets/merequester/lang/en_us.json");
    const RECIPE: &str = include_str!("../../../../data/merequester/recipe/requester_terminal.json");
    const LOOT: &str = include_str!("../../../../data/merequester/loot_table/blocks/requester_terminal.json");
    const MENU: &str = include_str!("../../../../data/merequester/sunrise/menu/requester_terminal.json");
    const BLOCK: &str = include_str!("../../../../data/merequester/sunrise/block/requester_terminal.json");
    const AE2_BLOCK: &str = include_str!("../../../../data/ae2/sunrise/block/pattern_access_terminal.json");
    const FRONT_PNG: &[u8] = include_bytes!("../../../../assets/merequester/textures/block/hz/requester_terminal_front.png");
    const GUI_PNG: &[u8] = include_bytes!("../../../../assets/merequester/textures/gui/requester_terminal.png");

    const MODELS: &[(&str, &str)] = &[
        (
            "merequester:block/hz_part/requester_terminal",
            include_str!("../../../../assets/merequester/models/block/hz_part/requester_terminal.json"),
        ),
        (
            "merequester:block/hz_part/requester_terminal_off",
            include_str!("../../../../assets/merequester/models/block/hz_part/requester_terminal_off.json"),
        ),
        (
            "merequester:block/hz_part/requester_terminal_item",
            include_str!("../../../../assets/merequester/models/block/hz_part/requester_terminal_item.json"),
        ),
        (
            "ae2:block/hz_part/pattern_access_terminal_status_off",
            include_str!("../../../../assets/ae2/models/block/hz_part/pattern_access_terminal_status_off.json"),
        ),
        (
            "ae2:block/hz_part/pattern_access_terminal_status_on",
            include_str!("../../../../assets/ae2/models/block/hz_part/pattern_access_terminal_status_on.json"),
        ),
        (
            "ae2:block/hz_part/pattern_access_terminal_status_has_channel",
            include_str!("../../../../assets/ae2/models/block/hz_part/pattern_access_terminal_status_has_channel.json"),
        ),
    ];

    // The `"key": "value"` string values of a pretty-printed JSON file.
    fn values_of<'a>(json: &'a str, key: &str) -> Vec<&'a str> {
        let needle = format!("\"{key}\": \"");
        json.match_indices(&needle)
            .map(|(i, _)| {
                let rest = &json[i + needle.len()..];
                &rest[..rest.find('"').expect("closing quote")]
            })
            .collect()
    }

    fn model_exists(id: &str) -> bool {
        MODELS.iter().any(|(m, _)| *m == id)
    }

    fn png_size(png: &[u8]) -> (u32, u32) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let dim = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (dim(16), dim(20))
    }

    #[test]
    fn blockstate_names_only_existing_models() {
        let models = values_of(BLOCKSTATE, "model");
        assert_eq!(models.len(), 60);
        for m in models {
            assert!(model_exists(m), "blockstate model {m} has no file");
        }
    }

    #[test]
    fn blockstate_uses_own_on_and_off_models() {
        let models = values_of(BLOCKSTATE, "model");
        for own in ["requester_terminal", "requester_terminal_off"] {
            let id = format!("merequester:block/hz_part/{own}");
            assert_eq!(models.iter().filter(|m| **m == id).count(), 12, "{id}");
        }
    }

    #[test]
    fn item_definition_model_exists() {
        let models = values_of(ITEM_DEF, "model");
        assert!(!models.is_empty());
        for m in models.into_iter().filter(|m| *m != "minecraft:model") {
            assert!(model_exists(m), "item model {m} has no file");
        }
    }

    #[test]
    fn own_models_use_the_own_front_texture() {
        for (id, json) in MODELS.iter().filter(|(id, _)| id.starts_with("merequester:")) {
            assert!(json.contains("\"front\": \"merequester:block/hz/requester_terminal_front\""), "{id}");
        }
        assert_eq!(png_size(FRONT_PNG), (16, 16));
    }

    #[test]
    fn gui_texture_is_the_256_atlas() {
        assert_eq!(png_size(GUI_PNG), (256, 256));
    }

    #[test]
    fn lang_has_every_key_the_screens_use() {
        for key in [
            "block.merequester.requester",
            "block.merequester.requester_terminal",
            "gui.merequester.requester_terminal",
            "gui.merequester.no_requesters",
            "tooltip.merequester.locked",
            "tooltip.merequester.toggle",
            "tooltip.merequester.amount",
            "tooltip.merequester.batch",
            "tooltip.merequester.submit",
            "tooltip.merequester.status",
            "tooltip.merequester.whole_number",
            "tooltip.merequester.enter_to_submit",
            "tooltip.merequester.shift_for_more",
            "tooltip.merequester.idle",
            "tooltip.merequester.idle_desc",
            "tooltip.merequester.missing",
            "tooltip.merequester.missing_desc",
            "tooltip.merequester.link",
            "tooltip.merequester.link_desc",
            "tooltip.merequester.export",
            "tooltip.merequester.export_desc",
        ] {
            assert!(LANG.contains(&format!("\"{key}\": \"")), "lang key {key} missing");
        }
    }

    #[test]
    fn recipe_makes_the_part() {
        assert_eq!(values_of(RECIPE, "id"), [REQUESTER_TERMINAL_PART]);
        assert!(RECIPE.contains("\"type\": \"minecraft:crafting_shapeless\""));
        for ingredient in ["#ae2:illuminated_panel", "ae2:logic_processor", REQUESTER_BLOCK] {
            assert!(RECIPE.contains(&format!("\"{ingredient}\"")), "{ingredient}");
        }
    }

    #[test]
    fn loot_table_drops_the_part() {
        assert_eq!(values_of(LOOT, "name"), [REQUESTER_TERMINAL_PART]);
    }

    // A blockless menu type without `owned_slots` ignores every click, so no item can reach the cursor.
    #[test]
    fn menu_type_owns_no_slots() {
        assert!(MENU.contains("\"owned_slots\": []"));
        assert!(MENU.contains("\"slots\": 0"));
        assert!(MENU.contains("\"data_slots\": 0"));
    }

    #[test]
    fn block_json_matches_the_ae2_pattern_access_terminal() {
        assert_eq!(BLOCK, AE2_BLOCK);
    }
}
