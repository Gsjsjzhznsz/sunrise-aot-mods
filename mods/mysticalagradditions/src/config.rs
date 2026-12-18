//! The Common config, `mysticalagradditions-common.toml` (upstream `config/ModConfigs.java`): four options with 9.0.5's names, defaults and ranges.

use crate::{runtime, seam};
use mod_api::{ConfigEvent, ConfigKind, ConfigListener, ConfigSnapshot, ConfigSpec};
use std::sync::{Arc, RwLock};

/// The file written when it is missing.
const DEFAULT_TEXT: &str = "\
[General]
witheringSoulChance = 0.35     # 0.0 - 1.0
dragonScalesAmount = 8         # 0 - 64
fertilizableTier6Crops = false
essenceAppleDuration = 180   # 1 - 2147483647
";

/// The one table the keys live in.
const TABLE: &str = "General";

/// The four options whose behaviour exists, with 9.0.5's defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Config {
    /// `witheringSoulChance`, 0.0 to 1.0.
    pub(crate) withering_soul_chance: f64,
    /// `dragonScalesAmount`, 0 to 64.
    pub(crate) dragon_scales_amount: u32,
    /// `fertilizableTier6Crops`.
    pub(crate) fertilizable_tier6_crops: bool,
    /// `essenceAppleDuration` in seconds, 1 to `i32::MAX`.
    pub(crate) essence_apple_duration: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            withering_soul_chance: runtime::WITHERING_SOUL_CHANCE,
            dragon_scales_amount: runtime::DRAGON_SCALES_AMOUNT,
            fertilizable_tier6_crops: false,
            essence_apple_duration: seam::APPLE_DEFAULT_SECONDS,
        }
    }
}

/// The live snapshot, replaced only by a file that parses.
static CURRENT: RwLock<Config> = RwLock::new(Config {
    withering_soul_chance: runtime::WITHERING_SOUL_CHANCE,
    dragon_scales_amount: runtime::DRAGON_SCALES_AMOUNT,
    fertilizable_tier6_crops: false,
    essence_apple_duration: seam::APPLE_DEFAULT_SECONDS,
});

/// The current snapshot.
pub(crate) fn current() -> Config {
    *CURRENT
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Read the four keys of the `[General]` table; a missing key keeps its default, an unknown key is ignored.
fn parse(text: &str) -> Result<Config, String> {
    let mut config = Config::default();
    let mut in_table = false;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            in_table = header.strip_suffix(']').map(str::trim) == Some(TABLE);
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !in_table {
            continue;
        }
        let (key, value) = (key.trim(), value.trim());
        match key {
            "witheringSoulChance" => {
                config.withering_soul_chance = value
                    .parse::<f64>()
                    .ok()
                    .filter(|chance| (0.0..=1.0).contains(chance))
                    .ok_or_else(|| refused(key, value, "a number from 0.0 to 1.0"))?;
            }
            "dragonScalesAmount" => {
                config.dragon_scales_amount = value
                    .parse::<u32>()
                    .ok()
                    .filter(|amount| *amount <= 64)
                    .ok_or_else(|| refused(key, value, "a whole number from 0 to 64"))?;
            }
            "fertilizableTier6Crops" => {
                config.fertilizable_tier6_crops = value
                    .parse::<bool>()
                    .map_err(|_| refused(key, value, "true or false"))?;
            }
            "essenceAppleDuration" => {
                config.essence_apple_duration = value
                    .parse::<i32>()
                    .ok()
                    .filter(|seconds| *seconds >= 1)
                    .ok_or_else(|| refused(key, value, "a whole number from 1 to 2147483647"))?;
            }
            _ => {}
        }
    }
    Ok(config)
}

fn refused(key: &str, value: &str, expected: &str) -> String {
    format!("{key} = {value} is refused: expected {expected}; keeping the previous value")
}

