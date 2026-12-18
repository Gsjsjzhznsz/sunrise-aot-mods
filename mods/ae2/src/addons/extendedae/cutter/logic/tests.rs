use super::*;
use crate::addons::extendedae::cutter::recipe::{FluidInput, ItemInput};
use crate::addons::extendedae::cutter::{BTN_AUTO_EXPORT, SLOTS};
use std::collections::HashSet;

struct Net {
    stored: f64,
    asked: Vec<f64>,
}

impl Grid for Net {
    fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
        let got = ae.min(self.stored);
        if modulate {
            self.stored -= got;
            self.asked.push(ae);
        }
        got
    }
}

fn net(stored: f64) -> Net {
    Net { stored, asked: Vec::new() }
}

fn gold_to_logic() -> Cut {
    Cut {
        id: "extendedae:cutter/logic".into(),
        input: ItemInput { ids: HashSet::from(["minecraft:gold_block".to_owned()]), amount: 1 },
        fluid: Some(FluidInput { fluid: "minecraft:water".into(), amount: 100 }),
        output: Output { id: "ae2:printed_logic_processor".into(), count: 9 },
    }
}

fn bench(cards: usize) -> Bench {
    Bench {
        input: Some(("minecraft:gold_block".into(), 2)),
        output: None,
        tank: Some(("minecraft:water".into(), 250)),
        cards,
    }
}

fn limit(_: &str) -> u32 {
    64
}

/// Ticks until a cut finishes: how many it took.
fn ticks_to_cut(cards: usize, grid: &mut Net) -> u32 {
    let (mut state, mut bench, all) = (State::default(), bench(cards), [gold_to_logic()]);
    for tick in 1..=1000 {
        if work_tick(&mut state, &mut bench, &all, 1.0, &limit, grid) {
            return tick;
        }
    }
    panic!("never finished");
}

#[test]
fn speed_factors_follow_the_cards() {
    assert_eq!([0, 1, 2, 3, 4].map(speed_factor), [2, 3, 5, 10, 50]);
    assert_eq!(speed_factor(9), 50);
}

#[test]
fn a_cut_takes_two_hundred_progress() {
    // 200 steps at 2, 3, 5, 10 and 50 a tick.
    let ticks: Vec<u32> = (0..=4).map(|cards| ticks_to_cut(cards, &mut net(1e9))).collect();
    assert_eq!(ticks, [100, 67, 40, 20, 4]);
}

#[test]
fn a_tick_costs_ten_ae_a_step_of_speed() {
    for (cards, ae) in [(0, 20.0), (1, 30.0), (2, 50.0), (3, 100.0), (4, 500.0)] {
        let (mut state, mut b, all) = (State::default(), bench(cards), [gold_to_logic()]);
        let mut grid = net(1e9);
        work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut grid);
        assert_eq!(grid.asked, [ae], "{cards} cards");
        assert_eq!(state.progress, speed_factor(cards));
    }
}

#[test]
fn the_power_multiplier_scales_the_ae_not_the_progress() {
    let (mut state, mut b, all) = (State::default(), bench(0), [gold_to_logic()]);
    let mut grid = net(1e9);
    work_tick(&mut state, &mut b, &all, 2.0, &limit, &mut grid);
    assert_eq!(grid.asked, [40.0]);
    assert_eq!(state.progress, 2);
}

#[test]
fn the_buffer_pays_before_the_grid() {
    let (mut state, mut b, all) = (State { internal: 50.0, ..State::default() }, bench(0), [gold_to_logic()]);
    let mut grid = net(1e9);
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut grid);
    assert_eq!((state.internal, grid.asked.len(), state.progress), (30.0, 0, 2));
    state.internal = 5.0;
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut grid);
    assert_eq!((state.internal, grid.asked), (0.0, vec![15.0]));
}

#[test]
fn a_short_supply_advances_by_the_whole_tenths_it_paid() {
    let (mut state, mut b, all) = (State::default(), bench(3), [gold_to_logic()]);
    // 100 AE a tick wanted, 47 given: 4 steps.
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut net(47.0));
    assert_eq!(state.progress, 4);
    // Under ten AE is no progress.
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut net(9.0));
    assert_eq!(state.progress, 4);
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut net(0.0));
    assert_eq!(state.progress, 4);
    assert!(state.working);
}

#[test]
fn a_finished_cut_takes_the_item_and_the_fluid_and_leaves_the_result() {
    let (mut state, mut b, all) = (State { progress: 199, ..State::default() }, bench(0), [gold_to_logic()]);
    assert!(work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut net(1e9)));
    assert_eq!(b.input, Some(("minecraft:gold_block".into(), 1)));
    assert_eq!(b.tank, Some(("minecraft:water".into(), 150)));
    assert_eq!(b.output, Some(("ae2:printed_logic_processor".into(), 9)));
    assert_eq!((state.progress, state.working), (0, false));
}

#[test]
fn the_last_item_and_the_last_fluid_empty_their_places() {
    let mut b = Bench { input: Some(("minecraft:gold_block".into(), 1)), output: None, tank: Some(("minecraft:water".into(), 100)), cards: 0 };
    let mut state = State { progress: 199, ..State::default() };
    assert!(work_tick(&mut state, &mut b, &[gold_to_logic()], 1.0, &limit, &mut net(1e9)));
    assert_eq!((b.input, b.tank), (None, None));
}

