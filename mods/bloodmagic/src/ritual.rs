//! Rituals (milestone 3): the ritual stones (BlockRitualStone, IRitualStone), the inscription tools that give a blank
//! stone its element (ItemInscriptionTool), the activation crystals (ItemActivationCrystal), the Master Ritual Stone
//! (BlockMasterRitualStone, TileMasterRitualStone), the ritual framework (Ritual, RitualComponent, RitualHelper,
//! RitualManager, AreaDescriptor.Rectangle) and the first rituals: the Ritual of the Full Spring (`water`), the
//! Well of Suffering, the Ritual of the Feathered Knife and the Ritual of the High Jump (`jumping`).
//!
//! A right click on the master stone with a bound crystal finds the first ported ritual (by id, as RitualManager's
//! sorted map) whose stones stand around it, in any of the four turns, and starts it if the crystal is strong
//! enough and the owner's network can pay the activation cost (not from a creative player). It then runs every
//! `refresh_time` ticks while its stones stay in place, paying its LP; redstone pauses it and its absence resumes it.
//!
//! The master stone keeps the will types its ritual may draw from the chunk (`EnumWill<TYPE>` flags), set with the
//! Ritual Tinkerer (ItemRitualReader), whose three modes tell what the ritual does, change its ranges (two corners
//! clicked, within the ritual's limits, which destructive will widens for the Green Grove and the Lava ritual) and
//! take the will types from the demon crystals on the hotbar. The ranges are saved under Java's keys.
//!
//! Also ported: the Ritual of the Condor, of Grounding, of the Crystal Harvest, of the Forsaken Soul, of the
//! Crystal Split, of the Yawning Void, of Crushing and of the Geode; and the Living Armour's three: the Ritual of
//! Living Evolution (`armour_evolve`), the Sound of the Cleansing Soul (`upgrade_remove`) and the Penance of the
//! Leadened Soul (`downgrade`).
//!
//! Differences: the Condor and Grounding give Blood Magic's Flight, Suspended, Grounded, Gravity and Heavy Heart by
//! id, so each does nothing until its effect is registered (Levitation always works). Blocks the Yawning Void moves
//! change places by state alone (no block entities, telepose blacklist or sound, as the Magnetism ritual); its
//! filter test matches the ghost items' items (the tag filter too) or namespace (the mod filter). Crushing's and
//! the Geode's loot has no block entity or ritual-owner fake player. The Geode stores or drops each block's own
//! drops once (Java keeps one list across the run, so earlier blocks' drops go out again with each later block).
//! New Crystal Split clusters take the cluster block's default state. The Living Armour rituals find a full set as
//! `living.rs` does (the chestplate's last durability point isn't checked), and no trainer blocks the downgrade
//! ritual's training (the trainer isn't ported). That ritual reads the chest through its bottom only, takes it that a
//! slot will take a scrap back (Java's isItemValid), and leaves a slot whose items can't be taken out unspent (Java
//! counts its points anyway); its downgrades are walked in the chest's order (Java's HashMap order decides which key
//! item the "not enough key items" line names).

use crate::altar_block;
use crate::network::{Ticket, with_networks};
use crate::orbs::{self, Binding};
use crate::util::*;
use crate::will::{self, WillType};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub const MASTER: &str = "bloodmagic:masterritualstone";

/// EnumRuneType, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rune {
    Blank,
    Water,
    Fire,
    Earth,
    Air,
    Dusk,
    Dawn,
}

/// The ritual stones by rune (BloodMagicBlocks: dawn's is `lightritualstone`).
pub const STONES: [(&str, Rune); 7] = [
    ("bloodmagic:ritualstone", Rune::Blank),
    ("bloodmagic:waterritualstone", Rune::Water),
    ("bloodmagic:fireritualstone", Rune::Fire),
    ("bloodmagic:earthritualstone", Rune::Earth),
    ("bloodmagic:airritualstone", Rune::Air),
    ("bloodmagic:duskritualstone", Rune::Dusk),
    ("bloodmagic:lightritualstone", Rune::Dawn),
];

/// The inscription tools by rune.
pub const TOOLS: [(&str, Rune); 5] = [
    ("bloodmagic:airscribetool", Rune::Air),
    ("bloodmagic:firescribetool", Rune::Fire),
    ("bloodmagic:waterscribetool", Rune::Water),
    ("bloodmagic:earthscribetool", Rune::Earth),
    ("bloodmagic:duskscribetool", Rune::Dusk),
];

/// The activation crystals and their levels (getCrystalLevel: creative is every level).
pub const CRYSTALS: [(&str, i32); 3] = [
    ("bloodmagic:activationcrystalweak", 1),
    ("bloodmagic:activationcrystalawakened", 2),
    ("bloodmagic:activationcrystalcreative", i32::MAX),
];

pub fn stone_rune(id: &str) -> Option<Rune> {
    STONES.iter().find(|(s, _)| *s == id).map(|(_, r)| *r)
}

fn stone_of(rune: Rune) -> &'static str {
    STONES.iter().find(|(_, r)| *r == rune).map_or(STONES[0].0, |(s, _)| s)
}

/// A rune at an offset from the master stone, for a ritual facing north (RitualComponent).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Component {
    pub offset: Pos,
    pub rune: Rune,
}

/// The four turns a ritual can face, as Direction.from2DDataValue(0..4): south, west, north, east.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    South,
    West,
    North,
    East,
}

pub const FACINGS: [Facing; 4] = [Facing::South, Facing::West, Facing::North, Facing::East];

impl Facing {
    /// Direction.get3DDataValue.
    pub fn data_3d(self) -> i32 {
        match self {
            Facing::North => 2,
            Facing::South => 3,
            Facing::West => 4,
            Facing::East => 5,
        }
    }

    pub fn from_3d(v: i32) -> Facing {
        match v {
            3 => Facing::South,
            4 => Facing::West,
            5 => Facing::East,
            _ => Facing::North,
        }
    }
}

impl Component {
    /// RitualComponent.getOffset(direction): north as given, the others turned.
    pub fn offset(&self, facing: Facing) -> Pos {
        let [x, y, z] = self.offset;
        match facing {
            Facing::East => [-z, y, x],
            Facing::South => [-x, y, -z],
            Facing::West => [z, y, -x],
            Facing::North => [x, y, z],
        }
    }
}

fn add_rune(out: &mut Vec<Component>, x: i32, y: i32, z: i32, rune: Rune) {
    out.push(Component { offset: [x, y, z], rune });
}

/// Ritual.addOffsetRunes.
fn add_offset_runes(out: &mut Vec<Component>, a: i32, b: i32, y: i32, rune: Rune) {
    for [x, z] in [[a, b], [b, a], [a, -b], [-b, a], [-a, b], [b, -a], [-a, -b], [-b, -a]] {
        add_rune(out, x, y, z, rune);
    }
}

/// Ritual.addCornerRunes.
fn add_corner_runes(out: &mut Vec<Component>, o: i32, y: i32, rune: Rune) {
    for [x, z] in [[o, o], [o, -o], [-o, -o], [-o, o]] {
        add_rune(out, x, y, z, rune);
    }
}

/// Ritual.addParallelRunes.
fn add_parallel_runes(out: &mut Vec<Component>, o: i32, y: i32, rune: Rune) {
    for [x, z] in [[o, 0], [-o, 0], [0, -o], [0, o]] {
        add_rune(out, x, y, z, rune);
    }
}

/// AreaDescriptor.Rectangle: offsets from the master stone, the maximum not included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub min: Pos,
    pub max: Pos,
}

impl Area {
    pub fn sized(min: Pos, x: i32, y: i32, z: i32) -> Self {
        Self { min, max: [min[0] + x, min[1] + y, min[2] + z] }
    }

    pub fn cube(min: Pos, size: i32) -> Self {
        Self::sized(min, size, size, size)
    }

    /// getContainedPositions: y, then x, then z.
    pub fn positions(&self, at: Pos) -> Vec<Pos> {
        let mut out = Vec::new();
        for j in self.min[1]..self.max[1] {
            for i in self.min[0]..self.max[0] {
                for k in self.min[2]..self.max[2] {
                    out.push(offset(at, [i, j, k]));
                }
            }
        }
        out
    }

    /// getAABB.
    pub fn aabb(&self, at: Pos) -> ([f64; 3], [f64; 3]) {
        (offset(at, self.min).map(f64::from), offset(at, self.max).map(f64::from))
    }

    pub fn within(&self, p: Pos) -> bool {
        (0..3).all(|k| p[k] >= self.min[k] && p[k] < self.max[k])
    }

    pub fn height(&self) -> i32 {
        self.max[1] - self.min[1]
    }

    /// getVolume.
    pub fn volume(&self) -> i32 {
        (0..3).map(|k| self.max[k] - self.min[k]).product()
    }

    /// The Rectangle's iterator (resetIterator, hasNext, next): x, then z, then y.
    pub fn walk(&self, at: Pos) -> Vec<Pos> {
        let mut out = Vec::new();
        for j in self.min[1]..self.max[1] {
            for k in self.min[2]..self.max[2] {
                for i in self.min[0]..self.max[0] {
                    out.push(offset(at, [i, j, k]));
                }
            }
        }
        out
    }

    pub fn read(tag: &Compound) -> Self {
        let g = |k: &str| get_i(tag, k);
        Self { min: [g("xCoordmin"), g("yCoordmin"), g("zCoordmin")], max: [g("xCoordmax"), g("yCoordmax"), g("zCoordmax")] }
    }

    pub fn write(&self, tag: &mut Compound) {
        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
            set_i(tag, &format!("{axis}Coordmin"), self.min[i]);
            set_i(tag, &format!("{axis}Coordmax"), self.max[i]);
        }
    }
}

/// The ported rituals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ritual {
    AnimalGrowth,
    ArmourEvolve,
    Condor,
    Crushing,
    CrystalHarvest,
    CrystalSplit,
    Downgrade,
    Ellipsoid,
    FeatheredKnife,
    Felling,
    ForsakenSoul,
    FullStomach,
    Geode,
    GreenGrove,
    Grounding,
    Harvest,
    Jumping,
    Lava,
    Magnetism,
    Placer,
    Regeneration,
    Speed,
    Sphere,
    UpgradeRemove,
    Water,
    WellOfSuffering,
    YawningVoid,
    Zephyr,
}

/// RitualManager's map, sorted by id (getValidRitual takes the first that stands).
pub const RITUALS: [(&str, Ritual); 28] = [
    ("animal_growth", Ritual::AnimalGrowth),
    ("armour_evolve", Ritual::ArmourEvolve),
    ("condor", Ritual::Condor),
    ("crushing", Ritual::Crushing),
    ("crystal_harvest", Ritual::CrystalHarvest),
    ("crystal_split", Ritual::CrystalSplit),
    ("downgrade", Ritual::Downgrade),
    ("ellipsoid", Ritual::Ellipsoid),
    ("feathered_knife", Ritual::FeatheredKnife),
    ("felling", Ritual::Felling),
    ("forsaken_soul", Ritual::ForsakenSoul),
    ("full_stomach", Ritual::FullStomach),
    ("geode", Ritual::Geode),
    ("green_grove", Ritual::GreenGrove),
    ("grounding", Ritual::Grounding),
    ("harvest", Ritual::Harvest),
    ("jumping", Ritual::Jumping),
    ("lava", Ritual::Lava),
    ("magnetism", Ritual::Magnetism),
    ("placer", Ritual::Placer),
    ("regeneration", Ritual::Regeneration),
    ("speed", Ritual::Speed),
    ("sphere", Ritual::Sphere),
    ("upgrade_remove", Ritual::UpgradeRemove),
    ("water", Ritual::Water),
    ("well_of_suffering", Ritual::WellOfSuffering),
    ("yawning_void", Ritual::YawningVoid),
    ("zephyr", Ritual::Zephyr),
];

