//! Tree harvest (axe and staff; tree and forest modes) and hoe area tilling (07, Q17, Q15).

use super::{Dir, Pos, Rng};
use std::collections::{BTreeMap, HashSet, VecDeque};

/// What the harvest jobs read and change in the world.
pub trait HarvestWorld {
    fn is_log(&self, p: Pos) -> bool;
    /// None: not leaves. Some(None): leaves without a distance property. Some(Some(d)): leaf distance d.
    fn leaf(&self, p: Pos) -> Option<Option<u8>>;
    /// Ground for forest mode: not air, not replaceable, not flowers/logs/leaves, no fluid.
    fn is_ground(&self, p: Pos) -> bool;
    /// Open for forest mode: air, replaceable, flowers, logs or leaves, and no fluid.
    fn is_open(&self, p: Pos) -> bool;
    fn min_y(&self) -> i32;
    /// Break a block (the game pays energy, drops, protection). Returns false if it could not.
    fn break_block(&mut self, p: Pos) -> bool;
}

fn around(p: Pos) -> impl Iterator<Item = Pos> {
    (-1..=1).flat_map(move |x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| Pos::new(x, y, z))))
        .filter(|d| *d != Pos::new(0, 0, 0))
        .map(move |d| p + d)
}

/// Tree mode (use on a block).
#[derive(Clone, Debug, Default)]
pub struct TreeJob {
    pub logs: VecDeque<Pos>,
    pub seen: HashSet<Pos>,
    pub leaves_seen: HashSet<Pos>,
    pub buckets: BTreeMap<u8, VecDeque<Pos>>,
    pub leaves: bool,
    pub wait: u8,
    pub bucket: u8,
    first: bool,
}

impl TreeJob {
    /// Start at the clicked block, or one step behind the clicked face; None if neither is a log.
    pub fn start(world: &dyn HarvestWorld, clicked: Pos, face: Dir, leaves: bool) -> Option<TreeJob> {
        let start = if world.is_log(clicked) {
            clicked
        } else {
            let behind = clicked - face.offset();
            if !world.is_log(behind) {
                return None;
            }
            behind
        };
        let mut j = TreeJob { leaves, first: true, wait: 4, ..Default::default() };
        j.queue_log(world, start);
        Some(j)
    }

    fn queue_log(&mut self, world: &dyn HarvestWorld, p: Pos) {
        if !self.seen.insert(p) {
            return;
        }
        self.logs.push_back(p);
        if !self.leaves {
            return;
        }
        let first = std::mem::replace(&mut self.first, false);
        for x in -7i32..=7 {
            for y in -7i32..=7 {
                for z in -7i32..=7 {
                    if !first && x.abs() != 7 && y.abs() != 7 && z.abs() != 7 {
                        continue;
                    }
                    let q = p + Pos::new(x, y, z);
                    if world.is_log(q) || self.leaves_seen.contains(&q) {
                        continue;
                    }
                    if let Some(d) = world.leaf(q) {
                        self.leaves_seen.insert(q);
                        let b = match d {
                            Some(d) if (1..=6).contains(&d) => d,
                            _ => 7,
                        };
                        self.buckets.entry(b).or_default().push_back(q);
                    }
                }
            }
        }
    }

    /// One tick with `speed` blocks per tick. Returns the positions broken. Done when `finished()`.
    pub fn tick(&mut self, world: &mut dyn HarvestWorld, speed: usize) -> Vec<Pos> {
        let mut broken = Vec::new();
        if !self.logs.is_empty() {
            let mut n = 0;
            while n < speed {
                let Some(p) = self.logs.pop_front() else { break };
                if world.is_log(p) && world.break_block(p) {
                    broken.push(p);
                }
                n += 1;
                for q in around(p).collect::<Vec<_>>() {
                    if world.is_log(q) && !self.seen.contains(&q) {
                        self.queue_log(world, q);
                    }
                }
            }
            return broken;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return broken;
        }
        let mut n = 0;
        let mut changed = false;
        while n < speed && self.bucket <= 7 {
            let Some(q) = self.buckets.get_mut(&self.bucket).and_then(|b| b.pop_front()) else {
                if changed {
                    break;
                }
                self.bucket += 1;
                changed = true;
                continue;
            };
            match world.leaf(q) {
                Some(Some(d)) if d < 7 => continue, // still supported: a neighbour's leaves stay
                Some(_) => {
                    if world.break_block(q) {
                        broken.push(q);
                    }
                    n += 1;
                }
                None => {}
            }
        }
        broken
    }

