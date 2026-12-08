//! A debug meter (only with BACKPACK_DEBUG set): the time the mod's per-tick and per-frame hooks take, summed and
//! reported every 400 server ticks and every 400 frames, for the modpack's budget (0.1 ms a tick and a frame).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("BACKPACK_DEBUG").is_some())
}

pub struct Meter {
    pub nanos: AtomicU64,
    pub max: AtomicU64,
    pub count: AtomicU64,
}

pub static SERVER: Meter = Meter { nanos: AtomicU64::new(0), max: AtomicU64::new(0), count: AtomicU64::new(0) };
pub static CLIENT: Meter = Meter { nanos: AtomicU64::new(0), max: AtomicU64::new(0), count: AtomicU64::new(0) };
/// Per-tick or per-frame slice: what the hooks took since the last tick/frame boundary.
static SERVER_SLICE: AtomicU64 = AtomicU64::new(0);
static CLIENT_SLICE: AtomicU64 = AtomicU64::new(0);

pub fn time<R>(server: bool, f: impl FnOnce() -> R) -> R {
    if !on() {
        return f();
    }
    let t = Instant::now();
    let r = f();
    let n = t.elapsed().as_nanos() as u64;
    if server { &SERVER_SLICE } else { &CLIENT_SLICE }.fetch_add(n, Ordering::Relaxed);
    r
}

/// A tick (server) or frame (client) ended: book its slice, report every 400.
pub fn boundary(server: bool) {
    if !on() {
        return;
    }
    let (m, slice, what) = if server { (&SERVER, &SERVER_SLICE, "tick") } else { (&CLIENT, &CLIENT_SLICE, "frame") };
    let n = slice.swap(0, Ordering::Relaxed);
    m.nanos.fetch_add(n, Ordering::Relaxed);
    m.max.fetch_max(n, Ordering::Relaxed);
    let c = m.count.fetch_add(1, Ordering::Relaxed) + 1;
    if c % 400 == 0 {
        let total = m.nanos.swap(0, Ordering::Relaxed);
        let max = m.max.swap(0, Ordering::Relaxed);
        eprintln!("[Backpack] meter {what}: avg {:.4} ms, max {:.4} ms over 400", total as f64 / 400.0 / 1e6, max as f64 / 1e6);
    }
}
