//! The Reaction Chamber's rules with no host in them: power, progress, crafting, saved state, side mapping and the
//! menu's settings, so each can be tested alone (`ReactionChamberEntity.tickingRequest`).

use crate::addons::advanced_ae::recipes::{self, Output, Reaction};
use crate::addons::advanced_ae::wire::{self, MAX_STEPS, RELATIVE, TANK_IN, TANK_MB, TANK_OUT};
use mod_api::{Compound, Direction, JavaString, Tag};

/// `MAX_POWER_STORAGE`: the AE the entity's own buffer holds.
pub(crate) const MAX_INTERNAL_AE: f64 = 500_000.0;
/// The FE face's buffer: `MAX_INTERNAL_AE` at AE2's default 2 AE per FE.
pub(crate) const FE_BUFFER: i32 = 250_000;
pub(crate) const SPEED_CARD: &str = "ae2:speed_card";
/// The output slot's `AppEngInternalInventory(this, 1, 64)` limit.
const SLOT_LIMIT: u32 = 64;
/// What auto-export moves from the output slot at once (`extractItem(0, 64)`).
const EXPORT_ITEMS: u32 = 64;
/// The ticks of the grid's idle draw kept back when power runs short.
const IDLE_RESERVE_TICKS: f64 = 10.0;
/// `ConfigManager`'s default for `Settings.AUTO_EXPORT` on this entity.
const AUTO_EXPORT_DEFAULT: bool = true;

const K_POWER: &str = "internal_power";
const K_TIME: &str = "processing_time";
const K_EXPORT: &str = "auto_export";
const K_OUTPUTS: &str = "outputs";
const K_WORKING: &str = "working";
const K_WARNING: &str = "show_warning";

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

/// The steps a tick by speed cards installed.
pub(crate) fn speed_factor(cards: usize) -> i32 {
    [2, 3, 5, 10, 50][cards.min(4)]
}

/// The AE (config units) a tick costs at `progress`: `floor(energy / ceil(200 / speed) * min(1, (200 - progress) / speed))`.
pub(crate) fn power_cost(energy: i64, speed: i32, progress: i32) -> f64 {
    let left = MAX_STEPS - progress;
    let ratio = if left < speed { f64::from(left) / f64::from(speed) } else { 1.0 };
    let ticks = (f64::from(MAX_STEPS) / f64::from(speed)).ceil();
    (energy as f64 / ticks * ratio).floor()
}

// ---- Saved state

/// What the entity keeps beside mod_api's `items`, `fluids` and `energy`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct State {
    /// The entity's own buffer, AE.
    pub(crate) internal: f64,
    pub(crate) progress: i32,
    pub(crate) auto_export: bool,
    /// Bit i is `RELATIVE[i]`.
    pub(crate) sides: [bool; 6],
    pub(crate) working: bool,
    pub(crate) warning: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { internal: 0.0, progress: 0, auto_export: AUTO_EXPORT_DEFAULT, sides: [false; 6], working: false, warning: false }
    }
}

