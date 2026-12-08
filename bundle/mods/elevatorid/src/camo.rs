//! The camouflage on the client: its model (`ElevatorBakedModel`, `ColorCamoElevator`) and its particles
//! (`ElevatorBakedModel.particleMaterial`).

use crate::logic::{held_text, shape, split_state};
use crate::{Pos, with_state};
use mod_api::*;
use std::sync::OnceLock;

/// `minecraft:block`, the terrain particle, from `register`.
pub(crate) static BLOCK_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

/// The camouflages the biome tints (a full block each): their model files are also standalone models, which carry no
/// default tint, so the draw's tint is the biome's colour alone. A block state's own model keeps its default tint, and
/// a draw's tint only multiplies over it.
pub(crate) const TINTED: [&str; 8] = [
    "grass_block", "oak_leaves", "spruce_leaves", "birch_leaves", "jungle_leaves", "acacia_leaves", "dark_oak_leaves",
    "mangrove_leaves",
];

fn tinted(text: &str) -> Option<&'static str> {
    let (name, props) = split_state(text);
    // Snowy grass has another model, with nothing tinted on its sides.
    if props.contains(&("snowy", "true")) {
        return None;
    }
    let name = name.strip_prefix("minecraft:")?;
    TINTED.into_iter().find(|t| *t == name)
}

/// The block entity renderer: the camouflage, drawn where the elevator stands, under the mining crack. The elevator's
/// own model leaves itself out while camouflaged (its blockstate's `camo=false` part); its arrow stays in the chunk.
pub(crate) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let pos = event.pos;
    let text = held_text(event.entity.nbt());
    let state = text.as_deref().and_then(|t| host.block_state_id(t));
    // Remembered for the particles, which are asked about after the block entity is gone.
    with_state(|s| match state {
        Some(state) => s.drawn.insert(pos, state),
        None => s.drawn.remove(&pos),
    });
    let (Some(text), Some(state)) = (text, state) else { return };
    event.draw.crumbling(true);
    if let Some(name) = tinted(&text)
        && draw_tinted(host, event, state, name)
    {
        return;
    }
    event.draw.block(state);
}

fn draw_tinted(
    host: &dyn ClientHost,
    event: &mut BlockEntitySubmitEvent<'_>,
    state: BlockState,
    name: &'static str,
) -> bool {
    let Some(tint) = host.block_tint_color(state, 0, event.pos) else { return false };
    // Vanilla's grass overlay and leaves are cut out by their sprites, which the model names no render type for.
    let options = TerrainModelOptions::default().with_material(TerrainMaterial::CutoutMipped).with_tint(tint);
    // Two tries: a handle from before a resource reload is resolved again.
    for _ in 0..2 {
        let cached = with_state(|s| s.models.get(name).copied());
        let model = match cached {
            Some(model) => model,
            None => {
                let Ok(id) = Identifier::parse(&format!("minecraft:block/{name}")) else { return false };
                let Ok(model) = host.render_assets().model(&id) else { return false };
                with_state(|s| s.models.insert(name, model));
                model
            }
        };
        match event.draw.terrain_model(model, options) {
            Ok(()) => return true,
            Err(ModelError::StaleModel) => with_state(|s| s.models.remove(name)),
            Err(_) => return false,
        };
    }
    false
}

/// The camouflage's terrain particle at `pos`: its particle sprite and the tint `TerrainParticle` gives it there.
fn particle(host: &dyn ClientHost, state: BlockState, pos: Pos) -> Option<ParticleOptions> {
    let key = *BLOCK_PARTICLE.get()?;
    let sprites = host.block_sprites(&[state]).pop()??;
    let particle = sprites.particle.as_ref()?;
    let faces = || sprites.sides.iter().flatten();
    let texture = faces().find(|f| &f.sprite == particle).or_else(|| faces().next())?.texture.clone();
    // `TerrainParticle` leaves a grass block's bits (its dirt) untinted.
    let grass = host.block_state_string(state).is_some_and(|t| split_state(&t).0 == "minecraft:grass_block");
    let tint = if grass { None } else { host.block_tint_color(state, 0, pos) };
    Some(ParticleOptions::block(key, texture, tint.unwrap_or(0xFF_FFFF)))
}