impl Ritual {
    pub fn id(self) -> &'static str {
        RITUALS.iter().find(|(_, r)| *r == self).map_or("", |(id, _)| id)
    }

    pub fn by_id(id: &str) -> Option<Ritual> {
        RITUALS.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
    }

    /// The crystal level it needs (0: any crystal) and its activation cost.
    pub fn crystal_and_cost(self) -> (i32, i32) {
        match self {
            Ritual::Water => (0, 500),
            Ritual::WellOfSuffering => (0, 40_000),
            Ritual::FeatheredKnife => (0, 25_000),
            Ritual::Jumping => (0, 5_000),
            Ritual::FullStomach => (0, 100_000),
            Ritual::Placer => (0, 5_000),
            Ritual::Zephyr => (0, 1_000),
            Ritual::Felling => (0, 20_000),
            Ritual::Magnetism => (0, 5_000),
            Ritual::Regeneration => (0, 25_000),
            Ritual::Speed => (0, 1_000),
            Ritual::GreenGrove => (0, 5_000),
            Ritual::Lava => (0, 10_000),
            Ritual::Harvest => (0, 20_000),
            Ritual::Ellipsoid | Ritual::Sphere => (0, 20_000),
            Ritual::AnimalGrowth => (0, 10_000),
            Ritual::Condor => (0, 1_000_000),
            Ritual::CrystalHarvest | Ritual::ForsakenSoul => (0, 40_000),
            Ritual::Grounding | Ritual::YawningVoid | Ritual::Crushing => (0, 5_000),
            // ConfigManager's activation_cost.
            Ritual::Geode => (0, GEODE_ACTIVATION),
            Ritual::CrystalSplit => (0, 20_000),
            Ritual::ArmourEvolve => (0, 50_000),
            Ritual::UpgradeRemove => (0, 25_000),
            Ritual::Downgrade => (0, 10_000),
        }
    }

    pub fn refresh_time(self) -> i32 {
        match self {
            Ritual::Water | Ritual::Jumping | Ritual::Zephyr | Ritual::Felling | Ritual::Speed | Ritual::Lava => 1,
            Ritual::Ellipsoid | Ritual::Sphere => 1,
            Ritual::Regeneration => 50,
            // getRefreshTimeForRawWill with no raw will.
            Ritual::GreenGrove | Ritual::AnimalGrowth => 20,
            Ritual::Magnetism => 40,
            Ritual::Placer | Ritual::Harvest => 5,
            Ritual::FullStomach => 20,
            Ritual::WellOfSuffering => 25,
            // getRefreshTimeForRawWill with no raw will.
            Ritual::FeatheredKnife => 20,
            Ritual::Condor | Ritual::YawningVoid => 10,
            Ritual::CrystalHarvest | Ritual::ForsakenSoul => 25,
            Ritual::Grounding => 1,
            // getRefreshTimeForRawWill with no raw will.
            Ritual::Crushing => 40,
            Ritual::Geode | Ritual::CrystalSplit => 20,
            Ritual::ArmourEvolve | Ritual::UpgradeRemove | Ritual::Downgrade => 1,
        }
    }

    /// The ritual's default ranges (addBlockRange), by key.
    pub fn ranges(self) -> Vec<(&'static str, Area)> {
        match self {
            Ritual::Water => vec![("waterRange", Area::cube([0, 1, 0], 1)), ("waterTank", Area::cube([0, 1, 0], 1))],
            Ritual::WellOfSuffering => {
                vec![("altar", Area::sized([-5, -10, -5], 11, 21, 11)), ("damage", Area::cube([-10, -10, -10], 21))]
            }
            Ritual::FeatheredKnife => {
                vec![("altar", Area::sized([-5, -10, -5], 11, 21, 11)), ("damage", Area::sized([-15, -20, -15], 31, 41, 31))]
            }
            Ritual::Jumping => vec![("jumpRange", Area::sized([-1, 1, -1], 3, 1, 3)), ("jumpPower", Area::sized([0, 0, 0], 1, 5, 1))],
            Ritual::Zephyr => vec![("zephyrRange", Area::cube([-5, -5, -5], 11)), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::FullStomach => vec![("fillRange", Area::cube([-25, -25, -25], 51)), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::Placer => vec![("placerRange", Area::sized([-2, 0, -2], 5, 1, 5)), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::Felling => vec![("fellingRange", Area { min: [-10, -3, -10], max: [11, 27, 11] }), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::Magnetism => vec![("placementRange", Area::cube([-1, 1, -1], 3))],
            Ritual::Regeneration => vec![("heal", Area::cube([-15, -15, -15], 31)), ("vampire", Area::cube([-15, -15, -15], 31))],
            Ritual::Speed => vec![("sanicRange", Area { min: [-2, 1, -2], max: [3, 5, 3] })],
            Ritual::Harvest => vec![("harvestRange", Area::sized([-4, 1, -4], 9, 5, 9))],
            Ritual::Ellipsoid => vec![("spheroidRange", Area { min: [-10, -10, -10], max: [11, 11, 11] }), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::Sphere => vec![("spheroidRange", Area { min: [-16, -35, -16], max: [17, -2, 17] })],
            Ritual::AnimalGrowth => vec![("growing", Area::sized([-2, 1, -2], 5, 2, 5)), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::Lava => vec![
                ("lavaRange", Area::cube([0, 1, 0], 1)),
                ("fireFuse", Area::cube([-2, -2, -2], 5)),
                ("fireResist", Area::cube([0, 0, 0], 1)),
                ("fireDamage", Area::cube([0, 0, 0], 1)),
                ("lavaTank", Area::cube([0, 1, 0], 1)),
            ],
            Ritual::GreenGrove => vec![
                ("growing", Area::sized([-1, 2, -1], 3, 1, 3)),
                ("leech", Area::sized([-1, 2, -1], 3, 1, 3)),
                ("hydrate", Area::sized([-1, 1, -1], 3, 2, 3)),
            ],
            Ritual::Condor => vec![("flightRange", Area { min: [-10, 0, -10], max: [10, 30, 10] })],
            Ritual::CrystalHarvest => vec![("crystal", Area::sized([-3, 2, -3], 7, 5, 7))],
            Ritual::ForsakenSoul => vec![("crystal", Area::sized([-3, -7, -3], 7, 5, 7)), ("chest", Area::cube([0, 2, 0], 1))],
            Ritual::Grounding => vec![("groundingRange", Area::sized([-10, 0, -10], 21, 30, 21))],
            Ritual::YawningVoid => vec![
                ("placementRange", Area::cube([-1, 1, -1], 3)),
                ("quarryRange", Area::cube([-1, -3, -1], 3)),
                ("chest", Area::cube([0, 1, 0], 1)),
            ],
            Ritual::Crushing => vec![("crushingRange", Area::cube([-1, -3, -1], 3)), ("chest", Area::cube([0, 1, 0], 1))],
            Ritual::Geode => vec![
                ("harvest", Area::cube([-1, 2, -1], 3)),
                ("acceleration", Area::cube([0, 3, 0], 1)),
                ("chest", Area::cube([0, 1, 0], 1)),
                ("harm", Area::cube([-1, -3, -1], 3)),
            ],
            Ritual::CrystalSplit => Vec::new(),
            Ritual::ArmourEvolve | Ritual::UpgradeRemove => vec![("fillRange", Area::sized([0, 1, 0], 1, 2, 1))],
            Ritual::Downgrade => vec![("containmentRange", Area::cube([-1, 0, -1], 3))],
        }
    }

    /// gatherComponents.
    pub fn components(self) -> Vec<Component> {
        use Rune::*;
        let mut c = Vec::new();
        match self {
            Ritual::Water => add_corner_runes(&mut c, 1, 0, Water),
            Ritual::WellOfSuffering => {
                add_corner_runes(&mut c, 1, 0, Fire);
                add_corner_runes(&mut c, 2, -1, Fire);
                add_parallel_runes(&mut c, 2, -1, Earth);
                add_corner_runes(&mut c, -3, -1, Dusk);
                add_offset_runes(&mut c, 2, 4, -1, Water);
                add_offset_runes(&mut c, 1, 4, 0, Water);
                add_parallel_runes(&mut c, 4, 1, Air);
            }
            Ritual::FeatheredKnife => {
                add_parallel_runes(&mut c, 1, 0, Dusk);
                add_parallel_runes(&mut c, 2, -1, Water);
                add_corner_runes(&mut c, 1, -1, Air);
                add_offset_runes(&mut c, 2, 4, -1, Fire);
                add_offset_runes(&mut c, 2, 4, 0, Earth);
                add_offset_runes(&mut c, 4, 3, 0, Earth);
                add_corner_runes(&mut c, 3, 0, Air);
            }
            Ritual::Jumping => {
                for i in -1..=1 {
                    add_corner_runes(&mut c, 1, i, Air);
                }
            }
            Ritual::Zephyr => {
                add_parallel_runes(&mut c, 2, 0, Air);
                add_corner_runes(&mut c, 1, 1, Air);
                add_parallel_runes(&mut c, 1, -1, Air);
            }
            Ritual::FullStomach => {
                add_parallel_runes(&mut c, 3, 0, Fire);
                add_corner_runes(&mut c, 1, 0, Air);
                add_offset_runes(&mut c, 1, 2, 0, Air);
                add_corner_runes(&mut c, 4, 0, Water);
                add_offset_runes(&mut c, 4, 3, 0, Earth);
            }
            Ritual::Regeneration => {
                for (x, z) in [(4, 0), (5, -1), (5, 1), (-4, 0), (-5, -1), (-5, 1)] {
                    add_rune(&mut c, x, 0, z, Air);
                }
                for (x, z) in [(0, 4), (1, 5), (-1, 5), (0, -4), (1, -5), (-1, -5)] {
                    add_rune(&mut c, x, 0, z, Fire);
                }
                add_offset_runes(&mut c, 3, 5, 0, Water);
                add_corner_runes(&mut c, 3, 0, Dusk);
                add_offset_runes(&mut c, 4, 5, 0, Earth);
                add_offset_runes(&mut c, 4, 5, -1, Earth);
                add_corner_runes(&mut c, 5, 0, Earth);
            }
            Ritual::Lava => add_parallel_runes(&mut c, 1, 0, Fire),
            Ritual::AnimalGrowth => {
                add_parallel_runes(&mut c, 2, 0, Dusk);
                add_parallel_runes(&mut c, 1, 0, Water);
                for (x, z) in [(1, 2), (1, -2), (-1, 2), (-1, -2)] {
                    add_rune(&mut c, x, 0, z, Earth);
                }
                for (x, z) in [(2, 1), (2, -1), (-2, 1), (-2, -1)] {
                    add_rune(&mut c, x, 0, z, Air);
                }
            }
            Ritual::Ellipsoid => {
                add_corner_runes(&mut c, 1, 0, Dusk);
                for (x, z) in [(4, 0), (5, 0), (5, -1), (5, -2), (-4, 0), (-5, 0), (-5, 1), (-5, 2)] {
                    add_rune(&mut c, x, 0, z, Fire);
                }
                for (x, z) in [(0, 4), (0, 5), (1, 5), (2, 5), (0, -4), (0, -5), (-1, -5), (-2, -5)] {
                    add_rune(&mut c, x, 0, z, Air);
                }
                for (x, z) in [(3, 1), (3, 2), (3, 3), (2, 3), (-3, -1), (-3, -2), (-3, -3), (-2, -3)] {
                    add_rune(&mut c, x, 0, z, Earth);
                }
                for (x, z) in [(1, -3), (2, -3), (3, -3), (3, -2), (-1, 3), (-2, 3), (-3, 3), (-3, 2)] {
                    add_rune(&mut c, x, 0, z, Water);
                }
            }
            Ritual::Sphere => {
                for (x, y, z, r) in [
                    (1, 0, 1, Earth),
                    (1, 0, -1, Earth),
                    (-1, 0, 1, Earth),
                    (-1, 0, -1, Earth),
                    (2, 1, 0, Earth),
                    (0, 1, 2, Earth),
                    (-2, 1, 0, Earth),
                    (0, 1, -2, Earth),
                    (2, 1, 2, Air),
                    (2, 1, -2, Air),
                    (-2, 1, 2, Air),
                    (-2, 1, -2, Air),
                    (2, 2, 0, Fire),
                    (0, 2, 2, Fire),
                    (-2, 2, 0, Fire),
                    (0, 2, -2, Dusk),
                ] {
                    add_rune(&mut c, x, y, z, r);
                }
            }
            Ritual::Harvest => {
                add_corner_runes(&mut c, 1, 0, Dusk);
                add_parallel_runes(&mut c, 2, 0, Earth);
                add_offset_runes(&mut c, 3, 1, 0, Earth);
                add_offset_runes(&mut c, 3, 2, 0, Water);
            }
            Ritual::GreenGrove => {
                add_corner_runes(&mut c, 1, 0, Earth);
                add_parallel_runes(&mut c, 1, 0, Water);
            }
            Ritual::Speed => {
                add_rune(&mut c, 0, 0, -2, Dusk);
                add_rune(&mut c, 1, 0, -1, Air);
                add_rune(&mut c, -1, 0, -1, Air);
                for i in 0..3 {
                    add_rune(&mut c, 2, 0, i, Air);
                    add_rune(&mut c, -2, 0, i, Air);
                }
            }
            Ritual::Felling => {
                add_corner_runes(&mut c, 1, 0, Earth);
                add_corner_runes(&mut c, 1, 1, Earth);
            }
            Ritual::Magnetism => {
                add_corner_runes(&mut c, 1, 0, Earth);
                add_parallel_runes(&mut c, 2, 1, Earth);
                add_corner_runes(&mut c, 2, 1, Air);
                add_parallel_runes(&mut c, 2, 2, Fire);
            }
            Ritual::Placer => {
                for (x, z) in [(3, 3), (3, -3), (-3, 3), (-3, -3)] {
                    add_rune(&mut c, x, 0, z, Earth);
                }
                for (x, z) in [(3, 2), (3, -2), (2, 3), (2, -3), (-2, 3), (-2, -3), (-3, 2), (-3, -2)] {
                    add_rune(&mut c, x, 0, z, Water);
                }
            }
            Ritual::Condor => {
                add_parallel_runes(&mut c, 1, 0, Dusk);
                add_corner_runes(&mut c, 2, 0, Air);
                add_offset_runes(&mut c, 1, 3, 0, Earth);
                add_parallel_runes(&mut c, 3, 0, Earth);
                add_offset_runes(&mut c, 3, 4, 0, Water);
                add_parallel_runes(&mut c, 1, 1, Fire);
                add_parallel_runes(&mut c, 2, 1, Blank);
                add_parallel_runes(&mut c, 4, 1, Blank);
                add_parallel_runes(&mut c, 5, 1, Air);
                add_parallel_runes(&mut c, 5, 0, Dusk);
                for i in 2..=4 {
                    add_parallel_runes(&mut c, i, 2, Earth);
                }
                add_offset_runes(&mut c, 2, 1, 4, Fire);
                add_corner_runes(&mut c, 2, 4, Air);
                add_corner_runes(&mut c, 4, 2, Fire);
                for i in -1..=1 {
                    add_offset_runes(&mut c, 3, i, 4, Earth);
                }
            }
            Ritual::CrystalHarvest => {
                add_corner_runes(&mut c, 1, 0, Air);
                add_parallel_runes(&mut c, 1, 1, Dusk);
                add_parallel_runes(&mut c, 1, -1, Fire);
                add_parallel_runes(&mut c, 2, -1, Fire);
                add_parallel_runes(&mut c, 3, -1, Fire);
                add_offset_runes(&mut c, 3, 1, -1, Fire);
                add_corner_runes(&mut c, 3, -1, Earth);
                add_corner_runes(&mut c, 3, 0, Earth);
                add_offset_runes(&mut c, 3, 2, 0, Dusk);
            }
            Ritual::ForsakenSoul => {
                add_corner_runes(&mut c, 1, 0, Air);
                add_parallel_runes(&mut c, 1, -1, Dusk);
                add_parallel_runes(&mut c, 1, 1, Fire);
                add_parallel_runes(&mut c, 2, 1, Fire);
                add_parallel_runes(&mut c, 3, 1, Fire);
                add_offset_runes(&mut c, 3, 1, 1, Fire);
                add_corner_runes(&mut c, 3, 1, Earth);
                add_corner_runes(&mut c, 3, 0, Earth);
                add_offset_runes(&mut c, 3, 2, 0, Earth);
            }
            Ritual::Grounding => {
                add_parallel_runes(&mut c, 1, 0, Dusk);
                add_corner_runes(&mut c, 2, 2, Earth);
                add_corner_runes(&mut c, 3, 3, Earth);
            }
            Ritual::YawningVoid => {
                // As Java's: each pair of offset runes names the same eight stones twice.
                add_parallel_runes(&mut c, 1, 0, Blank);
                add_parallel_runes(&mut c, 4, 0, Earth);
                add_offset_runes(&mut c, 1, 3, 0, Water);
                add_offset_runes(&mut c, 3, 1, 0, Water);
                add_corner_runes(&mut c, 2, 0, Dusk);
                add_parallel_runes(&mut c, 3, 1, Air);
                add_parallel_runes(&mut c, 2, 1, Earth);
                add_parallel_runes(&mut c, 2, 2, Earth);
                add_parallel_runes(&mut c, 3, 3, Air);
                add_corner_runes(&mut c, 2, 3, Fire);
                add_offset_runes(&mut c, 2, 1, 3, Fire);
                add_offset_runes(&mut c, 1, 2, 3, Fire);
            }
            Ritual::Crushing => {
                add_parallel_runes(&mut c, 1, 0, Earth);
                add_parallel_runes(&mut c, 2, 0, Fire);
                add_corner_runes(&mut c, 2, 0, Dusk);
                add_parallel_runes(&mut c, 2, 1, Air);
            }
            Ritual::Geode => {
                add_corner_runes(&mut c, 1, 0, Earth);
                add_parallel_runes(&mut c, 1, 0, Air);
                add_parallel_runes(&mut c, 2, 0, Fire);
            }
            Ritual::CrystalSplit => {
                add_rune(&mut c, 0, 0, -1, Fire);
                add_rune(&mut c, 1, 0, 0, Earth);
                add_rune(&mut c, 0, 0, 1, Water);
                add_rune(&mut c, -1, 0, 0, Air);
                add_offset_runes(&mut c, 1, 2, -1, Dusk);
                add_corner_runes(&mut c, 1, 0, Blank);
                add_parallel_runes(&mut c, 2, 0, Dusk);
            }
            Ritual::ArmourEvolve | Ritual::UpgradeRemove => {
                // The two differ in the stones above the master stone.
                let (inner, top) = if self == Ritual::ArmourEvolve { (Dusk, Earth) } else { (Water, Air) };
                add_corner_runes(&mut c, 1, 0, Dusk);
                add_corner_runes(&mut c, 2, 0, Fire);
                add_offset_runes(&mut c, 1, 2, 0, Fire);
                add_corner_runes(&mut c, 1, 1, inner);
                add_parallel_runes(&mut c, 4, 0, Earth);
                add_corner_runes(&mut c, 1, 3, inner);
                add_parallel_runes(&mut c, 1, 4, top);
                for i in 0..4 {
                    add_corner_runes(&mut c, 3, i, Earth);
                }
            }
            Ritual::Downgrade => {
                add_rune(&mut c, 0, 0, -1, Air);
                add_rune(&mut c, 0, 0, -2, Dusk);
                add_rune(&mut c, 0, 1, -3, Dusk);
                add_rune(&mut c, 0, 2, -3, Blank);
                add_rune(&mut c, 0, 3, -3, Blank);
                add_rune(&mut c, 0, 1, -4, Fire);
                for i in 1..=3 {
                    add_rune(&mut c, 0, 0, i, Air);
                }
                for sgn in [-1, 1] {
                    for (x, y, z, r) in [
                        (sgn, 0, 4, Air),
                        (sgn * 2, 0, 2, Air),
                        (sgn * 3, 0, 2, Air),
                        (sgn * 3, 0, 3, Air),
                        (sgn, 0, 0, Earth),
                        (sgn, 0, 1, Earth),
                        (sgn * 2, 0, -1, Fire),
                        (sgn * 2, 0, -2, Fire),
                        (sgn * 3, 0, -2, Fire),
                        (sgn * 3, 0, -3, Fire),
                        (sgn * 3, 0, -4, Fire),
                        (sgn, 1, -1, Air),
                        (sgn, 1, -2, Air),
                        (sgn, 1, -4, Fire),
                        (sgn * 2, 1, -4, Fire),
                        (sgn, 0, -3, Earth),
                        (sgn, 0, -4, Earth),
                        (sgn, 0, -5, Earth),
                        (sgn, 1, -5, Earth),
                        (sgn, 2, -5, Earth),
                        (sgn, 3, -5, Earth),
                        (sgn, 3, -4, Earth),
                    ] {
                        add_rune(&mut c, x, y, z, r);
                    }
                }
            }
        }
        c
    }
}

/// RitualHelper.checkValidRitual: every component's stone in place for that turn.
pub fn stands(ritual: Ritual, facing: Facing, rune_at: &impl Fn(Pos) -> Option<Rune>) -> bool {
    ritual.components().iter().all(|c| rune_at(c.offset(facing)) == Some(c.rune))
}

/// RitualHelper.getValidRitual with getDirectionOfRitual: the first ritual (by id) whose stones stand, and its turn.
pub fn find(rune_at: &impl Fn(Pos) -> Option<Rune>) -> Option<(Ritual, Facing)> {
    RITUALS.iter().find_map(|&(_, r)| FACINGS.iter().find(|&&f| stands(r, f, rune_at)).map(|&f| (r, f)))
}

/// TileMasterRitualStone's saved fields.
#[derive(Clone, Debug, PartialEq)]
pub struct MasterState {
    pub owner: Option<u128>,
    pub ritual: Option<Ritual>,
    pub ranges: Vec<(String, Area)>,
    pub active: bool,
    pub redstoned: bool,
    pub active_time: i32,
    pub facing: Facing,
    /// RitualFullStomach.foodLevel and storedSaturation, in the ritual's tag.
    pub food_level: i32,
    pub stored_saturation: f32,
    /// RitualMagnetic.lastPos and RitualSphereCreate.currentPos (offsets) in the ritual's tag: None until set.
    pub last_pos: Option<Pos>,
    /// currentActiveWillConfig: the will types the ritual may draw from the chunk, in the order set.
    pub will_config: Vec<WillType>,
    /// The refresh time raw will set (RitualGreenGrove, RitualAnimalGrowth, RitualFeatheredKnife's `refreshTime`),
    /// in the ritual's tag as `refreshTime` (Java keeps it unsaved; it is set again on the next run).
    pub refresh: Option<i32>,
}

impl Default for MasterState {
    fn default() -> Self {
        Self {
            owner: None,
            ritual: None,
            ranges: Vec::new(),
            active: false,
            redstoned: false,
            active_time: 0,
            facing: Facing::North,
            food_level: 0,
            stored_saturation: 0.0,
            last_pos: None,
            will_config: Vec::new(),
            refresh: None,
        }
    }
}

/// The `EnumWill<TYPE>` key (EnumDemonWillType.toString, upper case).
fn will_key(t: WillType) -> String {
    format!("EnumWill{}", t.name().to_ascii_uppercase())
}

fn uuid_tag(id: u128) -> Tag {
    Tag::IntArray(vec![(id >> 96) as i32, (id >> 64) as i32, (id >> 32) as i32, id as i32])
}

fn uuid_of(tag: Option<&Tag>) -> Option<u128> {
    match tag {
        Some(Tag::IntArray(v)) if v.len() == 4 => Some(v.iter().fold(0u128, |acc, &x| (acc << 32) | u128::from(x as u32))),
        _ => None,
    }
}

impl MasterState {
    pub fn read(nbt: &Compound) -> Self {
        let ritual = Ritual::by_id(&get_s(nbt, "currentRitual"));
        let ritual_tag = get_c(nbt, "currentRitualTag").unwrap_or_default();
        let ranges = ritual
            .map(|r| {
                r.ranges()
                    .into_iter()
                    .map(|(key, default)| {
                        let area = get_c(&ritual_tag, key).filter(|t| !t.is_empty()).map_or(default, |t| Area::read(&t));
                        (key.to_owned(), area)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            owner: uuid_of(nbt.get(&java("owner"))),
            ritual,
            ranges,
            active: get_b(nbt, "isRunning"),
            redstoned: get_b(nbt, "isStoned"),
            active_time: get_i(nbt, "runtime"),
            facing: Facing::from_3d(get_i(nbt, "direction")),
            food_level: get_i(&ritual_tag, "foodLevel"),
            stored_saturation: get_f32(&ritual_tag, "storedSaturation"),
            last_pos: ritual_tag
                .contains_key(&java("xCoord"))
                .then(|| [get_i(&ritual_tag, "xCoord"), get_i(&ritual_tag, "yCoord"), get_i(&ritual_tag, "zCoord")]),
            will_config: will::TYPES.into_iter().filter(|&t| get_b(nbt, &will_key(t))).collect(),
            refresh: ritual_tag.contains_key(&java("refreshTime")).then(|| get_i(&ritual_tag, "refreshTime")),
        }
    }

    pub fn write(&self, nbt: &mut Compound) {
        match self.owner {
            Some(owner) => {
                nbt.insert(java("owner"), uuid_tag(owner));
            }
            None => {
                nbt.remove(&java("owner"));
            }
        }
        set_s(nbt, "currentRitual", self.ritual.map_or("", |r| r.id()));
        if self.ritual.is_some() {
            // Ritual.writeToNBT's `areas` list, then each range under its key.
            let mut ritual_tag = Compound::new();
            let mut areas = Vec::new();
            for (key, area) in &self.ranges {
                let mut a = Compound::new();
                area.write(&mut a);
                let mut entry = Compound::new();
                set_s(&mut entry, "key", key);
                entry.insert(java("area"), Tag::Compound(a.clone()));
                areas.push(Tag::Compound(entry));
                ritual_tag.insert(java(key), Tag::Compound(a));
            }
            ritual_tag.insert(java("areas"), Tag::List(areas));
            if let (Some(Ritual::Magnetism | Ritual::Sphere | Ritual::YawningVoid), Some(c)) = (self.ritual, self.last_pos) {
                set_i(&mut ritual_tag, "xCoord", c[0]);
                set_i(&mut ritual_tag, "yCoord", c[1]);
                set_i(&mut ritual_tag, "zCoord", c[2]);
            }
            if let Some(r) = self.refresh {
                set_i(&mut ritual_tag, "refreshTime", r);
            }
            if self.ritual == Some(Ritual::FullStomach) {
                set_i(&mut ritual_tag, "foodLevel", self.food_level);
                set_f32(&mut ritual_tag, "storedSaturation", self.stored_saturation);
            }
            nbt.insert(java("currentRitualTag"), Tag::Compound(ritual_tag));
        } else {
            nbt.remove(&java("currentRitualTag"));
        }
        set_b(nbt, "isRunning", self.active);
        set_i(nbt, "runtime", self.active_time);
        set_i(nbt, "direction", self.facing.data_3d());
        set_b(nbt, "isStoned", self.redstoned);
        // Java writes only the true flags; false ones are written here so a merge into the block entity clears them.
        for t in will::TYPES {
            set_b(nbt, &will_key(t), self.will_config.contains(&t));
        }
    }

    /// Ritual.getWillRespectingConfig: the chunk's will of `t`, when the config has it.
    pub fn will(&self, host: &mut dyn ServerHost, pos: Pos, t: WillType) -> f64 {
        if self.will_config.contains(&t) { crate::aura::current(host, pos, t) } else { 0.0 }
    }

    pub fn range(&self, key: &str) -> Option<Area> {
        self.ranges.iter().find(|(k, _)| k == key).map(|(_, a)| *a)
    }

    /// stopRitual (not for redstone, which only pauses).
    pub fn stop(&mut self) {
        self.refresh = None;
        self.ritual = None;
        self.ranges.clear();
        self.active = false;
        self.active_time = 0;
    }
}

/// What the master stone's tick does this tick (TileMasterRitualStone.onUpdate).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    Nothing,
    Perform(Ritual),
}

pub fn update(state: &mut MasterState, powered: bool) -> Update {
    if powered && state.active {
        state.active = false;
        state.redstoned = true;
        return Update::Nothing;
    }
    if !state.active && !powered && state.redstoned && state.ritual.is_some() {
        // activateRitual with a crystal of the ritual's level, bound to the owner: no cost, as it was redstoned.
        state.active = true;
        state.redstoned = false;
    }
    let (Some(ritual), true) = (state.ritual, state.active) else { return Update::Nothing };
    let run = state.active_time % state.refresh.unwrap_or_else(|| ritual.refresh_time()).max(1) == 0;
    state.active_time += 1;
    if run { Update::Perform(ritual) } else { Update::Nothing }
}

// ---- In the world.

fn rune_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Rune> {
    stone_rune(&block_id(host, level, pos)?)
}

/// The rituals' memory of where they found their altar (altarOffsetPos: Java doesn't save it either).
static ALTARS: Mutex<Option<HashMap<(String, Pos), Pos>>> = Mutex::new(None);

pub fn forget_world() {
    *ALTARS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *FELLING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ELLIPSOIDS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// TileMasterRitualStone.onUpdate on the server, with performRitual.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let mut state = MasterState::read(&fields.nbt);
    let can_react_to_redstone = state.active || (state.redstoned && state.ritual.is_some());
    let powered = can_react_to_redstone && level.has_neighbor_signal(&*host, pos);
    if let Update::Perform(ritual) = update(&mut state, powered) {
        // checkValidRitual in its turn, or the ritual stops (BREAK_STONE).
        let stone = |at: Pos| rune_at(&*host, level, offset(pos, at));
        if stands(ritual, state.facing, &stone) {
            perform(host, level, pos, &mut state, ritual);
        } else {
            state.stop();
        }
    }
    state.write(&mut fields.nbt);
}

/// BlockMasterRitualStone.use with an activation crystal: the ritual that stands started, if the crystal is bound and
/// strong enough and the owner can pay. Every answer is FAIL (Java's).
pub fn use_crystal(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    let Some(stack) = orbs::held(host, click.player, click.hand) else { return InteractionResult::Fail };
    let id = id_of(&*host, stack.item());
    let Some(&(_, crystal_level)) = CRYSTALS.iter().find(|(c, _)| *c == id) else { return InteractionResult::Fail };
    let Some(binding) = Binding::of(&stack) else { return InteractionResult::Fail };
    if p.is_fake(&*host).unwrap_or(false) {
        return InteractionResult::Fail;
    }
    let pos = click.pos;
    let found = find(&|at: Pos| rune_at(&*host, level, offset(pos, at)));
    let Some((ritual, facing)) = found else {
        let _ = p.action_bar(host, Text::translate("chat.bloodmagic.ritual.notValid", Vec::new()));
        return InteractionResult::Fail;
    };
    let Some(entity) = host.block_entity(level, pos) else { return InteractionResult::Fail };
    let mut state = MasterState::read(&entity.data(&*host).unwrap_or_default());
    let (need, cost) = ritual.crystal_and_cost();
    // RitualHelper.canCrystalActivate.
    if need > crystal_level {
        return InteractionResult::Fail;
    }
    let creative = p.is_creative(&*host).unwrap_or(false);
    let essence = with_networks(|n| n.essence(binding.owner));
    if !state.redstoned && essence < cost && !creative {
        let _ = p.action_bar(host, Text::translate("chat.bloodmagic.ritual.weak", Vec::new()));
        return InteractionResult::Fail;
    }
    if !state.redstoned && !creative {
        let ticket = Ticket::new(format!("block|{}|{}", host.dimension(), altar_block::block_pos_long(pos)), cost);
        with_networks(|n| n.get(binding.owner).syphon(ticket));
    }
    let _ = p.action_bar(host, Text::translate("chat.bloodmagic.ritual.activate", Vec::new()));
    state.active = true;
    state.owner = Some(binding.owner);
    if state.ritual != Some(ritual) {
        state.ranges = ritual.ranges().into_iter().map(|(k, a)| (k.to_owned(), a)).collect();
    }
    state.ritual = Some(ritual);
    state.facing = facing;
    let mut tag = Compound::new();
    state.write(&mut tag);
    let _ = entity.merge_data(host, tag);
    InteractionResult::Fail
}

/// ItemInscriptionTool.useOn: a ritual stone of another rune takes the tool's, and the tool wears (not in creative).
pub fn inscribe(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos, tool: Rune) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let current = rune_at(&*host, level, pos)?;
    if current == tool {
        return Some(InteractionResult::Fail);
    }
    let state = host.block_state_id(stone_of(tool))?;
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::from_bits_retain(3));
    if !p.is_creative(&*host).unwrap_or(false) {
        let slot = if hand == Hand::Main { EquipmentSlot::MainHand } else { EquipmentSlot::OffHand };
        let _ = LivingRef::new(p.entity()).hurt_and_break(host, slot, 1);
    }
    Some(InteractionResult::Success)
}

/// SoulNetwork.causeNausea: Nausea for 99 ticks on the owner, if online.
fn cause_nausea(host: &mut dyn ServerHost, owner: u128) {
    let (Some(p), Some(nausea)) = (host.player(owner), crate::keys().map(|k| k.nausea)) else { return };
    let _ = LivingRef::new(p.entity()).add_effect(host, &ActiveEffect::new(nausea, 99, 0, false, true, true));
}

/// masterRitualStone.ticket(amount) and syphon from the owner's network.
fn syphon(host: &dyn Host, owner: u128, pos: Pos, amount: i32) {
    if amount <= 0 {
        return;
    }
    let ticket = Ticket::new(format!("block|{}|{}", host.dimension(), altar_block::block_pos_long(pos)), amount);
    with_networks(|n| n.get(owner).syphon(ticket));
}

fn refresh_cost(ritual: Ritual, state: &MasterState) -> i32 {
    match ritual {
        Ritual::Water => 25,
        Ritual::WellOfSuffering => 2,
        Ritual::FeatheredKnife => 20,
        // getBlockRange(JUMP_POWER).getHeight().
        Ritual::Jumping => state.range("jumpPower").map_or(5, |a| a.height()),
        Ritual::Zephyr => 1,
        Ritual::FullStomach => 100,
        Ritual::Placer => 50,
        Ritual::Felling => 10,
        Ritual::Magnetism => 50,
        Ritual::Regeneration => 100,
        Ritual::Speed => 5,
        Ritual::GreenGrove => 20,
        Ritual::Lava => 500,
        Ritual::Harvest => 20,
        Ritual::Ellipsoid | Ritual::Sphere => 10,
        Ritual::AnimalGrowth => 2,
        Ritual::Condor => 5,
        Ritual::CrystalHarvest => 50,
        Ritual::Geode => GEODE_REFRESH,
        Ritual::ForsakenSoul => 2,
        // max(1, getBlockRange(GROUNDING_RANGE).getVolume() / 10000).
        Ritual::Grounding => state.range("groundingRange").map_or(1, |a| (a.volume() / 10_000).max(1)),
        Ritual::YawningVoid => 10,
        Ritual::Crushing => 7,
        Ritual::CrystalSplit => 1000,
        Ritual::ArmourEvolve | Ritual::UpgradeRemove => 0,
        Ritual::Downgrade => 10,
    }
}

fn perform(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, ritual: Ritual) {
    let Some(owner) = state.owner else { return };
    if ritual == Ritual::Zephyr {
        // RitualZephyr looks for its chest before the LP.
        zephyr(host, level, pos, state, owner);
        return;
    }
    if ritual == Ritual::Felling {
        // RitualFelling stops for a full chest before the LP.
        felling(host, level, pos, state, owner);
        return;
    }
    if ritual == Ritual::Condor {
        // RitualCondor checks 5 LP a player, not the plain refresh cost.
        condor(host, level, pos, state, owner);
        return;
    }
    if matches!(ritual, Ritual::ArmourEvolve | Ritual::UpgradeRemove | Ritual::Downgrade) {
        // The Living Armour rituals never look at the network after the activation.
        match ritual {
            Ritual::ArmourEvolve => armour_evolve(host, level, pos, state),
            Ritual::UpgradeRemove => upgrade_remove(host, level, pos, state),
            _ => downgrade(host, level, pos, state),
        }
        return;
    }
    if ritual == Ritual::Geode {
        // RitualGeode never checks the network: it takes its LP every run.
        geode(host, level, pos, state);
        syphon(&*host, owner, pos, GEODE_REFRESH);
        return;
    }
    let essence = with_networks(|n| n.essence(owner));
    let cost = refresh_cost(ritual, state);
    if essence < cost {
        cause_nausea(host, owner);
        return;
    }
    let max_effects = if cost > 0 { essence / cost } else { i32::MAX };
    let effects = match ritual {
        Ritual::Water => water(host, level, pos, state, max_effects),
        Ritual::WellOfSuffering | Ritual::FeatheredKnife => sacrifice(host, level, pos, state, ritual, max_effects),
        Ritual::Jumping => jumping(host, level, pos, state, max_effects),
        Ritual::FullStomach => {
            full_stomach(host, level, pos, state, owner);
            0
        }
        Ritual::Placer => {
            placer(host, level, pos, state, owner);
            0
        }
        Ritual::Magnetism => {
            magnetism(host, level, pos, state, owner);
            0
        }
        Ritual::Regeneration => {
            regeneration(host, level, pos, state, owner, essence);
            0
        }
        Ritual::Speed => {
            speed(host, level, pos, state);
            0
        }
        Ritual::GreenGrove => green_grove(host, level, pos, state, max_effects),
        Ritual::Lava => lava(host, level, pos, state, essence),
        Ritual::Harvest => harvest(host, level, pos, state),
        Ritual::AnimalGrowth => animal_growth(host, level, pos, state, max_effects),
        Ritual::Ellipsoid => {
            ellipsoid(host, level, pos, state, owner);
            0
        }
        Ritual::Sphere => {
            sphere(host, level, pos, state, owner);
            0
        }
        Ritual::CrystalHarvest => crystal_harvest(host, level, pos, state),
        Ritual::ForsakenSoul => forsaken_soul(host, level, pos, state, max_effects.min(100)),
        Ritual::Grounding => grounding(host, level, pos, state, max_effects),
        Ritual::YawningVoid => {
            yawning_void(host, level, pos, state, owner);
            0
        }
        Ritual::Crushing => {
            crushing(host, level, pos, state, owner);
            0
        }
        Ritual::CrystalSplit => {
            // RitualCrystalSplit checks its 1000 LP but never takes them.
            crystal_split(host, level, pos, state);
            0
        }
        Ritual::Zephyr
        | Ritual::Felling
        | Ritual::Condor
        | Ritual::Geode
        | Ritual::ArmourEvolve
        | Ritual::UpgradeRemove
        | Ritual::Downgrade => 0,
    };
    syphon(&*host, owner, pos, cost * effects);
}

/// RitualWater.performRitual: water placed in the empty blocks of its range (25 LP each); with raw will, 1000 of
/// water a run into the tank in `waterTank` (will `min(1, raw / 1000)`, LP `max(20 - raw / 10, 0)`, by the part
/// that fitted).
fn water(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, max: i32) -> i32 {
    let (Some(area), Some(water)) = (state.range("waterRange"), host.block_state_id("minecraft:water")) else { return 0 };
    let mut effects = 0;
    for at in area.positions(pos) {
        let empty = level.block_state(&*host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
        if empty && matches!(level.set_block(host, at, water, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
            effects += 1;
        }
        if effects >= max {
            break;
        }
    }
    let Some(owner) = state.owner else { return effects };
    let mut raw = state.will(host, pos, WillType::Default);
    let mut essence = with_networks(|n| n.essence(owner));
    let cost = ((raw / 1000.0).min(1.0), ((20.0 - raw / 10.0) as i32).max(0));
    let (drained, lp) = fill_will_tank(host, level, pos, state, "waterTank", "minecraft:water", cost, &mut raw, &mut essence);
    drain(host, pos, WillType::Default, drained);
    syphon(&*host, owner, pos, lp);
    effects
}

/// WorldDemonWillHandler.drainWill, when there is something to drain.
fn drain(host: &mut dyn ServerHost, pos: Pos, t: WillType, amount: f64) {
    if amount > 0.0 {
        crate::aura::drain(host, pos, t, amount, true);
    }
}

/// IFluidHandler.fill(1000 of `fluid`, EXECUTE) on the block entity at `at`: how much went in.
fn fill_tank(host: &mut dyn ServerHost, level: LevelRef, at: Pos, fluid: &str) -> u32 {
    let Some(key) = host.fluid_key(fluid) else { return 0 };
    host.transaction(|host, tx| {
        let Some(handler) = level.capability(host, &FLUIDS, at, None) else { return Err(()) };
        let n = handler.insert(host, tx, &FluidResource::of(&FluidStack::new(key, 1)), 1000).unwrap_or(0);
        if n > 0 { Ok(n) } else { Err(()) }
    })
    .unwrap_or(0)
}

/// The raw-will tank of the Full Spring and the Lava ritual: 1000 of the fluid into the block entity in `range`,
/// the will and LP taken for the part that fitted.
#[allow(clippy::too_many_arguments)]
fn fill_will_tank(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, range: &str, fluid: &str, cost: (f64, i32), raw: &mut f64, essence: &mut i32) -> (f64, i32) {
    let (drain, lp) = cost;
    if *raw <= 0.0 || *raw < drain || *essence < lp {
        return (0.0, 0);
    }
    let Some(at) = state.range(range).map(|a| offset(pos, a.min)) else { return (0.0, 0) };
    let ratio = f64::from(fill_tank(host, level, at, fluid)) / 1000.0;
    let paid = (f64::from(lp) * ratio).ceil() as i32;
    *raw -= drain * ratio;
    *essence -= paid;
    (drain * ratio, paid)
}

/// The altar in the `altar` range: the one found last time if still there, else the first in the range.
fn find_altar(host: &dyn Host, level: LevelRef, pos: Pos, state: &MasterState) -> Option<Pos> {
    let area = state.range("altar")?;
    let key = (host.dimension().to_owned(), pos);
    let known = ALTARS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).copied());
    if let Some(off) = known
        && area.within(off)
        && altar_block::read_altar(host, level, offset(pos, off)).is_some()
    {
        return Some(offset(pos, off));
    }
    let found = area.positions(pos).into_iter().find(|&at| altar_block::read_altar(host, level, at).is_some())?;
    let off = [found[0] - pos[0], found[1] - pos[1], found[2] - pos[2]];
    ALTARS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, off);
    Some(found)
}

fn living_in(host: &dyn Host, level: LevelRef, (min, max): ([f64; 3], [f64; 3])) -> Vec<EntityRef> {
    let mut out = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if LivingRef::new(e).health(host).is_some() {
            out.push(e);
        }
        std::ops::ControlFlow::Continue(())
    });
    out
}

/// RitualWellOfSuffering and RitualFeatheredKnife (no will): mobs hurt for 1 into the altar at their sacrificial
/// value (`true`, the sacrifice runes), or players above 30% health giving 1 health for 100 LP (`false`).
fn sacrifice(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, ritual: Ritual, max: i32) -> i32 {
    let mut knife = Knife::default();
    if ritual == Ritual::FeatheredKnife {
        let raw = state.will(host, pos, WillType::Default);
        state.refresh = Some(if raw >= 0.05 { 10 } else { 20 });
        knife = Knife {
            raw,
            incense: state.will(host, pos, WillType::Corrosive) >= 10.0,
            steadfast: state.will(host, pos, WillType::Steadfast),
            vengeful: state.will(host, pos, WillType::Vengeful),
            destructive: state.will(host, pos, WillType::Destructive),
            destructive_drain: 0.0,
            soul_fray: crate::effects::get().map(|e| e.soul_fray),
        };
    }
    let effects = sacrifice_in(host, level, pos, state, ritual, max, &mut knife);
    if ritual == Ritual::FeatheredKnife {
        // As Java's: the destructive will spent is drained as steadfast.
        drain(host, pos, WillType::Steadfast, knife.destructive_drain);
        if effects > 0 && knife.raw >= 0.05 && state.refresh != Some(20) {
            drain(host, pos, WillType::Default, 0.05);
        }
    }
    effects
}

/// The Feathered Knife's will this run.
#[derive(Default)]
struct Knife {
    raw: f64,
    incense: bool,
    steadfast: f64,
    vengeful: f64,
    destructive: f64,
    destructive_drain: f64,
    soul_fray: Option<EffectKey>,
}

fn sacrifice_in(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, ritual: Ritual, max: i32, knife: &mut Knife) -> i32 {
    let Some(altar) = find_altar(&*host, level, pos, state) else { return 0 };
    let Some(damage) = state.range("damage") else { return 0 };
    let mut effects = 0;
    for e in living_in(&*host, level, damage.aabb(pos)) {
        let living = LivingRef::new(e);
        let is_player = e.uuid(host).is_some_and(|u| host.player(u).is_some());
        let (amount, is_sacrifice) = if ritual == Ritual::WellOfSuffering {
            let kind = e.kind(&*host).and_then(|k| k.id(&*host)).map(|id| id.to_string()).unwrap_or_default();
            let mut value = crate::dagger::sacrificial_value(&kind);
            if value <= 0 || is_player || !e.is_alive(&*host).unwrap_or(false) {
                continue;
            }
            if e.hurt(host, "bloodmagic:ritual", 1.0, None, None) != Some(true) {
                continue;
            }
            if living.baby(&*host).unwrap_or(false) {
                value = (value as f32 * 0.5) as i32;
            }
            (value, true)
        } else {
            if !is_player {
                continue;
            }
            let (Some(health), Some(max_health)) = (living.health(&*host), living.max_health(&*host)) else { continue };
            let mut threshold = if knife.steadfast >= 10.0 { 0.7f32 } else { 0.3 };
            let uuid = e.uuid(host);
            if knife.vengeful >= 10.0 && uuid != state.owner {
                threshold = 0.1;
            }
            let frayed = knife.soul_fray.is_some_and(|k| living.effect(&*host, k).is_some());
            if health / max_health <= threshold || (knife.incense && frayed) {
                continue;
            }
            let (mut sacrificed, mut modifier) = (1.0f32, 1.0f64);
            if knife.incense
                && let Some(player) = uuid
            {
                let incense = crate::incense::player_incense(host, player);
                sacrificed = health - max_health * threshold;
                // PlayerSacrificeHelper.getModifier.
                modifier *= 1.0 + incense;
                crate::incense::set_player_incense(host, player, 0.0, None);
                if let Some(fray) = knife.soul_fray {
                    let _ = living.add_effect(host, &ActiveEffect::new(fray, 400, 0, false, true, true));
                }
            }
            let cost = 0.05 * f64::from(sacrificed);
            if knife.destructive >= cost {
                modifier *= 1.0 + knife.destructive * 0.2 / 100.0;
                knife.destructive -= cost;
                knife.destructive_drain += cost;
            }
            // LivingUtil.hasFullSet: self sacrifice's bonus, and the health trains it.
            if let Some(bonus) = crate::living::self_sacrifice(e.id(), f64::from(sacrificed)) {
                modifier *= bonus;
            }
            let _ = living.set_health(host, health - sacrificed);
            // (int) (sacrificialDaggerConversion * lpModifier * sacrificedHealth).
            ((crate::dagger::DAGGER_CONVERSION as f64 * modifier * f64::from(sacrificed)) as i32, false)
        };
        altar_block::with_altar(host, level, altar, |a, _| a.sacrificial_dagger_call(amount, is_sacrifice));
        effects += 1;
        if effects >= max {
            break;
        }
    }
    effects
}

/// The block entity at the ritual's `chest` range (its first position), if any.
fn chest_of(host: &dyn Host, level: LevelRef, pos: Pos, state: &MasterState) -> Option<Pos> {
    let at = *state.range("chest")?.positions(pos).first()?;
    host.block_entity(level, at).map(|_| at)
}

/// RitualZephyr: items lying in its range go into the chest above (through its bottom). Java charges only for items
/// that went in in part (a stack that went in whole costs nothing), at most 100 a tick.
fn zephyr(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, owner: u128) {
    let Some(chest) = chest_of(&*host, level, pos, state) else { return };
    if with_networks(|n| n.essence(owner)) < 1 {
        cause_nausea(host, owner);
        return;
    }
    let Some(range) = state.range("zephyrRange") else { return };
    let (min, max) = range.aabb(pos);
    let mut items = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if let Some(item) = host.item_entity(e) {
            items.push(item);
        }
        std::ops::ControlFlow::Continue(())
    });
    let mut count = 0;
    for item in items {
        if !item.entity().is_alive(&*host).unwrap_or(false) {
            continue;
        }
        let Some(stack) = item.with_stack(&*host, |s| s.project()).flatten() else { continue };
        let original = stack.count();
        let resource = ItemResource::of(&stack);
        let moved = host
            .transaction(|host, tx| {
                let Some(handler) = level.capability(host, &ITEMS, chest, Some(Direction::Down)) else { return Err(()) };
                handler.insert(host, tx, &resource, original).map_err(|_| ())
            })
            .unwrap_or(0);
        let left = original - moved.min(original);
        if left > 0 && left < original {
            count += 1;
            let _ = item.set_stack(host, resource.to_stack(left));
        }
        if left == 0 {
            let _ = item.entity().discard(host);
        }
    }
    syphon(&*host, owner, pos, count.min(100));
}

