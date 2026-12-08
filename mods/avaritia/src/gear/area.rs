//! The Infinity tools' pure rules (`ToolHelper`, the tools' `breakOtherBlock`, `ItemAxeInfinity.BlockSwapper`,
//! `getDigSpeed` and `LudicrousEvents.diggity`): which blocks an area break covers, the axe's felling search, and
//! the mining speed. No host here: `cargo test` checks them.

use std::collections::HashSet;

/// `InfinityToolRuntimeHelpers` without Draconic Evolution: the pickaxe's hammer range.
pub(crate) const HAMMER_RANGE: i32 = 8;
/// The shovel's destroyer range.
pub(crate) const DESTROYER_RANGE: i32 = 8;
/// The axe's cleave range (sneak-use clearing, and the felling steps from it).
pub(crate) const AXE_RANGE: i32 = 13;

/// An area break: offsets from the origin, `min` inclusive and `max` exclusive on each axis
/// (`removeBlocksInIteration`'s `for (x1 = xs; x1 < xe; x1++)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Area {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

impl Area {
    /// The positions it covers around `origin`, x outermost, then y, then z (the Java loop order).
    pub(crate) fn positions(self, origin: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
        let Area { min, max } = self;
        (min[0]..max[0]).flat_map(move |x| {
            (min[1]..max[1])
                .flat_map(move |y| (min[2]..max[2]).map(move |z| [origin[0] + x, origin[1] + y, origin[2] + z]))
        })
    }

    #[cfg(test)]
    pub(crate) fn len(self) -> usize {
        (0..3).map(|i| (self.max[i] - self.min[i]).max(0) as usize).product()
    }
}

/// The pickaxe's hammer and the shovel's destroyer (`breakOtherBlock`): `-range..range` across, and up from one
/// below the origin to `range * 2 - 2` when the face hit was a side (`doY`: the face's y offset is 0), else
/// `-range..range` up and down too.
pub(crate) fn hammer_area(range: i32, face: [i32; 3]) -> Area {
    let do_y = face[1] == 0;
    Area {
        min: [-range, if do_y { -1 } else { -range }, -range],
        max: [range, if do_y { range * 2 - 2 } else { range }, range],
    }
}

/// The axe's sneak-use clearing (`onItemRightClick`): around the player's position, three below their feet.
pub(crate) fn axe_clear_area(range: i32) -> Area {
    Area { min: [-range, -3, -range], max: [range, range * 2 - 3, range] }
}

/// `(int) player.posX` (and y, z): a cast, so it rounds toward zero, not down.
pub(crate) fn java_int_pos(pos: [f64; 3]) -> [i32; 3] {
    pos.map(|v| v as i32)
}

/// `breakOtherBlock`'s felling budget: `getAxeCleaveRange * 2 + 6`.
pub(crate) fn felling_steps(range: i32) -> i32 {
    range * 2 + 6
}

/// What the felling search sees next to a broken block (`Block.isWood` / `isLeaves`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Neighbour {
    Log,
    Leaf,
    Other,
}

/// `ForgeDirection.VALID_DIRECTIONS`: down, up, north, south, west, east.
pub(crate) const DIRECTIONS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// One `BlockSwapper`: a block the felling breaks on the next world tick and spreads from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Swapper {
    pub pos: [i32; 3],
    pub steps: i32,
    /// It was reached as a leaf.
    pub leaves: bool,
    /// The origin's: it spreads even when its block is already air (the player broke it).
    pub force: bool,
}

/// The most blocks the fellings of one level break in one tick; the rest wait, in order, for the next tick. Java
/// breaks a whole layer each tick, however wide.
pub(crate) const FELLING_BLOCKS_PER_TICK: usize = 256;
/// The most positions one felling queues (Java has no cap).
pub(crate) const FELLING_MAX_VISITS: usize = 4096;