/// Loading and reloading replace the snapshot; a bad file is reported and the previous one stays.
fn on_event(event: ConfigEvent<'_>, snapshot: &ConfigSnapshot) -> Result<(), String> {
    if let ConfigEvent::Loading(_) | ConfigEvent::Reloading(_) = event {
        let parsed = parse(&snapshot.text).map_err(|message| {
            let error = format!("{}: {message}", snapshot.file.display());
            // The pinned client installs no `log` backend, so the engine's report of this Err never prints.
            eprintln!("{}: {error}", crate::seam::NAMESPACE);
            error
        })?;
        *CURRENT
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = parsed;
    }
    Ok(())
}

/// Declare the Common config file.
pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let listener: Arc<ConfigListener> = Arc::new(on_event);
    // The registrar logs a refused registration itself.
    let _ = r.register_config(
        ConfigSpec::new(ConfigKind::Common, DEFAULT_TEXT),
        Some(listener),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_documented_ones() {
        let defaults = Config::default();
        assert_eq!(defaults.withering_soul_chance, 0.35);
        assert_eq!(defaults.dragon_scales_amount, 8);
        assert!(!defaults.fertilizable_tier6_crops);
        assert_eq!(defaults.essence_apple_duration, 180);
        assert_eq!(defaults.essence_apple_duration, seam::APPLE_DEFAULT_SECONDS);
        assert_eq!(parse(DEFAULT_TEXT), Ok(defaults));
        assert_eq!(
            defaults.withering_soul_chance,
            runtime::WITHERING_SOUL_CHANCE
        );
        assert_eq!(defaults.dragon_scales_amount, runtime::DRAGON_SCALES_AMOUNT);
    }

    #[test]
    fn a_value_is_read_from_the_general_table() {
        let text = "witheringSoulChance = 0.9\n[General]\n  witheringSoulChance = 1.0 # always\n\
                    dragonScalesAmount = 64\nfertilizableTier6Crops = true\nessenceAppleDuration = 30\n[Other]\ndragonScalesAmount = 1\n";
        assert_eq!(
            parse(text),
            Ok(Config {
                withering_soul_chance: 1.0,
                dragon_scales_amount: 64,
                fertilizable_tier6_crops: true,
                essence_apple_duration: 30,
            })
        );
    }

    #[test]
    fn an_out_of_range_value_is_refused_naming_the_key() {
        for (line, key) in [
            ("witheringSoulChance = 7", "witheringSoulChance"),
            ("witheringSoulChance = -0.1", "witheringSoulChance"),
            ("witheringSoulChance = nan", "witheringSoulChance"),
            ("witheringSoulChance = often", "witheringSoulChance"),
            ("dragonScalesAmount = 65", "dragonScalesAmount"),
            ("dragonScalesAmount = -1", "dragonScalesAmount"),
            ("fertilizableTier6Crops = 1", "fertilizableTier6Crops"),
            ("essenceAppleDuration = 0", "essenceAppleDuration"),
            ("essenceAppleDuration = -1", "essenceAppleDuration"),
            ("essenceAppleDuration = 2147483648", "essenceAppleDuration"),
            ("essenceAppleDuration = abc", "essenceAppleDuration"),
            ("essenceAppleDuration = 1.5", "essenceAppleDuration"),
        ] {
            let error = parse(&format!("[General]\n{line}\n")).unwrap_err();
            assert!(error.contains(key), "{line}: {error}");
        }
    }

    #[test]
    fn the_largest_duration_is_accepted() {
        let config = parse("[General]\nessenceAppleDuration = 2147483647\n").unwrap();
        assert_eq!(config.essence_apple_duration, i32::MAX);
    }

    #[test]
    fn an_unknown_key_is_ignored() {
        let text =
            "[General]\ndragonScalesBonus = 600\nunrelated\n[Other]\nwitheringSoulChance = 7\n";
        assert_eq!(parse(text), Ok(Config::default()));
    }

    #[test]
    fn a_missing_key_keeps_its_default() {
        let text = "[General]\ndragonScalesAmount = 3\n";
        assert_eq!(
            parse(text),
            Ok(Config {
                dragon_scales_amount: 3,
                ..Config::default()
            })
        );
        assert_eq!(parse(""), Ok(Config::default()));
    }
}
