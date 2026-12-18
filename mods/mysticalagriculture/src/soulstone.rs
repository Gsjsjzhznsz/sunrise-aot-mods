//! `SoulstoneFeature.place`/`doPlace` ported in upstream's draw order, with no game types (glue: `crate::worldgen`).

use mod_api::Registrar;
use mod_api::mth;

/// The soulium ore block a matched block becomes at [`SOULIUM_CHANCE`].
pub(crate) const SOULIUM_ORE: &str = "mysticalagriculture:soulium_ore";
/// `ModConfigs.SOULIUM_ORE_CHANCE`'s default: the chance that a placed block is soulium ore.
pub(crate) const SOULIUM_CHANCE: f64 = 0.05;

/// The random draws the feature makes, with vanilla `RandomSource`'s names and ranges.
pub(crate) trait Draws {
    /// `nextFloat()`: in `[0, 1)`.
    fn next_float(&mut self) -> f32;
    /// `nextInt(bound)`: in `0..bound`.
    fn next_int_bound(&mut self, bound: i32) -> i32;
    /// `nextDouble()`: in `[0, 1)`.
    fn next_double(&mut self) -> f64;
}

/// What the feature reads and writes in the level.
pub(crate) trait Ground {
    /// What a matched target places.
    type State: Copy;
    /// `getHeight(OCEAN_FLOOR_WG, x, z)`, or `None` where the level cannot answer.
    fn surface(&mut self, x: i32, z: i32) -> Option<i32>;
    /// The state of the first target whose test passes for the block at `pos`; `None` when none does.
    fn target(&mut self, pos: [i32; 3]) -> Option<Self::State>;
    /// `setBlock(pos, …, 2)`.
    fn place(&mut self, pos: [i32; 3], block: Placed<Self::State>);
}

/// What one matched block becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placed<S> {
    /// Soulium ore, drawn under [`SOULIUM_CHANCE`].
    Soulium,
    /// The matched target's own state.
    Target(S),
}

/// The blob's write-zone box, as `place` computes it: `[min, min + span]` on each axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Footprint {
    /// `k`, `l`, `i1`: the lowest corner.
    pub(crate) min: [i32; 3],
    /// `j1`: the X and Z span.
    pub(crate) width: i32,
    /// `k1`: the Y span.
    pub(crate) height: i32,
}

impl Footprint {
    /// Whether `pos` lies in `[k, k+j1] × [l, l+k1] × [i1, i1+j1]`.
    #[cfg(test)]
    fn contains(self, [x, y, z]: [i32; 3]) -> bool {
        let [kx, ky, kz] = self.min;
        (kx..=kx + self.width).contains(&x)
            && (ky..=ky + self.height).contains(&y)
            && (kz..=kz + self.width).contains(&z)
    }
}

/// `Mth.ceil(float)`.
fn ceil(value: f32) -> i32 {
    let truncated = value as i32;
    if value > truncated as f32 {
        truncated + 1
    } else {
        truncated
    }
}

/// `Mth.floor(double)`.
fn floor(value: f64) -> i32 {
    let truncated = value as i32;
    if value < f64::from(truncated) {
        truncated - 1
    } else {
        truncated
    }
}

/// `Mth.lerp(delta, start, end)`.
fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

/// `SoulstoneFeature.place`: whether any block matched; refuses after three draws if no column reaches the floor.
pub(crate) fn blob<W: Draws + Ground>(world: &mut W, origin: [i32; 3], size: i32) -> bool {
    let [x, y, z] = origin;
    let angle = world.next_float() * std::f32::consts::PI;
    let spread = size as f32 / 8.0;
    let (sin, cos) = (mth::sin(f64::from(angle)), mth::cos(f64::from(angle)));
    let ends = Ends {
        x: [
            f64::from(x as f32 + sin * spread),
            f64::from(x as f32 - sin * spread),
        ],
        z: [
            f64::from(z as f32 + cos * spread),
            f64::from(z as f32 - cos * spread),
        ],
        y: [
            f64::from(y + world.next_int_bound(3) - 2),
            f64::from(y + world.next_int_bound(3) - 2),
        ],
    };
    let footprint = footprint(origin, size);
    let [min_x, min_y, min_z] = footprint.min;
    for column_x in min_x..=min_x + footprint.width {
        for column_z in min_z..=min_z + footprint.width {
            if world
                .surface(column_x, column_z)
                .is_some_and(|surface| min_y <= surface)
            {
                return fill(world, size, ends, footprint);
            }
        }
    }
    false
}

/// The box [`blob`] computes for `origin` and `size`; no draw decides it.
pub(crate) fn footprint([x, y, z]: [i32; 3], size: i32) -> Footprint {
    let reach = ceil(size as f32 / 8.0);
    let pad = ceil((size as f32 / 16.0 * 2.0 + 1.0) / 2.0);
    Footprint {
        min: [x - reach - pad, y - 2 - pad, z - reach - pad],
        width: 2 * (reach + pad),
        height: 2 * (2 + pad),
    }
}

