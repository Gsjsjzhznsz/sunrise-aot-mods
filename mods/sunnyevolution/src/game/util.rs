//! Small helpers for the game side: saved-compound reads and writes, item keys by id, positions, block entity ticks
//! on a copy of their fields.

use crate::logic::{Dir, Pos};
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

/// A level ray's block hit, or None for a miss, a ray into unloaded columns or a refused ray (`LevelRef::clip` with
/// no entity's collision context).
pub(crate) fn clip_hit(level: LevelRef, host: &dyn Host, from: [f64; 3], to: [f64; 3], blocks: ClipBlock, fluids: ClipFluid) -> Option<ClipHit> {
    match level.clip(host, from, to, blocks, fluids, CollisionContext::Empty) {
        Ok(ClipOutcome::Hit(hit)) => Some(hit),
        _ => None,
    }
}

pub(crate) fn j(s: &str) -> JavaString {
    JavaString::from(s)
}

thread_local! {
    /// The key of the last `tag` lookup in UTF-16, reused (perf budget: a compound read allocates no key).
    static KEY: std::cell::RefCell<JavaString> = Default::default();
}

/// `nbt[key]` without building an owned key per read.
pub(crate) fn tag<'a>(nbt: &'a Compound, key: &str) -> Option<&'a Tag> {
    KEY.with_borrow_mut(|k| {
        k.0.clear();
        k.0.extend(key.encode_utf16());
        nbt.get(k)
    })
}

/// Whether a string tag holds exactly `s` (no text built).
pub(crate) fn java_is(js: &JavaString, s: &str) -> bool {
    js.0.iter().copied().eq(s.encode_utf16())
}

/// The direction a string tag names (`"down"`, ...), read in place.
pub(crate) fn get_dir(nbt: &Compound, key: &str) -> Option<Dir> {
    match tag(nbt, key) {
        Some(Tag::String(s)) => Dir::ALL.into_iter().find(|d| java_is(s, d.name())),
        _ => None,
    }
}

/// A hash of the tags under `keys` (absent ones included): renders cache what they derive from a block entity's
/// fields under it (perf budget: no rebuild and no allocation per frame while it holds).
pub(crate) fn fingerprint(nbt: &Compound, keys: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for k in keys {
        tag(nbt, k).hash(&mut h);
    }
    h.finish()
}

/// Small render details (spinning rings, orbiting sparks, floating items) are not drawn beyond this many blocks.
pub(crate) const DETAIL_DISTANCE: f64 = 48.0;
/// Big multiblock effects (the vault's sphere, the reactor's core) are not drawn beyond this many blocks.
pub(crate) const EFFECT_DISTANCE: f64 = 96.0;

/// Whether the block at `pos` is more than `distance` blocks from this frame's camera (`WorldRenderView`). Only
/// for world draws: a guide scene's view carries the scene's camera.
pub(crate) fn far(draw: &dyn BlockEntityDrawContext, pos: [i32; 3], distance: f64) -> bool {
    let c = draw.view().camera_position();
    let d = [pos[0] as f64 + 0.5 - c[0], pos[1] as f64 + 0.5 - c[1], pos[2] as f64 + 0.5 - c[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > distance * distance
}

/// Keep this world draw (`BlockEntityDrawContext::keep`): the engine draws it again with no call into the mod until
/// the block's state, its block entity data, its light or the resource packs change. Only for draws that read nothing
/// but the state and the block entity's own data (no time, partial tick, camera or other blocks). Never in a field
/// guide scene: one marked `guide:1` or `scene:1`, or any draw with no camera entity (`WorldRenderView::
/// camera_entity_eye` is `None` in screen scenes).
pub(crate) fn keep_world(event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt();
    if get_b(nbt, "guide") || get_b(nbt, "scene") || event.draw.view().camera_entity_eye.is_none() {
        return;
    }
    event.draw.keep();
}

pub(crate) fn arr(p: Pos) -> [i32; 3] {
    [p.x, p.y, p.z]
}

pub(crate) fn pos(a: [i32; 3]) -> Pos {
    Pos::new(a[0], a[1], a[2])
}

pub(crate) fn centre(p: Pos) -> [f64; 3] {
    [p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5]
}

pub(crate) const DIRECTIONS: [Direction; 6] =
    [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];

pub(crate) fn direction(d: Dir) -> Direction {
    DIRECTIONS[d as usize]
}

pub(crate) fn dir_of(d: Direction) -> Dir {
    Dir::ALL[DIRECTIONS.iter().position(|x| *x == d).unwrap_or(0)]
}

// ---- Saved compounds -------------------------------------------------------------------------------------------

pub(crate) fn get_i(nbt: &Compound, key: &str, default: i32) -> i32 {
    match tag(nbt, key) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Byte(v)) => *v as i32,
        _ => default,
    }
}

