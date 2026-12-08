//! The Eclipse Isle (09 "The isle"): the grid of isle centres, which chunks do isle work, the vanilla End terrain
//! clearing and biome override around each isle, the island shape (main island, core chamber, debris rings), the
//! eclipse crystal's place and the obelisks built under the warden crystals. Plain data in, block lists out: the
//! game's worldgen step writes the blocks and starts the fight manager where `ChunkPlan::fight_origin` says.

use super::{Pos, Rng};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------------------------------------------
// Config (12-config.md "Warden fight / isle")
// ---------------------------------------------------------------------------------------------------------------

/// Isle options (12; parsed in `config.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct IsleConfig {
    /// `isleEnabled`
    pub enabled: bool,
    /// `isleVoidMode`: only the crystals and the boss, no land.
    pub void_mode: bool,
    /// `isleCrystalY`
    pub crystal_y: i32,
    /// `isleSpacing` (S)
    pub spacing: i32,
    /// `isleRadius` (Rd)
    pub radius: i32,
}

impl Default for IsleConfig {
    fn default() -> Self {
        IsleConfig { enabled: true, void_mode: false, crystal_y: 80, spacing: 10_000, radius: 160 }
    }
}

impl IsleConfig {
    fn spacing(&self) -> i64 {
        self.spacing.max(1) as i64
    }
    fn rd(&self) -> f64 {
        self.radius.max(1) as f64
    }
}

/// Vanilla End terrain is emptied within this horizontal distance of a centre (chunk middle) ...
pub const CLEAR_RADIUS: f64 = 768.0;
/// ... and blends back to normal by this one.
pub const BLEND_RADIUS: f64 = 896.0;
/// A chunk does isle work if its origin is within this many isle radii of the centre.
pub const WORK_RADII: i32 = 5;
/// Main island: blocks from C.y - 40 to C.y + 40.
pub const MAIN_HALF_HEIGHT: i32 = 40;
/// Core: layers from C.y - 10 to C.y + 10.
pub const CORE_HALF_HEIGHT: i32 = 10;
/// Charged obsidian fills the inner core within this 3D distance of the crystal.
pub const CHARGED_RADIUS: i32 = 9;
/// Debris rings: 4 rings 20 wide with 20-block gaps, the outer edge at 4 x Rd.
pub const RING_COUNT: i32 = 4;
pub const RING_WIDTH: i32 = 20;
pub const RING_GAP: i32 = 20;
pub const RING_STONE_CHANCE: f64 = 0.10;
pub const RING_ORE_CHANCE: f64 = 0.001;

// ---------------------------------------------------------------------------------------------------------------
// The grid (Q22)
// ---------------------------------------------------------------------------------------------------------------

/// The nearest multiple of `s` to `v`; exact halves round away from zero.
pub fn round_to_multiple(v: i64, s: i64) -> i64 {
    let q = v.div_euclid(s);
    let r = v.rem_euclid(s);
    if 2 * r > s || (2 * r == s && v >= 0) {
        (q + 1) * s
    } else {
        q * s
    }
}

/// The grid cell (i, j) nearest to a block column.
pub fn cell_of(x: i32, z: i32, c: &IsleConfig) -> (i32, i32) {
    let s = c.spacing();
    ((round_to_multiple(x as i64, s) / s) as i32, (round_to_multiple(z as i64, s) / s) as i32)
}

/// The isle centre of a cell: (i x S, Y, j x S), none for (0, 0), when disabled, or off the i32 range.
pub fn isle_centre(i: i32, j: i32, c: &IsleConfig) -> Option<Pos> {
    if !c.enabled || (i == 0 && j == 0) {
        return None;
    }
    let s = c.spacing.max(1);
    Some(Pos::new(i.checked_mul(s)?, c.crystal_y, j.checked_mul(s)?))
}

/// The centre nearest to a block column (if that cell has an isle).
pub fn nearest_centre(x: i32, z: i32, c: &IsleConfig) -> Option<Pos> {
    let (i, j) = cell_of(x, z, c);
    isle_centre(i, j, c)
}

fn horizontal(x: f64, z: f64, centre: Pos) -> f64 {
    let dx = x - centre.x as f64;
    let dz = z - centre.z as f64;
    (dx * dx + dz * dz).sqrt()
}

