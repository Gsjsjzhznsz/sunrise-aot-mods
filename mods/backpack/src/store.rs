//! SaveFileHandler, BackpackSave and PlayerSave: each backpack's contents live in the world, not in the item, in
//! `<world>/backpacks/backpacks/<uuid>.dat`, and each player's worn backpack in `<world>/backpacks/player/<uuid>.dat`.
//! The item only carries its `backpack-UID` (and a custom name). Files are read once and cached; changes are kept in
//! memory and written when the world saves (WorldEvent.Save -> queueDirtyFiles), each through a `_new` file so a
//! crash mid-write leaves the old one.

use crate::nbtio;
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const INVENTORIES: &str = "backpackInventories";
pub const INV_BACKPACK: &str = "backpack";
pub const INV_PICKUP: &str = "pickupItems";
pub const INV_GRID: &str = "craftingGrid";
pub const INV_RECIPES: &str = "recipes";
pub const INV_RECIPE: &str = "recipe-";
pub const UID: &str = "backpack-UID";
pub const NAME: &str = "name";
pub const CUSTOM_NAME: &str = "customName";
pub const SIZE: &str = "size";
pub const SLOT: &str = "Slot";
pub const INTELLIGENT: &str = "intelligent";
pub const TYPE: &str = "type";
pub const PERSONAL_OPEN: &str = "personalBackpackOpen";
pub const PERSONAL_BACKPACK: &str = "personalBackpack";

#[derive(Default)]
struct Cached {
    data: Compound,
    exists: bool,
    dirty: bool,
}

#[derive(Default)]
struct Store {
    world: Option<PathBuf>,
    files: HashMap<PathBuf, Cached>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

#[derive(Clone, Copy)]
pub enum Dir {
    Backpacks,
    Players,
}

fn dir_of(world: &Path, dir: Dir) -> PathBuf {
    world.join("backpacks").join(match dir {
        Dir::Backpacks => "backpacks",
        Dir::Players => "player",
    })
}

fn with_store<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Store, Option<&Path>) -> R) -> R {
    let world = host.world_dir();
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(Store::default);
    if s.world != world {
        // Another world (SaveFileHandler.init on the overworld's load): start over.
        s.world = world.clone();
        s.files.clear();
    }
    f(s, world.as_deref())
}

fn read_file(file: &Path) -> Option<Compound> {
    for f in [file.to_path_buf(), file.with_extension("dat_old"), file.with_extension("dat_new")] {
        if let Ok(bytes) = std::fs::read(&f) {
            match nbtio::read(&bytes) {
                Ok(c) => return Some(c),
                Err(e) => eprintln!("[Backpack] Couldn't load data from {}: {e}", f.display()),
            }
        }
    }
    None
}

/// SaveFileHandler.load: a copy of the file's compound, empty when there is none (or `uuid` isn't one).
pub fn load(host: &dyn ServerHost, dir: Dir, uuid: &str) -> Compound {
    if parse_uuid(uuid).is_none() {
        return Compound::new();
    }
    with_store(host, |s, world| {
        let Some(world) = world else { return Compound::new() };
        let file = dir_of(world, dir).join(format!("{uuid}.dat"));
        let c = s.files.entry(file.clone()).or_insert_with(|| match read_file(&file) {
            Some(data) => Cached { data, exists: true, dirty: false },
            None => Cached::default(),
        });
        c.data.clone()
    })
}

/// SaveFileHandler.save: kept until the world saves.
pub fn save(host: &dyn ServerHost, dir: Dir, uuid: &str, data: Compound) {
    if parse_uuid(uuid).is_none() {
        return;
    }
    with_store(host, |s, world| {
        let Some(world) = world else { return };
        let file = dir_of(world, dir).join(format!("{uuid}.dat"));
        let c = s.files.entry(file).or_default();
        c.data = data;
        c.exists = true;
        c.dirty = true;
    });
}

pub fn exists(host: &dyn ServerHost, dir: Dir, uuid: &str) -> bool {
    if parse_uuid(uuid).is_none() {
        return false;
    }
    with_store(host, |s, world| {
        let Some(world) = world else { return false };
        let file = dir_of(world, dir).join(format!("{uuid}.dat"));
        match s.files.get(&file) {
            Some(c) => c.exists,
            None => file.is_file() || file.with_extension("dat_old").is_file() || file.with_extension("dat_new").is_file(),
        }
    })
}

