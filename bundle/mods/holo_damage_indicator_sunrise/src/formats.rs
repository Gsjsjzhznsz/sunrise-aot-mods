//! Format strings from the client TOML config.
//!
//! Sunrise settings have no string kind, so the three user-editable format
//! templates live in `config/holo_damage_indicator_sunrise-client.toml` instead of
//! the Options > Mods page. This module owns the default file text and a tiny
//! parser for the three known keys.

use std::sync::{OnceLock, RwLock};

/// The three configurable text templates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatConfig {
    pub damage_format: String,
    pub crit_damage_format: String,
    pub heal_format: String,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            damage_format: "&c-{dmg}".to_owned(),
            crit_damage_format: "&c&l-{dmg}".to_owned(),
            heal_format: "§a+{heal}".to_owned(),
        }
    }
}

/// Default contents of the generated client config file.
pub fn default_config_text() -> &'static str {
    "damage_format = \"&c-{dmg}\"\n\
     crit_damage_format = \"&c&l-{dmg}\"\n\
     heal_format = \"§a+{heal}\"\n"
}

static FORMAT_CONFIG: OnceLock<RwLock<FormatConfig>> = OnceLock::new();

fn state() -> &'static RwLock<FormatConfig> {
    FORMAT_CONFIG.get_or_init(|| RwLock::new(FormatConfig::default()))
}

/// Returns a snapshot of the current format strings.
pub fn current() -> FormatConfig {
    state()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Replaces the current format strings from a config file's text.
pub fn replace(text: &str) {
    let parsed = parse(text);
    *state()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = parsed;
}

/// Parses the small TOML subset used by this mod's config file.
pub fn parse(text: &str) -> FormatConfig {
    let mut config = FormatConfig::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(value) = parse_string(value.trim_start()) else {
            continue;
        };
        match key.trim() {
            "damage_format" => config.damage_format = value,
            "crit_damage_format" => config.crit_damage_format = value,
            "heal_format" => config.heal_format = value,
            _ => {}
        }
    }
    config
}

fn parse_string(value: &str) -> Option<String> {
    let quote = value.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    let mut closed = false;
    for ch in value[quote.len_utf8()..].chars() {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            escaped = false;
            continue;
        }
        if quote == '"' && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == quote {
            closed = true;
            break;
        }
        out.push(ch);
    }
    closed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_text_parses_to_defaults() {
        assert_eq!(parse(default_config_text()), FormatConfig::default());
    }

    #[test]
    fn parses_custom_strings_and_ignores_unknown_keys() {
        let config = parse(
            "# formats\n\
             damage_format = \"&e-{dmg}\"\n\
             unknown = \"ignored\"\n\
             heal_format = '§b+{heal}'\n",
        );
        assert_eq!(config.damage_format, "&e-{dmg}");
        assert_eq!(config.heal_format, "§b+{heal}");
        assert_eq!(config.crit_damage_format, "&c&l-{dmg}");
    }

    #[test]
    fn malformed_values_keep_defaults() {
        let config = parse("damage_format = not_a_string\n");
        assert_eq!(config.damage_format, "&c-{dmg}");
    }
}
