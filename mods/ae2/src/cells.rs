//! Storage cells (AE2's `BasicStorageCell`, `BasicCellInventory`): what a cell holds rides on the cell item itself, in
//! its `minecraft:custom_data` component, so it survives breaking the drive, dropping the cell or trading it.
//!
//! The layout is the upstream port's (`ae2-horizon/mixins/ae2/me.rs`, "Cells"): `ae2:cell` holds the keys (`k`, one
//! string each) and amounts (`a`, a long array); `ae2:cell_id`/`ae2:cell_ver` name the cell and the version of its
//! contents (a drive keeps a mounted cell while its id and version are the ones it wrote); `ae2:cell_status` is what
//! the drive's light shows. `ae2:config`, `ae2:upgrades` and `ae2:fuzzy` are the cell workbench's (partition, cards).
//! On the fork the item's components are read and written through `ItemStack::components`/`set_components`.

use crate::core::{AeKey, BasicCellInventory, CellContents, CellState, CellType, CellUpgrades, FuzzyMode, KeyType, StorageTier};
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

pub(crate) const CUSTOM_DATA: &str = "minecraft:custom_data";
pub(crate) const CELL_KEY: &str = "ae2:cell";

// ---- Items by id (keys stay for the process)

pub(crate) struct ItemIds {
    pub(crate) by_id: HashMap<String, ItemKey>,
    pub(crate) by_key: HashMap<ItemKey, String>,
}

static IDS: OnceLock<ItemIds> = OnceLock::new();

/// The item ids, read once from the host (any hook with a host calls this before the maps are needed).
pub(crate) fn ids(host: &dyn Host) -> &'static ItemIds {
    let ids = IDS.get_or_init(|| {
        let keys = host.item_keys();
        let by_id: HashMap<String, ItemKey> = keys.into_iter().filter_map(|k| Some((k.id(host)?.to_owned(), k))).collect();
        let by_key = by_id.iter().map(|(i, k)| (*k, i.clone())).collect();
        ItemIds { by_id, by_key }
    });
    if BUCKETS.get().is_none() && !ids.by_id.is_empty() {
        read_buckets(host, ids);
    }
    ids
}

/// An item's id ("" before the maps are made: only `menu_slot_rules`, which has no host, can see that).
pub(crate) fn key_id(k: ItemKey) -> &'static str {
    IDS.get().and_then(|i| i.by_key.get(&k)).map_or("", String::as_str)
}

pub(crate) fn sid(s: &ItemStack) -> &'static str {
    key_id(s.item())
}

pub(crate) fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    ids(host).by_id.get(id).copied()
}

pub(crate) fn new_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

/// The item's stack limit (`getMaxStackSize`).
pub(crate) fn max_stack(host: &dyn Host, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64).max(1)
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

// ---- Keys and stacks

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The stack's component patch, damage included (so a fresh tool and one repaired to 0 stay two keys, as two
/// ItemStacks are), as network NBT in hex; "" for a plain stack.
pub(crate) fn components_hex(stack: &ItemStack) -> String {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if let Some(d) = stack.damage_component() {
        patch.insert(java("minecraft:damage"), Tag::Int(d as i32));
    }
    if patch.is_empty() {
        return String::new();
    }
    Tag::Compound(patch).to_network_bytes().map(|b| hex(&b)).unwrap_or_default()
}

/// AE2's key of a stack (`AEItemKey.of`): its id, damage, maximum damage and other components.
pub(crate) fn key_of(host: &dyn Host, stack: &ItemStack) -> AeKey {
    let max = host.max_damage(stack.item()).unwrap_or(0) as i32;
    AeKey::item(sid(stack), &components_hex(stack), stack.damage() as i32, max)
}

/// `count` of a key's item (none for a fluid or an unknown item).
pub(crate) fn stack_of(host: &dyn Host, key: &AeKey, count: u32) -> Option<ItemStack> {
    stack_with(item_key(host, key.id())?, key, count)
}