#[test]
fn results_stack_in_the_output_up_to_its_limit() {
    let all = [gold_to_logic()];
    let mut b = bench(0);
    b.output = Some(("ae2:printed_logic_processor".into(), 55));
    assert!(b.has_room(&all[0].output, &limit));
    b.output = Some(("ae2:printed_logic_processor".into(), 56));
    assert!(!b.has_room(&all[0].output, &limit), "56 + 9 is over 64");
    b.output = Some(("ae2:printed_silicon".into(), 1));
    assert!(!b.has_room(&all[0].output, &limit), "another item blocks it");
    // Items that stack to 16 give a limit of 16 in the slot.
    b.output = Some(("ae2:printed_logic_processor".into(), 8));
    assert!(!b.has_room(&all[0].output, &|_: &str| 16));
    b.output = None;
    assert!(b.has_room(&all[0].output, &|_: &str| 16));
    assert!(!b.has_room(&all[0].output, &|_: &str| 8), "9 do not fit in a stack of 8");
}

#[test]
fn a_full_output_stops_the_work_and_keeps_the_progress() {
    let (mut state, mut b, all) = (State { progress: 40, ..State::default() }, bench(0), [gold_to_logic()]);
    b.output = Some(("ae2:printed_logic_processor".into(), 60));
    let mut grid = net(1e9);
    assert!(!work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut grid));
    assert_eq!((state.progress, state.working, grid.asked.len()), (40, false, 0));
    b.output = None;
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut grid);
    assert_eq!((state.progress, state.working), (42, true));
}

#[test]
fn losing_the_recipe_resets_the_progress() {
    let (mut state, mut b, all) = (State { progress: 120, working: true, ..State::default() }, bench(0), [gold_to_logic()]);
    b.tank = Some(("minecraft:water".into(), 99));
    assert!(!work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut net(1e9)));
    assert_eq!((state.progress, state.working), (0, false));
    b.tank = Some(("minecraft:water".into(), 100));
    b.input = None;
    state.progress = 7;
    work_tick(&mut state, &mut b, &all, 1.0, &limit, &mut net(1e9));
    assert_eq!(state.progress, 0);
}

#[test]
fn an_idle_cutter_asks_the_grid_for_nothing() {
    let (mut state, mut b) = (State::default(), bench(0));
    let mut grid = net(1e9);
    work_tick(&mut state, &mut b, &[], 1.0, &limit, &mut grid);
    assert!(grid.asked.is_empty());
}

#[test]
fn the_state_round_trips_and_clamps() {
    let state = State { internal: 1234.5, progress: 77, auto_export: true, working: true };
    let mut nbt = Compound::new();
    state.write(&mut nbt);
    assert_eq!(State::from_nbt(&nbt), State { working: false, ..state });
    assert!(matches!(nbt.get(&js("internalCurrentPower")), Some(Tag::Double(_))));
    nbt.insert(js("progress"), Tag::Int(9999));
    nbt.insert(js("internalCurrentPower"), Tag::Double(1e9f64.to_bits()));
    let loaded = State::from_nbt(&nbt);
    assert_eq!((loaded.progress, loaded.internal), (MAX_STEPS, MAX_INTERNAL_AE));
    nbt.insert(js("progress"), Tag::Int(-5));
    assert_eq!(State::from_nbt(&nbt).progress, 0);
    assert_eq!(State::from_nbt(&Compound::new()), State::default());
}

#[test]
fn auto_export_starts_off_and_toggles() {
    let mut state = State::default();
    assert!(!state.auto_export);
    assert_eq!(apply_button(BTN_AUTO_EXPORT, &mut state), Some(()));
    assert!(state.auto_export);
    assert_eq!(apply_button(BTN_AUTO_EXPORT, &mut state), Some(()));
    assert!(!state.auto_export);
    assert_eq!(apply_button(99, &mut state), None);
    assert_eq!(apply_button(0, &mut state), None);
}

#[test]
fn the_menu_sees_progress_flags_and_tank() {
    let state = State { progress: 120, auto_export: true, working: true, ..State::default() };
    let tank = Some(("minecraft:water".to_owned(), 4500));
    let d = data_slots(&state, &tank);
    assert_eq!(d, [120, FLAG_AUTO_EXPORT | FLAG_WORKING, 4500]);
    assert_eq!(data_slots(&State::default(), &None), [0, 0, 0]);
    assert_eq!(data_slots(&State::default(), &Some(("a:b".into(), 99_999)))[D_TANK_MB], TANK_MB);
}

#[test]
fn slot_rules_take_ingredients_in_the_input_and_one_card_in_each_card_slot() {
    assert_eq!(slot_rule(INPUT, "minecraft:gold_block", || true), (true, None));
    assert_eq!(slot_rule(INPUT, "minecraft:dirt", || false), (false, None));
    assert_eq!(slot_rule(OUTPUT_SLOT, "minecraft:gold_block", || true), (false, None));
    for slot in CARDS {
        assert_eq!(slot_rule(slot, SPEED_CARD, || false), (true, Some(1)));
        assert_eq!(slot_rule(slot, "ae2:capacity_card", || true), (false, Some(1)));
    }
    assert!((0..SLOTS).all(|s| s == INPUT || s == OUTPUT_SLOT || CARDS.contains(&s)));
}

const OUTPUT_SLOT: usize = crate::addons::extendedae::cutter::OUTPUT;
