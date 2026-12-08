//! Opt-in self-timing of AE2's own hooks, for the pack's performance budget (at most 0.1 ms a client frame and a
//! server tick over the game without AE2). Off unless the game was started with `AE2_PERF` in its environment; then
//! each span costs two clock reads. Every 1000 frames (client) and 200 server ticks, one line in `ae2-perf.log`:
//! the mean and worst time AE2 spent per frame or tick, and the mean per hook.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

#[derive(Clone, Copy)]
pub(crate) enum K {
    // Client, per frame.
    BeSubmit,
    Geometry,
    Gui,
    Screen,
    ClientTick,
    BeClientTick,
    // Server, per tick.
    LevelPre,
    LevelPost,
    BeTick,
    EntityTick,
    PlayerTick,
}
const N: usize = 11;
const NAMES: [&str; N] =
    ["be_submit", "geometry", "gui", "screen", "client_tick", "be_client_tick", "level_pre", "level_post", "be_tick", "entity_tick", "player_tick"];
const fn client(k: usize) -> bool {
    k < 6
}

static NS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static CALLS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
// [client, server]: this frame's/tick's sum, the window's sum and worst, frames/ticks in the window.
static CUR: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static SUM: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static WORST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static COUNT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("AE2_PERF").is_some())
}

pub(crate) struct Span(usize, Option<Instant>);

pub(crate) fn span(k: K) -> Span {
    Span(k as usize, on().then(Instant::now))
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some(t) = self.1 {
            let ns = t.elapsed().as_nanos() as u64;
            NS[self.0].fetch_add(ns, Relaxed);
            CALLS[self.0].fetch_add(1, Relaxed);
            CUR[usize::from(!client(self.0))].fetch_add(ns, Relaxed);
        }
    }
}

/// One client frame ended (the custom geometry pass, once a frame).
pub(crate) fn frame() {
    if on() {
        end(0, 1000);
    }
}

/// One server tick ended (the overworld's level tick).
pub(crate) fn tick() {
    if on() {
        end(1, 200);
    }
}

fn end(side: usize, every: u64) {
    let cur = CUR[side].swap(0, Relaxed);
    SUM[side].fetch_add(cur, Relaxed);
    WORST[side].fetch_max(cur, Relaxed);
    let n = COUNT[side].fetch_add(1, Relaxed) + 1;
    if n < every {
        return;
    }
    COUNT[side].store(0, Relaxed);
    let sum = SUM[side].swap(0, Relaxed);
    let worst = WORST[side].swap(0, Relaxed);
    let mut line = format!(
        "{} {n} {}: mean {:.4} ms, worst {:.4} ms;",
        if side == 0 { "client" } else { "server" },
        if side == 0 { "frames" } else { "ticks" },
        sum as f64 / n as f64 / 1e6,
        worst as f64 / 1e6
    );
    for k in (0..N).filter(|&k| client(k) == (side == 0)) {
        let ns = NS[k].swap(0, Relaxed);
        let calls = CALLS[k].swap(0, Relaxed);
        if calls > 0 {
            line += &format!(" {} {:.4} ms ({:.1} calls)", NAMES[k], ns as f64 / n as f64 / 1e6, calls as f64 / n as f64);
        }
    }
    if side == 1 {
        line += " | parts:";
        line += &subs_line(n);
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("ae2-perf.log") {
        let _ = writeln!(f, "{line}");
    }
}

/// A named part of a hook (not added to the frame's or tick's sum, which the hook's own span holds): listed after
/// the hooks on the server's line as `name mean (calls)`, per tick.
pub(crate) struct Sub(&'static str, Option<Instant>);

pub(crate) fn sub(name: &'static str) -> Sub {
    Sub(name, on().then(Instant::now))
}

static SUBS: std::sync::Mutex<Vec<(&'static str, u64, u64)>> = std::sync::Mutex::new(Vec::new());

impl Drop for Sub {
    fn drop(&mut self) {
        if let Some(t) = self.1 {
            let ns = t.elapsed().as_nanos() as u64;
            let mut subs = SUBS.lock().unwrap_or_else(|e| e.into_inner());
            match subs.iter_mut().find(|s| s.0 == self.0) {
                Some(s) => {
                    s.1 += ns;
                    s.2 += 1;
                }
                None => subs.push((self.0, ns, 1)),
            }
        }
    }
}

fn subs_line(n: u64) -> String {
    let mut subs = SUBS.lock().unwrap_or_else(|e| e.into_inner());
    let mut v: Vec<_> = subs.drain(..).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.iter().take(20).map(|(name, ns, c)| format!(" {name} {:.4} ({:.1})", *ns as f64 / n as f64 / 1e6, *c as f64 / n as f64)).collect()
}