/// A felling in progress: its swappers still to break, in order (Java's layer of the next tick first), and the
/// positions it has queued (`posChecked`, shared by every swapper of one felling; the origin is not in it).
///
/// Java's step rule lets an alternating log-leaf run go on without end (a leaf reached from a log gets 3 steps
/// back), so a felling also stops at `reach` blocks (taxicab) from its origin and after [`FELLING_MAX_VISITS`]
/// queued positions. `reach` is the start's steps + 3, the farthest a Java felling of a tree whose logs are not
/// reached through leaves gets (a log one step from the end, then a leaf's 3 steps): such trees fell as in Java.
#[derive(Clone, Debug, Default)]
pub(crate) struct Felling {
    pub pending: Vec<Swapper>,
    pub checked: HashSet<[i32; 3]>,
    pub origin: [i32; 3],
    pub reach: i32,
}

impl Felling {
    pub(crate) fn start(origin: [i32; 3], steps: i32) -> Self {
        Self {
            pending: vec![Swapper { pos: origin, steps, leaves: false, force: true }],
            checked: HashSet::new(),
            origin,
            reach: steps + 3,
        }
    }

    pub(crate) fn is_done(&self) -> bool {
        self.pending.is_empty()
    }

    /// The next `budget` swappers to break, in queue order; the rest stay queued.
    pub(crate) fn take(&mut self, budget: usize) -> Vec<Swapper> {
        let n = budget.min(self.pending.len());
        self.pending.drain(..n).collect()
    }

    /// A break of the same player at `pos` while this felling runs (a held attack keeps breaking the blocks the
    /// crosshair finds next, as fast as the client ticks): within this felling's reach it joins it, sharing the
    /// felling's reach and visit cap, instead of starting a felling of its own with fresh caps (Java starts another
    /// `BlockSwapper`; uncapped there, but here each one would add up to [`FELLING_MAX_VISITS`] and its own reach).
    /// `pos` spreads even though the player already broke it. False when `pos` is out of reach: a felling of its own.
    pub(crate) fn join(&mut self, pos: [i32; 3], steps: i32) -> bool {
        let far: i32 = (0..3).map(|i| (pos[i] - self.origin[i]).abs()).sum();
        if far > self.reach || self.pending.is_empty() {
            return false;
        }
        if pos != self.origin {
            self.checked.insert(pos);
        }
        self.pending.push(Swapper { pos, steps, leaves: false, force: true });
        true
    }

    /// [`spread`] from `s` (already broken), within this felling's reach and visit cap, queued after what waits.
    pub(crate) fn spread_from(&mut self, s: Swapper, mut at: impl FnMut([i32; 3]) -> Neighbour) {
        if self.checked.len() >= FELLING_MAX_VISITS {
            return;
        }
        let (origin, reach) = (self.origin, self.reach);
        let next = spread(s, &mut self.checked, |p| {
            let far: i32 = (0..3).map(|i| (p[i] - origin[i]).abs()).sum();
            if far > reach { Neighbour::Other } else { at(p) }
        });
        self.pending.extend(next);
    }
}

/// `BlockSwapper.tick`'s spread, after its own block was broken (`steps == 0` spreads nowhere): each neighbour that
/// is a log or a leaf and not yet queued is queued with one step less; a leaf reached from a log gets 3 steps.
pub(crate) fn spread(s: Swapper, checked: &mut HashSet<[i32; 3]>, mut at: impl FnMut([i32; 3]) -> Neighbour) -> Vec<Swapper> {
    let mut out = Vec::new();
    if s.steps == 0 {
        return out;
    }
    for d in DIRECTIONS {
        let pos = [s.pos[0] + d[0], s.pos[1] + d[1], s.pos[2] + d[2]];
        if checked.contains(&pos) {
            continue;
        }
        let kind = at(pos);
        if kind == Neighbour::Other {
            continue;
        }
        let leaf = kind == Neighbour::Leaf;
        let steps = if leaf && !s.leaves { 3 } else { s.steps - 1 };
        out.push(Swapper { pos, steps, leaves: leaf, force: false });
        checked.insert(pos);
    }
    out
}

