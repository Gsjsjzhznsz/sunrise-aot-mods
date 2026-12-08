//! Native Sunrise implementation of Gamma Utils.
//!
//! The pinned Sunrise API has no writable gamma or lightmap hook, so a small
//! native mixin (`src/mixins/brightness.rs`) scales `Renderer.gamma` at the
//! start of each visual tick. This crate owns the player-facing state: a mod
//! setting (0..=500, vanilla = 100), an enabled toggle, the key bindings, and
//! the chat messages. The mixin reads the current multiplier from
//! [`render_scale`].

pub mod gamma;

use std::sync::atomic::{AtomicU32, Ordering};

use mod_api::{
    ClientHost, Hooks, KeyAction, KeyConflictContext, KeyRegistration, Registrar, SettingSpec, Text,
};

use gamma::{GammaLimits, StepDirection};

const MOD_ID: &str = "gamma_utils_sunrise";
const SETTING_KEY: &str = "gamma";
const SETTING_ENABLED: &str = "enabled";
const SETTING_MESSAGES: &str = "show_messages";

const GAMMA_MIN: f32 = 0.0;
const GAMMA_MAX: f32 = 500.0;
const GAMMA_VANILLA: f32 = 100.0;
const GAMMA_STEP: f32 = 10.0;

const KEY_STEP_UP: &str = "gamma_step_up";
const KEY_STEP_DOWN: &str = "gamma_step_down";
const KEY_TOGGLE: &str = "gamma_toggle";

const DEFAULT_STEP_UP: &str = "key.keyboard.equal";
const DEFAULT_STEP_DOWN: &str = "key.keyboard.minus";
const DEFAULT_TOGGLE: &str = "key.keyboard.g";

/// The brightness multiplier the renderer should apply, as `f32` bits.
/// 1.0 means the player's vanilla slider is left untouched.
static RENDER_SCALE_BITS: AtomicU32 = AtomicU32::new(f32::to_bits(1.0));

/// The multiplier the native mixin applies to `Renderer.gamma`.
///
/// Disabled stores 1.0, so the game keeps the player's own brightness slider.
/// Called from the game thread by the mixin, and updated here by the hooks.
pub fn render_scale() -> f32 {
    f32::from_bits(RENDER_SCALE_BITS.load(Ordering::Relaxed))
}

fn publish(percent: f32) {
    RENDER_SCALE_BITS.store(
        gamma::brightness_scale(percent).to_bits(),
        Ordering::Relaxed,
    );
}

#[derive(Default)]
struct Mod;

impl Mod {
    fn limits() -> GammaLimits {
        GammaLimits::new(GAMMA_MIN, GAMMA_MAX)
    }

    /// The player's current gamma, read live from the registered setting.
    fn current(host: &dyn ClientHost) -> f32 {
        let value = host
            .setting_f64(SETTING_KEY)
            .map(|value| value as f32)
            .unwrap_or(GAMMA_MAX);
        Self::limits().clamp(value)
    }

    /// Whether the mod is currently applying its brightness level.
    fn enabled(host: &dyn ClientHost) -> bool {
        host.setting_bool(SETTING_ENABLED).unwrap_or(false)
    }

    /// Whether the player wants chat feedback from the mod.
    fn messages(host: &dyn ClientHost) -> bool {
        host.setting_bool(SETTING_MESSAGES).unwrap_or(true)
    }

    /// Mirror the setting into the mixin's shared scale. Disabled leaves the
    /// player's vanilla brightness exactly as it is.
    fn sync(host: &dyn ClientHost) {
        let percent = if Self::enabled(host) {
            Self::current(host)
        } else {
            GAMMA_VANILLA
        };
        publish(percent);
    }

    fn set_gamma(host: &dyn ClientHost, value: f32) {
        let value = Self::limits().clamp(value);
        host.set_setting(MOD_ID, SETTING_KEY, &format!("{value:.1}"));
        let percent = if Self::enabled(host) {
            value
        } else {
            GAMMA_VANILLA
        };
        publish(percent);
    }

    fn set_enabled(host: &dyn ClientHost, enabled: bool) {
        host.set_setting(
            MOD_ID,
            SETTING_ENABLED,
            if enabled { "true" } else { "false" },
        );
        let percent = if enabled {
            Self::current(host)
        } else {
            GAMMA_VANILLA
        };
        publish(percent);
    }

    fn announce(host: &mut dyn ClientHost, message: String) {
        if !Self::messages(host) {
            return;
        }
        let _ = host.chat_line(Text::literal(format!("[Gamma Utils] {message}")));
    }

