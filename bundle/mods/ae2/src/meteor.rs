//! AE2's meteorites (appeng.worldgen.meteorite, AE2 15.4.12) as the fork's own structure type (514ecf9's
//! `register_structure_type`): `data/ae2/worldgen/structure/meteorite.json` (`"type": "ae2:meteorite"`, biomes
//! `#ae2:has_meteorites`, step top_layer_modification) and the `ae2:meteorite` structure set (random_spread, spacing
//! 32, separation 8, salt 124895654) are the game's: it picks the start chunks by the seed, checks the biome and calls
//! the piece once in each chunk its box covers.
//!
//! As Java, the start (MeteoriteStructure.generatePieces) works everything out on the worker, the biome's choices
//! included: the worker reads the noise biome (`GenerationContext::noise_biome`) and looks its tags and climate up in a
//! table the server builds when the overworld loads (`level_load`, before its spawn chunks; again after `/reload`). Each
//! chunk's part is placed in generation (MeteoriteStructurePiece.postProcess -> MeteoritePlacer, clipped to the chunk).
//!
//! Older saves: a piece saved by the earlier port (`meteor` int array: the start without the biome's choices), and a
//! start found while the table isn't built, keep the earlier path: the piece notes each chunk it covers and the
//! server's ticks place it (the Host has `biome_at`, `biome_in_tag`, `biome_properties`), 2 chunks a tick.

use crate::util::*;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, RwLock};

/// `ChunkGenerator.getSeaLevel()` in the overworld presets (the older path's; the worker asks its context).
const SEA_LEVEL: i32 = 63;
/// MeteoriteStructurePiece.createBoundingBox: the meteor's chunk +-64 blocks.
const RANGE: i32 = 64;
/// Chunks placed a server tick by the older path (a chunk near the crater writes a few thousand blocks).
const CHUNKS_PER_TICK: usize = 2;

/// Java's `java.util.Random` LCG, as `WorldgenRandom` over a `LegacyRandomSource` draws from it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Random(u64);
impl Random {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const MASK: u64 = (1 << 48) - 1;
    fn new(seed: i64) -> Self {
        Random((seed as u64 ^ Self::MULTIPLIER) & Self::MASK)
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }
    fn next_int(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
    fn next_long(&mut self) -> i64 {
        let high = i64::from(self.next(32)) << 32;
        high.wrapping_add(i64::from(self.next(32)))
    }
    fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * (1.0 / 16_777_216.0)
    }
    fn next_double(&mut self) -> f64 {
        let bits = (i64::from(self.next(26)) << 27) + i64::from(self.next(27));
        bits as f64 * (1.0 / 9_007_199_254_740_992.0)
    }
    /// `WorldgenRandom.setLargeFeatureSeed`.
    fn large_feature(seed: i64, x: i32, z: i32) -> Self {
        let mut r = Random::new(seed);
        let a = r.next_long();
        let b = r.next_long();
        Random::new(i64::from(x).wrapping_mul(a) ^ i64::from(z).wrapping_mul(b) ^ seed)
    }
}

/// CraterType, in Java's order (the saved `t` byte is its ordinal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Crater {
    None,
    Normal,
    Lava,
    Obsidian,
    Water,
    Snow,
    Ice,
}
impl Crater {
    const ALL: [Crater; 7] = [Crater::None, Crater::Normal, Crater::Lava, Crater::Obsidian, Crater::Water, Crater::Snow, Crater::Ice];
    fn filler(self) -> &'static str {
        match self {
            Crater::None | Crater::Normal => "minecraft:air",
            Crater::Lava => "minecraft:lava",
            Crater::Obsidian => "minecraft:obsidian",
            Crater::Water => "minecraft:water",
            Crater::Snow => "minecraft:snow_block",
            Crater::Ice => "minecraft:ice",
        }
    }
}

/// FalloutMode (NONE is never chosen; the saved `f` byte is Java's ordinal: DEFAULT 1 .. ICE_SNOW 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fallout {
    Default,
    Sand,
    Terracotta,
    IceSnow,
}
impl Fallout {
    const ALL: [Fallout; 4] = [Fallout::Default, Fallout::Sand, Fallout::Terracotta, Fallout::IceSnow];
}

/// FalloutCopy's blocks (the saved `ae2_copy` byte is the index).
const COPIED: [&str; 5] = ["minecraft:cobblestone", "minecraft:terracotta", "minecraft:snow_block", "minecraft:sand", "minecraft:dirt"];

/// Guava's StatsAccumulator, as MeteoriteStructure.generatePieces uses it (the heights are finite).
#[derive(Default)]
pub(crate) struct Stats {
    count: u64,
    mean: f64,
    squares: f64,
    min: f64,
}
impl Stats {
    fn add(&mut self, value: f64) {
        if self.count == 0 {
            (self.count, self.mean, self.min) = (1, value, value);
        } else {
            self.count += 1;
            let delta = value - self.mean;
            self.mean += delta / self.count as f64;
            self.squares += delta * (value - self.mean);
            self.min = self.min.min(value);
        }
    }
    fn population_variance(&self) -> f64 {
        if self.count <= 1 { 0.0 } else { self.squares.max(0.0) / self.count as f64 }
    }
}

// ---- The biomes' facts

/// The biome tags MeteoriteStructure, FalloutMode and FalloutCopy ask (the port's data: `data/c/tags/worldgen/biome`).
const TAGS: [&str; 8] = ["c:ocean", "c:desert", "c:beach", "c:mesa", "c:snowy", "c:icy", "c:plains", "c:forest"];
/// Tags whose biomes get their climate read too (a biome in none of them has no tag above and the default climate).
const CLIMATE_TAGS: [&str; 2] = ["c:is_overworld", "ae2:has_meteorites"];

/// The biome reads MeteoriteStructure's choices make.
trait Biomes {
    fn in_tag(&self, biome: &str, tag: &str) -> bool;
    fn climate(&self, biome: &str) -> Option<BiomeProperties>;
}

/// The server's answers (the older path).
struct HostBiomes<'a>(&'a dyn Host, LevelRef);
impl Biomes for HostBiomes<'_> {
    fn in_tag(&self, biome: &str, tag: &str) -> bool {
        self.1.biome_in_tag(self.0, biome, tag).unwrap_or(false)
    }
    fn climate(&self, biome: &str) -> Option<BiomeProperties> {
        self.1.biome_properties(self.0, biome)
    }
}

/// The table the worker reads: each tag's biomes, and the climates.
#[derive(Default, Debug)]
pub(crate) struct Facts {
    members: [HashSet<String>; TAGS.len()],
    climate: HashMap<String, BiomeProperties>,
}
impl Biomes for Facts {
    fn in_tag(&self, biome: &str, tag: &str) -> bool {
        TAGS.iter().position(|t| *t == tag).is_some_and(|i| self.members[i].contains(biome))
    }
    fn climate(&self, biome: &str) -> Option<BiomeProperties> {
        self.climate.get(biome).copied()
    }
}

static FACTS: RwLock<Option<Arc<Facts>>> = RwLock::new(None);
/// Set by a `/reload` (`tags_updated`): the overworld's next tick builds the table again.
static FACTS_STALE: AtomicBool = AtomicBool::new(false);

fn facts() -> Option<Arc<Facts>> {
    FACTS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The table from the level's tags and biome table; false (and the table left as it was) while the biome tags
/// aren't bound yet.
fn build_facts(host: &dyn ServerHost, dim: &str) -> bool {
    let Some(level) = host.level(dim) else { return false };
    let h: &dyn Host = host;
    let tags = h.tags();
    let mut out = Facts::default();
    let mut all: HashSet<String> = HashSet::new();
    for (i, name) in TAGS.iter().chain(CLIMATE_TAGS.iter()).enumerate() {
        let Ok(id) = Identifier::parse(name) else { continue };
        let Some(key) = tags.key(&id) else { return false };
        match tags.biomes(key.typed::<BiomeKey>()) {
            TagMembers::Members(keys) => {
                for k in keys {
                    let biome = k.to_string();
                    if i < TAGS.len() {
                        out.members[i].insert(biome.clone());
                    }
                    all.insert(biome);
                }
            }
            TagMembers::Unavailable => return false,
            _ => {}
        }
    }
    for biome in all {
        if let Some(c) = level.biome_properties(h, &biome) {
            out.climate.insert(biome, c);
        }
    }
    debug(&format!("meteor: biome table built ({} biomes with a climate)", out.climate.len()));
    *FACTS.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(out));
    FACTS_STALE.store(false, Ordering::Relaxed);
    true
}

