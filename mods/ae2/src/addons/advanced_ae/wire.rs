//! The ids and formats AdvancedAE's lanes share (slice 1's Reaction Chamber; slice 3's providers, pattern, encoder).

use crate::api::AeKey;
use crate::api::storage::{key_from_string, key_to_string};
use mod_api::{Compound, Direction, ItemStack, JavaString, Tag};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex};

pub(crate) const REACTION_CHAMBER_MENU: &str = "advanced_ae:reaction_chamber";
/// Recipe type and serializer.
pub(crate) const REACTION: &str = "advanced_ae:reaction";
/// Server to client payload (fluid ids).
pub(crate) const NET_RC: &str = "advanced_ae:reaction_chamber";

pub(crate) const INPUTS: Range<usize> = 0..9;
pub(crate) const OUTPUT: usize = 9;
pub(crate) const CARDS: Range<usize> = 10..14;
pub(crate) const SLOTS: usize = 14;

/// Upstream's GenericStackInv indices: tank 0 is the output, tank 1 the input.
pub(crate) const TANK_OUT: usize = 0;
pub(crate) const TANK_IN: usize = 1;
pub(crate) const TANK_MB: i32 = 16_000;
pub(crate) const MAX_STEPS: i32 = 200;

pub(crate) const D_PROGRESS: usize = 0;
pub(crate) const D_MAX: usize = 1;
/// Bit 0 auto-export, bit 1 insufficient power, bit 2 working.
pub(crate) const D_FLAGS: usize = 2;
pub(crate) const D_IN_MB: usize = 3;
pub(crate) const D_OUT_MB: usize = 4;
/// Allowed outputs, bit i for `RELATIVE[i]`.
pub(crate) const D_SIDES: usize = 5;
pub(crate) const DATA_SLOTS: usize = 6;

pub(crate) const BTN_FLUSH_IN: i32 = 1;
pub(crate) const BTN_FLUSH_OUT: i32 = 2;
pub(crate) const BTN_AUTO_EXPORT: i32 = 3;
/// A click on the input tank with the carried item.
pub(crate) const BTN_TANK_IN: i32 = 4;
/// A click on the output tank with the carried item.
pub(crate) const BTN_TANK_OUT: i32 = 5;
pub(crate) const BTN_CLEAR_SIDES: i32 = 6;
/// `BTN_SIDE + i` toggles `RELATIVE[i]`.
pub(crate) const BTN_SIDE: i32 = 16;

/// AE2's RelativeSide in declaration order (EnumSet order, which auto-export walks).
pub(crate) const RELATIVE: [&str; 6] = ["FRONT", "BACK", "TOP", "BOTTOM", "LEFT", "RIGHT"];

const NONE: &str = "-";

/// The tanks' fluid ids for the open screen: `"<in id or ->\n<out id or ->"`.
pub(crate) fn encode_tanks(input: Option<&str>, output: Option<&str>) -> String {
    format!("{}\n{}", input.unwrap_or(NONE), output.unwrap_or(NONE))
}

pub(crate) fn decode_tanks(s: &str) -> Option<(Option<String>, Option<String>)> {
    let (input, output) = s.split_once('\n')?;
    let fluid = |id: &str| (id != NONE && !id.is_empty()).then(|| id.to_owned());
    Some((fluid(input), fluid(output)))
}

/// Sends `encode_tanks` to `player` on `NET_RC`.
pub(crate) fn send_tanks(host: &mut dyn mod_api::ServerHost, player: u128, input: Option<&str>, output: Option<&str>) {
    if let Some(target) = host.player(player) {
        let bytes = encode_tanks(input, output).into_bytes();
        let _ = target.send_payload(host, &mod_api::PayloadId(NET_RC.to_owned()), mod_api::PayloadBytes(bytes));
    }
}

// ---- Slice 3 (the allows go once the aae3 lanes use these)

pub(crate) const SMALL_PROVIDER: &str = super::ADV_PATTERN_PROVIDER_BLOCK;
pub(crate) const PROVIDER: &str = super::ADV_EX_PATTERN_PROVIDER_BLOCK;
pub(crate) const SMALL_PROVIDER_PART: &str = super::ADV_PATTERN_PROVIDER_PART;
pub(crate) const PROVIDER_UPGRADE: &str = super::ADV_PATTERN_PROVIDER_UPGRADE;
pub(crate) const CAPACITY_UPGRADE: &str = super::ADV_PATTERN_PROVIDER_CAPACITY_UPGRADE;
pub(crate) const ADV_PATTERN: &str = super::ADV_PROCESSING_PATTERN;
pub(crate) const ENCODER: &str = super::ADV_PATTERN_ENCODER;
pub(crate) const SMALL_PROVIDER_MENU: &str = "advanced_ae:small_adv_pattern_provider";
pub(crate) const PROVIDER_MENU: &str = "advanced_ae:adv_pattern_provider";
pub(crate) const PART_MENU: &str = "advanced_ae:small_adv_pattern_provider_part";
pub(crate) const ENCODER_MENU: &str = "advanced_ae:adv_pattern_encoder";
/// Provider menus' Filtered Import data slot.
pub(crate) const D_FILTERED: usize = 4;
/// Encoder menu slots.
pub(crate) const ENC_IN: usize = 0;
pub(crate) const ENC_OUT: usize = 1;

