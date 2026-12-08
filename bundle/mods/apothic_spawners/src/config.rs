//! `ASConfig`: the Java mod's file and keys, at `config/apotheosis/apothic_spawners.cfg`, read once; a missing file is
//! written with the defaults. Every value is the server's (Silk Level is also sent to clients in Java, for JEI's
//! text, which this port has no use for).

use mod_api::*;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub(crate) struct Config {
    pub silk_level: i32,
    pub silk_damage: i32,
    pub drop_empty: bool,
    pub despawn_delay: i32,
}

/// The Java mod reads `config/apotheosis/apothic_spawners.cfg`; a fork mod may write only its own files
/// (`<mod_id>/...` or `<mod_id>.<ext>`), so the same file and keys sit at `config/apothic_spawners.cfg`.
const FILE: &str = "apotheosis/apothic_spawners.cfg";

const DEFAULT: &str = "# Apotheosis Spawner Module Configuration

general {
    # The level of silk touch needed to harvest a spawner.  Set to -1 to disable, 0 to always drop.  The enchantment module can increase the max level of silk touch.
    # Synced.
    # Default: 1; Range: [-1 ~ 127]
    I:\"Spawner Silk Level\"=1

    # The durability damage dealt to an item that silk touches a spawner.
    # Server-authoritative.
    # Default: 100; Range: [0 ~ 100000]
    I:\"Spawner Silk Damage\"=100

    # If spawners should clear their contained entity when broken.
    # Server-authoritative.
    # Default: false
    B:\"Spawners Drop Empty\"=false

    # The time, in ticks, that spawner-spawned mobs will be prevented from despawning for after they have spawned.
    # Server-authoritative.
    # Default: 600; Range: [0 ~ 24000]
    I:\"Entity Despawn Delay\"=600
}
";

pub(crate) fn get(host: &dyn Host) -> Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    *CONFIG.get_or_init(|| parse(&read(host)))
}

fn read(host: &dyn Host) -> String {
    // `config/apotheosis/apothic_spawners.cfg`, as the Java mod (written with the defaults when missing).
    let path = host.config_dir().join(FILE);
    match std::fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, DEFAULT);
            DEFAULT.to_owned()
        }
    }
}

pub(crate) fn parse(text: &str) -> Config {
    let get = |key: &str, default: i64, lo: i64, hi: i64| -> i64 {
        text.lines()
            .find_map(|l| {
                let l = l.trim();
                l.strip_prefix(&format!("I:\"{key}\"=")).or_else(|| l.strip_prefix(&format!("B:\"{key}\"="))).map(str::trim)
            })
            .and_then(|v| match v {
                "true" => Some(1),
                "false" => Some(0),
                v => v.parse().ok(),
            })
            .unwrap_or(default)
            .clamp(lo, hi)
    };
    Config {
        silk_level: get("Spawner Silk Level", 1, -1, 127) as i32,
        silk_damage: get("Spawner Silk Damage", 100, 0, 100_000) as i32,
        drop_empty: get("Spawners Drop Empty", 0, 0, 1) == 1,
        despawn_delay: get("Entity Despawn Delay", 600, 0, 24_000) as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_java_ones() {
        let c = parse(DEFAULT);
        assert_eq!((c.silk_level, c.silk_damage, c.drop_empty, c.despawn_delay), (1, 100, false, 600));
        let c = parse("");
        assert_eq!((c.silk_level, c.silk_damage, c.drop_empty, c.despawn_delay), (1, 100, false, 600));
    }

    #[test]
    fn values_are_read_and_clamped_to_their_ranges() {
        let text = "I:\"Spawner Silk Level\"=-5\n  I:\"Spawner Silk Damage\"=999999\nB:\"Spawners Drop Empty\"=true\nI:\"Entity Despawn Delay\"=1200";
        let c = parse(text);
        assert_eq!((c.silk_level, c.silk_damage, c.drop_empty, c.despawn_delay), (-1, 100_000, true, 1200));
    }
}
