//! The solarium chest in the world (11 "Solarium chest"): 260 storage slots, a 5-slot electric furnace, a 3 x 3
//! crafting grid and an energy item slot, kept in the block entity's saved data (a block container holds at most 256
//! slots, so the chest keeps its own list); hoppers and pipes reach the storage through our own item handler, energy
//! comes in on every side. The screen is a menu-owned window (`solarium_chest` menu type) filled from the chest when it
//! opens, written back on every change and kept in step when the chest changes under it. Rules: `logic::chest`;
//! the screen: `chest_ui.rs`.

use super::util::*;
use super::{config, tr};
use crate::logic::chest::{self as rules, Action, Feed, Furnace, Input, Redstone};
use crate::logic::Pos;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) const CHEST: &str = "sunnyevolution:solarium_chest";
pub(crate) const MENU: &str = "sunnyevolution:solarium_chest";

/// Live values the screen reads (menu data slots).
pub(crate) const D_ENERGY: usize = 0;
pub(crate) const D_POWER: usize = 1;
pub(crate) const D_PROGRESS: usize = 2;
pub(crate) const D_FEED: usize = 3;
pub(crate) const D_REDSTONE: usize = 4;
pub(crate) const D_COLOUR: usize = 5;
pub(crate) const D_BLOCKED: usize = 6;
pub(crate) const DATA: usize = 7;

/// Menu buttons: feed mode n = B_FEED + n; the redstone switch; a colour = B_COLOUR | 0xRRGGBB.
pub(crate) const B_FEED: i32 = 10;
pub(crate) const B_REDSTONE: i32 = 20;
pub(crate) const B_COLOUR: i32 = 0x1000_0000;

pub(crate) struct ChestPart;
struct ChestMenu;

pub(crate) fn register(r: &mut dyn Registrar) {
    let t = r.block_entity_type("solarium_chest").blocks(&[CHEST]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&t, ChestPart).expect("solarium chest block entity");
    // Hoppers and pipes see the main storage from every side; with no side (the chest's own code) every saved slot.
    r.block_entity_capability_before_game(&ITEMS, &t, |_, at, _, _, offer| {
        offer.offer(|| Box::new(ChestItems { at, all: at.side.is_none() }));
    });
    r.block_entity_capability_before_game(&ENERGY, &t, |_, at, _, _, offer| offer.offer(|| Box::new(ChestEnergy(at))));
    r.menu_part(MENU, ChestMenu);
    super::chest_ui::register(r);
}

// ---- The saved items ---------------------------------------------------------------------------------------------------

/// Every saved slot (storage, furnace, energy slot, grid) from the block entity's `Items` list.
pub(crate) fn load(host: &dyn Host, nbt: &Compound) -> Vec<Option<ItemStack>> {
    let mut out = vec![None; rules::SAVED];
    if let Some(Tag::List(items)) = nbt.get(&j("Items")) {
        for t in items.iter() {
            let Tag::Compound(c) = t else { continue };
            let slot = get_i(c, "Slot", -1);
            if let Some(cell) = usize::try_from(slot).ok().and_then(|i| out.get_mut(i)) {
                *cell = ItemStack::from_nbt(host, c);
            }
        }
    }
    out
}

fn items_tag(host: &dyn Host, items: &[Option<ItemStack>]) -> Tag {
    let list: Vec<Tag> = items.iter().enumerate().filter_map(|(i, s)| {
        let mut c = s.as_ref()?.to_nbt(host)?;
        set_i(&mut c, "Slot", i as i32);
        Some(Tag::Compound(c))
    }).collect();
    Tag::List(list.into())
}

pub(crate) fn store(host: &dyn Host, nbt: &mut Compound, items: &[Option<ItemStack>]) {
    nbt.insert(j("Items"), items_tag(host, items));
}

type Key = (String, [i32; 3]);

/// Each chest's item version: bumped by every change that did not come from a viewer's own click, so the open
/// windows know to copy the chest again; and the read memo for one game tick (hoppers ask slot by slot).
#[derive(Default)]
struct Store {
    version: HashMap<Key, u64>,
    memo: HashMap<Key, (i64, Vec<Option<ItemStack>>)>,
    viewers: HashMap<u128, Viewer>,
    /// A window being opened (moved to `viewers` once it is installed; the old window's close comes first).
    pending: HashMap<u128, Viewer>,
    /// Energy accepted this tick per chest (128,000 E per tick from all sides together).
    taken: HashMap<Key, (i64, i64)>,
}

#[derive(Clone, Debug)]
struct Viewer {
    key: Key,
    version: u64,
    alive: bool,
    data: [i32; DATA],
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with_store<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Store::default))
}

fn key_of(host: &dyn Host, level: LevelRef, p: [i32; 3]) -> Key {
    let _ = level;
    (host.dimension().to_owned(), p)
}