/// `level_load`: the overworld opens before its spawn chunks generate; the table is built for the worker.
pub(crate) fn level_load(host: &dyn ServerHost, dim: &str) {
    if dim != "minecraft:overworld" {
        return;
    }
    // A new world: the last one's meteorites are forgotten.
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    if !build_facts(host, dim) {
        // Not the last world's table: starts until the first tick take the older path.
        debug("meteor: biome tags not bound at level load; the table waits for the first tick");
        *FACTS.write().unwrap_or_else(|e| e.into_inner()) = None;
        FACTS_STALE.store(true, Ordering::Relaxed);
    }
}

/// `tags_updated` after a `/reload`: the tags may have changed.
pub(crate) fn tags_reloaded() {
    FACTS_STALE.store(true, Ordering::Relaxed);
}

// ---- BiomeManager.getBiome (FalloutCopy reads `level.getBiome(meteorPos)`, the zoomed biome)

/// SHA-256 of a message of at most 55 bytes (one block).
fn sha256(message: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut block = [0u8; 64];
    let n = message.len().min(55);
    block[..n].copy_from_slice(&message[..n]);
    block[n] = 0x80;
    block[56..].copy_from_slice(&((n as u64) * 8).to_be_bytes());
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let mut hash: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = hash;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
    }
    for (x, y) in hash.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *x = x.wrapping_add(y);
    }
    let mut out = [0u8; 32];
    for (i, x) in hash.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// BiomeManager.obfuscateSeed: `Hashing.sha256().hashLong(seed).asLong()` (little-endian both ways).
fn obfuscate_seed(seed: i64) -> i64 {
    let digest = sha256(&seed.to_le_bytes());
    i64::from_le_bytes(digest[..8].try_into().unwrap_or_default())
}

/// BiomeManager.getBiome's choice: the quart cell whose jittered corner is nearest the block.
fn zoom_quart(zoom_seed: i64, pos: [i32; 3]) -> [i32; 3] {
    fn next(seed: i64, add: i64) -> i64 {
        seed.wrapping_mul(seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407)).wrapping_add(add)
    }
    fn fiddle(seed: i64) -> f64 {
        ((seed >> 24).rem_euclid(1024) as f64 / 1024.0 - 0.5) * 0.9
    }
    let shifted = pos.map(|v| v.wrapping_sub(2));
    let base = shifted.map(|v| v >> 2);
    let fraction = shifted.map(|v| f64::from(v & 3) / 4.0);
    let mut best = (0usize, f64::INFINITY);
    for corner in 0..8 {
        let offset = [usize::from(corner & 4 != 0), usize::from(corner & 2 != 0), usize::from(corner & 1 != 0)];
        let q: [i64; 3] = std::array::from_fn(|a| i64::from(base[a].wrapping_add(offset[a] as i32)));
        let mut s = next(zoom_seed, q[0]);
        s = next(s, q[1]);
        s = next(s, q[2]);
        s = next(s, q[0]);
        s = next(s, q[1]);
        s = next(s, q[2]);
        let dx = fiddle(s);
        s = next(s, zoom_seed);
        let dy = fiddle(s);
        s = next(s, zoom_seed);
        let dz = fiddle(s);
        let f: [f64; 3] = std::array::from_fn(|a| fraction[a] - offset[a] as f64);
        let distance = (f[2] + dz).powi(2) + (f[1] + dy).powi(2) + (f[0] + dx).powi(2);
        if best.1 > distance {
            best = (corner, distance);
        }
    }
    let c = best.0;
    [base[0].wrapping_add(i32::from(c & 4 != 0)), base[1].wrapping_add(i32::from(c & 2 != 0)), base[2].wrapping_add(i32::from(c & 1 != 0))]
}

// ---- MeteoriteStructure

/// What the older path's worker worked out of a start: everything that needs no biome. `[land, ocean]` pairs: the
/// centre's y and the lake test for each reading of the spawn biome's ocean tag.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Start {
    center: [i32; 2],
    radius: f32,
    y: [i32; 2],
    lake: [bool; 2],
    /// The random as the crater's draws find it (determineCraterType, then the pure float).
    random: u64,
}

/// PlacedMeteoriteSettings, with FalloutCopy's block.
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pos: [i32; 3],
    radius: f32,
    crater: Crater,
    fallout: Fallout,
    pure: bool,
    lake: bool,
    copied: &'static str,
}

/// MeteoriteStructure (`ae2:meteorite`).
pub(crate) struct Meteorite;

/// MeteoriteStructurePiece: the whole meteorite (`Placed`), or, from older saves, the start noted for each chunk it
/// covers (`Legacy`).
#[derive(Debug)]
pub(crate) enum Piece {
    Placed(Settings),
    Legacy(Start),
}

/// The older path's chunks waiting for their part (`[x, z]`), and each start's settings once worked out on the server.
#[derive(Default)]
pub(crate) struct Pending {
    chunks: Vec<([i32; 2], Start)>,
    settings: HashMap<[i32; 2], Settings>,
    /// The world whose saved list was read (`data/ae2_meteor_pending.txt`), and the list as last written.
    loaded: Option<std::path::PathBuf>,
    written: String,
}
static PENDING: LazyLock<Mutex<Pending>> = LazyLock::new(Default::default);

fn pending<R>(f: impl FnOnce(&mut Pending) -> R) -> R {
    f(&mut PENDING.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The meteorites started or loaded this session (centre -> radius, centre y), for `/ae2 testmeteorites`.
type Known = HashMap<[i32; 2], (f32, i32)>;
static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Default::default);

fn note_known(m: &Settings) {
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if k.len() < 65_536 {
        k.insert([m.pos[0], m.pos[2]], (m.radius, m.pos[1]));
    }
}

/// The blocks the placer writes, by id.
const BLOCK_IDS: [&str; 26] = [
    "minecraft:air",
    "minecraft:water",
    "minecraft:lava",
    "minecraft:obsidian",
    "minecraft:stone",
    "minecraft:cobblestone",
    "minecraft:dirt",
    "minecraft:gravel",
    "minecraft:grass_block",
    "minecraft:glass",
    "minecraft:snow",
    "minecraft:snow_block",
    "minecraft:ice",
    "minecraft:terracotta",
    "minecraft:sand",
    "ae2:sky_stone_block",
    "ae2:mysterious_cube",
    "ae2:quartz_block",
    "ae2:damaged_budding_quartz",
    "ae2:chipped_budding_quartz",
    "ae2:flawed_budding_quartz",
    "ae2:flawless_budding_quartz",
    "ae2:small_quartz_bud",
    "ae2:medium_quartz_bud",
    "ae2:large_quartz_bud",
    "minecraft:bedrock",
];
/// Their keys, asked for at registration (the piece's context resolves states by key).
static KEYS: OnceLock<HashMap<&'static str, BlockKey>> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let keys = BLOCK_IDS.iter().map(|id| (*id, r.block_key(id))).collect();
    let _ = KEYS.set(keys);
    r.register_structure_type("meteorite", Meteorite);
}

/// getBaseHeight: (OCEAN_FLOOR_WG, WORLD_SURFACE_WG) of a column, each column asked once.
fn height(heights: &mut HashMap<(i32, i32), (i32, i32)>, context: &mut dyn GenerationContext, x: i32, z: i32) -> (i32, i32) {
    *heights.entry((x, z)).or_insert_with(|| {
        (context.base_height(x, z, HeightmapType::OceanFloorWg), context.base_height(x, z, HeightmapType::WorldSurfaceWg))
    })
}

/// generatePieces' centre y for one reading of the ocean tag, and locateWaterAroundTheCrater (OCEAN_FLOOR, whose
/// noise-column answer is OCEAN_FLOOR_WG's).
fn centre_y_and_lake(
    heights: &mut HashMap<(i32, i32), (i32, i32)>,
    context: &mut dyn GenerationContext,
    [center_x, center_z]: [i32; 2],
    radius: f32,
    min_y: i32,
    sea_level: i32,
    ocean: bool,
) -> (i32, bool) {
    let y_offset = f64::from(radius).ceil() as i32 + 1;
    let scan = 1.0f32.max(radius * 2.0) as i32;
    let mut stats = Stats::default();
    for x in -scan..=scan {
        for z in -scan..=scan {
            let (floor, surface) = height(heights, context, center_x + x, center_z + z);
            stats.add(f64::from(if ocean { floor } else { surface }));
        }
    }
    let mut center_y = stats.mean as i32;
    if stats.population_variance() > 5.0 {
        center_y = (f64::from(center_y) - (stats.mean - stats.min) * 0.75) as i32;
    }
    center_y -= y_offset;
    let y = (min_y + y_offset).max(center_y);
    for x in center_x - 32..=center_x + 32 {
        for z in center_z - 32..=center_z + 32 {
            let (dx, dz) = (f64::from(x - center_x), f64::from(z - center_z));
            let h = f64::from(y as f32 - radius + 1.0);
            let distance = dx * dx + dz * dz;
            let max_y = f64::from(sea_level - 1);
            if max_y > h + distance * 0.0175 && max_y < h + distance * 0.02 && height(heights, context, x, z).0 < sea_level {
                return (y, true);
            }
        }
    }
    (y, false)
}

