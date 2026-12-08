//! Small helpers: compound reads and writes, items and blocks by name, states, players, directions.

use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

pub(crate) type Pos = [i32; 3];

pub(crate) fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

pub(crate) fn get_i(nbt: &Compound, key: &str, default: i32) -> i32 {
    match nbt.get(&java(key)) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => i32::from(*v),
        Some(Tag::Short(v)) => i32::from(*v),
        Some(Tag::Long(v)) => *v as i32,
        _ => default,
    }
}

pub(crate) fn get_b(nbt: &Compound, key: &str) -> bool {
    get_i(nbt, key, 0) != 0
}

pub(crate) fn get_s(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&java(key)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }
}

pub(crate) fn get_c<'a>(nbt: &'a Compound, key: &str) -> Option<&'a Compound> {
    match nbt.get(&java(key)) {
        Some(Tag::Compound(c)) => Some(c),
        _ => None,
    }
}

pub(crate) fn set_i(nbt: &mut Compound, key: &str, v: i32) {
    nbt.insert(java(key), Tag::Int(v));
}

pub(crate) fn set_b(nbt: &mut Compound, key: &str, v: bool) {
    nbt.insert(java(key), Tag::Byte(i8::from(v)));
}

pub(crate) fn set_s(nbt: &mut Compound, key: &str, v: &str) {
    nbt.insert(java(key), Tag::String(java(v)));
}

pub(crate) fn uuid_tag(id: u128) -> Tag {
    let v = [(id >> 96) as i32, (id >> 64) as i32, (id >> 32) as i32, id as i32];
    Tag::IntArray(v.to_vec().into())
}

pub(crate) fn uuid_of(tag: Option<&Tag>) -> Option<u128> {
    match tag {
        Some(Tag::IntArray(a)) if a.len() == 4 => {
            Some(a.iter().fold(0u128, |acc, v| (acc << 32) | u128::from(*v as u32)))
        }
        _ => None,
    }
}

/// `stack` with `count` (none for 0).
pub(crate) fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    let mut out = stack.clone();
    out.set_count(count).ok()?;
    Some(out)
}

/// `ItemStack.isItemEqual && areItemStackTagsEqual`: the same item with the same components.
pub(crate) fn same(a: &ItemStack, b: &ItemStack) -> bool {
    a.same_item(b) && a.same_components(b)
}

pub(crate) fn block_name(host: &dyn Host, level: LevelRef, pos: Pos) -> String {
    level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default()
}

pub(crate) fn here(host: &dyn Host) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// A state's block id.
pub(crate) fn state_name(host: &dyn Host, state: BlockState) -> String {
    host.block_state_string(state).map(|s| s.split('[').next().unwrap_or("").to_owned()).unwrap_or_default()
}

/// A state's property.
pub(crate) fn state_property(host: &dyn Host, state: BlockState, key: &str) -> Option<String> {
    let s = host.block_state_string(state)?;
    let props = s.split_once('[')?.1.trim_end_matches(']');
    props.split(',').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_owned())
}

/// `player.isSneaking()`.
pub(crate) fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    let entity = player.entity();
    entity.is_shift_key_down(host).unwrap_or(false) || entity.is_crouching(host).unwrap_or(false)
}

pub(crate) fn creative(host: &dyn Host, player: PlayerRef) -> bool {
    player.game_mode(host).is_some_and(|m| m == GameMode::Creative)
}

/// The slot a player's hand holds, as a place.
pub(crate) fn held_place(host: &dyn Host, player: PlayerRef, hand: Hand) -> ItemPlace {
    let slot = match hand {
        Hand::Main => player.selected_slot(host).unwrap_or(0) as i32,
        Hand::Off => -106,
    };
    ItemPlace::PlayerSlot { player: player.uuid(), slot }
}

/// ForgeDirection order: down, up, north, south, west, east.
pub(crate) const FACE_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
pub(crate) const DIRS: [Direction; 6] =
    [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];

pub(crate) fn step(pos: Pos, i: usize) -> Pos {
    let s = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]][i];
    [pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]]
}

pub(crate) fn face_index(name: &str) -> usize {
    FACE_NAMES.iter().position(|n| *n == name).unwrap_or(2)
}

pub(crate) fn face_of_normal(n: [i32; 3]) -> usize {
    (0..6).find(|i| step([0, 0, 0], *i) == n).unwrap_or(2)
}

