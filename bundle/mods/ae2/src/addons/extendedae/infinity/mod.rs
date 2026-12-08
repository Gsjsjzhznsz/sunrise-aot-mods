//! The ME Infinity Cell (upstream `infinity_cell`): one item whose configured key is endless, voided on insert.

use crate::addons::extendedae::INFINITY_CELL;
use crate::api::hosts::{CellHandler, CellInventory, CellStatus};
use crate::api::menu::key_name;
use crate::api::{Actionable, AeKey, KeyType};
use mod_api::text::TextStyle;
use mod_api::*;

/// Upstream `EPPConfig.cost` default: AE per tick the cell draws while mounted.
pub(crate) const IDLE_DRAIN: f64 = 8.0;

/// The block-atlas sprite the drive and ME chest draw for this cell.
pub(crate) const DRIVE_SPRITE: &str = "extendedae:block/drive/infinity_cell";

const RECORD_KEY: &str = "record";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const GREEN: u32 = 0xFF55_FF55;

/// A fluid's amount unit here is mB (`AmountFormat`), so a fluid's endless amount is `i32::MAX` buckets.
const FLUID_UNIT: i64 = 1000;

fn water() -> AeKey {
    AeKey::fluid("minecraft:water", "")
}

/// `InfinityCell.getRecord`: the stack's `record` key; water when it is missing or unreadable.
fn record_of_string(saved: Option<&str>) -> AeKey {
    saved.and_then(crate::api::storage::key_from_string).unwrap_or_else(water)
}

fn record(stack: &ItemStack) -> AeKey {
    let saved = stack.components().and_then(|c| match c.as_nbt().get(&JavaString::from(CUSTOM_DATA))? {
        Tag::Compound(data) => match data.get(&JavaString::from(RECORD_KEY))? {
            Tag::String(s) => s.to_string().ok(),
            _ => None,
        },
        _ => None,
    });
    record_of_string(saved.as_deref())
}

/// What the cell reports for its key: `i32::MAX`, as AE2's creative cell, times a fluid's mB per bucket.
fn endless_amount(key: &AeKey) -> i64 {
    let n = i64::from(i32::MAX);
    if key.key_type() == KeyType::Fluids { n * FLUID_UNIT } else { n }
}

struct InfinityCell {
    record: AeKey,
}

impl CellInventory for InfinityCell {
    fn insert(&mut self, key: &AeKey, amount: i64, _mode: Actionable) -> i64 {
        if *key == self.record { amount } else { 0 }
    }

    fn extract(&mut self, key: &AeKey, amount: i64, _mode: Actionable) -> i64 {
        if *key == self.record { amount } else { 0 }
    }

    fn list(&self) -> Vec<(AeKey, i64)> {
        vec![(self.record.clone(), endless_amount(&self.record))]
    }

    fn status(&self) -> CellStatus {
        CellStatus::NotEmpty
    }

    fn idle_drain(&self) -> f64 {
        IDLE_DRAIN
    }

    fn persist(&mut self, _stack: &mut ItemStack) -> bool {
        false
    }

    fn is_preferred_for(&self, key: &AeKey) -> bool {
        *key == self.record
    }
}

struct InfinityHandler;

static HANDLER: InfinityHandler = InfinityHandler;

impl CellHandler for InfinityHandler {
    fn is_cell(&self, item: &str) -> bool {
        item == INFINITY_CELL
    }

    fn open(&self, _host: &dyn Host, stack: &ItemStack) -> Option<Box<dyn CellInventory>> {
        Some(Box::new(InfinityCell { record: record(stack) }))
    }

    fn status(&self, _stack: &ItemStack) -> CellStatus {
        CellStatus::NotEmpty
    }

    fn idle_drain(&self, _stack: &ItemStack) -> f64 {
        IDLE_DRAIN
    }

    fn drive_sprite(&self, _stack: &ItemStack) -> Option<&'static str> {
        Some(DRIVE_SPRITE)
    }
}

/// The lang key a record's name is read from, with no client to ask (the name hook has none): vanilla fluids and
/// blocks are `block.*`, other fluids `fluid_type.*`, other items `item.*`.
fn name_key(key: &AeKey) -> (String, String) {
    let (ns, path) = key.id().split_once(':').unwrap_or(("minecraft", key.id()));
    let kind = match (key.key_type(), ns) {
        (KeyType::Fluids, "minecraft") => "block",
        (KeyType::Fluids, _) => "fluid_type",
        // Vanilla names its block items by block
        (_, "minecraft") if path == "cobblestone" => "block",
        _ => "item",
    };
    (format!("{kind}.{ns}.{path}"), path.replace('_', " "))
}