/// The encoder's button columns, in upstream's order: no face, N, E, S, W, U, D.
pub(crate) const ENC_COLS: [Option<Direction>; 7] = [
    None,
    Some(Direction::North),
    Some(Direction::East),
    Some(Direction::South),
    Some(Direction::West),
    Some(Direction::Up),
    Some(Direction::Down),
];
/// AE2's processing inputs: the most rows a pattern has.
const ENC_ROWS: usize = 81;

/// The encoder button of `row` and `col` (an index of `ENC_COLS`).
pub(crate) fn enc_button(row: usize, col: usize) -> i32 {
    (row * ENC_COLS.len() + col) as i32
}

pub(crate) fn enc_decode(id: i32) -> Option<(usize, usize)> {
    let id = usize::try_from(id).ok().filter(|id| *id < ENC_ROWS * ENC_COLS.len())?;
    Some((id / ENC_COLS.len(), id % ENC_COLS.len()))
}

/// Custom data list of `{key: String, dir: Int}` in row order; `dir` -1 (no face) or Direction.get3DDataValue.
pub(crate) const DIRS_KEY: &str = "advanced_ae:dirs";
const CUSTOM_DATA: &str = "minecraft:custom_data";

type Faces = Vec<(AeKey, Option<Direction>)>;

fn compound_of<'a>(parent: &'a Compound, key: &str) -> Option<&'a Compound> {
    match parent.get(&JavaString::from(key))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

fn dirs_in(data: &Compound) -> Faces {
    let Some(Tag::List(list)) = data.get(&JavaString::from(DIRS_KEY)) else { return Vec::new() };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else { return None };
            let Some(Tag::String(key)) = c.get(&JavaString::from("key")) else { return None };
            let face = match c.get(&JavaString::from("dir")) {
                Some(Tag::Int(d)) => usize::try_from(*d).ok().and_then(|d| Direction::ALL.get(d).copied()),
                _ => None,
            };
            Some((key_from_string(&key.to_string_lossy())?, face))
        })
        .collect()
}

fn put_dirs(data: &mut Compound, dirs: &[(AeKey, Option<Direction>)]) {
    let list = dirs
        .iter()
        .map(|(key, face)| {
            let mut c = Compound::new();
            c.insert(JavaString::from("key"), Tag::String(JavaString::from(key_to_string(key).as_str())));
            c.insert(JavaString::from("dir"), Tag::Int(face.map_or(-1, |f| f as i32)));
            Tag::Compound(c)
        })
        .collect();
    data.insert(JavaString::from(DIRS_KEY), Tag::List(list));
}

pub(crate) fn read_dirs(stack: &ItemStack) -> Faces {
    stack.components().and_then(|c| compound_of(c.as_nbt(), CUSTOM_DATA)).map(dirs_in).unwrap_or_default()
}

pub(crate) fn write_dirs(stack: &mut ItemStack, dirs: &[(AeKey, Option<Direction>)]) {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut data = compound_of(&patch, CUSTOM_DATA).cloned().unwrap_or_default();
    put_dirs(&mut data, dirs);
    patch.insert(JavaString::from(CUSTOM_DATA), Tag::Compound(data));
    let _ = stack.set_components(patch);
}

/// The faces in an item key's components (the hex of the item's component patch).
fn dirs_in_components(components: &str) -> Faces {
    let bytes: Option<Vec<u8>> =
        (0..components.len()).step_by(2).map(|i| u8::from_str_radix(components.get(i..i + 2)?, 16).ok()).collect();
    let Some((Tag::Compound(patch), _)) = bytes.and_then(|b| Tag::from_network_bytes(&b, None).ok()) else { return Vec::new() };
    compound_of(&patch, CUSTOM_DATA).map(dirs_in).unwrap_or_default()
}

/// `read_dirs` of a pattern's key, for the push, which has no Host; cached by the components string.
pub(crate) fn dirs_of_key(definition: &AeKey) -> Arc<Faces> {
    static CACHE: LazyLock<Mutex<HashMap<String, Arc<Faces>>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(faces) = cache.get(definition.components()) {
        return faces.clone();
    }
    let faces = Arc::new(dirs_in_components(definition.components()));
    cache.insert(definition.components().to_owned(), faces.clone());
    faces
}