impl StructureType for Meteorite {
    /// MeteoriteStructure.findGenerationPoint and generatePieces.
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        if !context.random().next_boolean() {
            return None;
        }
        let chunk = context.chunk();
        let (seed, min_y) = (context.seed(), context.min_y());
        // onTopOfChunkCenter(OCEAN_FLOOR_WG): the stub, whose biome must be one of the structure's.
        let (mx, mz) = (chunk.x * 16 + 7, chunk.z * 16 + 7);
        let stub_y = context.base_height(mx, mz, HeightmapType::OceanFloorWg) - 1;
        if !context.column_has_valid_biome(mx, mz, stub_y, stub_y) {
            return None;
        }
        // generatePieces, with a random seeded as the boolean's was.
        // fixA: the centre's draws shared with the compass's scan of old worlds (`centre_of`).
        let (mut random, center) = centre_of(seed, [chunk.x, chunk.z]);
        let radius = random.next_float() * 6.0 + 2.0;
        let mut heights: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
        let piece = match facts() {
            Some(facts) => {
                let sea_level = context.sea_level();
                // getBiomesWithin(x, seaLevel, z, 0): the spawn biome.
                let spawn = context.noise_biome([center[0] >> 2, sea_level >> 2, center[1] >> 2]).to_string();
                let ocean = facts.in_tag(&spawn, "c:ocean");
                let (y, lake) = centre_y_and_lake(&mut heights, context, center, radius, min_y, sea_level, ocean);
                let pos = [center[0], y, center[1]];
                let zoom = obfuscate_seed(seed);
                let mut here = |p: [i32; 3]| Some(context.noise_biome(zoom_quart(zoom, p)).to_string());
                let m = choose(&*facts, &spawn, &mut here, pos, radius, lake, &mut random);
                note_known(&m);
                Piece::Placed(m)
            }
            None => {
                // No table yet: both readings, the biome's choices left to the server (the older path).
                debug(&format!("meteor: no biome table yet; the start in chunk {} {} is placed by the server", chunk.x, chunk.z));
                let mut y = [0; 2];
                let mut lake = [false; 2];
                for (i, ocean) in [false, true].into_iter().enumerate() {
                    (y[i], lake[i]) = centre_y_and_lake(&mut heights, context, center, radius, min_y, SEA_LEVEL, ocean);
                }
                Piece::Legacy(Start { center, radius, y, lake, random: random.0 })
            }
        };
        Some(FoundStructure { position: [mx, stub_y, mz], pieces: vec![Arc::new(piece)], pool_pieces: Vec::new() })
    }

    fn load_piece(&self, _metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        Ok(Arc::new(piece_from_tag(tag)?))
    }
}

/// The piece type's loader: Java's fields (`c`, `r`, `t`, `f`, `p`, `l`, and FalloutCopy's `ae2_copy`), or the older
/// path's `meteor` ints.
fn piece_from_tag(tag: &Compound) -> Result<Piece, StructureError> {
    let err = |what: &str| StructureError::new(std::io::Error::other(format!("meteorite piece: {what}")));
    let byte = |key: &str| match tag.get(&key.into()) {
        Some(Tag::Byte(b)) => Some(*b),
        _ => None,
    };
    if let Some(Tag::Long(packed)) = tag.get(&"c".into()) {
        // MeteoriteStructurePiece(CompoundTag).
        let radius = match tag.get(&"r".into()) {
            Some(Tag::Float(bits)) => f32::from_bits(*bits),
            _ => return Err(err("no radius")),
        };
        let crater = byte("t").and_then(|b| Crater::ALL.get(b as usize).copied()).ok_or_else(|| err("bad crater"))?;
        let fallout = byte("f").and_then(|b| Fallout::ALL.get((b as usize).wrapping_sub(1)).copied()).ok_or_else(|| err("bad fallout"))?;
        let copied = COPIED[byte("ae2_copy").map_or(0, |b| b as usize).min(COPIED.len() - 1)];
        let m = Settings { pos: unpack_pos(*packed), radius, crater, fallout, pure: byte("p").unwrap_or(0) != 0, lake: byte("l").unwrap_or(0) != 0, copied };
        note_known(&m);
        return Ok(Piece::Placed(m));
    }
    let ints = match tag.get(&"meteor".into()) {
        Some(Tag::IntArray(v)) if v.len() == 9 => v.clone(),
        _ => return Err(err("no saved meteor")),
    };
    Ok(Piece::Legacy(Start {
        center: [ints[0], ints[1]],
        radius: f32::from_bits(ints[2] as u32),
        y: [ints[3], ints[4]],
        lake: [ints[5] != 0, ints[6] != 0],
        random: (ints[7] as u32 as u64) | ((ints[8] as u32 as u64) << 32),
    }))
}

/// BlockPos.asLong.
fn pack_pos([x, y, z]: [i32; 3]) -> i64 {
    ((i64::from(x) & 0x3FF_FFFF) << 38) | ((i64::from(z) & 0x3FF_FFFF) << 12) | (i64::from(y) & 0xFFF)
}

/// BlockPos.of(long).
fn unpack_pos(packed: i64) -> [i32; 3] {
    [(packed >> 38) as i32, (packed << 52 >> 52) as i32, (packed << 26 >> 38) as i32]
}

impl StructurePiece for Piece {
    fn bounding_box(&self) -> BoundingBox {
        match self {
            // MeteoriteStructurePiece.createBoundingBox: one block high, at the centre's y.
            Piece::Placed(m) => {
                let (cx, cz) = (m.pos[0] >> 4 << 4, m.pos[2] >> 4 << 4);
                BoundingBox::new([cx - RANGE, m.pos[1], cz - RANGE], [cx + 15 + RANGE, m.pos[1], cz + 15 + RANGE])
            }
            Piece::Legacy(s) => {
                let (cx, cz) = (s.center[0] >> 4 << 4, s.center[1] >> 4 << 4);
                let y = s.y[0].min(s.y[1]);
                BoundingBox::new([cx - RANGE, y, cz - RANGE], [cx + 15 + RANGE, s.y[0].max(s.y[1]), cz + 15 + RANGE])
            }
        }
    }

    /// MeteoriteStructurePiece.postProcess: MeteoritePlacer over the chunk (the older path's piece notes the chunk).
    fn post_process(&self, context: &mut dyn PieceContext) -> Result<(), StructureError> {
        match self {
            Piece::Placed(m) => place_in_generation(context, m),
            Piece::Legacy(start) => {
                let c = context.chunk();
                pending(|p| {
                    if p.chunks.len() < 8192 {
                        p.chunks.push(([c.x, c.z], *start));
                    }
                });
            }
        }
        Ok(())
    }

    fn add_additional_save_data(&self, tag: &mut Compound) {
        match self {
            // MeteoriteStructurePiece.addAdditionalSaveData, and FalloutCopy's block.
            Piece::Placed(m) => {
                tag.insert("r".into(), Tag::Float(m.radius.to_bits()));
                tag.insert("c".into(), Tag::Long(pack_pos(m.pos)));
                tag.insert("t".into(), Tag::Byte(Crater::ALL.iter().position(|c| *c == m.crater).unwrap_or(1) as i8));
                tag.insert("f".into(), Tag::Byte(Fallout::ALL.iter().position(|f| *f == m.fallout).unwrap_or(0) as i8 + 1));
                tag.insert("p".into(), Tag::Byte(i8::from(m.pure)));
                tag.insert("l".into(), Tag::Byte(i8::from(m.lake)));
                tag.insert("ae2_copy".into(), Tag::Byte(COPIED.iter().position(|c| *c == m.copied).unwrap_or(0) as i8));
            }
            Piece::Legacy(s) => {
                let ints = vec![
                    s.center[0],
                    s.center[1],
                    s.radius.to_bits() as i32,
                    s.y[0],
                    s.y[1],
                    i32::from(s.lake[0]),
                    i32::from(s.lake[1]),
                    s.random as u32 as i32,
                    (s.random >> 32) as u32 as i32,
                ];
                tag.insert("meteor".into(), Tag::IntArray(ints));
            }
        }
    }
}

