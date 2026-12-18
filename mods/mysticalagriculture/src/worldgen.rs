//! Registers `mysticalagriculture:soulstone`: 9.0.12's `OreConfiguration` with its one `block_match` target flattened, as Sunrise feature configs are flat records of scalars.

use crate::soulstone::{self, Draws, Ground, Placed};
use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, DatapackEntry, DatapackField, DatapackFieldKind,
    DatapackValue, FeatureContext, FeatureError, FeatureType, HeightmapType, Registrar,
};

/// The feature type's name in this mod's namespace.
const FEATURE_TYPE: &str = "soulstone";

/// Register `mysticalagriculture:soulstone` with its config schema; a missing soulium ore block refuses the mod.
pub(crate) fn register(r: &mut dyn Registrar) {
    let soulium_ore = r.block_key(soulstone::SOULIUM_ORE);
    r.register_feature_type(FEATURE_TYPE, schema(), Soulstone { soulium_ore });
}

/// `size` 0..64, `discard_chance_on_air_exposure` 0..1, the `block_match` block `target` and the placed `state`.
fn schema() -> Vec<DatapackField> {
    vec![
        DatapackField::required("size", DatapackFieldKind::Int { min: 0, max: 64 }),
        DatapackField::required(
            "discard_chance_on_air_exposure",
            DatapackFieldKind::Float { min: 0.0, max: 1.0 },
        ),
        DatapackField::required("target", DatapackFieldKind::Identifier),
        DatapackField::required("state", DatapackFieldKind::Identifier),
    ]
}

/// A decoded configured feature, its ids still names.
#[derive(Debug, PartialEq)]
struct Config<'a> {
    size: i32,
    target: &'a str,
    state: &'a str,
}

/// Read the decoded entry; the schema already checked every shape, so an error here is a decoder mismatch.
fn read(entry: &DatapackEntry) -> Result<Config<'_>, String> {
    let size = entry
        .get("size")
        .and_then(DatapackValue::as_int)
        .and_then(|size| i32::try_from(size).ok())
        .ok_or("size was not decoded")?;
    let text = |name: &'static str| {
        entry
            .get(name)
            .and_then(DatapackValue::as_text)
            .ok_or(format!("{name} was not decoded"))
    };
    Ok(Config {
        size,
        target: text("target")?,
        state: text("state")?,
    })
}

fn refuse(message: impl Into<String>) -> FeatureError {
    FeatureError::new(std::io::Error::other(message.into()))
}

/// `SoulstoneFeature`: the soulium ore block resolved once at registration.
struct Soulstone {
    soulium_ore: BlockKey,
}

impl FeatureType for Soulstone {
    fn place(
        &self,
        context: &mut dyn FeatureContext,
        origin: [i32; 3],
    ) -> Result<bool, FeatureError> {
        let (size, target) = {
            let config = read(context.config()).map_err(refuse)?;
            let metadata = context.metadata();
            let key = |id: &str| {
                metadata
                    .key(id)
                    .ok_or_else(|| refuse(format!("{FEATURE_TYPE}: unknown block {id}")))
            };
            let target = (key(config.target)?, context.state(key(config.state)?));
            (config.size, target)
        };
        let soulium = context.state(self.soulium_ore);
        let mut site = Site {
            context,
            target,
            soulium,
        };
        Ok(soulstone::blob(&mut site, origin, size))
    }
}

/// The level a placement sees, with its resolved target block and state.
struct Site<'a> {
    context: &'a mut dyn FeatureContext,
    target: (BlockKey, BlockState),
    soulium: BlockState,
}

impl Draws for Site<'_> {
    fn next_float(&mut self) -> f32 {
        self.context.random().next_float()
    }

    fn next_int_bound(&mut self, bound: i32) -> i32 {
        self.context.random().next_int_bound(bound)
    }

    fn next_double(&mut self) -> f64 {
        self.context.random().next_double()
    }
}

impl Ground for Site<'_> {
    type State = BlockState;

    fn surface(&mut self, x: i32, z: i32) -> Option<i32> {
        self.context.height(HeightmapType::OceanFloorWg, x, z)
    }

    fn target(&mut self, pos: [i32; 3]) -> Option<BlockState> {
        let block = self.context.block(pos)?.block();
        (block == self.target.0).then_some(self.target.1)
    }

    fn place(&mut self, pos: [i32; 3], block: Placed<BlockState>) {
        let state = match block {
            Placed::Soulium => self.soulium,
            Placed::Target(state) => state,
        };
        self.context
            .set_block(pos, state, BlockUpdateFlags::CLIENTS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> DatapackValue {
        DatapackValue::Text(value.into())
    }

    /// The entry the decoder gives for the generated `soulstone.json`.
    fn carried() -> DatapackEntry {
        DatapackEntry {
            values: vec![
                ("size".into(), DatapackValue::Int(64)),
                (
                    "discard_chance_on_air_exposure".into(),
                    DatapackValue::Float(0.0),
                ),
                ("target".into(), text("minecraft:netherrack")),
                ("state".into(), text("mysticalagriculture:soulstone")),
            ],
        }
    }

    #[test]
    fn the_carried_config_reads_as_upstreams_one_target() {
        assert_eq!(
            read(&carried()),
            Ok(Config {
                size: 64,
                target: "minecraft:netherrack",
                state: "mysticalagriculture:soulstone",
            })
        );
    }

    #[test]
    fn a_missing_field_is_a_decoder_mismatch() {
        let mut entry = carried();
        entry.values.retain(|(name, _)| name != "state");
        assert!(read(&entry).unwrap_err().contains("state"));
    }

    #[test]
    fn the_schema_is_flat_scalars() {
        let schema = schema();
        let names: Vec<_> = schema.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(
            names,
            ["size", "discard_chance_on_air_exposure", "target", "state"]
        );
        assert_eq!(schema[0].kind, DatapackFieldKind::Int { min: 0, max: 64 });
        assert_eq!(
            schema[1].kind,
            DatapackFieldKind::Float { min: 0.0, max: 1.0 }
        );
        assert_eq!(schema[2].kind, DatapackFieldKind::Identifier);
        assert_eq!(schema[3].kind, DatapackFieldKind::Identifier);
        assert!(schema.iter().all(|field| field.default.is_none()));
    }
}