/// The isle a chunk works on: the centre nearest the chunk's minimum corner, if that corner is within
/// 5 x `isleRadius` blocks of it (horizontal distance).
pub fn chunk_isle(chunk_x: i32, chunk_z: i32, c: &IsleConfig) -> Option<Pos> {
    let (x, z) = (chunk_x * 16, chunk_z * 16);
    let centre = nearest_centre(x, z, c)?;
    (horizontal(x as f64, z as f64, centre) <= (WORK_RADII * c.radius) as f64).then_some(centre)
}

/// How much of the vanilla End island height noise a chunk keeps: 0 = forced fully empty (within 768 blocks of a
/// centre, measured from the chunk's middle), rising linearly to 1 = normal at 896. Always 1 for the (0, 0) cell
/// and when the isle is disabled. The game blends: noise = empty + w x (normal - empty).
pub fn terrain_weight(chunk_x: i32, chunk_z: i32, c: &IsleConfig) -> f64 {
    let (mx, mz) = (chunk_x * 16 + 8, chunk_z * 16 + 8);
    let Some(centre) = nearest_centre(mx, mz, c) else { return 1.0 };
    let d = horizontal(mx as f64, mz as f64, centre);
    ((d - CLEAR_RADIUS) / (BLEND_RADIUS - CLEAR_RADIUS)).clamp(0.0, 1.0)
}

/// Whether the biome at a block column is forced to plain `minecraft:the_end` (within 768 blocks of a centre).
pub fn forces_end_biome(x: i32, z: i32, c: &IsleConfig) -> bool {
    nearest_centre(x, z, c).is_some_and(|centre| horizontal(x as f64, z as f64, centre) <= CLEAR_RADIUS)
}

// ---------------------------------------------------------------------------------------------------------------
// Noise
// ---------------------------------------------------------------------------------------------------------------

/// Seeded 2D simplex noise, output in about -1..1.
#[derive(Clone, Debug)]
pub struct Simplex {
    perm: [u8; 512],
}

const GRAD: [(f64, f64); 12] = [
    (1.0, 1.0),
    (-1.0, 1.0),
    (1.0, -1.0),
    (-1.0, -1.0),
    (1.0, 0.0),
    (-1.0, 0.0),
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (0.0, -1.0),
];

impl Simplex {
    pub fn new(seed: u64) -> Self {
        let mut p: Vec<u8> = (0..=255u8).collect();
        let mut rng = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
        for i in (1..256usize).rev() {
            let j = rng.range(0, i as i64) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for (i, v) in perm.iter_mut().enumerate() {
            *v = p[i & 255];
        }
        Simplex { perm }
    }

    pub fn noise(&self, x: f64, y: f64) -> f64 {
        let f2 = 0.5 * (3f64.sqrt() - 1.0);
        let g2 = (3.0 - 3f64.sqrt()) / 6.0;
        let s = (x + y) * f2;
        let i = (x + s).floor();
        let j = (y + s).floor();
        let t = (i + j) * g2;
        let x0 = x - (i - t);
        let y0 = y - (j - t);
        let (i1, j1) = if x0 > y0 { (1usize, 0usize) } else { (0, 1) };
        let x1 = x0 - i1 as f64 + g2;
        let y1 = y0 - j1 as f64 + g2;
        let x2 = x0 - 1.0 + 2.0 * g2;
        let y2 = y0 - 1.0 + 2.0 * g2;
        let ii = (i as i64).rem_euclid(256) as usize;
        let jj = (j as i64).rem_euclid(256) as usize;
        let p = &self.perm;
        let corner = |g: usize, x: f64, y: f64| {
            let t = 0.5 - x * x - y * y;
            if t < 0.0 {
                0.0
            } else {
                let (gx, gy) = GRAD[g % 12];
                t * t * t * t * (gx * x + gy * y)
            }
        };
        let n0 = corner(p[ii + p[jj] as usize] as usize, x0, y0);
        let n1 = corner(p[ii + i1 + p[jj + j1] as usize] as usize, x1, y1);
        let n2 = corner(p[ii + 1 + p[jj + 1] as usize] as usize, x2, y2);
        70.0 * (n0 + n1 + n2)
    }
}

/// The per-chunk random source for isle work (same world seed and chunk = same isle).
pub fn chunk_rng(world_seed: u64, chunk_x: i32, chunk_z: i32) -> Rng {
    let mut h = world_seed ^ 0xD1B5_4A32_D192_ED03;
    h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (chunk_x as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB) ^ (chunk_z as i64 as u64).wrapping_mul(0x2545_F491_4F6C_DD1D);
    Rng(h | 1)
}

// ---------------------------------------------------------------------------------------------------------------
// Shape
// ---------------------------------------------------------------------------------------------------------------

/// Blocks the isle (and its obelisks) place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IsleBlock {
    EndStone,
    Obsidian,
    ChargedObsidian,
    CaveAir,
    EndSolariumOre,
    EclipseCrystal,
    EclipseCrystalPart,
    NetherBricks,
    IronBars,
    NetherBrickSlab,
    Fire,
}

