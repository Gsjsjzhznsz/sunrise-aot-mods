//! Fusion crafting (05-fusion-crafting.md): injector placement, recipe matching, the charge/craft cycle and the
//! comparator. Items are the game's; the rules only ask "does this ingredient match that item".

use super::{Dir, Pos, Tier};

/// A fusion recipe as read from `data/sunnyevolution/recipe/**` (`sunnyevolution:fusion_crafting`).
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe<G> {
    pub id: String,
    pub result: String,
    pub result_count: u32,
    pub catalyst: G,
    pub catalyst_count: u32,
    /// (ingredient, consumed)
    pub ingredients: Vec<(G, bool)>,
    pub tier: Tier,
    pub energy: i64,
}

/// An injector as the core sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Injector<I> {
    pub pos: Pos,
    pub tier: Tier,
    pub item: Option<I>,
    pub energy: i64,
}

/// Placement (05 "Valid injector placement"), checks 1..3. Check 4 (line of sight) is the world's.
pub fn in_tubes(core: Pos, p: Pos, range: i32) -> bool {
    let d = p - core;
    let (x, y, z) = (d.x.abs(), d.y.abs(), d.z.abs());
    (x <= range && y <= 1 && z <= 1) || (y <= range && x <= 1 && z <= 1) || (z <= range && x <= 1 && y <= 1)
}

pub fn points_at_core(core: Pos, p: Pos, facing: Dir) -> bool {
    let d = core - p;
    Dir::nearest((d.x as f64, d.y as f64, d.z as f64)) == facing
}