/// The food an item gives (its `minecraft:food`: nutrition, and the saturation modifier 1.20.1's FoodProperties had,
/// which 26.3 keeps as `saturation = nutrition * modifier * 2`).
fn food_of(host: &dyn Host, stack: &ItemStack) -> Option<(i32, f32)> {
    let Tag::Compound(food) = host.item_default_component(stack.item(), "minecraft:food")? else { return None };
    let nutrition = match food.get(&java("nutrition"))? {
        Tag::Int(n) => *n,
        Tag::Long(n) => *n as i32,
        Tag::Double(bits) => f64::from_bits(*bits) as i32,
        _ => return None,
    };
    let saturation = match food.get(&java("saturation")) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        Some(Tag::Int(n)) => *n as f32,
        _ => 0.0,
    };
    let modifier = if nutrition > 0 { saturation / (nutrition as f32 * 2.0) } else { 0.0 };
    Some((nutrition, modifier))
}

/// RitualFullStomach: when its stored food is gone, one food from the chest (100 LP); then each player in range is
/// fed a point at a time while their saturation stays at most 20 after it, or is below 5.
fn full_stomach(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, owner: u128) {
    let Some(chest) = chest_of(&*host, level, pos, state) else { return };
    if state.food_level <= 0 {
        let taken = host.transaction(|host, tx| {
            let Some(handler) = level.capability(host, &ITEMS, chest, None) else { return Err(()) };
            for i in 0..handler.size(host) {
                let Some(resource) = handler.resource(host, i) else { continue };
                let Some(food) = food_of(&*host, resource.as_stack()) else { continue };
                if handler.extract_at(host, tx, i, &resource, 1) == Ok(1) {
                    return Ok(food);
                }
            }
            Err(())
        });
        let Ok((nutrition, modifier)) = taken else { return };
        state.food_level = nutrition;
        state.stored_saturation = modifier;
        syphon(&*host, owner, pos, 100);
        if state.food_level <= 0 {
            return;
        }
    }
    let Some(range) = state.range("fillRange") else { return };
    let (min, max) = range.aabb(pos);
    let mut players = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        players.push(e);
        std::ops::ControlFlow::Continue(())
    });
    for e in players {
        let Some(p) = e.uuid(host).and_then(|u| host.player(u)) else { continue };
        let Some(mut sat) = p.food(&*host).map(|f| f.saturation) else { continue };
        let amount = state.stored_saturation * 1.0 * 2.0;
        while (amount + sat <= 20.0 || sat < 5.0) && state.food_level > 0 {
            let _ = p.feed(host, 1, state.stored_saturation);
            sat = p.food(&*host).map_or(20.0, |f| f.saturation);
            state.food_level -= 1;
        }
    }
}

/// RitualPlacer: the first spot in its range a block can go, filled from the first block item in the chest (50 LP).
fn placer(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, owner: u128) {
    let Some(chest) = chest_of(&*host, level, pos, state) else { return };
    let Some(range) = state.range("placerRange") else { return };
    for at in range.positions(pos) {
        let replaceable = level.block_state(&*host, at).is_some_and(|s| host.block_states().replaceable(s).unwrap_or(false));
        if !replaceable {
            continue;
        }
        let placed = host.transaction(|host, tx| {
            let Some(handler) = level.capability(host, &ITEMS, chest, None) else { return Err(()) };
            for i in 0..handler.size(host) {
                let Some(resource) = handler.resource(host, i) else { continue };
                let Some(block) = host.item_block(resource.item()) else { continue };
                let Some(state) = host.block_state_default(block) else { continue };
                if handler.extract_at(host, tx, i, &resource, 1) != Ok(1) {
                    continue;
                }
                return match level.set_block(host, at, state, BlockUpdateFlags::from_bits_retain(3)) {
                    Ok(true) => Ok(()),
                    _ => Err(()),
                };
            }
            Err(())
        });
        if placed.is_ok() {
            syphon(&*host, owner, pos, 50);
        }
        return;
    }
}

/// RitualFelling's tree parts still to cut, per master stone (Java keeps them in the ritual, not saved).
/// Something kept per master stone (by dimension and position), in memory only.
type PerStone<T> = Mutex<Option<HashMap<(String, Pos), T>>>;

static FELLING: PerStone<Vec<Pos>> = Mutex::new(None);

/// RitualFelling: logs and leaves in its range, one a tick (10 LP), their drops as a diamond axe gets them into the
/// chest (what doesn't fit drops above), stopping while the chest has no empty slot.
fn felling(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, owner: u128) {
    let chest = state.range("chest").and_then(|a| a.positions(pos).first().copied());
    let chest = chest.filter(|&c| host.block_entity(level, c).is_some());
    if let Some(c) = chest {
        // Utils.getNumberOfFreeSlots(tile, DOWN) < 1.
        let free = match level.capability(host, &ITEMS, c, Some(Direction::Down)) {
            Some(handler) => (0..handler.size(host)).filter(|&i| handler.amount(host, i) == 0).count(),
            None => 0,
        };
        if free < 1 {
            return;
        }
    }
    if with_networks(|n| n.essence(owner)) < 10 {
        cause_nausea(host, owner);
        return;
    }
    let Some(keys) = crate::keys() else { return };
    let key = (host.dimension().to_owned(), pos);
    let mut queue = FELLING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).cloned()).unwrap_or_default();
    if queue.is_empty() {
        let Some(range) = state.range("fellingRange") else { return };
        let tags = host.tags();
        for at in range.positions(pos) {
            let Some(s) = level.block_state(&*host, at) else { continue };
            if host.block_states().is_air(s).unwrap_or(true) {
                continue;
            }
            if s.is_in_tag(tags, keys.logs) == Some(true) || s.is_in_tag(tags, keys.leaves) == Some(true) {
                queue.push(at);
            }
        }
        queue.reverse();
    }
    if let (Some(c), Some(at)) = (chest, queue.pop()) {
        syphon(&*host, owner, pos, 10);
        let block = level.block_state(&*host, at);
        let axe = item_key(&*host, "minecraft:diamond_axe").and_then(|k| ItemStack::new(k, 1));
        let drops = level.block_drops(host, at, axe.as_ref(), None).ok().flatten().unwrap_or_default();
        for stack in drops {
            let resource = ItemResource::of(&stack);
            let count = stack.count();
            let moved = host
                .transaction(|host, tx| {
                    let Some(handler) = level.capability(host, &ITEMS, c, Some(Direction::Down)) else { return Err(()) };
                    handler.insert(host, tx, &resource, count).map_err(|_| ())
                })
                .unwrap_or(0);
            if moved < count
                && let Some(rest) = resource.to_stack(count - moved)
            {
                let _ = level.spawn_item(host, f64::from(at[0]) + 0.4, f64::from(at[1]) + 2.0, f64::from(at[2]) + 0.4, rest, 0);
            }
        }
        // spawnParticlesAndSound: the block's place sound (its break particles need a block-state particle the
        // server API doesn't take).
        if let Some(sound) = block.and_then(|b| host.block_states().sound(b)) {
            let mid = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
            let _ = level.play_sound(host, sound.place.as_str(), mid, SoundSource::Blocks, (sound.volume + 1.0) / 2.0, sound.pitch * 0.8, None);
        }
        if let Some(air) = host.block_state_id("minecraft:air") {
            let _ = level.set_block(host, at, air, BlockUpdateFlags::from_bits_retain(3));
        }
    }
    FELLING.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, queue);
}

/// RitualMagnetic.getRadius: by the block under the master stone.
fn magnet_radius(id: &str) -> i32 {
    match id {
        "minecraft:iron_block" => 7,
        "minecraft:gold_block" => 15,
        "minecraft:diamond_block" => 31,
        _ => 3,
    }
}

/// RitualMagnetic: an ore below (in the `c:ores` item tag) brought up into the first empty spot of its range, the
/// search going on from where it stopped, 100 blocks a run at most (50 LP an ore).
fn magnetism(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, owner: u128) {
    let Some(keys) = crate::keys() else { return };
    let Some(range) = state.range("placementRange") else { return };
    let empty = |host: &dyn Host, at: Pos| level.block_state(host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
    let Some(replacement) = range.positions(pos).into_iter().find(|&at| empty(&*host, at)) else { return };
    let below = block_id(&*host, level, offset(pos, [0, -1, 0])).unwrap_or_default();
    let radius = magnet_radius(&below);
    let min_y = level.dimension_type(&*host).map_or(-64, |d| d.min_y);
    let (mut i, mut j, mut k) = (-radius, -1, -radius);
    if let Some(last) = state.last_pos.filter(|p| *p != [0; 3]) {
        j = last[1];
        i = last[0].clamp(-radius, radius);
        k = last[2].clamp(-radius, radius);
    }
    let mut checks = 0;
    while j + pos[1] >= min_y {
        while i <= radius {
            while k <= radius {
                if checks >= 100 {
                    state.last_pos = Some([i, j, k]);
                    return;
                }
                checks += 1;
                let at = offset(pos, [i, j, k]);
                let ore = level.block_state(&*host, at).is_some_and(|s| {
                    host.block_item(s.block()).is_some_and(|item| item.is_in_tag(host.tags(), keys.ores) == Some(true))
                });
                if ore {
                    swap(host, level, at, replacement);
                    syphon(&*host, owner, pos, 50);
                    k += 1;
                    state.last_pos = Some([i, j, k]);
                    return;
                }
                k += 1;
            }
            i += 1;
            k = -radius;
        }
        j -= 1;
        i = -radius;
    }
    state.last_pos = Some([i, -1, k]);
}

/// Utils.swapLocations for blocks without a block entity: the two blocks change places.
fn swap(host: &mut dyn ServerHost, level: LevelRef, a: Pos, b: Pos) {
    let (Some(sa), Some(sb)) = (level.block_state(&*host, a), level.block_state(&*host, b)) else { return };
    let flags = BlockUpdateFlags::from_bits_retain(3);
    let _ = level.set_block(host, a, sb, flags);
    let _ = level.set_block(host, b, sa, flags);
}

/// RitualRegeneration: Regeneration I for 50 ticks on each hurt living thing in range that can take it, 100 LP a
/// player and 10 anything else. With corrosive will (0.04 each), each player missing a heart or more takes up to 1
/// health from a random non-player in `vampire`.
fn regeneration(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, owner: u128, essence: i32) {
    let (Some(range), Some(regen)) = (state.range("heal"), crate::keys().map(|k| k.regeneration)) else { return };
    let corrosive = state.will(host, pos, WillType::Corrosive);
    let mut corrosive_drain = 0.0;
    let is_player = |host: &mut dyn ServerHost, e: EntityRef| e.uuid(host).is_some_and(|u| host.player(u).is_some());
    if corrosive >= 0.04
        && let Some(vampire) = state.range("vampire")
    {
        let mut victims: Vec<EntityRef> = living_in(&*host, level, vampire.aabb(pos));
        for p in living_in(&*host, level, range.aabb(pos)) {
            if !is_player(host, p) {
                continue;
            }
            let player = LivingRef::new(p);
            let (Some(health), Some(max)) = (player.health(&*host), player.max_health(&*host)) else { continue };
            if health > max - 1.0 {
                continue;
            }
            // Collections.shuffle, then the first non-player.
            for i in (1..victims.len()).rev() {
                victims.swap(i, (next_double() * (i + 1) as f64) as usize);
            }
            let Some(&victim) = victims.iter().find(|&&v| !is_player(host, v)) else { continue };
            let target = LivingRef::new(victim);
            let before = target.health(&*host).unwrap_or(0.0);
            let _ = victim.hurt(host, "bloodmagic:sacrifice", (max - health).min(1.0), None, None);
            let taken = before - target.health(&*host).unwrap_or(before);
            if taken > 0.0 {
                corrosive_drain += 0.04;
                let _ = player.heal(host, taken);
            }
        }
    }
    let max_effects = essence / 100;
    let (mut effects, mut cost) = (0, 0);
    for e in living_in(&*host, level, range.aabb(pos)) {
        let living = LivingRef::new(e);
        let (Some(health), Some(max)) = (living.health(&*host), living.max_health(&*host)) else { continue };
        if health > max - 1.0 {
            continue;
        }
        let player = is_player(host, e);
        // canBeAffected: the game's addEffect refuses what can't take it (the undead).
        if !living.add_effect(host, &ActiveEffect::new(regen, 50, 0, false, false, false)) {
            continue;
        }
        cost += if player { 100 } else { 10 };
        effects += 1;
        if effects >= max_effects {
            break;
        }
    }
    drain(host, pos, WillType::Corrosive, corrosive_drain);
    syphon(&*host, owner, pos, cost);
}

/// RitualSpeed: every living thing in range, unless sneaking, sent the way the ritual faces, `3 + raw / 40` blocks a
/// tick (plus `corrosive / 40`) and `1.2 + raw / 200` up, its fall forgotten. Destructive will (0.05 each) makes it
/// carry only children, vengeful (0.05) only adults (and no players unless both or neither), raw (0.1) and corrosive
/// (0.05) are spent per thing sent, and steadfast (0.05) gives Soft Fall for 100 ticks. (Java takes no LP for it
/// after the activation.)
fn speed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState) {
    let Some(range) = state.range("sanicRange") else { return };
    let will = |host: &mut dyn ServerHost, t| state.will(host, pos, t);
    let mut corrosive = will(host, WillType::Corrosive);
    let mut destructive = will(host, WillType::Destructive);
    let mut raw = will(host, WillType::Default);
    let mut steadfast = will(host, WillType::Steadfast);
    let mut vengeful = will(host, WillType::Vengeful);
    let mut drained = [0.0f64; 5];
    if raw < 0.1 {
        raw = 0.0;
    }
    if corrosive < 0.05 {
        corrosive = 0.0;
    }
    let soft_fall = crate::effects::get().map(|e| e.soft_fall);
    for e in living_in(&*host, level, range.aabb(pos)) {
        if e.is_shift_key_down(&*host).unwrap_or(false) {
            continue;
        }
        let children = destructive < 0.05;
        let adults = vengeful < 0.05;
        let baby = LivingRef::new(e).baby(&*host).unwrap_or(false);
        if (baby && !children) || (!baby && !adults) {
            continue;
        }
        let is_player = e.uuid(host).is_some_and(|u| host.player(u).is_some());
        if is_player && (children ^ adults) {
            continue;
        }
        if !children {
            destructive -= 0.05;
            drained[2] += 0.05;
        }
        if !adults {
            vengeful -= 0.05;
            drained[3] += 0.05;
        }
        let up = 1.2 + raw / 200.0;
        let mut speed = 3.0 + raw / 40.0;
        if raw >= 0.1 {
            raw -= 0.1;
            drained[0] += 0.1;
        }
        if corrosive >= 0.05 {
            corrosive -= 0.05;
            drained[1] += 0.05;
            speed += corrosive / 40.0;
        }
        let _ = e.reset_fall_distance(host);
        let (x, z) = match state.facing {
            Facing::North => (0.0, -speed),
            Facing::South => (0.0, speed),
            Facing::West => (-speed, 0.0),
            Facing::East => (speed, 0.0),
        };
        if steadfast >= 0.05
            && let Some(soft) = soft_fall
        {
            let _ = LivingRef::new(e).add_effect(host, &ActiveEffect::new(soft, 100, 0, false, true, true));
            steadfast -= 0.05;
            drained[4] += 0.05;
        }
        let _ = crate::util::set_synced_delta_movement(host, e, [x, up, z]);
    }
    let types = [WillType::Default, WillType::Corrosive, WillType::Destructive, WillType::Vengeful, WillType::Steadfast];
    for (t, d) in types.into_iter().zip(drained) {
        drain(host, pos, t, d);
    }
}

