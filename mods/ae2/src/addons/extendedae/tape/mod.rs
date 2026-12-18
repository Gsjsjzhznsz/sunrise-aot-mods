//! The ME Packing Tape and the packaged device (upstream `me_packing_tape`, `package`): a whitelisted block or
//! cable-bus part goes into a `package` item with its data and contents, and comes back where the package is used.

mod data;
mod world;

use data::{PACKAGE, TAPE};
use mod_api::text::TextStyle;
use mod_api::*;

const GRAY: u32 = 0xFFAA_AAAA;

/// The lang key of a packed device: a block's name, or a part item's.
fn name_key(part: bool, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("{}.{ns}.{path}", if part { "item" } else { "block" })
}

struct Tape;

#[mod_api::sunrise_part]
impl ItemPart for Tape {
    fn on_item_use_first(&self, side: HostSide<'_>, event: &mut OnItemUseFirstEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None };
        world::tape_use(host, event.click)
    }
}

struct Package;

#[mod_api::sunrise_part]
impl ItemPart for Package {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => world::package_use(host, event),
            // Unanswered, the client goes on to the off hand, which opens the part just placed.
            HostSide::Client(_) => world::packed_of(event.stack).map(|_| InteractionResult::Success),
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = match world::packed_of(event.stack) {
            Some(packed) => {
                let (part, id) = packed.device();
                Text::translate("packaged_device.tooltip", vec![Text::translate(name_key(part, id), Vec::new())])
            }
            None => {
                let mut red = TextStyle::default();
                red.color = Some("red".to_owned());
                Text::translate("packaged_device.error.tooltip", Vec::new()).with_style(red)
            }
        };
        let _ = event.lines.push((line, GRAY));
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let tape = r.item_key(TAPE);
    r.item_part(tape, Tape);
    let package = r.item_key(PACKAGE);
    r.item_part(package, Package);
}

#[cfg(test)]
mod tests {
    use mod_api::serde_json::Value;

    fn json(path: &str) -> Value {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        mod_api::serde_json::from_str(&std::fs::read_to_string(file).expect("read")).expect("json")
    }

    #[test]
    fn names_come_from_blocks_and_part_items() {
        assert_eq!(super::name_key(false, "ae2:interface"), "block.ae2.interface");
        assert_eq!(super::name_key(true, "ae2:cable_interface"), "item.ae2.cable_interface");
    }

    #[test]
    fn the_package_is_not_in_the_creative_tab_but_the_tape_is() {
        let tab = json("data/extendedae/sunrise/creative_tab/main.json");
        let items: Vec<&str> = tab["items"].as_array().expect("items").iter().filter_map(Value::as_str).collect();
        assert!(items.contains(&super::TAPE));
        assert!(!items.contains(&super::PACKAGE));
    }

    #[test]
    fn the_tape_has_64_uses_and_the_package_stacks_to_one() {
        let tape = json("data/extendedae/sunrise/item/me_packing_tape.json");
        assert_eq!(tape["components"]["minecraft:max_damage"], 64);
        assert_eq!(tape["max_stack_size"], 1);
        assert_eq!(json("data/extendedae/sunrise/item/package.json")["max_stack_size"], 1);
    }
}
