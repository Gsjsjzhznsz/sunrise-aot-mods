//! Game-independent rules: every formula and decision of the spec, written over small world views so the same
//! code runs in the game and in the unit tests (tests.md).

pub mod config;
pub mod devices;
pub mod displacer;
pub mod eclipse;
pub mod energy;
pub mod fusion;
pub mod generator;
pub mod grinder;
pub mod harvest;
pub mod items;
pub mod magnet;
pub mod materials;
pub mod modules;
pub mod nodes;
pub mod pylon;
pub mod reactor;
pub mod shield;
pub mod souls;
pub mod spawner;
pub mod chest;
pub mod extractor;
pub mod placed;
pub mod vault;
pub mod warden;
pub mod warden_ai;
mod vault_layouts;

use std::ops::{Add, Mul, Sub};

/// A block position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Pos { x, y, z }
    }
    pub fn dist_sq(self, o: Pos) -> i64 {
        let d = self - o;
        d.x as i64 * d.x as i64 + d.y as i64 * d.y as i64 + d.z as i64 * d.z as i64
    }
    pub fn chebyshev(self, o: Pos) -> i32 {
        let d = self - o;
        d.x.abs().max(d.y.abs()).max(d.z.abs())
    }
    pub fn offset(self, d: Dir) -> Pos {
        self + d.offset()
    }
}

impl Add for Pos {
    type Output = Pos;
    fn add(self, o: Pos) -> Pos {
        Pos::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for Pos {
    type Output = Pos;
    fn sub(self, o: Pos) -> Pos {
        Pos::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<i32> for Pos {
    type Output = Pos;
    fn mul(self, k: i32) -> Pos {
        Pos::new(self.x * k, self.y * k, self.z * k)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// Two unit vectors spanning the plane normal to this axis.
    pub fn plane(self) -> (Pos, Pos) {
        match self {
            Axis::X => (Pos::new(0, 1, 0), Pos::new(0, 0, 1)),
            Axis::Y => (Pos::new(1, 0, 0), Pos::new(0, 0, 1)),
            Axis::Z => (Pos::new(1, 0, 0), Pos::new(0, 1, 0)),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }
    pub fn from_name(s: &str) -> Option<Axis> {
        match s {
            "x" => Some(Axis::X),
            "y" => Some(Axis::Y),
            "z" => Some(Axis::Z),
            _ => None,
        }
    }
}

/// The six directions, in the game's order (down, up, north, south, west, east).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Dir {
    pub const ALL: [Dir; 6] = [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East];
    pub fn offset(self) -> Pos {
        match self {
            Dir::Down => Pos::new(0, -1, 0),
            Dir::Up => Pos::new(0, 1, 0),
            Dir::North => Pos::new(0, 0, -1),
            Dir::South => Pos::new(0, 0, 1),
            Dir::West => Pos::new(-1, 0, 0),
            Dir::East => Pos::new(1, 0, 0),
        }
    }
    pub fn axis(self) -> Axis {
        match self {
            Dir::Down | Dir::Up => Axis::Y,
            Dir::North | Dir::South => Axis::Z,
            Dir::West | Dir::East => Axis::X,
        }
    }
    pub fn opposite(self) -> Dir {
        match self {
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }
    pub fn name(self) -> &'static str {
        ["down", "up", "north", "south", "west", "east"][self as usize]
    }
    pub fn from_name(s: &str) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| d.name() == s)
    }
    /// Clockwise about the vertical axis (seen from above): north -> east -> south -> west.
    pub fn rotate_cw(self) -> Dir {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
            d => d,
        }
    }
    /// The cardinal direction nearest to a vector (largest component; ties: y, then z, then x).
    pub fn nearest(v: (f64, f64, f64)) -> Dir {
        let (x, y, z) = v;
        if y.abs() >= x.abs() && y.abs() >= z.abs() {
            if y >= 0.0 { Dir::Up } else { Dir::Down }
        } else if z.abs() >= x.abs() {
            if z >= 0.0 { Dir::South } else { Dir::North }
        } else if x >= 0.0 {
            Dir::East
        } else {
            Dir::West
        }
    }
}

/// Material tiers 0..3 (02-tiers.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    Solarium = 0,
    Corona = 1,
    Radiant = 2,
    Eclipse = 3,
}

impl Tier {
    pub const ALL: [Tier; 4] = [Tier::Solarium, Tier::Corona, Tier::Radiant, Tier::Eclipse];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        ["solarium", "corona", "radiant", "eclipse"][self as usize]
    }
    pub fn from_name(s: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.name() == s)
    }
    pub fn from_index(i: usize) -> Option<Tier> {
        Tier::ALL.get(i).copied()
    }
    /// Shield colour (02).
    pub fn shield_colour(self) -> u32 {
        [0x0080CC, 0x8C00A5, 0xFF9000, 0xBF0C0C][self as usize]
    }
    /// Name colour: white, blue, gold, dark purple.
    pub fn name_colour(self) -> u32 {
        [0xFFFFFF, 0x5555FF, 0xFFAA00, 0xAA00AA][self as usize]
    }
}

/// A small deterministic random source for the rules that roll dice (tests seed it; the game seeds per use).
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0.max(1);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    /// Uniform in [0, 1).
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Uniform integer in [lo, hi].
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next_u64() % (hi - lo + 1) as u64) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions() {
        assert_eq!(Dir::North.rotate_cw(), Dir::East);
        assert_eq!(Dir::nearest((0.2, -3.0, 1.0)), Dir::Down);
        assert_eq!(Dir::nearest((-5.0, 0.0, 1.0)), Dir::West);
        for d in Dir::ALL {
            assert_eq!(d.opposite().opposite(), d);
            assert_eq!(Dir::from_name(d.name()), Some(d));
        }
    }
}