/// `stack_of` for a hook with no host: the item ids are read once, by any earlier hook that had one.
pub(crate) fn known_stack_of(key: &AeKey, count: u32) -> Option<ItemStack> {
    stack_with(*IDS.get()?.by_id.get(key.id())?, key, count)
}

fn stack_with(item: ItemKey, key: &AeKey, count: u32) -> Option<ItemStack> {
    if key.key_type() != KeyType::Items {
        return None;
    }
    let mut stack = ItemStack::new(item, count)?;
    if !key.components().is_empty()
        && let Some((Tag::Compound(patch), _)) = unhex(key.components()).and_then(|b| Tag::from_network_bytes(&b, None).ok())
    {
        let _ = stack.set_components(patch);
    }
    Some(stack)
}

/// A key as one string, saved on cells and sent to terminals: `id|damage|max|components`, fluids `~id|0|0|comps`, registered `^type^id|0|0|data`.
pub(crate) fn key_to_string(key: &AeKey) -> String {
    match key.key_type() {
        KeyType::Items => format!("{}|{}|{}|{}", key.id(), key.fuzzy_search_value(), key.fuzzy_search_max_value(), key.components()),
        KeyType::Fluids => format!("~{}|{}|{}|{}", key.id(), key.fuzzy_search_value(), key.fuzzy_search_max_value(), key.components()),
        kind => format!("^{}^{}|0|0|{}", kind.id(), key.id(), key.components()),
    }
}

pub(crate) fn key_from_string(s: &str) -> Option<AeKey> {
    if let Some(rest) = s.strip_prefix('^') {
        let (type_id, body) = rest.split_once('^')?;
        let kind = KeyType::from_id(type_id)?;
        if kind.index() < 2 {
            return None;
        }
        let mut parts = body.splitn(4, '|');
        let id = parts.next()?;
        return Some(AeKey::of(kind, id, parts.nth(2).unwrap_or("")));
    }
    if let Some(fluid) = s.strip_prefix('~') {
        let mut parts = fluid.splitn(4, '|');
        let id = parts.next()?;
        return Some(AeKey::fluid(id, parts.nth(2).unwrap_or("")));
    }
    let mut parts = s.splitn(4, '|');
    let id = parts.next()?;
    let damage = parts.next()?.parse().ok()?;
    let max = parts.next()?.parse().ok()?;
    Some(AeKey::item(id, parts.next().unwrap_or(""), damage, max))
}

/// The game's buckets both ways (`Fluid.getBucket`, `BucketItem.content`), read once from the host with the item ids.
struct Buckets {
    of_fluid: HashMap<String, String>,
    fluid_of: HashMap<String, String>,
}

static BUCKETS: OnceLock<Buckets> = OnceLock::new();

/// Reads the game's bucket tables (`ids` calls it): every item that is a filled bucket, and its fluid's bucket.
fn read_buckets(host: &dyn Host, ids: &ItemIds) {
    BUCKETS.get_or_init(|| {
        let states = host.block_states();
        let (mut of_fluid, mut fluid_of) = (HashMap::new(), HashMap::new());
        for (id, key) in &ids.by_id {
            let Some(fluid) = key.bucket_fluid(&states) else { continue };
            // No key-to-name read is public: the fluid's name is the candidate the game resolves to that key
            // (vanilla's two, then the bucket's id less `_bucket`, as a world fluid's generated bucket is named).
            let base = id.strip_suffix("_bucket").unwrap_or(id);
            let candidates = ["minecraft:water", "minecraft:lava", base];
            let Some(name) = candidates.into_iter().find(|c| host.fluid_key(c) == Some(fluid)).map(str::to_owned) else { continue };
            if let Some(b) = fluid.bucket(&states).and_then(|b| ids.by_key.get(&b)) {
                of_fluid.insert(name.clone(), b.clone());
            }
            fluid_of.insert(id.clone(), name);
        }
        Buckets { of_fluid, fluid_of }
    });
}

