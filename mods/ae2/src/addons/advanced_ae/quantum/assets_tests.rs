//! The Quantum Computer's shipped models, textures and names (aae4.md §4).

use crate::addons::advanced_ae::NS;
use crate::addons::advanced_ae::quantum::wire::{BLOCKS, Kind};
use mod_api::serde_json::{self, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn asset(id: &str, folder: &str, ext: &str) -> PathBuf {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/{ns}/{folder}/{path}.{ext}"))
}

fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn is_vanilla(id: &str) -> bool {
    id.split_once(':').is_none_or(|(ns, _)| ns == "minecraft")
}

fn named_models(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                match child.as_str() {
                    Some(id) if key == "model" => out.push(id.to_owned()),
                    _ => named_models(child, out),
                }
            }
        }
        Value::Array(list) => list.iter().for_each(|child| named_models(child, out)),
        _ => {}
    }
}

#[test]
fn every_named_model_and_texture_is_shipped() {
    let mut queue = Vec::new();
    for (id, _) in BLOCKS {
        for folder in ["blockstates", "items"] {
            let before = queue.len();
            named_models(&json(&asset(id, folder, "json")), &mut queue);
            assert!(queue.len() > before, "{folder} of {id} names no model");
        }
    }

    let mut models = BTreeSet::new();
    let mut textures = BTreeSet::new();
    while let Some(id) = queue.pop() {
        if is_vanilla(&id) || !models.insert(id.clone()) {
            continue;
        }
        let model = json(&asset(&id, "models", "json"));
        if let Some(parent) = model.get("parent") {
            queue.push(parent.as_str().unwrap_or_else(|| panic!("{id}: parent {parent}")).to_owned());
        }
        for (slot, texture) in model.get("textures").and_then(Value::as_object).into_iter().flatten() {
            let texture = texture.as_str().unwrap_or_else(|| panic!("{id}: texture {slot} is {texture}"));
            if !texture.starts_with('#') && !is_vanilla(texture) {
                assert!(asset(texture, "textures", "png").is_file(), "{id}: no texture {texture}");
                textures.insert(texture.to_owned());
            }
        }
    }

    for reached in ["block/hz/quantum_internal_63", "block/hz/quantum_structure_lit_0", "block/quantum_core_formed_on"] {
        assert!(models.contains(&format!("{NS}:{reached}")), "{reached} was never checked");
    }
    for reached in ["block/hz/quantum_internal_15", "block/crafting/quantum_core_nucleus"] {
        assert!(textures.contains(&format!("{NS}:{reached}")), "{reached} was never checked");
    }
}

// Sunrise's translator fills only `%s`, `%n$s` and `%%`.
fn formats(text: &str) -> bool {
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('%') {
        let unnumbered = after.trim_start_matches(|c: char| c.is_ascii_digit());
        let tail = if unnumbered.len() < after.len() {
            unnumbered.strip_prefix("$s")
        } else {
            after.strip_prefix('s').or_else(|| after.strip_prefix('%'))
        };
        let Some(tail) = tail else { return false };
        rest = tail;
    }
    true
}

#[test]
fn blocks_and_tooltips_are_named_with_placeholders_sunrise_fills() {
    assert!(formats("%s %2$s 100%%") && !formats("%d") && !formats("%1$d"));
    let lang = json(&Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/{NS}/lang/en_us.json")));
    let tooltips = [
        "AcceleratorThreads",
        "MultiThreaderMultiplication",
        "DataEntanglerMultiplication",
        "CoreTooltip",
        "QuantumStructureTooltip",
    ]
    .map(|key| format!("gui.tooltips.{NS}.{key}"));
    for key in BLOCKS.iter().map(|(id, _)| format!("block.{}", id.replace(':', "."))).chain(tooltips) {
        assert!(lang.get(&key).is_some(), "no name for {key}");
    }
    for (key, text) in lang.as_object().expect("lang is an object") {
        assert!(formats(text.as_str().unwrap_or_default()), "{key}: Sunrise can't fill {text}");
    }
}

#[test]
fn item_rarities_are_upstreams() {
    for (id, kind) in BLOCKS {
        let (ns, path) = id.split_once(':').expect("a namespaced id");
        let block = json(&Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("data/{ns}/sunrise/block/{path}.json")));
        // The beacon item the other blocks are templated on is itself rare, so they must say their own.
        let inherited = match block["template"].as_str() {
            Some("minecraft:beacon") => "rare",
            Some("minecraft:glass") => "common",
            other => panic!("{id}: unknown template {other:?}"),
        };
        let expected = match kind {
            Kind::Core | Kind::Entangler | Kind::MultiThreader => "epic",
            Kind::Storage256 => "rare",
            Kind::Unit | Kind::Storage128 | Kind::Accelerator | Kind::Structure => "common",
        };
        assert_eq!(block["components"]["minecraft:rarity"].as_str().unwrap_or(inherited), expected, "{id}");
    }
}
