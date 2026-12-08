//! ConfigManager: the 1.7.10 defaults, overridable in `config/storagedrawers.cfg` (`key=value` lines, `#` comments),
//! with the same key names as the Java config (`fulldrawers1.baseStorage`, `upgrades.level2Mult`,
//! `controller.range`, `general.enableDrawerUI` ...). Read once per process.

use crate::data::Kind;
use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

static V: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Reads `config/storagedrawers.cfg` (once, from the first host that starts a game).
pub(crate) fn init(host: &dyn Host) {
    V.get_or_init(|| {
        let path = host.config_dir().join("storagedrawers.cfg");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        parse(&text)
    });
}

fn values() -> &'static HashMap<String, String> {
    static EMPTY: OnceLock<HashMap<String, String>> = OnceLock::new();
    V.get().unwrap_or_else(|| EMPTY.get_or_init(HashMap::new))
}

pub(crate) fn parse(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect()
}

fn int(key: &str, default: i32) -> i32 {
    values().get(&key.to_ascii_lowercase()).and_then(|v| v.parse().ok()).unwrap_or(default)
}

pub(crate) fn flag(key: &str, default: bool) -> bool {
    values().get(&key.to_ascii_lowercase()).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// `<block>.baseStorage`: stacks per slot before upgrades.
pub(crate) fn base_storage(kind: Kind) -> i32 {
    let name = kind.config_name();
    let default = match name {
        "fulldrawers1" => 32,
        "fulldrawers2" => 16,
        "fulldrawers4" => 8,
        "halfdrawers2" => 8,
        "halfdrawers4" => 4,
        _ => 16,
    };
    int(&format!("{name}.baseStorage"), default).max(1)
}

/// getStorageUpgradeMultiplier: level 1 (no upgrade) is 1; iron 2, gold 3, obsidian 5, diamond 8, emerald 13,
/// ruby 21, tanzanite 34.
pub(crate) fn storage_multiplier(level: u8) -> i32 {
    let default = match level {
        2 => 2,
        3 => 3,
        4 => 5,
        5 => 8,
        6 => 13,
        7 => 21,
        8 => 34,
        _ => 1,
    };
    if level < 2 {
        return 1;
    }
    int(&format!("upgrades.level{level}Mult"), default)
}

pub(crate) fn controller_range() -> i32 {
    int("controller.range", 12)
}

pub(crate) fn controller_max_drawers() -> i32 {
    int("controller.maxDrawers", 2048)
}

pub(crate) fn drawer_ui() -> bool {
    flag("general.enableDrawerUI", true)
}

pub(crate) fn invert_shift() -> bool {
    flag("general.invertShift", false)
}

pub(crate) fn render_storage_upgrades() -> bool {
    flag("general.renderStorageUpgrades", true)
}

/// `breakDrawerDropMode`: default (stacks), merge, destroy (over 4096 voided), mixed.
pub(crate) fn drop_mode() -> String {
    values().get("general.breakdrawerdropmode").cloned().unwrap_or_else(|| "default".to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses() {
        let v = super::parse("# c\nfulldrawers1.baseStorage = 64\n\nupgrades.level2Mult=4\n");
        assert_eq!(v.get("fulldrawers1.basestorage").map(String::as_str), Some("64"));
        assert_eq!(v.get("upgrades.level2mult").map(String::as_str), Some("4"));
    }
}
