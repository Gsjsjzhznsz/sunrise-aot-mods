//! The open key-type registry (lane s0-seam-keys; docs/addon-api.md, seam 3).
//!
//! AE2 stores items and fluids; a mod adds its own kind of stack (Applied Mekanistics' chemicals) as a key type: an
//! id, how its amounts read, how many fit a cell's byte, and a bridge to blocks (how it goes into and out of a
//! block's face, what a block holds) and to screens (its icon and name). Its keys are `AeKey`s like any other: a cell,
//! a CPU, a terminal and the crafting plan take them without knowing the type.
//!
//! Items (`ae2:i`) and fluids (`ae2:f`) are the two built-in types and keep their `KeyType::Items` / `KeyType::Fluids`
//! names. A registered type's `KeyType` is a number given at registration, in order: never save it, save the key
//! (`storage::key_to_string`, which writes the type's id). Register in the mod's `register` hook, on both sides, so
//! the client's numbers match the server's; the registry is sealed at the first level load.
//!
//! Mirrors: `appeng.api.stacks.AEKeyType` (getId, getAmountPerUnit, getAmountPerOperation, getAmountPerByte,
//! getUnitSymbol, getDescription, supportsFuzzyRangeSearch, transferFactor), `appeng.api.stacks.AEKeyTypes.register`,
//! `appeng.api.behaviors.StackImportStrategy` / `StackExportStrategy` / `ExternalStorageStrategy` (the capability
//! bridge), `appeng.api.client.AEKeyRendering.register` (icon and name).

use super::{Actionable, AeKey, ApiError, KeyType, Pos};
use mod_api::{ClientHost, Direction, DrawContext, LevelRef, ServerHost};
use std::sync::Mutex;

struct Registry {
    entries: Vec<(KeyTypeSpec, &'static dyn KeyBridge)>,
    sealed: bool,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { entries: Vec::new(), sealed: false });

impl Registry {
    fn register(&mut self, spec: KeyTypeSpec, bridge: &'static dyn KeyBridge) -> Result<KeyType, ApiError> {
        if spec.id == "ae2:i" || spec.id == "ae2:f" {
            return Err(ApiError::AlreadyRegistered(spec.id.to_string()));
        }
        if spec.id.is_empty() || spec.id.contains('^') || spec.id.contains('|') {
            return Err(ApiError::Invalid(format!("invalid key type id: {}", spec.id)));
        }
        if spec.amount_per_unit <= 0
            || spec.amount_per_operation <= 0
            || spec.amount_per_byte <= 0
            || !spec.transfer_factor.is_finite()
            || spec.transfer_factor <= 0.0
        {
            return Err(ApiError::Invalid(format!("invalid key type amounts for {}", spec.id)));
        }
        if self.sealed {
            return Err(ApiError::Invalid("key type registry is sealed".to_string()));
        }
        if let Some((i, (existing, _))) = self.entries.iter().enumerate().find(|(_, (s, _))| s.id == spec.id) {
            return if *existing == spec {
                Ok(KeyType::registered((i + 2) as u16))
            } else {
                Err(ApiError::AlreadyRegistered(spec.id.to_string()))
            };
        }
        let index = self.entries.len() + 2;
        if index > u16::MAX as usize {
            return Err(ApiError::Invalid("key type registry is full".to_string()));
        }
        self.entries.push((spec, bridge));
        Ok(KeyType::registered(index as u16))
    }

    fn by_id(&self, id: &str) -> Option<KeyType> {
        self.entries
            .iter()
            .position(|(s, _)| s.id == id)
            .map(|i| KeyType::registered((i + 2) as u16))
    }

    fn spec(&self, index: u16) -> Option<KeyTypeSpec> {
        let i = index.checked_sub(2)? as usize;
        self.entries.get(i).map(|(s, _)| *s)
    }

