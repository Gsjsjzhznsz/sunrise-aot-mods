//! The Crystal Fixer's rules (`TileCrystalFixer`): which blocks it steps, what burns, and one run's progress.

/// The only fuel: a plain certus quartz crystal is refused (F-18).
pub(super) const FUEL: &str = "ae2:charged_certus_quartz_crystal";

/// The budding stages it walks up, worst first; flawless is never reached.
const CHAIN: [&str; 4] = ["ae2:quartz_block", "ae2:damaged_budding_quartz", "ae2:chipped_budding_quartz", "ae2:flawed_budding_quartz"];

/// Progress at which the block in front steps up a stage.
pub(super) const DONE: i32 = 100;
/// AE a tick it draws while working.
pub(super) const AE_PER_TICK: f64 = 50.0;
/// Game ticks between runs while working (upstream's fastest rate).
pub(super) const RUN_TICKS: u32 = 2;
/// A run adds `0..STEP_BOUND` progress.
const STEP_BOUND: u32 = 5;
/// A run burns one fuel one time in this many.
const FUEL_ONE_IN: u32 = 10;
/// The fuel slot's stack limit.
pub(super) const SLOT_LIMIT: u32 = 64;

/// Whether the item `id` may go in the fuel slot.
pub(super) fn takes_fuel(id: &str) -> bool {
    id == FUEL
}

/// The stage after `block`; None for flawed budding quartz, flawless, and any other block.
pub(super) fn next_stage(block: &str) -> Option<&'static str> {
    CHAIN.iter().position(|b| *b == block).and_then(|i| CHAIN.get(i + 1)).copied()
}

/// How many of `held` fit into a slot that already holds `have`.
pub(super) fn room_for(held: u32, have: u32) -> u32 {
    held.min(SLOT_LIMIT.saturating_sub(have))
}

/// Random whole numbers below a bound.
pub(super) trait Dice {
    fn below(&mut self, bound: u32) -> u32;
}

/// A splitmix64 stream: the server's own chances, nothing a client sees depends on the sequence.
pub(super) struct SplitMix(u64);

impl SplitMix {
    pub(super) fn seeded(game_time: i64, pos: [i32; 3]) -> Self {
        let at = pos.iter().fold(0u64, |h, c| h.rotate_left(21) ^ u64::from(*c as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        Self((game_time as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ at)
    }
}

impl Dice for SplitMix {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 32) as u32) % bound.max(1)
    }
}

/// What one run did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Run {
    /// The progress to keep.
    pub(super) progress: i32,
    /// The stage the block in front becomes.
    pub(super) grow_to: Option<&'static str>,
    /// One fuel burnt.
    pub(super) fuel_used: bool,
}