fn bump(key: &Key) -> u64 {
    with_store(|s| {
        s.memo.remove(key);
        let v = s.version.entry(key.clone()).or_insert(0);
        *v += 1;
        *v
    })
}

/// The chest's saved slots, read once per game tick.
fn items_at(host: &dyn Host, level: LevelRef, p: [i32; 3]) -> Option<Vec<Option<ItemStack>>> {
    let key = key_of(host, level, p);
    let now = level.game_time(host).unwrap_or(0);
    if let Some(v) = with_store(|s| s.memo.get(&key).filter(|(t, _)| *t == now).map(|(_, v)| v.clone())) {
        return Some(v);
    }
    let data = host.block_entity(level, p)?.data(host)?;
    let items = load(host, &data);
    with_store(|s| s.memo.insert(key, (now, items.clone())));
    Some(items)
}

/// Write the saved slots (in the caller's transaction, if any) and tell the open windows.
fn write_items(host: &mut dyn ServerHost, level: LevelRef, p: [i32; 3], items: &[Option<ItemStack>], storage_changed: bool) -> bool {
    let Some(e) = host.block_entity(level, p) else { return false };
    let mut c = Compound::new();
    store(&*host, &mut c, items);
    if storage_changed {
        // The main storage changed: a held batch may finish, and auto-feed looks again in 10 ticks.
        set_b(&mut c, "blocked", false);
        set_i(&mut c, "feed_in", rules::FEED_DELAY);
    }
    let ok = e.merge_data(host, c).is_ok();
    bump(&key_of(&*host, level, p));
    super::sleep::wake(host, level, p);
    ok
}

fn max_stack(host: &dyn Host, s: &ItemStack) -> u32 {
    host.max_stack_size(s.item()).unwrap_or(64).max(1)
}

// ---- Slot rules ----------------------------------------------------------------------------------------------------------

static SMELT: Mutex<Option<(usize, HashMap<ItemKey, Option<u32>>)>> = Mutex::new(None);

/// The smelting cook time of an item (None: it does not smelt), from the loaded smelting recipes.
pub(crate) fn cook_time(host: &dyn Host, s: &ItemStack) -> Option<u32> {
    let recipes = host.recipes_of_type("minecraft:smelting");
    let mut g = SMELT.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_none_or(|(n, _)| *n != recipes.len()) {
        *g = Some((recipes.len(), HashMap::new()));
    }
    let (_, map) = g.as_mut()?;
    if let Some(v) = map.get(&s.item()) {
        return *v;
    }
    let one = with_count(s, 1)?;
    let found = recipes.iter().find(|r| r.ingredients.first().is_some_and(|i| i.test(host, &one)))
        .map(|r| r.cooking_time.unwrap_or(200).max(1));
    if map.len() > 4096 {
        map.clear();
    }
    map.insert(s.item(), found);
    found
}

static ENERGY_ITEMS: Mutex<Option<HashMap<ItemKey, bool>>> = Mutex::new(None);

/// Energy items: our own modular items and capacitors, and any other item until it turns out to have no energy
/// store (learned in the energy slot).
fn energy_item(key: ItemKey) -> bool {
    super::items::is_host_key(key) || ENERGY_ITEMS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).copied()).unwrap_or(true)
}

fn learn_energy(key: ItemKey, yes: bool) {
    ENERGY_ITEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, yes);
}

/// What slot `slot` (menu order) may take.
pub(crate) fn may_place(host: &dyn Host, slot: usize, s: &ItemStack) -> bool {
    if slot < rules::MAIN {
        let id = id_of(host, s);
        !rules::blocked(&id, &config().chest.blocked_names)
    } else if slot < rules::ENERGY_SLOT {
        cook_time(host, s).is_some()
    } else if slot == rules::ENERGY_SLOT {
        energy_item(s.item())
    } else {
        slot < rules::RESULT
    }
}

// ---- Hoppers and pipes -------------------------------------------------------------------------------------------------

struct ChestItems {
    at: BlockSide,
    all: bool,
}

