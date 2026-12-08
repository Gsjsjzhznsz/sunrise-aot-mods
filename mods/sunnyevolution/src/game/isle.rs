//! The Eclipse Isle's world generation (09 "The isle"): our own feature types, placed once per End chunk at the
//! raw-generation step (`data/sunnyevolution/worldgen/placed_feature/eclipse_isle.json` and its biome modifier).
//!
//! - `isle_cell` (placement modifier): passes a chunk on only when it is near an isle centre (does isle work, or lies
//!   within the 896-block terrain blend), and hands the world seed to the isle's noise (`FeatureContext` has none).
//! - `eclipse_isle` (feature): first empties the vanilla End terrain the chunk generated (within 768 blocks of the
//!   centre; from 768 to 896 each island is thinned towards its middle by the blend weight), then writes the chunk's
//!   `eclipse::generate_chunk` plan: main island, core chamber, debris rings and the eclipse crystal with its parts.
//! - `eclipse_isle_cleanup` (feature, last step): removes the chorus plants and end gateways the End biomes placed on
//!   the isle later in the same chunk's decoration (the biome itself is not forced: no biome-source API, MISSING-APIS).
//!
//! Features run on the worldgen workers: no host, no mutable state; the block states are resolved once at
//! registration and the seed is a plain atomic.

use crate::logic::eclipse::{self as isle, Ground, IsleBlock};
use crate::logic::Pos;
use mod_api::*;
use std::cell::RefCell;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};

/// The world seed, as the placement modifier last saw it (0 until the first End chunk).
static SEED: AtomicI64 = AtomicI64::new(0);

struct Keys {
    air: BlockKey,
    cave_air: BlockKey,
    end_stone: BlockKey,
    obsidian: BlockKey,
    blocks: Vec<(IsleBlock, BlockKey)>,
    removed_late: Vec<BlockKey>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

const ALL: [IsleBlock; 11] = [
    IsleBlock::EndStone,
    IsleBlock::Obsidian,
    IsleBlock::ChargedObsidian,
    IsleBlock::CaveAir,
    IsleBlock::EndSolariumOre,
    IsleBlock::EclipseCrystal,
    IsleBlock::EclipseCrystalPart,
    IsleBlock::NetherBricks,
    IsleBlock::IronBars,
    IsleBlock::NetherBrickSlab,
    IsleBlock::Fire,
];

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = KEYS.set(Keys {
        air: r.block_key("minecraft:air"),
        cave_air: r.block_key("minecraft:cave_air"),
        end_stone: r.block_key("minecraft:end_stone"),
        obsidian: r.block_key("minecraft:obsidian"),
        blocks: ALL.iter().map(|b| (*b, r.block_key(b.id()))).collect(),
        removed_late: ["minecraft:chorus_plant", "minecraft:chorus_flower", "minecraft:end_gateway"].iter().map(|b| r.block_key(b)).collect(),
    });
    r.register_placement_modifier_type("isle_cell", CellType);
    r.register_feature_type("eclipse_isle", Vec::new(), IsleFeature);
    r.register_feature_type("eclipse_isle_cleanup", Vec::new(), Cleanup);
}

fn cfg() -> isle::IsleConfig {
    super::config().isle.clone()
}

// ---- isle_cell ------------------------------------------------------------------------------------------------------

struct CellType;

impl PlacementModifierType for CellType {
    fn decode(&self, _context: &dyn PlacementModifierDecodeContext, _config: &Tag) -> Result<Arc<dyn PlacementModifier>, FeatureError> {
        Ok(Arc::new(Cell))
    }
}

#[derive(Debug)]
struct Cell;

impl PlacementModifier for Cell {
    fn modify(
        &self,
        context: &mut dyn PlacementModifierContext,
        _random: &mut dyn RandomSource,
        origin: [i32; 3],
        output: &mut dyn FnMut([i32; 3]) -> Result<(), FeatureError>,
    ) -> Result<(), FeatureError> {
        if let Some(seed) = context.world_seed() {
            SEED.store(seed, Ordering::Relaxed);
        }
        let c = cfg();
        let (cx, cz) = (origin[0].div_euclid(16), origin[2].div_euclid(16));
        if isle::chunk_isle(cx, cz, &c).is_some() || isle::terrain_weight(cx, cz, &c) < 1.0 {
            output([cx * 16, origin[1], cz * 16])?;
        }
        Ok(())
    }
}

// ---- eclipse_isle -----------------------------------------------------------------------------------------------------

struct IsleFeature;

