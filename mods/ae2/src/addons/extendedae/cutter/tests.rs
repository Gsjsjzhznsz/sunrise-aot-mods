use super::*;
use mod_api::serde_json::{self, Value};

fn menu_json() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/extendedae/sunrise/menu/circuit_cutter.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("menu json")).expect("valid json")
}

#[test]
fn the_ids_share_the_namespace() {
    for id in [CIRCUIT_CUTTER, CUTTER_MENU, RECIPE_TYPE, NET_TANK] {
        assert_eq!(id, crate::addons::extendedae::id("circuit_cutter"));
    }
}

#[test]
fn the_slots_and_data_match_the_shipped_menu() {
    let menu = menu_json();
    assert_eq!(menu["slots"], SLOTS);
    assert_eq!(menu["data_slots"], DATA_SLOTS);
    assert_eq!(menu["results"], serde_json::json!([OUTPUT]));
}

#[test]
fn the_slot_ranges_cover_the_container() {
    assert_eq!(OUTPUT, INPUT + 1);
    assert_eq!(CARDS.start, OUTPUT + 1);
    assert_eq!(CARDS.end, SLOTS);
    assert_eq!(CARDS.len(), 4);
}

#[test]
fn the_data_slots_and_the_button_do_not_clash() {
    let data = [D_PROGRESS, D_FLAGS, D_TANK_MB];
    assert_eq!(data.iter().copied().collect::<std::collections::HashSet<_>>().len(), DATA_SLOTS);
    assert!(data.iter().all(|d| *d < DATA_SLOTS));
    assert_eq!(FLAG_AUTO_EXPORT & FLAG_WORKING, 0);
    assert!(BTN_AUTO_EXPORT > 0, "negative ids are the screen's own");
}

#[test]
fn the_block_is_declared_with_the_menu_it_opens() {
    let block: Value = serde_json::from_str(
        &std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/extendedae/sunrise/block/circuit_cutter.json")).unwrap(),
    )
    .unwrap();
    for property in ["facing", "spin", "working"] {
        assert!(block["state_properties"].get(property).is_some(), "{property}");
    }
}