impl ChestItems {
    fn read(&self, host: &dyn Host) -> Vec<Option<ItemStack>> {
        items_at(host, self.at.level, self.at.pos).unwrap_or_else(|| vec![None; rules::SAVED])
    }
    fn size_n(&self) -> usize {
        if self.all { rules::SAVED } else { rules::MAIN }
    }
    fn accepts(&self, host: &dyn Host, index: usize, s: &ItemStack) -> bool {
        self.all || may_place(host, index, s)
    }
    /// Put up to `amount` into index `index` of `items`: how much went in.
    fn put(&self, host: &dyn Host, items: &mut [Option<ItemStack>], index: usize, resource: &ItemResource, amount: u32) -> u32 {
        let stack = resource.as_stack();
        if index >= self.size_n() || amount == 0 || !self.accepts(host, index, stack) {
            return 0;
        }
        let most = max_stack(host, stack);
        let (have, room) = match items[index].as_ref() {
            Some(h) if !h.is_stackable_with(stack) => return 0,
            Some(h) => (h.count(), most.saturating_sub(h.count())),
            None => (0, most),
        };
        let n = room.min(amount);
        if n == 0 {
            return 0;
        }
        match resource.to_stack(have + n) {
            Some(next) => {
                items[index] = Some(next);
                n
            }
            None => 0,
        }
    }
    fn take(&self, items: &mut [Option<ItemStack>], index: usize, resource: &ItemResource, amount: u32) -> u32 {
        if index >= self.size_n() {
            return 0;
        }
        let Some(held) = items[index].clone() else { return 0 };
        if !resource.matches(&held) {
            return 0;
        }
        let n = held.count().min(amount);
        items[index] = with_count(&held, held.count() - n);
        n
    }
    fn commit(&self, host: &mut dyn ServerHost, items: &[Option<ItemStack>]) {
        let _ = write_items(host, self.at.level, self.at.pos, items, true);
    }
}

impl ResourceHandler<ItemResource> for ChestItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.size_n()
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        (index < self.size_n()).then(|| self.read(&*host).get(index).cloned().flatten().map(|s| ItemResource::of(&s))).flatten()
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index >= self.size_n() {
            return 0;
        }
        self.read(&*host).get(index).cloned().flatten().map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        if index >= self.size_n() {
            return 0;
        }
        match resource {
            Some(r) if !self.accepts(&*host, index, r.as_stack()) => 0,
            Some(r) => max_stack(&*host, r.as_stack()),
            None => 99,
        }
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        index < self.size_n() && self.accepts(&*host, index, resource.as_stack())
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let mut items = self.read(&*host);
        let n = self.put(&*host, &mut items, index, resource, amount);
        if n > 0 {
            self.commit(host, &items);
        }
        Ok(n)
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let mut items = self.read(&*host);
        let n = self.take(&mut items, index, resource, amount);
        if n > 0 {
            self.commit(host, &items);
        }
        Ok(n)
    }
    /// One read and one write for a whole insertion (a hopper would otherwise read the chest per slot): stacks of
    /// the same item first, then empty slots.
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let mut items = self.read(&*host);
        let mut done = 0;
        for pass in 0..2 {
            for i in 0..self.size_n() {
                if done >= amount {
                    break;
                }
                if (pass == 0) == items[i].is_none() {
                    continue;
                }
                done += self.put(&*host, &mut items, i, resource, amount - done);
            }
        }
        if done > 0 {
            self.commit(host, &items);
        }
        Ok(done)
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let mut items = self.read(&*host);
        let mut done = 0;
        for i in 0..self.size_n() {
            if done >= amount {
                break;
            }
            done += self.take(&mut items, i, resource, amount - done);
        }
        if done > 0 {
            self.commit(host, &items);
        }
        Ok(done)
    }
}

// ---- Energy (in only) --------------------------------------------------------------------------------------------------

struct ChestEnergy(BlockSide);

impl EnergyHandler for ChestEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| get_l(&d, "E", 0).clamp(0, rules::CAPACITY) as u32)
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        rules::CAPACITY as u32
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(e) = host.block_entity(self.0.level, self.0.pos) else { return Ok(0) };
        let stored = e.data(&*host).map_or(0, |d| get_l(&d, "E", 0));
        let key = key_of(&*host, self.0.level, self.0.pos);
        let now = self.0.level.game_time(&*host).unwrap_or(0);
        let used = with_store(|s| s.taken.get(&key).filter(|(t, _)| *t == now).map_or(0, |(_, n)| *n));
        let n = i64::from(amount).min(rules::CAPACITY - stored).min(rules::MAX_INPUT - used).max(0);
        if n > 0 {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored + n);
            let _ = e.merge_data(host, c);
            with_store(|s| s.taken.insert(key, (now, used + n)));
        }
        Ok(n as u32)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

// ---- The block ------------------------------------------------------------------------------------------------------------

fn placer_yaw(context: &PlacementContext) -> f32 {
    match context.source {
        PlacementSource::Player { yaw, .. } => yaw,
        _ => 0.0,
    }
}

/// The front faces the player who placed it.
fn facing_for(yaw: f32) -> &'static str {
    ["north", "east", "south", "west"][((yaw / 90.0 + 0.5).floor() as i32 & 3) as usize]
}

fn menu_key(host: &dyn Host) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|&k| k.id(host).is_some_and(|id| id == MENU))
}