pub(crate) fn dir_index(d: Direction) -> usize {
    DIRS.iter().position(|x| *x == d).unwrap_or(0)
}

/// A server line for the client to translate, in `colour` (none for the default).
pub(crate) fn tr(key: &str, args: Vec<Text>, colour: Option<&str>) -> Text {
    let t = Text::translate(key, args);
    match colour {
        Some(c) => {
            let mut style = mod_api::text::TextStyle::default();
            style.color = Some(c.to_owned());
            t.with_style(style)
        }
        None => t,
    }
}

pub(crate) fn coloured(text: impl Into<String>, colour: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(colour.to_owned());
    Text::literal(text.into()).with_style(style)
}

pub(crate) fn lang(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(key).unwrap_or_else(|| english.to_owned())
}

/// A compound in the stack's `minecraft:custom_data` component.
pub(crate) fn custom_data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&java("minecraft:custom_data")) {
        Some(Tag::Compound(c)) => Some(c.clone()),
        _ => None,
    }
}

pub(crate) fn set_custom_data(stack: &mut ItemStack, data: Option<Compound>) {
    let mut patch: Compound = stack.components().map(Compound::from).unwrap_or_default();
    match data {
        Some(d) => {
            patch.insert(java("minecraft:custom_data"), Tag::Compound(d));
        }
        None => {
            patch.remove(&java("minecraft:custom_data"));
        }
    }
    let _ = stack.set_components(patch);
}

/// A slot of a screen at `position`.
pub(crate) fn slot_at(position: [f32; 2]) -> ScreenSlot {
    ScreenSlot { position, no_item_icon: None }
}

// ---- Items without a host: the process's item keys and stack limits, learned once a game starts (`learn_items`),
// so code lent only a level view (removal, drops, the client's drawing) can decode stored stacks.

struct ItemTable {
    keys: HashMap<String, ItemKey>,
    ids: HashMap<ItemKey, String>,
    limits: HashMap<ItemKey, i32>,
}

static ITEMS_TABLE: OnceLock<ItemTable> = OnceLock::new();

pub(crate) fn learn_items(host: &dyn Host) {
    ITEMS_TABLE.get_or_init(|| {
        let mut keys = HashMap::new();
        let mut ids = HashMap::new();
        let mut limits = HashMap::new();
        for k in host.item_keys() {
            if let Some(id) = k.id(host) {
                keys.insert(id.to_owned(), k);
                ids.insert(k, id.to_owned());
                limits.insert(k, host.max_stack_size(k).unwrap_or(64).clamp(1, 99) as i32);
            }
        }
        ItemTable { keys, ids, limits }
    });
}

pub(crate) fn key_of(id: &str) -> Option<ItemKey> {
    ITEMS_TABLE.get()?.keys.get(id).copied()
}

pub(crate) fn stack_id(stack: &ItemStack) -> String {
    ITEMS_TABLE.get().and_then(|t| t.ids.get(&stack.item()).cloned()).unwrap_or_default()
}

pub(crate) fn stack_limit(stack: &ItemStack) -> i32 {
    ITEMS_TABLE.get().and_then(|t| t.limits.get(&stack.item()).copied()).unwrap_or(64)
}

pub(crate) fn new_stack(id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(key_of(id)?, count)
}

/// ItemStack::from_nbt without a host.
pub(crate) fn stack_from_nbt(c: &Compound) -> Option<ItemStack> {
    let id = get_s(c, "id")?;
    let count = match c.get(&java("count")) {
        None => 1,
        Some(_) => get_i(c, "count", 1).max(0) as u32,
    };
    let mut stack = ItemStack::new(key_of(&id)?, count)?;
    if let Some(patch) = get_c(c, "components") {
        stack.set_components(patch.clone()).ok()?;
    }
    Some(stack)
}

/// ItemStack::to_nbt without a host.
pub(crate) fn stack_to_nbt(s: &ItemStack) -> Option<Compound> {
    let id = ITEMS_TABLE.get()?.ids.get(&s.item())?.clone();
    let mut c = Compound::new();
    set_s(&mut c, "id", &id);
    set_i(&mut c, "count", s.count() as i32);
    let mut patch = s.components().map(|p| p.as_nbt().clone()).unwrap_or_default();
    if let Some(d) = s.damage_component() {
        patch.insert(java("minecraft:damage"), Tag::Int(d as i32));
    }
    if !patch.is_empty() {
        c.insert(java("components"), Tag::Compound(patch));
    }
    Some(c)
}