/// The positions between an injector and the core that must be clear: from the block in front of the injector up
/// to (not including) the block level with the core along its facing.
pub fn sight_line(core: Pos, p: Pos, facing: Dir) -> Vec<Pos> {
    let o = facing.offset();
    let d = core - p;
    let steps = (d.x * o.x + d.y * o.y + d.z * o.z).max(0);
    (1..steps).map(|k| p + o * k).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Scan {
    /// Injectors in use, in scan order.
    Found(Vec<Pos>),
    /// An injector in the tubes is at distance <= fusionMinDistance.
    TooClose,
}

/// Pick the injectors for a core. `candidates` = injector blocks (pos, facing) inside the scanned cube;
/// `clear(pos)` = air or non-occluding and not an injector.
pub fn scan(core: Pos, candidates: &[(Pos, Dir)], range: i32, min_distance: i32, clear: &dyn Fn(Pos) -> bool) -> Scan {
    let mut out = Vec::new();
    for &(p, facing) in candidates {
        if !in_tubes(core, p, range) {
            continue;
        }
        if p.chebyshev(core) <= min_distance {
            return Scan::TooClose;
        }
        if !points_at_core(core, p, facing) {
            continue;
        }
        if sight_line(core, p, facing).into_iter().all(clear) {
            out.push(p);
        }
    }
    Scan::Found(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    NoRecipe,
    TooClose,
    TierTooLow,
    OutputObstructed,
    Ready,
    Charging(u32),
    Crafting(u32),
    Cancelled,
}

impl Status {
    pub fn key(&self) -> &'static str {
        match self {
            Status::NoRecipe => "no_recipe",
            Status::TooClose => "too_close",
            Status::TierTooLow => "tier_too_low",
            Status::OutputObstructed => "output_obstructed",
            Status::Ready => "ready",
            Status::Charging(_) => "charging",
            Status::Crafting(_) => "crafting",
            Status::Cancelled => "cancelled",
        }
    }
}

/// Pair every ingredient with a different injector holding a matching item; every other injector must be empty.
/// Returns, per ingredient, the index of its injector.
pub fn match_injectors<G, I>(ingredients: &[(G, bool)], injectors: &[Injector<I>], matches: &dyn Fn(&G, &I) -> bool) -> Option<Vec<usize>> {
    let full: Vec<usize> = (0..injectors.len()).filter(|&i| injectors[i].item.is_some()).collect();
    if full.len() != ingredients.len() {
        return None;
    }
    // Bipartite matching (augmenting paths): ingredient -> injector.
    let mut owner: Vec<Option<usize>> = vec![None; injectors.len()];
    fn try_assign<G, I>(g: usize, ings: &[(G, bool)], inj: &[Injector<I>], m: &dyn Fn(&G, &I) -> bool,
                        owner: &mut Vec<Option<usize>>, seen: &mut Vec<bool>) -> bool {
        for (i, injector) in inj.iter().enumerate() {
            let Some(item) = &injector.item else { continue };
            if seen[i] || !m(&ings[g].0, item) {
                continue;
            }
            seen[i] = true;
            if owner[i].is_none() || try_assign(owner[i].unwrap(), ings, inj, m, owner, seen) {
                owner[i] = Some(g);
                return true;
            }
        }
        false
    }
    for g in 0..ingredients.len() {
        let mut seen = vec![false; injectors.len()];
        if !try_assign(g, ingredients, injectors, matches, &mut owner, &mut seen) {
            return None;
        }
    }
    let mut out = vec![0; ingredients.len()];
    for (i, o) in owner.iter().enumerate() {
        if let Some(g) = o {
            out[*g] = i;
        }
    }
    Some(out)
}

/// The lowest tier among injectors that hold items.
pub fn lowest_tier<I>(injectors: &[Injector<I>]) -> Option<Tier> {
    injectors.iter().filter(|i| i.item.is_some()).map(|i| i.tier).min()
}

/// Can the matched recipe start? `output_fits` = output empty or same item with room.
pub fn can_start<I>(recipe_tier: Tier, injectors: &[Injector<I>], output_fits: bool) -> Status {
    if !output_fits {
        return Status::OutputObstructed;
    }
    if lowest_tier(injectors).is_some_and(|t| t < recipe_tier) {
        return Status::TierTooLow;
    }
    Status::Ready
}

/// Energy target and max charge rate for each non-empty injector at Start.
pub fn targets(energy: i64, n_ingredients: usize, n_injectors: usize, charge_ticks: i32) -> (i64, i64) {
    let e = energy / n_ingredients.max(1) as i64 + n_injectors as i64;
    let r = e / charge_ticks.max(1) as i64;
    (e, r)
}

/// The crafting cycle's state (kept on the core).
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Cycle {
    #[default]
    Idle,
    /// Charging: each injector's (target, rate) by position; the recipe energy.
    Charging { energy: i64, recipe: String },
    Crafting { energy: i64, recipe: String, counter: i32, time: i32 },
    Cancelled,
}

impl Cycle {
    pub fn running(&self) -> bool {
        matches!(self, Cycle::Charging { .. } | Cycle::Crafting { .. })
    }
    /// Comparator output (05): 15 if output has an item; crafting 1 + state (charging 2, crafting 3); idle with a
    /// recipe that can start 1; else 0.
    pub fn comparator(&self, output_has_item: bool, ready: bool) -> u8 {
        if output_has_item {
            return 15;
        }
        match self {
            Cycle::Charging { .. } => 2,
            Cycle::Crafting { .. } => 3,
            _ if ready => 1,
            _ => 0,
        }
    }
}

/// How much an injector accepts this tick while charging: at most `rate`, up to `target`.
pub fn accept(stored: i64, target: i64, rate: i64, offered: i64) -> i64 {
    offered.max(0).min(rate).min((target - stored).max(0))
}

/// Progress while charging: sum of all injector charge / E.
pub fn charge_progress(total: i64, energy: i64) -> f64 {
    if energy <= 0 { 1.0 } else { (total as f64 / energy as f64).min(1.0) }
}

/// Transfer of modules between grids on an upgrade: only when the new grid is at least as wide and as tall.
pub fn modules_transfer(old: (u8, u8), new: (u8, u8)) -> bool {
    new.0 >= old.0 && new.1 >= old.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inj(x: i32, tier: Tier, item: Option<&'static str>) -> Injector<&'static str> {
        Injector { pos: Pos::new(x, 0, 0), tier, item, energy: 0 }
    }

    /// T-FUS-1: corona pickaxe: E = 8,000,000, 6 ingredients, 6 injectors: e = 1,333,339, r = 6,060.
    #[test]
    fn t_fus_1_targets() {
        assert_eq!(targets(8_000_000, 6, 6, 220), (1_333_339, 6_060));
    }

    /// T-FUS-2: an injector at distance 2 makes the whole setup invalid.
    #[test]
    fn t_fus_2_too_close() {
        let core = Pos::new(0, 64, 0);
        let c = [(Pos::new(2, 64, 0), Dir::West), (Pos::new(5, 64, 0), Dir::West)];
        assert_eq!(scan(core, &c, 16, 2, &|_| true), Scan::TooClose);
        let c = [(Pos::new(3, 64, 0), Dir::West), (Pos::new(-5, 64, 1), Dir::East)];
        assert_eq!(scan(core, &c, 16, 2, &|_| true), Scan::Found(vec![Pos::new(3, 64, 0), Pos::new(-5, 64, 1)]));
    }

    /// T-FUS-3: a solid block on the sight line excludes that injector.
    #[test]
    fn t_fus_3_line_of_sight() {
        let core = Pos::new(0, 64, 0);
        let c = [(Pos::new(5, 64, 0), Dir::West)];
        let wall = Pos::new(3, 64, 0);
        assert_eq!(scan(core, &c, 16, 2, &|p| p != wall), Scan::Found(vec![]));
        // The block level with the core is not checked (an injector 1 off the axis).
        assert_eq!(sight_line(core, Pos::new(5, 64, 1), Dir::West).len(), 4);
        // Pointing away: unused.
        assert_eq!(scan(core, &[(Pos::new(5, 64, 0), Dir::East)], 16, 2, &|_| true), Scan::Found(vec![]));
    }

    fn eq(a: &&str, b: &&str) -> bool {
        a == b
    }

    /// T-FUS-4: an extra item on a spare injector blocks the recipe.
    #[test]
    fn t_fus_4_extra_item() {
        let ings = vec![("core", true), ("ingot", true)];
        let i = vec![inj(3, Tier::Corona, Some("ingot")), inj(4, Tier::Corona, Some("core"))];
        assert_eq!(match_injectors(&ings, &i, &eq), Some(vec![1, 0]));
        let mut j = i.clone();
        j.push(inj(5, Tier::Corona, Some("dirt")));
        assert_eq!(match_injectors(&ings, &j, &eq), None);
        let mut k = i.clone();
        k.push(inj(5, Tier::Corona, None));
        assert!(match_injectors(&ings, &k, &eq).is_some());
    }

    /// T-FUS-5/8: tier too low; output obstructed.
    #[test]
    fn t_fus_5_8_start_checks() {
        let i = vec![inj(3, Tier::Corona, Some("a")), inj(4, Tier::Solarium, Some("b")), inj(5, Tier::Solarium, None)];
        assert_eq!(can_start(Tier::Corona, &i, true), Status::TierTooLow);
        assert_eq!(can_start(Tier::Solarium, &i, false), Status::OutputObstructed);
        assert_eq!(can_start(Tier::Solarium, &i, true), Status::Ready);
    }

    /// T-FUS-7: mixed corona and radiant injectors craft at the corona time.
    #[test]
    fn t_fus_7_slowest_tier() {
        let i = vec![inj(3, Tier::Radiant, Some("a")), inj(4, Tier::Corona, Some("b"))];
        let t = lowest_tier(&i).unwrap();
        assert_eq!(super::super::config::Config::default().fusion_craft_ticks[t.index()], 220);
    }

    /// T-FUS-13: comparator values.
    #[test]
    fn t_fus_13_comparator() {
        assert_eq!(Cycle::Idle.comparator(false, true), 1);
        assert_eq!(Cycle::Charging { energy: 1, recipe: String::new() }.comparator(false, true), 2);
        assert_eq!(Cycle::Crafting { energy: 1, recipe: String::new(), counter: 0, time: 1 }.comparator(false, true), 3);
        assert_eq!(Cycle::Idle.comparator(true, false), 15);
        assert_eq!(Cycle::Idle.comparator(false, false), 0);
    }

    /// T-FUS-14/15: kept charge counts; an injector already at its target accepts nothing.
    #[test]
    fn t_fus_14_15_kept_charge() {
        let (e, r) = targets(1_000_000, 2, 2, 60);
        // 60 % already stored across the two injectors.
        let mut a = 300_000i64;
        let mut b = 300_000i64;
        assert!((charge_progress(a + b, 1_000_000) - 0.6).abs() < 1e-9);
        let mut drawn = 0;
        while a + b < 1_000_000 {
            let x = accept(a, e, r, i64::MAX);
            let y = accept(b, e, r, i64::MAX);
            a += x;
            b += y;
            drawn += x + y;
            if x + y == 0 {
                break;
            }
        }
        assert!(drawn >= 400_000 && drawn <= 400_004, "{drawn}");
        assert_eq!(accept(e, e, r, 100), 0);
    }

    /// T-FUS-1 / T-FUS-9 recipe data: the corona pickaxe takes 6 injector items and 8,000,000 E; the radiant
    /// solarium block recipe takes 4 solarium blocks as catalyst and makes 4, at corona tier.
    #[test]
    fn t_fus_1_9_recipe_data() {
        let pick = include_str!("../../data/sunnyevolution/recipe/tools/corona_pickaxe.json");
        assert_eq!(pick.matches("\"ingredient\":").count(), 1 + 6);
        assert!(pick.contains("\"energy\": 8000000") && pick.contains("\"tier\": \"corona\""));
        let block = include_str!("../../data/sunnyevolution/recipe/general/radiant_solarium_block.json");
        assert!(block.contains("\"count\": 4"));
        assert_eq!(block.matches("\"count\": 4").count(), 2);
        assert!(block.contains("\"tier\": \"corona\"") && block.contains("\"energy\": 50000000"));
        assert!(block.contains("sunnyevolution:drake_heart"));
    }

    /// T-FUS-16: modules move only when the new grid is at least as big both ways.
    #[test]
    fn t_fus_16_grid_sizes() {
        assert!(modules_transfer((4, 4), (6, 5)));
        assert!(!modules_transfer((6, 5), (4, 4)));
    }
}