fn open(host: &mut dyn ServerHost, uuid: u128, p: [i32; 3]) -> Option<InteractionResult> {
    let pl = host.player(uuid)?;
    let level = pl.level(&*host)?;
    let nbt = host.block_entity(level, p)?.data(&*host)?;
    let key = menu_key(&*host)?;
    let mut req = ModMenuOpen::new(key, tr("block.sunnyevolution.solarium_chest"));
    req.data = data_of(&nbt).to_vec();
    req.pos = Some(p);
    // The window is filled in `player_container_open` (after it is installed).
    with_store(|s| s.pending.insert(uuid, Viewer { key: key_of(&*host, level, p), version: 0, alive: true, data: data_of(&nbt) }));
    if !matches!(pl.open_mod_menu(host, req), Ok(Some(_))) {
        with_store(|s| s.pending.remove(&uuid));
    }
    Some(InteractionResult::SuccessServer)
}

fn data_of(nbt: &Compound) -> [i32; DATA] {
    let mut d = [0; DATA];
    d[D_ENERGY] = get_l(nbt, "E", 0).clamp(0, rules::CAPACITY) as i32;
    d[D_POWER] = (get_f(nbt, "power", 0.0) * 1000.0) as i32;
    d[D_PROGRESS] = (get_f(nbt, "progress", 0.0) * 1000.0) as i32;
    d[D_FEED] = get_i(nbt, "feed", 0);
    d[D_REDSTONE] = get_i(nbt, "redstone", 0);
    d[D_COLOUR] = get_i(nbt, "colour", rules::DEFAULT_COLOUR as i32);
    d[D_BLOCKED] = get_b(nbt, "blocked") as i32;
    d
}

#[mod_api::sunrise_part]
impl BlockPart for ChestPart {
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }

    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        level.state_with_property(event.state, "facing", facing_for(placer_yaw(event.context))).map(Some)
    }

    /// Opens the screen, never placing a held block (session rules).
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        open(host, event.click.player, event.click.pos)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        open(host, event.click.player, event.click.pos)
    }

    /// Everything kept on the item comes back.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let keep = get_c(&custom_data(stack), "chest");
        if keep.is_empty() {
            return;
        }
        if let Some(e) = host.block_entity(event.level, event.pos) {
            let _ = e.merge_data(host, keep);
            bump(&key_of(&*host, event.level, event.pos));
            sync_at(host, event.pos);
        }
    }
}

/// `block_drops`: the whole chest (items, energy, colour, modes, progress) rides on the dropped item, which shows the
/// chest's colour.
pub(crate) fn keep_on_drop(data: &Compound, drops: &mut [ItemDrop]) {
    let mut keep = Compound::new();
    for k in ["Items", "E", "colour", "feed", "redstone", "power", "progress", "blocked"] {
        if let Some(v) = data.get(&j(k)) {
            keep.insert(j(k), v.clone());
        }
    }
    let colour = get_i(data, "colour", rules::DEFAULT_COLOUR as i32);
    for d in drops.iter_mut().filter(|d| cached_item_id(d.stack.item()) == Some(CHEST)) {
        let mut c = custom_data(&d.stack);
        set_c(&mut c, "chest", keep.clone());
        set_custom_data(&mut d.stack, c);
        if colour != rules::DEFAULT_COLOUR as i32 {
            // The item model's `dye` tint reads it; the "Dyed" tooltip line is hidden.
            let mut patch: Compound = d.stack.components().map(Compound::from).unwrap_or_default();
            patch.insert(j("minecraft:dyed_color"), Tag::Int(colour));
            let mut hide = Compound::new();
            hide.insert(j("hidden_components"), Tag::List(vec![Tag::String(j("minecraft:dyed_color"))].into()));
            patch.insert(j("minecraft:tooltip_display"), Tag::Compound(hide));
            let _ = d.stack.set_components(patch);
        }
    }
}

// ---- The tick: energy slot, furnace, auto-feed, lid sounds ------------------------------------------------------------------

fn smelt_result(host: &dyn Host, level: LevelRef, s: &ItemStack) -> Option<ItemStack> {
    let one = with_count(s, 1)?;
    let smelting = Identifier::parse("minecraft:smelting").ok()?;
    level.recipe_for(host, &smelting, &RecipeInput::Single(one)).ok().flatten().map(|m| m.output)
}

/// Merge `out` into the main storage (first stacks of the same item, then empty slots); false, unchanged, when it
/// does not all fit.
fn fits_into_main(host: &dyn Host, items: &mut [Option<ItemStack>], out: &ItemStack) -> bool {
    let mut left = out.count();
    let mut plan = items[..rules::MAIN].to_vec();
    for cell in plan.iter_mut() {
        if left == 0 {
            break;
        }
        if let Some(h) = cell.as_ref().filter(|h| h.is_stackable_with(out)) {
            let room = max_stack(host, h).saturating_sub(h.count()).min(left);
            if room > 0 {
                *cell = with_count(h, h.count() + room);
                left -= room;
            }
        }
    }
    for cell in plan.iter_mut() {
        if left == 0 {
            break;
        }
        if cell.is_none() {
            let n = left.min(max_stack(host, out));
            *cell = with_count(out, n);
            left -= n;
        }
    }
    if left > 0 {
        return false;
    }
    items[..rules::MAIN].clone_from_slice(&plan);
    true
}