    fn bridge(&self, kind: KeyType) -> Option<&'static dyn KeyBridge> {
        let i = kind.index().checked_sub(2)? as usize;
        self.entries.get(i).map(|(_, b)| *b)
    }
}

fn lock_registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

fn bridge_of(kind: KeyType) -> Option<&'static dyn KeyBridge> {
    if kind.index() < 2 {
        return None;
    }
    lock_registry().bridge(kind)
}

/// What a key type is (AEKeyType's getters). Built with `new` and the `with_*` setters.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct KeyTypeSpec {
    /// The type's id, `modid:name` (AEKeyType.getId): written into every saved key of the type.
    pub id: &'static str,
    /// The lang key of its name in screens (AEKeyType.getDescription).
    pub description: &'static str,
    /// The amount one shown unit is (fluids: 1000 mB a bucket).
    pub amount_per_unit: i64,
    /// The amount one bus or provider operation moves for one item's worth (fluids: 125).
    pub amount_per_operation: i64,
    /// The amount one byte of a storage cell holds (fluids: 8000).
    pub amount_per_byte: i64,
    /// The unit after an amount (`B` for fluids); None for none.
    pub unit_symbol: Option<&'static str>,
    /// How much one AE moves (StorageHelper's transfer factor; fluids: 1000).
    pub transfer_factor: f64,
    /// Whether fuzzy cards match its keys by damage (items only in AE2).
    pub fuzzy_range_search: bool,
}

impl KeyTypeSpec {
    /// A type counted one by one, as items are: 1 a unit, 1 an operation, 8 a byte, no unit symbol, one AE a unit.
    pub fn new(id: &'static str, description: &'static str) -> Self {
        Self {
            id,
            description,
            amount_per_unit: 1,
            amount_per_operation: 1,
            amount_per_byte: 8,
            unit_symbol: None,
            transfer_factor: 1.0,
            fuzzy_range_search: false,
        }
    }

    /// Counted in sub-units, as fluids are (1000 a unit, `B`): per unit, per operation, per byte, its symbol, and
    /// the transfer factor (per unit, as AE2's fluids).
    pub fn with_units(self, per_unit: i64, per_operation: i64, per_byte: i64, symbol: Option<&'static str>) -> Self {
        Self {
            amount_per_unit: per_unit,
            amount_per_operation: per_operation,
            amount_per_byte: per_byte,
            unit_symbol: symbol,
            transfer_factor: per_unit as f64,
            ..self
        }
    }
}

/// How a key type's stacks reach blocks, and how screens show them. Every method has the block's level and the face
/// AE2 acts on (the side of the target block facing the bus, provider or storage bus).
pub trait KeyBridge: Send + Sync {
    /// Up to `amount` of `key` into the block at `pos` through `face`; what went in (or would, `Simulate`).
    /// StackExportStrategy.transfer / ExternalStorageStrategy's MEStorage.insert.
    fn insert(&self, host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Direction, key: &AeKey, amount: i64, mode: Actionable) -> i64;

    /// Up to `amount` of `key` out of the block at `pos` through `face`; what came out (or would).
    /// StackImportStrategy.transfer / ExternalStorageStrategy's MEStorage.extract.
    fn extract(&self, host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Direction, key: &AeKey, amount: i64, mode: Actionable) -> i64;

    /// What the block at `pos` holds of this type through `face` (a storage bus lists it; an import bus picks from
    /// it). ExternalStorageStrategy's MEStorage.getAvailableStacks.
    fn list(&self, host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Direction) -> Vec<(AeKey, i64)>;

    /// Draws `key`'s 16×16 icon at `at` (AEKeyRendering.drawInGui). The client thread.
    fn draw(&self, host: &dyn ClientHost, d: &mut dyn DrawContext, key: &AeKey, at: [f32; 2]);

    /// `key`'s name as the lang has it (AEKeyRendering.getDisplayName). The client thread.
    fn name(&self, host: &dyn ClientHost, key: &AeKey) -> String;
}