fn int_of(nbt: &Compound, key: &str) -> Option<i64> {
    match nbt.get(&js(key)) {
        Some(Tag::Int(v)) => Some(i64::from(*v)),
        Some(Tag::Long(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i64::from(*v)),
        Some(Tag::Byte(v)) => Some(i64::from(*v)),
        _ => None,
    }
}

impl State {
    pub(crate) fn from_nbt(nbt: &Compound) -> Self {
        let mut s = Self::default();
        s.internal = match nbt.get(&js(K_POWER)) {
            Some(Tag::Double(bits)) => f64::from_bits(*bits),
            Some(Tag::Float(bits)) => f64::from(f32::from_bits(*bits)),
            _ => 0.0,
        };
        s.internal = if s.internal.is_finite() { s.internal.clamp(0.0, MAX_INTERNAL_AE) } else { 0.0 };
        s.progress = int_of(nbt, K_TIME).unwrap_or(0).clamp(0, i64::from(MAX_STEPS)) as i32;
        s.auto_export = int_of(nbt, K_EXPORT).map_or(AUTO_EXPORT_DEFAULT, |v| v != 0);
        if let Some(Tag::List(list)) = nbt.get(&js(K_OUTPUTS)) {
            for tag in list {
                if let Tag::String(name) = tag
                    && let Some(i) = RELATIVE.iter().position(|r| *r == name.to_string_lossy())
                {
                    s.sides[i] = true;
                }
            }
        }
        s.working = int_of(nbt, K_WORKING).is_some_and(|v| v != 0);
        s.warning = int_of(nbt, K_WARNING).is_some_and(|v| v != 0);
        s
    }

    /// The warning is not kept across a reload (`showWarning` is a plain field upstream).
    pub(crate) fn after_reload(mut self) -> Self {
        self.warning = false;
        self
    }

    pub(crate) fn write(&self, nbt: &mut Compound) {
        nbt.insert(js(K_POWER), Tag::Double(self.internal.to_bits()));
        nbt.insert(js(K_TIME), Tag::Int(self.progress));
        nbt.insert(js(K_EXPORT), Tag::Byte(i8::from(self.auto_export)));
        let outputs = RELATIVE.iter().zip(self.sides).filter(|(_, on)| *on).map(|(n, _)| Tag::String(js(n))).collect();
        nbt.insert(js(K_OUTPUTS), Tag::List(outputs));
        nbt.insert(js(K_WORKING), Tag::Byte(i8::from(self.working)));
        nbt.insert(js(K_WARNING), Tag::Byte(i8::from(self.warning)));
    }

    /// Bit i of the menu's `D_SIDES`.
    pub(crate) fn side_bits(&self) -> i32 {
        (0..6).filter(|i| self.sides[*i]).fold(0, |bits, i| bits | 1 << i)
    }

    /// The menu's `D_FLAGS`: bit 0 auto-export, bit 1 insufficient power, bit 2 working.
    pub(crate) fn flag_bits(&self) -> i32 {
        i32::from(self.auto_export) | i32::from(self.warning) << 1 | i32::from(self.working) << 2
    }
}

// ---- The slots a tick works on

/// A tank's fluid id and mB; None when empty.
pub(crate) type Tank = Option<(String, i32)>;

/// What the chamber holds, as ids and counts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bench {
    pub(crate) inputs: Vec<Option<(String, u32)>>,
    pub(crate) output: Option<(String, u32)>,
    /// Indexed by `TANK_OUT` and `TANK_IN`.
    pub(crate) tanks: [Tank; 2],
    pub(crate) cards: usize,
}

impl Bench {
    pub(crate) fn find<'a>(&self, all: &'a [Reaction]) -> Option<&'a Reaction> {
        let items: Vec<Option<(&str, u32)>> = self.inputs.iter().map(|s| s.as_ref().map(|(id, n)| (id.as_str(), *n))).collect();
        let fluid = self.tanks[TANK_IN].as_ref().map(|(id, n)| (id.as_str(), *n));
        recipes::find(all, &items, fluid)
    }

    /// Whether the output slot or tank takes the whole result (`hasCraftWork`'s room check).
    pub(crate) fn has_room(&self, result: &Output, stack_limit: &dyn Fn(&str) -> u32) -> bool {
        match result {
            Output::Item { id, count } => {
                let limit = stack_limit(id).clamp(1, SLOT_LIMIT);
                match &self.output {
                    None => *count <= limit,
                    Some((held, n)) => held == id && n + count <= limit,
                }
            }
            Output::Fluid { id, amount } => match &self.tanks[TANK_OUT] {
                None => *amount <= TANK_MB,
                Some((held, n)) => held == id && n + amount <= TANK_MB,
            },
        }
    }

    fn add_result(&mut self, result: &Output) {
        match result {
            Output::Item { id, count } => {
                let held = self.output.as_ref().map_or(0, |(_, n)| *n);
                self.output = Some((id.clone(), held + count));
            }
            Output::Fluid { id, amount } => {
                let held = self.tanks[TANK_OUT].as_ref().map_or(0, |(_, n)| *n);
                self.tanks[TANK_OUT] = Some((id.clone(), held + amount));
            }
        }
    }
}