fn feed(host: &dyn Host, mode: Feed, items: &mut [Option<ItemStack>]) -> bool {
    let as_stack = |s: &ItemStack| rules::Stack {
        key: format!("{:?}|{:?}", s.item(), s.components().map(|c| c.as_nbt().clone())),
        count: s.count(),
        max: max_stack(host, s),
        smeltable: cook_time(host, s).is_some(),
    };
    let mut furnace: [Option<rules::Stack>; rules::FURNACE] = std::array::from_fn(|k| items[rules::FURNACE_AT + k].as_ref().map(as_stack));
    let mut main: Vec<Option<rules::Stack>> = items[..rules::MAIN].iter().map(|s| s.as_ref().map(as_stack)).collect();
    let moves = rules::auto_feed(mode, &mut furnace, &mut main);
    for m in &moves {
        let Some(src) = items[m.from].clone() else { continue };
        let to = rules::FURNACE_AT + m.to;
        items[to] = match items[to].take() {
            Some(d) => with_count(&d, d.count() + m.count),
            None => with_count(&src, m.count),
        };
        items[m.from] = with_count(&src, src.count() - m.count);
    }
    !moves.is_empty()
}

fn tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound) {
    let at = arr(p);
    let mut items = load(&*host, nbt);
    let before = items.clone();
    let mut stored = get_l(nbt, "E", 0).clamp(0, rules::CAPACITY);
    let redstone = Redstone::from_index(get_i(nbt, "redstone", 0));
    let mode = Feed::from_index(get_i(nbt, "feed", 0));
    let active = redstone.active(level.has_neighbor_signal(&*host, at));
    // The energy item slot charges the store.
    if active && stored < rules::CAPACITY && items[rules::ENERGY_SLOT].is_some() {
        let place = ItemPlace::BlockEntity { level, pos: at, side: None, slot: rules::ENERGY_SLOT };
        // The slot's item is read from the saved data the handler sees: write ours first.
        match place.capability(host, &ITEM_ENERGY) {
            Some(cap) => {
                let want = (rules::CAPACITY - stored).min(i64::from(u32::MAX)) as u32;
                let got = host.transaction(|host, tx| cap.extract(host, tx, want)).unwrap_or(0).min(want);
                stored += i64::from(got);
                if got > 0
                    && let Some(now) = items_at(&*host, level, at)
                {
                    items[rules::ENERGY_SLOT] = now[rules::ENERGY_SLOT].clone();
                }
            }
            None => {
                if let Some(s) = &items[rules::ENERGY_SLOT] {
                    learn_energy(s.item(), false);
                }
            }
        }
    }
    // The furnace.
    let mut f = Furnace { power: get_f(nbt, "power", 0.0), progress: get_f(nbt, "progress", 0.0), blocked: get_b(nbt, "blocked") };
    let inputs: [Option<Input>; rules::FURNACE] = std::array::from_fn(|k| items[rules::FURNACE_AT + k].as_ref()
        .map(|s| Input { count: s.count(), cook_time: cook_time(&*host, s) }));
    let mut fed = false;
    if f.tick(active, &mut stored, &inputs, mode.sticky()) == Action::Finish {
        let mut any = false;
        for k in 0..rules::FURNACE {
            if !rules::valid(inputs[k], mode.sticky()) {
                continue;
            }
            let slot = rules::FURNACE_AT + k;
            let Some(src) = items[slot].clone() else { continue };
            let Some(out) = smelt_result(&*host, level, &src) else { continue };
            if fits_into_main(&*host, &mut items, &out) {
                items[slot] = with_count(&src, src.count() - 1);
                any = true;
            }
        }
        f.finished(any);
        if any {
            fed = feed(&*host, mode, &mut items);
            set_i(nbt, "feed_in", -1);
        }
    }
    // Auto-feed 10 ticks after a change to the inputs or the storage (only while smelting is possible).
    let feed_in = get_i(nbt, "feed_in", -1);
    if feed_in >= 0 {
        if feed_in == 0 {
            if active && stored > 0 {
                fed |= feed(&*host, mode, &mut items);
            }
            set_i(nbt, "feed_in", -1);
        } else {
            set_i(nbt, "feed_in", feed_in - 1);
        }
    }
    let _ = fed;
    set_l(nbt, "E", stored);
    set_f(nbt, "power", f.power);
    set_f(nbt, "progress", f.progress);
    set_b(nbt, "blocked", f.blocked);
    if items != before {
        store(&*host, nbt, &items);
        bump(&key_of(&*host, level, at));
    }
    lid_sounds(host, level, p, nbt);
}