    pub fn finished(&self) -> bool {
        self.logs.is_empty() && self.wait == 0 && self.bucket > 7
    }
}

/// Forest mode (use in the air).
#[derive(Clone, Debug, Default)]
pub struct ForestJob {
    pub origin: Pos,
    pub range: f64,
    pub leaves: bool,
    pub search: VecDeque<Pos>,
    pub columns: HashSet<(i32, i32)>,
    pub seen: HashSet<Pos>,
    /// (key, sequence, pos) ordered smallest first.
    pub harvest: std::collections::BinaryHeap<std::cmp::Reverse<(i64, u64, Pos)>>,
    seq: u64,
}

impl ForestJob {
    /// From the player's block go down (max 80, not below the world) to the first ground; the block above must be open.
    pub fn start(world: &dyn HarvestWorld, player: Pos, range: i32, leaves: bool) -> Option<ForestJob> {
        if range <= 0 {
            return None;
        }
        let mut p = player;
        for _ in 0..=80 {
            if p.y < world.min_y() {
                return None;
            }
            if world.is_ground(p) {
                if !world.is_open(p + Pos::new(0, 1, 0)) {
                    return None;
                }
                let mut j = ForestJob { origin: p, range: range as f64, leaves, ..Default::default() };
                j.search.push_back(p);
                j.columns.insert((p.x, p.z));
                return Some(j);
            }
            p = p - Pos::new(0, 1, 0);
        }
        None
    }

    fn wants(&self, world: &dyn HarvestWorld, p: Pos) -> bool {
        world.is_log(p) || self.leaves && world.leaf(p).is_some()
    }

    fn in_range(&self, p: Pos) -> bool {
        (p.dist_sq(self.origin) as f64).sqrt() <= self.range
    }

    fn queue(&mut self, p: Pos, rng: &mut Rng) {
        if self.seen.insert(p) {
            let dx = (p.x - self.origin.x) as i64;
            let dz = (p.z - self.origin.z) as i64;
            self.seq += 1;
            self.harvest.push(std::cmp::Reverse((dx * dx + dz * dz + rng.range(0, 15), self.seq, p)));
        }
    }

    /// One tick: up to `speed` harvests, then up to 4 * speed search steps. Returns the blocks broken.
    pub fn tick(&mut self, world: &mut dyn HarvestWorld, speed: usize, rng: &mut Rng) -> Vec<Pos> {
        let mut broken = Vec::new();
        for _ in 0..speed {
            let Some(std::cmp::Reverse((_, _, p))) = self.harvest.pop() else { break };
            if self.wants(world, p) && world.break_block(p) {
                broken.push(p);
                for q in around(p).collect::<Vec<_>>() {
                    if self.in_range(q) && self.wants(world, q) {
                        self.queue(q, rng);
                    }
                }
            }
        }
        for _ in 0..4 * speed {
            let Some(g) = self.search.pop_front() else { break };
            for q in around(g).collect::<Vec<_>>() {
                if !self.in_range(q) || self.columns.contains(&(q.x, q.z)) {
                    continue;
                }
                if self.wants(world, q) {
                    self.columns.insert((q.x, q.z));
                    self.queue(q, rng);
                } else if world.is_ground(q) && world.is_open(q + Pos::new(0, 1, 0)) {
                    self.columns.insert((q.x, q.z));
                    self.search.push_back(q);
                    let above = q + Pos::new(0, 1, 0);
                    if self.wants(world, above) {
                        self.queue(above, rng);
                    }
                }
            }
        }
        broken
    }

    pub fn finished(&self) -> bool {
        self.harvest.is_empty() && self.search.is_empty()
    }
}