/// The rest of MeteoriteStructure.generatePieces once the spawn biome is known: determineCraterType, the pure float,
/// FalloutMode.fromBiome and FalloutCopy's block (from the biome at the meteor, `here`).
fn choose(b: &dyn Biomes, spawn: &str, here: &mut dyn FnMut([i32; 3]) -> Option<String>, pos: [i32; 3], radius: f32, lake: bool, random: &mut Random) -> Settings {
    let ocean = b.in_tag(spawn, "c:ocean");
    let crater = crater_type(b, spawn, pos, ocean, random);
    let pure = random.next_float() > 0.9;
    let fallout = fallout_of(b, spawn);
    // FalloutCopy's block, from `level.getBiome(meteorPos)`.
    let here = here(pos).unwrap_or_else(|| spawn.to_owned());
    let copied = copied_of(b, &here);
    Settings { pos, radius, crater, fallout, pure, lake, copied }
}

/// FalloutMode.fromBiome: SAND (desert, beach), then TERRACOTTA (mesa), then ICE_SNOW (snowy, icy).
fn fallout_of(b: &dyn Biomes, biome: &str) -> Fallout {
    let t = |tag: &str| b.in_tag(biome, tag);
    if t("c:desert") || t("c:beach") {
        Fallout::Sand
    } else if t("c:mesa") {
        Fallout::Terracotta
    } else if t("c:snowy") || t("c:icy") {
        Fallout::IceSnow
    } else {
        Fallout::Default
    }
}

/// FalloutCopy's block for the biome the meteor is in.
fn copied_of(b: &dyn Biomes, biome: &str) -> &'static str {
    let h = |tag: &str| b.in_tag(biome, tag);
    if h("c:mesa") {
        COPIED[1]
    } else if h("c:icy") {
        COPIED[2]
    } else if h("c:beach") || h("c:desert") {
        COPIED[3]
    } else if h("c:plains") || h("c:forest") {
        COPIED[4]
    } else {
        COPIED[0]
    }
}

/// CraterType.values(), in its order (the meteorite placer's `mode`).
pub(crate) const CRATERS: [(Crater, &str); 7] = [
    (Crater::None, "NONE"),
    (Crater::Normal, "NORMAL"),
    (Crater::Lava, "LAVA"),
    (Crater::Obsidian, "OBSIDIAN"),
    (Crater::Water, "WATER"),
    (Crater::Snow, "SNOW"),
    (Crater::Ice, "ICE"),
];

/// MeteoriteSpawner.trySpawnMeteoriteAtSuitableHeight: from `start`, down a step (`min(5, ceil(radius) + 1)`) at a time
/// while above `10 + step`, the first suitable height (its areSurroundingsSuitable counts blocks of a fixed box, so the
/// first step is always suitable). None: too low.
pub(crate) fn spawn_height(start_y: i32, radius: f32) -> Option<i32> {
    let step = 5.min(radius.ceil() as i32 + 1);
    let y = start_y - step;
    (y > 10 + step).then_some(y)
}

/// MeteoritePlacerItem.onItemUseFirst: a meteorite of `radius`, `crater` and `pure` at the suitable height under
/// `pos`, its fallout and copied block from the biome there and no crater lake, placed at once by the server in the
/// box around `pos` (`range` across, 10 up and down). The y it went to and the range, or None for an unsuitable
/// location.
pub(crate) fn place_debug(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, radius: f32, crater: Crater, pure: bool, seed: i64) -> Option<(i32, i32)> {
    let y = spawn_height(pos[1], radius)?;
    let at = [pos[0], y, pos[2]];
    let biome = level.biome_at(&*host, at).unwrap_or_default();
    let (fallout, copied) = {
        let b = HostBiomes(&*host, level);
        (fallout_of(&b, &biome), copied_of(&b, &biome))
    };
    let m = Settings { pos: at, radius, crater, fallout, pure, lake: false, copied };
    // Since we don't know yet if the meteorite will be underground or not, we have to assume maximum size.
    let range = ((radius * 2.0 + 5.0) * 5.0).ceil() as i32;
    let bounds = [pos[0] - range, pos[1] - 10, pos[2] - range, pos[0] + range, pos[1] + 10, pos[2] + range];
    let blocks = {
        let h: &dyn Host = &*host;
        let get = |id: &str| h.block_state_id(id);
        let up = |id: &str| h.block_state_id(&format!("{id}[facing=up]"));
        States::new(&m, &get, &up)?
    };
    Placer::new(&mut ByServer { host, level, random: Random::new(seed) }, blocks, &m, bounds).place();
    Some((y, range))
}

// ---- The older path: the server's half

/// The older path's settings, now the biomes can be read; None while the centre's column isn't loaded.
fn settings(host: &dyn Host, level: LevelRef, s: &Start) -> Option<Settings> {
    let [cx, cz] = s.center;
    // getBiomesWithin(x, seaLevel, z, 0): the spawn biome.
    let spawn = level.biome_at(host, [cx, SEA_LEVEL, cz])?;
    let b = HostBiomes(host, level);
    let i = usize::from(b.in_tag(&spawn, "c:ocean"));
    let pos = [cx, s.y[i], cz];
    let mut here = |p: [i32; 3]| level.biome_at(host, p);
    Some(choose(&b, &spawn, &mut here, pos, s.radius, s.lake[i], &mut Random(s.random)))
}

/// determineCraterType: 0 to 4 floats, by the spawn biome's climate.
fn crater_type(b: &dyn Biomes, biome: &str, pos: [i32; 3], ocean: bool, random: &mut Random) -> Crater {
    let climate = b.climate(biome);
    let temp = climate.as_ref().map_or(0.8, |c| c.temperature);
    let precipitation = climate.as_ref().is_none_or(|c| c.has_precipitation);
    if ocean {
        return Crater::None;
    }
    if random.next_float() <= 0.5 {
        return Crater::Normal;
    }
    // Biome.coldEnoughToSnow: the height-adjusted temperature (above sea level + 17) below 0.15.
    let adjusted = if pos[1] > SEA_LEVEL + 17 { temp - (pos[1] - (SEA_LEVEL + 17)) as f32 * 0.05 / 40.0 } else { temp };
    let cold = adjusted < 0.15;
    if temp >= 1.0 {
        let lava = random.next_float() > 0.5;
        if !precipitation {
            return if lava { Crater::Lava } else { Crater::Normal };
        }
        if !cold {
            let obsidian = random.next_float() > 0.75;
            let alternative = if obsidian { Crater::Obsidian } else { Crater::Lava };
            return if lava { alternative } else { Crater::Normal };
        }
    }
    if temp < 1.0 && f64::from(temp) >= 0.2 {
        let water = random.next_float() > 0.25;
        let lava = random.next_float() > 0.8;
        if !precipitation {
            return if lava { Crater::Lava } else { Crater::Normal };
        }
        if !cold {
            let obsidian = random.next_float() > 0.75;
            let alternative = if obsidian { Crater::Obsidian } else { Crater::Lava };
            let lake = if water { Crater::Water } else { Crater::Normal };
            return if lava { alternative } else { lake };
        }
        let snow = random.next_float() > 0.75;
        let water = if water { Crater::Water } else { Crater::Normal };
        return if snow { Crater::Snow } else { water };
    }
    if f64::from(temp) < 0.2 {
        let snow = random.next_float() > 0.25;
        let lava = random.next_float() > 0.95;
        let ice = random.next_float() > 0.25;
        if !precipitation {
            return if lava { Crater::Lava } else { Crater::Normal };
        }
        if !cold {
            let alternative = if ice { Crater::Ice } else { Crater::Water };
            let lake = if snow { alternative } else { Crater::Normal };
            return if lava { Crater::Lava } else { lake };
        }
        let snow = if snow { Crater::Snow } else { Crater::Normal };
        return if lava { Crater::Lava } else { snow };
    }
    Crater::Normal
}

/// One noted chunk as a line of the saved list.
fn line_of(chunk: [i32; 2], s: &Start) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {} {}",
        chunk[0], chunk[1], s.center[0], s.center[1], s.radius.to_bits(), s.y[0], s.y[1], u8::from(s.lake[0]), u8::from(s.lake[1]), s.random
    )
}

fn parse_line(l: &str) -> Option<([i32; 2], Start)> {
    let v: Vec<&str> = l.split_whitespace().collect();
    if v.len() != 10 {
        return None;
    }
    let i = |n: usize| v[n].parse::<i32>().ok();
    Some((
        [i(0)?, i(1)?],
        Start {
            center: [i(2)?, i(3)?],
            radius: f32::from_bits(v[4].parse::<u32>().ok()?),
            y: [i(5)?, i(6)?],
            lake: [v[7] == "1", v[8] == "1"],
            random: v[9].parse::<u64>().ok()?,
        },
    ))
}