impl IsleBlock {
    pub fn id(self) -> &'static str {
        match self {
            IsleBlock::EndStone => "minecraft:end_stone",
            IsleBlock::Obsidian => "minecraft:obsidian",
            IsleBlock::ChargedObsidian => "sunnyevolution:charged_obsidian",
            IsleBlock::CaveAir => "minecraft:cave_air",
            IsleBlock::EndSolariumOre => "sunnyevolution:end_solarium_ore",
            IsleBlock::EclipseCrystal => "sunnyevolution:eclipse_crystal",
            IsleBlock::EclipseCrystalPart => "sunnyevolution:eclipse_crystal_part",
            IsleBlock::NetherBricks => "minecraft:nether_bricks",
            IsleBlock::IronBars => "minecraft:iron_bars",
            IsleBlock::NetherBrickSlab => "minecraft:nether_brick_slab",
            IsleBlock::Fire => "minecraft:fire",
        }
    }
}

/// What the world holds at a position before the isle writes there (as the shape rules see it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Air,
    CaveAir,
    EndStone,
    Obsidian,
    Other,
}

impl Ground {
    fn of(b: IsleBlock) -> Ground {
        match b {
            IsleBlock::EndStone => Ground::EndStone,
            IsleBlock::Obsidian => Ground::Obsidian,
            IsleBlock::CaveAir => Ground::CaveAir,
            _ => Ground::Other,
        }
    }
}

/// The main island's height position plateau: 2.5h below 0.4, 1 from 0.4 to 0.6, 1 - 2.5(h - 0.6) to 1, else 0.
pub fn plateau(h: f64) -> f64 {
    if (0.0..0.4).contains(&h) {
        2.5 * h
    } else if (0.4..=0.6).contains(&h) {
        1.0
    } else if h > 0.6 && h <= 1.0 {
        1.0 - 2.5 * (h - 0.6)
    } else {
        0.0
    }
}

/// Main island density at offset (dx, dy, dz) from the centre, and its scaled distance (09 "Shape").
pub fn main_density(dx: i32, dy: i32, dz: i32, centre: Pos, rd: f64, noise: &Simplex) -> (f64, f64) {
    let d3 = ((dx * dx + dy * dy + dz * dz) as f64).sqrt();
    let dist = d3 * 80.0 / rd;
    let falloff = 1.0 / (0.05 * dist.max(1e-9));
    let h = 0.5 + dy as f64 / 32.0;
    let pl = plateau(h);
    if pl <= 0.0 {
        return (0.0, dist);
    }
    let mut surface = 0.0;
    for k in 1..=4 {
        let kf = k as f64;
        let n = noise.noise(dx as f64 / rd * kf + centre.x as f64, dz as f64 / rd * kf + centre.z as f64);
        surface += (n + 1.0) / 2.0 * 0.01 * (10.0 * kf - 0.001 * dist);
    }
    let surface = surface.max(0.0) + (0.5 - (h - 0.5).abs()) * 0.15;
    (falloff * pl * surface, dist)
}

/// What the core does to one position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreAction {
    /// Place this block.
    Set(IsleBlock),
    /// Air, end stone and obsidian here become cave air (the chamber).
    Hollow,
}