/// RitualGreenGrove: each plant in its range (bone-mealable, cactus, sugar cane) gets a random tick at a 30% chance
/// (`0.3 + vengeful / 200` with vengeful will); one that changed counts a growth (20 LP) with the growth particles,
/// and spends 0.05 raw and 0.05 vengeful will when they act. Raw will runs it every 10 ticks instead of 20, and
/// destructive will widens its range. Steadfast will (0.05 each) turns dirt and grass in `hydrate` into wet farmland
/// and wets dry farmland. Java posts level event 2005, which 26.3 dropped: 1505 (the particles and bone meal's sound)
/// is posted instead. Not ported: the seeds steadfast will plants and corrosive will's Plant Leech.
fn green_grove(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, max: i32) -> i32 {
    let (Some(range), Some(keys)) = (state.range("growing"), crate::keys()) else { return 0 };
    let mut raw = state.will(host, pos, WillType::Default);
    let mut vengeful = state.will(host, pos, WillType::Vengeful);
    let mut steadfast = state.will(host, pos, WillType::Steadfast);
    let refresh = if raw > 0.0 { 10 } else { 20 };
    state.refresh = Some(refresh);
    let chance = if vengeful > 0.0 { 0.3 + vengeful / 200.0 } else { 0.3 };
    let use_raw = raw >= 0.05 && refresh != 20;
    let use_vengeful = vengeful >= 0.05 && chance != 0.3;
    let (mut raw_drain, mut vengeful_drain) = (0.0, 0.0);
    let aura = crate::aura::chunk_will(host, pos);
    let (volume, vertical, horizontal) = Ritual::GreenGrove.max_for_range("growing", &state.will_config, &aura);
    let within = range.min[1] >= -vertical
        && range.max[1] <= vertical + 1
        && (0..3).step_by(2).all(|k| range.min[k] >= -horizontal && range.max[k] <= horizontal + 1);
    let size = (0..3).map(|k| range.max[k] - range.min[k]).product::<i32>();
    if !within || (volume != 0 && size > volume) {
        return 0;
    }
    let mut growths = 0;
    for at in range.positions(pos) {
        if let Some(before) = level.block_state(&*host, at) {
            let tags = host.tags();
            let plant = matches!(host.block_states().block_class(before, BlockClass::Bonemealable), Ok(Some(true)))
                || before.is_in_tag(tags, keys.cactus) == Some(true)
                || before.is_in_tag(tags, keys.sugar_cane) == Some(true);
            if plant && next_double() < chance {
                let _ = level.block_random_tick(host, at);
                if level.block_state(&*host, at) != Some(before) {
                    let _ = level.level_event(host, 1505, at, 0);
                    growths += 1;
                    if use_raw {
                        raw -= 0.05;
                        raw_drain += 0.05;
                    }
                    if use_vengeful {
                        vengeful -= 0.05;
                        vengeful_drain += 0.05;
                    }
                }
            }
        }
        if growths >= max || (use_raw && raw < 0.05) || (use_vengeful && vengeful < 0.05) {
            break;
        }
    }
    drain(host, pos, WillType::Default, raw_drain);
    drain(host, pos, WillType::Vengeful, vengeful_drain);
    let mut steadfast_drain = 0.0;
    if steadfast > 0.05
        && let (Some(hydrate), Some(wet)) = (state.range("hydrate"), host.block_state_id("minecraft:farmland[moisture=7]"))
    {
        for at in hydrate.positions(pos) {
            if steadfast < 0.05 {
                break;
            }
            let Some(id) = block_id(&*host, level, at) else { continue };
            let dry = match id.as_str() {
                "minecraft:dirt" | "minecraft:grass_block" => true,
                "minecraft:farmland" => level.block_state(&*host, at) != Some(wet),
                _ => false,
            };
            if dry && matches!(level.set_block(host, at, wet, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
                steadfast -= 0.05;
                steadfast_drain += 0.05;
            }
        }
    }
    drain(host, pos, WillType::Steadfast, steadfast_drain);
    growths
}

/// RitualLava.performRitual. Lava in each spot of its range that is air or flowing liquid, at `max(500 - raw, 0)` LP
/// each while the network has it, `min(1, raw / 500)` raw will each; nothing when the range is beyond what the
/// will allows. With raw will, 1000 of lava into the tank in `lavaTank`. Vengeful will (1 each) gives the mobs in
/// `fireFuse` Fire Fuse for 100 ticks; steadfast (0.5 each) gives the players in `fireResist` Fire Resistance for
/// 100 ticks when they have none (or under 2 ticks of it). Java's corrosive part asks for dead entities, so it never
/// acts; it isn't ported.
fn lava(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, mut essence: i32) -> i32 {
    let (Some(range), Some(lava), Some(owner)) = (state.range("lavaRange"), host.block_state_id("minecraft:lava"), state.owner) else { return 0 };
    let mut raw = state.will(host, pos, WillType::Default);
    let mut raw_drained = 0.0;
    let mut lp_drain = 0;
    let aura = crate::aura::chunk_will(host, pos);
    let (volume, vertical, horizontal) = Ritual::Lava.max_for_range("lavaRange", &state.will_config, &aura);
    let within = range.min[1] >= -vertical
        && range.max[1] <= vertical + 1
        && (0..3).step_by(2).all(|k| range.min[k] >= -horizontal && range.max[k] <= horizontal + 1);
    let size = (0..3).map(|k| range.max[k] - range.min[k]).product::<i32>();
    if !within || (volume != 0 && size > volume) {
        return 0;
    }
    for at in range.positions(pos) {
        let Some(here) = level.block_state(&*host, at) else { continue };
        let air = host.block_states().is_air(here).unwrap_or(false);
        // Utils.isFlowingLiquid: a liquid's own block holding a flowing fluid.
        let flowing = here.fluid_state(&host.block_states()).is_some_and(|f| {
            !f.is_empty() && !f.is_source() && host.fluid_states().legacy_block(f) == Some(here)
        });
        if !(air || flowing) {
            continue;
        }
        let cost = ((500.0 - raw) as i32).max(0);
        if essence < cost {
            break;
        }
        if matches!(level.set_block(host, at, lava, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
            essence -= cost;
            lp_drain += cost;
            if raw > 0.0 {
                let d = (raw / 500.0).min(1.0);
                raw -= d;
                raw_drained += d;
            }
        }
    }
    let cost = ((raw / 500.0).min(1.0), ((500.0 - raw) as i32).max(0));
    let (drained, lp) = fill_will_tank(host, level, pos, state, "lavaTank", "minecraft:lava", cost, &mut raw, &mut essence);
    raw_drained += drained;
    lp_drain += lp;
    let effects = crate::effects::get();
    let mut vengeful = state.will(host, pos, WillType::Vengeful);
    if vengeful >= 1.0
        && let (Some(area), Some(effects)) = (state.range("fireFuse"), effects)
    {
        let mut drained = 0.0;
        for e in living_in(&*host, level, area.aabb(pos)) {
            if vengeful < 1.0 {
                break;
            }
            let is_player = e.uuid(host).is_some_and(|u| host.player(u).is_some());
            let living = LivingRef::new(e);
            if is_player || living.effect(&*host, effects.fire_fuse).is_some() {
                continue;
            }
            let _ = living.add_effect(host, &ActiveEffect::new(effects.fire_fuse, 100, 0, false, true, true));
            drained += 1.0;
            vengeful -= 1.0;
        }
        drain(host, pos, WillType::Vengeful, drained);
    }
    let mut steadfast = state.will(host, pos, WillType::Steadfast);
    if steadfast >= 0.5
        && let (Some(area), Some(resist)) = (state.range("fireResist"), crate::keys().map(|k| k.fire_resistance))
    {
        let mut drained = 0.0;
        for e in living_in(&*host, level, area.aabb(pos)) {
            if steadfast < 0.5 {
                break;
            }
            if !e.uuid(host).is_some_and(|u| host.player(u).is_some()) {
                continue;
            }
            let living = LivingRef::new(e);
            if living.effect(&*host, resist).is_none_or(|a| a.duration < 2) {
                let _ = living.add_effect(host, &ActiveEffect::new(resist, 100, 0, false, true, true));
                drained += 0.5;
                steadfast -= 0.5;
            }
        }
        drain(host, pos, WillType::Steadfast, drained);
    }
    drain(host, pos, WillType::Default, raw_drained);
    syphon(&*host, owner, pos, lp_drain);
    0
}

/// HarvestHandlerPlantable's crops (HarvestRegistry.registerStandardCrop: the vanilla ones; the Tau crops come with
/// their milestone) at their full age.
const RIPE_CROPS: [&str; 4] = ["minecraft:wheat[age=7]", "minecraft:carrots[age=7]", "minecraft:potatoes[age=7]", "minecraft:beetroots[age=3]"];
/// HarvestHandlerTall's crops (registerTallCrop): the bottom block, cut above it.
const TALL_CROPS: [&str; 3] = ["minecraft:sugar_cane[age=0]", "minecraft:cactus[age=0]", "minecraft:bamboo[age=1,leaves=none,stage=0]"];
/// HarvestHandlerGrowingPlant: the heads of the growing plants, which way they grow, and their bodies.
const GROWING_PLANTS: [(&str, i32, &str); 4] = [
    ("minecraft:kelp", 1, "minecraft:kelp_plant"),
    ("minecraft:twisting_vines", 1, "minecraft:twisting_vines_plant"),
    ("minecraft:weeping_vines", -1, "minecraft:weeping_vines_plant"),
    ("minecraft:cave_vines", -1, "minecraft:cave_vines_plant"),
];
const BODIES: [&str; 4] = ["minecraft:kelp_plant", "minecraft:twisting_vines_plant", "minecraft:weeping_vines_plant", "minecraft:cave_vines_plant"];

fn tool(host: &dyn Host, id: &str) -> Option<ItemStack> {
    item_key(host, id).and_then(|k| ItemStack::new(k, 1))
}

fn drops_at(host: &mut dyn ServerHost, level: LevelRef, at: Pos, tool_id: &str) -> Vec<ItemStack> {
    let t = tool(&*host, tool_id);
    level.block_drops(host, at, t.as_ref(), None).ok().flatten().unwrap_or_default()
}

/// BlockProtectionHelper.tryBreakBlockNoDrops: the block gone, with its break sound.
fn break_no_drops(host: &mut dyn ServerHost, level: LevelRef, at: Pos) -> bool {
    let (Some(air), Some(here)) = (host.block_state_id("minecraft:air"), level.block_state(&*host, at)) else { return false };
    if !matches!(level.set_block(host, at, air, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
        return false;
    }
    if let Some(sound) = host.block_states().sound(here) {
        let mid = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
        let _ = level.play_sound(host, sound.break_sound.as_str(), mid, SoundSource::Blocks, (sound.volume + 1.0) / 2.0, sound.pitch * 0.8, None);
    }
    true
}

/// The replanting harvest (HarvestHandlerPlantable, HarvestHandlerNetherWart): a hoe's drops, one seed (the crop's
/// own item) kept back for the crop set young again.
fn replant(host: &mut dyn ServerHost, level: LevelRef, at: Pos, state: BlockState, drops: &mut Vec<ItemStack>) -> bool {
    let mut found = drops_at(host, level, at, "minecraft:diamond_hoe");
    let crop = state.block();
    let Some(seed) = found.iter().position(|s| host.item_block(s.item()) == Some(crop)) else { return false };
    let seed_stack = &mut found[seed];
    if seed_stack.count() > 1 {
        let _ = seed_stack.set_count(seed_stack.count() - 1);
    } else {
        found.remove(seed);
    }
    let Some(young) = host.block_state_default(crop) else { return false };
    if !matches!(level.set_block(host, at, young, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
        return false;
    }
    drops.extend(found);
    true
}

/// HarvestRegistry's handlers in their order: the first that takes a block harvests it.
fn harvest_block(host: &mut dyn ServerHost, level: LevelRef, at: Pos) -> bool {
    let Some(state) = level.block_state(&*host, at) else { return false };
    let name = host.block_state_string(state).unwrap_or_default();
    let id = name.split('[').next().unwrap_or_default().to_owned();
    let mut drops = Vec::new();
    let done = if RIPE_CROPS.contains(&name.as_str()) {
        replant(host, level, at, state, &mut drops)
    } else if TALL_CROPS.contains(&name.as_str()) {
        let up = offset(at, [0, 1, 0]);
        if level.block_state(&*host, up).is_some_and(|s| s.block() == state.block()) && break_no_drops(host, level, up) {
            drops = drops_at(host, level, at, "minecraft:diamond_hoe");
            true
        } else {
            false
        }
    } else if id == "minecraft:attached_pumpkin_stem" || id == "minecraft:attached_melon_stem" {
        let facing = level.block_property(&*host, at, "facing");
        let step = match facing {
            Some("north") => Some([0, 0, -1]),
            Some("south") => Some([0, 0, 1]),
            Some("west") => Some([-1, 0, 0]),
            Some("east") => Some([1, 0, 0]),
            _ => None,
        };
        let fruit = if id == "minecraft:attached_pumpkin_stem" { "minecraft:pumpkin" } else { "minecraft:melon" };
        match step {
            Some(step) => {
                let crop_at = offset(at, step);
                let ripe = host.block_state_id(fruit).is_some_and(|f| level.block_state(&*host, crop_at) == Some(f));
                if ripe {
                    let found = drops_at(host, level, crop_at, "minecraft:diamond_hoe");
                    if break_no_drops(host, level, crop_at) {
                        drops = found;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            None => false,
        }
    } else if id == "minecraft:sweet_berry_bush" && level.block_property(&*host, at, "age").and_then(|a| a.parse::<i32>().ok()).unwrap_or(0) >= 3 {
        // HarvestHandlerBerryBush: back to age 1, two or three berries popped out.
        if !matches!(level.set_block_property(host, at, "age", "1", BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
            return false;
        }
        if let Some(berries) = item_key(&*host, "minecraft:sweet_berries").and_then(|k| ItemStack::new(k, 2 + next_int(2) as u32)) {
            let _ = level.pop_resource(host, at, berries);
        }
        let mid = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
        let _ = level.play_sound(host, "minecraft:block.sweet_berry_bush.pick_berries", mid, SoundSource::Blocks, 1.0, 0.8 + next_float() * 0.4, None);
        true
    } else if id == "minecraft:nether_wart" && level.block_property(&*host, at, "age").and_then(|a| a.parse::<i32>().ok()).unwrap_or(0) >= 3 {
        replant(host, level, at, state, &mut drops)
    } else if let Some(&(_, dir, _)) = GROWING_PLANTS.iter().find(|(h, _, _)| *h == id) {
        let behind = offset(at, [0, -dir, 0]);
        let body = block_id(&*host, level, behind).is_some_and(|b| BODIES.contains(&b.as_str()));
        if body {
            let found = drops_at(host, level, at, "minecraft:diamond_hoe");
            if break_no_drops(host, level, at) {
                drops = found;
                true
            } else {
                false
            }
        } else {
            false
        }
    } else if id == "minecraft:vine" && block_id(&*host, level, offset(at, [0, 1, 0])).as_deref() == Some("minecraft:vine") {
        let found = drops_at(host, level, at, "minecraft:shears");
        if break_no_drops(host, level, at) {
            drops = found;
            true
        } else {
            false
        }
    } else {
        false
    };
    // Containers.dropItemStack at the crop.
    for stack in drops {
        drop_stack(host, level, at, stack);
    }
    done
}

/// RitualHarvest: every ripe crop in its range harvested (20 LP each), the drops left at the crops; the range is
/// walked x, then z, then y (AreaDescriptor.Rectangle's iterator).
fn harvest(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState) -> i32 {
    let Some(range) = state.range("harvestRange") else { return 0 };
    let mut harvested = 0;
    for y in range.min[1]..range.max[1] {
        for z in range.min[2]..range.max[2] {
            for x in range.min[0]..range.max[0] {
                if harvest_block(host, level, offset(pos, [x, y, z])) {
                    harvested += 1;
                }
            }
        }
    }
    harvested
}

/// RitualSphereCreate.checkIfEllipsoid.
pub fn in_ellipsoid(r: [f64; 3], off: [f64; 3]) -> bool {
    let k = 0.5f32 as f64;
    (0..3).map(|a| off[a] * off[a] / ((r[a] + k) * (r[a] + k))).sum::<f64>() <= 1.0
}

/// RitualEllipsoid.checkIfEllipsoidShell: inside, with a neighbour outside on some axis.
pub fn on_shell(r: [f64; 3], off: [f64; 3]) -> bool {
    if !in_ellipsoid(r, off) {
        return false;
    }
    let both = |a: usize| {
        let (mut plus, mut minus) = (off, off);
        plus[a] += 1.0;
        minus[a] -= 1.0;
        in_ellipsoid(r, plus) && in_ellipsoid(r, minus)
    };
    !(both(0) && both(1) && both(2))
}

/// The spheroid range as RitualEllipsoid/RitualSphereCreate read it: how far it reaches below and above the stone
/// on each axis (minX, maxX, minY, maxY, minZ, maxZ).
fn reach(area: Area) -> [i32; 6] {
    [-area.min[0], area.max[0] - 1, -area.min[1], area.max[1] - 1, -area.min[2], area.max[2] - 1]
}

/// RitualEllipsoid's place in its walk (currentPos: not saved in Java).
static ELLIPSOIDS: Mutex<Option<HashMap<(String, Pos), Pos>>> = Mutex::new(None);

/// RitualEllipsoid: the shell of the ellipsoid its range makes, built a block a tick from the first block item in the
/// chest above (10 LP a block), walking at most 100 spots a tick and one layer a run.
fn ellipsoid(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, owner: u128) {
    let (Some(range), Some(chest)) = (state.range("spheroidRange"), state.range("chest").and_then(|a| a.positions(pos).first().copied())) else { return };
    if host.block_entity(level, chest).is_none() {
        return;
    }
    // The first block item in the chest (through its bottom).
    let block = level.capability(host, &ITEMS, chest, Some(Direction::Down)).and_then(|handler| {
        (0..handler.size(host)).find_map(|i| handler.resource(host, i).filter(|r| host.item_block(r.item()).is_some()).map(|r| (i, r)))
    });
    let Some((slot, resource)) = block else { return };
    let [min_x, max_x, min_y, max_y, min_z, max_z] = reach(range);
    let r = [max_x.max(min_x) as f64, max_y.max(min_y) as f64, max_z.max(min_z) as f64];
    let key = (host.dimension().to_owned(), pos);
    let saved = ELLIPSOIDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).copied());
    // Java starts j (the y) at -minX.
    let (mut j, mut i, mut k) = (-min_x, -min_y, -min_z);
    if let Some(c) = saved {
        j = c[1];
        i = c[0].clamp(-min_x, r[0] as i32);
        k = c[2].clamp(-min_z, r[2] as i32);
    }
    let store = |c: Pos| {
        ELLIPSOIDS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key.clone(), c);
    };
    let mut checks = 0;
    if j <= max_y {
        while i <= max_x {
            while k <= max_z {
                checks += 1;
                if checks >= 100 {
                    store([i, j, k]);
                    return;
                }
                if on_shell(r, [f64::from(i), f64::from(j), f64::from(k)]) {
                    let at = offset(pos, [i, j, k]);
                    let empty = level.block_state(&*host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
                    let place = host.item_block(resource.item()).and_then(|b| host.block_state_default(b));
                    if !empty || place.is_none() {
                        k += 1;
                        continue;
                    }
                    let placed = host.transaction(|host, tx| {
                        let Some(handler) = level.capability(host, &ITEMS, chest, Some(Direction::Down)) else { return Err(()) };
                        if handler.extract_at(host, tx, slot, &resource, 1) != Ok(1) {
                            return Err(());
                        }
                        match level.set_block(host, at, place.expect("checked"), BlockUpdateFlags::from_bits_retain(3)) {
                            Ok(true) => Ok(()),
                            _ => Err(()),
                        }
                    });
                    if placed.is_err() {
                        k += 1;
                        continue;
                    }
                    syphon(&*host, owner, pos, 10);
                    k += 1;
                    store([i, j, k]);
                    return;
                }
                k += 1;
            }
            i += 1;
            k = -min_z;
        }
        j += 1;
        i = -min_x;
        store([i, j, k]);
        return;
    }
    store([i, -min_y, k]);
}

/// RitualSphereCreate: the ball of ground its range makes (below the stone) swapped, a block a tick (10 LP), with
/// the same space as far above it; once done the ritual stops. (Blocks change places by state; their block entities
/// stay behind.)
fn sphere(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, owner: u128) {
    let Some(range) = state.range("spheroidRange") else { return };
    let [min_x, max_x, min_y, max_y, min_z, max_z] = reach(range);
    // Integer halves, as Java's `(maxX + -minX) / 2`.
    let center = [f64::from((max_x - min_x) / 2), f64::from((max_y - min_y) / 2), f64::from((max_z - min_z) / 2)];
    let lift = (-center[1] * 2.0) as i32;
    let r = [f64::from(max_x + min_x) / 2.0, f64::from(max_y + min_y) / 2.0, f64::from(max_z + min_z) / 2.0];
    let (mut j, mut i, mut k) = (-min_y, -min_x, -min_z);
    if let Some(c) = state.last_pos {
        (i, j, k) = (c[0], c[1], c[2]);
    }
    let mut checks = 0;
    if j <= max_y {
        while i <= max_x {
            while k <= max_z {
                checks += 1;
                if checks >= 100 {
                    state.last_pos = Some([i, j, k]);
                    return;
                }
                if in_ellipsoid(r, [f64::from(i) - center[0], f64::from(j) - center[1], f64::from(k) - center[2]]) {
                    let at = offset(pos, [i, j, k]);
                    let empty = level.block_state(&*host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
                    if empty {
                        k += 1;
                        continue;
                    }
                    swap(host, level, at, offset(at, [0, lift, 0]));
                    syphon(&*host, owner, pos, 10);
                    k += 1;
                    state.last_pos = Some([i, j, k]);
                    return;
                }
                k += 1;
            }
            i += 1;
            k = -min_z;
        }
        j += 1;
        i = -min_x;
        state.last_pos = Some([i, j, k]);
        return;
    }
    // masterRitualStone.setActive(false).
    state.active = false;
}

/// AgeableMob.ageUp(5): five seconds (100 ticks) older, a baby's age stopping at 0 (grown).
pub fn aged_up(age: i32) -> i32 {
    (age + 5 * 20).min(0)
}

/// RitualAnimalGrowth: the baby animals in range grow five seconds a run (2 LP each). An animal is read from its
/// saved data (`Age`, and `InLove`, which only Animal saves) and changed through it, as /data merge entity. Raw will
/// runs it faster (`max(20 - raw / 10, 1)` ticks, 0.05 a run that did something); vengeful will (0.02 each) takes
/// `10 + vengeful / 5` ticks off an adult's breeding wait; on a ready adult, destructive will (1 each) gives the
/// Sacrificial Lamb for a minute, and steadfast will (0.1 each) feeds it from the chest (its species' food tag) to
/// put it in love.
fn animal_growth(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, max: i32) -> i32 {
    let Some(range) = state.range("growing") else { return 0 };
    let mut raw = state.will(host, pos, WillType::Default);
    let mut vengeful = state.will(host, pos, WillType::Vengeful);
    let mut steadfast = state.will(host, pos, WillType::Steadfast);
    let mut destructive = state.will(host, pos, WillType::Destructive);
    let refresh = if raw >= 0.05 { ((20.0 - raw / 10.0) as i32).max(1) } else { 20 };
    state.refresh = Some(refresh);
    let use_raw = raw >= 0.05 && refresh != 20;
    let chest = chest_of(&*host, level, pos, state);
    let (mut shorten, mut breed, mut kamikaze) = (vengeful >= 0.02, steadfast >= 0.1 && chest.is_some(), destructive >= 1.0);
    let (mut v_drain, mut s_drain, mut d_drain) = (0.0, 0.0, 0.0);
    let (min, max_corner) = range.aabb(pos);
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max_corner, &mut |e| {
        found.push(e);
        std::ops::ControlFlow::Continue(())
    });
    let lamb = crate::effects::get().map(|e| e.lamb);
    let (mut growths, mut acted) = (0, false);
    for e in found {
        let Some(nbt) = e.nbt(host) else { continue };
        if !nbt.contains_key(&java("InLove")) || !nbt.contains_key(&java("Age")) {
            continue;
        }
        let age = get_i(&nbt, "Age");
        let mut patch = Compound::new();
        if age < 0 {
            set_i(&mut patch, "Age", aged_up(age));
            if e.merge_nbt(host, patch) {
                growths += 1;
                acted = true;
            }
        } else if age > 0 {
            if shorten {
                if vengeful >= 0.02 {
                    set_i(&mut patch, "Age", (age - (10.0 + vengeful / 5.0) as i32).max(0));
                    let _ = e.merge_nbt(host, patch);
                    v_drain += 0.02;
                    vengeful -= 0.02;
                    acted = true;
                } else {
                    shorten = false;
                }
            }
        } else {
            if kamikaze {
                if destructive >= 1.0 {
                    let living = LivingRef::new(e);
                    if let Some(lamb) = lamb
                        && living.effect(&*host, lamb).is_none()
                    {
                        let _ = living.add_effect(host, &ActiveEffect::new(lamb, 1200, 0, false, true, true));
                        d_drain += 1.0;
                        destructive -= 1.0;
                        acted = true;
                    }
                } else {
                    kamikaze = false;
                }
            }
            if breed {
                if steadfast >= 0.1 {
                    if get_i(&nbt, "InLove") <= 0
                        && let Some(chest) = chest
                        && feed_from(host, level, chest, e)
                    {
                        let mut love = Compound::new();
                        set_i(&mut love, "InLove", 600);
                        let _ = e.merge_nbt(host, love);
                        s_drain += 0.1;
                        steadfast -= 0.1;
                        acted = true;
                    }
                } else {
                    breed = false;
                }
            }
        }
        if growths >= max {
            break;
        }
    }
    if acted && use_raw {
        drain(host, pos, WillType::Default, 0.05);
    }
    drain(host, pos, WillType::Vengeful, v_drain);
    drain(host, pos, WillType::Steadfast, s_drain);
    drain(host, pos, WillType::Destructive, d_drain);
    let _ = &mut raw;
    growths
}

/// Animal.isFood by the species' vanilla food tag (`minecraft:<species>_food`), then one taken from the chest.
fn feed_from(host: &mut dyn ServerHost, level: LevelRef, chest: Pos, animal: EntityRef) -> bool {
    let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|id| id.to_string()) else { return false };
    let Some(tag) = food_tag(&kind) else { return false };
    host.transaction(|host, tx| {
        let Some(handler) = level.capability(host, &ITEMS, chest, None) else { return Err(()) };
        for i in 0..handler.size(host) {
            let Some(resource) = handler.resource(host, i) else { continue };
            if resource.item().is_in_tag(host.tags(), tag) != Some(true) {
                continue;
            }
            if handler.extract_at(host, tx, i, &resource, 1) == Ok(1) {
                return Ok(());
            }
        }
        Err(())
    })
    .is_ok()
}

/// The breedable vanilla animals' food tags.
const FOOD_TAGS: [(&str, &str); 22] = [
    ("minecraft:cow", "minecraft:cow_food"),
    ("minecraft:mooshroom", "minecraft:cow_food"),
    ("minecraft:sheep", "minecraft:sheep_food"),
    ("minecraft:pig", "minecraft:pig_food"),
    ("minecraft:chicken", "minecraft:chicken_food"),
    ("minecraft:goat", "minecraft:goat_food"),
    ("minecraft:rabbit", "minecraft:rabbit_food"),
    ("minecraft:horse", "minecraft:horse_food"),
    ("minecraft:donkey", "minecraft:horse_food"),
    ("minecraft:llama", "minecraft:llama_food"),
    ("minecraft:trader_llama", "minecraft:llama_food"),
    ("minecraft:cat", "minecraft:cat_food"),
    ("minecraft:ocelot", "minecraft:ocelot_food"),
    ("minecraft:wolf", "minecraft:wolf_food"),
    ("minecraft:fox", "minecraft:fox_food"),
    ("minecraft:bee", "minecraft:bee_food"),
    ("minecraft:turtle", "minecraft:turtle_food"),
    ("minecraft:panda", "minecraft:panda_food"),
    ("minecraft:axolotl", "minecraft:axolotl_food"),
    ("minecraft:armadillo", "minecraft:armadillo_food"),
    ("minecraft:camel", "minecraft:camel_food"),
    ("minecraft:sniffer", "minecraft:sniffer_food"),
];

static FOOD_KEYS: std::sync::OnceLock<Vec<(&'static str, TagKey<ItemKey>)>> = std::sync::OnceLock::new();

pub fn register_tags(r: &mut dyn Registrar) {
    let _ = FOOD_KEYS.set(FOOD_TAGS.iter().map(|&(kind, tag)| (kind, r.tag_key(tag).typed::<ItemKey>())).collect());
    let _ = GEODE_TAGS.set((r.tag_key(GEODE_HARVESTABLE).typed::<BlockKey>(), r.tag_key(GEODE_ACCELERATABLE).typed::<BlockKey>()));
}

fn food_tag(kind: &str) -> Option<TagKey<ItemKey>> {
    FOOD_KEYS.get()?.iter().find(|(k, _)| *k == kind).map(|(_, t)| *t)
}

/// RitualJumping: the living in its range, unless sneaking, thrown up at 0.3 a block of its power range, their fall
/// forgotten.
fn jumping(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, max: i32) -> i32 {
    let (Some(range), Some(power)) = (state.range("jumpRange"), state.range("jumpPower")) else { return 0 };
    let up = f64::from(power.height()) * 0.3;
    let mut effects = 0;
    for e in living_in(&*host, level, range.aabb(pos)) {
        if effects >= max {
            break;
        }
        let _ = e.reset_fall_distance(host);
        if e.is_shift_key_down(&*host).unwrap_or(false) {
            continue;
        }
        let v = e.delta_movement(&*host).unwrap_or([0.0; 3]);
        effects += 1;
        let _ = crate::util::set_synced_delta_movement(host, e, [v[0], up, v[2]]);
    }
    effects
}

// ---- Condor, Grounding, the crystal rituals, Yawning Void, Crushing and Geode.

/// The will types whose `.info` lines the Ritual Tinkerer shows after a ritual's own (provideInformationOfRitualToPlayer).
const WILL_INFO: [&str; 5] = ["default", "corrosive", "steadfast", "destructive", "vengeful"];
const VOID_INFO: [&str; 3] = ["default", "corrosive", "steadfast"];

fn info_types(ritual: Ritual) -> &'static [&'static str] {
    match ritual {
        Ritual::AnimalGrowth
        | Ritual::FeatheredKnife
        | Ritual::GreenGrove
        | Ritual::Lava
        | Ritual::Speed
        | Ritual::Grounding
        | Ritual::Crushing
        | Ritual::Geode => &WILL_INFO,
        Ritual::YawningVoid => &VOID_INFO,
        _ => &[],
    }
}

/// BloodMagicPotions' effects these rituals give, by id (looked up when used: they must be registered).
const FLIGHT: &str = "bloodmagic:flight";
const SUSPENDED: &str = "bloodmagic:suspended";
const GROUNDED: &str = "bloodmagic:grounded";
const GRAVITY: &str = "bloodmagic:gravity";
const HEAVY_HEART: &str = "bloodmagic:heavy_heart";

/// RitualGeode's ConfigManager defaults.
const GEODE_ACTIVATION: i32 = 50_000;
const GEODE_REFRESH: i32 = 50;
/// min_raw_will, min_corrosive_will, min_destructive_will, min_steadfast_will and min_vengeful_will.
const GEODE_MIN_WILL: f64 = 50.0;
const GEODE_SILK: f64 = 1.0;
const GEODE_FORTUNE: f64 = 1.0;
const GEODE_GROWTH: f64 = 0.5;
const GEODE_STORE: f64 = 1.0;
const GEODE_HARM: f64 = 0.125;
const GEODE_HURT: f32 = 2.0;
const GEODE_MAX_BLOCKS: i32 = 7;
const GEODE_MAX_HARMED: i32 = 8;
/// BloodMagicTags.Blocks.GEODE_HARVESTABLE and GEODE_ACCELERATABLE.
pub const GEODE_HARVESTABLE: &str = "bloodmagic:geode_harvestable";
pub const GEODE_ACCELERATABLE: &str = "bloodmagic:geode_acceleratable";

static GEODE_TAGS: std::sync::OnceLock<(TagKey<BlockKey>, TagKey<BlockKey>)> = std::sync::OnceLock::new();

/// The crystal catalysts (ItemCrystalCatalyst, BloodMagicItems) and their will type.
const CATALYSTS: [(&str, WillType); 5] = [
    ("bloodmagic:rawcatalyst", WillType::Default),
    ("bloodmagic:corrosivecatalyst", WillType::Corrosive),
    ("bloodmagic:destructivecatalyst", WillType::Destructive),
    ("bloodmagic:steadfastcatalyst", WillType::Steadfast),
    ("bloodmagic:vengefulcatalyst", WillType::Vengeful),
];
/// Every catalyst's injected will, speed modifier, conversion rate and most injected will.
const CATALYST: (f64, f64, f64, f64) = (200.0, 10.0, 25.0, 400.0);

fn is_player(host: &mut dyn ServerHost, e: EntityRef) -> bool {
    e.uuid(host).is_some_and(|u| host.player(u).is_some())
}

/// Collections.shuffle.
fn shuffle<T>(v: &mut [T]) {
    for i in (1..v.len()).rev() {
        v.swap(i, (next_double() * (i + 1) as f64) as usize);
    }
}

/// Utils.getNumberOfFreeSlots: the empty slots of the inventory at `at` through `side` (none without one).
fn free_slots(host: &mut dyn ServerHost, level: LevelRef, at: Pos, side: Option<Direction>) -> usize {
    match level.capability(host, &ITEMS, at, side) {
        Some(handler) => (0..handler.size(host)).filter(|&i| handler.amount(host, i) == 0).count(),
        None => 0,
    }
}

/// Utils.insertStackIntoTile: the stack into the inventory at `at` through `side`, and what didn't fit.
fn insert_into(host: &mut dyn ServerHost, level: LevelRef, at: Pos, stack: ItemStack, side: Option<Direction>) -> Option<ItemStack> {
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let moved = host
        .transaction(|host, tx| {
            let Some(handler) = level.capability(host, &ITEMS, at, side) else { return Err(()) };
            handler.insert(host, tx, &resource, count).map_err(|_| ())
        })
        .unwrap_or(0);
    if moved >= count { None } else { resource.to_stack(count - moved) }
}

/// Utils.spawnStackAtBlock(world, at, UP, stack): an item in the middle of the block above, moving up at 0.15.
fn spawn_above(host: &mut dyn ServerHost, level: LevelRef, at: Pos, stack: ItemStack) {
    let [x, y, z] = at.map(f64::from);
    let _ = level.spawn_item_with_motion(host, x + 0.5, y + 1.5, z + 0.5, stack, [0.0, 0.15, 0.0], 0);
}

/// Containers.dropItemStack at the block: somewhere in its lower three quarters.
fn drop_stack(host: &mut dyn ServerHost, level: LevelRef, at: Pos, stack: ItemStack) {
    let x = f64::from(at[0]) + next_double() * 0.75 + 0.125;
    let y = f64::from(at[1]) + next_double() * 0.75;
    let z = f64::from(at[2]) + next_double() * 0.75 + 0.125;
    let _ = level.spawn_item(host, x, y, z, stack, 0);
}

/// A tool with one enchantment (ItemStack.enchant), none at level 0.
fn enchanted_tool(host: &dyn Host, id: &str, enchantment: &str, lvl: i32) -> Option<ItemStack> {
    let mut stack = tool(host, id)?;
    if lvl > 0 {
        let mut levels = Compound::new();
        set_i(&mut levels, enchantment, lvl);
        let mut patch = Compound::new();
        patch.insert(java("minecraft:enchantments"), Tag::Compound(levels));
        stack.set_components(patch).ok()?;
    }
    Some(stack)
}

/// A demon crystal cluster at `at` (TileDemonCrystal): its will type and crystal count (`age + 1`).
fn cluster_at(host: &dyn Host, level: LevelRef, at: Pos) -> Option<(WillType, i32)> {
    let t = crate::crystal::cluster_of_id(&block_id(host, level, at)?)?;
    host.block_entity(level, at)?;
    let age: i32 = level.block_property(host, at, "age")?.parse().ok()?;
    Some((t, age + 1))
}

/// TileDemonCrystal.setCrystalCount.
fn set_crystals(host: &mut dyn ServerHost, level: LevelRef, at: Pos, count: i32) -> bool {
    let age = (count - 1).clamp(0, 6).to_string();
    matches!(level.set_block_property(host, at, "age", &age, BlockUpdateFlags::from_bits_retain(3)), Ok(true))
}

fn cluster_block(t: WillType) -> &'static str {
    crate::crystal::CLUSTERS.iter().find(|c| c.1 == t).map_or(crate::crystal::CLUSTERS[0].0, |c| c.0)
}

fn crystal_item(t: WillType) -> &'static str {
    crate::crystal::CLUSTERS.iter().find(|c| c.1 == t).map_or(crate::crystal::CLUSTERS[0].2, |c| c.2)
}

/// RitualCondor: Flight for 20 ticks (ambient, hidden) on each player in range, while the network holds 5 LP a
/// player (else Nausea on the owner). Java zeroes its count before the syphon, so it takes no LP after the
/// activation; kept.
fn condor(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, owner: u128) {
    let Some(range) = state.range("flightRange") else { return };
    let (min, max) = range.aabb(pos);
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        found.push(e);
        std::ops::ControlFlow::Continue(())
    });
    let players: Vec<EntityRef> = found.into_iter().filter(|&e| is_player(host, e)).collect();
    let essence = with_networks(|n| n.essence(owner));
    if essence < refresh_cost(Ritual::Condor, state) * players.len() as i32 {
        cause_nausea(host, owner);
        return;
    }
    let Some(flight) = host.effect_key(FLIGHT) else { return };
    for e in players {
        let _ = LivingRef::new(e).add_effect(host, &ActiveEffect::new(flight, 20, 0, true, false, false));
    }
}

/// RitualCrystalHarvest: the first cluster in range (walked x, z, then y) with more than one crystal drops one
/// (dropSingleCrystal), 50 LP.
fn crystal_harvest(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState) -> i32 {
    let Some(range) = state.range("crystal") else { return 0 };
    for at in range.walk(pos) {
        let Some((t, count)) = cluster_at(&*host, level, at) else { continue };
        if drop_single_crystal(host, level, at, t, count) {
            // maxEffects is 1.
            return 1;
        }
    }
    0
}

/// TileDemonCrystal.dropSingleCrystal: one crystal off a cluster of more than one, dropped at the block.
fn drop_single_crystal(host: &mut dyn ServerHost, level: LevelRef, at: Pos, t: WillType, count: i32) -> bool {
    if count <= 1 {
        return false;
    }
    let Some(stack) = tool(&*host, crystal_item(t)) else { return false };
    if !set_crystals(host, level, at, count - 1) {
        return false;
    }
    drop_stack(host, level, at, stack);
    true
}

/// RitualForsakenSoul: the crystal catalysts in the chest applied to the clusters in range (in a shuffled order,
/// each cluster once a slot), 2 LP each, at most 100 a run; the catalysts used are taken from the chest.
fn forsaken_soul(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, max: i32) -> i32 {
    let Some(chest) = state.range("chest").and_then(|a| a.positions(pos).first().copied()) else { return 0 };
    if host.block_entity(level, chest).is_none() {
        return 0;
    }
    let Some(size) = level.capability(host, &ITEMS, chest, None).map(|h| h.size(host)) else { return 0 };
    let Some(range) = state.range("crystal") else { return 0 };
    let mut crystals: Vec<(Pos, WillType)> = {
        let h: &dyn Host = &*host;
        range.walk(pos).into_iter().filter_map(|at| cluster_at(h, level, at).map(|(t, _)| (at, t))).collect()
    };
    shuffle(&mut crystals);
    let mut total = 0;
    for i in 0..size {
        let Some(handler) = level.capability(host, &ITEMS, chest, None) else { break };
        let Some(resource) = handler.resource(host, i) else { continue };
        let amount = handler.amount(host, i);
        let id = id_of(&*host, resource.item());
        let Some(&(_, kind)) = CATALYSTS.iter().find(|(c, _)| *c == id) else { continue };
        if amount == 0 {
            continue;
        }
        let mut remaining = amount;
        for &(at, crystal) in &crystals {
            if apply_catalyst(host, level, at, crystal, kind) {
                remaining -= 1;
                total += 1;
                if remaining == 0 || total >= max {
                    break;
                }
            }
        }
        let used = amount - remaining;
        if used > 0 {
            let _ = host.transaction(|host, tx| {
                let Some(handler) = level.capability(host, &ITEMS, chest, None) else { return Err(()) };
                handler.extract_at(host, tx, i, &resource, used).map(|_| ()).map_err(|_| ())
            });
        }
        if total >= max {
            break;
        }
    }
    total
}

/// ItemCrystalCatalyst.applyCatalyst and TileDemonCrystal.applyCatalyst: on a cluster of the catalyst's type with
/// room for its will, the faster speed, the lower conversion rate and the will added.
fn apply_catalyst(host: &mut dyn ServerHost, level: LevelRef, at: Pos, crystal: WillType, catalyst: WillType) -> bool {
    let (injected, speed, rate, most) = CATALYST;
    if crystal != catalyst {
        return false;
    }
    let Some(entity) = host.block_entity(level, at) else { return false };
    let data = entity.data(&*host).unwrap_or_default();
    let mut c = crate::crystal::Cluster::read(&data);
    if c.injected + injected > most {
        return false;
    }
    c.speed = c.speed.max(speed);
    c.applied_rate = c.applied_rate.min(rate);
    c.injected += injected;
    let mut patch = Compound::new();
    if let Some(p) = data.get(&java("placement")) {
        patch.insert(java("placement"), p.clone());
    }
    c.write(&mut patch, crystal);
    entity.merge_data(host, patch).is_ok()
}

/// RitualGrounding's will drain per effect.
const GROUNDING_DRAIN: f64 = 0.1;

/// The effects RitualGrounding gives, when registered.
struct GroundingKeys {
    suspended: Option<EffectKey>,
    levitation: Option<EffectKey>,
    grounded: Option<EffectKey>,
    gravity: Option<EffectKey>,
    heavy_heart: Option<EffectKey>,
}

/// RitualGrounding: the living in range (not creative players) are held down, one LP each (the refresh cost:
/// `max(1, volume / 10000)`). Every 10 ticks players (with 0.1 raw will each) and other mobs take the shared effects;
/// bosses (the Wither and the Ender Dragon, which can't change dimension) take them every tick with steadfast will
/// (0.01 each), moved 0.05 down. The shared effects: Suspended with corrosive will, else Levitation XI with
/// vengeful, else Grounded and Gravity, for 20 ticks; with destructive will, Heavy Heart II for 100 ticks.
fn grounding(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState, max: i32) -> i32 {
    let Some(range) = state.range("groundingRange") else { return 0 };
    let will = |host: &mut dyn ServerHost, t| state.will(host, pos, t);
    let raw = will(host, WillType::Default);
    let corrosive = will(host, WillType::Corrosive);
    let destructive = will(host, WillType::Destructive);
    let steadfast = will(host, WillType::Steadfast);
    let vengeful = will(host, WillType::Vengeful);
    let keys = GroundingKeys {
        suspended: host.effect_key(SUSPENDED),
        levitation: host.effect_key("minecraft:levitation"),
        grounded: host.effect_key(GROUNDED),
        gravity: host.effect_key(GRAVITY),
        heavy_heart: host.effect_key(HEAVY_HEART),
    };
    let wills = (corrosive, destructive, vengeful);
    // Raw, corrosive, destructive, steadfast and vengeful will drained.
    let mut drained = [0.0f64; 5];
    let tenth = level.game_time(&*host).unwrap_or(0) % 10 == 0;
    let mut total = 0;
    for e in living_in(&*host, level, range.aabb(pos)) {
        if total >= max {
            break;
        }
        let player = e.uuid(host).and_then(|u| host.player(u));
        if player.is_some_and(|p| p.is_creative(&*host).unwrap_or(false)) {
            continue;
        }
        total += 1;
        let kind = e.kind(&*host).and_then(|k| k.id(&*host)).map(|id| id.to_string()).unwrap_or_default();
        // Entity.canChangeDimensions: false for the Wither and the Ender Dragon.
        let boss = matches!(kind.as_str(), "minecraft:wither" | "minecraft:ender_dragon");
        if player.is_some() {
            if tenth && raw >= GROUNDING_DRAIN {
                drained[0] += GROUNDING_DRAIN;
                grounding_effects(host, e, &keys, wills, &mut drained);
            }
        } else if !boss {
            if tenth {
                grounding_effects(host, e, &keys, wills, &mut drained);
            }
        } else if steadfast >= GROUNDING_DRAIN {
            let _ = e.move_by(host, [0.0, -0.05, 0.0], MoveCause::SelfMovement);
            drained[3] += GROUNDING_DRAIN / 10.0;
            grounding_effects(host, e, &keys, wills, &mut drained);
        }
    }
    let types = [WillType::Default, WillType::Corrosive, WillType::Destructive, WillType::Steadfast, WillType::Vengeful];
    for (t, d) in types.into_iter().zip(drained) {
        drain(host, pos, t, d);
    }
    total
}

/// RitualGrounding.sharedWillEffects. Java hands it the sums drained so far and adds what it returns (those sums
/// plus its own drain) to them, so each call doubles them before adding 0.1; kept.
fn grounding_effects(host: &mut dyn ServerHost, e: EntityRef, keys: &GroundingKeys, (corrosive, destructive, vengeful): (f64, f64, f64), drained: &mut [f64; 5]) {
    let living = LivingRef::new(e);
    let give = |host: &mut dyn ServerHost, key: Option<EffectKey>, duration: i32, amplifier: i32| {
        if let Some(key) = key {
            let _ = living.add_effect(host, &ActiveEffect::new(key, duration, amplifier, false, true, true));
        }
    };
    let (mut c, mut d, mut v) = (drained[1], drained[2], drained[4]);
    if corrosive >= GROUNDING_DRAIN {
        give(host, keys.suspended, 20, 0);
        c += GROUNDING_DRAIN;
    } else if vengeful >= GROUNDING_DRAIN {
        v += GROUNDING_DRAIN;
        give(host, keys.levitation, 20, 10);
    } else {
        give(host, keys.grounded, 20, 0);
        give(host, keys.gravity, 20, 0);
    }
    if destructive >= GROUNDING_DRAIN {
        d += GROUNDING_DRAIN;
        give(host, keys.heavy_heart, 100, 1);
    }
    drained[1] += c;
    drained[2] += d;
    drained[4] += v;
}

/// RitualYawningVoid.getRefreshTimeForRawWill.
fn void_refresh(raw: f64) -> i32 {
    if raw >= 0.05 { ((10.0 - raw / 10.0) as i32).max(1) } else { 10 }
}

/// RitualCrushing.getRefreshTimeForRawWill.
fn crushing_refresh(raw: f64) -> i32 {
    if raw >= 0.05 { ((40.0 - raw / 5.0) as i32).max(1) } else { 40 }
}

/// The first filter in the chest (IItemFilterProvider.getUninitializedItemFilter) asked whether `item` passes
/// (doesStackPassFilter); None without a filter. The exact and tag filters match the ghost items' items, the mod
/// filter their namespace.
fn filter_passes(host: &mut dyn ServerHost, level: LevelRef, chest: Pos, item: Option<ItemKey>) -> Option<bool> {
    let handler = level.capability(host, &ITEMS, chest, None)?;
    for n in 0..handler.size(host) {
        let Some(resource) = handler.resource(host, n) else { continue };
        let filter = resource.as_stack();
        let id = id_of(&*host, filter.item());
        if !crate::routing::FILTERS.contains(&id.as_str()) {
            continue;
        }
        let by_mod = id == crate::routing::MOD_FILTER;
        let namespace = |k: ItemKey| id_of(&*host, k).split(':').next().unwrap_or_default().to_owned();
        let matched = item.is_some_and(|item| {
            crate::routing::ghosts(&*host, filter)
                .iter()
                .filter_map(|(g, _)| g.as_ref())
                .any(|g| if by_mod { namespace(g.item()) == namespace(item) } else { g.item() == item })
        });
        return Some(matched != crate::routing::deny_mode(filter));
    }
    None
}

/// RitualYawningVoid: a block of its quarry range (walked from the top layer down, then x, then z, 100 spots a
/// run at most, going on from where it stopped) removed, 10 LP. With steadfast will the block instead changes place
/// with the first empty spot of `placementRange`; with corrosive will the first filter in the chest says which
/// blocks are removed (the rest are skipped, or moved with steadfast will). Raw will runs it faster (`max(1, 10 -
/// raw / 10)` ticks). A will type in the config without 0.05 of it stops the ritual working. As Java's, a run that
/// moved a block returns before draining its will (0.05 of each type used), which only the walk's last block does.
fn yawning_void(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, owner: u128) {
    let raw = state.will(host, pos, WillType::Default);
    let steadfast = state.will(host, pos, WillType::Steadfast);
    let corrosive = state.will(host, pos, WillType::Corrosive);
    let refresh = void_refresh(raw);
    state.refresh = Some(refresh);
    let consume_raw = raw >= 0.05 && refresh != 10;
    let replace_non_destroyed = steadfast >= 0.05;
    let mut destroy = !replace_non_destroyed;
    let mut consume_steadfast = steadfast >= 0.05;
    let consume_corrosive = corrosive >= 0.05;
    if (!consume_steadfast && state.will_config.contains(&WillType::Steadfast)) || (!consume_corrosive && state.will_config.contains(&WillType::Corrosive)) {
        return;
    }
    let empty = |host: &dyn Host, at: Pos| level.block_state(host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
    let mut replacement = pos;
    let mut replace = false;
    if replace_non_destroyed
        && let Some(found) = state.range("placementRange").and_then(|a| a.positions(pos).into_iter().find(|&at| empty(&*host, at)))
    {
        replacement = found;
        replace = true;
    }
    let Some(quarry) = state.range("quarryRange") else { return };
    let (lo, hi) = (quarry.min, quarry.max.map(|v| v - 1));
    let chest = if consume_corrosive { chest_of(&*host, level, pos, state) } else { None };
    let chest = chest.filter(|&c| level.capability(host, &ITEMS, c, None).is_some());
    if !(replace || destroy) {
        return;
    }
    if chest.is_some() {
        destroy = false;
    }
    let (mut j, mut i, mut k) = (hi[1], lo[0], lo[2]);
    if let Some(last) = state.last_pos.filter(|p| *p != [0; 3]) {
        j = last[1];
        i = last[0].max(lo[0]).min(hi[0]);
        k = last[2].max(lo[2]).min(hi[2]);
    }
    let (mut checks, mut done) = (0, false);
    while j >= lo[1] {
        while i <= hi[0] {
            while k <= hi[2] {
                if checks >= 100 || done {
                    state.last_pos = Some([i, j, k]);
                    return;
                }
                checks += 1;
                let at = offset(pos, [i, j, k]);
                let here = level.block_state(&*host, at);
                if here.is_none_or(|s| host.block_states().is_air(s).unwrap_or(true)) {
                    k += 1;
                    continue;
                }
                if let Some(c) = chest {
                    let item = here.and_then(|s| host.block_item(s.block()));
                    if filter_passes(host, level, c, item) == Some(true) {
                        destroy = true;
                    }
                }
                k += 1;
                if destroy {
                    // BlockProtectionHelper.tryRemoveBlock: Level.removeBlock.
                    if level.remove_block(host, at, false) {
                        syphon(&*host, owner, pos, 10);
                        state.last_pos = Some([i, j, k]);
                        done = true;
                        consume_steadfast = false;
                    }
                } else if replace {
                    swap(host, level, at, replacement);
                    syphon(&*host, owner, pos, 10);
                    state.last_pos = Some([i, j, k]);
                    done = true;
                }
            }
            i += 1;
            k = lo[2];
        }
        j -= 1;
        i = lo[0];
    }
    state.last_pos = Some([i, hi[1], k]);
    if done {
        if consume_raw {
            drain(host, pos, WillType::Default, 0.05);
        }
        if consume_corrosive {
            drain(host, pos, WillType::Corrosive, 0.05);
        }
        if consume_steadfast {
            drain(host, pos, WillType::Steadfast, 0.05);
        }
    }
}

/// RitualCrushing: the first block of its range that can be broken (not air, a ritual stone, unbreakable or a
/// liquid) broken as a diamond pickaxe would, its drops into the chest above (through its bottom; what doesn't fit,
/// or everything without a chest, pops out above the master stone), 7 LP. It waits while the chest has no empty
/// slot. Raw will runs it faster (`max(1, 40 - raw / 5)` ticks, 0.05 a block), steadfast will (0.2 a block) gives
/// the pick Silk Touch, and destructive will (0.2 a block, from any amount up to 0.2) Fortune III. (Java's cutting
/// fluid and compression, corrosive and vengeful will, are commented out.)
fn crushing(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState, owner: u128) {
    let Some(chest_at) = state.range("chest").and_then(|a| a.positions(pos).first().copied()) else { return };
    let chest = host.block_entity(level, chest_at).map(|_| chest_at);
    if let Some(c) = chest
        && free_slots(host, level, c, Some(Direction::Down)) < 1
    {
        return;
    }
    let raw = state.will(host, pos, WillType::Default);
    let steadfast = state.will(host, pos, WillType::Steadfast);
    let destructive = state.will(host, pos, WillType::Destructive);
    let refresh = crushing_refresh(raw);
    state.refresh = Some(refresh);
    let consume_raw = raw >= 0.05 && refresh != 40;
    let silk = steadfast >= 0.2;
    let mut fortune = if destructive > 0.0 { 3 } else { 0 };
    let Some(range) = state.range("crushingRange") else { return };
    let mut raw_drain = 0.0;
    for at in range.positions(pos) {
        let Some(here) = level.block_state(&*host, at) else { continue };
        if host.block_states().is_air(here).unwrap_or(true) {
            continue;
        }
        let id = block_id(&*host, level, at).unwrap_or_default();
        // Utils.isBlockLiquid: a liquid's own block.
        let liquid = here
            .fluid_state(&host.block_states())
            .is_some_and(|f| !f.is_empty() && host.fluid_states().legacy_block(f) == Some(here));
        let unbreakable = host.block_states().destroy_speed(here).is_some_and(|s| s < 0.0);
        if id == MASTER || stone_rune(&id).is_some() || unbreakable || liquid {
            continue;
        }
        let pick = if silk {
            enchanted_tool(&*host, "minecraft:diamond_pickaxe", "minecraft:silk_touch", 1)
        } else {
            if fortune > 0 && destructive < 0.2 {
                fortune = 0;
            }
            enchanted_tool(&*host, "minecraft:diamond_pickaxe", "minecraft:fortune", fortune)
        };
        let drops = level.block_drops(host, at, pick.as_ref(), None).ok().flatten().unwrap_or_default();
        for stack in drops {
            let rest = match chest {
                Some(c) => insert_into(host, level, c, stack, Some(Direction::Down)),
                None => Some(stack),
            };
            if let Some(rest) = rest {
                spawn_above(host, level, pos, rest);
            }
        }
        if silk {
            drain(host, pos, WillType::Steadfast, 0.2);
        } else if fortune > 0 {
            drain(host, pos, WillType::Destructive, 0.2);
        }
        if break_no_drops(host, level, at) {
            syphon(&*host, owner, pos, 7);
            if consume_raw {
                raw_drain += 0.05;
            }
            break;
        }
    }
    drain(host, pos, WillType::Default, raw_drain);
}

/// RitualGeode: each harvestable cluster (`bloodmagic:geode_harvestable`) in `harvest` broken as a netherite
/// pickaxe would, its drops left above it; the LP (50) is taken every run whatever happens. Over 50 of a will type:
/// raw will stores the drops in the chest (1 a stack, while it has an empty slot), destructive gives the pick Fortune
/// III and steadfast Silk Touch (1 a block; silk touch wins), vengeful hurts the living in `harm` for 2 (0.125 each,
/// 8 at most) and gives each budding block (`bloodmagic:geode_acceleratable`) in `acceleration` a random tick per
/// hurt, and corrosive gives those two more (0.5 a block).
fn geode(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState) {
    let Some(&(harvestable, acceleratable)) = GEODE_TAGS.get() else { return };
    let raw = state.will(host, pos, WillType::Default);
    let steadfast = state.will(host, pos, WillType::Steadfast);
    let corrosive = state.will(host, pos, WillType::Corrosive);
    let destructive = state.will(host, pos, WillType::Destructive);
    let vengeful = state.will(host, pos, WillType::Vengeful);
    let Some(chest) = state.range("chest").and_then(|a| a.positions(pos).first().copied()) else { return };
    let has_inv = host.block_entity(level, chest).is_some() && free_slots(host, level, chest, Some(Direction::Down)) >= 1;
    let do_harm = vengeful > GEODE_MIN_WILL;
    let do_accel = corrosive > GEODE_MIN_WILL;
    let do_store = raw > GEODE_MIN_WILL && has_inv;
    let do_silk = steadfast > GEODE_MIN_WILL;
    // With both, silk touch wins and fortune's will isn't spent.
    let do_fortune = destructive > GEODE_MIN_WILL && !do_silk;
    let netherite = "minecraft:netherite_pickaxe";
    let pick = if do_silk {
        enchanted_tool(&*host, netherite, "minecraft:silk_touch", 1)
    } else if do_fortune {
        enchanted_tool(&*host, netherite, "minecraft:fortune", 3)
    } else {
        tool(&*host, netherite)
    };
    let (mut fortune_will, mut silk_will, mut store_will) = (destructive, steadfast, raw);
    if let Some(range) = state.range("harvest") {
        for at in range.positions(pos) {
            let Some(here) = level.block_state(&*host, at) else { continue };
            if here.is_in_tag(host.tags(), harvestable) != Some(true) {
                continue;
            }
            if (do_fortune && fortune_will < GEODE_FORTUNE) || (do_silk && silk_will < GEODE_SILK) {
                continue;
            }
            let drops = level.block_drops(host, at, pick.as_ref(), None).ok().flatten().unwrap_or_default();
            let _ = break_no_drops(host, level, at);
            if do_fortune {
                fortune_will -= GEODE_FORTUNE;
            }
            if do_silk {
                silk_will -= GEODE_SILK;
            }
            for stack in drops {
                let rest = if do_store && store_will >= GEODE_STORE {
                    store_will -= GEODE_STORE;
                    insert_into(host, level, chest, stack, Some(Direction::Down))
                } else {
                    Some(stack)
                };
                if let Some(rest) = rest {
                    spawn_above(host, level, at, rest);
                }
            }
        }
    }
    let mut harm_will = vengeful;
    let mut harmed = 0;
    if let Some(area) = state.range("harm") {
        for e in living_in(&*host, level, area.aabb(pos)) {
            if do_harm && harm_will >= GEODE_HARM {
                if e.hurt(host, "bloodmagic:sacrifice", GEODE_HURT, None, None) == Some(true) {
                    harmed += 1;
                    harm_will -= GEODE_HARM;
                }
                if harmed >= GEODE_MAX_HARMED {
                    break;
                }
            }
        }
    }
    let mut accel_will = corrosive;
    if let Some(area) = state.range("acceleration") {
        for at in area.positions(pos) {
            if !level.block_state(&*host, at).is_some_and(|s| s.is_in_tag(host.tags(), acceleratable) == Some(true)) {
                continue;
            }
            for _ in 0..harmed {
                let _ = level.block_random_tick(host, at);
            }
            if do_accel && accel_will >= GEODE_GROWTH {
                let _ = level.block_random_tick(host, at);
                let _ = level.block_random_tick(host, at);
                accel_will -= GEODE_GROWTH;
            }
        }
    }
    if do_store {
        drain(host, pos, WillType::Default, raw - store_will);
    }
    if do_fortune {
        drain(host, pos, WillType::Destructive, destructive - fortune_will);
    }
    if do_silk {
        drain(host, pos, WillType::Steadfast, steadfast - silk_will);
    }
    if do_accel {
        drain(host, pos, WillType::Corrosive, corrosive - accel_will);
    }
    if do_harm {
        drain(host, pos, WillType::Vengeful, vengeful - harm_will);
    }
}

/// RitualCrystalSplit.rotateFacing: north, east, south and west turned with the ritual (the steps of the four sides).
fn split_sides(facing: Facing) -> [Pos; 4] {
    const SIDES: [Pos; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
    let shift = match facing {
        Facing::North => 0,
        Facing::East => 1,
        Facing::South => 2,
        Facing::West => 3,
    };
    std::array::from_fn(|n| SIDES[(n + shift) % 4])
}

/// RitualCrystalSplit: a raw cluster of 5 crystals or more two above the stone gives 4 of them to the four sides
/// (one block up, turned with the ritual: vengeful north, corrosive east, steadfast south, destructive west), each
/// an empty spot (a new cluster grows there) or a cluster of its type under 7 crystals (one more); anything else
/// there stops it. It checks the network for 1000 LP but, as Java's, takes none.
fn crystal_split(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &MasterState) {
    let raw_at = offset(pos, [0, 2, 0]);
    let Some((WillType::Default, count)) = cluster_at(&*host, level, raw_at) else { return };
    if count < 5 {
        return;
    }
    let types = [WillType::Vengeful, WillType::Corrosive, WillType::Steadfast, WillType::Destructive];
    let mut targets = Vec::new();
    for (t, side) in types.into_iter().zip(split_sides(state.facing)) {
        let at = offset(pos, [side[0], 1, side[2]]);
        let crystals = match cluster_at(&*host, level, at) {
            Some((kind, n)) if kind == t && n < 7 => n,
            None if host.block_entity(level, at).is_none()
                && level.block_state(&*host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false)) =>
            {
                0
            }
            _ => return,
        };
        targets.push((at, t, crystals));
    }
    if !set_crystals(host, level, raw_at, count - 4) {
        return;
    }
    // growCrystal.
    for (at, t, crystals) in targets {
        if crystals <= 0 {
            if let Some(s) = host.block_state_id(cluster_block(t)) {
                let _ = level.set_block(host, at, s, BlockUpdateFlags::from_bits_retain(3));
            }
        } else {
            set_crystals(host, level, at, crystals + 1);
        }
    }
}

// ---- The Living Armour rituals.

/// The players in `area` around the stone (getEntitiesOfClass(Player.class, ...)), with their ids.
fn players_in(host: &mut dyn ServerHost, level: LevelRef, area: Area, pos: Pos) -> Vec<(u128, PlayerRef)> {
    let (min, max) = area.aabb(pos);
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        found.push(e);
        std::ops::ControlFlow::Continue(())
    });
    let mut players = Vec::new();
    for e in found {
        let Some(uuid) = e.uuid(host) else { continue };
        if let Some(p) = host.player(uuid) {
            players.push((uuid, p));
        }
    }
    players
}

