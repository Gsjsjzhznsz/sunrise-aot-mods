//! The Crystal Fixer (`extendedae:crystal_fixer`): fed charged certus quartz and AE, it steps the quartz block in front
//! of it up through damaged and chipped to flawed budding quartz (upstream `TileCrystalFixer`).

mod block;
mod logic;

use mod_api::{ItemKey, Registrar, RegistrationContext};
use std::sync::OnceLock;

/// The saved progress toward the next stage.
const PROGRESS: &str = "progress";

/// The fuel's item key, kept at registration for the slot's filter (which has no host).
static FUEL_KEY: OnceLock<ItemKey> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let _ = FUEL_KEY.set(r.item_key(logic::FUEL));
    block::register(r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{Compound, JavaString, Tag};

    #[test]
    fn progress_loads_within_a_run_and_defaults_to_zero() {
        let saved = |tag: Tag| {
            let mut nbt = Compound::new();
            nbt.insert(JavaString::from(PROGRESS), tag);
            block::read_progress(&nbt)
        };
        assert_eq!(saved(Tag::Int(42)), 42);
        assert_eq!(saved(Tag::Int(250)), 99);
        assert_eq!(saved(Tag::Int(-3)), 0);
        assert_eq!(saved(Tag::String(JavaString::from("x"))), 0);
        assert_eq!(block::read_progress(&Compound::new()), 0);
    }
}