/// The blob's two end points on each axis (`d0`..`d5`).
#[derive(Clone, Copy)]
struct Ends {
    x: [f64; 2],
    y: [f64; 2],
    z: [f64; 2],
}

/// One blob step: its centre and radius, a negative radius once a larger step swallows it.
#[derive(Clone, Copy)]
struct Sphere {
    centre: [f64; 3],
    radius: f64,
}

/// `SoulstoneFeature.doPlace`: the spheres along the blob, pruned, then every matched block inside them written once.
fn fill<W: Draws + Ground>(world: &mut W, size: i32, ends: Ends, footprint: Footprint) -> bool {
    let mut spheres: Vec<Sphere> = (0..size)
        .map(|step| {
            let t = step as f32 / size as f32;
            let at = f64::from(t);
            let scale = world.next_double() * f64::from(size) / 16.0;
            let radius = (f64::from(mth::sin(f64::from(std::f32::consts::PI * t)) + 1.0) * scale
                + 1.0)
                / 2.0;
            Sphere {
                centre: [
                    lerp(at, ends.x[0], ends.x[1]),
                    lerp(at, ends.y[0], ends.y[1]),
                    lerp(at, ends.z[0], ends.z[1]),
                ],
                radius,
            }
        })
        .collect();

    for first in 0..spheres.len().saturating_sub(1) {
        if spheres[first].radius <= 0.0 {
            continue;
        }
        for second in first + 1..spheres.len() {
            if spheres[second].radius <= 0.0 {
                continue;
            }
            let [a, b] = [spheres[first], spheres[second]];
            let [dx, dy, dz] = [0, 1, 2].map(|axis| a.centre[axis] - b.centre[axis]);
            let dr = a.radius - b.radius;
            if dr * dr > dx * dx + dy * dy + dz * dz {
                if dr > 0.0 {
                    spheres[second].radius = -1.0;
                } else {
                    spheres[first].radius = -1.0;
                }
            }
        }
    }

    let Footprint {
        min: [min_x, min_y, min_z],
        width,
        height,
    } = footprint;
    let mut seen = Seen::default();
    let mut matched = 0_u32;
    for sphere in spheres {
        let radius = sphere.radius;
        if radius < 0.0 {
            continue;
        }
        let [cx, cy, cz] = sphere.centre;
        let low = [
            floor(cx - radius).max(min_x),
            floor(cy - radius).max(min_y),
            floor(cz - radius).max(min_z),
        ];
        let high = [
            floor(cx + radius).max(low[0]),
            floor(cy + radius).max(low[1]),
            floor(cz + radius).max(low[2]),
        ];
        for bx in low[0]..=high[0] {
            let dx = (f64::from(bx) + 0.5 - cx) / radius;
            if dx * dx >= 1.0 {
                continue;
            }
            for by in low[1]..=high[1] {
                let dy = (f64::from(by) + 0.5 - cy) / radius;
                if dx * dx + dy * dy >= 1.0 {
                    continue;
                }
                for bz in low[2]..=high[2] {
                    let dz = (f64::from(bz) + 0.5 - cz) / radius;
                    if dx * dx + dy * dy + dz * dz >= 1.0 {
                        continue;
                    }
                    // Upstream's index strides by the span, not span + 1, so two cells can share a bit; kept.
                    let index = bx - min_x + (by - min_y) * width + (bz - min_z) * width * height;
                    if !seen.insert(index) {
                        continue;
                    }
                    let pos = [bx, by, bz];
                    if let Some(state) = world.target(pos) {
                        let block = if world.next_double() < SOULIUM_CHANCE {
                            Placed::Soulium
                        } else {
                            Placed::Target(state)
                        };
                        world.place(pos, block);
                        matched += 1;
                    }
                }
            }
        }
    }
    matched > 0
}

/// `java.util.BitSet` over the non-negative indexes `fill` computes, growing as it is set.
#[derive(Default)]
struct Seen(Vec<u64>);

impl Seen {
    /// Set `index`; whether it was clear before.
    fn insert(&mut self, index: i32) -> bool {
        let index = usize::try_from(index).expect("indexes start at the footprint's corner");
        let (word, bit) = (index / 64, 1_u64 << (index % 64));
        if word >= self.0.len() {
            self.0.resize(word + 1, 0);
        }
        let clear = self.0[word] & bit == 0;
        self.0[word] |= bit;
        clear
    }
}