/// The lightning bolt the Living Armour rituals end with, on the master stone.
fn strike(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, visual_only: bool) {
    let _ = level.strike_lightning(host, [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5], visual_only);
}

/// RitualArmourEvolve: each full-set player in range whose chestplate has stats, not yet evolved, is evolved
/// (setEvolved: 300 points at most, ConfigManager's `evolved_upgrade_points`), and a lightning bolt strikes the
/// stone; the ritual then stops. It takes no LP after the activation.
fn armour_evolve(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState) {
    let Some(range) = state.range("fillRange") else { return };
    for (uuid, p) in players_in(host, level, range, pos) {
        // LivingStats.fromPlayer (no new stats) and ILivingContainer.canLivingEvolve (the chestplate can).
        let Some(Some(mut stats)) = crate::living::chest_stats(&*host, p) else { continue };
        if stats.evolved {
            continue;
        }
        stats.set_evolved();
        crate::living::write_chest(host, uuid, &stats);
        state.active = false;
        strike(host, level, pos, false);
    }
}

/// RitualUpgradeRemove: each full-set player in range loses every upgrade's experience; each upgrade of level 1 or
/// more comes out as an upgrade tome at the player (its `livingStats` hold the upgrade's experience, and as Java's
/// `maxPoints` is `getLevelCost(experience)`, the cost of the level numbered by the experience, mostly 0). When a
/// tome came out the stats are saved, a harmless lightning bolt strikes the stone and the ritual stops; it takes no
/// LP after the activation.
fn upgrade_remove(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState) {
    let Some(range) = state.range("fillRange") else { return };
    for (uuid, p) in players_in(host, level, range, pos) {
        let Some(Some(mut stats)) = crate::living::chest_stats(&*host, p) else { continue };
        let mut removed = false;
        for (id, exp) in stats.upgrades.clone() {
            let Some(d) = crate::living::def(id) else { continue };
            let exp = exp as i32;
            if d.level(exp) >= 1 {
                // new LivingStats().setMaxPoints(upgrade.getLevelCost(exp)).addExperience(key, exp).
                let mut tome_stats = crate::living::Stats { upgrades: Vec::new(), max_points: d.cost(exp), evolved: false };
                if !(exp > 0 && d.next_requirement(0) == 0) {
                    tome_stats.upgrades.push((d.id, f64::from(exp)));
                }
                if let Some(mut tome) = tool(&*host, crate::living::TOME) {
                    let mut tag = Compound::new();
                    tag.insert(java("livingStats"), Tag::Compound(tome_stats.write()));
                    let _ = tome.set(&CustomData, tag);
                    if let Some([x, y, z]) = p.entity().position(&*host) {
                        let _ = level.spawn_item(host, x, y, z, tome, 0);
                    }
                }
                removed = true;
            }
            stats.reset_experience(id);
        }
        if removed {
            crate::living::write_chest(host, uuid, &stats);
            state.active = false;
            strike(host, level, pos, true);
        }
    }
}