pub(crate) fn set_i(nbt: &mut Compound, key: &str, value: i32) {
    if !matches!(tag(nbt, key), Some(Tag::Int(v)) if *v == value) {
        nbt.insert(j(key), Tag::Int(value));
    }
}

pub(crate) fn get_l(nbt: &Compound, key: &str, default: i64) -> i64 {
    match tag(nbt, key) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => *v as i64,
        _ => default,
    }
}

pub(crate) fn set_l(nbt: &mut Compound, key: &str, value: i64) {
    if !matches!(tag(nbt, key), Some(Tag::Long(v)) if *v == value) {
        nbt.insert(j(key), Tag::Long(value));
    }
}

pub(crate) fn get_b(nbt: &Compound, key: &str) -> bool {
    get_i(nbt, key, 0) != 0
}

pub(crate) fn set_b(nbt: &mut Compound, key: &str, value: bool) {
    set_i(nbt, key, value as i32);
}

pub(crate) fn get_f(nbt: &Compound, key: &str, default: f64) -> f64 {
    match tag(nbt, key) {
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        _ => default,
    }
}

pub(crate) fn set_f(nbt: &mut Compound, key: &str, value: f64) {
    if !matches!(tag(nbt, key), Some(Tag::Double(bits)) if *bits == value.to_bits()) {
        nbt.insert(j(key), Tag::Double(value.to_bits()));
    }
}