/// polish: the meteorites known within `radius` blocks of `at` (x, z), nearest first: centre, radius and centre y
/// (`/ae2 testmeteorites`): those started or loaded this session, and the older path's still waiting (its land
/// reading's y).
pub(crate) fn known_near(at: [i32; 2], radius: i32) -> Vec<([i32; 2], f32, i32)> {
    let mut out: Vec<([i32; 2], f32, i32)> = Vec::new();
    let near = |c: [i32; 2]| f64::from(c[0] - at[0]).hypot(f64::from(c[1] - at[1])) <= f64::from(radius);
    for (c, (r, y)) in KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        if near(*c) {
            out.push((*c, *r, *y));
        }
    }
    pending(|p| {
        for (_, s) in &p.chunks {
            if near(s.center) && !out.iter().any(|(c, ..)| *c == s.center) {
                out.push((s.center, s.radius, s.y[0]));
            }
        }
    });
    out.sort_by_key(|(c, ..)| i64::from(c[0] - at[0]).pow(2) + i64::from(c[1] - at[1]).pow(2));
    out
}

/// The noted chunks are kept with the world (`data/ae2_meteor_pending.txt`), so a stop before they're placed
/// finishes on the next load: read once a world, written when the list changed.
fn persist(host: &dyn ServerHost) {
    let Some(dir) = host.world_dir() else {
        debug("meteor: no world folder");
        return;
    };
    let file = dir.join("data").join("ae2_meteor_pending.txt");
    pending(|p| {
        if p.loaded.as_ref() != Some(&dir) {
            p.loaded = Some(dir.clone());
            p.settings.clear();
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let mut saved: Vec<([i32; 2], Start)> = text.lines().filter_map(parse_line).collect();
            if !saved.is_empty() {
                debug(&format!("meteor: {} noted chunks read from the save", saved.len()));
            }
            saved.retain(|(c, s)| !p.chunks.iter().any(|(c2, s2)| c2 == c && s2.center == s.center));
            p.chunks.extend(saved);
            p.written = text;
        }
        // The list's text is made again only when its length changed, and each 100 calls for a change that kept it
        // (it was made and compared every tick).
        static LAST: std::sync::Mutex<(usize, u32)> = std::sync::Mutex::new((usize::MAX, 0));
        {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            last.1 += 1;
            if last.0 == p.chunks.len() && last.1 < 100 {
                return;
            }
            *last = (p.chunks.len(), 0);
        }
        let text: String = p.chunks.iter().map(|(c, s)| line_of(*c, s) + "\n").collect();
        if text != p.written {
            let _ = std::fs::create_dir_all(dir.join("data"));
            if std::fs::write(&file, &text).is_ok() {
                p.written = text;
            }
        }
    });
}

/// The overworld's tick: the biome table built again when stale; then up to two of the older path's noted chunks get
/// their part of their meteorite (a chunk not loaded again, or whose meteor's centre column isn't loaded yet, waits).
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    scan_tick(host, level); // fixA
    if host.dimension() != "minecraft:overworld" {
        return;
    }
    if FACTS_STALE.load(Ordering::Relaxed) || facts().is_none() {
        build_facts(&*host, "minecraft:overworld");
    }
    persist(&*host);
    let work: Vec<([i32; 2], Start)> = pending(|p| std::mem::take(&mut p.chunks));
    if work.is_empty() {
        return;
    }
    let mut done = 0;
    let mut wait = Vec::new();
    for (chunk, start) in work {
        if done >= CHUNKS_PER_TICK || level.block_state(&*host, [chunk[0] * 16, 0, chunk[1] * 16]).is_none() {
            wait.push((chunk, start));
            continue;
        }
        let known = pending(|p| p.settings.get(&start.center).cloned());
        let Some(m) = known.or_else(|| settings(&*host, level, &start)) else {
            wait.push((chunk, start));
            continue;
        };
        pending(|p| {
            if p.settings.len() > 4096 {
                p.settings.clear();
            }
            p.settings.insert(start.center, m.clone());
        });
        if chunk == [m.pos[0] >> 4, m.pos[2] >> 4] {
            debug(&format!("meteor: start at {:?}, radius {:.2}, crater {:?}, fallout {:?}, pure {}, lake {}", m.pos, m.radius, m.crater, m.fallout, m.pure, m.lake));
        }
        place_by_server(host, level, chunk, &m);
        done += 1;
    }
    pending(|p| {
        wait.extend(std::mem::take(&mut p.chunks));
        p.chunks = wait;
    });
    persist(&*host);
}

// ---- MeteoritePlacer

/// The blocks the placer writes.
struct States {
    air: BlockState,
    water: BlockState,
    stone: BlockState,
    cobblestone: BlockState,
    dirt: BlockState,
    gravel: BlockState,
    grass_block: BlockState,
    glass: BlockState,
    snow: BlockState,
    ice: BlockState,
    sky_stone: BlockState,
    mysterious_cube: BlockState,
    filler: BlockState,
    copied: BlockState,
    quartz: [BlockState; 5],
    buds: [BlockState; 3],
}
impl States {
    /// From a lookup of a block's default state and of a bud facing up; None without air.
    fn new(m: &Settings, get: &dyn Fn(&str) -> Option<BlockState>, up: &dyn Fn(&str) -> Option<BlockState>) -> Option<Self> {
        let air = get("minecraft:air")?;
        let get = |id: &str| get(id).unwrap_or(air);
        Some(States {
            air,
            water: get("minecraft:water"),
            stone: get("minecraft:stone"),
            cobblestone: get("minecraft:cobblestone"),
            dirt: get("minecraft:dirt"),
            gravel: get("minecraft:gravel"),
            grass_block: get("minecraft:grass_block"),
            glass: get("minecraft:glass"),
            snow: get("minecraft:snow"),
            ice: get("minecraft:ice"),
            sky_stone: get("ae2:sky_stone_block"),
            mysterious_cube: get("ae2:mysterious_cube"),
            filler: get(m.crater.filler()),
            copied: get(m.copied),
            quartz: ["ae2:quartz_block", "ae2:damaged_budding_quartz", "ae2:chipped_budding_quartz", "ae2:flawed_budding_quartz", "ae2:flawless_budding_quartz"].map(get),
            buds: ["ae2:small_quartz_bud", "ae2:medium_quartz_bud", "ae2:large_quartz_bud"].map(|id| up(id).unwrap_or_else(|| get(id))),
        })
    }
}

/// What the placer reads, writes and draws from: the generating chunk (`WorldGenLevel` and postProcess's random), or,
/// on the older path, the server's level and a random of the placer's own.
trait Access {
    fn read(&mut self, p: [i32; 3]) -> Option<BlockState>;
    fn write(&mut self, p: [i32; 3], state: BlockState);
    fn block_name(&mut self, state: BlockState) -> String;
    fn int(&mut self, bound: i32) -> i32;
    fn float(&mut self) -> f32;
    fn double(&mut self) -> f64;
}

/// The piece's context.
struct InGeneration<'a>(&'a mut dyn PieceContext);
impl Access for InGeneration<'_> {
    fn read(&mut self, p: [i32; 3]) -> Option<BlockState> {
        self.0.block(p)
    }
    /// MeteoriteBlockPutter / MeteoritePlacer's `level.setBlock` on the WorldGenLevel: a raw write, clipped to the
    /// chunk, with no fluid tick (the crater's water and lava stay still) and no shape mark (sunrise#6037).
    fn write(&mut self, p: [i32; 3], state: BlockState) {
        self.0.set_block_raw(p, state);
    }
    fn block_name(&mut self, state: BlockState) -> String {
        self.0.metadata().name(state.block()).unwrap_or_default().to_owned()
    }
    fn int(&mut self, bound: i32) -> i32 {
        self.0.random().next_int_bound(bound)
    }
    fn float(&mut self) -> f32 {
        self.0.random().next_float()
    }
    fn double(&mut self) -> f64 {
        self.0.random().next_double()
    }
}