/// Whether `tick` would leave the saved data as it is: no item in a furnace slot or the energy slot (nothing to
/// smelt or charge from, so the furnace only cools), the flame out, the batch at 0 (or held while blocked), no
/// auto-feed due, the lid shut, and every value already in the form the tick writes it. The lid's viewers are
/// checked apart (`viewed`).
fn idle(nbt: &Compound) -> bool {
    let busy = |slot: i32| {
        usize::try_from(slot).is_ok_and(|s| (rules::FURNACE_AT..rules::FURNACE_AT + rules::FURNACE).contains(&s) || s == rules::ENERGY_SLOT)
    };
    if let Some(Tag::List(items)) = nbt.get(&j("Items"))
        && items.iter().any(|t| matches!(t, Tag::Compound(c) if busy(get_i(c, "Slot", -1))))
    {
        return false;
    }
    let blocked = match nbt.get(&j("blocked")) {
        Some(Tag::Int(0)) => false,
        Some(Tag::Int(1)) => true,
        _ => return false,
    };
    let progress = match nbt.get(&j("progress")) {
        Some(Tag::Double(bits)) => blocked || *bits == 0f64.to_bits(),
        _ => false,
    };
    progress
        && long_in(nbt, "E", 0, rules::CAPACITY).is_some()
        && is_double(nbt, "power", 0.0)
        && get_i(nbt, "feed_in", -1) < 0
        && get_i(nbt, "open", 0) == 0
        && get_f(nbt, "lid", 0.0) == 0.0
}

/// Any open window on the chest at `at` (what `lid_sounds` counts, in any dimension: a stricter test).
fn viewed(at: [i32; 3]) -> bool {
    with_store(|s| s.viewers.values().any(|v| v.alive && v.key.1 == at))
}

/// The lid's server-side twin, for the sounds: open sound when it starts to open, close sound when it passes
/// half-way closing (volume 0.5, pitch 0.9..1.0).
fn lid_sounds(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound) {
    let key = key_of(&*host, level, arr(p));
    let open = with_store(|s| s.viewers.values().filter(|v| v.key == key && v.alive).count()) as i32;
    if get_i(nbt, "open", 0) != open.min(1) {
        set_i(nbt, "open", open.min(1));
    }
    let lid = get_f(nbt, "lid", 0.0);
    let target = if open > 0 { 1.0 } else { 0.0 };
    let next = if lid < target { (lid + 0.1).min(1.0) } else { (lid - 0.1).max(0.0) };
    let pitch = 0.9 + (p.x.wrapping_mul(31) ^ p.z) .rem_euclid(10) as f32 / 100.0;
    if lid == 0.0 && next > 0.0 {
        let _ = level.play_sound(host, "minecraft:block.chest.open", centre(p), SoundSource::Blocks, 0.5, pitch, None);
    }
    if lid >= 0.5 && next < 0.5 {
        let _ = level.play_sound(host, "minecraft:block.chest.close", centre(p), SoundSource::Blocks, 0.5, pitch, None);
    }
    if (next - lid).abs() > 1e-9 {
        set_f(nbt, "lid", next);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ChestPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        set_i(&mut c, "colour", rules::DEFAULT_COLOUR as i32);
        Some(c)
    }

    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): the tick would change nothing, so its 260-slot list is neither copied nor decoded. It
        // sleeps until its data changes, a window opens on it or it loads again (`sleep`).
        if let Some((at, level, true)) = event.subject.with_view(|v| (v.position(), v.level(), idle(v.nbt())))
            && !viewed(at)
        {
            super::sleep::doze(event.subject.host(), level, at);
            return;
        }
        let mut resync = None;
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            let open = get_i(&f.nbt, "open", 0);
            let colour = get_i(&f.nbt, "colour", rules::DEFAULT_COLOUR as i32);
            tick(host, level, p, &mut f.nbt);
            if open != get_i(&f.nbt, "open", 0) || colour != get_i(&f.nbt, "colour", rules::DEFAULT_COLOUR as i32) {
                resync = Some(arr(p));
            }
        });
        if let Some(at) = resync {
            sync_at(event.subject.host(), at);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        set_i(&mut tag, "colour", get_i(event.entity.nbt(), "colour", rules::DEFAULT_COLOUR as i32));
        set_i(&mut tag, "open", get_i(event.entity.nbt(), "open", 0));
        Some(tag)
    }

    fn block_entity_client_tick(&self, event: &mut BlockEntityClientTickEvent<'_>) {
        if let Some((at, open)) = event.subject.with_view(|v| (v.position(), get_i(v.nbt(), "open", 0) > 0)) {
            super::chest_ui::lid_step(at, open);
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::chest_ui::render(host, event);
    }
}

// ---- The window ------------------------------------------------------------------------------------------------------------