/// The core rule at offset (dx, dy, dz) from the crystal; `rng` rolls the 3-block shell falloff.
pub fn core_action(dx: i32, dy: i32, dz: i32, rng: &mut Rng) -> Option<CoreAction> {
    let a = dy.abs();
    if a > CORE_HALF_HEIGHT {
        return None;
    }
    let inner = (a - 3) as f64;
    let mut o = ((10 - a) as f64 / 10.0 * 20.0).floor() as i64;
    o -= (o * o) / 100;
    let q = 20.0 - (a * a) as f64 / 10.0;
    let d2 = (dx * dx + dy * dy + dz * dz) as f64;
    let d = d2.sqrt();
    if d > q {
        return None;
    }
    if d > q - 3.0 {
        // Falloff over the last 3 blocks of the shell.
        let keep = 1.0 - (d - (q - 3.0)) / 3.0;
        if rng.f64() >= keep {
            return None;
        }
    }
    let hd = ((dx * dx + dz * dz) as f64).sqrt();
    Some(if hd < inner {
        if d2 <= (CHARGED_RADIUS * CHARGED_RADIUS) as f64 {
            CoreAction::Set(IsleBlock::ChargedObsidian)
        } else {
            CoreAction::Set(IsleBlock::Obsidian)
        }
    } else if hd >= o as f64 {
        CoreAction::Set(IsleBlock::Obsidian)
    } else {
        CoreAction::Hollow
    })
}

/// Whether a horizontal distance from the centre lies in one of the 4 debris rings.
pub fn in_ring(hd: f64, rd: i32) -> bool {
    (0..RING_COUNT).any(|n| {
        let outer = (4 * rd - n * (RING_WIDTH + RING_GAP)) as f64;
        hd < outer && hd >= outer - RING_WIDTH as f64
    })
}

/// The ring column height: C.y + 10 + floor((C.x - x) x 0.1) + random -5..4 (a tilted disc).
pub fn ring_height(x: i32, centre: Pos, rng: &mut Rng) -> i32 {
    centre.y + 10 + ((centre.x - x) as f64 * 0.1).floor() as i32 + rng.range(-5, 4) as i32
}

/// The eclipse crystal and its part blocks (2 above and 2 below).
pub fn crystal_blocks(centre: Pos) -> Vec<(Pos, IsleBlock)> {
    let mut v = vec![(centre, IsleBlock::EclipseCrystal)];
    for dy in [-2, -1, 1, 2] {
        v.push((centre + Pos::new(0, dy, 0), IsleBlock::EclipseCrystalPart));
    }
    v
}

/// One chunk's isle work.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkPlan {
    /// Blocks to write, sorted by position.
    pub blocks: Vec<(Pos, IsleBlock)>,
    /// Set in the chunk that holds the centre: start the fight manager for this isle here.
    pub fight_origin: Option<Pos>,
}