pub(crate) fn get_s(nbt: &Compound, key: &str) -> String {
    match tag(nbt, key) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

pub(crate) fn set_s(nbt: &mut Compound, key: &str, value: &str) {
    if get_s(nbt, key) != value || tag(nbt, key).is_none() {
        nbt.insert(j(key), Tag::String(j(value)));
    }
}

pub(crate) fn get_c(nbt: &Compound, key: &str) -> Compound {
    match tag(nbt, key) {
        Some(Tag::Compound(c)) => c.clone(),
        _ => Compound::new(),
    }
}

pub(crate) fn set_c(nbt: &mut Compound, key: &str, value: Compound) {
    if !matches!(tag(nbt, key), Some(Tag::Compound(c)) if *c == value) {
        nbt.insert(j(key), Tag::Compound(value));
    }
}

pub(crate) fn remove(nbt: &mut Compound, key: &str) {
    nbt.remove(&j(key));
}

pub(crate) fn get_pos(nbt: &Compound, key: &str) -> Option<Pos> {
    match tag(nbt, key) {
        Some(Tag::IntArray(a)) if a.len() == 3 => Some(Pos::new(a[0], a[1], a[2])),
        _ => None,
    }
}

pub(crate) fn set_pos(nbt: &mut Compound, key: &str, p: Option<Pos>) {
    match p {
        Some(p) => {
            if get_pos(nbt, key) != Some(p) {
                nbt.insert(j(key), Tag::IntArray(vec![p.x, p.y, p.z].into()));
            }
        }
        None => {
            nbt.remove(&j(key));
        }
    }
}

/// A list of positions as a flat int array.
pub(crate) fn get_positions(nbt: &Compound, key: &str) -> Vec<Pos> {
    match tag(nbt, key) {
        Some(Tag::IntArray(a)) => a.chunks_exact(3).map(|c| Pos::new(c[0], c[1], c[2])).collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn set_positions(nbt: &mut Compound, key: &str, list: &[Pos]) {
    if get_positions(nbt, key) != list || tag(nbt, key).is_none() {
        let flat: Vec<i32> = list.iter().flat_map(|p| [p.x, p.y, p.z]).collect();
        nbt.insert(j(key), Tag::IntArray(flat.into()));
    }
}

pub(crate) fn get_ints(nbt: &Compound, key: &str) -> Vec<i32> {
    match tag(nbt, key) {
        Some(Tag::IntArray(a)) => a.to_vec(),
        _ => Vec::new(),
    }
}

pub(crate) fn set_ints(nbt: &mut Compound, key: &str, v: &[i32]) {
    if get_ints(nbt, key) != v || tag(nbt, key).is_none() {
        nbt.insert(j(key), Tag::IntArray(v.to_vec().into()));
    }
}

// ---- Items -----------------------------------------------------------------------------------------------------

static ITEM_IDS: OnceLock<HashMap<String, ItemKey>> = OnceLock::new();

pub(crate) fn item_ids(host: &dyn Host) -> &'static HashMap<String, ItemKey> {
    ITEM_IDS.get_or_init(|| host.item_keys().into_iter().filter_map(|k| Some((k.id(host)?.to_owned(), k))).collect())
}

/// An item key by id where no host is at hand (removal hooks); filled the first time any hook looks one up.
pub(crate) fn cached_item_key(id: &str) -> Option<ItemKey> {
    ITEM_IDS.get()?.get(id).copied()
}

pub(crate) fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    item_ids(host).get(id).copied()
}

static ENTITY_IDS: OnceLock<HashMap<String, EntityTypeKey>> = OnceLock::new();

/// An entity type's key by id, from a table built once (an empty registry is not cached).
pub(crate) fn entity_key_by_id(host: &dyn Host, id: &str) -> Option<EntityTypeKey> {
    if let Some(m) = ENTITY_IDS.get() {
        return m.get(id).copied();
    }
    let m: HashMap<String, EntityTypeKey> = host.entity_type_keys().into_iter().filter_map(|k| Some((k.id(host)?.to_string(), k))).collect();
    if m.is_empty() {
        return None;
    }
    ENTITY_IDS.get_or_init(|| m).get(id).copied()
}

/// `id`'s key kept in `slot` after the first resolve: per-frame and per-tick compares stay on keys (perf budget).
pub(crate) fn entity_key_in(slot: &OnceLock<EntityTypeKey>, host: &dyn Host, id: &str) -> Option<EntityTypeKey> {
    if let Some(k) = slot.get() {
        return Some(*k);
    }
    let k = entity_key_by_id(host, id)?;
    Some(*slot.get_or_init(|| k))
}

/// `id`'s item key kept in `slot` after the first resolve (perf budget).
pub(crate) fn item_key_in(slot: &OnceLock<ItemKey>, host: &dyn Host, id: &str) -> Option<ItemKey> {
    if let Some(k) = slot.get() {
        return Some(*k);
    }
    let k = item_key(host, id)?;
    Some(*slot.get_or_init(|| k))
}

pub(crate) fn stack_of(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(item_key(host, id)?, count)
}

pub(crate) fn id_of(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host).unwrap_or_default().to_owned()
}

/// Our own item path (`sunnyevolution:<path>`), or None.
pub(crate) fn our_path(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    id_of(host, stack).strip_prefix("sunnyevolution:").map(str::to_owned)
}

pub(crate) fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    let mut out = stack.clone();
    out.set_count(count).ok()?;
    Some(out)
}

/// The compound in `minecraft:custom_data`.
pub(crate) fn custom_data(stack: &ItemStack) -> Compound {
    match stack.components().map(|c| c.as_nbt().get(&j("minecraft:custom_data")).cloned()) {
        Some(Some(Tag::Compound(c))) => c,
        _ => Compound::new(),
    }
}