/// Nothing to register: the feature type is registered by [`crate::worldgen`].
pub(crate) fn register(_: &mut dyn Registrar) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};

    /// One draw the feature made, in order.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Draw {
        Float,
        Int(i32),
        Double,
    }

    /// `java.util.Random`, as `LegacyRandomSource` draws.
    struct JavaRandom(i64);

    impl JavaRandom {
        fn new(seed: i64) -> Self {
            Self((seed ^ 0x5_DEEC_E66D) & ((1 << 48) - 1))
        }

        fn next(&mut self, bits: u32) -> i32 {
            self.0 = (self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB)) & ((1 << 48) - 1);
            (self.0 >> (48 - bits)) as i32
        }
    }

    /// Where draws come from: a script of values, or a seeded Java random.
    enum Source {
        Script(VecDeque<f64>),
        Java(JavaRandom),
    }

    /// A level of one block kind, a flat surface and a log of every draw and write.
    struct Level {
        source: Source,
        draws: Vec<Draw>,
        surface: Option<i32>,
        is_target: fn([i32; 3]) -> bool,
        writes: Vec<([i32; 3], Placed<char>)>,
    }

    impl Level {
        fn scripted(values: impl IntoIterator<Item = f64>) -> Self {
            Self {
                source: Source::Script(values.into_iter().collect()),
                draws: Vec::new(),
                surface: Some(i32::MAX),
                is_target: |_| true,
                writes: Vec::new(),
            }
        }

        fn seeded(seed: i64) -> Self {
            Self {
                source: Source::Java(JavaRandom::new(seed)),
                ..Self::scripted([])
            }
        }

        fn scripted_value(&mut self) -> f64 {
            match &mut self.source {
                Source::Script(values) => values.pop_front().unwrap_or(0.5),
                Source::Java(_) => unreachable!("only a scripted level asks for a script value"),
            }
        }

        fn written(&self) -> HashMap<[i32; 3], Placed<char>> {
            self.writes.iter().copied().collect()
        }

        fn soulium(&self) -> usize {
            self.writes
                .iter()
                .filter(|(_, block)| *block == Placed::Soulium)
                .count()
        }
    }

    impl Draws for Level {
        fn next_float(&mut self) -> f32 {
            self.draws.push(Draw::Float);
            match &mut self.source {
                Source::Java(random) => random.next(24) as f32 / (1 << 24) as f32,
                Source::Script(_) => self.scripted_value() as f32,
            }
        }

        fn next_int_bound(&mut self, bound: i32) -> i32 {
            self.draws.push(Draw::Int(bound));
            match &mut self.source {
                Source::Java(random) => loop {
                    let bits = random.next(31);
                    let value = bits % bound;
                    if bits - value + (bound - 1) >= 0 {
                        break value;
                    }
                },
                Source::Script(_) => (self.scripted_value() * f64::from(bound)) as i32,
            }
        }

        fn next_double(&mut self) -> f64 {
            self.draws.push(Draw::Double);
            match &mut self.source {
                Source::Java(random) => {
                    let high = i64::from(random.next(26)) << 27;
                    (high + i64::from(random.next(27))) as f64 / (1_u64 << 53) as f64
                }
                Source::Script(_) => self.scripted_value(),
            }
        }
    }

    impl Ground for Level {
        type State = char;

        fn surface(&mut self, _: i32, _: i32) -> Option<i32> {
            self.surface
        }

        fn target(&mut self, pos: [i32; 3]) -> Option<char> {
            (self.is_target)(pos).then_some('s')
        }

        fn place(&mut self, pos: [i32; 3], block: Placed<char>) {
            self.writes.push((pos, block));
        }
    }

    const ORIGIN: [i32; 3] = [8, 64, -8];

    #[test]
    fn the_draws_are_the_angle_two_heights_one_per_step_then_one_per_match() {
        let size = 64;
        let mut level = Level::seeded(42);
        assert!(blob(&mut level, ORIGIN, size));
        let steps = usize::try_from(size).unwrap();
        assert_eq!(level.draws[..3], [Draw::Float, Draw::Int(3), Draw::Int(3)]);
        assert!(
            level.draws[3..3 + steps]
                .iter()
                .all(|draw| *draw == Draw::Double)
        );
        assert_eq!(level.draws.len(), 3 + steps + level.writes.len());
        assert!(
            level.draws[3 + steps..]
                .iter()
                .all(|draw| *draw == Draw::Double)
        );
    }

    #[test]
    fn every_write_is_inside_the_footprint_and_no_block_is_written_twice() {
        for (seed, size) in [(1, 64), (2, 64), (3, 8), (4, 1), (5, 33)] {
            let mut level = Level::seeded(seed);
            blob(&mut level, ORIGIN, size);
            let footprint = footprint(ORIGIN, size);
            for (pos, _) in &level.writes {
                assert!(footprint.contains(*pos), "{pos:?} outside {footprint:?}");
            }
            assert_eq!(level.written().len(), level.writes.len(), "seed {seed}");
        }
    }

    #[test]
    fn the_footprint_matches_upstream_for_size_64() {
        // f1 = 8, i = ceil(4.5) = 5: k = x - 13, l = y - 7, j1 = 26, k1 = 14.
        assert_eq!(
            footprint(ORIGIN, 64),
            Footprint {
                min: [8 - 13, 64 - 7, -8 - 13],
                width: 26,
                height: 14,
            }
        );
    }

    /// A size-16 blob at angle 0 where only the origin is a target, so the script ends with its one draw.
    fn one_target(block_draw: f64) -> Level {
        let steps = std::iter::repeat_n(0.99, 16);
        let mut level =
            Level::scripted([0.0, 0.9, 0.9].into_iter().chain(steps).chain([block_draw]));
        level.is_target = |pos| pos == ORIGIN;
        assert!(blob(&mut level, ORIGIN, 16));
        assert_eq!(level.draws.len(), 3 + 16 + 1);
        level
    }

    #[test]
    fn a_zero_draw_gives_soulium_and_a_high_draw_the_target() {
        assert_eq!(one_target(0.0).writes, [(ORIGIN, Placed::Soulium)]);
        assert_eq!(one_target(0.99).writes, [(ORIGIN, Placed::Target('s'))]);
    }

    #[test]
    fn the_chance_boundary_is_strict() {
        assert_eq!(
            one_target(SOULIUM_CHANCE - 1e-9).writes,
            [(ORIGIN, Placed::Soulium)]
        );
        assert_eq!(
            one_target(SOULIUM_CHANCE).writes,
            [(ORIGIN, Placed::Target('s'))]
        );
    }

    #[test]
    fn no_target_means_no_write_and_no_block_draw() {
        let mut level = Level::seeded(7);
        level.is_target = |_| false;
        assert!(!blob(&mut level, ORIGIN, 64));
        assert!(level.writes.is_empty());
        assert_eq!(level.draws.len(), 3 + 64);
    }

    #[test]
    fn a_surface_below_the_footprint_refuses_after_three_draws() {
        let mut level = Level::seeded(9);
        level.surface = Some(footprint(ORIGIN, 64).min[1] - 1);
        assert!(!blob(&mut level, ORIGIN, 64));
        assert_eq!(level.draws, [Draw::Float, Draw::Int(3), Draw::Int(3)]);
        assert!(level.writes.is_empty());

        level = Level::seeded(9);
        level.surface = None;
        assert!(!blob(&mut level, ORIGIN, 64));
        assert!(level.writes.is_empty());
    }

    #[test]
    fn a_surface_at_the_footprint_floor_places() {
        let mut level = Level::seeded(9);
        level.surface = Some(footprint(ORIGIN, 64).min[1]);
        assert!(blob(&mut level, ORIGIN, 64));
        assert!(!level.writes.is_empty());
    }

    #[test]
    fn size_zero_draws_three_and_places_nothing() {
        let mut level = Level::seeded(11);
        assert!(!blob(&mut level, ORIGIN, 0));
        assert_eq!(level.draws.len(), 3);
        assert!(level.writes.is_empty());
    }

    #[test]
    fn the_same_seed_places_the_same_blob() {
        let run = |seed| {
            let mut level = Level::seeded(seed);
            blob(&mut level, ORIGIN, 64);
            level.writes
        };
        assert_eq!(run(1234), run(1234));
        assert_ne!(run(1234), run(4321));
    }

    #[test]
    fn about_five_percent_of_placed_blocks_are_soulium() {
        let (mut soulium, mut placed) = (0, 0);
        for seed in 0..200 {
            let mut level = Level::seeded(seed);
            blob(&mut level, [0, 64, 0], 64);
            soulium += level.soulium();
            placed += level.writes.len();
        }
        let ratio = soulium as f64 / placed as f64;
        assert!(placed > 10_000, "only {placed} blocks placed");
        assert!((0.04..0.06).contains(&ratio), "soulium ratio {ratio}");
    }

    #[test]
    fn the_rounding_helpers_follow_mth() {
        assert_eq!(ceil(4.5), 5);
        assert_eq!(ceil(4.0), 4);
        assert_eq!(ceil(-0.5), 0);
        assert_eq!(floor(-0.5), -1);
        assert_eq!(floor(2.0), 2);
        assert_eq!(floor(2.7), 2);
        assert_eq!(lerp(0.25, 4.0, 8.0), 5.0);
    }

    #[test]
    fn the_bitset_reports_each_index_once() {
        let mut seen = Seen::default();
        assert!(seen.insert(0));
        assert!(seen.insert(200));
        assert!(!seen.insert(200));
        assert!(!seen.insert(0));
    }
}