/// The `bloodmagic:livingdowngrade` recipes (RecipeLivingDowngrade): the key item and the downgrade it trains,
/// read again whenever the game hands out another recipe table (a data reload).
type Downgrades = std::sync::Arc<Vec<(Ingredient, &'static str)>>;

static DOWNGRADES: Mutex<Option<(usize, usize, Downgrades)>> = Mutex::new(None);

fn downgrade_recipes(host: &dyn Host) -> Downgrades {
    let all = host.recipes_of_type("bloodmagic:livingdowngrade");
    let key = (all.as_ptr() as usize, all.len());
    let mut guard = DOWNGRADES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((ptr, len, list)) = guard.as_ref()
        && (*ptr, *len) == key
    {
        return list.clone();
    }
    let mut list = Vec::new();
    for r in all.iter() {
        let Some(input) = r.json.get("input") else { continue };
        let Ok(Some(ingredient)) = host.recipe_ingredient(&input.to_string()) else { continue };
        let Some(d) = r.json.get("resource").and_then(|v| v.as_str()).and_then(crate::living::def) else { continue };
        list.push((ingredient, d.id));
    }
    let list = std::sync::Arc::new(list);
    *guard = Some((key.0, key.1, list.clone()));
    list
}

/// The items that hold upgrade points (ILivingUpgradePointsProvider).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointsItem {
    /// ItemLivingTome: all its points go at once (priority 1).
    Tome,
    /// ItemLivingTomeScrap: as many as are needed (priority 0).
    Scrap,
}

fn points_item(host: &dyn Host, stack: &ItemStack) -> Option<PointsItem> {
    match id_of(host, stack.item()).as_str() {
        crate::living::TOME => Some(PointsItem::Tome),
        crate::living::SCRAPS => Some(PointsItem::Scrap),
        _ => None,
    }
}

/// getTotalUpgradePoints.
fn total_points(kind: PointsItem, stack: &ItemStack) -> i32 {
    let tag = custom_data(stack);
    match kind {
        PointsItem::Tome => get_c(&tag, "livingStats").map_or(0, |t| crate::living::Stats::read(&t).tome_points()),
        PointsItem::Scrap => get_i(&tag, crate::living::SCRAP_POINTS),
    }
}

/// What a points item has left after `drain` (getAvailableUpgradePoints, getExcessUpgradePoints): the points it
/// gives up and the points left in it.
fn drain_points(kind: PointsItem, total: i32, drain: i32) -> (i32, i32) {
    match kind {
        PointsItem::Tome => (total, 0),
        PointsItem::Scrap => {
            let left = total - total.min(drain);
            (total - left, left)
        }
    }
}

/// An upgrade scrap holding `points` (ItemLivingTomeScrap.setTotalUpgradePoints).
fn scraps(host: &dyn Host, points: i32) -> Option<ItemStack> {
    let mut stack = tool(host, crate::living::SCRAPS)?;
    let mut tag = Compound::new();
    set_i(&mut tag, crate::living::SCRAP_POINTS, points);
    stack.set(&CustomData, tag).ok()?;
    Some(stack)
}

/// RitualLivingDowngrade: the first full-set player in range not crouching trains the downgrades whose key items
/// (the `livingdowngrade` recipes, one level an item) are in the chest two blocks ahead of the stone and one up,
/// paid with the points of the tomes and scraps there (scraps first, then tomes; what a tome gives beyond the need
/// comes back as scraps). Missing chest, too few points or no new level each tell the player why. Once paid, the
/// downgrades get their experience (as far as the points cap allows), a lightning bolt strikes the stone and the
/// ritual stops; a part payment comes back as scraps. It takes no LP after the activation.
fn downgrade(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: &mut MasterState) {
    let Some(range) = state.range("containmentRange") else { return };
    let mut selected = None;
    for (uuid, p) in players_in(host, level, range, pos) {
        if !p.entity().is_crouching(&*host).unwrap_or(false) && crate::living::full_set(&*host, p).is_some() {
            selected = Some((uuid, p));
            break;
        }
    }
    let Some((uuid, p)) = selected else { return };
    let Some(stats) = crate::living::chest_stats(&*host, p) else { return };
    let player_stats = stats.unwrap_or_default();
    let ahead = match state.facing {
        Facing::North => [0, 1, -2],
        Facing::South => [0, 1, 2],
        Facing::West => [-2, 1, 0],
        Facing::East => [2, 1, 0],
    };
    let chest = offset(pos, ahead);
    if host.block_entity(level, chest).is_none() {
        let [x, y, z] = chest.map(|v| Text::literal(v.to_string()));
        let _ = p.action_bar(host, Text::translate("chat.bloodmagic.ritualLivingDowngrade.missingInventory", vec![x, y, z]));
        return;
    }
    let mut slots: Vec<Option<ItemStack>> = Vec::new();
    if let Some(handler) = level.capability(host, &ITEMS, chest, Some(Direction::Down)) {
        for i in 0..handler.size(host) {
            let amount = handler.amount(host, i);
            slots.push(handler.resource(host, i).and_then(|r| r.to_stack(amount)));
        }
    }
    let recipes = downgrade_recipes(&*host);
    let mut available = 0;
    // downgradeMap and downgradeItemStacksMap: each downgrade's wanted level and its last key item.
    let mut wanted: Vec<(&'static crate::living::Def, i32, ItemStack)> = Vec::new();
    // priorityMap: (priority, slot), empty slots left out.
    let mut order: Vec<(i32, usize)> = Vec::new();
    for (i, stack) in slots.iter().enumerate() {
        let Some(stack) = stack else { continue };
        if let Some(kind) = points_item(&*host, stack) {
            available += total_points(kind, stack);
            order.push((if kind == PointsItem::Scrap { 0 } else { 1 }, i));
            continue;
        }
        let found = recipes.iter().find(|(ingredient, _)| ingredient.test(&*host, stack)).and_then(|(_, id)| crate::living::def(id));
        if let Some(d) = found {
            let count = stack.count() as i32;
            match wanted.iter_mut().find(|(w, ..)| w.id == d.id) {
                Some(entry) => {
                    entry.1 += count;
                    entry.2 = stack.clone();
                }
                None => wanted.push((d, count, stack.clone())),
            }
        }
        order.push((0, i));
    }
    if wanted.is_empty() {
        return;
    }
    let mut differential: Vec<(&'static str, i32)> = Vec::new();
    let mut total_differential = 0;
    let mut last_skipped = None;
    for (d, want, stack) in &wanted {
        let have = player_stats.level(d.id);
        let want = (*want).min(d.level(i32::MAX));
        if have >= want {
            last_skipped = Some(stack);
            continue;
        }
        // LivingUtil.canTrain: no trainer in the port, so always.
        let initial = if have > 0 { player_stats.exp(d.id).unwrap_or(0.0) as i32 } else { 0 };
        let needed = d.cost(want).abs() - initial;
        if needed > 0 {
            differential.push((d.id, needed));
            total_differential += needed;
        }
    }
    if available < total_differential {
        let _ = p.action_bar(host, Text::translate("chat.bloodmagic.ritualLivingDowngrade.notEnoughPoints", Vec::new()));
        return;
    }
    if order.is_empty() || differential.is_empty() {
        if let Some(stack) = last_skipped
            && let Some(name) = ItemStack::new(stack.item(), 1).and_then(|s| host.hover_name(&s).ok())
        {
            let _ = p.action_bar(host, Text::translate("chat.bloodmagic.ritualLivingDowngrade.notEnoughKeyItems", vec![name]));
        }
        return;
    }
    // Lowest priority first, slot order within one.
    order.sort_by_key(|&(priority, _)| priority);
    let initial_required = total_differential;
    let mut required = total_differential;
    let mut excess = Vec::new();
    for &(_, i) in &order {
        let Some(stack) = slots[i].as_ref() else { continue };
        let Some(kind) = points_item(&*host, stack) else { continue };
        let total = total_points(kind, stack);
        let (drained, left) = drain_points(kind, total, required);
        // getResultingStack: a scrap keeps what is left in it, a tome is used up.
        let result = match kind {
            PointsItem::Scrap if left > 0 => {
                let mut s = stack.clone();
                let mut tag = custom_data(&s);
                set_i(&mut tag, crate::living::SCRAP_POINTS, left);
                let _ = s.set(&CustomData, tag);
                Some(s)
            }
            _ => None,
        };
        let resource = ItemResource::of(stack);
        let count = stack.count();
        let swapped = host.transaction(|host, tx| {
            let Some(handler) = level.capability(host, &ITEMS, chest, Some(Direction::Down)) else { return Err(()) };
            if handler.extract_at(host, tx, i, &resource, count).map_err(|_| ())? != count {
                return Err(());
            }
            let Some(back) = &result else { return Ok(0) };
            let put = handler.insert_at(host, tx, i, &ItemResource::of(back), back.count()).map_err(|_| ())?;
            Ok(back.count() - put)
        });
        // The slot couldn't be taken: its points stay unspent.
        let Ok(not_back) = swapped else { continue };
        required -= drained;
        if not_back > 0
            && let Some(rest) = result.as_ref().and_then(|s| ItemResource::of(s).to_stack(not_back))
        {
            excess.push(rest);
        }
        if required <= 0 {
            break;
        }
    }
    if required < 0 {
        excess.extend(scraps(&*host, -required));
    }
    if required <= 0 {
        // LivingUtil.applyExperienceToUpgradeCap for each downgrade.
        let mut stats = crate::living::chest_stats(&*host, p).flatten().unwrap_or_default();
        let mut changed = false;
        for (id, points) in differential {
            let (used, level_reached) = stats.apply_capped(id, f64::from(points));
            changed |= used > 0.0;
            if let (Some(new_level), Some(d)) = (level_reached, crate::living::def(id)) {
                let line = Text::translate(
                    "chat.bloodmagic.living_upgrade_level_increase",
                    vec![Text::translate(d.translation_key(), Vec::new()), Text::literal(new_level.to_string())],
                );
                let _ = p.action_bar(host, line);
            }
        }
        if changed {
            crate::living::write_chest(host, uuid, &stats);
        }
        state.active = false;
        strike(host, level, pos, false);
    } else if required < initial_required {
        excess.extend(scraps(&*host, initial_required - required));
    }
    for stack in excess {
        if let Some(rest) = insert_into(host, level, chest, stack, Some(Direction::Down)) {
            spawn_above(host, level, chest, rest);
        }
    }
}

// ---- The Ritual Diviner (ItemRitualDiviner).

pub const DIVINERS: [(&str, bool); 2] = [("bloodmagic:ritualdiviner", false), ("bloodmagic:ritualdivinerdusk", true)];

/// String.hashCode.
fn java_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}

/// EnumReaderBoundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundaries {
    Success,
    VolumeTooLarge,
    NotWithin,
}