/// The grid a chamber is on, as the tick asks it (IEnergyService).
pub(crate) trait Grid {
    /// AE the grid gives for a request of `ae` (what would, when `modulate` is false).
    fn extract(&mut self, ae: f64, modulate: bool) -> f64;
    /// `getIdlePowerUsage`.
    fn idle(&self) -> f64;
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Own,
    Grid,
}

/// One tick's crafting (`tickingRequest` from `hasCraftWork` to the output): returns whether a craft finished.
/// `mult` is AE2's power usage multiplier: every amount here is in config units, the AE drawn is that times `mult`.
pub(crate) fn craft_tick(
    state: &mut State,
    bench: &mut Bench,
    all: &[Reaction],
    mult: f64,
    stack_limit: &dyn Fn(&str) -> u32,
    grid: &mut dyn Grid,
) -> bool {
    let Some(task) = bench.find(all) else {
        state.progress = 0;
        state.working = false;
        state.warning = false;
        return false;
    };
    if !bench.has_room(&task.output, stack_limit) {
        state.working = false;
        state.warning = false;
        return false;
    }
    state.working = true;
    let speed = speed_factor(bench.cards);
    let cost = power_cost(task.energy, speed, state.progress);
    let threshold = cost - 0.01;

    let own = (state.internal / mult).min(cost);
    let (mut source, mut have) = (Source::Own, own);
    if own < threshold {
        let from_grid = grid.extract(cost * mult, false) / mult;
        if from_grid > own {
            (source, have) = (Source::Grid, from_grid);
        }
    }
    let draw = |amount: f64, state: &mut State, grid: &mut dyn Grid| -> f64 {
        match source {
            Source::Own => {
                let taken = (amount * mult).min(state.internal).max(0.0);
                state.internal -= taken;
                taken / mult
            }
            Source::Grid => grid.extract(amount * mult, true) / mult,
        }
    };
    if have >= threshold {
        draw(cost, state, grid);
        state.progress += speed;
        state.warning = false;
    } else if have > 0.0 {
        let ratio = match source {
            Source::Own => have / cost,
            Source::Grid => (have - IDLE_RESERVE_TICKS * grid.idle()) / cost,
        };
        let factor = (ratio * f64::from(speed)).floor() as i32;
        if factor > 1 {
            let got = draw(cost * f64::from(factor) / f64::from(speed), state, grid);
            state.progress += (got / cost * f64::from(speed)).floor() as i32;
        }
        state.warning = true;
    }

    let mut crafted = false;
    if state.progress >= MAX_STEPS {
        state.progress = 0;
        if bench.has_room(&task.output, stack_limit) {
            bench.add_result(&task.output);
            recipes::consume(task, &mut bench.inputs, &mut bench.tanks[TANK_IN]);
            crafted = true;
        }
        state.working = false;
    }
    crafted
}

// ---- Auto-export

/// `BlockOrientation.getSide(RelativeSide)` for the four horizontal facings (spin 0): the world direction of
/// `RELATIVE[side]`.
pub(crate) fn world_side(facing: &str, side: usize) -> Direction {
    use Direction::{Down, East, North, South, Up, West};
    let [front, back, left, right] = match facing {
        "south" => [South, North, East, West],
        "east" => [East, West, North, South],
        "west" => [West, East, South, North],
        _ => [North, South, West, East],
    };
    [front, back, Up, Down, left, right][side]
}

/// What a chamber's neighbours take: each call moves what it can and returns the amount.
pub(crate) trait Sink {
    fn items(&mut self, side: Direction, id: &str, count: u32) -> u32;
    fn fluid(&mut self, side: Direction, id: &str, amount: i32) -> i32;
}