impl FeatureType for IsleFeature {
    fn place(&self, context: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        let Some(k) = KEYS.get() else { return Ok(false) };
        let c = cfg();
        let (cx, cz) = (origin[0].div_euclid(16), origin[2].div_euclid(16));
        let mut wrote = false;
        let weight = isle::terrain_weight(cx, cz, &c);
        if weight < 1.0 {
            wrote |= clear_terrain(context, k, cx, cz, weight);
        }
        let air = context.state(k.air);
        let cave = context.state(k.cave_air);
        let stone = context.state(k.end_stone);
        let obsidian = context.state(k.obsidian);
        let ctx = RefCell::new(context);
        let ground = |p: Pos| -> Ground {
            match ctx.borrow_mut().block([p.x, p.y, p.z]) {
                Some(s) if s == air => Ground::Air,
                Some(s) if s == cave => Ground::CaveAir,
                Some(s) if s == stone => Ground::EndStone,
                Some(s) if s == obsidian => Ground::Obsidian,
                _ => Ground::Other,
            }
        };
        let plan = isle::generate_chunk(cx, cz, &c, SEED.load(Ordering::Relaxed) as u64, &ground);
        let context = ctx.into_inner();
        let states: Vec<(IsleBlock, BlockState)> = k.blocks.iter().map(|(b, key)| (*b, context.state(*key))).collect();
        for (p, b) in &plan.blocks {
            let Some(&(_, s)) = states.iter().find(|(x, _)| x == b) else { continue };
            wrote |= context.set_block([p.x, p.y, p.z], s, BlockUpdateFlags::CLIENTS);
        }
        if let Some(o) = plan.fight_origin {
            // The crystal's block entity holds this isle's fight manager (warden.rs); make sure it exists.
            let mut nbt = Compound::new();
            nbt.insert(super::util::j("id"), Tag::String(super::util::j(super::warden::CRYSTAL_BLOCK)));
            let _ = context.block_entity([o.x, o.y, o.z], nbt);
        }
        Ok(wrote)
    }
}

/// Empty the vanilla End terrain of one chunk: everything solid above the level's floor goes (weight 0); between 768
/// and 896 blocks each solid run of a column keeps only the part within `weight` x half its thickness of its middle,
/// so islands thin out smoothly towards the cleared ring.
fn clear_terrain(context: &mut dyn FeatureContext, k: &Keys, cx: i32, cz: i32, weight: f64) -> bool {
    let air = context.state(k.air);
    let stone = context.state(k.end_stone);
    let min_y = context.min_y().unwrap_or(0);
    let mut wrote = false;
    for x in cx * 16..cx * 16 + 16 {
        for z in cz * 16..cz * 16 + 16 {
            let Some(top) = context.height(HeightmapType::WorldSurfaceWg, x, z) else { continue };
            if top <= min_y {
                continue;
            }
            let mut runs: Vec<(i32, i32)> = Vec::new();
            let mut start: Option<i32> = None;
            for y in min_y..=top {
                let solid = context.block([x, y, z]).is_some_and(|s| s == stone);
                match (solid, start) {
                    (true, None) => start = Some(y),
                    (false, Some(s)) => {
                        runs.push((s, y - 1));
                        start = None;
                    }
                    _ => {}
                }
            }
            if let Some(s) = start {
                runs.push((s, top));
            }
            for (lo, hi) in runs {
                let mid = (lo + hi) as f64 / 2.0;
                let keep = weight * (hi - lo + 1) as f64 / 2.0;
                for y in lo..=hi {
                    if weight <= 0.0 || (y as f64 - mid).abs() > keep {
                        wrote |= context.set_block([x, y, z], air, BlockUpdateFlags::CLIENTS);
                    }
                }
            }
        }
    }
    wrote
}

// ---- eclipse_isle_cleanup -------------------------------------------------------------------------------------------

struct Cleanup;

impl FeatureType for Cleanup {
    fn place(&self, context: &mut dyn FeatureContext, origin: [i32; 3]) -> Result<bool, FeatureError> {
        let Some(k) = KEYS.get() else { return Ok(false) };
        let c = cfg();
        let (cx, cz) = (origin[0].div_euclid(16), origin[2].div_euclid(16));
        if !isle::forces_end_biome(cx * 16 + 8, cz * 16 + 8, &c) {
            return Ok(false);
        }
        let air = context.state(k.air);
        // Every state of the chorus plant (6 connections), the chorus flower (age 0..5) and the gateway.
        let mut late: Vec<BlockState> = Vec::new();
        let sides = ["north", "south", "east", "west", "up", "down"];
        for bits in 0..64u32 {
            let props: Vec<(&str, &str)> = sides.iter().enumerate().map(|(i, s)| (*s, if bits >> i & 1 == 1 { "true" } else { "false" })).collect();
            late.push(context.state_with(k.removed_late[0], &props));
        }
        for age in ["0", "1", "2", "3", "4", "5"] {
            late.push(context.state_with(k.removed_late[1], &[("age", age)]));
        }
        late.push(context.state(k.removed_late[2]));
        let min_y = context.min_y().unwrap_or(0);
        let mut wrote = false;
        for x in cx * 16..cx * 16 + 16 {
            for z in cz * 16..cz * 16 + 16 {
                let Some(top) = context.height(HeightmapType::WorldSurface, x, z) else { continue };
                if top <= min_y {
                    continue;
                }
                for y in (top - 40).max(min_y)..=top {
                    if context.block([x, y, z]).is_some_and(|s| late.contains(&s)) {
                        wrote |= context.set_block([x, y, z], air, BlockUpdateFlags::CLIENTS);
                    }
                }
            }
        }
        Ok(wrote)
    }
}