/// The older path: the server's level.
struct ByServer<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    random: Random,
}
impl Access for ByServer<'_> {
    fn read(&mut self, p: [i32; 3]) -> Option<BlockState> {
        self.level.block_state(&*self.host, p)
    }
    /// `WorldGenRegion.setBlock`: no neighbour updates.
    fn write(&mut self, p: [i32; 3], state: BlockState) {
        let _ = self.level.set_block(self.host, p, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
    }
    fn block_name(&mut self, state: BlockState) -> String {
        state.block().id(&*self.host).unwrap_or_default().to_owned()
    }
    fn int(&mut self, bound: i32) -> i32 {
        self.random.next_int(bound)
    }
    fn float(&mut self) -> f32 {
        self.random.next_float()
    }
    fn double(&mut self) -> f64 {
        self.random.next_double()
    }
}

/// MeteoriteStructurePiece.postProcess: MeteoritePlacer.place over the chunk's writable box, with postProcess's random.
fn place_in_generation(context: &mut dyn PieceContext, m: &Settings) {
    let Some(keys) = KEYS.get() else { return };
    let ctx: &dyn PieceContext = context;
    let get = |id: &str| keys.get(id).map(|k| ctx.state(*k));
    let up = |id: &str| keys.get(id).map(|k| ctx.state_with(*k, &[("facing", "up")]));
    let Some(blocks) = States::new(m, &get, &up) else { return };
    let b = context.chunk_box();
    let bounds = [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]];
    let c = context.chunk();
    if [c.x, c.z] == [m.pos[0] >> 4, m.pos[2] >> 4] {
        debug(&format!("meteor: start at {:?}, radius {:.2}, crater {:?}, fallout {:?}, pure {}, lake {}", m.pos, m.radius, m.crater, m.fallout, m.pure, m.lake));
    }
    Placer::new(&mut InGeneration(context), blocks, m, bounds).place();
}

/// The older path's MeteoritePlacer for one chunk.
fn place_by_server(host: &mut dyn ServerHost, level: LevelRef, chunk: [i32; 2], m: &Settings) {
    let h: &dyn Host = &*host;
    let get = |id: &str| h.block_state_id(id);
    let up = |id: &str| h.block_state_id(&format!("{id}[facing=up]"));
    let Some(blocks) = States::new(m, &get, &up) else { return };
    // The chunk's own random, from the meteor and the chunk (deterministic for the seed, as the start is).
    let random = Random::new((i64::from(m.pos[0]) << 32 ^ i64::from(m.pos[2])) ^ (i64::from(chunk[0]) * 341_873_128_712 + i64::from(chunk[1]) * 132_897_987_541));
    let bounds = [chunk[0] * 16, -64, chunk[1] * 16, chunk[0] * 16 + 15, 319, chunk[1] * 16 + 15];
    Placer::new(&mut ByServer { host, level, random }, blocks, m, bounds).place();
}

/// Blocks `canBeReplaced` answers true for (the `replaceable` tag's blocks and fluids).
fn replaceable_name(name: &str) -> bool {
    matches!(
        name,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:lava"
            | "minecraft:short_grass" | "minecraft:grass" | "minecraft:tall_grass" | "minecraft:fern"
            | "minecraft:large_fern" | "minecraft:dead_bush" | "minecraft:snow" | "minecraft:vine"
            | "minecraft:glow_lichen" | "minecraft:seagrass" | "minecraft:tall_seagrass" | "minecraft:fire"
            | "minecraft:soul_fire" | "minecraft:structure_void" | "minecraft:light" | "minecraft:crimson_roots"
            | "minecraft:warped_roots" | "minecraft:nether_sprouts" | "minecraft:hanging_roots" | "minecraft:bubble_column"
            | "minecraft:short_dry_grass" | "minecraft:tall_dry_grass" | "minecraft:bush" | "minecraft:leaf_litter"
            | "minecraft:resin_clump" | "minecraft:sculk_vein"
    )
}

struct Placer<'c> {
    w: &'c mut dyn Access,
    blocks: States,
    m: &'c Settings,
    bounds: [i32; 6],
    size: f64,
    squared: f64,
    crater: f64,
    names: HashMap<BlockState, String>,
}
impl<'c> Placer<'c> {
    fn new(w: &'c mut dyn Access, blocks: States, m: &'c Settings, bounds: [i32; 6]) -> Self {
        let size = f64::from(m.radius);
        let real_crater = size * 2.0 + 5.0;
        Placer { w, blocks, m, bounds, size, squared: size * size, crater: real_crater * real_crater, names: HashMap::new() }
    }
    fn state(&mut self, p: [i32; 3]) -> Option<BlockState> {
        if p[1] < self.bounds[1] || p[1] > self.bounds[4] {
            return None;
        }
        self.w.read(p)
    }
    fn name(&mut self, state: Option<BlockState>) -> String {
        let Some(s) = state else { return "minecraft:void_air".to_owned() };
        if let Some(n) = self.names.get(&s) {
            return n.clone();
        }
        let n = self.w.block_name(s);
        self.names.insert(s, n.clone());
        n
    }
    fn is_air(&mut self, state: Option<BlockState>) -> bool {
        self.name(state).ends_with(":air")
    }
    fn replaceable(&mut self, state: Option<BlockState>) -> bool {
        replaceable_name(&self.name(state))
    }
    /// BlockState.isSolid() (legacy solidity): blocks that aren't air, fluids or replaceable plants.
    fn solid(&mut self, state: Option<BlockState>) -> bool {
        state.is_some() && !self.replaceable(state)
    }
    fn set(&mut self, p: [i32; 3], state: BlockState) {
        if p[1] < self.bounds[1] || p[1] > self.bounds[4] {
            return;
        }
        self.w.write(p, state);
    }
    /// MeteoriteBlockPutter.put: never over bedrock, nor the same state.
    fn put(&mut self, p: [i32; 3], state: BlockState) {
        let original = self.state(p);
        if original.is_none() || original == Some(state) || self.name(original) == "minecraft:bedrock" {
            return;
        }
        self.set(p, state);
    }
    fn clamp_x(&self, x: i32) -> i32 {
        x.clamp(self.bounds[0], self.bounds[3])
    }
    fn clamp_z(&self, z: i32) -> i32 {
        z.clamp(self.bounds[2], self.bounds[5])
    }
    /// Fallout.adjustCrater: 2 for FalloutSand and FalloutSnow.
    fn adjust_crater(&self) -> f64 {
        if matches!(self.m.fallout, Fallout::Sand | Fallout::IceSnow) { 2.0 } else { 0.0 }
    }

    fn place(&mut self) {
        let crater = self.m.crater != Crater::None;
        if crater {
            self.place_crater();
        }
        self.place_meteorite();
        if crater {
            self.decay();
        }
        if self.m.lake {
            self.place_crater_lake();
        }
    }

    fn place_crater(&mut self) {
        let [x, y, z] = self.m.pos;
        let filler = self.blocks.filler;
        let adjust = self.adjust_crater();
        for j in y - 5..=255 {
            for i in self.bounds[0]..=self.bounds[3] {
                for k in self.bounds[2]..=self.bounds[5] {
                    let (dx, dz) = (f64::from(i - x), f64::from(k - z));
                    let h = f64::from(y) - self.size + 1.0 + adjust;
                    if f64::from(j) > h + (dx * dx + dz * dz) * 0.02 {
                        let current = self.state([i, j, k]);
                        if self.m.crater != Crater::Normal && j < y && self.solid(current) {
                            self.put([i, j, k], filler);
                        } else {
                            self.put([i, j, k], self.blocks.air);
                        }
                    }
                }
            }
        }
    }

    fn place_meteorite(&mut self) {
        self.place_sky_stone();
        let [x, _, z] = self.m.pos;
        let b = self.bounds;
        if crate::config::config().spawn_presses_in_meteorites && x >= b[0] && x <= b[3] && z >= b[2] && z <= b[5] {
            let cube = self.blocks.mysterious_cube;
            self.put(self.m.pos, cube);
            // [tools] The meteorite compass looks for it.
            crate::handtools::block_changed("minecraft:overworld", self.m.pos, "", "ae2:mysterious_cube");
        }
    }

    fn place_sky_stone(&mut self) {
        let [x, y, z] = self.m.pos;
        let flawless_only = crate::config::config().spawn_flawless_only;
        let (x0, x1, z0, z1) = (self.clamp_x(x - 8), self.clamp_x(x + 8), self.clamp_z(z - 8), self.clamp_z(z + 8));
        for i in x0..=x1 {
            for j in y - 8..y + 8 {
                for k in z0..=z1 {
                    let (dx, dy, dz) = (i - x, j - y, k - z);
                    if f64::from(dx * dx) * 0.7 + f64::from(dy * dy) * (if j > y { 1.4 } else { 0.8 }) + f64::from(dz * dz) * 0.7 < self.squared {
                        if dx.abs() <= 1 && dy.abs() <= 1 && dz.abs() <= 1 {
                            if dy == -1 {
                                let index = if flawless_only { 4 } else { self.w.int(5) as usize };
                                let q = self.blocks.quartz[index];
                                self.put([i, j, k], q);
                                if index != 0 && (dx != 0 || dz != 0) && self.w.float() <= 0.7 {
                                    let bud = self.blocks.buds[self.w.int(3) as usize];
                                    self.put([i, j + 1, k], bud);
                                }
                            }
                        } else {
                            let sky = self.blocks.sky_stone;
                            self.put([i, j, k], sky);
                        }
                    }
                }
            }
        }
    }