/// One run of `ticks` game ticks. `draw` takes AE from the grid and returns what came; without a block to fix and fuel,
/// progress falls to 0, and with no power it stays.
pub(super) fn work(progress: i32, front: Option<&str>, has_fuel: bool, ticks: u32, draw: &mut dyn FnMut(f64) -> f64, dice: &mut dyn Dice) -> Run {
    let idle = |progress| Run { progress, grow_to: None, fuel_used: false };
    let Some(next) = front.and_then(next_stage).filter(|_| has_fuel) else { return idle(0) };
    if draw(AE_PER_TICK * f64::from(ticks)) <= 0.0 {
        return idle(progress);
    }
    let progress = progress + dice.below(STEP_BOUND) as i32;
    let fuel_used = dice.below(FUEL_ONE_IN) == 0;
    if progress >= DONE { Run { progress: 0, grow_to: Some(next), fuel_used } } else { Run { progress, grow_to: None, fuel_used } }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Script(Vec<u32>);

    impl Dice for Script {
        fn below(&mut self, bound: u32) -> u32 {
            let n = self.0.remove(0);
            assert!(n < bound, "{n} is not below {bound}");
            n
        }
    }

    fn power(ae: f64) -> impl FnMut(f64) -> f64 {
        move |want| want.min(ae)
    }

    #[test]
    fn the_chain_runs_quartz_damaged_chipped_flawed_and_stops() {
        assert_eq!(next_stage("ae2:quartz_block"), Some("ae2:damaged_budding_quartz"));
        assert_eq!(next_stage("ae2:damaged_budding_quartz"), Some("ae2:chipped_budding_quartz"));
        assert_eq!(next_stage("ae2:chipped_budding_quartz"), Some("ae2:flawed_budding_quartz"));
        assert_eq!(next_stage("ae2:flawed_budding_quartz"), None);
        assert_eq!(next_stage("ae2:flawless_budding_quartz"), None);
        assert_eq!(next_stage("minecraft:stone"), None);
    }

    #[test]
    fn only_the_charged_crystal_is_fuel() {
        assert!(takes_fuel("ae2:charged_certus_quartz_crystal"));
        assert!(!takes_fuel("ae2:certus_quartz_crystal"));
        assert!(!takes_fuel("ae2:fluix_crystal"));
        assert!(!takes_fuel(""));
    }

    #[test]
    fn room_stops_at_the_slot_limit() {
        assert_eq!(room_for(10, 0), 10);
        assert_eq!(room_for(10, 60), 4);
        assert_eq!(room_for(10, 64), 0);
        assert_eq!(room_for(100, 0), 64);
        assert_eq!(room_for(5, 200), 0);
    }

    #[test]
    fn a_run_draws_fifty_ae_a_tick_and_adds_its_roll() {
        let mut asked = Vec::new();
        let run = work(10, Some("ae2:quartz_block"), true, 2, &mut |ae| { asked.push(ae); ae }, &mut Script(vec![3, 4]));
        assert_eq!(asked, vec![100.0]);
        assert_eq!(run, Run { progress: 13, grow_to: None, fuel_used: false });
        asked.clear();
        work(0, Some("ae2:quartz_block"), true, 10, &mut |ae| { asked.push(ae); ae }, &mut Script(vec![0, 1]));
        assert_eq!(asked, vec![500.0]);
    }

    #[test]
    fn one_roll_in_ten_burns_a_fuel() {
        let run = work(0, Some("ae2:quartz_block"), true, 2, &mut power(1e9), &mut Script(vec![0, 0]));
        assert!(run.fuel_used);
        let run = work(0, Some("ae2:quartz_block"), true, 2, &mut power(1e9), &mut Script(vec![0, 9]));
        assert!(!run.fuel_used);
    }

    #[test]
    fn reaching_one_hundred_steps_the_block_up_and_resets() {
        for (front, next) in [
            ("ae2:quartz_block", "ae2:damaged_budding_quartz"),
            ("ae2:damaged_budding_quartz", "ae2:chipped_budding_quartz"),
            ("ae2:chipped_budding_quartz", "ae2:flawed_budding_quartz"),
        ] {
            let run = work(96, Some(front), true, 2, &mut power(1e9), &mut Script(vec![4, 5]));
            assert_eq!(run, Run { progress: 0, grow_to: Some(next), fuel_used: false });
        }
        let short = work(95, Some("ae2:quartz_block"), true, 2, &mut power(1e9), &mut Script(vec![4, 5]));
        assert_eq!(short, Run { progress: 99, grow_to: None, fuel_used: false });
    }

    #[test]
    fn flawed_and_flawless_budding_quartz_are_left_alone() {
        for front in ["ae2:flawed_budding_quartz", "ae2:flawless_budding_quartz", "minecraft:air", "ae2:fluix_block"] {
            let run = work(50, Some(front), true, 2, &mut |_| panic!("drew power for {front}"), &mut Script(vec![]));
            assert_eq!(run, Run { progress: 0, grow_to: None, fuel_used: false });
        }
        assert_eq!(work(50, None, true, 2, &mut |_| panic!("drew power with nothing in front"), &mut Script(vec![])).progress, 0);
    }

    #[test]
    fn no_fuel_resets_progress_and_draws_nothing() {
        let run = work(50, Some("ae2:quartz_block"), false, 2, &mut |_| panic!("drew power without fuel"), &mut Script(vec![]));
        assert_eq!(run, Run { progress: 0, grow_to: None, fuel_used: false });
    }

    #[test]
    fn no_power_keeps_progress_and_burns_nothing() {
        let run = work(50, Some("ae2:quartz_block"), true, 2, &mut power(0.0), &mut Script(vec![]));
        assert_eq!(run, Run { progress: 50, grow_to: None, fuel_used: false });
    }

    #[test]
    fn a_short_grid_still_works() {
        let run = work(0, Some("ae2:quartz_block"), true, 2, &mut power(1.0), &mut Script(vec![2, 5]));
        assert_eq!(run.progress, 2);
    }

    #[test]
    fn the_dice_stay_below_their_bound_and_depend_on_the_seed() {
        let mut a = SplitMix::seeded(1000, [3, 64, -9]);
        let rolls: Vec<u32> = (0..200).map(|_| a.below(5)).collect();
        assert!(rolls.iter().all(|n| *n < 5));
        for n in 0..5 {
            assert!(rolls.contains(&n), "{n} never rolled");
        }
        let mut b = SplitMix::seeded(1000, [3, 64, -9]);
        assert_eq!(rolls, (0..200).map(|_| b.below(5)).collect::<Vec<_>>());
        let mut c = SplitMix::seeded(1002, [3, 64, -9]);
        assert_ne!(rolls, (0..200).map(|_| c.below(5)).collect::<Vec<_>>());
        assert_eq!(SplitMix::seeded(0, [0; 3]).below(0), 0);
    }
}