impl Area {
    /// getVolumeForOffsets.
    pub fn volume_for(a: Pos, b: Pos) -> i32 {
        (0..3).map(|k| a[k].max(b[k]) + 1 - a[k].min(b[k])).product()
    }

    /// isWithinRange(offset1, offset2, vertical, horizontal).
    pub fn corners_within(a: Pos, b: Pos, vertical: i32, horizontal: i32) -> bool {
        let lo: Pos = std::array::from_fn(|k| a[k].min(b[k]));
        let hi: Pos = std::array::from_fn(|k| a[k].max(b[k]));
        lo[1] >= -vertical && hi[1] <= vertical && lo[0] >= -horizontal && hi[0] <= horizontal && lo[2] >= -horizontal && hi[2] <= horizontal
    }

    /// modifyAreaByBlockPositions: the two clicked blocks, both included.
    pub fn from_corners(a: Pos, b: Pos) -> Area {
        Area { min: std::array::from_fn(|k| a[k].min(b[k])), max: std::array::from_fn(|k| a[k].max(b[k]) + 1) }
    }
}

impl Ritual {
    /// getListOfRanges: the keys in Java's HashMap order (bucket by spread hash, then insertion).
    pub fn list_of_ranges(self) -> Vec<&'static str> {
        let keys: Vec<&'static str> = self.ranges().into_iter().map(|(k, _)| k).collect();
        let bucket = |k: &str| {
            let h = java_hash(k);
            (h ^ ((h as u32) >> 16) as i32) & 15
        };
        (0..16).flat_map(|b| keys.iter().copied().filter(move |k| bucket(k) == b)).collect()
    }

    /// getNextBlockRange.
    pub fn next_range(self, range: &str) -> &'static str {
        let list = self.list_of_ranges();
        let Some(&first) = list.first() else { return "" };
        match list.iter().position(|k| *k == range) {
            Some(i) => list.get(i + 1).copied().unwrap_or(first),
            None => first,
        }
    }

    /// setMaximumVolumeAndDistanceOfRange: (volume, horizontal, vertical), in `ranges` order.
    fn limits(self) -> Vec<(i32, i32, i32)> {
        match self {
            Ritual::Water => vec![(9, 3, 3), (1, 10, 10)],
            Ritual::WellOfSuffering => vec![(0, 10, 15), (0, 15, 15)],
            Ritual::FeatheredKnife => vec![(0, 10, 15), (0, 25, 25)],
            Ritual::Jumping => vec![(0, 5, 5), (0, 1, 100)],
            Ritual::Zephyr => vec![(0, 10, 10), (1, 3, 3)],
            Ritual::FullStomach => vec![(0, 25, 25), (1, 3, 3)],
            Ritual::Placer => vec![(300, 7, 7), (1, 3, 3)],
            Ritual::Felling => vec![(14_000, 15, 30), (1, 3, 3)],
            Ritual::Magnetism => vec![(50, 4, 4)],
            Ritual::Regeneration => vec![(0, 20, 20), (0, 20, 20)],
            Ritual::Speed => vec![(0, 4, 5)],
            Ritual::Harvest => vec![(0, 15, 15)],
            Ritual::Ellipsoid => vec![(0, 32, 32), (1, 3, 3)],
            Ritual::Sphere => vec![(0, 32, 70)],
            Ritual::AnimalGrowth => vec![(0, 7, 7), (1, 3, 3)],
            Ritual::Lava => vec![(9, 3, 3), (0, 10, 10), (0, 10, 10), (0, 10, 10), (1, 10, 10)],
            Ritual::GreenGrove => vec![(81, 4, 4), (0, 15, 15), (0, 15, 15)],
            Ritual::Condor => vec![(0, 100, 200)],
            Ritual::CrystalHarvest => vec![(250, 5, 7)],
            Ritual::ForsakenSoul => vec![(250, 5, 7), (1, 3, 3)],
            Ritual::Grounding => vec![(0, 200, 200)],
            Ritual::YawningVoid => vec![(50, 4, 4), (0, 64, 32), (1, 3, 3)],
            Ritual::Crushing => vec![(50, 10, 10), (1, 3, 3)],
            // 3 * 3 * (2 + max_budding_blocks), max_budding_blocks, 1 and 5 * 5 * 3.
            Ritual::Geode => vec![(3 * 3 * (2 + GEODE_MAX_BLOCKS), 15, 15), (GEODE_MAX_BLOCKS, 15, 15), (1, 15, 15), (5 * 5 * 3, 15, 15)],
            Ritual::CrystalSplit => Vec::new(),
            // Java sets no limits for these (its maps answer null): nothing the Tinkerer can reach.
            Ritual::ArmourEvolve | Ritual::UpgradeRemove | Ritual::Downgrade => vec![(0, 0, 0)],
        }
    }

    /// getMaxVolumeForRange, getMaxVerticalRadiusForRange and getMaxHorizontalRadiusForRange: (volume, vertical,
    /// horizontal); destructive will widens the Green Grove's growing range and the Lava ritual's lava range.
    pub fn max_for_range(self, range: &str, config: &[WillType], aura: &crate::aura::Holder) -> (i32, i32, i32) {
        let i = self.ranges().iter().position(|(k, _)| *k == range);
        let (volume, horizontal, vertical) = i.and_then(|i| self.limits().get(i).copied()).unwrap_or((0, 0, 0));
        let destructive = aura.get(WillType::Destructive);
        if config.contains(&WillType::Destructive) && destructive > 0.0 {
            match (self, range) {
                (Ritual::GreenGrove, "growing") => {
                    let r = (4.0 + destructive / 10.0) as i32;
                    return (81 + (destructive / 4.0).powf(1.5) as i32, r, r);
                }
                (Ritual::Lava, "lavaRange") => {
                    let r = (3.0 + destructive / 10.0) as i32;
                    return (9 + (destructive / 10.0).powf(1.5) as i32, r, r);
                }
                _ => {}
            }
        }
        (volume, vertical, horizontal)
    }

    /// canBlockRangeBeModified.
    pub fn can_modify(self, range: &str, config: &[WillType], aura: &crate::aura::Holder, a: Pos, b: Pos) -> Boundaries {
        let (volume, vertical, horizontal) = self.max_for_range(range, config, aura);
        if volume > 0 && Area::volume_for(a, b) > volume {
            Boundaries::VolumeTooLarge
        } else if Area::corners_within(a, b, vertical, horizontal) {
            Boundaries::Success
        } else {
            Boundaries::NotWithin
        }
    }
}

impl Ritual {
    /// Ritual.getTranslationKey.
    pub fn translation_key(self) -> &'static str {
        match self {
            Ritual::Water => "ritual.bloodmagic.waterRitual",
            Ritual::WellOfSuffering => "ritual.bloodmagic.wellOfSufferingRitual",
            Ritual::FeatheredKnife => "ritual.bloodmagic.featheredKnifeRitual",
            Ritual::Jumping => "ritual.bloodmagic.jumpRitual",
            Ritual::Zephyr => "ritual.bloodmagic.zephyrRitual",
            Ritual::FullStomach => "ritual.bloodmagic.fullStomachRitual",
            Ritual::Placer => "ritual.bloodmagic.placerRitual",
            Ritual::Felling => "ritual.bloodmagic.fellingRitual",
            Ritual::Magnetism => "ritual.bloodmagic.magneticRitual",
            Ritual::Regeneration => "ritual.bloodmagic.regenerationRitual",
            Ritual::Speed => "ritual.bloodmagic.speedRitual",
            Ritual::GreenGrove => "ritual.bloodmagic.greenGroveRitual",
            Ritual::Lava => "ritual.bloodmagic.lavaRitual",
            Ritual::Harvest => "ritual.bloodmagic.harvestRitual",
            Ritual::Ellipsoid => "ritual.bloodmagic.ellipseRitual",
            Ritual::AnimalGrowth => "ritual.bloodmagic.animalGrowthRitual",
            Ritual::Sphere => "ritual.bloodmagic.sphereRitual",
            Ritual::Condor => "ritual.bloodmagic.condorRitual",
            Ritual::CrystalHarvest => "ritual.bloodmagic.crystalHarvestRitual",
            Ritual::ForsakenSoul => "ritual.bloodmagic.forsakenSoulRitual",
            Ritual::Grounding => "ritual.bloodmagic.groundingRitual",
            Ritual::YawningVoid => "ritual.bloodmagic.yawningVoidRitual",
            Ritual::Crushing => "ritual.bloodmagic.crushingRitual",
            Ritual::Geode => "ritual.bloodmagic.geode",
            Ritual::CrystalSplit => "ritual.bloodmagic.crystalSplitRitual",
            Ritual::ArmourEvolve => "ritual.bloodmagic.armourEvolveRitual",
            Ritual::UpgradeRemove => "ritual.bloodmagic.upgradeRemoveRitual",
            Ritual::Downgrade => "ritual.bloodmagic.downgradeRitual",
        }
    }
}

/// RitualManager.getSortedRituals: by how many stones they take, fewest first (ties by id).
pub fn sorted_rituals() -> Vec<Ritual> {
    let mut list: Vec<Ritual> = RITUALS.iter().map(|(_, r)| *r).collect();
    list.sort_by_key(|r| r.components().len());
    list
}

/// canPlaceRitualStone: the plain diviner places the elements, the dusk one dusk stones too (dawn needs the dawn
/// diviner, not ported).
pub fn can_place(rune: Rune, dusk: bool) -> bool {
    match rune {
        Rune::Blank | Rune::Air | Rune::Earth | Rune::Fire | Rune::Water => true,
        Rune::Dusk => dusk,
        Rune::Dawn => false,
    }
}

/// cycleRitual (forward): the next ritual this diviner can build after the current one, wrapping round.
pub fn next_ritual(current: Option<Ritual>, dusk: bool) -> Option<Ritual> {
    let usable: Vec<Ritual> =
        sorted_rituals().into_iter().filter(|r| r.components().iter().all(|c| can_place(c.rune, dusk))).collect();
    let first = *usable.first()?;
    match current.and_then(|c| usable.iter().position(|r| *r == c)) {
        Some(i) if i + 1 < usable.len() => Some(usable[i + 1]),
        _ => Some(first),
    }
}

/// cycleDirection: north, east, south, west.
pub fn next_facing(f: Facing) -> Facing {
    match f {
        Facing::North => Facing::East,
        Facing::East => Facing::South,
        Facing::South => Facing::West,
        Facing::West => Facing::North,
    }
}

fn facing_name(f: Facing) -> &'static str {
    match f {
        Facing::North => "North",
        Facing::East => "East",
        Facing::South => "South",
        Facing::West => "West",
    }
}

/// The diviner's tag: `current_ritual`, `direction` (0 reads north), `activated` and the master stone it builds at.
fn diviner_ritual(tag: &Compound) -> Option<Ritual> {
    Ritual::by_id(&get_s(tag, "current_ritual"))
}

fn diviner_facing(tag: &Compound) -> Facing {
    Facing::from_3d(get_i(tag, "direction"))
}

/// What the next stone of a ritual needs (addRuneToRitual): the first component not in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextStone {
    /// Every stone stands.
    Done,
    /// A ritual stone of another rune: inscribe it.
    Inscribe(Pos, Rune),
    /// Room for a stone: place one from the inventory.
    Place(Pos, Rune),
    /// Something else is in the way.
    Blocked(Pos),
    /// This diviner can't place that rune.
    CantPlace,
}

pub fn next_stone(ritual: Ritual, facing: Facing, dusk: bool, rune_at: &impl Fn(Pos) -> Option<Rune>, replaceable: &impl Fn(Pos) -> bool) -> NextStone {
    for c in ritual.components() {
        if !can_place(c.rune, dusk) {
            return NextStone::CantPlace;
        }
        let at = c.offset(facing);
        match rune_at(at) {
            Some(r) if r == c.rune => continue,
            Some(_) => return NextStone::Inscribe(at, c.rune),
            None if replaceable(at) => return NextStone::Place(at, c.rune),
            None => return NextStone::Blocked(at),
        }
    }
    NextStone::Done
}

/// ItemRitualDiviner.use in the air, on the server: sneaking picks the next ritual, else the next turn; the
/// building stops.
pub fn diviner_use(host: &mut dyn ServerHost, player: u128, hand: Hand, dusk: bool) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let stack = orbs::held(host, player, hand)?;
    let tag = custom_data(&stack);
    let sneaking = p.entity().is_shift_key_down(&*host).unwrap_or(false);
    let message = if sneaking {
        let Some(next) = next_ritual(diviner_ritual(&tag), dusk) else { return Some(InteractionResult::Success) };
        orbs::edit_held_tag(host, player, hand, |t| {
            set_b(t, "activated", false);
            set_s(t, "current_ritual", next.id());
        });
        Text::translate(next.translation_key(), Vec::new())
    } else {
        let next = next_facing(diviner_facing(&tag));
        orbs::edit_held_tag(host, player, hand, |t| {
            set_b(t, "activated", false);
            set_i(t, "direction", next.data_3d());
        });
        Text::translate("tooltip.bloodmagic.diviner.currentDirection", vec![Text::literal(facing_name(next))])
    };
    let _ = p.action_bar(host, message);
    Some(if sneaking { InteractionResult::Success } else { InteractionResult::Pass })
}

/// ItemRitualDiviner.useOn a Master Ritual Stone, on the server: the next stone of the chosen ritual, and the
/// building goes on from the inventory tick. (Sneaking shows Java's hologram, not ported.)
pub fn diviner_use_on(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos, dusk: bool) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    if block_id(&*host, level, pos).as_deref() != Some(MASTER) {
        return Some(InteractionResult::Pass);
    }
    if p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return Some(InteractionResult::Success);
    }
    let stack = orbs::held(host, player, hand)?;
    if add_stone(host, p, level, pos, &custom_data(&stack), dusk) {
        orbs::edit_held_tag(host, player, hand, |t| {
            set_i(t, "xCoord", pos[0]);
            set_i(t, "yCoord", pos[1]);
            set_i(t, "zCoord", pos[2]);
            set_b(t, "activated", true);
        });
        particles(host, level, pos, 15);
        return Some(InteractionResult::Success);
    }
    Some(InteractionResult::Pass)
}

/// ItemRitualDiviner.inventoryTick: every 4 ticks of the player's life, the next stone; when none is left (or the
/// way is blocked, or no stone is in the inventory), the building stops.
pub fn diviner_tick(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack, dusk: bool) {
    let tag = custom_data(stack);
    if !get_b(&tag, "activated") {
        return;
    }
    let Some(p) = host.players().acting_player() else { return };
    if p.entity().tick_count(&*host).unwrap_or(1) % 4 != 0 {
        return;
    }
    let Some(level) = p.level(&*host) else { return };
    let pos = [get_i(&tag, "xCoord"), get_i(&tag, "yCoord"), get_i(&tag, "zCoord")];
    if add_stone(host, p, level, pos, &tag, dusk) {
        particles(host, level, pos, 30);
        return;
    }
    let _ = host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let mut t = editor.get(&CustomData).unwrap_or_default();
                set_b(&mut t, "activated", false);
                let _ = editor.set(&CustomData, t);
            })
            .map_err(|_| ())
    });
}

/// addRuneToRitual: one stone of the diviner's ritual placed or inscribed at the master stone `pos`.
fn add_stone(host: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, pos: Pos, tag: &Compound, dusk: bool) -> bool {
    if block_id(&*host, level, pos).as_deref() != Some(MASTER) {
        return false;
    }
    let Some(ritual) = diviner_ritual(tag) else { return false };
    let facing = diviner_facing(tag);
    let next = {
        let host = &*host;
        let replaceable = |at: Pos| level.block_state(host, offset(pos, at)).is_some_and(|s| host.block_states().replaceable(s).unwrap_or(false));
        next_stone(ritual, facing, dusk, &|at| rune_at(host, level, offset(pos, at)), &replaceable)
    };
    let flags = BlockUpdateFlags::from_bits_retain(3);
    match next {
        NextStone::Inscribe(at, rune) => {
            let Some(state) = host.block_state_id(stone_of(rune)) else { return false };
            matches!(level.set_block(host, offset(pos, at), state, flags), Ok(true))
        }
        NextStone::Place(at, rune) => {
            if !consume_stone(host, p) {
                return false;
            }
            let Some(state) = host.block_state_id(stone_of(rune)) else { return false };
            matches!(level.set_block(host, offset(pos, at), state, flags), Ok(true))
        }
        NextStone::Blocked(at) => {
            let [x, y, z] = offset(pos, at);
            let line = Text::translate(
                "chat.bloodmagic.diviner.blockedBuild",
                vec![Text::literal(x.to_string()), Text::literal(y.to_string()), Text::literal(z.to_string())],
            );
            let _ = p.action_bar(host, line);
            false
        }
        NextStone::Done | NextStone::CantPlace => false,
    }
}

/// consumeStone: one ritual stone (any rune) from the main inventory, none in creative.
fn consume_stone(host: &mut dyn ServerHost, p: PlayerRef) -> bool {
    if p.is_creative(&*host).unwrap_or(false) {
        return true;
    }
    let Some(player) = p.entity().uuid(host) else { return false };
    for slot in 0..36 {
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else { continue };
        if stone_rune(&id_of(&*host, stack.item())).is_none() {
            continue;
        }
        let resource = ItemResource::of(&stack);
        if host.transaction(|host, tx| if place.extract(host, tx, &resource, 1) == Ok(1) { Ok(()) } else { Err(()) }).is_ok() {
            return true;
        }
    }
    false
}

/// spawnParticles: happy villager sparks around the stone.
fn particles(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, count: i32) {
    let Some(key) = crate::keys().map(|k| k.happy_villager) else { return };
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    level.send_particles(host, &ParticleOptions::simple(key), None, at, [1.0, 1.0, 1.0], 0.02, count);
}

/// ItemRitualDiviner.appendHoverText: the chosen ritual; with Shift its turn and its stones by rune, else its
/// description.
pub fn diviner_tooltip(stack: &ItemStack, shift: bool, lines: &mut Vec<Text>) {
    let tag = custom_data(stack);
    let Some(ritual) = diviner_ritual(&tag) else { return };
    let base = "tooltip.bloodmagic.diviner.";
    lines.push(crate::sigils::gray(Text::translate(
        format!("{base}currentRitual"),
        vec![Text::translate(ritual.translation_key(), Vec::new())],
    )));
    if shift {
        lines.push(crate::sigils::gray(Text::translate(
            format!("{base}currentDirection"),
            vec![Text::literal(facing_name(diviner_facing(&tag)))],
        )));
        lines.push(Text::literal(""));
        let components = ritual.components();
        for (rune, key, color) in [
            (Rune::Blank, "blankRune", "gray"),
            (Rune::Water, "waterRune", "aqua"),
            (Rune::Fire, "fireRune", "red"),
            (Rune::Earth, "earthRune", "green"),
            (Rune::Air, "airRune", "white"),
            (Rune::Dusk, "duskRune", "dark_gray"),
            (Rune::Dawn, "dawnRune", "gold"),
        ] {
            let n = components.iter().filter(|c| c.rune == rune).count();
            if n > 0 {
                let mut line = Text::translate(format!("{base}{key}"), vec![Text::literal(n.to_string())]);
                line.style.color = Some(color.into());
                lines.push(line);
            }
        }
        lines.push(Text::literal(""));
        lines.push(crate::sigils::gray(Text::translate(format!("{base}totalRune"), vec![Text::literal(components.len().to_string())])));
    } else {
        lines.push(Text::literal(""));
        lines.push(crate::sigils::gray(Text::translate(format!("{}.info", ritual.translation_key()), Vec::new())));
        lines.push(Text::literal(""));
        for key in ["extraInfo", "extraExtraInfo"] {
            let mut line = Text::translate(format!("{base}{key}"), Vec::new());
            line.style.color = Some("blue".into());
            lines.push(line);
        }
    }
}

// ---- The Ritual Tinkerer (ItemRitualReader).

/// EnumRitualReaderState, in its order.
const READER_STATES: [&str; 3] = ["information", "set_area", "set_will_types"];
const READER_TIP: &str = "tooltip.bloodmagic.ritualReader.";

fn reader_state(tag: &Compound) -> usize {
    usize::try_from(get_i(tag, "ritualReaderState")).ok().filter(|&s| s < READER_STATES.len()).unwrap_or(0)
}

fn reader_pos(tag: &Compound, suffix: &str) -> Pos {
    ["x", "y", "z"].map(|a| get_i(tag, &format!("{a}Coord{suffix}")))
}

fn set_reader_pos(tag: &mut Compound, suffix: &str, p: Pos) {
    for (i, a) in ["x", "y", "z"].iter().enumerate() {
        set_i(tag, &format!("{a}Coord{suffix}"), p[i]);
    }
}

fn state_name(state: usize) -> Text {
    Text::translate(format!("{READER_TIP}{}", READER_STATES[state]), Vec::new())
}

/// ItemRitualReader.use: sneaking, the next mode.
pub fn tinkerer_use(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if !p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return None;
    }
    let stack = orbs::held(host, player, hand)?;
    let next = (reader_state(&custom_data(&stack)) + 1) % READER_STATES.len();
    orbs::edit_held_tag(host, player, hand, |tag| set_i(tag, "ritualReaderState", next as i32));
    let _ = p.tell(host, Text::translate(format!("{READER_TIP}currentState"), vec![state_name(next)]));
    Some(InteractionResult::Success)
}

fn master_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<BlockEntityRef> {
    (block_id(host, level, pos)? == MASTER).then(|| host.block_entity(level, pos)).flatten()
}

fn save_master(host: &mut dyn ServerHost, entity: BlockEntityRef, state: &MasterState) {
    let mut tag = Compound::new();
    state.write(&mut tag);
    let _ = entity.merge_data(host, tag);
}