fn at(pos: Pos, offset: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| f64::from(pos[i]) + offset[i])
}

/// `ParticleEngine.destroy` with the camouflage's particle over the camouflage's shape. False leaves the game's burst.
pub(crate) fn destroy_effects(host: &mut dyn ClientHost, level: LevelRef, pos: Pos) -> bool {
    let Some(state) = with_state(|s| s.drawn.get(&pos).copied()) else { return false };
    let Some(options) = particle(&*host, state, pos) else { return false };
    for b in shape(&*host, level, state, pos, BlockShapeKind::Outline) {
        let size: [f64; 3] = std::array::from_fn(|i| (b[i + 3] - b[i]).min(1.0));
        let count = size.map(|d| ((d / 0.25).ceil() as i32).max(2));
        for i in 0..count[0] {
            for j in 0..count[1] {
                for k in 0..count[2] {
                    let part = [i, j, k];
                    let f: [f64; 3] = std::array::from_fn(|a| (f64::from(part[a]) + 0.5) / f64::from(count[a]));
                    let offset = std::array::from_fn(|a| f[a] * size[a] + b[a]);
                    host.add_particle(&options, at(pos, offset), f.map(|v| v - 0.5));
                }
            }
        }
    }
    true
}

/// `ParticleEngine.crack`: one bit off the face being mined. False leaves the game's.
pub(crate) fn hit_effects(
    host: &mut dyn ClientHost,
    level: LevelRef,
    pos: Pos,
    face: Direction,
    random: &mut dyn RandomSource,
) -> bool {
    let Some(state) = with_state(|s| s.drawn.get(&pos).copied()) else { return false };
    let Some(options) = particle(&*host, state, pos) else { return false };
    let boxes = shape(&*host, level, state, pos, BlockShapeKind::Outline);
    let Some(first) = boxes.first().copied() else { return false };
    let bounds = boxes.iter().fold(first, |a, b| {
        std::array::from_fn(|i| if i < 3 { a[i].min(b[i]) } else { a[i].max(b[i]) })
    });
    let mut offset: [f64; 3] = std::array::from_fn(|i| {
        random.next_double() * (bounds[i + 3] - bounds[i] - 0.2) + 0.1 + bounds[i]
    });
    match face {
        Direction::Down => offset[1] = bounds[1] - 0.1,
        Direction::Up => offset[1] = bounds[4] + 0.1,
        Direction::North => offset[2] = bounds[2] - 0.1,
        Direction::South => offset[2] = bounds[5] + 0.1,
        Direction::West => offset[0] = bounds[0] - 0.1,
        Direction::East => offset[0] = bounds[3] + 0.1,
    }
    host.add_particle(&options, at(pos, offset), [0.0; 3]);
    true
}

/// A sprinting or landing bit of the elevator itself, over a camouflaged one: kept for the next tick, which spawns the
/// camouflage's instead (this hook has no host). True drops the elevator's.
pub(crate) fn replace_particle(sprite: &str, pos: [f64; 3], velocity: [f64; 3]) -> bool {
    if !sprite.contains("elevator_") {
        return false;
    }
    // The bits start at the feet, on top of the elevator or its camouflage.
    let below = [pos[0].floor() as i32, (pos[1] - 0.2).floor() as i32, pos[2].floor() as i32];
    with_state(|s| {
        let Some(state) = s.drawn.get(&below).copied() else { return false };
        if s.bits.len() < 512 {
            s.bits.push((state, below, pos, velocity));
        }
        true
    })
}

pub(crate) fn tick(host: &mut dyn ClientHost) {
    for (state, below, pos, velocity) in with_state(|s| std::mem::take(&mut s.bits)) {
        if let Some(options) = particle(&*host, state, below) {
            host.add_particle(&options, pos, velocity);
        }
    }
}