    fn step(host: &mut dyn ClientHost, direction: StepDirection) {
        let current = Self::current(host);
        let next = gamma::step(current, GAMMA_STEP, direction, Self::limits());
        if next == current && Self::enabled(host) {
            return;
        }
        // Stepping is an explicit request to see the new level.
        if !Self::enabled(host) {
            Self::set_enabled(host, true);
        }
        Self::set_gamma(host, next);
        Self::announce(host, format!("Gamma: {next:.0}%"));
    }

    fn toggle(host: &mut dyn ClientHost) {
        let enable = !Self::enabled(host);
        Self::set_enabled(host, enable);

        if enable {
            Self::announce(host, "Gamma ON".to_string());
        } else {
            Self::announce(host, "Gamma OFF".to_string());
        }
    }

    /// Whether `physical`/`layout` is the key currently bound to `id`, or one of
    /// the action's aliases while the binding is still the default.
    fn pressed(
        host: &dyn ClientHost,
        id: &str,
        physical: &str,
        layout: &str,
        default_key: &str,
        aliases: &[&str],
    ) -> bool {
        let Some((bound, _)) = host.mod_key(MOD_ID, id) else {
            return false;
        };
        if bound == "key.keyboard.unknown" {
            return false;
        }
        if bound == physical || bound == layout {
            return true;
        }
        // The player rebound the action: only their key should act.
        if bound != default_key {
            return false;
        }
        aliases.iter().any(|key| *key == physical || *key == layout)
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &mod_api::RegistrationContext) {
        // Range arguments are (min, max, step, default). Vanilla gamma is 100.
        let _ = r.register_setting(
            SettingSpec::range(
                SETTING_KEY,
                "gamma_utils_sunrise.setting.gamma",
                GAMMA_MIN as f64,
                GAMMA_MAX as f64,
                1.0,
                GAMMA_MAX as f64,
            )
            .tooltip("gamma_utils_sunrise.setting.gamma.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::toggle(
                SETTING_ENABLED,
                "gamma_utils_sunrise.setting.enabled",
                false,
            )
            .tooltip("gamma_utils_sunrise.setting.enabled.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::toggle(
                SETTING_MESSAGES,
                "gamma_utils_sunrise.setting.messages",
                true,
            )
            .tooltip("gamma_utils_sunrise.setting.messages.tooltip"),
        );

        r.register_key_mapping(
            KeyRegistration::new(KEY_STEP_UP, DEFAULT_STEP_UP)
                .label("gamma_utils_sunrise.key.step_up")
                .category("gamma_utils_sunrise.key.category")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_STEP_DOWN, DEFAULT_STEP_DOWN)
                .label("gamma_utils_sunrise.key.step_down")
                .category("gamma_utils_sunrise.key.category")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_TOGGLE, DEFAULT_TOGGLE)
                .label("gamma_utils_sunrise.key.toggle")
                .category("gamma_utils_sunrise.key.category")
                .context(KeyConflictContext::InGame),
        );
    }

    /// Keep the mixin's scale current from the first tick in a world, including
    /// a value loaded from disk.
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPreEvent) {
        if host.playing() {
            Self::sync(host);
        }
    }

    /// The player changed one of the mod's settings on its Options page.
    fn setting_changed(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::SettingChangedEvent<'_>,
    ) {
        if event.key == SETTING_KEY || event.key == SETTING_ENABLED {
            Self::sync(host);
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InputKeyEvent<'_>) {
        // Releases are ignored. Presses drive G; presses and repeats drive the
        // step keys, and nothing acts while a screen covers the world.
        if !host.playing() {
            return;
        }
        let pressed = event.action == KeyAction::Press;
        let stepped = matches!(event.action, KeyAction::Press | KeyAction::Repeat);
        if !pressed && !stepped {
            return;
        }
        // `input_key` also fires while typing in chat, an anvil field or the mod
        // settings; the shortcuts must not eat those keys.
        if host.observed_screen_id().is_some() {
            return;
        }

        let layout = event.layout_key.unwrap_or("");
        if pressed && Self::pressed(host, KEY_TOGGLE, event.key, layout, DEFAULT_TOGGLE, &[]) {
            Self::toggle(host);
        } else if stepped
            && Self::pressed(
                host,
                KEY_STEP_UP,
                event.key,
                layout,
                DEFAULT_STEP_UP,
                &["key.keyboard.keypad.add"],
            )
        {
            Self::step(host, StepDirection::Increase);
        } else if stepped
            && Self::pressed(
                host,
                KEY_STEP_DOWN,
                event.key,
                layout,
                DEFAULT_STEP_DOWN,
                &["key.keyboard.keypad.subtract"],
            )
        {
            Self::step(host, StepDirection::Decrease);
        }
    }
}