/// `player_container_open`: the chest's window is filled from the chest.
pub(crate) fn opened(host: &mut dyn ServerHost, uuid: u128, menu_type: &str, menu: Option<MenuRef>) {
    if menu_type != MENU {
        return;
    }
    let Some(menu) = menu else { return };
    let Some(v) = with_store(|s| {
        let v = s.pending.remove(&uuid)?;
        s.viewers.insert(uuid, v.clone());
        Some(v)
    }) else {
        let _ = menu.close_container(host);
        return;
    };
    let Some(level) = host.level(&v.key.0) else { return };
    super::sleep::wake(host, level, v.key.1);
    let Some(items) = items_at(&*host, level, v.key.1) else { return };
    let version = with_store(|s| s.version.get(&v.key).copied().unwrap_or(0));
    let _ = host.transaction(|host, tx| {
        for (slot, s) in items.iter().enumerate() {
            if let Some(s) = s {
                let _ = ItemPlace::MenuSlot { menu, slot }.insert(host, tx, &ItemResource::of(s), s.count());
            }
        }
        Ok::<(), ()>(())
    });
    with_store(|s| {
        if let Some(v) = s.viewers.get_mut(&uuid) {
            v.version = version;
        }
    });
}

/// Copy the chest into a window: only the slots that differ.
fn mirror(host: &mut dyn ServerHost, menu: MenuRef, items: &[Option<ItemStack>]) {
    let _ = host.transaction(|host, tx| {
        for (slot, want) in items.iter().enumerate() {
            let have = menu.slot(&*host, slot).flatten();
            if &have == want {
                continue;
            }
            let place = ItemPlace::MenuSlot { menu, slot };
            if let Some(h) = &have {
                let _ = place.extract(host, tx, &ItemResource::of(h), h.count());
            }
            if let Some(w) = want {
                let _ = place.insert(host, tx, &ItemResource::of(w), w.count());
            }
        }
        Ok::<(), ()>(())
    });
}

/// Server tick: every open window gets the chest's live values and, when the chest changed under it, its slots.
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let viewers: Vec<(u128, Viewer)> = with_store(|s| s.viewers.iter().map(|(k, v)| (*k, v.clone())).collect());
    for (uuid, v) in viewers {
        let Some(pl) = host.player(uuid) else {
            with_store(|s| s.viewers.remove(&uuid));
            continue;
        };
        let Some(menu) = pl.container_menu(&*host).filter(|m| m.kind(&*host).flatten().as_deref() == Some(MENU)) else { continue };
        let level = host.level(&v.key.0);
        let data = level.and_then(|l| host.block_entity(l, v.key.1)).and_then(|e| e.data(&*host))
            .filter(|_| level.and_then(|l| super::vault::block_id(&*host, l, pos(v.key.1))).as_deref() == Some(CHEST));
        let Some((level, data)) = level.zip(data) else {
            with_store(|s| {
                if let Some(v) = s.viewers.get_mut(&uuid) {
                    v.alive = false;
                }
            });
            let _ = menu.close_container(host);
            continue;
        };
        let d = data_of(&data);
        for (i, value) in d.iter().enumerate() {
            if v.data[i] != *value {
                let _ = menu.set_data_slot(host, i, *value);
            }
        }
        let version = with_store(|s| s.version.get(&v.key).copied().unwrap_or(0));
        if version != v.version {
            let items = load(&*host, &data);
            mirror(host, menu, &items);
        }
        with_store(|s| {
            if let Some(w) = s.viewers.get_mut(&uuid) {
                w.data = d;
                w.version = version;
            }
        });
        let _ = level;
    }
}

fn crafting_result(host: &dyn Host, level: LevelRef, read: &dyn Fn(usize) -> Option<ItemStack>) -> Option<ItemStack> {
    let cells: Vec<Option<ItemStack>> = (0..rules::GRID).map(|k| read(rules::GRID_AT + k)).collect();
    if cells.iter().all(Option::is_none) {
        return None;
    }
    let crafting = Identifier::parse("minecraft:crafting").ok()?;
    level.recipe_for(host, &crafting, &RecipeInput::Crafting { width: 3, height: 3, slots: cells }).ok().flatten().map(|m| m.output)
}