/// Which tool a speed is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    Pickaxe,
    Shovel,
    Axe,
}

/// `getDigSpeed`: the tool material's 9999 on what it is effective on (the axe also on leaves); in hammer or
/// destroyer mode a flat 5; elsewhere at least 6 (pickaxe, axe) or 1 (shovel).
pub(crate) fn tool_speed(tool: Tool, effective: bool, mode: bool, leaves: bool) -> f32 {
    const EFFICIENCY: f32 = 9999.0;
    match tool {
        Tool::Pickaxe | Tool::Shovel if mode => 5.0,
        Tool::Axe if effective || leaves => EFFICIENCY,
        _ if effective => EFFICIENCY,
        Tool::Pickaxe | Tool::Axe => 6.0,
        Tool::Shovel => 1.0,
    }
}

/// The break speed after `getDigSpeed` and `LudicrousEvents.diggity`. `original` is the game's speed with the
/// vanilla tool speed `vanilla_tool` in it (and the enchantments, effects and water/air penalties on top), so the
/// tool's part is swapped for `tool_speed`. Then, for the pickaxe and shovel: ×5 off the ground, ×5 when not in water
/// (the Java condition, `!isInsideOfMaterial(water) && !aquaAffinity`), ×0.5 in hammer or destroyer mode.
pub(crate) fn break_speed(original: f32, vanilla_tool: f32, java_tool: f32, tool: Tool, on_ground: bool, dry: bool, mode: bool) -> f32 {
    let mut speed = if vanilla_tool > 0.0 { original / vanilla_tool * java_tool } else { original };
    if tool != Tool::Axe {
        if !on_ground {
            speed *= 5.0;
        }
        if dry {
            speed *= 5.0;
        }
        if mode {
            speed *= 0.5;
        }
    }
    speed
}

/// `LudicrousEvents.extraLuck(event, 4)`: a rock block's drop that is neither the block's own item nor a block item
/// comes 4 times over, up to its stack limit.
pub(crate) fn extra_luck(count: u32, max_stack: u32, mult: u32) -> u32 {
    count.saturating_mul(mult).min(max_stack)
}

