// SPDX-License-Identifier: GPL-3.0-or-later
//! Small NBT helpers shared by the block entity and the renderer.

use ironchest_core::ItemDisplay;
use mod_api::{Compound, JavaString, Tag};

pub const OPEN_COUNT: &str = "open_count";
pub const TOP_ITEMS: &str = "top_items";
pub const LAST_TOP_SYNC: &str = "last_top_sync";

pub fn int(compound: &Compound, key: &str) -> i32 {
    match compound.get(&JavaString::from(key)) {
        Some(Tag::Int(value)) => *value,
        Some(Tag::Short(value)) => i32::from(*value),
        Some(Tag::Byte(value)) => i32::from(*value),
        _ => 0,
    }
}

pub fn long(compound: &Compound, key: &str) -> i64 {
    match compound.get(&JavaString::from(key)) {
        Some(Tag::Long(value)) => *value,
        Some(Tag::Int(value)) => i64::from(*value),
        _ => 0,
    }
}

pub fn top_items_list(items: &[ItemDisplay]) -> Tag {
    Tag::List(
        items
            .iter()
            .map(|display| {
                let mut entry = Compound::new();
                entry.insert("Slot".into(), Tag::Int(display.slot as i32));
                entry.insert("Item".into(), Tag::String(display.item.as_str().into()));
                entry.insert("Count".into(), Tag::Int(display.count as i32));
                Tag::Compound(entry)
            })
            .collect(),
    )
}

pub fn parse_top_items(compound: &Compound) -> Vec<ItemDisplay> {
    let Some(Tag::List(entries)) = compound.get(&JavaString::from(TOP_ITEMS)) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let Tag::Compound(entry) = entry else {
                return None;
            };
            let slot = match entry.get(&JavaString::from("Slot")) {
                Some(Tag::Int(slot)) if *slot >= 0 => *slot as usize,
                _ => return None,
            };
            let item = match entry.get(&JavaString::from("Item")) {
                Some(Tag::String(item)) => String::from_utf16(&item.0).ok()?,
                _ => return None,
            };
            let count = match entry.get(&JavaString::from("Count")) {
                Some(Tag::Int(count)) if *count > 0 => *count as u32,
                _ => return None,
            };
            Some(ItemDisplay { slot, item, count })
        })
        .take(8)
        .collect()
}