pub(crate) fn set_custom_data(stack: &mut ItemStack, data: Compound) {
    let mut patch: Compound = stack.components().map(Compound::from).unwrap_or_default();
    if data.is_empty() {
        patch.remove(&j("minecraft:custom_data"));
    } else {
        patch.insert(j("minecraft:custom_data"), Tag::Compound(data));
    }
    let _ = stack.set_components(patch);
}

pub(crate) fn sneaking(host: &dyn Host, player: PlayerRef) -> bool {
    let entity = player.entity();
    entity.is_shift_key_down(host).unwrap_or(false) || entity.is_crouching(host).unwrap_or(false)
}

static CLIENT_TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Count a client tick (`ui::client_tick`): per-frame HUD text is rebuilt once per tick (perf budget).
pub(crate) fn count_client_tick() {
    CLIENT_TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn client_ticks() -> u64 {
    CLIENT_TICKS.load(std::sync::atomic::Ordering::Relaxed)
}

/// A mod key mapping's handle, kept after the first resolve (perf budget: no id lookup per tick).
pub(crate) type KeyHandle = std::sync::Mutex<Option<ModKeyMappingRef>>;

/// Whether our key `id` was clicked (`consume_click`), through the handle kept in `slot`; resolved again only when
/// the kept one is refused as stale. False when the key can't be resolved or read, as a fresh lookup would give.
pub(crate) fn key_clicked(slot: &KeyHandle, host: &mut dyn ClientHost, id: &str) -> bool {
    let kept = *slot.lock().unwrap_or_else(|e| e.into_inner());
    let resolve = |host: &dyn ClientHost| {
        let m = host.mod_key_mapping("sunnyevolution", id).ok();
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = m;
        m
    };
    let Some(m) = kept.or_else(|| resolve(&*host)) else { return false };
    match m.consume_click(host) {
        Ok(b) => b,
        Err(ModKeyRefusal::Stale) => resolve(&*host).is_some_and(|m| m.consume_click(host).unwrap_or(false)),
        Err(_) => false,
    }
}

pub(crate) fn lang(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(key).unwrap_or_else(|| english.to_owned())
}

/// A vanilla button (`AbstractButton`): the `widget/button` nine-slice, highlighted under the cursor and greyed when
/// inactive, with its label centred in white, or grey when inactive.
pub(crate) fn widget_button(draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, active: bool, hot: bool) {
    let sprite = if !active { "widget/button_disabled" } else if hot { "widget/button_highlighted" } else { "widget/button" };
    draw.gui_nine_slice(sprite, rect, 0xFFFF_FFFF);
    let w = draw.text_width(label);
    let colour = if active { 0xFFFF_FFFF } else { 0xFFA0_A0A0 };
    draw.text(label, [rect[0] + ((rect[2] - w) / 2.0).floor(), rect[1] + ((rect[3] - 8.0) / 2.0).floor()], colour, true);
}

// ---- Config files ----------------------------------------------------------------------------------------------

/// A file in the game's `config/` folder, where mods read and write their own files (NeoForge's FMLPaths.CONFIGDIR).
pub(crate) fn config_file(host: &dyn Host, name: &str) -> std::path::PathBuf {
    remember_config_dir(host);
    host.config_dir().join(name)
}

static CONFIG_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Note the game's `config/` folder (the same for the whole process) for code that runs with no host, such as the
/// item default components at data load.
pub(crate) fn remember_config_dir(host: &dyn Host) {
    let _ = CONFIG_DIR.get_or_init(|| host.config_dir().to_path_buf());
}

/// The game's `config/` folder once a host has been seen; else `<current dir>/config` (a dedicated server runs in
/// its own folder).
pub(crate) fn known_config_dir() -> std::path::PathBuf {
    CONFIG_DIR.get().cloned().unwrap_or_else(|| std::env::current_dir().unwrap_or_default().join("config"))
}

/// Write config file `name`, making the folder if it isn't there yet.
pub(crate) fn write_config_file(host: &dyn Host, name: &str, text: &str) {
    let path = config_file(host, name);
    let _ = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text));
}

