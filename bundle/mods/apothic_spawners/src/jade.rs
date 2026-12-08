//! The Jade line (`SpawnerHwylaPlugin`: SpawnerClientProvider and SpawnerServerDataProvider) through the Jade fork's
//! provider API (`jade::`, ../jade-fork): over a spawner, "Hold Ctrl for Stats", and with Ctrl held the spawner's
//! stats. As in Java, Ctrl is read on the client and the stats come from the server: the client asks on
//! `apothic_spawners:stats` (at most four times a second), the server answers only for a spawner within 8 blocks of
//! the asking player, in their level, with the numbers; the client words them in its own language.

use crate::modifiers::{self, Lang};
use crate::stats::{self, FLAGS, Stats};
use mod_api::*;
use std::sync::Mutex;

pub(crate) const NET_STATS: &str = "apothic_spawners:stats";

#[derive(Default)]
pub(crate) struct Client {
    /// The spawner to ask about from the next client tick.
    ask: Option<[i32; 3]>,
    last_ask: Option<std::time::Instant>,
    /// The answer: the spawner, its lines, when it came.
    shown: Option<([i32; 3], Vec<String>, std::time::Instant)>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Client) -> T) -> T {
    let mut g = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Client::default))
}

#[cfg(feature = "jade")]
pub(crate) fn register() {
    jade::register_client(lines);
}

#[cfg(not(feature = "jade"))]
pub(crate) fn register() {}

#[cfg(feature = "jade")]
fn lines(host: &dyn ClientHost, target: &jade::Target, out: &mut Vec<jade::Line>) {
    let jade::Target::Block { pos, block, .. } = target else { return };
    if block != stats::SPAWNER {
        return;
    }
    let pos = *pos;
    if !(host.is_key_down("key.keyboard.left.control") || host.is_key_down("key.keyboard.right.control")) {
        let text = host.translate("misc.apothic_spawners.ctrl_stats").unwrap_or_else(|| "Hold Ctrl for Stats".to_owned());
        out.push(jade::Line::text(text));
        return;
    }
    let now = std::time::Instant::now();
    with(|c| {
        if c.last_ask.is_none_or(|t| now.duration_since(t).as_millis() >= 250) {
            c.last_ask = Some(now);
            c.ask = Some(pos);
        }
        if let Some((at, shown, when)) = &c.shown
            && *at == pos
            && now.duration_since(*when).as_secs() < 2
        {
            for l in shown {
                out.push(jade::Line::text(l.clone()));
            }
        }
    });
}

/// `client_tick_post`: send the question Jade's line queued.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    if let Some(p) = with(|c| c.ask.take()) {
        let _ = host.send_payload_to_server(&PayloadId(NET_STATS.into()), PayloadBytes(format!("{} {} {}", p[0], p[1], p[2]).into_bytes()));
    }
}

/// `net_from_client`: the server's answer, for a spawner near the asking player only.
pub(crate) fn from_client(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let v: Vec<i32> = text.split(' ').filter_map(|s| s.parse().ok()).collect();
    let [x, y, z] = v[..] else { return };
    let Some(p) = host.player(player) else { return };
    let Some(level) = p.level(host) else { return };
    let Some(at) = p.entity().position(host) else { return };
    let d: f64 = (0..3).map(|i| (at[i] - f64::from([x, y, z][i]) - 0.5).powi(2)).sum();
    if d > 64.0 {
        return;
    }
    let Some(be) = stats::spawner_at(host, level, [x, y, z]) else { return };
    let Some(data) = be.data(host) else { return };
    let s = stats::get(host, [x, y, z]).unwrap_or_else(|| Stats::for_range(stats::field(&data, "RequiredPlayerRange").unwrap_or(16)));
    let values = modifiers::vanilla_values(&data, &s);
    let flags: u32 = (0..FLAGS.len()).filter(|i| s.flags[*i]).map(|i| 1u32 << i).sum();
    let reply = format!(
        "{x} {y} {z} {} {} {} {} {} {} {} {flags} {}",
        values[0], values[1], values[2], values[3], values[4], values[5], s.initial_health, s.echoing
    );
    let _ = p.send_payload(host, &PayloadId(NET_STATS.into()), PayloadBytes(reply.into_bytes()));
}

/// `net_from_server`: the numbers, worded as `SpawnerStats.generateTooltip`.
pub(crate) fn from_server(host: &dyn ClientHost, data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let v: Vec<&str> = text.split(' ').collect();
    if v.len() != 12 {
        return;
    }
    let n = |i: usize| v[i].parse::<i32>().unwrap_or(0);
    let mut s = Stats::default();
    let values = [n(3), n(4), n(5), n(6), n(7), n(8)];
    s.initial_health = v[9].parse().unwrap_or(1.0);
    let flags = v[10].parse::<u32>().unwrap_or(0);
    for i in 0..FLAGS.len() {
        s.flags[i] = flags & (1 << i) != 0;
    }
    s.echoing = n(11);
    let lines = modifiers::stat_lines(&Lang::of(host), &values, &s);
    with(|c| c.shown = Some(([n(0), n(1), n(2)], lines, std::time::Instant::now())));
}