/// Hoe area tilling: the order of positions for setting t, row by row, the clicked one excluded.
pub fn till_area(clicked: Pos, t: i32) -> Vec<Pos> {
    let mut v = Vec::new();
    for dz in -t..=t {
        for dx in -t..=t {
            if dx != 0 || dz != 0 {
                v.push(clicked + Pos::new(dx, 0, dz));
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum B {
        Log,
        Leaf(u8),
        Dirt,
    }

    #[derive(Default)]
    struct W {
        b: HashMap<Pos, B>,
        broken: Vec<Pos>,
    }

    impl W {
        /// Recompute leaf distances (vanilla: 1 + min neighbour, logs 0, max 7), as the game does over 4 ticks.
        fn settle(&mut self) {
            for _ in 0..8 {
                let snapshot = self.b.clone();
                for (p, b) in self.b.iter_mut() {
                    if let B::Leaf(_) = b {
                        let mut best = 7;
                        for d in Dir::ALL {
                            match snapshot.get(&(*p + d.offset())) {
                                Some(B::Log) => best = 1,
                                Some(B::Leaf(x)) => best = best.min(x + 1),
                                _ => {}
                            }
                        }
                        *b = B::Leaf(best.min(7));
                    }
                }
            }
        }
    }

    impl HarvestWorld for W {
        fn is_log(&self, p: Pos) -> bool {
            self.b.get(&p) == Some(&B::Log)
        }
        fn leaf(&self, p: Pos) -> Option<Option<u8>> {
            match self.b.get(&p) {
                Some(B::Leaf(d)) => Some(Some(*d)),
                _ => None,
            }
        }
        fn is_ground(&self, p: Pos) -> bool {
            self.b.get(&p) == Some(&B::Dirt)
        }
        fn is_open(&self, p: Pos) -> bool {
            !matches!(self.b.get(&p), Some(B::Dirt))
        }
        fn min_y(&self) -> i32 {
            -64
        }
        fn break_block(&mut self, p: Pos) -> bool {
            self.broken.push(p);
            self.b.remove(&p).is_some()
        }
    }

    fn tree(w: &mut W, at: Pos, height: i32) {
        for y in 0..height {
            w.b.insert(at + Pos::new(0, y, 0), B::Log);
        }
        let top = at + Pos::new(0, height - 1, 0);
        for d in [Pos::new(1, 0, 0), Pos::new(-1, 0, 0), Pos::new(0, 0, 1), Pos::new(0, 0, -1), Pos::new(0, 1, 0)] {
            w.b.insert(top + d, B::Leaf(1));
        }
    }

    /// T-TL-27: 6 logs at speed 15 break in the first tick; leaves after 4 ticks; a touching tree's supported
    /// leaves stay.
    #[test]
    fn t_tl_27_tree() {
        let mut w = W::default();
        tree(&mut w, Pos::new(0, 64, 0), 6);
        // A second tree whose canopy is inside the first's leaf search cube (it is noted, then kept).
        tree(&mut w, Pos::new(4, 64, 0), 6);
        let mut j = TreeJob::start(&w, Pos::new(0, 64, 0), Dir::Up, true).unwrap();
        // The neighbour tree's logs are 3 away: not 26-adjacent, so not queued.
        let first = j.tick(&mut w, 15);
        assert_eq!(first.len(), 6);
        for _ in 0..4 {
            assert!(j.tick(&mut w, 15).is_empty());
        }
        w.settle();
        let mut leaves = Vec::new();
        while !j.finished() {
            leaves.extend(j.tick(&mut w, 15));
        }
        assert_eq!(leaves.len(), 5);
        assert!(w.b.contains_key(&Pos::new(3, 69, 0)));
        assert!(w.is_log(Pos::new(4, 64, 0)));
    }

    /// T-TL-29: forest mode with range 16 cuts the tree 10 away, not the one 20 away.
    #[test]
    fn t_tl_29_forest() {
        let mut w = W::default();
        for x in -25..=25 {
            for z in -5..=5 {
                w.b.insert(Pos::new(x, 63, z), B::Dirt);
            }
        }
        tree(&mut w, Pos::new(10, 64, 0), 4);
        tree(&mut w, Pos::new(20, 64, 0), 4);
        let mut rng = Rng(7);
        let mut j = ForestJob::start(&w, Pos::new(0, 64, 0), 16, false).unwrap();
        let mut n = 0;
        while !j.finished() && n < 10_000 {
            j.tick(&mut w, 5, &mut rng);
            n += 1;
        }
        assert!(!w.is_log(Pos::new(10, 64, 0)) && !w.is_log(Pos::new(10, 67, 0)));
        assert!(w.is_log(Pos::new(20, 64, 0)));
        assert!(ForestJob::start(&w, Pos::new(0, 64, 0), 0, false).is_none());
    }

    /// T-TL-22: tool AoE 2 tills a 5x5 square (24 others).
    #[test]
    fn t_tl_22_till_area() {
        assert_eq!(till_area(Pos::new(0, 64, 0), 2).len(), 24);
        assert!(till_area(Pos::new(0, 64, 0), 0).is_empty());
    }
}