// ---- World access ----------------------------------------------------------------------------------------------

/// Set property `key` of the block at `p` in the host's level to `value`, telling neighbours and clients
/// (`Level.setBlock` flags 3). A sleeping block wakes: its tick may now have something to do (`sleep`).
pub(crate) fn set_prop(host: &mut dyn ServerHost, p: [i32; 3], key: &str, value: &str) {
    let Some(level) = host.level(host.dimension()) else { return };
    let _ = level.set_block_property(host, p, key, value, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    super::sleep::wake(host, level, p);
}

/// `sendBlockUpdated` for the block entity at `p` in the host's level: its update tag reaches the clients.
pub(crate) fn sync_at(host: &mut dyn ServerHost, p: [i32; 3]) {
    let Some(level) = host.level(host.dimension()) else { return };
    if let Some(e) = host.block_entity(level, p) {
        let _ = e.sync(host);
    }
}

/// Whether `block` is in block tag `tag` (`minecraft:logs`); None when the tags can't be read.
pub(crate) fn block_in_tag(host: &dyn Host, block: BlockKey, tag: &str) -> Option<bool> {
    let id = Identifier::parse(tag).ok()?;
    let key = host.tags().key(&id)?;
    host.tags().block_in_tag(block, key.typed::<BlockKey>())
}

/// Every loaded server level, the Overworld first.
pub(crate) fn all_levels(host: &dyn ServerHost) -> Vec<LevelRef> {
    let mut out = Vec::new();
    let _ = host.levels().visit_levels(&mut |l| {
        out.push(l);
        std::ops::ControlFlow::Continue(())
    });
    out
}

// ---- Block entity ticks ----------------------------------------------------------------------------------------

/// A block entity tick (or button) on an owned copy of its fields; what changed is written back and the chunk marked
/// to save. True when something was written.
///
/// Perf budget: the fields are copied once. What they were is kept as a hash per saved key (no second copy of the
/// compound), the stacks as cheap clones (their components are shared) and the menu data as is; only the keys, slots
/// and data the tick changed are written, so what the host changed during the tick stays.
pub(crate) fn tick_on_fields(
    subject: &mut BlockEntityScope<'_>,
    tick: impl FnOnce(&mut dyn ServerHost, Pos, &mut ModBlockEntityFields),
) -> bool {
    let Some((handle, at, mut after, before)) = subject.with_view(|view| {
        let fields = fields_of(&view);
        let before = Before::of(&fields);
        (view.handle(), view.position(), fields, before)
    }) else {
        return false;
    };
    tick(subject.host(), pos(at), &mut after);
    if before.same(&after) {
        return false;
    }
    if subject.with_view(|mut view| before.write(&mut view, &after)) == Some(true) {
        let _ = handle.set_changed(subject.host());
        return true;
    }
    false
}

fn hash_of<T: std::hash::Hash + ?Sized>(value: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// The fields before a tick: (key hash, value hash) of each saved key, sorted by key hash; the stacks; the data.
struct Before {
    nbt: Vec<(u64, u64)>,
    items: Vec<Option<ItemStack>>,
    data: Vec<i32>,
}

impl Before {
    fn of(f: &ModBlockEntityFields) -> Self {
        let mut nbt: Vec<(u64, u64)> = f.nbt.iter().map(|(k, v)| (hash_of(k), hash_of(v))).collect();
        nbt.sort_unstable();
        Before { nbt, items: f.items.clone(), data: f.data.clone() }
    }

    /// The value hash `key` had, if it was there.
    fn value(&self, key: u64) -> Option<u64> {
        self.nbt.binary_search_by_key(&key, |e| e.0).ok().map(|i| self.nbt[i].1)
    }

    fn nbt_same(&self, after: &Compound) -> bool {
        after.len() == self.nbt.len() && after.iter().all(|(k, v)| self.value(hash_of(k)) == Some(hash_of(v)))
    }

    fn same(&self, after: &ModBlockEntityFields) -> bool {
        after.data == self.data && after.items == self.items && self.nbt_same(&after.nbt)
    }

    /// Write back what the tick changed, against the kept hashes: changed and new keys, then the keys the tick removed (named from the
    /// live compound; a key the host already removed needs nothing), then the slots and the data.
    fn write(&self, view: &mut BlockEntityView<'_>, after: &ModBlockEntityFields) -> bool {
        let mut wrote = false;
        for (key, value) in &after.nbt {
            if self.value(hash_of(key)) != Some(hash_of(value)) {
                wrote |= view.set_nbt(key.clone(), Some(value.clone()));
            }
        }
        if after.nbt.len() != self.nbt.len() || after.nbt.keys().any(|k| self.value(hash_of(k)).is_none()) {
            let gone: Vec<JavaString> = view
                .nbt()
                .keys()
                .filter(|k| !after.nbt.contains_key(k) && self.value(hash_of(*k)).is_some())
                .cloned()
                .collect();
            for key in gone {
                wrote |= view.set_nbt(key, None);
            }
        }
        for (slot, stack) in after.items.iter().enumerate().take(view.item_slots()) {
            if self.items.get(slot) != Some(stack) {
                wrote |= view.set_item_slot(slot as u32, stack.clone()).unwrap_or(false);
            }
        }
        if after.data != self.data {
            if after.data.len() == self.data.len() {
                for (slot, value) in after.data.iter().enumerate() {
                    if self.data[slot] != *value {
                        wrote |= view.set_data_slot(slot as u32, *value);
                    }
                }
            } else {
                wrote |= view.set_data_slots(&after.data);
            }
        }
        wrote
    }
}

// ---- Idle checks (perf budget: a tick that would change nothing returns before copying the fields) -----------------

/// `key` holds exactly `Tag::Int(v)`: what `set_i(key, v)` (and `set_b`) leaves as it is.
pub(crate) fn is_int(nbt: &Compound, key: &str, v: i32) -> bool {
    matches!(tag(nbt, key), Some(Tag::Int(x)) if *x == v)
}

/// `key` holds exactly `Tag::Long(v)`: what `set_l(key, v)` leaves as it is.
pub(crate) fn is_long(nbt: &Compound, key: &str, v: i64) -> bool {
    matches!(tag(nbt, key), Some(Tag::Long(x)) if *x == v)
}

/// `key` holds a `Tag::Long` in `lo..=hi`: `set_l(key, get_l(key).clamp(lo, hi))` leaves it as it is.
pub(crate) fn long_in(nbt: &Compound, key: &str, lo: i64, hi: i64) -> Option<i64> {
    match tag(nbt, key) {
        Some(Tag::Long(x)) if (lo..=hi).contains(x) => Some(*x),
        _ => None,
    }
}

/// `key` holds exactly the bits of `v` as `Tag::Double`: what `set_f(key, v)` leaves as it is.
pub(crate) fn is_double(nbt: &Compound, key: &str, v: f64) -> bool {
    matches!(tag(nbt, key), Some(Tag::Double(b)) if *b == v.to_bits())
}

/// The 4 data slots at `at` already hold `v` as `put_i64` writes it.
pub(crate) fn data_i64_is(data: &[i32], at: usize, v: i64) -> bool {
    data.len() >= at + 4 && (0..4).all(|k| data[at + k] == ((v >> (16 * k)) & 0xFFFF) as i32)
}

/// The block id of a block state (`block_state_string` up to its properties).
pub(crate) fn state_block_id(text: &str) -> &str {
    text.split('[').next().unwrap_or(text)
}

/// An owned copy of a block entity's fields: the compound, each stack (an empty slot copies nothing) and the data.
pub(crate) fn fields_of(view: &BlockEntityView<'_>) -> ModBlockEntityFields {
    ModBlockEntityFields {
        nbt: view.nbt().clone(),
        items: (0..view.item_slots() as u32).map(|i| view.item_slot(i).and_then(|s| s.to_owned())).collect(),
        data: view.data_slots().to_vec(),
    }
}

/// Write an i64 into 4 data slots of 16 bits each (menu data is synced as shorts).
pub(crate) fn put_i64(data: &mut [i32], at: usize, v: i64) {
    for k in 0..4 {
        if at + k < data.len() {
            data[at + k] = ((v >> (16 * k)) & 0xFFFF) as i32;
        }
    }
}

pub(crate) fn read_i64(data: &[i32], at: usize) -> i64 {
    let mut v: i64 = 0;
    for k in 0..4 {
        v |= ((*data.get(at + k).unwrap_or(&0) as i64) & 0xFFFF) << (16 * k);
    }
    v
}

pub(crate) fn ident(s: &str) -> Identifier {
    Identifier::parse(s).expect("a valid identifier")
}

static ITEM_NAMES: OnceLock<HashMap<ItemKey, String>> = OnceLock::new();

/// An item's id where no host is at hand (the attribute hook), once any hook has looked items up.
pub(crate) fn cached_item_id(key: ItemKey) -> Option<&'static str> {
    if ITEM_NAMES.get().is_none() {
        let ids = ITEM_IDS.get()?;
        let _ = ITEM_NAMES.set(ids.iter().map(|(k, v)| (*v, k.clone())).collect());
    }
    ITEM_NAMES.get()?.get(&key).map(String::as_str)
}

/// The stack at an item place, owned (server).
pub(crate) trait PlaceOwned {
    fn owned(&self, host: &mut dyn ServerHost) -> Option<ItemStack>;
}

impl PlaceOwned for ItemPlace {
    fn owned(&self, host: &mut dyn ServerHost) -> Option<ItemStack> {
        self.with_stack(host, |s| s.project()).flatten()
    }
}

/// What a player holds in the main hand, from either side (their inventory's selected slot).
pub(crate) fn main_hand(host: &dyn Host, player: PlayerRef) -> Option<ItemStack> {
    let slot = player.selected_slot(host)? as u32;
    player.with_inventory(host, |inv| inv.get(slot).and_then(|s| s.project())).flatten()
}

static STATE_TEXTS: std::sync::Mutex<Option<HashMap<BlockState, Option<std::sync::Arc<str>>>>> = std::sync::Mutex::new(None);

/// `block_state_string`, kept per state after the first read (perf budget: renders read a property each frame without
/// the host building the text).
pub(crate) fn state_text(host: &dyn Host, state: BlockState) -> Option<std::sync::Arc<str>> {
    let mut g = STATE_TEXTS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(t) = m.get(&state) {
        return t.clone();
    }
    let t: std::sync::Arc<str> = host.block_state_string(state)?.into();
    if m.len() > 16384 {
        m.clear();
    }
    m.insert(state, Some(t.clone()));
    Some(t)
}

/// The item in a player's main hand without copying the stack (perf budget: per-tick held-item checks).
pub(crate) fn main_hand_item(host: &dyn Host, player: PlayerRef) -> Option<ItemKey> {
    let slot = player.selected_slot(host)? as u32;
    player.with_inventory(host, |inv| inv.get(slot).map(|s| s.item())).flatten()
}

/// A component by its full id (the item editor's descriptor for a raw override).
pub(crate) struct RawComponent(pub String);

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

/// A face given as a unit offset (`UseOnEvent::face`).
pub(crate) fn face_dir(face: [i32; 3]) -> Option<Dir> {
    Dir::ALL.into_iter().find(|d| {
        let o = d.offset();
        [o.x, o.y, o.z] == face
    })
}

/// Diagnostics into `sunnyevolution-diag.log` in the game folder: a native mod's `log` lines and stderr do not reach
/// the test game's logs when another game holds latest.log.
pub(crate) fn diag(msg: &str) {
    use std::io::Write;
    // Only when a test asks for it (SUNNY_DIAG set): players' game folders get nothing.
    if std::env::var_os("SUNNY_DIAG").is_none() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("sunnyevolution-diag.log") {
        let _ = writeln!(f, "{msg}");
    }
}