/// The bucket a fluid goes in and out of a terminal with (`Fluid.getBucket`); "" for a fluid with none. Without the
/// game's tables (unit tests), vanilla's buckets and a mod fluid's generated `<id>_bucket`.
pub(crate) fn fluid_bucket(fluid: &str) -> String {
    if let Some(b) = BUCKETS.get() {
        return b.of_fluid.get(fluid).cloned().unwrap_or_default();
    }
    match fluid {
        "minecraft:water" => "minecraft:water_bucket".to_owned(),
        "minecraft:lava" => "minecraft:lava_bucket".to_owned(),
        f => format!("{f}_bucket"),
    }
}

/// The fluid a filled bucket holds (`BucketItem.content`); none for the empty bucket, milk and anything else.
pub(crate) fn bucket_fluid(item: &str) -> Option<String> {
    if let Some(b) = BUCKETS.get() {
        return b.fluid_of.get(item).cloned();
    }
    match item {
        "minecraft:water_bucket" => Some("minecraft:water".to_owned()),
        "minecraft:lava_bucket" => Some("minecraft:lava".to_owned()),
        "minecraft:bucket" | "minecraft:milk_bucket" | "minecraft:powder_snow_bucket" => None,
        i if i.ends_with("_bucket") && !i.starts_with("minecraft:") => Some(i.trim_end_matches("_bucket").to_owned()),
        _ => None,
    }
}

// ---- Cell types

/// `BasicStorageCell`'s types: the item and fluid cells, 1k to 256k.
pub(crate) fn cell_type(item: &str) -> Option<CellType> {
    // [tools] The matter cannon and colour applicator are cells too (`tool_cells`).
    if let Some(t) = crate::tool_cells::cell_type(item) {
        return Some(t);
    }
    let name = item.strip_prefix("ae2:")?;
    let (size, fluid) = match name.strip_prefix("item_storage_cell_") {
        Some(s) => (s, false),
        None => (name.strip_prefix("fluid_storage_cell_")?, true),
    };
    let tier = StorageTier::ALL.into_iter().find(|t| t.name_prefix == size)?;
    Some(if fluid { CellType::fluid_cell(tier) } else { CellType::item_cell(tier) })
}

/// Whether an item goes in a drive or a chest (`StorageCells.isCellHandled`): a storage cell or a creative cell.
pub(crate) fn is_cell_item(item: &str) -> bool {
    cell_type(item).is_some()
        || matches!(item, "ae2:creative_item_cell" | "ae2:creative_fluid_cell")
        || crate::api::hosts::is_addon_cell(item)
}

// ---- What the item carries