fn write_file(file: &Path, data: &Compound) -> bool {
    let Ok(bytes) = nbtio::write(data) else { return false };
    let _ = file.parent().map(std::fs::create_dir_all);
    let new = file.with_extension("dat_new");
    let old = file.with_extension("dat_old");
    if std::fs::write(&new, bytes).is_err() {
        return false;
    }
    let _ = std::fs::remove_file(&old);
    if file.exists() && std::fs::rename(file, &old).is_err() {
        return false;
    }
    if std::fs::rename(&new, file).is_err() {
        let _ = std::fs::rename(&old, file);
        return false;
    }
    true
}

/// WorldEvent.Save: every changed file goes to disk.
pub fn flush(host: &dyn ServerHost) {
    with_store(host, |s, _| {
        for (file, c) in s.files.iter_mut() {
            if c.dirty && c.exists {
                if write_file(file, &c.data) {
                    c.dirty = false;
                } else {
                    eprintln!("[Backpack] Couldn't save data to {}.", file.display());
                }
            }
        }
    });
}

// ---- Inventories inside a save (InventoryHelper).

/// The `name` inventory of a backpack save, `size` slots.
pub fn read_inventory(host: &dyn Host, save: &Compound, name: &str, size: usize) -> Vec<Option<ItemStack>> {
    let mut out = vec![None; size];
    let Some(inv) = get_c(save, INVENTORIES) else { return out };
    if let Some(Tag::List(list)) = inv.get(&java(name)) {
        for t in list {
            let Tag::Compound(entry) = t else { continue };
            let slot = (get_byte(entry, SLOT) as u8) as usize;
            if slot < size {
                let mut item = entry.clone();
                item.remove(&java(SLOT));
                out[slot] = ItemStack::from_nbt(host, &item);
            }
        }
    }
    out
}

pub fn write_inventory(host: &dyn Host, save: &mut Compound, name: &str, items: &[Option<ItemStack>]) {
    let mut list = Vec::new();
    for (i, s) in items.iter().enumerate() {
        let Some(mut c) = s.as_ref().and_then(|s| s.to_nbt(host)) else { continue };
        c.insert(java(SLOT), Tag::Byte(i as i8));
        list.push(Tag::Compound(c));
    }
    let mut inv = get_c(save, INVENTORIES).unwrap_or_default();
    inv.insert(java(name), Tag::List(list));
    save.insert(java(INVENTORIES), Tag::Compound(inv));
}

// ---- BackpackSave.

pub fn backpack(host: &dyn ServerHost, uuid: &str) -> Compound {
    load(host, Dir::Backpacks, uuid)
}

pub fn set_backpack(host: &dyn ServerHost, uuid: &str, data: Compound) {
    save(host, Dir::Backpacks, uuid, data);
}

/// The backpack inventory of `uuid`'s save.
pub fn contents(host: &dyn ServerHost, uuid: &str) -> Vec<Option<ItemStack>> {
    let save = backpack(host, uuid);
    let size = get_i(&save, SIZE).max(0) as usize;
    read_inventory(host, &save, INV_BACKPACK, size)
}

pub fn set_contents(host: &dyn ServerHost, uuid: &str, items: &[Option<ItemStack>]) {
    let mut save = backpack(host, uuid);
    write_inventory(host, &mut save, INV_BACKPACK, items);
    set_backpack(host, uuid, save);
}

// ---- PlayerSave.

pub fn player(host: &dyn ServerHost, player: u128) -> Compound {
    load(host, Dir::Players, &format_uuid(player))
}

pub fn set_player(host: &dyn ServerHost, player: u128, data: Compound) {
    save(host, Dir::Players, &format_uuid(player), data);
}

/// PlayerSave.getPersonalBackpack.
pub fn worn(host: &dyn ServerHost, uuid: u128) -> Option<ItemStack> {
    let p = player(host, uuid);
    let c = get_c(&p, PERSONAL_BACKPACK)?;
    ItemStack::from_nbt(host, &c)
}

/// PlayerSave.setPersonalBackpack.
pub fn set_worn(host: &dyn ServerHost, uuid: u128, stack: Option<&ItemStack>) {
    let mut p = player(host, uuid);
    match stack.and_then(|s| s.to_nbt(host)) {
        Some(c) => {
            p.insert(java(PERSONAL_BACKPACK), Tag::Compound(c));
        }
        None => {
            p.remove(&java(PERSONAL_BACKPACK));
        }
    }
    set_player(host, uuid, p);
}

pub fn personal_open(host: &dyn ServerHost, uuid: u128) -> String {
    get_s(&player(host, uuid), PERSONAL_OPEN)
}

pub fn set_personal_open(host: &dyn ServerHost, uuid: u128, backpack: Option<&str>) {
    let mut p = player(host, uuid);
    match backpack {
        Some(b) => set_s(&mut p, PERSONAL_OPEN, b),
        None => {
            p.remove(&java(PERSONAL_OPEN));
        }
    }
    set_player(host, uuid, p);
}
