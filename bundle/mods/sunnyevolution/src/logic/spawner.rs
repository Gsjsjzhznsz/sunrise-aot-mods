//! The steady spawner (11 "Steady spawner"): tier numbers, the delay roll, the spawn spots, when it is active, how
//! a crafting core or spawn egg is read, and the spawn cycle's bookkeeping. The game side (`game/spawner.rs`) asks
//! the world; everything decided here is plain data.

use super::{Pos, Rng, Tier};

/// `spawnerDelayTicks` (12 "Souls and spawner"): min, max per tier (Solarium, Corona, Radiant, Eclipse).
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnerConfig {
    pub delays: [(i32, i32); 4],
}

impl Default for SpawnerConfig {
    fn default() -> Self {
        SpawnerConfig { delays: [(200, 800), (100, 400), (50, 200), (25, 100)] }
    }
}

/// The 8-entry list (min, max per tier); None unless it has exactly 8 entries, none negative.
pub fn parse_delays(list: &[i64]) -> Option<[(i32, i32); 4]> {
    if list.len() != 8 || list.iter().any(|v| *v < 0 || *v > i64::from(i32::MAX)) {
        return None;
    }
    Some(std::array::from_fn(|t| (list[2 * t] as i32, list[2 * t + 1] as i32)))
}

/// The tier table (11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TierRules {
    /// Mobs per cycle (S).
    pub mobs: u32,
    /// Tries per cycle: S + tier index + 3.
    pub tries: u32,
    /// Same-type cap within the 9 x 9 x 9 box: 3 x S.
    pub cap: u32,
    /// Solarium only: a living non-spectator player within 24 blocks of the block centre.
    pub needs_player: bool,
    /// Radiant and Eclipse skip the mob's spawn rules (the free-space check stays).
    pub ignores_rules: bool,
    /// Corona and higher: spawned mobs never despawn for 600 game ticks (Q47).
    pub persists: bool,
    /// Eclipse: living mobs are flung.
    pub flings: bool,
}

pub fn rules(t: Tier) -> TierRules {
    let s = [4, 6, 8, 12][t.index()];
    TierRules {
        mobs: s,
        tries: s + t.index() as u32 + 3,
        cap: 3 * s,
        needs_player: t == Tier::Solarium,
        ignores_rules: t >= Tier::Radiant,
        persists: t >= Tier::Corona,
        flings: t == Tier::Eclipse,
    }
}

/// The delay after loading (the first active tick).
pub const START_DELAY: i32 = 100;
/// The Solarium tier's player range (blocks from the block centre).
pub const PLAYER_RANGE: f64 = 24.0;
/// Q47: the persistence window, in game ticks.
pub const PERSIST_TICKS: i64 = 600;
/// The counting box grows the spawner block by this on every side (9 x 9 x 9).
pub const COUNT_GROW: i32 = 4;

/// A fresh delay: min + random 0..(max - min - 1); exactly min when max <= min.
pub fn roll_delay(min: i32, max: i32, r: &mut Rng) -> i32 {
    if max <= min {
        return min;
    }
    min + r.range(0, i64::from(max - min - 1)) as i32
}

/// One spawn spot around the spawner at `p`: x and z = centre + (r1 - r2) x 4 (denser near the centre), y = block
/// y - 1, + 0 or + 1. A spot in the spawner's own block column is rolled again (at most 64 times; then the last
/// roll moved one block east, which never happens in practice).
pub fn spot(p: Pos, r: &mut Rng) -> [f64; 3] {
    let mut last = [0.0; 3];
    for _ in 0..64 {
        let x = p.x as f64 + 0.5 + (r.f64() - r.f64()) * 4.0;
        let z = p.z as f64 + 0.5 + (r.f64() - r.f64()) * 4.0;
        let y = (p.y + r.range(-1, 1) as i32) as f64;
        last = [x, y, z];
        if x.floor() as i32 != p.x || z.floor() as i32 != p.z {
            return last;
        }
    }
    [last[0] + 1.0, last[1], last[2]]
}

/// The Eclipse fling: x and z -1.25..+1.25, y 0..2.5 blocks per tick.
pub fn fling(r: &mut Rng) -> [f64; 3] {
    [(r.f64() * 2.0 - 1.0) * 1.25, r.f64() * 2.5, (r.f64() * 2.0 - 1.0) * 1.25]
}