/// AEKeyTypes.register: adds a key type and its bridge; its `KeyType`. Registering the same spec again answers the
/// same `KeyType` (a hook that runs twice); another spec under a taken id, or `ae2:i` / `ae2:f`, is refused, as is
/// a registration after the registry is sealed.
pub fn register_key_type(spec: KeyTypeSpec, bridge: &'static dyn KeyBridge) -> Result<KeyType, ApiError> {
    lock_registry().register(spec, bridge)
}

/// The key type with id `id` (`ae2:i`, `ae2:f`, or a registered one).
pub fn key_type(id: &str) -> Option<KeyType> {
    KeyType::from_id(id)
}

/// Every key type: the two built-in ones, then the registered ones in order.
pub fn key_types() -> Vec<KeyType> {
    let reg = lock_registry();
    let mut out = Vec::with_capacity(2 + reg.entries.len());
    out.push(KeyType::Items);
    out.push(KeyType::Fluids);
    for i in 0..reg.entries.len() {
        out.push(KeyType::registered((i + 2) as u16));
    }
    out
}

/// What a key type is (the built-in ones answer AE2's values).
pub fn spec_of(kind: KeyType) -> KeyTypeSpec {
    if kind.index() >= 2 {
        return registered_spec(kind.index());
    }
    KeyTypeSpec {
        id: kind.id(),
        description: kind.description(),
        amount_per_unit: kind.amount_per_unit(),
        amount_per_operation: kind.amount_per_operation(),
        amount_per_byte: kind.amount_per_byte(),
        unit_symbol: kind.unit_symbol(),
        transfer_factor: kind.transfer_factor(),
        fuzzy_range_search: kind.supports_fuzzy_range_search(),
    }
}

/// A key of a registered type: its id within the type (`mekanism:hydrogen`) and its other data (`""` for none; the
/// mod's own encoding, without `|`). Two keys are the same key when type, id and data are equal.
/// Panics for `KeyType::Items` (use `storage::key_of_stack`); `KeyType::Fluids` gives `AeKey::fluid`.
pub fn key(kind: KeyType, id: &str, data: &str) -> AeKey {
    assert!(!id.contains('|'), "key id must not contain '|': {id}");
    AeKey::of(kind, id, data)
}

// ---- Hooks: AE2's own code calls these (s0-seam-hooks puts the calls in). With nothing registered each answers
// what AE2 does today; a built-in type never reaches them.

/// The spec of a registered type, by its index (core::KeyType's getters for an index past the built-in two).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn registered_spec(index: u16) -> KeyTypeSpec {
    lock_registry()
        .spec(index)
        .unwrap_or_else(|| panic!("key type {index}: not registered"))
}

/// The registered type with id `id` (core::KeyType::from_id past `ae2:i` / `ae2:f`); None with nothing registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn registered_by_id(id: &str) -> Option<KeyType> {
    lock_registry().by_id(id)
}

/// A provider's push or an export bus's move of a registered type's key into a block face (autocraft::insert_into,
/// parts' export): what went in. 0 with nothing registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn insert_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Direction, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
    let Some(bridge) = bridge_of(key.key_type()) else { return 0 };
    bridge.insert(host, level, pos, face, key, amount, mode)
}

/// An import bus's move of a registered type's key out of a block face: what came out. 0 with nothing registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn extract_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Direction, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
    let Some(bridge) = bridge_of(key.key_type()) else { return 0 };
    bridge.extract(host, level, pos, face, key, amount, mode)
}

/// What a block face holds of every registered type (an import bus's candidates, a storage bus's listing). Empty
/// with nothing registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn list_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, face: Direction) -> Vec<(AeKey, i64)> {
    let bridges: Vec<&'static dyn KeyBridge> = {
        let reg = lock_registry();
        if reg.entries.is_empty() {
            return Vec::new();
        }
        reg.entries.iter().map(|(_, b)| *b).collect()
    };
    let mut out = Vec::new();
    for bridge in bridges {
        out.extend(bridge.list(host, level, pos, face));
    }
    out
}

