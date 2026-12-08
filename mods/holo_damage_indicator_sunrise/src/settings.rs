//! Sunrise client-setting registration and reads.
//!
//! The original mod had 21 options. Sunrise has no string setting kind, so the
//! three format templates are read from the client TOML config in [`crate::formats`];
//! the remaining 18 are ordinary settings here.

use crate::config::{AnimationKind, Config, DamageSourceFilter, ranges};
use crate::formats;
use mod_api::{ClientHost, Registrar, SettingSpec};

/// Mod id, also the settings/config namespace.
pub const MOD_ID: &str = "holo_damage_indicator_sunrise";
/// GUI layer used for indicators.
pub const GUI_LAYER: &str = "holo_damage_indicator_sunrise:indicators";

const LABELS: &str = "holo_damage_indicator_sunrise.settings.";

const DAMAGE_SOURCE_OPTIONS: [&str; 3] = [
    "holo_damage_indicator_sunrise.settings.damage_source.self",
    "holo_damage_indicator_sunrise.settings.damage_source.player",
    "holo_damage_indicator_sunrise.settings.damage_source.all",
];
const DAMAGE_ANIMATION_OPTIONS: [&str; 4] = [
    "holo_damage_indicator_sunrise.settings.damage_animation.stationary",
    "holo_damage_indicator_sunrise.settings.damage_animation.rise",
    "holo_damage_indicator_sunrise.settings.damage_animation.arc",
    "holo_damage_indicator_sunrise.settings.damage_animation.zoom_out",
];
const HEAL_ANIMATION_OPTIONS: [&str; 4] = [
    "holo_damage_indicator_sunrise.settings.heal_animation.stationary",
    "holo_damage_indicator_sunrise.settings.heal_animation.rise",
    "holo_damage_indicator_sunrise.settings.heal_animation.arc",
    "holo_damage_indicator_sunrise.settings.heal_animation.zoom_out",
];

fn label(key: &str) -> String {
    format!("{LABELS}{key}")
}

fn tooltip(key: &str) -> String {
    format!("{LABELS}{key}.tooltip")
}

fn toggle(key: &str, default: bool) -> SettingSpec {
    SettingSpec::toggle(key, label(key), default).tooltip(tooltip(key))
}

fn int_range(key: &str, min: i64, max: i64, default: i64) -> SettingSpec {
    SettingSpec::range(key, label(key), min as f64, max as f64, 1.0, default as f64)
        .tooltip(tooltip(key))
}

fn float_range(key: &str, min: f64, max: f64, step: f64, default: f64) -> SettingSpec {
    SettingSpec::range(key, label(key), min, max, step, default).tooltip(tooltip(key))
}

/// Registers every setting that can be shown on the Options > Mods page.
pub fn register(registrar: &mut dyn Registrar) {
    let specs = [
        toggle("enable_indicator", true),
        toggle("render_in_front", true),
        toggle("shadow", true),
        toggle("background", false),
        toggle("disable_self", true),
        int_range(
            "render_distance",
            ranges::RENDER_DISTANCE.0,
            ranges::RENDER_DISTANCE.1,
            30,
        ),
        int_range(
            "decimal_places",
            ranges::DECIMAL_PLACES.0,
            ranges::DECIMAL_PLACES.1,
            1,
        ),
        toggle("damage_enable", true),
        SettingSpec::choice(
            "damage_source",
            label("damage_source"),
            DAMAGE_SOURCE_OPTIONS,
            2,
        )
        .tooltip(tooltip("damage_source")),
        SettingSpec::choice(
            "damage_animation",
            label("damage_animation"),
            DAMAGE_ANIMATION_OPTIONS,
            3,
        )
        .tooltip(tooltip("damage_animation")),
        int_range(
            "damage_lifetime",
            ranges::LIFETIME.0,
            ranges::LIFETIME.1,
            30,
        ),
        float_range(
            "damage_offset",
            ranges::OFFSET.0,
            ranges::OFFSET.1,
            0.05,
            1.0,
        ),
        float_range("damage_scale", ranges::SCALE.0, ranges::SCALE.1, 0.05, 1.0),
        toggle("heal_enable", true),
        SettingSpec::choice(
            "heal_animation",
            label("heal_animation"),
            HEAL_ANIMATION_OPTIONS,
            1,
        )
        .tooltip(tooltip("heal_animation")),
        int_range("heal_lifetime", ranges::LIFETIME.0, ranges::LIFETIME.1, 30),
        float_range("heal_offset", ranges::OFFSET.0, ranges::OFFSET.1, 0.05, 1.0),
        float_range("heal_scale", ranges::SCALE.0, ranges::SCALE.1, 0.05, 1.0),
    ];
    for spec in specs {
        let _ = registrar.register_setting(spec);
    }
}

/// Reads all settings, falling back to the original mod's defaults.
pub fn read(host: &dyn ClientHost) -> Config {
    let defaults = Config::default();
    let bool_setting = |key: &str, default: bool| host.setting_bool(key).unwrap_or(default);
    let float_setting = |key: &str, default: f64| host.setting_f64(key).unwrap_or(default);
    let int_setting = |key: &str, default: u32| float_setting(key, default as f64).round() as u32;
    let choice_setting =
        |key: &str, default: usize| host.setting_choice(key).unwrap_or(default as u32) as usize;
    let formats = formats::current();

    Config {
        enable_indicator: bool_setting("enable_indicator", defaults.enable_indicator),
        render_in_front: bool_setting("render_in_front", defaults.render_in_front),
        shadow: bool_setting("shadow", defaults.shadow),
        background: bool_setting("background", defaults.background),
        disable_self: bool_setting("disable_self", defaults.disable_self),
        render_distance: int_setting("render_distance", defaults.render_distance),
        decimal_places: int_setting("decimal_places", defaults.decimal_places),
        damage_enable: bool_setting("damage_enable", defaults.damage_enable),
        damage_source: DamageSourceFilter::from_choice_index(choice_setting(
            "damage_source",
            defaults.damage_source.choice_index(),
        )),
        damage_animation: AnimationKind::from_choice_index(choice_setting(
            "damage_animation",
            defaults.damage_animation.choice_index(),
        )),
        damage_format: formats.damage_format,
        crit_damage_format: formats.crit_damage_format,
        damage_lifetime: int_setting("damage_lifetime", defaults.damage_lifetime),
        damage_offset: float_setting("damage_offset", defaults.damage_offset as f64) as f32,
        damage_scale: float_setting("damage_scale", defaults.damage_scale as f64) as f32,
        heal_enable: bool_setting("heal_enable", defaults.heal_enable),
        heal_format: formats.heal_format,
        heal_animation: AnimationKind::from_choice_index(choice_setting(
            "heal_animation",
            defaults.heal_animation.choice_index(),
        )),
        heal_lifetime: int_setting("heal_lifetime", defaults.heal_lifetime),
        heal_offset: float_setting("heal_offset", defaults.heal_offset as f64) as f32,
        heal_scale: float_setting("heal_scale", defaults.heal_scale as f64) as f32,
    }
}
