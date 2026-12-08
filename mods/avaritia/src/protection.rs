//! Vanilla spawn protection for the blocks this mod changes on a player's behalf (the hammer's and destroyer's
//! area, the axe's felling and grass swap, the Gaping Void's destruction and collapse).
//!
//! 26.3's `DedicatedServer.isUnderSpawnProtection(level, pos, player)` (the integrated server's is always false):
//! false when the level isn't the one the world spawn is in, when the op list is empty, when the player is an
//! operator, or when `spawn-protection` is 0 or less; else true for a block whose x and z are both within the
//! radius of the world spawn (a square, any height).
//!
//! Sunrise (814d486) checks it for a player's own dig and use, but its API has no ask for it (`PlayerRef::
//! destroy_block` breaks inside the radius, `break_canceled` doesn't answer it). The parts are public, so the rule is
//! rebuilt here from them: `Host::dist` (a dedicated server), `LevelRef::respawn_data` (the world spawn and its
//! level), and the dedicated server's own files, which it reads from its working folder (this mod's too, as a
//! native library in its process): `server.properties`' `spawn-protection`, read once as the server reads it at
//! start, and `ops.json`, which the server writes on every `/op` and `/deop` and which is read again when it changes.

use mod_api::*;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// `DedicatedServerProperties.spawnProtection`'s default.
const DEFAULT_RADIUS: i32 = 16;

/// What `isUnderSpawnProtection` reads, once the server is known to be a dedicated one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Facts<'a> {
    /// `getSpawnProtectionRadius`: `spawn-protection`.
    pub radius: i32,
    /// `getPlayerList().getOps().isEmpty()`.
    pub no_ops: bool,
    /// `getPlayerList().isOp(player)`.
    pub is_op: bool,
    /// The level the block is in.
    pub level: &'a str,
    /// `level.getRespawnData()`: the world spawn's level and block. None before the world chose one.
    pub spawn: Option<(&'a str, [i32; 3])>,
}

/// `DedicatedServer.isUnderSpawnProtection`, for a block at `pos`.
pub(crate) fn under_spawn_protection(f: Facts<'_>, pos: [i32; 3]) -> bool {
    let Some((spawn_level, spawn)) = f.spawn else { return false };
    if f.level != spawn_level || f.no_ops || f.is_op || f.radius <= 0 {
        return false;
    }
    let dx = pos[0].abs_diff(spawn[0]);
    let dz = pos[2].abs_diff(spawn[2]);
    dx.max(dz) <= f.radius as u32
}

/// `spawn-protection` of a `server.properties` text: `Settings.get(key, Integer::parseInt, default)` reads the
/// default for a missing or unparsable value. Lines are `java.util.Properties` lines (`#`/`!` comments, `=` or `:`
/// or a space between key and value, whitespace around both dropped); continuation lines and escapes are not
/// needed for this key's line.
pub(crate) fn radius_of(properties: &str) -> i32 {
    let mut found = None;
    for line in properties.lines() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let end = line.find(['=', ':', ' ', '\t']).unwrap_or(line.len());
        if &line[..end] != "spawn-protection" {
            continue;
        }
        let rest = line[end..].trim_start_matches([' ', '\t']);
        let rest = rest.strip_prefix(['=', ':']).unwrap_or(rest);
        // The last line for a key wins, as `Properties.load` puts each in turn.
        found = Some(rest.trim().parse::<i32>().unwrap_or(DEFAULT_RADIUS));
    }
    found.unwrap_or(DEFAULT_RADIUS)
}

/// The operators' UUIDs in an `ops.json` text (`[{"uuid": "…", "name": "…", "level": 4, …}, …]`), as the
/// `"uuid"` strings that parse. A file that isn't such a list gives none.
pub(crate) fn ops_of(json: &str) -> HashSet<u128> {
    let mut ops = HashSet::new();
    let mut rest = json;
    while let Some(at) = rest.find("\"uuid\"") {
        rest = &rest[at + 6..];
        let after = rest.trim_start();
        let Some(after) = after.strip_prefix(':') else { continue };
        let after = after.trim_start();
        let Some(after) = after.strip_prefix('"') else { continue };
        let Some(close) = after.find('"') else { break };
        if let Some(uuid) = parse_uuid(&after[..close]) {
            ops.insert(uuid);
        }
        rest = &after[close + 1..];
    }
    ops
}