/// ItemRitualReader.useOn on the server.
pub fn tinkerer_use_on(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let stack = orbs::held(host, player, hand)?;
    let tag = custom_data(&stack);
    let mode = reader_state(&tag);
    let sneaking = p.entity().is_shift_key_down(&*host).unwrap_or(false);
    if let Some(entity) = master_at(&*host, level, pos) {
        let mut state = MasterState::read(&entity.data(&*host).unwrap_or_default());
        orbs::edit_held_tag(host, player, hand, |tag| {
            set_reader_pos(tag, "master", pos);
            set_reader_pos(tag, "", [0; 3]);
        });
        match mode {
            0 => {
                if let Some(ritual) = state.ritual {
                    // provideInformationOfRitualToPlayer: the will rituals add a line per type.
                    let mut keys = vec![format!("{}.info", ritual.translation_key())];
                    for t in info_types(ritual) {
                        keys.push(format!("{}.{t}.info", ritual.translation_key()));
                    }
                    for key in keys {
                        let _ = p.tell(host, Text::translate(key, Vec::new()));
                    }
                }
            }
            1 => {
                let off_orb = orbs::held(host, player, Hand::Off).is_some_and(|s| orbs::orb(&id_of(&*host, s.item())).is_some());
                if sneaking && off_orb {
                    // Every range back to its default.
                    if let Some(ritual) = state.ritual {
                        state.ranges = ritual.ranges().into_iter().map(|(k, a)| (k.to_owned(), a)).collect();
                        save_master(host, entity, &state);
                    }
                } else if let Some(ritual) = state.ritual {
                    let mut range = get_s(&tag, "range");
                    if range.is_empty() || sneaking {
                        range = ritual.next_range(&range).to_owned();
                        let r = range.clone();
                        orbs::edit_held_tag(host, player, hand, |tag| set_s(tag, "range", &r));
                    }
                    if ritual.ranges().iter().any(|(k, _)| *k == range) {
                        let key = format!("{}.{range}.info", ritual.translation_key());
                        let _ = p.tell(host, Text::translate(key, Vec::new()));
                    }
                }
            }
            _ => {
                // The demon crystals on the hotbar, each type once, in slot order.
                let mut types = Vec::new();
                for slot in 0..9 {
                    let Some(s) = ItemPlace::PlayerSlot { player, slot }.with_stack(host, |s| s.project()).flatten() else { continue };
                    if let Some(t) = crate::crystal::crystal_type(&s)
                        && !types.contains(&t)
                    {
                        types.push(t);
                    }
                }
                state.will_config = types.clone();
                save_master(host, entity, &state);
                let line = if types.is_empty() {
                    Text::translate("ritual.bloodmagic.willConfig.void", Vec::new())
                } else {
                    let format = vec!["%s"; types.len()].join(", ");
                    let names = types.iter().map(|t| Text::translate(format!("tooltip.bloodmagic.currentBaseType.{}", t.name()), Vec::new())).collect();
                    Text::translate("ritual.bloodmagic.willConfig.set", vec![Text::translate(format, names)])
                };
                let _ = p.tell(host, line);
            }
        }
        return Some(InteractionResult::Fail);
    }
    if mode != 1 {
        return None;
    }
    let master = reader_pos(&tag, "master");
    if master == [0; 3] {
        return None;
    }
    let held = reader_pos(&tag, "");
    let relative = |at: Pos| -> Pos { std::array::from_fn(|k| at[k] - master[k]) };
    if held == [0; 3] {
        let first = relative(pos);
        orbs::edit_held_tag(host, player, hand, |tag| set_reader_pos(tag, "", first));
        let _ = p.action_bar(host, Text::translate("ritual.bloodmagic.blockRange.firstBlock", Vec::new()));
        return None;
    }
    if let Some(entity) = master_at(&*host, level, master) {
        let mut state = MasterState::read(&entity.data(&*host).unwrap_or_default());
        if let Some(ritual) = state.ritual {
            let second = relative(pos);
            let mut range = get_s(&tag, "range");
            if range.is_empty() {
                range = ritual.next_range(&range).to_owned();
                let r = range.clone();
                orbs::edit_held_tag(host, player, hand, |tag| set_s(tag, "range", &r));
            }
            let aura = crate::aura::chunk_will(host, master);
            let (volume, vertical, horizontal) = ritual.max_for_range(&range, &state.will_config, &aura);
            let has_range = state.ranges.iter().any(|(k, _)| *k == range);
            let result = ritual.can_modify(&range, &state.will_config, &aura, held, second);
            if result == Boundaries::Success && has_range {
                for (k, a) in &mut state.ranges {
                    if *k == range {
                        *a = Area::from_corners(held, second);
                    }
                }
                save_master(host, entity, &state);
            }
            let int = |v: i32| Text::literal(v.to_string());
            let _ = match (result, has_range) {
                (Boundaries::Success, true) => p.action_bar(host, Text::translate("ritual.bloodmagic.blockRange.success", Vec::new())),
                (Boundaries::NotWithin, _) => {
                    p.tell(host, Text::translate("ritual.bloodmagic.blockRange.tooFar", vec![int(vertical), int(horizontal)]))
                }
                (Boundaries::VolumeTooLarge, _) => p.tell(host, Text::translate("ritual.bloodmagic.blockRange.tooBig", vec![int(volume)])),
                _ => p.tell(host, Text::translate("ritual.bloodmagic.blockRange.noRange", Vec::new())),
            };
        }
    }
    orbs::edit_held_tag(host, player, hand, |tag| set_reader_pos(tag, "", [0; 3]));
    None
}

/// ItemRitualReader.appendHoverText.
pub fn tinkerer_tooltip(stack: &ItemStack, shift: bool, lines: &mut Vec<Text>) {
    let Some(tag) = stack.get(&CustomData) else { return };
    let state = reader_state(&tag);
    lines.push(crate::sigils::gray(Text::translate(format!("{READER_TIP}currentState"), vec![state_name(state)])));
    lines.push(Text::literal(""));
    let key = if shift { format!("{READER_TIP}desc.{}", READER_STATES[state]) } else { "tooltip.bloodmagic.extraInfo".to_owned() };
    lines.push(crate::sigils::gray(Text::translate(key, Vec::new())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_string_hash() {
        assert_eq!(java_hash(""), 0);
        assert_eq!(java_hash("a"), 97);
        assert_eq!(java_hash("waterRange"), "waterRange".bytes().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c))));
    }

    #[test]
    fn ranges_cycle_in_hash_order() {
        for (_, ritual) in RITUALS {
            let list = ritual.list_of_ranges();
            assert_eq!(list.len(), ritual.ranges().len());
            assert_eq!(ritual.limits().len(), ritual.ranges().len(), "{ritual:?}");
            let (Some(&first), Some(&last)) = (list.first(), list.last()) else {
                // The Crystal Split has no range.
                assert_eq!(ritual.next_range(""), "");
                continue;
            };
            assert_eq!(ritual.next_range(""), first);
            assert_eq!(ritual.next_range(last), first);
        }
    }

    #[test]
    fn range_bounds() {
        assert_eq!(Area::volume_for([0, 0, 0], [2, 0, 2]), 9);
        assert_eq!(Area::volume_for([2, 1, 2], [0, 1, 0]), 9);
        assert!(Area::corners_within([-3, 0, -3], [3, 3, 3], 3, 3));
        assert!(!Area::corners_within([-4, 0, 0], [0, 0, 0], 3, 3));
        assert_eq!(Area::from_corners([1, 2, 3], [-1, 0, 5]), Area { min: [-1, 0, 3], max: [2, 3, 6] });
        let none = crate::aura::Holder::default();
        assert_eq!(Ritual::Water.can_modify("waterRange", &[], &none, [-1, 1, -1], [1, 1, 1]), Boundaries::Success);
        assert_eq!(Ritual::Water.can_modify("waterRange", &[], &none, [-2, 1, -1], [1, 1, 1]), Boundaries::VolumeTooLarge);
        let mut d = crate::aura::Holder::default();
        d.will[2] = 100.0;
        assert_eq!(Ritual::Lava.max_for_range("lavaRange", &[WillType::Destructive], &d), (9 + 31, 13, 13));
        assert_eq!(Ritual::Lava.max_for_range("lavaRange", &[], &d), (9, 3, 3));
    }

    #[test]
    fn components_turn() {
        let c = Component { offset: [2, -1, 4], rune: Rune::Water };
        assert_eq!(c.offset(Facing::North), [2, -1, 4]);
        assert_eq!(c.offset(Facing::East), [-4, -1, 2]);
        assert_eq!(c.offset(Facing::South), [-2, -1, -4]);
        assert_eq!(c.offset(Facing::West), [4, -1, -2]);
    }

    #[test]
    fn ritual_shapes() {
        assert_eq!(Ritual::Water.components().len(), 4);
        assert_eq!(Ritual::Jumping.components().len(), 12);
        // 4 + 4 + 4 + 4 + 8 + 8 + 4.
        assert_eq!(Ritual::WellOfSuffering.components().len(), 36);
        // 4 + 4 + 4 + 8 + 8 + 8 + 4.
        assert_eq!(Ritual::FeatheredKnife.components().len(), 40);
        assert_eq!(Ritual::Zephyr.components().len(), 12);
        assert_eq!(Ritual::FullStomach.components().len(), 28);
        assert_eq!(Ritual::Placer.components().len(), 12);
        assert_eq!(Ritual::Felling.components().len(), 8);
        assert_eq!(Ritual::Magnetism.components().len(), 16);
        // 6 + 6 + 8 + 4 + 8 + 8 + 4.
        assert_eq!(Ritual::Regeneration.components().len(), 44);
        assert_eq!(Ritual::Speed.components().len(), 9);
        assert_eq!(Ritual::GreenGrove.components().len(), 8);
        assert_eq!(Ritual::Lava.components().len(), 4);
        assert_eq!(Ritual::Harvest.components().len(), 24);
        assert_eq!(Ritual::Ellipsoid.components().len(), 36);
        assert_eq!(Ritual::Sphere.components().len(), 16);
        assert_eq!(Ritual::AnimalGrowth.components().len(), 16);
        assert_eq!(aged_up(-24000), -23900);
        assert_eq!(aged_up(-50), 0);
    }

    #[test]
    fn second_batch_shapes() {
        // 4 + 4 + 8 + 4 + 8 + 4 + 4 + 4 + 4 + 4 + 12 + 8 + 4 + 4 + 24.
        assert_eq!(Ritual::Condor.components().len(), 100);
        // 4 + 4 + 4 + 4 + 4 + 8 + 4 + 4 + 8.
        assert_eq!(Ritual::CrystalHarvest.components().len(), 44);
        assert_eq!(Ritual::ForsakenSoul.components().len(), 44);
        assert_eq!(Ritual::Grounding.components().len(), 12);
        // Java's duplicates kept: 4 + 4 + 8 + 8 + 4 + 4 + 4 + 4 + 4 + 4 + 8 + 8.
        let void = Ritual::YawningVoid.components();
        assert_eq!(void.len(), 64);
        assert_eq!(void.iter().map(|c| c.offset).collect::<std::collections::HashSet<_>>().len(), 48);
        assert_eq!(Ritual::Crushing.components().len(), 16);
        assert_eq!(Ritual::Geode.components().len(), 12);
        assert_eq!(Ritual::CrystalSplit.components().len(), 20);
        // Each stands on its own stones and is the one found there.
        for r in [Ritual::Condor, Ritual::CrystalHarvest, Ritual::ForsakenSoul, Ritual::Grounding, Ritual::YawningVoid, Ritual::Crushing, Ritual::Geode, Ritual::CrystalSplit] {
            let world = built(r, Facing::North);
            assert_eq!(find(&|p| world.get(&p).copied()).map(|(f, _)| f), Some(r), "{r:?}");
        }
    }

    #[test]
    fn second_batch_numbers() {
        assert_eq!(Ritual::Condor.crystal_and_cost(), (0, 1_000_000));
        assert_eq!(Ritual::Geode.crystal_and_cost(), (0, 50_000));
        assert_eq!(Ritual::CrystalSplit.refresh_time(), 20);
        assert_eq!(Ritual::Crushing.refresh_time(), 40);
        // The Condor's two-corner range: 20 x 30 x 20.
        let flight = Ritual::Condor.ranges()[0].1;
        assert_eq!(flight.volume(), 12_000);
        // Grounding's 21 x 30 x 21 is under 20000: 1 LP.
        let s = MasterState { ritual: Some(Ritual::Grounding), ranges: vec![("groundingRange".into(), Ritual::Grounding.ranges()[0].1)], ..MasterState::default() };
        assert_eq!(refresh_cost(Ritual::Grounding, &s), 1);
        let big = MasterState { ranges: vec![("groundingRange".into(), Area::sized([-50, 0, -50], 101, 30, 101))], ..s };
        assert_eq!(refresh_cost(Ritual::Grounding, &big), 30);
        assert_eq!(Ritual::Geode.limits()[0], (81, 15, 15));
        assert_eq!(void_refresh(0.0), 10);
        assert_eq!(void_refresh(50.0), 5);
        assert_eq!(void_refresh(500.0), 1);
        assert_eq!(crushing_refresh(0.04), 40);
        assert_eq!(crushing_refresh(100.0), 20);
        // The crystal split turns with the ritual: east puts vengeful on the east side.
        assert_eq!(split_sides(Facing::North)[0], [0, 0, -1]);
        assert_eq!(split_sides(Facing::East)[0], [1, 0, 0]);
        assert_eq!(split_sides(Facing::West), [[-1, 0, 0], [0, 0, -1], [1, 0, 0], [0, 0, 1]]);
        assert_eq!(info_types(Ritual::YawningVoid).len(), 3);
        assert!(info_types(Ritual::CrystalSplit).is_empty());
    }

    #[test]
    fn living_armour_rituals() {
        // 4 + 4 + 8 + 4 + 4 + 4 + 4 + 16.
        assert_eq!(Ritual::ArmourEvolve.components().len(), 48);
        assert_eq!(Ritual::UpgradeRemove.components().len(), 48);
        // 6 + 3 + 2 * 22.
        assert_eq!(Ritual::Downgrade.components().len(), 53);
        for r in [Ritual::ArmourEvolve, Ritual::UpgradeRemove, Ritual::Downgrade] {
            let world = built(r, Facing::East);
            assert_eq!(find(&|p| world.get(&p).copied()).map(|(f, _)| f), Some(r), "{r:?}");
            assert_eq!(r.refresh_time(), 1);
        }
        assert_eq!(Ritual::ArmourEvolve.crystal_and_cost(), (0, 50_000));
        assert_eq!(Ritual::UpgradeRemove.crystal_and_cost(), (0, 25_000));
        assert_eq!(Ritual::Downgrade.crystal_and_cost(), (0, 10_000));
        assert_eq!(Ritual::ArmourEvolve.ranges(), vec![("fillRange", Area { min: [0, 1, 0], max: [1, 3, 1] })]);
        assert_eq!(Ritual::Downgrade.ranges()[0].1, Area { min: [-1, 0, -1], max: [2, 3, 2] });
        // A scrap gives what is needed and keeps the rest; a tome gives everything.
        assert_eq!(drain_points(PointsItem::Scrap, 30, 12), (12, 18));
        assert_eq!(drain_points(PointsItem::Scrap, 5, 12), (5, 0));
        assert_eq!(drain_points(PointsItem::Tome, 30, 12), (30, 0));
    }

    #[test]
    fn rectangle_iterator_walks_x_then_z() {
        let a = Area::sized([0, 0, 0], 2, 2, 2);
        assert_eq!(&a.walk([0, 0, 0])[..3], &[[0, 0, 0], [1, 0, 0], [0, 0, 1]]);
        assert_eq!(a.walk([0, 0, 0]).len(), 8);
    }

    #[test]
    fn yawning_void_keeps_its_place() {
        let s = MasterState { ritual: Some(Ritual::YawningVoid), last_pos: Some([1, -2, 0]), refresh: Some(7), ..MasterState::default() };
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        let back = MasterState::read(&nbt);
        assert_eq!((back.last_pos, back.refresh), (Some([1, -2, 0]), Some(7)));
    }

    fn built(ritual: Ritual, facing: Facing) -> HashMap<Pos, Rune> {
        ritual.components().iter().map(|c| (c.offset(facing), c.rune)).collect()
    }

    #[test]
    fn the_first_ritual_by_id_that_stands() {
        let world = built(Ritual::Water, Facing::North);
        assert_eq!(find(&|p| world.get(&p).copied()), Some((Ritual::Water, Facing::South)));
        let world = built(Ritual::WellOfSuffering, Facing::East);
        let (r, f) = find(&|p| world.get(&p).copied()).expect("stands");
        assert_eq!(r, Ritual::WellOfSuffering);
        assert!(stands(r, f, &|p| world.get(&p).copied()));
        // A missing stone stops it standing.
        let mut world = built(Ritual::Jumping, Facing::North);
        world.remove(&[1, 1, 1]);
        assert_eq!(find(&|p| world.get(&p).copied()), None);
    }

    #[test]
    fn areas() {
        let a = Area::cube([0, 1, 0], 1);
        assert_eq!(a.positions([5, 5, 5]), vec![[5, 6, 5]]);
        let b = Area::sized([-1, 1, -1], 3, 1, 3);
        // y, then x, then z.
        assert_eq!(&b.positions([0, 0, 0])[..3], &[[-1, 1, -1], [-1, 1, 0], [-1, 1, 1]]);
        assert_eq!(Area::sized([0, 0, 0], 1, 5, 1).height(), 5);
        let mut t = Compound::new();
        b.write(&mut t);
        assert_eq!(get_i(&t, "yCoordmax"), 2);
        assert_eq!(Area::read(&t), b);
    }

    #[test]
    fn master_state_round_trips() {
        let s = MasterState {
            owner: Some(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
            ritual: Some(Ritual::Jumping),
            ranges: Ritual::Jumping.ranges().into_iter().map(|(k, a)| (k.to_owned(), a)).collect(),
            active: true,
            redstoned: false,
            active_time: 41,
            facing: Facing::West,
            food_level: 0,
            stored_saturation: 0.0,
            last_pos: None,
            will_config: vec![WillType::Corrosive, WillType::Steadfast],
            refresh: None,
        };
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        assert_eq!(get_s(&nbt, "currentRitual"), "jumping");
        assert_eq!(get_i(&nbt, "direction"), 4);
        assert_eq!(MasterState::read(&nbt), s);
    }

    #[test]
    fn magnetism_keeps_its_place() {
        let s = MasterState { ritual: Some(Ritual::Magnetism), last_pos: Some([3, -7, -2]), ..MasterState::default() };
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        assert_eq!(MasterState::read(&nbt).last_pos, Some([3, -7, -2]));
        // Never run: none saved, none read.
        let mut nbt = Compound::new();
        MasterState { ritual: Some(Ritual::Sphere), ..MasterState::default() }.write(&mut nbt);
        assert_eq!(MasterState::read(&nbt).last_pos, None);
        assert_eq!(magnet_radius("minecraft:gold_block"), 15);
    }

    #[test]
    fn ellipsoid_shapes() {
        let r = [10.0, 10.0, 10.0];
        assert!(in_ellipsoid(r, [0.0, 0.0, 0.0]));
        assert!(in_ellipsoid(r, [10.0, 0.0, 0.0]));
        assert!(!in_ellipsoid(r, [11.0, 0.0, 0.0]));
        // The centre is inside, not on the shell; the edge is on it.
        assert!(!on_shell(r, [0.0, 0.0, 0.0]));
        assert!(on_shell(r, [10.0, 0.0, 0.0]));
        assert_eq!(reach(Area { min: [-16, -35, -16], max: [17, -2, 17] }), [16, 16, 35, -3, 16, 16]);
    }

    #[test]
    fn full_stomach_keeps_its_food() {
        let s = MasterState { ritual: Some(Ritual::FullStomach), food_level: 5, stored_saturation: 0.6, ..MasterState::default() };
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        let back = MasterState::read(&nbt);
        assert_eq!((back.food_level, back.stored_saturation), (5, 0.6));
    }

    #[test]
    fn redstone_pauses_and_resumes() {
        let mut s = MasterState { ritual: Some(Ritual::WellOfSuffering), active: true, ..MasterState::default() };
        assert_eq!(update(&mut s, false), Update::Perform(Ritual::WellOfSuffering));
        for _ in 1..25 {
            assert_eq!(update(&mut s, false), Update::Nothing);
        }
        assert_eq!(update(&mut s, false), Update::Perform(Ritual::WellOfSuffering));
        assert_eq!(update(&mut s, true), Update::Nothing);
        assert!(!s.active && s.redstoned);
        assert_eq!(update(&mut s, true), Update::Nothing);
        // Power gone: running again, counting on.
        let t = s.active_time;
        update(&mut s, false);
        assert!(s.active && !s.redstoned);
        assert_eq!(s.active_time, t + 1);
    }

    #[test]
    fn diviner_cycles() {
        // Sorted by stone count (ties by id): water 4, jumping, placer and zephyr 12, full stomach 28, well 36,
        // feathered knife 40.
        assert_eq!(
            sorted_rituals(),
            vec![
                Ritual::Lava,
                Ritual::Water,
                Ritual::Felling,
                Ritual::GreenGrove,
                Ritual::Speed,
                Ritual::Geode,
                Ritual::Grounding,
                Ritual::Jumping,
                Ritual::Placer,
                Ritual::Zephyr,
                Ritual::AnimalGrowth,
                Ritual::Crushing,
                Ritual::Magnetism,
                Ritual::Sphere,
                Ritual::CrystalSplit,
                Ritual::Harvest,
                Ritual::FullStomach,
                Ritual::Ellipsoid,
                Ritual::WellOfSuffering,
                Ritual::FeatheredKnife,
                Ritual::CrystalHarvest,
                Ritual::ForsakenSoul,
                Ritual::Regeneration,
                Ritual::ArmourEvolve,
                Ritual::UpgradeRemove,
                Ritual::Downgrade,
                Ritual::YawningVoid,
                Ritual::Condor
            ]
        );
        // The plain diviner can't place dusk stones: the Well and the Knife need them.
        assert_eq!(next_ritual(None, false), Some(Ritual::Lava));
        assert_eq!(next_ritual(Some(Ritual::Lava), false), Some(Ritual::Water));
        assert_eq!(next_ritual(Some(Ritual::Water), false), Some(Ritual::Felling));
        assert_eq!(next_ritual(Some(Ritual::Felling), false), Some(Ritual::GreenGrove));
        // Speed needs a dusk stone: the plain diviner goes from Green Grove to the Geode, then past Grounding.
        assert_eq!(next_ritual(Some(Ritual::GreenGrove), false), Some(Ritual::Geode));
        assert_eq!(next_ritual(Some(Ritual::Geode), false), Some(Ritual::Jumping));
        assert_eq!(next_ritual(Some(Ritual::GreenGrove), true), Some(Ritual::Speed));
        assert_eq!(next_ritual(Some(Ritual::Jumping), false), Some(Ritual::Placer));
        assert_eq!(next_ritual(Some(Ritual::FullStomach), false), Some(Ritual::Lava));
        assert_eq!(next_ritual(Some(Ritual::FullStomach), true), Some(Ritual::Ellipsoid));
        assert_eq!(next_ritual(Some(Ritual::Ellipsoid), true), Some(Ritual::WellOfSuffering));
        assert_eq!(next_ritual(Some(Ritual::FeatheredKnife), true), Some(Ritual::CrystalHarvest));
        assert_eq!(next_ritual(Some(Ritual::Regeneration), true), Some(Ritual::ArmourEvolve));
        assert_eq!(next_ritual(Some(Ritual::Downgrade), true), Some(Ritual::YawningVoid));
        assert_eq!(next_ritual(Some(Ritual::Condor), true), Some(Ritual::Lava));
        assert_eq!(next_facing(Facing::West), Facing::North);
    }

    #[test]
    fn diviner_builds_stone_by_stone() {
        let mut world: HashMap<Pos, Rune> = HashMap::new();
        let air = |_: Pos| true;
        let first = Ritual::Water.components()[0].offset(Facing::North);
        assert_eq!(next_stone(Ritual::Water, Facing::North, false, &|p| world.get(&p).copied(), &air), NextStone::Place(first, Rune::Water));
        world.insert(first, Rune::Fire);
        assert_eq!(next_stone(Ritual::Water, Facing::North, false, &|p| world.get(&p).copied(), &air), NextStone::Inscribe(first, Rune::Water));
        for c in Ritual::Water.components() {
            world.insert(c.offset(Facing::North), c.rune);
        }
        assert_eq!(next_stone(Ritual::Water, Facing::North, false, &|p| world.get(&p).copied(), &air), NextStone::Done);
        assert_eq!(next_stone(Ritual::Jumping, Facing::North, false, &|_| None, &|_| false), NextStone::Blocked([1, -1, 1]));
        assert_eq!(next_stone(Ritual::FeatheredKnife, Facing::North, false, &|_| None, &air), NextStone::CantPlace);
    }
}