    fn decay(&mut self) {
        let [x, y, z] = self.m.pos;
        let mut fallen = 0.0f64;
        let (x0, x1, z0, z1) = (self.clamp_x(x - 30), self.clamp_x(x + 30), self.clamp_z(z - 30), self.clamp_z(z + 30));
        let filler = self.m.crater.filler();
        for i in x0..=x1 {
            for k in z0..=z1 {
                for j in y - 9..y + 30 {
                    let state = self.state([i, j, k]);
                    if self.m.pure && self.name(state) == filler {
                        continue;
                    }
                    if self.replaceable(state) {
                        let up = self.state([i, j + 1, k]);
                        if !self.is_air(up) {
                            if let Some(up) = up {
                                self.set([i, j, k], up);
                            }
                        } else if fallen < 100.0 * self.crater {
                            let (dx, dy, dz) = (f64::from(i - x), f64::from(j - y), f64::from(k - z));
                            let distance = dx * dx + dy * dy + dz * dz;
                            let below = self.state([i, j - 1, k]);
                            if !self.replaceable(below) {
                                let extra = self.w.double() * 0.6;
                                let height = self.crater * (extra + 0.2) - (distance - self.crater * 1.7).abs();
                                if !self.is_air(below) && height > 0.0 && self.w.double() > 0.6 {
                                    fallen += 1.0;
                                    self.random_fall([i, j, k]);
                                }
                            }
                        }
                    } else {
                        let up = self.state([i, j + 1, k]);
                        if self.is_air(up) && self.w.double() > 0.4 {
                            let (dx, dy, dz) = (f64::from(i - x), f64::from(j - y), f64::from(k - z));
                            let distance = dx * dx + dy * dy + dz * dz;
                            if (dx.abs() > 1.0 || dy.abs() > 1.0 || dz.abs() > 1.0) && distance < self.crater * 1.6 {
                                self.random_inset([i, j, k]);
                            }
                        }
                    }
                }
            }
        }
    }

    fn place_crater_lake(&mut self) {
        let [x, y, z] = self.m.pos;
        let adjust = self.adjust_crater();
        for j in y - 5..=SEA_LEVEL - 1 {
            for i in self.bounds[0]..=self.bounds[3] {
                for k in self.bounds[2]..=self.bounds[5] {
                    let (dx, dz) = (f64::from(i - x), f64::from(k - z));
                    let h = f64::from(y) - self.size + 1.0 + adjust;
                    if f64::from(j) > h + (dx * dx + dz * dz) * 0.02 {
                        let current = self.state([i, j, k]);
                        if self.name(current) == "minecraft:air" {
                            let water = self.blocks.water;
                            self.put([i, j, k], water);
                        }
                    }
                }
            }
        }
    }

    /// Fallout.getRandomFall (FalloutCopy's for SAND, TERRACOTTA and ICE_SNOW).
    fn random_fall(&mut self, p: [i32; 3]) {
        let a = self.w.float();
        let b = &self.blocks;
        let state = if self.m.fallout == Fallout::Default {
            Some(if a > 0.9 {
                b.stone
            } else if a > 0.8 {
                b.cobblestone
            } else if a > 0.7 {
                b.dirt
            } else {
                b.gravel
            })
        } else if a > 0.9 {
            Some(b.copied)
        } else {
            self.other(a)
        };
        if let Some(s) = state {
            self.put(p, s);
        }
    }

    /// Fallout.getRandomInset (FalloutCopy's for SAND, TERRACOTTA and ICE_SNOW).
    fn random_inset(&mut self, p: [i32; 3]) {
        let a = self.w.float();
        let b = &self.blocks;
        let state = if self.m.fallout == Fallout::Default {
            Some(if a > 0.9 {
                b.cobblestone
            } else if a > 0.8 {
                b.stone
            } else if a > 0.7 {
                b.grass_block
            } else if a > 0.6 {
                b.sky_stone
            } else if a > 0.5 {
                b.gravel
            } else {
                b.air
            })
        } else if a > 0.9 {
            Some(b.copied)
        } else if a > 0.8 {
            Some(b.air)
        } else {
            self.other(a - 0.1)
        };
        if let Some(s) = state {
            self.put(p, s);
        }
    }

    /// getOther: nothing for FalloutCopy, glass for FalloutSand, snow or ice for FalloutSnow.
    fn other(&self, a: f32) -> Option<BlockState> {
        match self.m.fallout {
            Fallout::Sand if a > 0.66 => Some(self.blocks.glass),
            Fallout::IceSnow if a > 0.7 => Some(self.blocks.snow),
            Fallout::IceSnow if a > 0.5 => Some(self.blocks.ice),
            _ => None,
        }
    }
}

// ---- fixA: meteorites placed before the compass kept its list (CompassService.updateArea on chunk load)

/// The `ae2:meteorite` structure set's placement (`random_spread`, linear).
const SPACING: i32 = 32;
const SEPARATION: i32 = 8;
const SALT: i64 = 124_895_654;
/// Columns checked a level tick (each is one column of block reads).
const SCANS_PER_TICK: usize = 4;

/// The centre (x, z) of a meteorite started in `chunk`, and the random as the rest of generatePieces finds it (the
/// worker and the compass's scan share these draws).
fn centre_of(seed: i64, chunk: [i32; 2]) -> (Random, [i32; 2]) {
    let mut random = Random::large_feature(seed, chunk[0], chunk[1]);
    let x = chunk[0] * 16 + random.next_int(16);
    let z = chunk[1] * 16 + random.next_int(16);
    (random, [x, z])
}

/// RandomSpreadStructurePlacement.getPotentialStructureChunk: the one chunk of `chunk`'s 32x32 region where the set
/// may start (WorldgenRandom.setLargeFeatureWithSalt, then two nextInt(spacing - separation)).
pub(crate) fn spread_chunk(seed: i64, chunk: [i32; 2]) -> [i32; 2] {
    let (rx, rz) = (chunk[0].div_euclid(SPACING), chunk[1].div_euclid(SPACING));
    let mut r = Random::new(
        i64::from(rx)
            .wrapping_mul(341_873_128_712)
            .wrapping_add(i64::from(rz).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(SALT),
    );
    let x = rx * SPACING + r.next_int(SPACING - SEPARATION);
    let z = rz * SPACING + r.next_int(SPACING - SEPARATION);
    [x, z]
}

/// Where a meteorite's mysterious cube would be (x, z) if `chunk` holds one: the region's start chunk whose
/// MeteoriteStructure.findGenerationPoint coin came up (the biome check is left to the block itself).
pub(crate) fn candidate(seed: i64, chunk: [i32; 2]) -> Option<[i32; 2]> {
    if spread_chunk(seed, chunk) != chunk {
        return None;
    }
    if Random::large_feature(seed, chunk[0], chunk[1]).next(1) == 0 {
        return None;
    }
    Some(centre_of(seed, chunk).1)
}

#[derive(Default)]
struct Scan {
    world: Option<std::path::PathBuf>,
    /// Columns to look down: level and centre.
    queue: Vec<(String, [i32; 2])>,
    /// Start chunks already looked at this session.
    checked: std::collections::HashSet<(String, [i32; 2])>,
}
static SCAN: LazyLock<Mutex<Scan>> = LazyLock::new(Default::default);

/// `chunk_load`: a meteorite's start chunk queues its centre column for the cube (cheap: one chunk in 1024 at most).
pub(crate) fn chunk_loaded(host: &dyn ServerHost, dim: &str, chunk: [i32; 2]) {
    let Some(seed) = host.level(dim).and_then(|l| l.seed(host)) else { return };
    let Some(centre) = candidate(seed, chunk) else { return };
    let world = host.world_dir();
    let mut s = SCAN.lock().unwrap_or_else(|e| e.into_inner());
    if s.world != world {
        *s = Scan { world, ..Scan::default() };
    }
    let key = (dim.to_owned(), chunk);
    if s.queue.len() < 4096 && !s.checked.contains(&key) {
        s.queue.push((dim.to_owned(), centre));
    }
}

/// The level's tick: up to four queued columns looked down for an `ae2:mysterious_cube`; one found goes on the
/// compass's list (`handtools::note_cube`).
pub(crate) fn scan_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    let work: Vec<[i32; 2]> = {
        let mut s = SCAN.lock().unwrap_or_else(|e| e.into_inner());
        if s.queue.is_empty() {
            return;
        }
        let mut mine = Vec::new();
        s.queue.retain(|(d, c)| {
            if d == dim && mine.len() < SCANS_PER_TICK {
                mine.push(*c);
                false
            } else {
                true
            }
        });
        mine
    };
    let h: &dyn Host = &*host;
    let Some(cube) = h.block_state_id("ae2:mysterious_cube") else { return };
    let Some((min_y, height)) = level.height(h) else { return };
    for [x, z] in work {
        if !level.is_loaded(h, [x, min_y, z]) {
            continue; // Gone again: looked at on its next load.
        }
        SCAN.lock().unwrap_or_else(|e| e.into_inner()).checked.insert((dim.to_owned(), [x >> 4, z >> 4]));
        if let Some(y) = (min_y..min_y + height).rev().find(|y| level.block_state(h, [x, *y, z]) == Some(cube)) {
            debug(&format!("compass: an older meteorite's cube at {x} {y} {z} in {dim}"));
            crate::handtools::note_cube(&*host, dim, [x, y, z], true);
        }
    }
}

