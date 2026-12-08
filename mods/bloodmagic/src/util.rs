//! Small helpers: typed reads and writes of a compound (Java's `getInt`, `getBoolean`... with their 0 defaults), the
//! stack's `minecraft:custom_data` (1.20.1's stack NBT), item keys by id, and a little random source.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub type Pos = [i32; 3];

/// Updates server-side motion and queues the packet for trackers and the player's own client.
pub fn set_synced_delta_movement(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    movement: [f64; 3],
) -> Result<(), MoveWriteError> {
    entity.set_delta_movement(host, movement)?;
    entity.sync_velocity(host)
}

pub fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// CompoundTag.getInt: 0 when absent or not a number.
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

/// CompoundTag.getBoolean: a non-zero byte.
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

/// CompoundTag.getFloat.
pub fn get_f32(c: &Compound, key: &str) -> f32 {
    match c.get(&java(key)) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        Some(Tag::Int(v)) => *v as f32,
        _ => 0.0,
    }
}

pub fn set_f32(c: &mut Compound, key: &str, value: f32) {
    c.insert(java(key), Tag::Float(value.to_bits()));
}

/// CompoundTag.getDouble.
pub fn get_d(c: &Compound, key: &str) -> f64 {
    match c.get(&java(key)) {
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        Some(Tag::Float(bits)) => f64::from(f32::from_bits(*bits)),
        Some(Tag::Int(v)) => f64::from(*v),
        _ => 0.0,
    }
}

pub fn set_d(c: &mut Compound, key: &str, value: f64) {
    c.insert(java(key), Tag::Double(value.to_bits()));
}

/// CompoundTag.getString: empty when absent.
pub fn get_s(c: &Compound, key: &str) -> String {
    match c.get(&java(key)) {
        Some(Tag::String(s)) => s.to_string().unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn set_s(c: &mut Compound, key: &str, value: &str) {
    c.insert(java(key), Tag::String(java(value)));
}

pub fn get_c(c: &Compound, key: &str) -> Option<Compound> {
    match c.get(&java(key)) {
        Some(Tag::Compound(v)) => Some(v.clone()),
        _ => None,
    }
}

/// The `minecraft:custom_data` component: where 26.3 keeps what 1.20.1 kept in a stack's NBT tag.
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

/// The stack's custom data (`stack.getTag()`), empty when it has none.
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

/// The block's id at `pos`, or none where nothing is loaded.
pub fn block_id(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<String> {
    level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned))
}

pub fn offset(pos: Pos, by: Pos) -> Pos {
    [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]]
}

pub fn relative(pos: Pos, face: BlockFace) -> Pos {
    let d = match face {
        BlockFace::Down => [0, -1, 0],
        BlockFace::Up => [0, 1, 0],
        BlockFace::North => [0, 0, -1],
        BlockFace::South => [0, 0, 1],
        BlockFace::West => [-1, 0, 0],
        BlockFace::East => [1, 0, 0],
        _ => [0, 0, 0],
    };
    offset(pos, d)
}

pub fn face_dir(face: BlockFace) -> Direction {
    match face {
        BlockFace::Down => Direction::Down,
        BlockFace::Up => Direction::Up,
        BlockFace::North => Direction::North,
        BlockFace::South => Direction::South,
        BlockFace::West => Direction::West,
        _ => Direction::East,
    }
}

/// A java.util.Random-like source for the few draws the mod makes itself (a sound's pitch, Green Grove's 1 in 50):
/// the LCG Java's Random uses, seeded once from the clock.
/// Random.nextDouble.
pub fn next_double() -> f64 {
    let hi = i64::from(next_bits(26));
    let lo = i64::from(next_bits(27));
    ((hi << 27) + lo) as f64 * (1.0 / (1u64 << 53) as f64)
}

pub fn next_float() -> f32 {
    (next_bits(24) as f32) / ((1 << 24) as f32)
}

pub fn next_int(bound: i32) -> i32 {
    // Random.nextInt(bound), for a positive bound.
    if bound.isolate_lowest_one() == bound {
        return ((i64::from(bound) * i64::from(next_bits(31))) >> 31) as i32;
    }
    loop {
        let bits = next_bits(31);
        let val = bits % bound;
        if bits - val + (bound - 1) >= 0 {
            return val;
        }
    }
}

fn next_bits(bits: u32) -> i32 {
    static SEED: Mutex<Option<i64>> = Mutex::new(None);
    let mut guard = SEED.lock().unwrap_or_else(|e| e.into_inner());
    let seed = guard.get_or_insert_with(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        ((now as i64) ^ 0x5DEE_CE66D) & ((1 << 48) - 1)
    });
    *seed = (seed.wrapping_mul(0x5DEE_CE66D).wrapping_add(0xB)) & ((1 << 48) - 1);
    (*seed >> (48 - bits)) as i32
}

/// Roman numerals for the altar's tier (NumeralHelper.toRoman), I to X is all the mod needs.
pub fn roman(n: i32) -> String {
    let table = [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut n = n;
    let mut out = String::new();
    for (value, s) in table {
        while n >= value {
            out.push_str(s);
            n -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roman_numerals() {
        assert_eq!(roman(1), "I");
        assert_eq!(roman(4), "IV");
        assert_eq!(roman(6), "VI");
    }

    #[test]
    fn random_ints_stay_in_bounds() {
        for _ in 0..1000 {
            let n = next_int(50);
            assert!((0..50).contains(&n));
            let f = next_float();
            assert!((0.0..1.0).contains(&f));
        }
    }

    #[test]
    fn compound_reads_default_to_zero() {
        let mut c = Compound::new();
        assert_eq!(get_i(&c, "x"), 0);
        assert!(!get_b(&c, "x"));
        set_f32(&mut c, "f", 0.85);
        assert_eq!(get_f32(&c, "f"), 0.85);
    }
}