/// The hammer's knockback (`ItemPickaxeInfinity.hitEntity`): `addVelocity(-sin(yaw) * 5, 2, cos(yaw) * 5)`.
pub(crate) fn hammer_knockback(yaw_degrees: f32) -> [f64; 3] {
    let r = yaw_degrees * std::f32::consts::PI / 180.0;
    let i = 10.0_f32;
    [f64::from(-r.sin() * i * 0.5), 2.0, f64::from(r.cos() * i * 0.5)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn hammer_on_a_side_reaches_up_not_down() {
        let a = hammer_area(HAMMER_RANGE, [1, 0, 0]);
        assert_eq!(a, Area { min: [-8, -1, -8], max: [8, 14, 8] });
        assert_eq!(a.len(), 16 * 15 * 16);
        let ps: Vec<_> = a.positions([0, 64, 0]).collect();
        assert_eq!(ps.len(), a.len());
        assert_eq!(ps[0], [-8, 63, -8]);
        assert_eq!(*ps.last().unwrap(), [7, 77, 7]);
        assert!(ps.contains(&[0, 64, 0]), "the origin is in the area");
    }

    #[test]
    fn hammer_on_top_or_bottom_is_a_cube() {
        for face in [[0, 1, 0], [0, -1, 0]] {
            let a = hammer_area(HAMMER_RANGE, face);
            assert_eq!(a, Area { min: [-8, -8, -8], max: [8, 8, 8] });
            assert_eq!(a.len(), 16 * 16 * 16);
        }
    }

    #[test]
    fn small_range_hammer() {
        // A range of 1 on a side: x and z -1..1 (two wide), y -1..0 (one high).
        let a = hammer_area(1, [0, 0, 1]);
        assert_eq!(a.positions([0, 0, 0]).collect::<Vec<_>>(), vec![[-1, -1, -1], [-1, -1, 0], [0, -1, -1], [0, -1, 0]]);
    }

    #[test]
    fn axe_clearing_area() {
        let a = axe_clear_area(AXE_RANGE);
        assert_eq!(a, Area { min: [-13, -3, -13], max: [13, 23, 13] });
        assert_eq!(java_int_pos([-0.5, 64.9, 10.7]), [0, 64, 10]);
        assert_eq!(java_int_pos([-1.5, -3.2, 1.0]), [-1, -3, 1]);
        assert_eq!(felling_steps(AXE_RANGE), 32);
    }

    /// Runs a felling over a fixed world, one generation per tick, as the world tick does.
    fn fell(world: &HashMap<[i32; 3], Neighbour>, origin: [i32; 3], steps: i32) -> (Vec<[i32; 3]>, usize) {
        fell_with_budget(world, origin, steps, usize::MAX)
    }

    /// The same with at most `budget` blocks a tick.
    fn fell_with_budget(
        world: &HashMap<[i32; 3], Neighbour>,
        origin: [i32; 3],
        steps: i32,
        budget: usize,
    ) -> (Vec<[i32; 3]>, usize) {
        let mut f = Felling::start(origin, steps);
        let mut broken = Vec::new();
        let mut gone: HashSet<[i32; 3]> = HashSet::new();
        let mut ticks = 0;
        while !f.is_done() {
            ticks += 1;
            let now = if budget == usize::MAX { std::mem::take(&mut f.pending) } else { f.take(budget) };
            for s in now {
                let air = gone.contains(&s.pos) || !world.contains_key(&s.pos);
                if !s.force && air {
                    continue;
                }
                if !air {
                    gone.insert(s.pos);
                    broken.push(s.pos);
                }
                f.spread_from(s, |p| {
                    if gone.contains(&p) { Neighbour::Other } else { world.get(&p).copied().unwrap_or(Neighbour::Other) }
                });
            }
        }
        (broken, ticks)
    }

    #[test]
    fn fells_a_trunk_and_leaves_near_it() {
        let mut world = HashMap::new();
        for y in 0..6 {
            world.insert([0, y, 0], Neighbour::Log);
        }
        // A line of leaves going out from the top: 3 steps from a log reach 4 leaves (the first leaf gets 3, then
        // 2, 1, 0).
        for x in 1..10 {
            world.insert([x, 5, 0], Neighbour::Leaf);
        }
        let (broken, ticks) = fell(&world, [0, 0, 0], felling_steps(AXE_RANGE));
        for y in 0..6 {
            assert!(broken.contains(&[0, y, 0]), "log at {y}");
        }
        for x in 1..=4 {
            assert!(broken.contains(&[x, 5, 0]), "leaf at {x}");
        }
        assert!(!broken.contains(&[5, 5, 0]), "a leaf 5 out is left");
        assert!(ticks > 5, "one layer per tick");
    }

    #[test]
    fn the_step_budget_limits_a_long_log_line() {
        let mut world = HashMap::new();
        for x in 0..50 {
            world.insert([x, 0, 0], Neighbour::Log);
        }
        let (broken, _) = fell(&world, [0, 0, 0], 32);
        // The origin plus 32 more.
        assert_eq!(broken.len(), 33);
        assert!(broken.contains(&[32, 0, 0]) && !broken.contains(&[33, 0, 0]));
    }

    /// A big tree: a 2×2 trunk 30 high with a wide leaf canopy and branches.
    fn big_tree() -> HashMap<[i32; 3], Neighbour> {
        let mut world = HashMap::new();
        for y in 0..30 {
            for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                world.insert([x, y, z], Neighbour::Log);
            }
        }
        for x in -8..10 {
            for z in -8..10 {
                for y in 24..34 {
                    world.entry([x, y, z]).or_insert(if (x + z) % 7 == 0 { Neighbour::Log } else { Neighbour::Leaf });
                }
            }
        }
        world
    }

    #[test]
    fn a_tick_budget_keeps_the_trees_shape() {
        let world = big_tree();
        let (all, ticks) = fell(&world, [0, 0, 0], 32);
        let (budgeted, more_ticks) = fell_with_budget(&world, [0, 0, 0], 32, 64);
        let sorted = |mut v: Vec<[i32; 3]>| {
            v.sort();
            v
        };
        assert_eq!(sorted(all.clone()), sorted(budgeted));
        assert!(more_ticks > ticks);
        assert!(all.len() > 200);
    }

    #[test]
    fn a_log_leaf_checkerboard_stops_at_the_reach() {
        let mut world = HashMap::new();
        for x in -60..60 {
            for y in 0..3 {
                for z in -60..60 {
                    let log = (x + y + z) % 2 == 0;
                    world.insert([x, y, z], if log { Neighbour::Log } else { Neighbour::Leaf });
                }
            }
        }
        let (broken, _) = fell(&world, [0, 0, 0], 32);
        assert!(broken.iter().all(|p| p[0].abs() + p[1].abs() + p[2].abs() <= 35));
        assert!(broken.len() <= FELLING_MAX_VISITS + 1);
    }

    /// A held attack: after the felling's first tick the player breaks two more blocks of the board (one already
    /// queued, one not yet). They join the running felling, so its reach and visit cap still hold; a break out of
    /// reach does not join.
    #[test]
    fn breaks_during_a_felling_join_it() {
        let mut world = HashMap::new();
        for x in -60..60 {
            for y in 0..2 {
                for z in -60..60 {
                    let log = (x + y + z) % 2 == 0;
                    world.insert([x, y, z], if log { Neighbour::Log } else { Neighbour::Leaf });
                }
            }
        }
        let steps = felling_steps(AXE_RANGE);
        let mut f = Felling::start([0, 1, 0], steps);
        let mut gone: HashSet<[i32; 3]> = HashSet::new();
        let tick = |f: &mut Felling, gone: &mut HashSet<[i32; 3]>| {
            for s in f.take(FELLING_BLOCKS_PER_TICK) {
                if !s.force && (gone.contains(&s.pos) || !world.contains_key(&s.pos)) {
                    continue;
                }
                gone.insert(s.pos);
                f.spread_from(s, |p| {
                    if gone.contains(&p) { Neighbour::Other } else { world.get(&p).copied().unwrap_or(Neighbour::Other) }
                });
            }
        };
        gone.insert([0, 1, 0]);
        tick(&mut f, &mut gone);
        for pos in [[0, 0, 1], [0, 0, 30]] {
            assert!(!gone.contains(&pos));
            assert!(f.join(pos, steps), "{pos:?} is within reach");
            gone.insert(pos);
        }
        assert!(!f.join([0, 0, 40], steps), "out of reach: a felling of its own");
        while !f.is_done() {
            tick(&mut f, &mut gone);
        }
        assert!(gone.len() <= FELLING_MAX_VISITS + 6, "{} broken", gone.len());
        assert!(gone.iter().all(|p| p[0].abs() + (p[1] - 1).abs() + p[2].abs() <= 35));
        assert!(!f.join([0, 0, 2], steps), "a finished felling takes no more");
    }

    #[test]
    fn a_felling_queues_at_most_its_visit_cap() {
        let mut world = HashMap::new();
        for x in -40..40 {
            for y in -40..40 {
                for z in -40..40 {
                    world.insert([x, y, z], Neighbour::Log);
                }
            }
        }
        let mut f = Felling::start([0, 0, 0], 1000);
        f.reach = 1000;
        let mut done = 0;
        while !f.is_done() {
            for s in f.take(FELLING_BLOCKS_PER_TICK) {
                done += 1;
                f.spread_from(s, |p| world.get(&p).copied().unwrap_or(Neighbour::Other));
            }
        }
        assert!(f.checked.len() < FELLING_MAX_VISITS + 6);
        assert_eq!(done, f.checked.len() + 1);
    }

    #[test]
    fn felling_ignores_other_blocks() {
        let mut world = HashMap::new();
        world.insert([0, 0, 0], Neighbour::Other);
        world.insert([0, 1, 0], Neighbour::Log);
        world.insert([0, 3, 0], Neighbour::Log);
        let (broken, _) = fell(&world, [0, 0, 0], 32);
        assert!(broken.contains(&[0, 1, 0]));
        assert!(!broken.contains(&[0, 3, 0]), "not connected");
    }

    #[test]
    fn leaves_reached_from_leaves_lose_steps() {
        let mut checked = HashSet::new();
        let s = Swapper { pos: [0, 0, 0], steps: 10, leaves: true, force: false };
        let n = spread(s, &mut checked, |p| if p == [0, 1, 0] { Neighbour::Leaf } else { Neighbour::Other });
        assert_eq!(n, vec![Swapper { pos: [0, 1, 0], steps: 9, leaves: true, force: false }]);
        let s = Swapper { pos: [0, 0, 0], steps: 10, leaves: false, force: false };
        let n = spread(s, &mut HashSet::new(), |p| if p == [0, 1, 0] { Neighbour::Leaf } else { Neighbour::Other });
        assert_eq!(n[0].steps, 3);
        let zero = Swapper { steps: 0, ..s };
        assert!(spread(zero, &mut HashSet::new(), |_| Neighbour::Log).is_empty());
        // Already queued: not again.
        let mut checked: HashSet<_> = [[0, 1, 0]].into_iter().collect();
        assert!(spread(s, &mut checked, |_| Neighbour::Log).iter().all(|n| n.pos != [0, 1, 0]));
    }

    #[test]
    fn dig_speeds() {
        assert_eq!(tool_speed(Tool::Pickaxe, true, false, false), 9999.0);
        assert_eq!(tool_speed(Tool::Pickaxe, true, true, false), 5.0);
        assert_eq!(tool_speed(Tool::Pickaxe, false, false, false), 6.0);
        assert_eq!(tool_speed(Tool::Shovel, false, false, false), 1.0);
        assert_eq!(tool_speed(Tool::Shovel, true, true, false), 5.0);
        assert_eq!(tool_speed(Tool::Axe, false, false, true), 9999.0);
        assert_eq!(tool_speed(Tool::Axe, false, false, false), 6.0);
        // On the ground, out of water, hammer on: 9 (netherite) swapped for 5, ×5, ×0.5.
        assert_eq!(break_speed(9.0, 9.0, 5.0, Tool::Pickaxe, true, true, true), 12.5);
        // In the air and under water: ×5 for the air only.
        assert_eq!(break_speed(9.0 / 25.0, 9.0, 9999.0, Tool::Pickaxe, false, false, false), 9999.0 / 5.0);
        // The axe has no diggity.
        assert_eq!(break_speed(9.0, 9.0, 9999.0, Tool::Axe, false, true, false), 9999.0);
    }

    #[test]
    fn luck_and_knockback() {
        assert_eq!(extra_luck(1, 64, 4), 4);
        assert_eq!(extra_luck(20, 64, 4), 64);
        assert_eq!(extra_luck(1, 1, 4), 1);
        assert_eq!(extra_luck(3, 16, 4), 12);
        let k = hammer_knockback(0.0);
        assert!((k[0]).abs() < 1e-6 && k[1] == 2.0 && (k[2] - 5.0).abs() < 1e-6);
        let k = hammer_knockback(90.0);
        assert!((k[0] + 5.0).abs() < 1e-5 && k[2].abs() < 1e-5);
    }
}