/// Active: no redstone signal, a soul inside, and (Solarium only) a player near.
pub fn active(powered: bool, has_soul: bool, tier: Tier, player_near: bool) -> bool {
    !powered && has_soul && (!rules(tier).needs_player || player_near)
}

/// The shown mob's turn per client tick while active (14): 10 x 1000 / (delay + 200) degrees.
pub fn turn_per_tick(delay: i32) -> f64 {
    10.0 * 1000.0 / (f64::from(delay.max(0)) + 200.0)
}

/// The tier a crafting core item (`solarium_core` ... `eclipse_core`, path only) stands for.
pub fn core_tier(path: &str) -> Option<Tier> {
    Tier::from_name(path.strip_suffix("_core")?)
}

/// The crafting core item path of a tier.
pub fn core_of(t: Tier) -> String {
    format!("{}_core", t.name())
}

/// The mob a spawn egg item makes, from its id (`minecraft:zombie_spawn_egg` -> `minecraft:zombie`).
pub fn spawn_egg_entity(item_id: &str) -> Option<String> {
    let (ns, path) = item_id.split_once(':').unwrap_or(("minecraft", item_id));
    let mob = path.strip_suffix("_spawn_egg")?;
    (!mob.is_empty()).then(|| format!("{ns}:{mob}"))
}

/// The mob a vanilla spawner's saved data names (`SpawnData.entity.id`); None for an empty one.
pub fn vanilla_spawner_mob(spawn_data_id: Option<&str>) -> Option<String> {
    let id = spawn_data_id?.trim();
    if id.is_empty() {
        return None;
    }
    Some(if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") })
}

/// The spawn cycle's state (kept in the block entity: the delay and whether it has started since loading).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cycle {
    pub delay: i32,
    pub started: bool,
}

/// What one active tick asks of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Counting down: nothing else this tick.
    Wait,
    /// The delay is 0: run up to `tries` attempts.
    Run,
}

/// How a run of attempts ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunEnd {
    /// The same-type count reached the cap.
    Capped,
    /// The world refused a mob it was asked to add.
    Refused,
    /// S mobs spawned, or the tries ran out.
    Done { spawned: u32 },
}

impl Cycle {
    /// One active tick: the first one after loading starts at 100; then the delay counts down.
    pub fn tick(&mut self) -> Step {
        if !self.started {
            self.started = true;
            self.delay = START_DELAY;
        }
        if self.delay > 0 {
            self.delay -= 1;
            return Step::Wait;
        }
        Step::Run
    }