/// `pushOutResult`: the allowed sides in `RELATIVE` order, each given the output item and then the output tank, and
/// the walk stops after the first side that took anything. True when something moved.
pub(crate) fn push_out(state: &State, facing: &str, bench: &Bench, sink: &mut dyn Sink) -> bool {
    if !state.auto_export || (bench.output.is_none() && bench.tanks[TANK_OUT].is_none()) {
        return false;
    }
    for side in (0..RELATIVE.len()).filter(|i| state.sides[*i]) {
        let dir = world_side(facing, side);
        let mut moved = false;
        if let Some((id, n)) = &bench.output {
            moved |= sink.items(dir, id, (*n).min(EXPORT_ITEMS)) > 0;
        }
        if let Some((id, n)) = &bench.tanks[TANK_OUT] {
            moved |= sink.fluid(dir, id, *n) > 0;
        }
        if moved {
            return true;
        }
    }
    false
}

// ---- The menu

/// Whether the menu lets `item` into `slot`, and the most it holds there: inputs by `is_ingredient`, the output
/// nothing, each card slot one speed card.
pub(crate) fn slot_rule(slot: usize, item: &str, ingredient: impl FnOnce() -> bool) -> (bool, Option<u32>) {
    if wire::INPUTS.contains(&slot) {
        (ingredient(), None)
    } else if wire::CARDS.contains(&slot) {
        (item == SPEED_CARD, Some(1))
    } else {
        (false, None)
    }
}

/// What a menu button changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    None,
    State,
    Tank(usize),
}

/// `BTN_FLUSH_*`, `BTN_AUTO_EXPORT`, `BTN_CLEAR_SIDES` and `BTN_SIDE + i`; the tank buttons need the carried stack
/// and are the menu's.
pub(crate) fn apply_button(id: i32, state: &mut State, tanks: &mut [Tank; 2]) -> Edit {
    match id {
        wire::BTN_FLUSH_IN => flush(tanks, TANK_IN),
        wire::BTN_FLUSH_OUT => flush(tanks, TANK_OUT),
        wire::BTN_AUTO_EXPORT => {
            state.auto_export = !state.auto_export;
            Edit::State
        }
        wire::BTN_CLEAR_SIDES => {
            let changed = state.sides.iter().any(|s| *s);
            state.sides = [false; 6];
            if changed { Edit::State } else { Edit::None }
        }
        id if (wire::BTN_SIDE..wire::BTN_SIDE + RELATIVE.len() as i32).contains(&id) => {
            let i = (id - wire::BTN_SIDE) as usize;
            state.sides[i] = !state.sides[i];
            Edit::State
        }
        _ => Edit::None,
    }
}