/// Draws a registered type's key (the terminals' and crafting screens' slots): false when `key` isn't one.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, key: &AeKey, at: [f32; 2]) -> bool {
    let Some(bridge) = bridge_of(key.key_type()) else { return false };
    bridge.draw(host, d, key, at);
    true
}

/// A registered type's key's name (screens::key_name): None when `key` isn't one.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn name(host: &dyn ClientHost, key: &AeKey) -> Option<String> {
    let bridge = bridge_of(key.key_type())?;
    Some(bridge.name(host, key))
}

/// Seals the registry (the first level load): later registrations are refused.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn seal() {
    lock_registry().sealed = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyBridge;
    impl KeyBridge for DummyBridge {
        fn insert(&self, _: &mut dyn ServerHost, _: LevelRef, _: Pos, _: Direction, _: &AeKey, _: i64, _: Actionable) -> i64 {
            0
        }
        fn extract(&self, _: &mut dyn ServerHost, _: LevelRef, _: Pos, _: Direction, _: &AeKey, _: i64, _: Actionable) -> i64 {
            0
        }
        fn list(&self, _: &mut dyn ServerHost, _: LevelRef, _: Pos, _: Direction) -> Vec<(AeKey, i64)> {
            Vec::new()
        }
        fn draw(&self, _: &dyn ClientHost, _: &mut dyn DrawContext, _: &AeKey, _: [f32; 2]) {}
        fn name(&self, _: &dyn ClientHost, key: &AeKey) -> String {
            key.id().to_string()
        }
    }

    static DUMMY: DummyBridge = DummyBridge;
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn with_clean_registry<F: FnOnce()>(f: F) {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut reg = lock_registry();
            reg.entries.clear();
            reg.sealed = false;
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        {
            let mut reg = lock_registry();
            reg.entries.clear();
            reg.sealed = false;
        }
        if let Err(payload) = result {
            std::panic::resume_unwind(payload);
        }
    }

    #[test]
    fn empty_registry_returns_builtins_only() {
        with_clean_registry(|| {
            assert_eq!(key_types(), vec![KeyType::Items, KeyType::Fluids]);
            assert_eq!(key_type("ae2:i"), Some(KeyType::Items));
            assert_eq!(key_type("ae2:f"), Some(KeyType::Fluids));
            assert_eq!(key_type("probe:gas"), None);
            assert_eq!(registered_by_id("probe:gas"), None);
            assert!(bridge_of(KeyType::Items).is_none());
            assert!(bridge_of(KeyType::Fluids).is_none());
            assert!(bridge_of(KeyType::registered(2)).is_none());

            let items = spec_of(KeyType::Items);
            assert_eq!(items.id, "ae2:i");
            assert_eq!(items.description, "gui.ae2.Items");
            assert_eq!(items.amount_per_unit, 1);
            assert_eq!(items.amount_per_operation, 1);
            assert_eq!(items.amount_per_byte, 8);
            assert_eq!(items.unit_symbol, None);
            assert_eq!(items.transfer_factor, 1.0);
            assert!(items.fuzzy_range_search);

            let fluids = spec_of(KeyType::Fluids);
            assert_eq!(fluids.id, "ae2:f");
            assert_eq!(fluids.description, "gui.ae2.Fluids");
            assert_eq!(fluids.amount_per_unit, 1_000);
            assert_eq!(fluids.amount_per_operation, 125);
            assert_eq!(fluids.amount_per_byte, 8_000);
            assert_eq!(fluids.unit_symbol, Some("B"));
            assert_eq!(fluids.transfer_factor, 1_000.0);
            assert!(!fluids.fuzzy_range_search);
        });
    }

    #[test]
    fn register_round_trip_and_serialization() {
        with_clean_registry(|| {
            let spec = KeyTypeSpec::new("probe:gas", "gui.probe.Gas").with_units(1000, 125, 8000, Some("B"));
            let kind = register_key_type(spec, &DUMMY).expect("register");
            assert_eq!(kind.index(), 2);
            assert_eq!(key_type("probe:gas"), Some(kind));
            assert_eq!(KeyType::from_id("probe:gas"), Some(kind));
            assert_eq!(key_types(), vec![KeyType::Items, KeyType::Fluids, kind]);
            assert_eq!(spec_of(kind), spec);
            assert_eq!(kind.id(), "probe:gas");
            assert_eq!(kind.description(), "gui.probe.Gas");
            assert_eq!(kind.amount_per_unit(), 1000);
            assert_eq!(kind.amount_per_operation(), 125);
            assert_eq!(kind.amount_per_byte(), 8000);
            assert_eq!(kind.unit_symbol(), Some("B"));
            assert_eq!(kind.transfer_factor(), 1000.0);
            assert!(!kind.supports_fuzzy_range_search());

            let k = key(kind, "mekanism:hydrogen", "pure");
            let encoded = crate::cells::key_to_string(&k);
            assert_eq!(encoded, "^probe:gas^mekanism:hydrogen|0|0|pure");
            assert_eq!(crate::cells::key_from_string(&encoded), Some(k));

            let item = AeKey::item("minecraft:stone", "", 0, 0);
            assert_eq!(crate::cells::key_to_string(&item), "minecraft:stone|0|0|");
            assert_eq!(crate::cells::key_from_string("minecraft:stone|0|0|"), Some(item));

            let fluid = key(KeyType::Fluids, "minecraft:water", "");
            assert_eq!(crate::cells::key_to_string(&fluid), "~minecraft:water|0|0|");
            assert_eq!(crate::cells::key_from_string("~minecraft:water|0|0|"), Some(fluid));
        });
    }

    #[test]
    fn idempotent_conflict_builtin_and_seal_rejection() {
        with_clean_registry(|| {
            let spec = KeyTypeSpec::new("probe:gas", "gui.probe.Gas");
            let k1 = register_key_type(spec, &DUMMY).expect("first");
            let k2 = register_key_type(spec, &DUMMY).expect("idempotent");
            assert_eq!(k1, k2);

            let different = KeyTypeSpec::new("probe:gas", "gui.probe.Other");
            assert!(matches!(register_key_type(different, &DUMMY), Err(ApiError::AlreadyRegistered(_))));
            assert!(matches!(register_key_type(KeyTypeSpec::new("ae2:i", "x"), &DUMMY), Err(ApiError::AlreadyRegistered(_))));
            assert!(matches!(register_key_type(KeyTypeSpec::new("ae2:f", "x"), &DUMMY), Err(ApiError::AlreadyRegistered(_))));
            assert!(matches!(register_key_type(KeyTypeSpec::new("", "x"), &DUMMY), Err(ApiError::Invalid(_))));
            assert!(matches!(register_key_type(KeyTypeSpec::new("a^b", "x"), &DUMMY), Err(ApiError::Invalid(_))));
            assert!(matches!(register_key_type(KeyTypeSpec::new("a|b", "x"), &DUMMY), Err(ApiError::Invalid(_))));

            seal();
            assert!(matches!(register_key_type(KeyTypeSpec::new("probe:late", "x"), &DUMMY), Err(ApiError::Invalid(_))));
        });
    }

    #[test]
    #[should_panic(expected = "must not contain '|'")]
    fn key_rejects_pipe_in_id() {
        let _ = key(KeyType::Fluids, "bad|id", "");
    }

    #[test]
    #[should_panic(expected = "AeKey::item")]
    fn key_rejects_items() {
        let _ = key(KeyType::Items, "minecraft:stone", "");
    }
}
