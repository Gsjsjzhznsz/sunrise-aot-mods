//! `no_way` — Sunrise port of [No Waypoints/Locator Bar](https://github.com/litetex-oss/mcm-no-way)
//! (litetex-oss/mcm-no-way, Apache-2.0) 1:1.
//!
//! The original is a Fabric mod (Minecraft 26.3/26.4, `net.litetex.noway`) that disables the
//! Waypoints/Locator Bar feature:
//!
//! - Server side: every method of `ServerWaypointManager` is cancelled at `HEAD`
//!   (`trackWaypoint`, `updateWaypoint`, `untrackWaypoint`, `addPlayer`, `updatePlayer`,
//!   `removePlayer`, `breakAllConnections`, `remakeConnections`) and `isLocatorBarEnabledFor`
//!   returns `false`; `LivingEntity.isTransmittingWaypoint` and `ServerPlayer.isReceivingWaypoints`
//!   return `false`. Nothing is tracked and the `locator_bar` gamerule has no effect.
//! - Client side: `Hud.nextContextualInfoState` wraps `ClientWaypointManager.hasWaypoints()` with
//!   `!alwaysHideLocatorBar && original`; an F10 keybind (`no-way.toggle-always-hide-locator-bar`,
//!   `KeyMapping.Category.MISC`) toggles `alwaysHideLocatorBar` in `no-way.json5` and says the
//!   change in chat.
//!
//! Sunrise folds `ServerWaypointManager` and the transmitters/receivers into one per-tick glue
//! method, `ServerGame::lan_update_waypoints` (`crates/sunrise-gameplay/src/game/network/
//! lan_waypoints.rs` since the gameplay-crates refactor; see the game's `tools/port_map` for the
//! `ServerWaypointManager.*` mapping). Cancelling it at HEAD is this port's equivalent of the
//! original's nine cancellations: no player is ever tracked as a transmitter or receiver, no
//! manager ticks, and no waypoint packet is sent, so the `locator_bar` gamerule has no effect.
//!
//! The client gate is a hook, not a mixin: `gui_layer_pre` (NeoForge's
//! `RenderGuiLayerEvent.Pre`) cancels the `minecraft:contextual_info_bar` layer while the gate is
//! on and the server tracks waypoints (`ClientViewClientHost::has_waypoints` — the same fact the
//! HUD's contextual bar reads, per the API reference). Waypoint packets keep updating the client
//! while hidden, so toggling reveals current waypoints at once, as the original's per-frame gate
//! does. One 1:1 delta: the original makes the jump/experience bar take the locator bar's place;
//! here the row is left empty while hidden on a waypoint-tracking server, because on 814d486 the
//! decision itself (`ClientGame::contextual_bar`, vanilla's private `Hud.nextContextualInfoState`)
//! carries no replacement slot (E_MIXIN_NOT_REPLACEABLE) and the API does not expose which bar the
//! HUD shows, so the gate hooks the layer instead of the decision.
//!
//! Hooks (looked up, not guessed):
//! - `gui_layer_pre` (NeoForge `RenderGuiLayerEvent.Pre`) — hide the locator bar layer.
//! - `register` — `Registrar::register_key_mapping` (NeoForge `RegisterKeyMappingsEvent`) for the
//!   F10 mapping, and `Registrar::register_config` (NeoForge `ModContainer.registerConfig`) for
//!   `no_way.json5` with its `ConfigListener` (the original's `loadConfig` + the game's file
//!   watcher standing in for the config reload the original lacks).
//! - `client_tick_post` (Fabric `ClientTickEvents.END_CLIENT_TICK`) — the toggle click polling
//!   (`ModKeyMappingRef::consume_click`, `KeyMapping.consumeClick`).

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use mod_api::{
    self, ClientHost, ClientTickPostEvent, ConfigEvent, ConfigKind, ConfigSnapshot, ConfigSpec,
    Flow, GuiLayerPreEvent, Hooks, KeyRegistration, Registrar, RegistrationContext, Text,
};

const MOD_ID: &str = "no_way";

/// The key mapping's id inside this mod (`KeyRegistration::new`).
const TOGGLE_KEY_ID: &str = "toggle-always-hide-locator-bar";
/// The original's translation keys, kept verbatim (`assets/no_way/lang/en_us.json`).
const TOGGLE_KEY_LABEL: &str = "no-way.toggle-always-hide-locator-bar";
const MSG_ON: &str = "no-way.always-hide-locator-bar.on";
const MSG_OFF: &str = "no-way.always-hide-locator-bar.off";

/// The original's `no-way.json5` (Fabric's `FabricLoader.getConfigDir()`), as the mod id spells it.
const CONFIG_FILE: &str = "no_way.json5";
/// The single key the original's `ClientConfig` keeps, with the same name and default (`reset()`
/// sets `alwaysHideLocatorBar = true`), formatted as Gson's pretty printing writes it.
const CONFIG_DEFAULT: &str = "{\n  \"alwaysHideLocatorBar\": true\n}\n";

