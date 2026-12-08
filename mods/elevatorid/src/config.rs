//! `Config.GENERAL`: the Java mod's options, in `config/elevatorid-common.toml` as there. Read once; a missing file is
//! written with the defaults. Server options: the server's own file decides.

use mod_api::*;
use std::sync::OnceLock;

pub(crate) struct Config {
    /// ElevatorBlockBase.isValidSpawn: off, nothing spawns on an elevator.
    pub mob_spawn: bool,
    pub same_color: bool,
    pub range: i32,
    pub activation_range: i32,
    pub precision_target: bool,
    pub reset_pitch_normal: bool,
    pub reset_pitch_directional: bool,
    pub use_xp: bool,
    pub xp_points: i32,
}

const FILE: &str = "elevatorid-common.toml";

const DEFAULT: &str = "\
# Elevator's options, as the Java mod's.
[General]
sameColor = false
range = 384
activationRange = 6
precisionTarget = true
mobSpawn = false
resetPitchNormal = false
resetPitchDirectional = true
useXP = false
XPPointsAmount = 1
";

pub(crate) fn get(host: &dyn Host) -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(|| parse(&read(host)))
}

fn read(host: &dyn Host) -> String {
    let path = host.config_dir().join(FILE);
    match std::fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => {
            let _ = std::fs::create_dir_all(host.config_dir());
            let _ = std::fs::write(&path, DEFAULT);
            DEFAULT.to_owned()
        }
    }
}

pub(crate) fn parse(text: &str) -> Config {
    let read = |key: &str| {
        text.lines().find_map(|line| {
            let (k, v) = line.split_once('=')?;
            (k.trim() == key).then(|| v.trim().to_owned())
        })
    };
    let flag = |key: &str, default: bool| read(key).and_then(|v| v.parse().ok()).unwrap_or(default);
    let int = |key: &str, default: i32| read(key).and_then(|v| v.parse().ok()).unwrap_or(default);
    Config {
        mob_spawn: flag("mobSpawn", false),
        same_color: flag("sameColor", false),
        range: int("range", 384).clamp(1, 4096),
        activation_range: int("activationRange", 6).clamp(1, 1024),
        precision_target: flag("precisionTarget", true),
        reset_pitch_normal: flag("resetPitchNormal", false),
        reset_pitch_directional: flag("resetPitchDirectional", true),
        use_xp: flag("useXP", false),
        xp_points: int("XPPointsAmount", 1).max(0),
    }
}
