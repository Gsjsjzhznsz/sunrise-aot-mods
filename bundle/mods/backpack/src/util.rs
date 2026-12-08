//! Small helpers: typed reads and writes of a compound (Java's `getInt`, `getString`... with their empty defaults),
//! the stack's `minecraft:custom_data` (1.7.10's stack NBT), and item keys by id.

use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

pub fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// NBTTagCompound.getInteger: 0 when absent or not a number.
pub fn get_i(c: &Compound, key: &str) -> i32 {
    match c.get(&java(key)) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Short(v)) => i32::from(*v),
        Some(Tag::Long(v)) => *v as i32,
        _ => 0,
    }
}

pub fn set_i(c: &mut Compound, key: &str, value: i32) {
    c.insert(java(key), Tag::Int(value));
}

/// NBTTagCompound.getByte.
pub fn get_byte(c: &Compound, key: &str) -> i8 {
    match c.get(&java(key)) {
        Some(Tag::Byte(v)) => *v,
        Some(Tag::Int(v)) => *v as i8,
        _ => 0,
    }
}

pub fn set_byte(c: &mut Compound, key: &str, value: i8) {
    c.insert(java(key), Tag::Byte(value));
}

/// NBTTagCompound.getBoolean: a non-zero byte.
pub fn get_b(c: &Compound, key: &str) -> bool {
    match c.get(&java(key)) {
        Some(Tag::Byte(v)) => *v != 0,
        Some(Tag::Int(v)) => *v != 0,
        _ => false,
    }
}

pub fn set_b(c: &mut Compound, key: &str, value: bool) {
    c.insert(java(key), Tag::Byte(i8::from(value)));
}

/// NBTTagCompound.getString: empty when absent.
pub fn get_s(c: &Compound, key: &str) -> String {
    match c.get(&java(key)) {
        Some(Tag::String(s)) => s.to_string().unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn set_s(c: &mut Compound, key: &str, value: &str) {
    c.insert(java(key), Tag::String(java(value)));
}

pub fn has(c: &Compound, key: &str) -> bool {
    c.contains_key(&java(key))
}

pub fn get_c(c: &Compound, key: &str) -> Option<Compound> {
    match c.get(&java(key)) {
        Some(Tag::Compound(v)) => Some(v.clone()),
        _ => None,
    }
}

/// The `minecraft:custom_data` component: where 26.3 keeps what 1.7.10 kept in a stack's NBT tag.
pub struct CustomData;

impl Component for CustomData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// The stack's custom data (`stack.getTagCompound()`), empty when it has none.
pub fn custom_data(stack: &ItemStack) -> Compound {
    stack.get(&CustomData).unwrap_or_default()
}

/// Item keys by id, looked up once (keys stay for the process).
fn item_ids(host: &dyn Host) -> &'static HashMap<String, ItemKey> {
    static IDS: OnceLock<HashMap<String, ItemKey>> = OnceLock::new();
    IDS.get_or_init(|| host.item_keys().into_iter().filter_map(|k| Some((k.id(host)?.to_owned(), k))).collect())
}

pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    item_ids(host).get(id).copied()
}

pub fn id_of(host: &dyn Host, item: ItemKey) -> String {
    item.id(host).unwrap_or_default().to_owned()
}

/// Stack helpers: the same stack with another count, and its item's stack limit.
pub trait StackExt {
    fn with_count(&self, count: u32) -> ItemStack;
    fn max_size(&self, host: &dyn Host) -> u32;
}

impl StackExt for ItemStack {
    fn with_count(&self, count: u32) -> ItemStack {
        let mut s = self.clone();
        let _ = s.set_count(count.max(1));
        s
    }
    fn max_size(&self, host: &dyn Host) -> u32 {
        host.max_stack_size(self.item()).unwrap_or(64)
    }
}

/// A random version-4 UUID string (`UUID.randomUUID().toString()`), from the clock and a counter: unique per
/// process and per world, which is all a backpack's save file name needs.
pub fn random_uuid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut x = (now as u64) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (std::process::id() as u64).rotate_left(32);
    let mut next = || {
        // splitmix64
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let hi = (next() & !0xF000) | 0x4000;
    let lo = (next() & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    format_uuid(((hi as u128) << 64) | lo as u128)
}

pub fn format_uuid(v: u128) -> String {
    let h = format!("{v:032x}");
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// `UUID.fromString` as a check: five hex groups.
pub fn parse_uuid(s: &str) -> Option<u128> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 || parts.iter().any(|p| p.is_empty() || p.len() > 16) {
        return None;
    }
    let lens = [8, 4, 4, 4, 12];
    let mut out: u128 = 0;
    for (p, l) in parts.iter().zip(lens) {
        if p.len() > l {
            return None;
        }
        out = (out << (4 * l)) | u128::from_str_radix(p, 16).ok()?;
    }
    Some(out)
}

/// BackpackUtil.UUIDEquals(String, String): both parse and are the same UUID.
pub fn uuid_equals(a: &str, b: &str) -> bool {
    matches!((parse_uuid(a), parse_uuid(b)), (Some(x), Some(y)) if x == y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_round_trip_and_differ() {
        let a = random_uuid();
        let b = random_uuid();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(format_uuid(parse_uuid(&a).unwrap()), a);
        assert!(uuid_equals(&a, &a.to_uppercase()));
        assert!(!uuid_equals(&a, &b));
        assert!(!uuid_equals("nope", "nope"));
    }
}