pub(crate) fn custom_data(stack: &ItemStack) -> Option<&Compound> {
    match stack.components()?.as_nbt().get(&java(CUSTOM_DATA))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// `stack`'s custom data changed by `f` (an empty compound removes the component).
pub(crate) fn edit_custom_data(stack: &mut ItemStack, f: impl FnOnce(&mut Compound)) {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut data = match patch.remove(&java(CUSTOM_DATA)) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    f(&mut data);
    if !data.is_empty() {
        patch.insert(java(CUSTOM_DATA), Tag::Compound(data));
    }
    let _ = stack.set_components(patch);
}

/// A component by its full id, its value its raw tag (the editor's descriptor for an override as saved).
struct RawComponent(String);

impl Component for RawComponent {
    type Value = Tag;
    fn id(&self) -> &str {
        &self.0
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// An edit of a held stack, made on an owned copy as the port's code makes it: Sunrise main's `ItemPlace::edit` lends
/// a component editor, so the copy's changed overrides are staged on it (one no longer there inherits again). The item
/// and count stay as they are (a change to either is refused, as the copying edit refused it). False, nothing staged,
/// when the stack could not be copied or `f` changed its item or count.
pub(crate) fn stage_stack_edit(ed: &mut ItemComponentEditor<'_>, f: impl FnOnce(&mut ItemStack)) -> bool {
    let Some(before) = ed.original().project() else { return false };
    let mut after = before.clone();
    f(&mut after);
    if after.item() != before.item() || after.count() != before.count() {
        return false;
    }
    let old = before.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let new = after.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if old == new {
        return true;
    }
    for k in old.keys() {
        if !new.contains_key(k) {
            ed.remove(&RawComponent(k.to_string_lossy().trim_start_matches('!').to_owned()));
        }
    }
    let mut changed = Compound::new();
    for (k, v) in new.iter() {
        if old.get(k) != Some(v) {
            changed.insert(k.clone(), v.clone());
        }
    }
    ed.apply_components(&changed).is_ok()
}

/// `place`'s stack edited as an owned copy in `tx` (`stage_stack_edit`): Err, for the caller to roll back, when it
/// was not edited.
pub(crate) fn edit_stack(place: &ItemPlace, host: &mut dyn ServerHost, tx: &TransactionContext, f: impl FnOnce(&mut ItemStack)) -> Result<(), ()> {
    let mut ok = false;
    place.edit(host, tx, |ed| ok = stage_stack_edit(ed, f)).map_err(|_| ())?;
    if ok { Ok(()) } else { Err(()) }
}

/// A cell's id and version as written on it (none on a cell no network has stored in yet).
pub(crate) fn cell_id(stack: &ItemStack) -> Option<(i64, i64)> {
    let data = custom_data(stack)?;
    match (data.get(&java("ae2:cell_id")), data.get(&java("ae2:cell_ver"))) {
        (Some(Tag::Long(id)), Some(Tag::Long(ver))) => Some((*id, *ver)),
        _ => None,
    }
}

pub(crate) fn set_cell_id(stack: &mut ItemStack, id: i64, ver: i64, status: i64) {
    edit_custom_data(stack, |d| {
        d.insert(java("ae2:cell_id"), Tag::Long(id));
        d.insert(java("ae2:cell_ver"), Tag::Long(ver));
        d.insert(java("ae2:cell_status"), Tag::Long(status));
    });
}

pub(crate) fn read_cell(stack: &ItemStack) -> CellContents {
    let mut out = CellContents::default();
    let Some(Tag::Compound(cell)) = custom_data(stack).and_then(|d| d.get(&java(CELL_KEY))) else { return out };
    if let (Some(Tag::List(keys)), Some(Tag::LongArray(amts))) = (cell.get(&java("k")), cell.get(&java("a"))) {
        for (k, a) in keys.iter().zip(amts) {
            if let Tag::String(js) = k
                && let Some(key) = key_from_string(&js.to_string_lossy())
            {
                out.keys.push(key);
                out.amounts.push(*a);
                out.item_count += *a;
            }
        }
    }
    out
}

/// What a cell holds now, written on it.
pub(crate) fn write_cell(stack: &mut ItemStack, contents: &CellContents) {
    edit_custom_data(stack, |d| {
        if contents.keys.is_empty() {
            d.remove(&java(CELL_KEY));
        } else {
            let mut cell = Compound::new();
            cell.insert(java("k"), Tag::List(contents.keys.iter().map(|k| Tag::String(java(&key_to_string(k)))).collect()));
            cell.insert(java("a"), Tag::LongArray(contents.amounts.clone()));
            d.insert(java(CELL_KEY), Tag::Compound(cell));
        }
    });
}

/// The cell's partition (the cell workbench's config).
pub(crate) fn cell_config(stack: &ItemStack) -> Vec<AeKey> {
    match custom_data(stack).and_then(|d| d.get(&java("ae2:config"))) {
        Some(Tag::List(keys)) => keys
            .iter()
            .filter_map(|k| match k {
                Tag::String(s) => key_from_string(&s.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The item's upgrade cards, slot by slot as saved: "" for an empty slot between cards (Java's upgrade inventory keeps
/// a card in its slot), none past the last card.
pub(crate) fn card_slots(stack: &ItemStack) -> Vec<String> {
    match custom_data(stack).and_then(|d| d.get(&java("ae2:upgrades"))) {
        Some(Tag::List(cards)) => cards.iter().filter_map(|t| if let Tag::String(s) = t { Some(s.to_string_lossy()) } else { None }).collect(),
        _ => Vec::new(),
    }
}

/// The item's upgrade cards (the empty slots between them left out).
pub(crate) fn cell_cards(stack: &ItemStack) -> Vec<String> {
    card_slots(stack).into_iter().filter(|c| !c.is_empty()).collect()
}

/// Cards slot by slot for saving: an empty slot "", the empty slots after the last card dropped.
pub(crate) fn cards_to_save(slots: &[Option<String>]) -> Vec<String> {
    let last = slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
    slots[..last].iter().map(|c| c.clone().unwrap_or_default()).collect()
}

pub(crate) fn cell_upgrades(stack: &ItemStack) -> CellUpgrades {
    let cards = cell_cards(stack);
    let has = |c: &str| cards.iter().any(|x| x == c);
    CellUpgrades {
        inverter: has("ae2:inverter_card"),
        fuzzy: has("ae2:fuzzy_card"),
        equal_distribution: has("ae2:equal_distribution_card"),
        void: has("ae2:void_card"),
    }
}

pub(crate) fn cell_fuzzy(stack: &ItemStack) -> FuzzyMode {
    match custom_data(stack).and_then(|d| d.get(&java("ae2:fuzzy"))) {
        Some(Tag::String(s)) => FuzzyMode::from_saved(&s.to_string_lossy()),
        _ => FuzzyMode::IgnoreAll,
    }
}

/// The cell's inventory as saved on it.
pub(crate) fn cell_inventory(stack: &ItemStack, cell: CellType) -> BasicCellInventory {
    let mut inv = BasicCellInventory::new(cell, &cell_config(stack), cell_fuzzy(stack), cell_upgrades(stack), &read_cell(stack));
    // StorageCells.isCellHandled / canFitInsideCell: a storage cell with something in it doesn't go in another.
    // [tools] The matter cannon and colour applicator keep out what they can't use (`isBlackListed`).
    let tool = sid(stack);
    if crate::tool_cells::cell_type(tool).is_some() {
        inv.accepts = Some(Box::new(move |k: &AeKey| k.key_type() == KeyType::Items && crate::tool_cells::accepts(tool, k.id()) && !is_filled_cell_key(k)));
        return inv;
    }
    inv.accepts = Some(Box::new(|k: &AeKey| !is_filled_cell_key(k)));
    inv
}

/// A key that is a storage cell with something in it (AE2 keeps those out of cells).
fn is_filled_cell_key(key: &AeKey) -> bool {
    key.key_type() == KeyType::Items && cell_type(key.id()).is_some() && key.components().len() > 0 && {
        // The contents are in the components: a cell with `ae2:cell` in them holds something.
        unhex(key.components())
            .and_then(|b| Tag::from_network_bytes(&b, None).ok())
            .is_some_and(|(t, _)| match t {
                Tag::Compound(p) => matches!(p.get(&java(CUSTOM_DATA)), Some(Tag::Compound(d)) if d.contains_key(&java(CELL_KEY))),
                _ => false,
            })
    }
}

pub(crate) fn status_number(state: CellState) -> i64 {
    match state {
        CellState::Absent => 0,
        CellState::Empty => 1,
        CellState::NotEmpty => 2,
        CellState::TypesFull => 3,
        CellState::Full => 4,
    }
}

pub(crate) fn addon_status_number(s: crate::api::hosts::CellStatus) -> i64 {
    match s {
        crate::api::hosts::CellStatus::Empty => 1,
        crate::api::hosts::CellStatus::NotEmpty => 2,
        crate::api::hosts::CellStatus::TypesFull => 3,
        crate::api::hosts::CellStatus::Full => 4,
    }
}

/// The status a cell shows (drive light, item tint): saved on it when a network last wrote it, else worked out.
pub(crate) fn cell_status(stack: &ItemStack) -> i64 {
    if let Some((s, _)) = crate::api::hosts::cell_item_state(stack) {
        return addon_status_number(s);
    }
    let id = sid(stack);
    if matches!(id, "ae2:creative_item_cell" | "ae2:creative_fluid_cell") {
        return 1;
    }
    // AbstractPortableCell.getColor(stack, 1): out of power it shows absent (no light), else its contents' status.
    if let Some(cell) = crate::portable::portable_type(id) {
        if crate::world::item_power(stack) <= 0.0 {
            return 0;
        }
        return status_number(cell_inventory(stack, cell).status());
    }
    let Some(cell) = cell_type(id) else { return 0 };
    if let Some(Tag::Long(n)) = custom_data(stack).and_then(|d| d.get(&java("ae2:cell_status"))) {
        return *n;
    }
    status_number(cell_inventory(stack, cell).status())
}

/// CellState.getStateColor: the cell item's second tint and the drive's light.
pub(crate) const STATUS_COLORS: [u32; 5] = [0x000000, 0x00FF00, 0x00AAFF, 0xFFAA00, 0xFF0000];

/// The drive's look of a slot: `<model>:<status>` (the cell textures under `block/drive/cells/`), "" empty.
pub(crate) fn cell_look(stack: Option<&ItemStack>) -> String {
    let Some(stack) = stack else { return String::new() };
    look_of(sid(stack), crate::api::hosts::drive_sprite_of(stack), cell_status(stack))
}

/// `cell_look` for the item `id` with its status: an addon's `sprite` as is, else AE2's cell model.
fn look_of(id: &str, sprite: Option<&str>, status: i64) -> String {
    if let Some(s) = sprite {
        return format!("{s}:{status}");
    }
    let name = id.strip_prefix("ae2:").unwrap_or("");
    let model = if let Some(t) = name.strip_prefix("item_storage_cell_") {
        format!("{t}_item_cell")
    } else if let Some(t) = name.strip_prefix("fluid_storage_cell_") {
        format!("{t}_fluid_cell")
    } else if name.starts_with("creative_") && name.ends_with("_cell") {
        "creative_cell".to_owned()
    } else {
        "default_cell".to_owned()
    };
    format!("{model}:{status}")
}

/// A drive look's block-atlas sprite and status: `<model>:<status>` is AE2's cell texture, a model with a namespace
/// (an addon cell's drive sprite) is the sprite itself. The status is split off the last `:`.
pub(crate) fn look_sprite(look: &str) -> Option<(String, usize)> {
    let (model, state) = look.rsplit_once(':')?;
    let sprite = if model.contains(':') { model.to_owned() } else { format!("ae2:block/drive/cells/{model}") };
    Some((sprite, state.parse().unwrap_or(0)))
}

/// `BasicStorageCell.getIdleDrain` of what sits in a drive or chest (a creative cell draws none).
pub(crate) fn idle_drain(stack: &ItemStack) -> f64 {
    if let Some((_, d)) = crate::api::hosts::cell_item_state(stack) {
        return d;
    }
    cell_type(sid(stack)).map_or(0.0, |c| c.idle_drain)
}

/// `BasicStorageCell.appendHoverText` (StorageCellTooltip): bytes and types used, then the partition and cards.
pub(crate) fn cell_tooltip(stack: &ItemStack) -> Vec<String> {
    let Some(cell) = cell_type(sid(stack)) else { return Vec::new() };
    let inv = cell_inventory(stack, cell);
    let mut out = vec![
        format!("§7{} of {} Bytes Used", inv.used_bytes(), inv.total_bytes()),
        format!("§7{} of {} Types", inv.stored_item_types(), inv.total_item_types()),
    ];
    if !cell_config(stack).is_empty() {
        out.push(format!("§7{}", if cell_upgrades(stack).inverter { "Partitioned - Blacklisted" } else { "Partitioned - Whitelisted" }));
    }
    out
}

#[cfg(test)]
mod card_slot_tests {
    use super::{cards_to_save, look_of, look_sprite};

    #[test]
    fn an_addon_sprite_is_the_look_and_ae2_looks_are_unchanged() {
        assert_eq!(look_of("ae2:item_storage_cell_1k", None, 1), "1k_item_cell:1");
        assert_eq!(look_of("ae2:fluid_storage_cell_64k", None, 3), "64k_fluid_cell:3");
        assert_eq!(look_of("ae2:creative_item_cell", None, 1), "creative_cell:1");
        assert_eq!(look_of("thost:other_cell", None, 0), "default_cell:0");
        assert_eq!(look_of("thost:infinity_cell", Some("extendedae:block/drive/infinity_cell"), 2), "extendedae:block/drive/infinity_cell:2");
    }

    #[test]
    fn the_draw_path_parses_both_kinds_of_look() {
        assert_eq!(look_sprite("1k_item_cell:1"), Some(("ae2:block/drive/cells/1k_item_cell".to_owned(), 1)));
        assert_eq!(look_sprite("default_cell:0"), Some(("ae2:block/drive/cells/default_cell".to_owned(), 0)));
        assert_eq!(look_sprite("extendedae:block/drive/infinity_cell:2"), Some(("extendedae:block/drive/infinity_cell".to_owned(), 2)));
        assert_eq!(look_sprite("1k_item_cell:x"), Some(("ae2:block/drive/cells/1k_item_cell".to_owned(), 0)));
        assert_eq!(look_sprite(""), None);
        assert_eq!(look_sprite("no_status"), None);
    }

    #[test]
    fn a_gap_between_cards_is_kept_and_trailing_slots_dropped() {
        let s = |c: &str| Some(c.to_owned());
        assert_eq!(cards_to_save(&[None, s("ae2:energy_card"), None]), vec!["".to_owned(), "ae2:energy_card".to_owned()]);
        assert_eq!(cards_to_save(&[s("ae2:energy_card"), None]), vec!["ae2:energy_card".to_owned()]);
        assert!(cards_to_save(&[None, None]).is_empty());
    }

    #[test]
    fn key_to_string_golden_for_builtins() {
        use super::{key_from_string, key_to_string};
        use crate::core::AeKey;
        let item = AeKey::item("minecraft:diamond", "", 0, 0);
        assert_eq!(key_to_string(&item), "minecraft:diamond|0|0|");
        assert_eq!(key_from_string("minecraft:diamond|0|0|"), Some(item));

        let damaged = AeKey::item("minecraft:iron_pickaxe", "deadbeef", 12, 250);
        assert_eq!(key_to_string(&damaged), "minecraft:iron_pickaxe|12|250|deadbeef");
        assert_eq!(key_from_string("minecraft:iron_pickaxe|12|250|deadbeef"), Some(damaged));

        let fluid = AeKey::fluid("minecraft:water", "");
        assert_eq!(key_to_string(&fluid), "~minecraft:water|0|0|");
        assert_eq!(key_from_string("~minecraft:water|0|0|"), Some(fluid));

        assert_eq!(key_from_string("^unknown:gas^mod:hydrogen|0|0|"), None);
        assert_eq!(key_from_string("^ae2:i^minecraft:diamond|0|0|"), None);
        assert_eq!(key_from_string("^ae2:f^minecraft:water|0|0|"), None);
    }
}