#[mod_api::sunrise_part]
impl MenuPart for ChestMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        let id = event.id;
        let ok = event.menu == MENU && ((B_FEED..B_FEED + 4).contains(&id) || id == B_REDSTONE || (id & !0x00FF_FFFF) == B_COLOUR);
        if ok { Flow::Cancel } else { Flow::Continue }
    }

    /// The feed mode, redstone switch and colour, checked against the sender's open chest (Q26).
    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (uuid, id) = (event.context.player, event.context.id);
        let host = event.subject.host();
        let Some(v) = with_store(|s| s.viewers.get(&uuid).cloned()).filter(|v| v.alive) else { return };
        let Some(level) = host.level(&v.key.0) else { return };
        let Some(e) = host.block_entity(level, v.key.1) else { return };
        let Some(nbt) = e.data(&*host) else { return };
        let mut c = Compound::new();
        if (B_FEED..B_FEED + 4).contains(&id) {
            set_i(&mut c, "feed", id - B_FEED);
            set_i(&mut c, "feed_in", rules::FEED_DELAY);
        } else if id == B_REDSTONE {
            set_i(&mut c, "redstone", Redstone::from_index(get_i(&nbt, "redstone", 0)).next().index());
        } else if (id & !0x00FF_FFFF) == B_COLOUR {
            set_i(&mut c, "colour", id & 0x00FF_FFFF);
        } else {
            return;
        }
        let _ = e.merge_data(host, c);
        sync_at(host, v.key.1);
        super::sleep::wake(host, level, v.key.1);
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.slot >= rules::SLOTS {
            return;
        }
        event.may_place = may_place(host, event.slot, event.stack);
    }

    /// A viewer's click changed slots: they are written to the chest at once; a grid change works the result out
    /// again.
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(uuid) = event.context.player else { return };
        let Some(v) = with_store(|s| s.viewers.get(&uuid).cloned()).filter(|v| v.alive) else { return };
        let Some(level) = host.level(&v.key.0) else { return };
        let Some(mut items) = items_at(&*host, level, v.key.1) else { return };
        let mut changed = false;
        let mut storage = false;
        let mut grid = false;
        for ch in event.changed.iter().filter(|c| c.container == MenuContainer::Main) {
            if ch.slot >= rules::SAVED {
                continue;
            }
            grid |= ch.slot >= rules::GRID_AT;
            if items[ch.slot] != ch.after {
                items[ch.slot] = ch.after.clone();
                changed = true;
                storage |= ch.slot < rules::ENERGY_SLOT;
            }
        }
        if changed {
            let in_sync = with_store(|s| s.version.get(&v.key).copied().unwrap_or(0)) == v.version;
            let _ = write_items(host, level, v.key.1, &items, storage);
            if in_sync {
                let now = with_store(|s| s.version.get(&v.key).copied().unwrap_or(0));
                with_store(|s| {
                    if let Some(w) = s.viewers.get_mut(&uuid) {
                        w.version = now;
                    }
                });
            }
        }
        if grid {
            let ctx = event.context;
            let read = |i: usize| ctx.slot(MenuContainer::Main, i);
            let result = crafting_result(&*host, level, &read);
            event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, rules::RESULT, result));
        }
    }

    /// The crafting result was taken: one of each grid item is used (remainders stay in the grid or go to the
    /// player).
    fn menu_slot_take(&self, event: &mut MenuSlotTakeEvent<'_>) {
        if event.slot != rules::RESULT {
            return;
        }
        let uuid = event.player;
        let host = event.subject.host();
        let Some(pl) = host.player(uuid) else { return };
        let Some(level) = pl.level(&*host) else { return };
        let Some(menu) = pl.container_menu(&*host) else { return };
        let cells: Vec<Option<ItemStack>> = (0..rules::GRID).map(|k| menu.slot(&*host, rules::GRID_AT + k).flatten()).collect();
        let Some(crafting) = Identifier::parse("minecraft:crafting").ok() else { return };
        let Ok(Some(hit)) = level.recipe_for(&*host, &crafting, &RecipeInput::Crafting { width: 3, height: 3, slots: cells.clone() }) else { return };
        let mut extra = Vec::new();
        let _ = event.subject.transaction(|scope, tx| {
            let host = scope.host();
            for (k, cell) in cells.iter().enumerate() {
                let Some(s) = cell else { continue };
                let place = ItemPlace::MenuSlot { menu, slot: rules::GRID_AT + k };
                let _ = place.extract(host, tx, &ItemResource::of(s), 1);
                if let Some(Some(rem)) = hit.remainders.get(k) {
                    if s.count() == 1 {
                        let _ = place.insert(host, tx, &ItemResource::of(rem), rem.count());
                    } else {
                        extra.push(rem.clone());
                    }
                }
            }
            Ok::<(), ()>(())
        });
        for rem in extra {
            if let Ok(Some(rest)) = pl.give_stack(event.subject.host(), rem)
                && let Some(at) = pl.entity().position(&*event.subject.host())
            {
                let _ = level.spawn_item(event.subject.host(), at[0], at[1], at[2], rest, 0);
            }
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        if let Some(v) = with_store(|s| s.viewers.remove(&event.uuid)) {
            // The lid closes from the chest's next tick.
            let _ = (host, v);
        }
    }

    /// Open while the chest is there and the player within 8 blocks of it.
    fn menu_still_valid(&self, _context: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        let v = with_store(|s| s.viewers.get(&event.player).cloned());
        event.valid = v.is_some_and(|v| {
            let c = [v.key.1[0] as f64 + 0.5, v.key.1[1] as f64 + 0.5, v.key.1[2] as f64 + 0.5];
            let d2 = (0..3).map(|k| (event.eye[k] - c[k]).powi(2)).sum::<f64>();
            v.alive && d2 <= 64.0
        });
    }
}
