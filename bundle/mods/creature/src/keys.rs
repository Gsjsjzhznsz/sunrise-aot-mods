//! The series' keys, all registered by the library: Controls lists a mod's keys under its own title, so the series'
//! show under the library's alone, with no category of their own. A mod's key is registered only when the mod is
//! loaded, and the mod reads it as the library's (`consume_click(keys::MOD_ID, ...)`).
use mod_api::{KeyRegistration, Registrar, RegistrationContext};

/// The mod the keys belong to, for `ClientHost::consume_click`, `is_down` and `mod_key`.
pub const MOD_ID: &str = "creature";

/// The whistle (`crate::whistle`).
pub const WHISTLE: &str = "key.creature.whistle";
/// The special ability of the creature the player rides (`crate::ride::ability`): the Vulture's talons, the Elephant's
/// charge. Shown with one of their mods loaded.
pub const ABILITY: &str = "key.creature.ability";

/// Each key: its id (its label's translation key too), its default, and the mods that need it (none: always).
const KEYS: [(&str, &str, &[&str]); 2] = [
    (WHISTLE, "key.keyboard.g", &[]),
    (ABILITY, "key.keyboard.r", &["vulture", "elephant"]),
];

/// From the library's `register`.
pub fn declare(r: &mut dyn Registrar, cx: &RegistrationContext) {
    for (id, key, needs) in KEYS {
        if needs.is_empty() || needs.iter().any(|m| cx.mods().get(m).is_some()) {
            r.register_key_mapping(KeyRegistration::new(id, key).label(id));
        }
    }
}