    /// After a run: capped, refused or at least one mob spawned re-rolls the delay; none spawned keeps 0, so the
    /// whole cycle runs again next tick.
    pub fn after(&mut self, end: RunEnd, delays: (i32, i32), r: &mut Rng) {
        match end {
            RunEnd::Done { spawned: 0 } => self.delay = 0,
            _ => self.delay = roll_delay(delays.0, delays.1, r),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_table() {
        let got: Vec<(u32, u32, u32)> = Tier::ALL.iter().map(|t| { let r = rules(*t); (r.mobs, r.tries, r.cap) }).collect();
        assert_eq!(got, vec![(4, 7, 12), (6, 10, 18), (8, 13, 24), (12, 18, 36)]);
        assert!(rules(Tier::Solarium).needs_player && !rules(Tier::Corona).needs_player);
        assert!(!rules(Tier::Corona).ignores_rules && rules(Tier::Radiant).ignores_rules);
        assert!(!rules(Tier::Solarium).persists && rules(Tier::Corona).persists);
        assert!(rules(Tier::Eclipse).flings && !rules(Tier::Radiant).flings);
    }

    #[test]
    fn delays_roll_in_range() {
        let mut r = Rng(7);
        for _ in 0..2000 {
            let d = roll_delay(200, 800, &mut r);
            assert!((200..=799).contains(&d));
        }
        assert_eq!(roll_delay(50, 50, &mut r), 50);
        assert_eq!(roll_delay(60, 10, &mut r), 60);
    }

    #[test]
    fn delay_config_needs_eight() {
        assert_eq!(parse_delays(&[200, 800, 100, 400, 50, 200, 25, 100]), Some(SpawnerConfig::default().delays));
        assert_eq!(parse_delays(&[1, 2, 3]), None);
        assert_eq!(parse_delays(&[1, 2, 3, 4, 5, 6, 7, -8]), None);
    }

    #[test]
    fn spots_avoid_own_column_and_stay_near() {
        let p = Pos::new(10, 64, -3);
        let mut r = Rng(99);
        for _ in 0..5000 {
            let s = spot(p, &mut r);
            assert!(!(s[0].floor() as i32 == p.x && s[2].floor() as i32 == p.z));
            assert!((s[0] - 10.5).abs() <= 4.0 && (s[2] + 2.5).abs() <= 4.0);
            assert!([63.0, 64.0, 65.0].contains(&s[1]));
        }
    }

    #[test]
    fn fling_ranges() {
        let mut r = Rng(3);
        for _ in 0..1000 {
            let v = fling(&mut r);
            assert!(v[0].abs() <= 1.25 && v[2].abs() <= 1.25 && (0.0..=2.5).contains(&v[1]));
        }
    }

    #[test]
    fn activity() {
        assert!(active(false, true, Tier::Corona, false));
        assert!(!active(true, true, Tier::Eclipse, true));
        assert!(!active(false, false, Tier::Eclipse, true));
        assert!(!active(false, true, Tier::Solarium, false));
        assert!(active(false, true, Tier::Solarium, true));
    }

    /// T-MAT-9 (the rule part): a corona core makes a tier-1 (Corona) spawner holding the spawner's mob.
    #[test]
    fn cores_eggs_and_vanilla_spawners() {
        assert_eq!(core_tier("corona_core"), Some(Tier::Corona));
        assert_eq!(core_tier("eclipse_core"), Some(Tier::Eclipse));
        assert_eq!(core_tier("fusion_core"), None);
        assert_eq!(core_of(Tier::Radiant), "radiant_core");
        assert_eq!(spawn_egg_entity("minecraft:zombie_spawn_egg").as_deref(), Some("minecraft:zombie"));
        assert_eq!(spawn_egg_entity("othermod:wisp_spawn_egg").as_deref(), Some("othermod:wisp"));
        assert_eq!(spawn_egg_entity("minecraft:egg"), None);
        assert_eq!(vanilla_spawner_mob(Some("zombie")).as_deref(), Some("minecraft:zombie"));
        assert_eq!(vanilla_spawner_mob(Some("")), None);
        assert_eq!(vanilla_spawner_mob(None), None);
    }

    #[test]
    fn cycle_counts_down_then_runs() {
        let mut c = Cycle::default();
        let mut r = Rng(5);
        assert_eq!(c.tick(), Step::Wait);
        assert_eq!(c.delay, 99);
        for _ in 0..99 {
            assert_eq!(c.tick(), Step::Wait);
        }
        assert_eq!(c.tick(), Step::Run);
        // Every try failed: run again next tick.
        c.after(RunEnd::Done { spawned: 0 }, (200, 800), &mut r);
        assert_eq!(c.tick(), Step::Run);
        c.after(RunEnd::Done { spawned: 2 }, (200, 800), &mut r);
        assert!((200..800).contains(&c.delay));
        c.delay = 0;
        c.after(RunEnd::Capped, (25, 100), &mut r);
        assert!((25..100).contains(&c.delay));
    }

    /// The M3 misc-block config keys (12): spawnerDelayTicks (8 entries), chestBlockedNames, extractorCostMultiplier.
    #[test]
    fn misc_block_keys_parse() {
        use crate::logic::config::Config;
        let text = "spawnerDelayTicks = [10, 20, 30, 40, 50, 60, 70, 80]\nchestBlockedNames = [backpack, mymod:crate]\nextractorCostMultiplier = 2.5\n";
        let (c, errors) = Config::parse(text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(c.spawner.delays, [(10, 20), (30, 40), (50, 60), (70, 80)]);
        assert_eq!(c.chest.blocked_names, vec!["backpack".to_owned(), "mymod:crate".to_owned()]);
        assert_eq!(c.extractor_cost_multiplier, 2.5);
        let (bad, errors) = Config::parse("spawnerDelayTicks = [1, 2, 3]\nextractorCostMultiplier = -1\n");
        assert_eq!(errors.len(), 2);
        assert_eq!(bad.spawner, SpawnerConfig::default());
        assert_eq!(bad.extractor_cost_multiplier, 1.0);
        let d = Config::default();
        assert_eq!(d.chest.blocked_names.len(), 5);
    }

    #[test]
    fn turn_speed_rises_near_a_spawn() {
        assert!(turn_per_tick(0) > turn_per_tick(400));
        assert!((turn_per_tick(0) - 50.0).abs() < 1e-9);
    }
}