/// `NoWayClient.alwaysHideLocatorBar`: `true` until config or keybind says otherwise.
static ALWAYS_HIDE: AtomicBool = AtomicBool::new(true);

/// What the client gate reads (`!alwaysHideLocatorBar && original`).
pub fn always_hide_locator_bar() -> bool {
    ALWAYS_HIDE.load(Ordering::Relaxed)
}

fn set_always_hide_locator_bar(value: bool) {
    ALWAYS_HIDE.store(value, Ordering::Relaxed);
}

/// `NoWayClient.toggleAlwaysHideLocatorBar`: flip and return the new value.
fn toggle_always_hide_locator_bar() -> bool {
    let value = !always_hide_locator_bar();
    set_always_hide_locator_bar(value);
    value
}

/// `ClientConfig`'s single field, under the original's JSON name.
fn parse_config(text: &str) -> Option<bool> {
    let value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    value
        .get("alwaysHideLocatorBar")?
        .as_bool()
}

/// The file the player reads and edits, exactly as Gson writes it.
fn config_text(always_hide: bool) -> String {
    format!("{{\n  \"alwaysHideLocatorBar\": {always_hide}\n}}\n")
}

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// The original's `KeyMappingHelper.registerKeyMapping(new KeyMapping(
    /// "no-way.toggle-always-hide-locator-bar", KEYBOARD, KEY_F10, Category.MISC))`, plus the
    /// original's `no-way.json5` in the config dir, written by default when missing and watched
    /// by the game (the original reads it once at client init; a parse failure keeps the value).
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(TOGGLE_KEY_ID, "key.keyboard.f10")
                .label(TOGGLE_KEY_LABEL)
                .category("key.categories.misc"),
        );
        let _ = r.register_config(
            ConfigSpec::new(ConfigKind::Client, CONFIG_DEFAULT).file(CONFIG_FILE),
            Some(Arc::new(
                |_event: ConfigEvent<'_>, snapshot: &ConfigSnapshot| {
                    // Loading and Reloading alike: apply the file's value; a parse failure keeps
                    // the current one (the original logs and keeps the default).
                    if let Some(always_hide) = parse_config(&snapshot.text) {
                        set_always_hide_locator_bar(always_hide);
                    }
                    Ok(())
                },
            )),
        );
    }

    /// The original's `InGameHudMixin`: while `alwaysHideLocatorBar` is on, the contextual info
    /// bar (`minecraft:contextual_info_bar`: the jump, locator or experience bar) is cancelled
    /// exactly when it would draw the locator bar (`host.has_waypoints()`, the same fact the
    /// HUD's decision reads). Cancelling the jump or experience bar would break vanilla, so the
    /// gate is only the locator case.
    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if always_hide_locator_bar()
            && event.layer == "minecraft:contextual_info_bar"
            && host.has_waypoints()
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The original's `ClientTickEvents.END_CLIENT_TICK` registration: drain the toggle clicks,
    /// flip the value, save the file and say the change (`addClientSystemMessage`).
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        // 814d486 resolves a registered mapping into a ModKeyMappingRef handle per use
        // (`ClientInputClientHost::mod_key_mapping`).
        let Ok(mapping) = host.mod_key_mapping(MOD_ID, TOGGLE_KEY_ID) else {
            return;
        };
        while mapping.consume_click(&mut *host).unwrap_or(false) {
            let on = toggle_always_hide_locator_bar();
            let key = if on { MSG_ON } else { MSG_OFF };
            let _ = host.chat_line(Text::translate(key.to_owned(), Vec::new()));
            // The original saves no-way.json5 on toggle; the game's one-per-second poller then
            // fires the config's Reloading, which re-applies the same value.
            std::fs::write(host.config_dir().join(CONFIG_FILE), config_text(on)).ok();
        }
    }
}

// `cargo test` runs this without the game: keep the logic a hook uses in plain functions.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_always_hidden() {
        // ClientConfig.createDefault() -> reset() -> alwaysHideLocatorBar = true.
        assert!(always_hide_locator_bar());
    }

    #[test]
    fn toggling_flips_and_returns_the_new_value() {
        let before = always_hide_locator_bar();
        assert_eq!(toggle_always_hide_locator_bar(), !before);
        assert_eq!(always_hide_locator_bar(), !before);
        set_always_hide_locator_bar(before);
    }

    #[test]
    fn config_keeps_the_original_field_name_and_default() {
        assert_eq!(
            parse_config(CONFIG_DEFAULT),
            Some(true),
            "the default text must parse to alwaysHideLocatorBar: true"
        );
        assert_eq!(parse_config("{\"alwaysHideLocatorBar\": false}"), Some(false));
        // A broken file keeps the current value (the original logs and keeps the default).
        assert_eq!(parse_config("not json"), None);
    }

    #[test]
    fn written_config_round_trips() {
        let text = config_text(false);
        assert_eq!(parse_config(&text), Some(false));
        assert!(text.contains("\"alwaysHideLocatorBar\": false"));
    }
}