fn flush(tanks: &mut [Tank; 2], tank: usize) -> Edit {
    if tanks[tank].take().is_some() { Edit::Tank(tank) } else { Edit::None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::recipes::{FluidInput, ItemInput};
    use std::collections::HashSet;

    fn recipe(energy: i64, output: Output) -> Reaction {
        Reaction {
            id: "advanced_ae:test".into(),
            inputs: vec![ItemInput { ids: HashSet::from(["ae2:printed_silicon".to_owned()]), amount: 4 }],
            fluid: FluidInput { fluid: "minecraft:water".into(), amount: 100 },
            output,
            energy,
        }
    }

    fn logic() -> Output {
        Output::Item { id: "ae2:logic_processor".into(), count: 4 }
    }

    fn bench() -> Bench {
        let mut inputs = vec![None; 9];
        inputs[0] = Some(("ae2:printed_silicon".to_owned(), 4));
        Bench { inputs, output: None, tanks: [None, Some(("minecraft:water".to_owned(), 1000))], cards: 0 }
    }

    struct FakeGrid {
        stored: f64,
        idle: f64,
    }

    impl Grid for FakeGrid {
        fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
            let got = ae.min(self.stored);
            if modulate {
                self.stored -= got;
            }
            got
        }
        fn idle(&self) -> f64 {
            self.idle
        }
    }

    const STACK: &dyn Fn(&str) -> u32 = &|_| 64;

    #[test]
    fn speed_table() {
        assert_eq!([0, 1, 2, 3, 4].map(speed_factor), [2, 3, 5, 10, 50]);
        assert_eq!(speed_factor(9), 50);
    }

    #[test]
    fn cost_a_tick_by_cards() {
        let at = |speed, progress| power_cost(20_000, speed, progress);
        assert_eq!([2, 3, 5, 10, 50].map(|s| at(s, 0)), [200.0, 298.0, 500.0, 1000.0, 5000.0]);
        // The last step costs only the share of it that is left.
        assert_eq!(at(2, 199), 100.0);
        assert_eq!(at(3, 199), 99.0);
        assert_eq!(at(50, 199), 100.0);
        assert_eq!(at(2, 198), 200.0);
    }

    #[test]
    fn a_full_craft_takes_the_ticks_the_cards_allow() {
        for (cards, ticks) in [(0, 100), (1, 67), (2, 40), (3, 20), (4, 4)] {
            let (mut state, mut bench) = (State { internal: MAX_INTERNAL_AE, ..State::default() }, bench());
            bench.cards = cards;
            let all = [recipe(20_000, logic())];
            let mut grid = FakeGrid { stored: 0.0, idle: 0.0 };
            let mut n = 0;
            while !craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid) {
                n += 1;
                assert!(n < 1000);
            }
            assert_eq!(n + 1, ticks, "{cards} cards");
            assert_eq!(bench.output, Some(("ae2:logic_processor".to_owned(), 4)));
            assert_eq!(bench.inputs[0], None);
            assert_eq!(bench.tanks[TANK_IN], Some(("minecraft:water".to_owned(), 900)));
            assert!(!state.working && state.progress == 0);
        }
    }

    #[test]
    fn the_multiplier_scales_what_is_drawn() {
        let (mut state, mut bench) = (State { internal: 1000.0, ..State::default() }, bench());
        let all = [recipe(20_000, logic())];
        let mut grid = FakeGrid { stored: 0.0, idle: 0.0 };
        craft_tick(&mut state, &mut bench, &all, 2.0, STACK, &mut grid);
        assert_eq!(state.internal, 1000.0 - 200.0 * 2.0);
        assert_eq!(state.progress, 2);
    }

    #[test]
    fn partial_power_from_the_buffer_gives_no_progress_at_factor_one() {
        let (mut state, mut bench) = (State { internal: 50.0, ..State::default() }, bench());
        let all = [recipe(10_000, logic())];
        let mut grid = FakeGrid { stored: 0.0, idle: 0.0 };
        // Speed 2: cost 100 AE a tick; 50 is a ratio of 0.5, so a factor of floor(0.5 * 2) = 1.
        craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid);
        assert_eq!(state.progress, 0);
        assert!(state.warning);
        assert_eq!(state.internal, 50.0);
    }

    #[test]
    fn partial_power_above_factor_one_progresses_and_warns() {
        let (mut state, mut bench) = (State { internal: 75.0, ..State::default() }, bench());
        bench.cards = 4;
        let all = [recipe(400, logic())];
        let mut grid = FakeGrid { stored: 0.0, idle: 0.0 };
        // Speed 50: cost 100 a tick; 75 is a ratio of 0.75, so a factor of 37 steps for 74 AE.
        craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid);
        assert_eq!(state.progress, 37);
        assert!(state.warning);
        assert_eq!(state.internal, 1.0);
    }

    #[test]
    fn the_grid_keeps_ten_ticks_of_idle_back_when_it_runs_short() {
        let (mut state, mut bench) = (State::default(), bench());
        bench.cards = 4;
        let all = [recipe(400, logic())];
        let mut grid = FakeGrid { stored: 90.0, idle: 4.0 };
        // Cost 100; the grid has 90, less 10 * 4 idle: a ratio of 0.5, so a factor of 25.
        craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid);
        assert_eq!(state.progress, 25);
        assert!(state.warning);
        assert_eq!(grid.stored, 90.0 - 50.0);
    }

    #[test]
    fn full_power_from_the_grid_clears_the_warning() {
        let (mut state, mut bench) = (State { warning: true, ..State::default() }, bench());
        let all = [recipe(20_000, logic())];
        let mut grid = FakeGrid { stored: 10_000.0, idle: 1.0 };
        craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid);
        assert_eq!((state.progress, state.warning, state.working), (2, false, true));
        assert_eq!(grid.stored, 10_000.0 - 200.0);
    }

    #[test]
    fn the_buffer_pays_before_the_grid() {
        let (mut state, mut bench) = (State { internal: 1000.0, ..State::default() }, bench());
        let all = [recipe(20_000, logic())];
        let mut grid = FakeGrid { stored: 10_000.0, idle: 0.0 };
        craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid);
        assert_eq!((state.internal, grid.stored), (800.0, 10_000.0));
    }

    #[test]
    fn no_recipe_resets_progress_and_working() {
        let (mut state, mut bench) = (State { progress: 80, working: true, warning: true, ..State::default() }, bench());
        bench.inputs[0] = None;
        let mut grid = FakeGrid { stored: 1e6, idle: 0.0 };
        assert!(!craft_tick(&mut state, &mut bench, &[recipe(20_000, logic())], 1.0, STACK, &mut grid));
        assert_eq!((state.progress, state.working, state.warning), (0, false, false));
    }

    #[test]
    fn a_full_output_pauses_the_craft() {
        let (mut state, mut bench) = (State { progress: 40, working: true, ..State::default() }, bench());
        bench.output = Some(("ae2:logic_processor".to_owned(), 62));
        let mut grid = FakeGrid { stored: 1e6, idle: 0.0 };
        assert!(!craft_tick(&mut state, &mut bench, &[recipe(20_000, logic())], 1.0, STACK, &mut grid));
        assert_eq!((state.progress, state.working, grid.stored), (40, false, 1e6));
    }

    #[test]
    fn room_for_items_and_fluids() {
        let mut b = bench();
        let item = |n| Output::Item { id: "ae2:logic_processor".into(), count: n };
        assert!(b.has_room(&item(64), STACK));
        assert!(!b.has_room(&item(65), STACK));
        b.output = Some(("ae2:logic_processor".to_owned(), 60));
        assert!(b.has_room(&item(4), STACK));
        assert!(!b.has_room(&item(5), STACK));
        b.output = Some(("ae2:calculation_processor".to_owned(), 1));
        assert!(!b.has_room(&item(1), STACK));
        // A 16 stack limit binds below the slot's 64.
        b.output = None;
        assert!(!b.has_room(&item(17), &|_| 16));

        let fluid = |n| Output::Fluid { id: "advanced_ae:quantum_infusion_source".into(), amount: n };
        assert!(b.has_room(&fluid(16_000), STACK));
        b.tanks[TANK_OUT] = Some(("advanced_ae:quantum_infusion_source".to_owned(), 15_000));
        assert!(b.has_room(&fluid(1000), STACK));
        assert!(!b.has_room(&fluid(1001), STACK));
        b.tanks[TANK_OUT] = Some(("minecraft:lava".to_owned(), 1));
        assert!(!b.has_room(&fluid(1), STACK));
    }

    #[test]
    fn a_fluid_result_goes_to_the_output_tank() {
        let (mut state, mut bench) = (State { progress: 198, internal: MAX_INTERNAL_AE, ..State::default() }, bench());
        let all = [recipe(20_000, Output::Fluid { id: "advanced_ae:quantum_infusion_source".into(), amount: 250 })];
        let mut grid = FakeGrid { stored: 0.0, idle: 0.0 };
        assert!(craft_tick(&mut state, &mut bench, &all, 1.0, STACK, &mut grid));
        assert_eq!(bench.tanks[TANK_OUT], Some(("advanced_ae:quantum_infusion_source".to_owned(), 250)));
        assert_eq!(bench.output, None);
    }

    #[test]
    fn world_sides_for_each_facing() {
        use Direction::{Down, East, North, South, Up, West};
        let expect = [
            ("north", [North, South, Up, Down, West, East]),
            ("south", [South, North, Up, Down, East, West]),
            ("east", [East, West, Up, Down, North, South]),
            ("west", [West, East, Up, Down, South, North]),
        ];
        for (facing, sides) in expect {
            for (i, want) in sides.into_iter().enumerate() {
                assert_eq!(world_side(facing, i), want, "{facing} {}", RELATIVE[i]);
            }
        }
    }

    #[derive(Default)]
    struct Chest {
        taken: Vec<(Direction, String, u32)>,
        takes: Vec<Direction>,
        fluids: Vec<(Direction, i32)>,
    }

    impl Sink for Chest {
        fn items(&mut self, side: Direction, id: &str, count: u32) -> u32 {
            if self.takes.contains(&side) {
                self.taken.push((side, id.to_owned(), count));
                count
            } else {
                0
            }
        }
        fn fluid(&mut self, side: Direction, _id: &str, amount: i32) -> i32 {
            self.fluids.push((side, amount));
            if self.takes.contains(&side) { amount } else { 0 }
        }
    }

    fn exporting(sides: &[usize]) -> State {
        let mut s = State::default();
        for i in sides {
            s.sides[*i] = true;
        }
        s
    }

    #[test]
    fn export_stops_after_the_first_side_that_took_items() {
        let mut b = bench();
        b.output = Some(("ae2:logic_processor".to_owned(), 100));
        b.tanks[TANK_OUT] = Some(("minecraft:lava".to_owned(), 500));
        // FRONT, BACK and LEFT are allowed; the chest on BACK (south) and LEFT (west) both take.
        let state = exporting(&[0, 1, 4]);
        let mut sink = Chest { takes: vec![Direction::South, Direction::West], ..Chest::default() };
        assert!(push_out(&state, "north", &b, &mut sink));
        assert_eq!(sink.taken, vec![(Direction::South, "ae2:logic_processor".to_owned(), 64)]);
        // The first side refused both; the second took the items and the fluid; the third was never asked.
        assert_eq!(sink.fluids, vec![(Direction::North, 500), (Direction::South, 500)]);
    }

    #[test]
    fn export_does_nothing_without_sides_a_setting_or_output() {
        let mut b = bench();
        b.output = Some(("ae2:logic_processor".to_owned(), 1));
        let mut sink = Chest { takes: Direction::ALL.to_vec(), ..Chest::default() };
        assert!(!push_out(&State::default(), "north", &b, &mut sink));
        let mut off = exporting(&[0]);
        off.auto_export = false;
        assert!(!push_out(&off, "north", &b, &mut sink));
        b.output = None;
        assert!(!push_out(&exporting(&[0]), "north", &b, &mut sink));
        assert!(sink.taken.is_empty() && sink.fluids.is_empty());
    }

    #[test]
    fn export_moves_what_a_neighbour_takes_of_the_tank_alone() {
        let mut b = bench();
        b.tanks[TANK_OUT] = Some(("minecraft:lava".to_owned(), 500));
        let mut sink = Chest { takes: vec![Direction::Up], ..Chest::default() };
        assert!(push_out(&exporting(&[2]), "east", &b, &mut sink));
        assert_eq!(sink.fluids, vec![(Direction::Up, 500)]);
    }

    #[test]
    fn saved_state_round_trips_every_key() {
        let state = State { internal: 12_345.5, progress: 137, auto_export: false, sides: [true, false, true, false, false, true], working: true, warning: true };
        let mut nbt = Compound::new();
        nbt.insert(js("items"), Tag::List(Vec::new()));
        state.write(&mut nbt);
        assert_eq!(State::from_nbt(&nbt), state);
        assert!(nbt.get(&js("items")).is_some());
        for key in [K_POWER, K_TIME, K_EXPORT, K_OUTPUTS, K_WORKING, K_WARNING] {
            assert!(nbt.get(&js(key)).is_some(), "{key} not saved");
        }
        assert_eq!(State::from_nbt(&nbt).after_reload().warning, false);
        let Some(Tag::List(outputs)) = nbt.get(&js(K_OUTPUTS)) else { panic!("outputs") };
        let names: Vec<String> = outputs.iter().filter_map(|t| if let Tag::String(s) = t { Some(s.to_string_lossy()) } else { None }).collect();
        assert_eq!(names, ["FRONT", "TOP", "RIGHT"]);
    }

    #[test]
    fn a_fresh_entity_exports_on_with_no_side_allowed() {
        let state = State::from_nbt(&Compound::new());
        assert!(state.auto_export);
        assert_eq!(state.sides, [false; 6]);
        assert_eq!((state.internal, state.progress, state.working, state.warning), (0.0, 0, false, false));
    }

    #[test]
    fn saved_values_are_clamped() {
        let mut nbt = Compound::new();
        nbt.insert(js(K_POWER), Tag::Double(9e9_f64.to_bits()));
        nbt.insert(js(K_TIME), Tag::Int(999));
        nbt.insert(js(K_OUTPUTS), Tag::List(vec![Tag::String(js("NOPE")), Tag::String(js("BOTTOM"))]));
        let state = State::from_nbt(&nbt);
        assert_eq!((state.internal, state.progress), (MAX_INTERNAL_AE, MAX_STEPS));
        assert_eq!(state.sides, [false, false, false, true, false, false]);
    }

    #[test]
    fn menu_data_bits() {
        let state = State { auto_export: true, warning: true, working: true, sides: [true, false, false, false, true, false], ..State::default() };
        assert_eq!(state.flag_bits(), 0b111);
        assert_eq!(state.side_bits(), 0b01_0001);
        assert_eq!(State { auto_export: false, ..State::default() }.flag_bits(), 0);
    }

    #[test]
    fn slot_rules_by_slot() {
        assert_eq!(slot_rule(0, "ae2:printed_silicon", || true), (true, None));
        assert_eq!(slot_rule(8, "minecraft:dirt", || false), (false, None));
        assert_eq!(slot_rule(wire::OUTPUT, "ae2:logic_processor", || true), (false, None));
        for card in wire::CARDS {
            assert_eq!(slot_rule(card, SPEED_CARD, || false), (true, Some(1)));
            assert_eq!(slot_rule(card, "ae2:capacity_card", || true), (false, Some(1)));
        }
    }

    #[test]
    fn buttons_edit_the_settings_and_flush_the_tanks() {
        let mut state = State::default();
        let mut tanks = [Some(("minecraft:lava".to_owned(), 5)), Some(("minecraft:water".to_owned(), 7))];
        assert_eq!(apply_button(wire::BTN_AUTO_EXPORT, &mut state, &mut tanks), Edit::State);
        assert!(!state.auto_export);
        assert_eq!(apply_button(wire::BTN_SIDE + 4, &mut state, &mut tanks), Edit::State);
        assert_eq!(apply_button(wire::BTN_SIDE, &mut state, &mut tanks), Edit::State);
        assert_eq!(state.sides, [true, false, false, false, true, false]);
        assert_eq!(apply_button(wire::BTN_SIDE + 4, &mut state, &mut tanks), Edit::State);
        assert_eq!(apply_button(wire::BTN_CLEAR_SIDES, &mut state, &mut tanks), Edit::State);
        assert_eq!(state.sides, [false; 6]);
        assert_eq!(apply_button(wire::BTN_CLEAR_SIDES, &mut state, &mut tanks), Edit::None);
        assert_eq!(apply_button(wire::BTN_FLUSH_IN, &mut state, &mut tanks), Edit::Tank(TANK_IN));
        assert_eq!(tanks[TANK_IN], None);
        assert!(tanks[TANK_OUT].is_some());
        assert_eq!(apply_button(wire::BTN_FLUSH_IN, &mut state, &mut tanks), Edit::None);
        assert_eq!(apply_button(wire::BTN_FLUSH_OUT, &mut state, &mut tanks), Edit::Tank(TANK_OUT));
        assert_eq!(apply_button(wire::BTN_SIDE + 6, &mut state, &mut tanks), Edit::None);
        assert_eq!(apply_button(99, &mut state, &mut tanks), Edit::None);
    }
}