/// The isle work of one chunk (09 "Shape"): main island, core, rings (all skipped in void mode), then the crystal.
/// `ground` answers for positions the plan has not written yet.
pub fn generate_chunk(
    chunk_x: i32,
    chunk_z: i32,
    c: &IsleConfig,
    world_seed: u64,
    ground: &dyn Fn(Pos) -> Ground,
) -> ChunkPlan {
    let Some(centre) = chunk_isle(chunk_x, chunk_z, c) else { return ChunkPlan::default() };
    let mut out: BTreeMap<Pos, IsleBlock> = BTreeMap::new();
    let mut rng = chunk_rng(world_seed, chunk_x, chunk_z);
    let (x0, z0) = (chunk_x * 16, chunk_z * 16);
    let rd = c.rd();
    let at = |out: &BTreeMap<Pos, IsleBlock>, p: Pos| out.get(&p).map(|&b| Ground::of(b)).unwrap_or_else(|| ground(p));
    if !c.void_mode {
        // Main island: density > 0.1 needs a scaled distance under about 215 (3D < 2.7 Rd); skip chunks beyond.
        let near = horizontal((x0 + 8) as f64, (z0 + 8) as f64, centre) <= 2.75 * rd + 12.0;
        if near {
            let noise = Simplex::new(world_seed);
            for x in x0..x0 + 16 {
                for z in z0..z0 + 16 {
                    for y in centre.y - MAIN_HALF_HEIGHT..=centre.y + MAIN_HALF_HEIGHT {
                        let (dx, dy, dz) = (x - centre.x, y - centre.y, z - centre.z);
                        let (density, dist) = main_density(dx, dy, dz, centre, rd, &noise);
                        let p = Pos::new(x, y, z);
                        if density > 0.1 && at(&out, p) == Ground::Air {
                            let stone = dist > 60.0 || dist > rng.range(0, 59) as f64;
                            out.insert(p, if stone { IsleBlock::EndStone } else { IsleBlock::Obsidian });
                        }
                    }
                }
            }
        }
        // Core chamber.
        for x in x0.max(centre.x - 20)..(x0 + 16).min(centre.x + 21) {
            for z in z0.max(centre.z - 20)..(z0 + 16).min(centre.z + 21) {
                for y in centre.y - CORE_HALF_HEIGHT..=centre.y + CORE_HALF_HEIGHT {
                    let p = Pos::new(x, y, z);
                    match core_action(x - centre.x, y - centre.y, z - centre.z, &mut rng) {
                        Some(CoreAction::Set(b)) => {
                            out.insert(p, b);
                        }
                        Some(CoreAction::Hollow) => {
                            if matches!(at(&out, p), Ground::Air | Ground::EndStone | Ground::Obsidian) {
                                out.insert(p, IsleBlock::CaveAir);
                            }
                        }
                        None => {}
                    }
                }
            }
        }
        // Debris rings.
        for x in x0..x0 + 16 {
            for z in z0..z0 + 16 {
                if !in_ring(horizontal(x as f64, z as f64, centre), c.radius) {
                    continue;
                }
                let r = rng.f64();
                let block = if r < RING_ORE_CHANCE {
                    IsleBlock::EndSolariumOre
                } else if r < RING_ORE_CHANCE + RING_STONE_CHANCE {
                    IsleBlock::EndStone
                } else {
                    continue;
                };
                let p = Pos::new(x, ring_height(x, centre, &mut rng), z);
                if at(&out, p) == Ground::Air {
                    out.insert(p, block);
                }
            }
        }
    }
    let mut plan = ChunkPlan::default();
    if centre.x.div_euclid(16) == chunk_x && centre.z.div_euclid(16) == chunk_z {
        for (p, b) in crystal_blocks(centre) {
            out.insert(p, b);
        }
        plan.fight_origin = Some(centre);
    }
    plan.blocks = out.into_iter().collect();
    plan
}

// ---------------------------------------------------------------------------------------------------------------
// Obelisks (built when the fight spawns its warden crystals)
// ---------------------------------------------------------------------------------------------------------------

pub const OBELISK_BOLTS: usize = 7;
pub const OBELISK_DEPTH: i32 = 25;
/// Pillar radius 3.5 (7 wide, round).
pub const OBELISK_RADIUS_SQ: f64 = 12.25;

/// What the game does to build one obelisk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Obelisk {
    /// Lightning bolt positions (visual strikes).
    pub lightning: Vec<Pos>,
    /// Blocks to place.
    pub blocks: Vec<(Pos, IsleBlock)>,
}