/// A UUID's text (`8-4-4-4-12` hex digits, dashes optional) as the number `PlayerRef::uuid` gives.
fn parse_uuid(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|&c| c != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

/// `spawn-protection`, read on first use (a dedicated server reads its properties once, at start).
static RADIUS: Mutex<Option<i32>> = Mutex::new(None);

/// `ops.json` as last read: when it was last looked at, the modification time it had (`None`: no file), its ops.
static OPS: Mutex<Option<(Instant, Option<SystemTime>, HashSet<u128>)>> = Mutex::new(None);

/// How long a look at `ops.json` stands: an area break asks for every block, and must not stat the file each time.
const OPS_RECHECK: Duration = Duration::from_secs(1);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn radius() -> i32 {
    *lock(&RADIUS).get_or_insert_with(|| {
        // No file: the server wrote one with the defaults before it started.
        std::fs::read_to_string("server.properties").map_or(DEFAULT_RADIUS, |text| radius_of(&text))
    })
}

/// Whether `ops.json` names no one, and whether it names `uuid`. Read again when its modification time changes.
fn ops(uuid: u128) -> (bool, bool) {
    let path = Path::new("ops.json");
    let mut ops = lock(&OPS);
    let now = Instant::now();
    let stale = ops.as_ref().is_none_or(|(looked, _, _)| now.duration_since(*looked) >= OPS_RECHECK);
    if stale {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        match ops.as_mut() {
            Some((looked, at, _)) if *at == modified => *looked = now,
            _ => {
                let list = std::fs::read_to_string(path).map(|t| ops_of(&t)).unwrap_or_default();
                *ops = Some((now, modified, list));
            }
        }
    }
    let Some((_, _, list)) = ops.as_ref() else { return (true, false) };
    (list.is_empty(), list.contains(&uuid))
}

/// `isUnderSpawnProtection(player.level(), pos, player)`: whether spawn protection keeps `player` from changing the
/// block at `pos` in their level. Always false off a dedicated server.
pub(crate) fn protects(host: &dyn Host, player: PlayerRef, pos: [i32; 3]) -> bool {
    if host.dist() != Dist::DedicatedServer {
        return false;
    }
    let radius = radius();
    if radius <= 0 {
        return false;
    }
    let Some(level) = player.level(host) else { return false };
    let Some(respawn) = level.respawn_data(host) else { return false };
    let Some(level_id) = level.dimension().id(host) else { return false };
    let spawn_level = respawn.position.dimension().to_string();
    if level_id != spawn_level {
        return false;
    }
    let p = respawn.position.pos();
    // Outside the square nothing is protected: answer before touching ops.json.
    if pos[0].abs_diff(p.x).max(pos[2].abs_diff(p.z)) > radius as u32 {
        return false;
    }
    let (no_ops, is_op) = ops(player.uuid());
    under_spawn_protection(
        Facts { radius, no_ops, is_op, level: level_id, spawn: Some((&spawn_level, [p.x, p.y, p.z])) },
        pos,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts<'static> {
        Facts {
            radius: 16,
            no_ops: false,
            is_op: false,
            level: "minecraft:overworld",
            spawn: Some(("minecraft:overworld", [0, 64, 0])),
        }
    }

    #[test]
    fn a_square_of_the_radius_around_the_spawn_at_any_height() {
        let f = facts();
        assert!(under_spawn_protection(f, [0, 64, 0]));
        assert!(under_spawn_protection(f, [16, -64, -16]));
        assert!(under_spawn_protection(f, [-16, 319, 16]));
        assert!(!under_spawn_protection(f, [17, 64, 0]));
        assert!(!under_spawn_protection(f, [0, 64, -17]));
        let off = Facts { spawn: Some(("minecraft:overworld", [100, 70, -40])), radius: 1, ..f };
        assert!(under_spawn_protection(off, [101, 0, -39]));
        assert!(!under_spawn_protection(off, [102, 70, -40]));
    }

    #[test]
    fn no_protection_without_ops_for_an_op_or_without_a_radius() {
        let f = facts();
        assert!(!under_spawn_protection(Facts { no_ops: true, ..f }, [0, 64, 0]));
        assert!(!under_spawn_protection(Facts { is_op: true, ..f }, [0, 64, 0]));
        assert!(!under_spawn_protection(Facts { radius: 0, ..f }, [0, 64, 0]));
        assert!(!under_spawn_protection(Facts { radius: -3, ..f }, [0, 64, 0]));
        // Radius 0 is off, not a single block (`<= 0` returns false first).
    }

    #[test]
    fn only_in_the_level_the_spawn_is_in() {
        let f = facts();
        assert!(!under_spawn_protection(Facts { level: "minecraft:the_nether", ..f }, [0, 64, 0]));
        let end_spawn = Facts { level: "minecraft:the_end", spawn: Some(("minecraft:the_end", [0, 64, 0])), ..f };
        assert!(under_spawn_protection(end_spawn, [3, 64, 3]));
        assert!(!under_spawn_protection(Facts { spawn: None, ..f }, [0, 64, 0]));
    }

    #[test]
    fn far_coordinates_do_not_overflow() {
        let f = Facts { spawn: Some(("minecraft:overworld", [i32::MAX, 0, i32::MIN])), ..facts() };
        assert!(!under_spawn_protection(f, [i32::MIN, 0, i32::MAX]));
        assert!(under_spawn_protection(f, [i32::MAX - 16, 0, i32::MIN + 16]));
    }

    #[test]
    fn the_radius_from_server_properties() {
        assert_eq!(radius_of(""), 16);
        assert_eq!(radius_of("#Minecraft server properties\nspawn-protection=0\n"), 0);
        assert_eq!(radius_of("spawn-protection = 32\r\nmotd=x"), 32);
        assert_eq!(radius_of("spawn-protection:5"), 5);
        assert_eq!(radius_of("spawn-protection=abc"), 16);
        assert_eq!(radius_of("# spawn-protection=3\nspawn-protection-x=4"), 16);
        assert_eq!(radius_of("spawn-protection=3\nspawn-protection=7"), 7);
        assert_eq!(radius_of("spawn-protection=-1"), -1);
    }

    #[test]
    fn operators_from_ops_json() {
        let json = r#"[
  {
    "uuid": "069a79f4-44e9-4726-a5be-fca90e38aaf5",
    "name": "Notch",
    "level": 4,
    "bypassesPlayerLimit": false
  },
  {"uuid":"853c80ef3c3749fdaa49938b674adae6","name":"jeb_","level":2,"bypassesPlayerLimit":true}
]"#;
        let ops = ops_of(json);
        assert_eq!(ops.len(), 2);
        assert!(ops.contains(&0x069a79f4_44e9_4726_a5be_fca90e38aaf5));
        assert!(ops.contains(&0x853c80ef_3c37_49fd_aa49_938b674adae6));
        assert!(ops_of("[]").is_empty());
        assert!(ops_of("").is_empty());
        assert!(ops_of(r#"[{"uuid": "not-a-uuid"}]"#).is_empty());
    }
}