/// The encoder's rows: the pattern's distinct input keys in order, each with its face.
pub(crate) fn rows(stack: &ItemStack) -> Faces {
    let Some((inputs, _)) = crate::api::hosts::pattern_lists(stack) else { return Vec::new() };
    let dirs = read_dirs(stack);
    inputs
        .into_iter()
        .map(|(key, _)| {
            let face = dirs.iter().find(|(k, _)| *k == key).and_then(|(_, f)| *f);
            (key, face)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces() -> Faces {
        let item = |id: &str| AeKey::item(id, "", 0, 0);
        let mut out: Faces = Direction::ALL.iter().enumerate().map(|(i, d)| (item(&format!("test:face{i}")), Some(*d))).collect();
        out.push((item("test:none"), None));
        out.push((AeKey::fluid("minecraft:water", ""), Some(Direction::Up)));
        out
    }

    #[test]
    fn faces_round_trip_through_custom_data() {
        let mut data = Compound::new();
        put_dirs(&mut data, &faces());
        assert_eq!(dirs_in(&data), faces());
        let Some(Tag::List(list)) = data.get(&JavaString::from(DIRS_KEY)) else { panic!("a list") };
        let dir = |i: usize| match &list[i] {
            Tag::Compound(c) => c.get(&JavaString::from("dir")).cloned(),
            _ => None,
        };
        assert_eq!((dir(0), dir(5), dir(6)), (Some(Tag::Int(0)), Some(Tag::Int(5)), Some(Tag::Int(-1))));
    }

    #[test]
    fn a_pattern_key_gives_the_same_faces() {
        let mut data = Compound::new();
        put_dirs(&mut data, &faces());
        let mut patch = Compound::new();
        patch.insert(JavaString::from(CUSTOM_DATA), Tag::Compound(data));
        let hex: String = Tag::Compound(patch).to_network_bytes().expect("encodes").iter().map(|b| format!("{b:02x}")).collect();
        let key = AeKey::item(ADV_PATTERN, &hex, 0, 0);
        assert_eq!(*dirs_of_key(&key), faces());
        assert!(Arc::ptr_eq(&dirs_of_key(&key), &dirs_of_key(&key)));
        assert!(dirs_of_key(&AeKey::item(ADV_PATTERN, "", 0, 0)).is_empty());
    }

    #[test]
    fn encoder_buttons_round_trip_and_menus_are_distinct() {
        for row in 0..ENC_ROWS {
            for col in 0..ENC_COLS.len() {
                assert_eq!(enc_decode(enc_button(row, col)), Some((row, col)));
            }
        }
        assert_eq!(enc_decode(-1), None);
        assert_eq!(enc_decode(enc_button(ENC_ROWS, 0)), None);
        let menus = [SMALL_PROVIDER_MENU, PROVIDER_MENU, PART_MENU, ENCODER_MENU, REACTION_CHAMBER_MENU];
        assert_eq!(menus.iter().collect::<std::collections::HashSet<_>>().len(), menus.len());
    }

    #[test]
    fn tanks_round_trip() {
        for (i, o) in [(Some("minecraft:water"), Some("minecraft:lava")), (None, Some("a:b")), (Some("a:b"), None), (None, None)] {
            let decoded = decode_tanks(&encode_tanks(i, o)).expect("decodes");
            assert_eq!(decoded, (i.map(str::to_owned), o.map(str::to_owned)));
        }
        assert_eq!(decode_tanks("no newline"), None);
    }

    #[test]
    fn slot_ranges_are_disjoint_and_cover_the_container() {
        assert_eq!(INPUTS.end, OUTPUT);
        assert_eq!(OUTPUT + 1, CARDS.start);
        assert_eq!(CARDS.end, SLOTS);
        let covered: Vec<usize> = INPUTS.chain(std::iter::once(OUTPUT)).chain(CARDS).collect();
        assert_eq!(covered, (0..SLOTS).collect::<Vec<_>>());
    }

    #[test]
    fn data_slots_and_buttons_fit() {
        let data = [D_PROGRESS, D_MAX, D_FLAGS, D_IN_MB, D_OUT_MB, D_SIDES];
        assert_eq!(data.iter().copied().collect::<std::collections::HashSet<_>>().len(), DATA_SLOTS);
        assert!(data.iter().all(|d| *d < DATA_SLOTS));
        assert!(BTN_SIDE + (RELATIVE.len() as i32) - 1 < 32);
        let buttons = [BTN_FLUSH_IN, BTN_FLUSH_OUT, BTN_AUTO_EXPORT, BTN_TANK_IN, BTN_TANK_OUT, BTN_CLEAR_SIDES];
        assert!(buttons.iter().all(|b| *b < BTN_SIDE));
        assert_eq!(buttons.iter().copied().collect::<std::collections::HashSet<_>>().len(), buttons.len());
        assert_ne!(TANK_IN, TANK_OUT);
    }
}
