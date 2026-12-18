//! The cutter's rules with no host in them: the saved settings, the work loop, the slot rules and the menu's data
//! (`TileCircuitCutter`, `RecipeExecutor`), so each can be tested alone.

use super::recipe::{self, Cut, Output};
use super::{CARDS, D_FLAGS, D_PROGRESS, D_TANK_MB, DATA_SLOTS, FLAG_AUTO_EXPORT, FLAG_WORKING, INPUT, MAX_STEPS, TANK_MB};
use crate::addons::extendedae::machine_kit::power::{self, Grid};
use mod_api::{Compound, JavaString, Tag};

/// The AE the entity's own buffer holds.
pub(crate) const MAX_INTERNAL_AE: f64 = 8_000.0;
pub(crate) const SPEED_CARD: &str = "ae2:speed_card";
/// The AE a tick costs per step of speed.
const AE_PER_SPEED: i32 = 10;
/// The output slot's `AppEngInternalInventory(this, 1, 64)` limit.
const SLOT_LIMIT: u32 = 64;
const AUTO_EXPORT_DEFAULT: bool = false;

const K_PROGRESS: &str = "progress";
const K_EXPORT: &str = "auto_export";

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

/// The steps a tick by speed cards installed.
pub(crate) fn speed_factor(cards: usize) -> i32 {
    [2, 3, 5, 10, 50][cards.min(4)]
}

// ---- Saved state

/// What the entity keeps beside mod_api's `items` and `fluids`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct State {
    /// The entity's own buffer, AE.
    pub(crate) internal: f64,
    pub(crate) progress: i32,
    pub(crate) auto_export: bool,
    pub(crate) working: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { internal: 0.0, progress: 0, auto_export: AUTO_EXPORT_DEFAULT, working: false }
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
    /// `working` is not saved: the block's property says it, and a tick sets it again.
    pub(crate) fn from_nbt(nbt: &Compound) -> Self {
        Self {
            internal: power::read(nbt, MAX_INTERNAL_AE),
            progress: int_of(nbt, K_PROGRESS).unwrap_or(0).clamp(0, i64::from(MAX_STEPS)) as i32,
            auto_export: int_of(nbt, K_EXPORT).map_or(AUTO_EXPORT_DEFAULT, |v| v != 0),
            working: false,
        }
    }

    pub(crate) fn write(&self, nbt: &mut Compound) {
        power::write(nbt, self.internal);
        nbt.insert(js(K_PROGRESS), Tag::Int(self.progress));
        nbt.insert(js(K_EXPORT), Tag::Byte(i8::from(self.auto_export)));
    }

    /// The menu's `D_FLAGS`.
    pub(crate) fn flag_bits(&self) -> i32 {
        let bit = |on: bool, flag: i32| if on { flag } else { 0 };
        bit(self.auto_export, FLAG_AUTO_EXPORT) | bit(self.working, FLAG_WORKING)
    }
}

// ---- The slots a tick works on

/// A tank's fluid id and mB; None when empty.
pub(crate) type Tank = Option<(String, i32)>;

/// What the cutter holds, as ids and counts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bench {
    pub(crate) input: Option<(String, u32)>,
    pub(crate) output: Option<(String, u32)>,
    pub(crate) tank: Tank,
    pub(crate) cards: usize,
}

impl Bench {
    pub(crate) fn find<'a>(&self, all: &'a [Cut]) -> Option<&'a Cut> {
        let item = self.input.as_ref().map(|(id, n)| (id.as_str(), *n));
        let fluid = self.tank.as_ref().map(|(id, n)| (id.as_str(), *n));
        recipe::find(all, item, fluid)
    }

    /// Whether the output slot takes the whole result (`RecipeExecutor`'s room check).
    pub(crate) fn has_room(&self, result: &Output, stack_limit: &dyn Fn(&str) -> u32) -> bool {
        let limit = stack_limit(&result.id).clamp(1, SLOT_LIMIT);
        match &self.output {
            None => result.count <= limit,
            Some((held, n)) => *held == result.id && n + result.count <= limit,
        }
    }

    fn add_result(&mut self, result: &Output) {
        let held = self.output.as_ref().map_or(0, |(_, n)| *n);
        self.output = Some((result.id.clone(), held + result.count));
    }
}

/// One tick's work: returns whether a cut finished. `mult` is AE2's power usage multiplier: the amounts here are in
/// config units, the AE drawn is that times `mult`.
pub(crate) fn work_tick(
    state: &mut State,
    bench: &mut Bench,
    all: &[Cut],
    mult: f64,
    stack_limit: &dyn Fn(&str) -> u32,
    grid: &mut dyn Grid,
) -> bool {
    let Some(task) = bench.find(all) else {
        state.progress = 0;
        state.working = false;
        return false;
    };
    if !bench.has_room(&task.output, stack_limit) {
        state.working = false;
        return false;
    }
    state.working = true;

    // The inscriber's loop: a short supply pays what whole AE it has and moves the progress by a tenth of that.
    let speed = speed_factor(bench.cards);
    let full = AE_PER_SPEED * speed;
    let offered = power::draw(&mut state.internal, f64::from(full), mult, grid, false);
    let paid = if offered <= f64::from(full) - 0.01 { offered as i32 } else { full };
    power::draw(&mut state.internal, f64::from(paid), mult, grid, true);
    state.progress += paid / AE_PER_SPEED;

    if state.progress < MAX_STEPS {
        return false;
    }
    state.progress = 0;
    state.working = false;
    if !bench.has_room(&task.output, stack_limit) {
        return false;
    }
    bench.add_result(&task.output);
    recipe::consume(task, &mut bench.input, &mut bench.tank);
    true
}

// ---- The menu

/// Whether the menu lets `item` into `slot`, and the most it holds there: the input by `is_ingredient`, the output
/// nothing, each card slot one speed card.
pub(crate) fn slot_rule(slot: usize, item: &str, ingredient: impl FnOnce() -> bool) -> (bool, Option<u32>) {
    if slot == INPUT {
        (ingredient(), None)
    } else if CARDS.contains(&slot) {
        (item == SPEED_CARD, Some(1))
    } else {
        (false, None)
    }
}

/// The menu's data slots (`ContainerData`): progress, flags, the tank's mB.
pub(crate) fn data_slots(state: &State, tank: &Tank) -> [i32; DATA_SLOTS] {
    let mut d = [0; DATA_SLOTS];
    d[D_PROGRESS] = state.progress;
    d[D_FLAGS] = state.flag_bits();
    d[D_TANK_MB] = tank.as_ref().map_or(0, |t| t.1.clamp(0, TANK_MB));
    d
}

/// A menu button's effect: the toggled setting, or None for an id the cutter does not know.
pub(crate) fn apply_button(id: i32, state: &mut State) -> Option<()> {
    match id {
        super::BTN_AUTO_EXPORT => {
            state.auto_export = !state.auto_export;
            Some(())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