#[cfg(test)]
mod fixa_tests {
    use super::*;

    /// Java's own numbers (java.util.Random through setLargeFeatureWithSalt, nextInt(24) twice; then
    /// setLargeFeatureSeed's nextBoolean and the centre's two nextInt(16)): seed, region, start chunk, coin, centre.
    const JAVA: [(i64, [i32; 2], [i32; 2], bool, [i32; 2]); 12] = [
        (12345, [0, 0], [18, 12], false, [295, 192]),
        (12345, [-1, 2], [-27, 74], true, [-424, 1189]),
        (12345, [7, -3], [230, -85], true, [3690, -1349]),
        (12345, [-20, -20], [-631, -617], true, [-10081, -9869]),
        (-4172144997902289642, [0, 0], [13, 6], false, [213, 96]),
        (-4172144997902289642, [-1, 2], [-30, 79], false, [-480, 1264]),
        (-4172144997902289642, [7, -3], [243, -73], true, [3903, -1153]),
        (-4172144997902289642, [-20, -20], [-624, -640], true, [-9971, -10233]),
        (0, [0, 0], [23, 0], true, [378, 3]),
        (0, [-1, 2], [-19, 73], false, [-301, 1168]),
        (0, [7, -3], [224, -94], false, [3591, -1497]),
        (0, [-20, -20], [-632, -637], true, [-10098, -10188]),
    ];

    #[test]
    fn candidate_chunks_match_java_and_the_worker() {
        for (seed, region, start, coin, centre) in JAVA {
            // Every chunk of the region names the same start chunk.
            for (dx, dz) in [(0, 0), (31, 0), (0, 31), (17, 9)] {
                assert_eq!(spread_chunk(seed, [region[0] * 32 + dx, region[1] * 32 + dz]), start, "{seed} {region:?}");
            }
            // The worker's centre (find_generation_point's draws) is the scan's.
            assert_eq!(centre_of(seed, start).1, centre);
            assert_eq!(candidate(seed, start), coin.then_some(centre), "{seed} {region:?}");
            // Its neighbours are no candidates; the centre lies in the start chunk.
            assert_eq!(candidate(seed, [start[0] + 1, start[1]]), None);
            assert_eq!([centre[0] >> 4, centre[1] >> 4], start);
        }
    }

    #[test]
    fn about_half_the_regions_have_a_start() {
        let mut n = 0;
        for rx in -16..16 {
            for rz in -16..16 {
                let s = spread_chunk(99, [rx * 32, rz * 32]);
                assert!((0..24).contains(&(s[0] - rx * 32)) && (0..24).contains(&(s[1] - rz * 32)));
                n += usize::from(candidate(99, s).is_some());
            }
        }
        assert!((400..624).contains(&n), "{n}");
    }
}

#[cfg(test)]
mod generation_tests {
    use super::*;

    #[test]
    fn sha256_and_the_zoom_seed() {
        let abc = sha256(b"abc");
        let hex: String = abc.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let empty: String = sha256(b"").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(empty, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        // hashLong feeds the little-endian bytes; asLong reads the digest's first 8 bytes little-endian.
        let d = sha256(&7i64.to_le_bytes());
        assert_eq!(obfuscate_seed(7), i64::from_le_bytes(d[..8].try_into().unwrap()));
    }

    #[test]
    fn the_zoom_picks_a_neighbouring_quart() {
        let seed = obfuscate_seed(12345);
        for p in [[0, 64, 0], [-1, -30, -1], [17, 70, -33], [1000, 5, -1000]] {
            let q = zoom_quart(seed, p);
            for a in 0..3 {
                let base = (p[a] - 2) >> 2;
                assert!(q[a] == base || q[a] == base + 1, "{p:?} -> {q:?}");
            }
        }
    }

    #[test]
    fn block_pos_packs_as_java() {
        // BlockPos(1, 2, 3).asLong() and BlockPos(-1, -64, -1).asLong().
        assert_eq!(pack_pos([1, 2, 3]), 274_877_919_234);
        assert_eq!(pack_pos([-1, -64, -1]), -64);
        for p in [[1, 2, 3], [-1, -64, -1], [29_999_999, 319, -29_999_999], [-300, 40, 12_000]] {
            assert_eq!(unpack_pos(pack_pos(p)), p);
        }
    }

    #[test]
    fn a_placed_piece_saves_and_loads() {
        let m = Settings { pos: [-300, 41, 1200], radius: 5.25, crater: Crater::Obsidian, fallout: Fallout::Terracotta, pure: true, lake: false, copied: "minecraft:terracotta" };
        let mut tag = Compound::new();
        Piece::Placed(m.clone()).add_additional_save_data(&mut tag);
        assert_eq!(tag.get(&"t".into()), Some(&Tag::Byte(3)));
        assert_eq!(tag.get(&"f".into()), Some(&Tag::Byte(3)));
        let Ok(Piece::Placed(back)) = piece_from_tag(&tag) else { panic!("not a placed piece") };
        assert_eq!((back.pos, back.radius, back.crater, back.fallout, back.pure, back.lake, back.copied), (m.pos, m.radius, m.crater, m.fallout, m.pure, m.lake, m.copied));
        // Java's box: the chunk +-64, one block high at the centre's y.
        let b = Piece::Placed(m).bounding_box();
        assert_eq!((b.min, b.max), ([-304 - 64, 41, 1200 - 64], [-304 + 15 + 64, 41, 1200 + 15 + 64]));
    }

    #[test]
    fn an_older_piece_still_loads() {
        let mut tag = Compound::new();
        Piece::Legacy(Start { center: [5, 6], radius: 3.5, y: [60, 40], lake: [false, true], random: 0xABCD_1234_5678 }).add_additional_save_data(&mut tag);
        let Ok(Piece::Legacy(s)) = piece_from_tag(&tag) else { panic!("not an older piece") };
        assert_eq!((s.center, s.y, s.lake, s.random), ([5, 6], [60, 40], [false, true], 0xABCD_1234_5678));
    }

    /// The table answers as the server did: the spawn biome's tags pick the fallout, the biome at the meteor the copy.
    #[test]
    fn the_table_chooses_as_the_server() {
        let mut facts = Facts::default();
        facts.members[1].insert("minecraft:desert".into()); // c:desert
        facts.members[3].insert("minecraft:badlands".into()); // c:mesa
        facts.members[0].insert("minecraft:ocean".into()); // c:ocean
        facts.climate.insert("minecraft:desert".into(), BiomeProperties { temperature: 2.0, downfall: 0.0, has_precipitation: false, frozen: false });
        let mut here = |_: [i32; 3]| Some("minecraft:badlands".to_owned());
        let m = choose(&facts, "minecraft:desert", &mut here, [0, 60, 0], 4.0, false, &mut Random::new(1));
        assert_eq!((m.fallout, m.copied), (Fallout::Sand, "minecraft:terracotta"));
        assert!(matches!(m.crater, Crater::Normal | Crater::Lava));
        let m = choose(&facts, "minecraft:ocean", &mut here, [0, 30, 0], 4.0, true, &mut Random::new(1));
        assert_eq!(m.crater, Crater::None);
        assert!(!facts.in_tag("minecraft:plains", "c:desert"));
    }
}
