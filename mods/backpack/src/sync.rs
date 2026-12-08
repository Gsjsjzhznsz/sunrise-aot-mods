//! What clients learn from the server (MessagePersonalBackpack, MessageBackpackInfo): which backpack each player
//! wears (for the worn model and the inventory tab), and how full a backpack is (the tooltip's "x/y Slots used").

use crate::kinds::Kind;
use crate::store;
use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// One player's worn backpack: their entity, its 1.7.10 damage (-1 none) and UUID.
#[derive(Wire, Clone, Debug, PartialEq)]
pub struct WornEntry {
    pub entity: u32,
    pub player_hi: u64,
    pub player_lo: u64,
    pub meta: i32,
    pub uuid: String,
}

#[derive(Wire, Clone, Debug, PartialEq)]
pub struct WornState {
    pub entries: Vec<WornEntry>,
}

/// The client asks how full backpack `uuid` is (MessageBackpackInfoRequest).
#[derive(Wire, Clone, Debug, PartialEq)]
pub struct UsageRequest {
    pub uuid: String,
}

#[derive(Wire, Clone, Debug, PartialEq)]
pub struct UsageInfo {
    pub uuid: String,
    pub used: u32,
    pub total: u32,
}

/// The client's key and tab presses (MessageOpenGui: 0 the worn backpack, 1 the personal slot) and renames
/// (MessageRenameBackpack).
#[derive(Wire, Clone, Debug, PartialEq)]
pub struct Command {
    pub open: i32,
    pub rename: String,
}

pub static WORN: OnceLock<ToClient<WornState>> = OnceLock::new();
pub static USAGE: OnceLock<ToClient<UsageInfo>> = OnceLock::new();
pub static ASK_USAGE: OnceLock<ToServer<UsageRequest>> = OnceLock::new();
pub static COMMAND: OnceLock<ToServer<Command>> = OnceLock::new();

static DIRTY: AtomicBool = AtomicBool::new(true);

/// The worn backpacks changed: tell everyone on the next tick.
pub fn dirty() {
    DIRTY.store(true, Ordering::Relaxed);
}

/// The server's tick: every 3 seconds (EventHandlerBackpack's client sync), or at once after a change.
pub fn server_tick(host: &mut dyn ServerHost, tick: u64) {
    if !DIRTY.swap(false, Ordering::Relaxed) && tick % 60 != 0 {
        return;
    }
    let mut entries = Vec::new();
    for p in host.players().server_players() {
        let uuid = p.uuid();
        let entity = p.entity().id();
        let worn = store::worn(&*host, uuid);
        let meta = worn.as_ref().and_then(|s| crate::backpack::kind_of(&*host, s)).map_or(-1, Kind::meta);
        let bp = worn.as_ref().and_then(crate::backpack::uid_of).unwrap_or_default();
        entries.push(WornEntry { entity, player_hi: (uuid >> 64) as u64, player_lo: uuid as u64, meta, uuid: bp });
    }
    if let Some(t) = WORN.get() {
        let _ = t.send_to_all(host, &WornState { entries });
    }
}

/// MessageBackpackInfoRequest on the server: count the backpack's used slots.
pub fn usage_request(host: &mut dyn ServerHost, player: u128, uuid: &str) {
    if crate::util::parse_uuid(uuid).is_none() || !store::exists(&*host, store::Dir::Backpacks, uuid) {
        return;
    }
    let items = store::contents(&*host, uuid);
    let used = items.iter().filter(|s| s.is_some()).count() as u32;
    let total = items.len() as u32;
    if let (Some(t), Some(p)) = (USAGE.get(), host.player(player)) {
        let _ = t.send(host, p, &UsageInfo { uuid: uuid.to_owned(), used, total });
    }
}

// ---- The client's copies.

#[derive(Default)]
pub struct ClientState {
    /// Entity id -> worn damage.
    pub worn: HashMap<u32, i32>,
    /// Player UUID -> worn backpack UUID.
    pub worn_uuid: HashMap<u128, String>,
    /// BackpackUsageCache: uuid -> (used, total), and the uuids asked for.
    pub usage: HashMap<String, (u32, u32)>,
    pub asked: HashMap<String, u64>,
}

pub static CLIENT: Mutex<Option<ClientState>> = Mutex::new(None);

pub fn with_client<R>(f: impl FnOnce(&mut ClientState) -> R) -> R {
    let mut g = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(ClientState::default))
}

pub fn on_worn(state: WornState) {
    with_client(|c| {
        c.worn.clear();
        c.worn_uuid.clear();
        for e in state.entries {
            let player = (u128::from(e.player_hi) << 64) | u128::from(e.player_lo);
            if e.meta >= 0 {
                c.worn.insert(e.entity, e.meta);
                c.worn_uuid.insert(player, e.uuid);
            }
        }
    });
}

pub fn on_usage(info: UsageInfo) {
    with_client(|c| {
        c.usage.insert(info.uuid.clone(), (info.used, info.total));
        c.asked.remove(&info.uuid);
    });
}

/// BackpackUsageCache.invalidate: a backpack closed, ask again next time.
pub fn forget_usage() {
    with_client(|c| c.usage.clear());
}