/// `2147483647` as `2,147,483,647`.
fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The tooltip's amount: items by count, fluids in buckets.
fn amount_text(key: &AeKey) -> String {
    let n = i64::from(i32::MAX);
    if key.key_type() == KeyType::Fluids { format!("{} B", grouped(n)) } else { grouped(n) }
}

struct InfinityPart;

#[mod_api::sunrise_part]
impl ItemPart for InfinityPart {
    fn item_name(&self, _context: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        let Some(stack) = event.stack.project() else { return };
        let (key, fallback) = name_key(&record(&stack));
        let record_name = Text::translate_with_fallback(key, fallback, Vec::new());
        *event.name = Some(Text::translate("item.extendedae.infinity_cell_name", vec![record_name]));
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let key = record(event.stack);
        let mut green = TextStyle::default();
        green.color = Some("green".to_owned());
        let _ = event.lines.push((Text::translate("infinity.tooltip", Vec::new()).with_style(green), GREEN));
        let _ = event.lines.push((Text::literal(format!("{}: {}", key_name(host, &key), amount_text(&key))), 0xFFAA_AAAA));
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = crate::api::hosts::register_cell_handler(&HANDLER) {
        panic!("extendedae: register_cell_handler {INFINITY_CELL}: {e:?}");
    }
    let item = r.item_key(INFINITY_CELL);
    r.item_part(item, InfinityPart);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::storage::key_to_string;

    fn cobblestone() -> AeKey {
        AeKey::item("minecraft:cobblestone", "", 0, 0)
    }

    #[test]
    fn record_defaults_to_water() {
        assert_eq!(record_of_string(None), water());
        assert_eq!(record_of_string(Some("")), water());
        assert_eq!(record_of_string(Some("~minecraft:water|0|0|")), water());
    }

    #[test]
    fn records_round_trip() {
        for (key, saved) in [(water(), "~minecraft:water|0|0|"), (cobblestone(), "minecraft:cobblestone|0|0|")] {
            assert_eq!(key_to_string(&key), saved);
            assert_eq!(record_of_string(Some(saved)), key);
        }
    }

    #[test]
    fn other_keys_move_nothing() {
        let mut cell = InfinityCell { record: cobblestone() };
        for mode in [Actionable::Simulate, Actionable::Modulate] {
            assert_eq!(cell.insert(&cobblestone(), 64, mode), 64);
            assert_eq!(cell.extract(&cobblestone(), 4096, mode), 4096);
            assert_eq!(cell.insert(&water(), 64, mode), 0);
            assert_eq!(cell.extract(&water(), 64, mode), 0);
        }
    }

    #[test]
    fn lists_its_key_endlessly() {
        let cell = InfinityCell { record: cobblestone() };
        assert_eq!(cell.list(), vec![(cobblestone(), 2_147_483_647)]);
        let cell = InfinityCell { record: water() };
        assert_eq!(cell.list(), vec![(water(), 2_147_483_647_000)]);
    }

    #[test]
    fn prefers_only_its_key() {
        let cell = InfinityCell { record: water() };
        assert!(cell.is_preferred_for(&water()));
        assert!(!cell.is_preferred_for(&cobblestone()));
        assert_eq!(cell.status(), CellStatus::NotEmpty);
        assert_eq!(cell.idle_drain(), 8.0);
    }

    #[test]
    fn handler_takes_only_its_item() {
        assert!(HANDLER.is_cell(INFINITY_CELL));
        assert!(!HANDLER.is_cell("ae2:item_storage_cell_1k"));
        assert!(!HANDLER.is_cell("ae2:creative_item_cell"));
    }

    #[test]
    fn registers_with_the_api() {
        assert_eq!(crate::api::hosts::register_cell_handler(&HANDLER), Ok(()));
    }

    #[test]
    fn amounts_read_as_ae2_lists_them() {
        assert_eq!(grouped(2_147_483_647), "2,147,483,647");
        assert_eq!(amount_text(&cobblestone()), "2,147,483,647");
        assert_eq!(amount_text(&water()), "2,147,483,647 B");
        assert_eq!(name_key(&water()).0, "block.minecraft.water");
        assert_eq!(name_key(&cobblestone()).0, "block.minecraft.cobblestone");
    }
}