/// The obelisk under a warden crystal at `p`: 7 bolts within +-2 blocks and up to 20 below; then (not in void mode)
/// the pillar from 25 below up to the block under P (filled with chance 1 - depth/25: 10 % charged obsidian, 30 %
/// nether bricks, else obsidian), the charged obsidian at P (09 "Raising the obelisks"), the fire in the crystal's
/// own block P + 1 (the crystal keeps it), the iron-bar cage on the 5x5 ring from P to 3 above and the 5x5
/// nether-brick-slab roof 4 above (S47). In void mode only the bolts and the charged obsidian.
pub fn obelisk(p: Pos, void_mode: bool, rng: &mut Rng) -> Obelisk {
    let mut o = Obelisk::default();
    for _ in 0..OBELISK_BOLTS {
        o.lightning.push(p + Pos::new(rng.range(-2, 2) as i32, -(rng.range(0, 20) as i32), rng.range(-2, 2) as i32));
    }
    if void_mode {
        o.blocks.push((p, IsleBlock::ChargedObsidian));
        return o;
    }
    for depth in 1..=OBELISK_DEPTH {
        for dx in -3..=3 {
            for dz in -3..=3 {
                if (dx * dx + dz * dz) as f64 > OBELISK_RADIUS_SQ {
                    continue;
                }
                if rng.f64() >= 1.0 - depth as f64 / OBELISK_DEPTH as f64 {
                    continue;
                }
                let r = rng.f64();
                let b = if r < 0.1 {
                    IsleBlock::ChargedObsidian
                } else if r < 0.4 {
                    IsleBlock::NetherBricks
                } else {
                    IsleBlock::Obsidian
                };
                o.blocks.push((p + Pos::new(dx, -depth, dz), b));
            }
        }
    }
    o.blocks.push((p, IsleBlock::ChargedObsidian));
    o.blocks.push((p + Pos::new(0, 1, 0), IsleBlock::Fire));
    for dy in 0..=3 {
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                if dx.abs() == 2 || dz.abs() == 2 {
                    o.blocks.push((p + Pos::new(dx, dy, dz), IsleBlock::IronBars));
                }
            }
        }
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            o.blocks.push((p + Pos::new(dx, 4, dz), IsleBlock::NetherBrickSlab));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_of(p: Pos) -> (i32, i32) {
        (p.x.div_euclid(16), p.z.div_euclid(16))
    }

    fn crystal_in(c: &IsleConfig, p: Pos) -> bool {
        let (cx, cz) = chunk_of(p);
        let plan = generate_chunk(cx, cz, c, 42, &|_| Ground::Air);
        plan.fight_origin == Some(p) && plan.blocks.contains(&(p, IsleBlock::EclipseCrystal))
    }

    #[test]
    fn rounding_halves_away_from_zero() {
        assert_eq!(round_to_multiple(5000, 10_000), 10_000);
        assert_eq!(round_to_multiple(-5000, 10_000), -10_000);
        assert_eq!(round_to_multiple(4999, 10_000), 0);
        assert_eq!(round_to_multiple(-4999, 10_000), 0);
        assert_eq!(round_to_multiple(14_999, 10_000), 10_000);
    }

    /// T-ISL-1: crystals at the axis and diagonal grid points, none at (0, 80, 0).
    #[test]
    fn t_isl_1_grid() {
        let c = IsleConfig::default();
        for p in [Pos::new(10_000, 80, 0), Pos::new(0, 80, 10_000), Pos::new(-10_000, 80, 0), Pos::new(10_000, 80, 10_000)] {
            assert!(crystal_in(&c, p), "{p:?}");
        }
        assert_eq!(isle_centre(0, 0, &c), None);
        let plan = generate_chunk(0, 0, &c, 42, &|_| Ground::Air);
        assert_eq!(plan, ChunkPlan::default());
        // Far chunks do no isle work.
        assert_eq!(chunk_isle(5000 / 16, 0, &c), None);
        // Disabled: nothing anywhere.
        let off = IsleConfig { enabled: false, ..IsleConfig::default() };
        assert!(!crystal_in(&off, Pos::new(10_000, 80, 0)));
    }

    /// T-ISL-2: the_end biome and empty terrain within 768 blocks, normal at 900, linear blend between.
    #[test]
    fn t_isl_2_terrain_clearing() {
        let c = IsleConfig::default();
        assert!(forces_end_biome(10_000 + 760, 0, &c));
        assert!(forces_end_biome(10_000, 700, &c));
        assert!(!forces_end_biome(10_000 + 900, 0, &c));
        // Chunk 625 + m has its middle at x = 10008 + 16m (z middle 8 for chunk z 0, on the axis line within 8).
        let w = |m: i32| terrain_weight(625 + m, -1, &c); // z middle -8
        assert_eq!(w(0), 0.0);
        assert_eq!(w(46), 0.0); // 744
        let d: f64 = ((10_008.0f64 + 16.0 * 51.0 - 10_000.0).powi(2) + 64.0).sqrt();
        assert!((w(51) - (d - 768.0) / 128.0).abs() < 1e-9); // about 824
        assert!(w(51) > 0.4 && w(51) < 0.5);
        assert_eq!(w(56), 1.0); // 904
        // The main island's own cell and a disabled isle keep normal terrain.
        assert_eq!(terrain_weight(0, 0, &c), 1.0);
        assert!(!forces_end_biome(100, 100, &c));
        let off = IsleConfig { enabled: false, ..IsleConfig::default() };
        assert_eq!(terrain_weight(625, 0, &off), 1.0);
    }

    /// T-ISL-3: void mode places only the crystal (no end stone or obsidian); obelisks only strike lightning.
    #[test]
    fn t_isl_3_void_mode() {
        let c = IsleConfig { void_mode: true, ..IsleConfig::default() };
        let centre = Pos::new(10_000, 80, 0);
        for dx in -2..=2 {
            for dz in -2..=2 {
                let (cx, cz) = chunk_of(centre);
                let plan = generate_chunk(cx + dx, cz + dz, &c, 7, &|_| Ground::Air);
                for (_, b) in &plan.blocks {
                    assert!(matches!(b, IsleBlock::EclipseCrystal | IsleBlock::EclipseCrystalPart), "{b:?}");
                }
            }
        }
        assert!(crystal_in(&c, centre));
        let o = obelisk(Pos::new(0, 120, 0), true, &mut Rng(3));
        assert_eq!(o.blocks, vec![(Pos::new(0, 120, 0), IsleBlock::ChargedObsidian)]);
        assert_eq!(o.lightning.len(), 7);
    }

    /// T-ISL-4: charged obsidian within 9 of the crystal in the filled core; cave air around the crystal.
    #[test]
    fn t_isl_4_core() {
        let c = IsleConfig::default();
        let centre = Pos::new(10_000, 80, 0);
        let (cx, cz) = chunk_of(centre);
        let plan = generate_chunk(cx, cz, &c, 11, &|_| Ground::Air);
        let map: BTreeMap<Pos, IsleBlock> = plan.blocks.iter().copied().collect();
        // Beside the crystal: the hollow chamber.
        for d in [3, 5, 10] {
            assert_eq!(map.get(&(centre + Pos::new(d, 0, 0))), Some(&IsleBlock::CaveAir), "x+{d}");
            assert_eq!(map.get(&(centre + Pos::new(d, 0, d))), Some(&IsleBlock::CaveAir), "xz+{d}");
        }
        // Above and below the crystal parts: the filled inner core, charged within 9 blocks.
        for dy in [4, 5, 6, 8, -4, -6, -8] {
            assert_eq!(map.get(&(centre + Pos::new(0, dy, 0))), Some(&IsleBlock::ChargedObsidian), "dy {dy}");
        }
        assert_eq!(map.get(&(centre + Pos::new(1, 6, 1))), Some(&IsleBlock::ChargedObsidian));
        // Every filled inner-core block within 9 is charged; none beyond 9.
        for (p, b) in &map {
            if *b == IsleBlock::ChargedObsidian {
                assert!(p.dist_sq(centre) <= 81, "{p:?}");
            }
        }
        // The crystal itself and its parts.
        assert_eq!(map.get(&centre), Some(&IsleBlock::EclipseCrystal));
        assert_eq!(map.get(&(centre + Pos::new(0, 2, 0))), Some(&IsleBlock::EclipseCrystalPart));
        assert_eq!(map.get(&(centre + Pos::new(0, -2, 0))), Some(&IsleBlock::EclipseCrystalPart));
        // The core's outer wall is obsidian (layer 0: outer radius 16).
        assert_eq!(map.get(&(centre + Pos::new(15, 0, 6))), Some(&IsleBlock::Obsidian));
    }

    #[test]
    fn core_numbers() {
        let mut r = Rng(1);
        // Layer 0: no inner solid, hollow to 16, wall 16..17 for sure.
        assert_eq!(core_action(0, 0, 15, &mut r), Some(CoreAction::Hollow));
        assert_eq!(core_action(16, 0, 0, &mut r), Some(CoreAction::Set(IsleBlock::Obsidian)));
        assert_eq!(core_action(21, 0, 0, &mut r), None);
        // Layer 5: inner radius 2, outer 9.
        assert_eq!(core_action(1, 5, 0, &mut r), Some(CoreAction::Set(IsleBlock::ChargedObsidian)));
        assert_eq!(core_action(5, 5, 0, &mut r), Some(CoreAction::Hollow));
        assert_eq!(core_action(9, 5, 0, &mut r), Some(CoreAction::Set(IsleBlock::Obsidian)));
        assert_eq!(core_action(0, 11, 0, &mut r), None);
    }

    #[test]
    fn main_island_and_rings() {
        let c = IsleConfig::default();
        let noise = Simplex::new(5);
        let centre = Pos::new(10_000, 80, 0);
        // Dense near the centre, empty far out and above the plateau.
        assert!(main_density(30, 0, 0, centre, 160.0, &noise).0 > 0.1);
        assert!(main_density(600, 0, 0, centre, 160.0, &noise).0 < 0.1);
        assert_eq!(main_density(0, 20, 0, centre, 160.0, &noise).0, 0.0);
        assert_eq!(plateau(0.5), 1.0);
        assert!((plateau(0.2) - 0.5).abs() < 1e-12);
        assert!((plateau(0.8) - 0.5).abs() < 1e-12);
        // Rings: [620, 640), [580, 600), [540, 560), [500, 520).
        assert!(in_ring(630.0, 160) && in_ring(620.0, 160) && !in_ring(640.0, 160));
        assert!(!in_ring(610.0, 160) && in_ring(590.0, 160) && in_ring(505.0, 160) && !in_ring(490.0, 160));
        // A ring chunk places only end stone / ore, within the tilted disc's heights.
        let (cx, cz) = ((centre.x + 630).div_euclid(16), 0);
        let plan = generate_chunk(cx, cz, &c, 9, &|_| Ground::Air);
        assert!(!plan.blocks.is_empty());
        for (p, b) in &plan.blocks {
            assert!(matches!(b, IsleBlock::EndStone | IsleBlock::EndSolariumOre));
            let base = centre.y + 10 + ((centre.x - p.x) as f64 * 0.1).floor() as i32;
            assert!((base - 5..=base + 4).contains(&p.y));
        }
        // Existing ground is respected: no isle blocks into solid ground except the core's Set.
        let plan = generate_chunk(cx, cz, &c, 9, &|_| Ground::Other);
        assert!(plan.blocks.is_empty());
        // Same seed, same isle.
        let a = generate_chunk(625, 1, &c, 99, &|_| Ground::Air);
        let b = generate_chunk(625, 1, &c, 99, &|_| Ground::Air);
        assert_eq!(a, b);
        assert!(a.blocks.iter().any(|(_, b)| *b == IsleBlock::EndStone));
    }

    #[test]
    fn obelisk_shape() {
        let p = Pos::new(100, 120, 0);
        let o = obelisk(p, false, &mut Rng(77));
        assert_eq!(o.lightning.len(), 7);
        for l in &o.lightning {
            assert!((l.x - p.x).abs() <= 2 && (l.z - p.z).abs() <= 2 && l.y <= p.y && l.y >= p.y - 20);
        }
        assert!(o.blocks.contains(&(p + Pos::new(0, 1, 0), IsleBlock::Fire)));
        assert!(o.blocks.contains(&(p, IsleBlock::ChargedObsidian)));
        let bars = o.blocks.iter().filter(|(_, b)| *b == IsleBlock::IronBars).count();
        assert_eq!(bars, 16 * 4);
        let roof = o.blocks.iter().filter(|(q, b)| *b == IsleBlock::NetherBrickSlab && q.y == p.y + 4).count();
        assert_eq!(roof, 25);
        for (q, b) in &o.blocks {
            if matches!(b, IsleBlock::Obsidian | IsleBlock::NetherBricks | IsleBlock::ChargedObsidian) && *q != p {
                let (dx, dz) = (q.x - p.x, q.z - p.z);
                assert!((dx * dx + dz * dz) as f64 <= 12.25);
                assert!(q.y < p.y && q.y >= p.y - 25);
            }
        }
        // The top pillar layer is nearly full, the bottom one empty.
        let layer = |d: i32| o.blocks.iter().filter(|(q, _)| q.y == p.y - d).count();
        assert_eq!(layer(25), 0);
        assert!(layer(1) >= 30);
    }

    #[test]
    fn simplex_range() {
        let n = Simplex::new(1);
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 0.0;
        for i in 0..2000 {
            let v = n.noise(i as f64 * 0.137, i as f64 * -0.071 + 3.0);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        assert!(lo >= -1.01 && hi <= 1.01 && hi - lo > 0.5);
    }
}
