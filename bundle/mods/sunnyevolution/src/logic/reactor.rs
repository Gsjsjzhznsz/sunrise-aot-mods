//! The stellar reactor (08-reactor.md): structure check, fuel and the fuel screen's clicks, the states and their
//! buttons, energy injection, the running maths (temperature, saturation, field drain, fuel use), the offline
//! decay, meltdown and its countdowns, the blast radius and the large explosion's ring calculation, the core's
//! block-burning sphere, comparator output and the server's checks on requests (Q19, Q20, Q21, Q26).
//! Plain numbers only: the game side moves items, energy and blocks and feeds the results back in.

use super::{Axis, Dir, Pos, Rng};
use std::collections::HashSet;

// ---------------------------------------------------------------------------------------------------------------
// Config (12-config.md "Reactor")
// ---------------------------------------------------------------------------------------------------------------

/// Reactor options (12 "Reactor"). Kept here until `config.rs` gets a reactor section.
#[derive(Clone, Debug, PartialEq)]
pub struct ReactorConfig {
    /// `reactorOutputMult`
    pub output_mult: f64,
    /// `reactorFuelMult`
    pub fuel_mult: f64,
    /// `reactorBlastScale`
    pub blast_scale: f64,
    /// `reactorSmallBlastOnly`
    pub small_blast_only: bool,
}

impl Default for ReactorConfig {
    fn default() -> Self {
        ReactorConfig { output_mult: 1.0, fuel_mult: 1.0, blast_scale: 1.0, small_blast_only: false }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Structure (08 "Structure")
// ---------------------------------------------------------------------------------------------------------------

/// Nearest and farthest distance at which a component is looked for.
pub const SCAN_MIN: i32 = 4;
pub const SCAN_MAX: i32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Stabilizer,
    Injector,
}

/// What a position holds, as the structure scan sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Air,
    /// A reactor component and the way it faces.
    Component(Part, Dir),
    /// Any other block.
    Other,
}

/// A valid reactor structure: the plane's normal axis, the four stabilizers and 0..2 injectors (position, facing).
#[derive(Clone, Debug, PartialEq)]
pub struct Structure {
    pub axis: Axis,
    pub stabilizers: Vec<(Pos, Dir)>,
    pub injectors: Vec<(Pos, Dir)>,
}

/// The component recorded for each of the six directions (08 "Structure"): the first non-air block at distance
/// 4..7, if it is a component facing the core. Blocks closer than 4 are not looked at.
pub fn scan_directions(core: Pos, probe: &dyn Fn(Pos) -> Probe) -> [Option<(Part, Pos, Dir)>; 6] {
    let mut out = [None; 6];
    for (i, dir) in Dir::ALL.into_iter().enumerate() {
        for dist in SCAN_MIN..=SCAN_MAX {
            let p = core + dir.offset() * dist;
            match probe(p) {
                Probe::Air => continue,
                Probe::Component(part, facing) => {
                    if facing == dir.opposite() {
                        out[i] = Some((part, p, facing));
                    }
                    break;
                }
                Probe::Other => break,
            }
        }
    }
    out
}

/// The structure rule: exactly 4 stabilizers in a "+" around one axis, each facing the core; the 2 directions
/// along that axis may each hold an injector. Zero injectors is still a valid structure (S19: the spec says
/// "may"; the field then simply cannot be charged).
pub fn check_structure(core: Pos, probe: &dyn Fn(Pos) -> Probe) -> Option<Structure> {
    let found = scan_directions(core, probe);
    let stab: Vec<Dir> =
        Dir::ALL.into_iter().zip(found.iter()).filter(|(_, f)| matches!(f, Some((Part::Stabilizer, _, _)))).map(|(d, _)| d).collect();
    if stab.len() != 4 {
        return None;
    }
    let axis = [Axis::Y, Axis::Z, Axis::X].into_iter().find(|&a| stab.iter().all(|d| d.axis() != a))?;
    let mut s = Structure { axis, stabilizers: Vec::new(), injectors: Vec::new() };
    for (i, d) in Dir::ALL.into_iter().enumerate() {
        match found[i] {
            Some((Part::Stabilizer, p, f)) => s.stabilizers.push((p, f)),
            Some((Part::Injector, p, f)) if d.axis() == axis => s.injectors.push((p, f)),
            _ => {}
        }
    }
    Some(s)
}

/// Where the meltdown's power-4 explosions go: one block in front of each component, on the core side.
pub fn component_blast_points(s: &Structure) -> Vec<Pos> {
    s.stabilizers.iter().chain(s.injectors.iter()).map(|&(p, f)| p.offset(f)).collect()
}

/// An injector takes energy only on its back face (the face away from the core). `side` = the injector's face the
/// energy arrives on.
pub fn injector_accepts_side(facing: Dir, side: Dir) -> bool {
    side == facing.opposite()
}

/// A stabilizer pushes into the block behind it (away from the core).
pub fn stabilizer_output_side(facing: Dir) -> Dir {
    facing.opposite()
}

// ---------------------------------------------------------------------------------------------------------------
// Fuel (08 "Fuel", Q19)
// ---------------------------------------------------------------------------------------------------------------

/// Max fuel + converted units: 8 blocks plus 15.
pub const MAX_UNITS: f64 = 10_368.0 + 15.0;
/// The least fuel (fuel + converted) a charge needs.
pub const MIN_CHARGE_UNITS: f64 = 144.0;
/// Units of the three sizes, largest first.
pub const UNIT_SIZES: [u32; 3] = [1296, 144, 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FuelItem {
    RadiantBlock,
    RadiantIngot,
    RadiantNugget,
    LargeFragment,
    MediumFragment,
    SmallFragment,
}

impl FuelItem {
    pub const ALL: [FuelItem; 6] = [
        FuelItem::RadiantBlock,
        FuelItem::RadiantIngot,
        FuelItem::RadiantNugget,
        FuelItem::LargeFragment,
        FuelItem::MediumFragment,
        FuelItem::SmallFragment,
    ];
    /// Size index 0 (largest) .. 2.
    pub fn size(self) -> usize {
        self as usize % 3
    }
    pub fn units(self) -> u32 {
        UNIT_SIZES[self.size()]
    }
    /// Eclipse fragments are converted fuel (they add to X, not F).
    pub fn is_converted(self) -> bool {
        (self as usize) >= 3
    }
    pub fn of(converted: bool, size: usize) -> FuelItem {
        FuelItem::ALL[size.min(2) + if converted { 3 } else { 0 }]
    }
    pub fn id(self) -> &'static str {
        [
            "radiant_solarium_block",
            "radiant_solarium_ingot",
            "radiant_solarium_nugget",
            "large_eclipse_fragment",
            "medium_eclipse_fragment",
            "small_eclipse_fragment",
        ][self as usize]
    }
}

/// The floor amounts the screen shows for a total: [blocks, ingots, nuggets] (or fragment sizes).
pub fn floor_amounts(units: f64) -> [u32; 3] {
    let u = units.max(0.0);
    let rest = u % 1296.0;
    [(u / 1296.0).floor() as u32, (rest / 144.0).floor() as u32, ((rest % 144.0) / 16.0).floor() as u32]
}

/// One of the six fuel slots: 3 "fuel in" (F), 3 "converted out" (X); `size` 0 = largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuelSlot {
    pub converted: bool,
    pub size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    Right,
    /// Shift-click, number keys, drag-splitting and the rest: never act on fuel slots.
    Other,
}

/// What the player holds on the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Empty,
    Fuel(FuelItem, u32),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FuelClick {
    Nothing,
    /// Take this many of the held item from the cursor.
    Inserted(FuelItem, u32),
    /// Put this stack on the (empty) cursor.
    Taken(FuelItem, u32),
}

// ---------------------------------------------------------------------------------------------------------------
// States, buttons and requests (08 "States", Q26)
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Invalid,
    Cold,
    WarmingUp,
    Running,
    Stopping,
    Cooling,
    BeyondHope,
}

impl State {
    pub const ALL: [State; 7] =
        [State::Invalid, State::Cold, State::WarmingUp, State::Running, State::Stopping, State::Cooling, State::BeyondHope];
    pub fn name(self) -> &'static str {
        ["invalid", "cold", "warming_up", "running", "stopping", "cooling", "beyond_hope"][self as usize]
    }
    pub fn from_name(s: &str) -> Option<State> {
        State::ALL.into_iter().find(|x| x.name() == s)
    }
    /// The offline states (08 "Offline").
    pub fn offline(self) -> bool {
        matches!(self, State::Invalid | State::Cold | State::Cooling)
    }
    /// States in which the core burns blocks inside its sphere (08 "Blocks inside the core").
    pub fn burns_blocks(self) -> bool {
        matches!(self, State::WarmingUp | State::Running | State::Stopping | State::BeyondHope)
    }
}

/// A screen button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Charge,
    Activate,
    Shutdown,
    ToggleFailSafe,
}

/// The player behind a screen request (Q26).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Requester {
    /// Distance from the player to the core.
    pub distance: f64,
    /// The player has this reactor's screen open.
    pub screen_open: bool,
    pub alive: bool,
}

/// The screen's access distance.
pub const ACCESS_DISTANCE: f64 = 16.0;

impl Requester {
    pub fn allowed(&self) -> bool {
        self.screen_open && self.alive && self.distance <= ACCESS_DISTANCE
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Comparator (08 "Comparator output", Q21)
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ComparatorMode {
    #[default]
    Temperature,
    TemperatureInverted,
    Field,
    FieldInverted,
    Saturation,
    SaturationInverted,
    Conversion,
    ConversionInverted,
}

impl ComparatorMode {
    /// In screen order.
    pub const ALL: [ComparatorMode; 8] = [
        ComparatorMode::Temperature,
        ComparatorMode::TemperatureInverted,
        ComparatorMode::Field,
        ComparatorMode::FieldInverted,
        ComparatorMode::Saturation,
        ComparatorMode::SaturationInverted,
        ComparatorMode::Conversion,
        ComparatorMode::ConversionInverted,
    ];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn from_index(i: i64) -> Option<ComparatorMode> {
        usize::try_from(i).ok().and_then(|i| ComparatorMode::ALL.get(i).copied())
    }
    pub fn inverted(self) -> bool {
        self as usize % 2 == 1
    }
}

/// Where the screen was opened from: the comparator mode panel needs a component (T-RX-24).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenOrigin {
    Core,
    Component(Pos),
}

pub fn mode_button_enabled(origin: ScreenOrigin) -> bool {
    matches!(origin, ScreenOrigin::Component(_))
}

/// Server check of a comparator mode change (Q26): a valid requester, one of the eight modes, and a component
/// bound to this core.
pub fn accept_mode_change(who: &Requester, mode: i64, component_bound: bool) -> Option<ComparatorMode> {
    if !who.allowed() || !component_bound {
        return None;
    }
    ComparatorMode::from_index(mode)
}

fn signal(v: f64) -> u8 {
    if v.is_nan() { 0 } else { v.trunc().clamp(0.0, 15.0) as u8 }
}

/// Linear map of `v` from [a0, a1] to [b0, b1], not clamped.
pub fn map_range(v: f64, a0: f64, a1: f64, b0: f64, b1: f64) -> f64 {
    b0 + (v - a0) * (b1 - b0) / (a1 - a0)
}

// ---------------------------------------------------------------------------------------------------------------
// Running maths (08 "Running maths", "Energy injection")
// ---------------------------------------------------------------------------------------------------------------

/// drainFactor of 08 "Field drain" (also scales fuel use).
pub fn drain_factor(temp: f64) -> f64 {
    if temp > 8000.0 {
        1.0 + (temp - 8000.0).powi(2) * 0.0000025
    } else if temp > 2000.0 {
        1.0
    } else if temp > 1000.0 {
        (temp - 1000.0) / 1000.0
    } else {
        0.0
    }
}

/// The share of injected energy that reaches the field at this temperature (08 "Energy injection").
pub fn field_temp_factor(temp: f64) -> f64 {
    if temp <= 15000.0 { 1.0 } else { 1.0 - ((temp - 15000.0) / 10000.0).min(1.0) }
}

/// One tick's numbers of a Running/Stopping reactor, all from the values at the start of the tick.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rates {
    /// c, -0.3 .. 1.0
    pub conversion: f64,
    pub rise: f64,
    /// The general temperature change, rise x 10 (Stopping may cool instead).
    pub temp_change: f64,
    pub base_max: f64,
    pub max_gen: f64,
    /// E/t added to saturation (floored when added).
    pub generation: f64,
    pub drain_factor: f64,
    pub field_drain: f64,
    /// Display only: fieldDrain / (1 - field/maxField).
    pub field_input_rate: f64,
    pub fuel_use: f64,
}

// ---------------------------------------------------------------------------------------------------------------
// Meltdown and blast (08 "Beyond hope")
// ---------------------------------------------------------------------------------------------------------------

/// The large blast's radius: map(Ft, 144 -> 50, 10368 -> 350) x reactorBlastScale, not clamped.
pub fn blast_radius(ft: f64, scale: f64) -> f64 {
    map_range(ft, 144.0, 10_368.0, 50.0, 350.0) * scale
}

/// The minimum delay / small-blast countdown: 1200 + random(0..2399) ticks.
pub fn meltdown_delay(rng: &mut Rng) -> i64 {
    1200 + rng.range(0, 2399)
}

/// Meltdown progress.
#[derive(Clone, Debug, PartialEq)]
pub struct Meltdown {
    /// `reactorSmallBlastOnly` was on when it started.
    pub small: bool,
    /// The large blast's radius.
    pub radius: f64,
    /// Large: the minimum delay still to run (counts down while the blast is computed, never below 0).
    pub min_delay: i64,
    /// Ticks to the blast, once known (small: from the start; large: once the computation is done).
    pub countdown: Option<i64>,
    /// The blast has happened (the core is gone).
    pub done: bool,
}

/// Input from the game for one tick.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct TickInput {
    /// The large explosion's background calculation has finished.
    pub blast_computed: bool,
}

/// Something the game must do after a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Meltdown began: an explosion of this power (breaking blocks) one block in front of each component
    /// (`component_blast_points`).
    ComponentBlasts { power: f32 },
    /// Start the large explosion's calculation (`BlastCalc`) with this radius.
    ComputeBlast { radius: f64 },
    /// Small blast: remove the core, explosion of `power` at the core, throw out `lava` falling lava blocks.
    SmallBlast { power: f32, lava: u32 },
    /// Large blast: apply the computed explosion, remove the core, start the entity waves.
    Detonate { radius: f64 },
    /// Running/Stopping -> Cooling (a state change the screen shows).
    Cooled,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TickOutput {
    pub events: Vec<Event>,
}

// ---------------------------------------------------------------------------------------------------------------
// The core
// ---------------------------------------------------------------------------------------------------------------

/// Constant of 08 "Startup".
pub const STARTUP_K: f64 = 96.45061728395062;

/// Everything the core saves.
#[derive(Clone, Debug, PartialEq)]
pub struct Reactor {
    pub state: State,
    pub temp: f64,
    /// F
    pub fuel: f64,
    /// X
    pub converted: f64,
    pub field: f64,
    pub max_field: f64,
    pub saturation: i64,
    pub max_sat: i64,
    /// The startup values were computed for this run (08 "Startup").
    pub started: bool,
    pub fail_safe: bool,
    pub meltdown: Option<Meltdown>,
    /// Display: the last tick's rates (zero when not running).
    pub rates: Rates,
    /// Display: the field value the screen shows (random during Beyond hope).
    pub shown_field: f64,
}

impl Default for Reactor {
    fn default() -> Self {
        Reactor {
            state: State::Invalid,
            temp: 20.0,
            fuel: 0.0,
            converted: 0.0,
            field: 0.0,
            max_field: 0.0,
            saturation: 0,
            max_sat: 0,
            started: false,
            fail_safe: false,
            meltdown: None,
            rates: Rates::default(),
            shown_field: 0.0,
        }
    }
}

impl Reactor {
    pub fn new() -> Self {
        Reactor::default()
    }

    /// Ft = F + X.
    pub fn total(&self) -> f64 {
        self.fuel + self.converted
    }

    pub fn sat_frac(&self) -> f64 {
        if self.max_sat > 0 { self.saturation as f64 / self.max_sat as f64 } else { 0.0 }
    }

    pub fn field_frac(&self) -> f64 {
        if self.max_field > 0.0 { self.field / self.max_field } else { 0.0 }
    }

    /// X / Ft (0 with no fuel).
    pub fn conversion_frac(&self) -> f64 {
        let ft = self.total();
        if ft > 0.0 { self.converted / ft } else { 0.0 }
    }

    /// The structure was re-checked. Valid: Invalid -> Cold (temp <= 100) or Cooling. Invalid: any state but
    /// Beyond hope -> Invalid, and the startup flag is cleared (S21: the spec only names the valid direction).
    pub fn set_structure_valid(&mut self, valid: bool) {
        if valid {
            if self.state == State::Invalid {
                self.state = if self.temp <= 100.0 { State::Cold } else { State::Cooling };
            }
        } else if self.state != State::BeyondHope && self.state != State::Invalid {
            self.state = State::Invalid;
            self.started = false;
        }
    }

    // --- buttons -------------------------------------------------------------------------------------------

    /// Charge: Cold/Cooling -> Warming up when Ft >= 144 (the structure is valid in those states).
    pub fn charge(&mut self) -> bool {
        if matches!(self.state, State::Cold | State::Cooling) && self.total() >= MIN_CHARGE_UNITS {
            self.state = State::WarmingUp;
            true
        } else {
            false
        }
    }

    /// Whether Activate would be accepted now.
    pub fn can_activate(&self) -> bool {
        match self.state {
            State::Stopping => self.temp >= 2000.0,
            State::WarmingUp => {
                self.temp >= 2000.0
                    && self.saturation as f64 >= self.max_sat as f64 / 2.0
                    && self.field >= self.max_field / 2.0
            }
            _ => false,
        }
    }

    /// Activate: Warming up/Stopping -> Running.
    pub fn activate(&mut self) -> bool {
        if self.can_activate() {
            self.state = State::Running;
            true
        } else {
            false
        }
    }

    /// Shut down: Running/Warming up -> Stopping.
    pub fn shutdown(&mut self) -> bool {
        if matches!(self.state, State::Running | State::WarmingUp) {
            self.state = State::Stopping;
            true
        } else {
            false
        }
    }

    /// The fail-safe toggle (refused in Beyond hope, which allows no actions).
    pub fn toggle_fail_safe(&mut self) -> bool {
        if self.state == State::BeyondHope {
            return false;
        }
        self.fail_safe = !self.fail_safe;
        true
    }

    /// A button press from the network (Q26): the requester check, then the button's own state rule.
    pub fn request(&mut self, who: &Requester, action: Action) -> bool {
        if !who.allowed() {
            return false;
        }
        match action {
            Action::Charge => self.charge(),
            Action::Activate => self.activate(),
            Action::Shutdown => self.shutdown(),
            Action::ToggleFailSafe => self.toggle_fail_safe(),
        }
    }

    // --- fuel ----------------------------------------------------------------------------------------------

    /// What a fuel slot shows (nothing outside Cold, where the slots are hidden).
    pub fn slot_display(&self, slot: FuelSlot) -> (FuelItem, u32) {
        let item = FuelItem::of(slot.converted, slot.size);
        let units = if slot.converted { self.converted } else { self.fuel };
        (item, floor_amounts(units)[item.size()])
    }

    /// A click on a fuel slot (08 "When fuel may move", Q19). Only in Cold; left inserts up to 64 of the held
    /// stack, right inserts 1, limited by free space; an empty hand takes the slot's displayed stack.
    pub fn fuel_click(&mut self, slot: FuelSlot, click: Click, held: Held) -> FuelClick {
        if self.state != State::Cold || click == Click::Other {
            return FuelClick::Nothing;
        }
        match held {
            Held::Fuel(item, count) if count > 0 => {
                let unit = item.units() as f64;
                let free = ((MAX_UNITS - self.total()) / unit).floor().max(0.0) as u32;
                let want = if click == Click::Left { count.min(64) } else { 1 };
                let n = want.min(free);
                if n == 0 {
                    return FuelClick::Nothing;
                }
                if item.is_converted() {
                    self.converted += n as f64 * unit;
                } else {
                    self.fuel += n as f64 * unit;
                }
                FuelClick::Inserted(item, n)
            }
            Held::Empty => {
                let (item, n) = self.slot_display(slot);
                if n == 0 {
                    return FuelClick::Nothing;
                }
                let units = n as f64 * item.units() as f64;
                if item.is_converted() {
                    self.converted = (self.converted - units).max(0.0);
                } else {
                    self.fuel = (self.fuel - units).max(0.0);
                }
                FuelClick::Taken(item, n)
            }
            _ => FuelClick::Nothing,
        }
    }

    /// A fuel click from the network (Q26 + Q19).
    pub fn request_fuel_click(&mut self, who: &Requester, slot: FuelSlot, click: Click, held: Held) -> FuelClick {
        if !who.allowed() {
            return FuelClick::Nothing;
        }
        self.fuel_click(slot, click, held)
    }

    // --- energy in and out ---------------------------------------------------------------------------------

    /// Energy offered to the core through an injector's back face; returns what was accepted (08 "Energy
    /// injection"). Warming up fills one stage per call: field to half (accepting up to the missing amount + 1),
    /// then saturation to half (S21: up to the missing amount, target ceil(maxSat/2) so Activate's check is met),
    /// then heat while temp < 2000.
    pub fn accept_energy(&mut self, offered: i64) -> i64 {
        if offered <= 0 {
            return 0;
        }
        match self.state {
            State::WarmingUp if self.started => {
                let half_field = self.max_field / 2.0;
                let half_sat = (self.max_sat + 1) / 2;
                if self.field < half_field {
                    let accepted = offered.min((half_field - self.field).ceil() as i64 + 1);
                    self.field = (self.field + accepted as f64).min(half_field);
                    accepted
                } else if self.saturation < half_sat {
                    let accepted = offered.min(half_sat - self.saturation);
                    self.saturation += accepted;
                    accepted
                } else if self.temp < 2000.0 {
                    self.temp = (self.temp + offered as f64 / (1000.0 + 10.0 * self.fuel)).min(2500.0);
                    offered
                } else {
                    0
                }
            }
            State::Running | State::Stopping => {
                let e = offered as f64;
                let gain = (e * (1.0 - self.field_frac())).min(self.max_field - self.field).max(0.0)
                    * field_temp_factor(self.temp);
                self.field = (self.field + gain).min(self.max_field);
                offered
            }
            _ => 0,
        }
    }

    /// Energy taken from saturation by a stabilizer (its own push or another mod's pull); only while Running.
    pub fn extract_energy(&mut self, max: i64) -> i64 {
        if self.state != State::Running || max <= 0 {
            return 0;
        }
        let n = max.min(self.saturation).max(0);
        self.saturation -= n;
        n
    }

    // --- tick ----------------------------------------------------------------------------------------------

    /// This tick's rates from the current values (08 "Running maths").
    pub fn rates(&self, cfg: &ReactorConfig) -> Rates {
        let s = self.sat_frac();
        let ns = (1.0 - s) * 99.0;
        let t50 = (self.temp / 10000.0 * 50.0).min(99.0);
        let ft = self.total();
        let c = if ft > 0.0 { self.converted / ft * 1.3 - 0.3 } else { -0.3 };
        let expo = ns.powi(3) / (100.0 - ns) + 444.7;
        let resist = t50.powi(4) / (100.0 - t50);
        let rise = (expo - resist * (1.0 - c) + c * 1000.0) / 10000.0;
        let base_max = (self.max_sat as f64 / 1000.0 * cfg.output_mult * 1.5 * 10.0).floor();
        let max_gen = (base_max * (1.0 + 2.0 * c)).floor();
        let generation = (1.0 - s) * max_gen;
        let df = drain_factor(self.temp);
        let field_drain = (df * (1.0 - s).max(0.01) * base_max / 10.923556).min(i32::MAX as f64).floor();
        let field_input_rate = field_drain / (1.0 - self.field_frac()).max(1e-9);
        let fuel_use = df * (1.0 - s) * 0.001 * cfg.fuel_mult * 5.0;
        Rates {
            conversion: c,
            rise,
            temp_change: rise * 10.0,
            base_max,
            max_gen,
            generation,
            drain_factor: df,
            field_drain,
            field_input_rate,
            fuel_use,
        }
    }

    /// One server tick (08). The game calls `accept_energy`/`extract_energy` for its transfers and this once.
    pub fn tick(&mut self, cfg: &ReactorConfig, input: TickInput, rng: &mut Rng) -> TickOutput {
        let mut out = TickOutput::default();
        match self.state {
            State::Invalid | State::Cold | State::Cooling => {
                self.rates = Rates::default();
                self.tick_offline(rng);
            }
            State::WarmingUp => {
                self.rates = Rates::default();
                if !self.started {
                    self.startup();
                }
            }
            State::Running | State::Stopping => self.tick_running(cfg, rng, &mut out),
            State::BeyondHope => self.tick_meltdown(input, rng, &mut out),
        }
        if self.state != State::BeyondHope {
            self.shown_field = self.field;
        }
        out
    }

    /// 08 "Startup": the maxima from Ft, current values clamped.
    fn startup(&mut self) {
        let ft = self.total();
        self.max_field = ft * STARTUP_K * 100.0;
        self.max_sat = (ft * STARTUP_K * 1000.0).floor() as i64;
        self.field = self.field.min(self.max_field);
        self.saturation = self.saturation.min(self.max_sat);
        self.started = true;
    }

    /// 08 "Offline": cool by 0.5 down to 20, random leak of field and saturation; Cooling -> Cold at <= 100.
    fn tick_offline(&mut self, rng: &mut Rng) {
        if self.temp > 20.0 {
            self.temp -= 0.5;
        }
        let u = rng.f64();
        self.field = (self.field - self.max_field * 0.0005 * u).max(0.0);
        let u = rng.f64();
        self.saturation = (self.saturation - (self.max_sat as f64 * 0.000002 * u).floor() as i64).max(0);
        if self.state == State::Cooling && self.temp <= 100.0 {
            self.state = State::Cold;
        }
    }

    fn to_cooling(&mut self, out: &mut TickOutput) {
        self.state = State::Cooling;
        self.started = false;
        self.rates = Rates::default();
        out.events.push(Event::Cooled);
    }

    fn tick_running(&mut self, cfg: &ReactorConfig, rng: &mut Rng, out: &mut TickOutput) {
        // Fail-safe.
        if self.state == State::Running && self.fail_safe && self.temp < 2500.0 && self.sat_frac() >= 0.99 {
            self.state = State::Stopping;
        }
        // "Stopping -> Cooling when temp <= 2000 (both checks)" (S20): checked first at any conversion, then the
        // c < 1 rule below also cools at <= 2001.
        if self.state == State::Stopping && self.temp <= 2000.0 {
            self.to_cooling(out);
            return;
        }
        let r = self.rates(cfg);
        let c = r.conversion;

        // Temperature.
        if self.state == State::Stopping && c < 1.0 {
            if self.temp <= 2001.0 {
                self.to_cooling(out);
                return;
            } else if self.sat_frac() >= 0.99 && self.fuel > 0.0 {
                self.temp -= 1.0 - c;
            } else {
                self.temp += r.temp_change;
            }
        } else {
            self.temp += r.temp_change;
        }

        // Generation into saturation.
        self.saturation = (self.saturation + r.generation.floor() as i64).min(self.max_sat);

        // Field drain.
        self.field -= r.field_drain.min(self.field);

        // Fuel use (S21: limited to the fuel left, so F never goes negative).
        if self.fuel > 0.0 {
            let used = r.fuel_use.min(self.fuel);
            self.converted += used;
            self.fuel -= used;
        }
        self.rates = r;

        // Meltdown trigger.
        if self.field <= 0.0 && self.temp > 2000.0 {
            self.begin_meltdown(cfg, rng, out);
        }
    }

    fn begin_meltdown(&mut self, cfg: &ReactorConfig, rng: &mut Rng, out: &mut TickOutput) {
        self.state = State::BeyondHope;
        out.events.push(Event::ComponentBlasts { power: 4.0 });
        let radius = blast_radius(self.total(), cfg.blast_scale);
        let delay = meltdown_delay(rng);
        if cfg.small_blast_only {
            self.meltdown = Some(Meltdown { small: true, radius, min_delay: 0, countdown: Some(delay), done: false });
        } else {
            self.meltdown = Some(Meltdown { small: false, radius, min_delay: delay, countdown: None, done: false });
            out.events.push(Event::ComputeBlast { radius });
        }
    }

    /// 08 "Beyond hope": random shown field, temperature towards 12,000, the countdowns.
    fn tick_meltdown(&mut self, input: TickInput, rng: &mut Rng, out: &mut TickOutput) {
        self.shown_field = rng.f64() * 0.01 * self.max_field;
        self.temp += (12000.0 - self.temp) * 0.0005;
        let Some(m) = self.meltdown.as_mut() else { return };
        if m.done {
            return;
        }
        if m.small {
            if let Some(n) = m.countdown.as_mut() {
                *n -= 1;
                if *n <= 0 {
                    m.done = true;
                    out.events.push(Event::SmallBlast { power: 8.0, lava: rng.range(25, 49) as u32 });
                }
            }
            return;
        }
        match m.countdown.as_mut() {
            None => {
                if input.blast_computed {
                    m.countdown = Some(1200 + m.min_delay.max(0));
                } else {
                    m.min_delay = (m.min_delay - 1).max(0);
                }
            }
            Some(n) => {
                *n -= 1;
                if *n <= 0 {
                    m.done = true;
                    out.events.push(Event::Detonate { radius: m.radius });
                }
            }
        }
    }

    // --- outputs -------------------------------------------------------------------------------------------

    /// The comparator reading of a component in `mode` (08, Q21: truncate, clamp 0..15, inverted = 15 - clamped).
    pub fn comparator(&self, mode: ComparatorMode) -> u8 {
        let normal = match mode {
            ComparatorMode::Temperature | ComparatorMode::TemperatureInverted => signal(self.temp / 10000.0 * 15.0),
            ComparatorMode::Field | ComparatorMode::FieldInverted => {
                signal((self.field_frac() - 0.05) * 1.2 * 15.0)
            }
            ComparatorMode::Saturation | ComparatorMode::SaturationInverted => signal(self.sat_frac() * 15.0),
            ComparatorMode::Conversion | ComparatorMode::ConversionInverted => {
                if self.total() <= 0.0 {
                    0
                } else {
                    signal(map_range(self.conversion_frac() + 0.1, 0.1, 1.0, 0.0, 1.0) * 15.0)
                }
            }
        };
        if mode.inverted() { 15 - normal } else { normal }
    }

    /// The core sphere's diameter now.
    pub fn diameter(&self) -> f64 {
        core_diameter(self.total(), self.temp)
    }

    /// The ticks left on the screen's countdown, if one is running.
    pub fn countdown(&self) -> Option<i64> {
        self.meltdown.as_ref().filter(|m| !m.done).and_then(|m| m.countdown)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Blocks inside the core (08)
// ---------------------------------------------------------------------------------------------------------------

/// How often the core marks blocks inside its sphere, and how long they burn.
pub const BURN_INTERVAL: u32 = 100;
pub const BURN_TICKS: u32 = 100;

/// d = max(0.5, 2 cbrt(V / pi)), V = (Ft / 1296)(1 + temp/10000 x 10); the original's 4/3 is whole-number 1.
pub fn core_diameter(ft: f64, temp: f64) -> f64 {
    let v = (ft / 1296.0) * (1.0 + temp / 10000.0 * 10.0);
    (2.0 * (v / std::f64::consts::PI).cbrt()).max(0.5)
}

/// r = floor(1.05 d / 2).
pub fn burn_radius(diameter: f64) -> f64 {
    (1.05 * diameter / 2.0).floor()
}

/// A non-air block whose centre is `dist` from the core centre is marked when dist - 0.5 < r.
pub fn burns(dist: f64, radius: f64) -> bool {
    dist - 0.5 < radius
}

// ---------------------------------------------------------------------------------------------------------------
// Large explosion (08 "Large explosion", Q20)
// ---------------------------------------------------------------------------------------------------------------

/// How the blast sees a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlastBlock {
    Air,
    /// Water or lava (counts q = 10).
    Fluid,
    Solid {
        /// Explosion resistance q.
        resistance: f64,
        /// A falling block (marked for an update when it survives).
        falling: bool,
    },
}

pub trait BlastWorld {
    fn block(&self, p: Pos) -> BlastBlock;
    /// Lowest and highest buildable y (inclusive).
    fn min_y(&self) -> i32;
    fn max_y(&self) -> i32;
}

/// Number of angular resistance sectors.
pub const SECTORS: usize = 121;
/// Max blocks in one trace.
pub const TRACE_MAX: i32 = 100;

/// The ring-by-ring explosion calculation. Call `step` until it returns true (one ring per call, so the game
/// can spread it over ticks); then apply `rings` (destroyed blocks, centre outwards), `lava` and `marked`.
#[derive(Clone, Debug)]
pub struct BlastCalc {
    pub origin: Pos,
    pub radius: f64,
    /// The next ring.
    pub ring: i32,
    sectors: Vec<f64>,
    mean: f64,
    noise: Simplex,
    rng: Rng,
    /// Destroyed blocks per ring, centre outwards (become air, no drops).
    pub rings: Vec<Vec<Pos>>,
    /// Positions that become lava sources.
    pub lava: Vec<Pos>,
    /// Survivors (fluids, falling blocks) that get a neighbour update after the last ring.
    pub marked: Vec<Pos>,
    /// The ring in progress: its columns, the next one, the blocks handled and destroyed so far.
    cols: Vec<(i32, i32)>,
    col: usize,
    handled: HashSet<Pos>,
    destroyed: Vec<Pos>,
}

impl BlastCalc {
    pub fn new(origin: Pos, radius: f64, seed: u64) -> Self {
        let mut rng = Rng(seed | 1);
        let noise = Simplex::new(&mut rng);
        BlastCalc {
            origin,
            radius,
            ring: 0,
            sectors: vec![100.0; SECTORS],
            mean: 100.0,
            noise,
            rng,
            rings: Vec::new(),
            lava: Vec::new(),
            marked: Vec::new(),
            cols: Vec::new(),
            col: 0,
            handled: HashSet::new(),
            destroyed: Vec::new(),
        }
    }

    /// The columns of ring r (r - 1 <= horizontal distance < r), in a fixed order.
    fn ring_columns(r: i32) -> Vec<(i32, i32)> {
        let rf = r as f64;
        let mut out = Vec::new();
        for dx in -r..=r {
            for dz in -r..=r {
                let dist = ((dx * dx + dz * dz) as f64).sqrt();
                if dist >= rf - 1.0 && dist < rf {
                    out.push((dx, dz));
                }
            }
        }
        out
    }

    /// Rings 0 .. R - 1.
    pub fn ring_count(&self) -> i32 {
        self.radius.max(0.0).floor() as i32
    }

    pub fn done(&self) -> bool {
        self.ring >= self.ring_count()
    }

    /// Run everything at once (tests; the game steps).
    pub fn run(&mut self, world: &dyn BlastWorld) {
        while !self.step(world) {}
    }

    /// The sector index and weight for a column offset: value = s[i0] (1 - w) + s[i1] w.
    fn sector_of(dx: f64, dz: f64) -> (usize, usize, f64) {
        let a = dz.atan2(dx) + std::f64::consts::PI;
        let f = a / (2.0 * std::f64::consts::PI) * SECTORS as f64;
        let i0 = (f.floor() as usize) % SECTORS;
        (i0, (i0 + 1) % SECTORS, f - f.floor())
    }

    /// Process one ring; returns true when all rings are done.
    pub fn step(&mut self, world: &dyn BlastWorld) -> bool {
        let r0 = self.ring;
        while self.ring == r0 && !self.done() {
            self.step_columns(world, usize::MAX);
        }
        self.done()
    }

    /// Process at most `budget` columns (at least one) of the current ring, so a large ring can be spread over
    /// ticks; the ring's result is the same as `step`'s. Returns true when all rings are done.
    pub fn step_columns(&mut self, world: &dyn BlastWorld, budget: usize) -> bool {
        if self.done() {
            return true;
        }
        if self.col == 0 && self.cols.is_empty() {
            self.cols = Self::ring_columns(self.ring);
        }
        let r = self.ring;
        let rf = r as f64;
        let big_r = self.radius;
        let o = self.origin;
        let mut handled = std::mem::take(&mut self.handled);
        let mut destroyed = std::mem::take(&mut self.destroyed);
        let mut n = 0;
        while self.col < self.cols.len() && n < budget.max(1) {
            let (dx, dz) = self.cols[self.col];
            self.col += 1;
            n += 1;
            let (x, z) = (o.x + dx, o.z + dz);
            let p = 1.0 - rf / big_r;
            let (i0, i1, w) = Self::sector_of(dx as f64, dz as f64);
            let sector = self.sectors[i0] * (1.0 - w) + self.sectors[i1] * w;
            let load = self.mean / sector.max(1e-9);
            let mut f = ((p - 0.8) * 5.0).max(0.0);
            f = 1.0 - (1.0 - f).powi(3);
            let core_depth = f * 20.0 * big_r / 150.0;
            let e0 = ((0.2 - p) * 5.0).max(0.0);
            let scatter = e0 * self.rng.range(0, 9) as f64;
            let s = self.noise.noise(x as f64 / 50.0, z as f64 / 50.0).abs();
            let e = 1.0 + s * e0 * 8.0;
            let power = 10000.0 * p.powi(3) * load * e + scatter;
            let up = 20.0 + (5.0 + rf / 10.0) * load + 4.0 * s + self.rng.f64();
            let down = core_depth + (5.0 + rf / 10.0) * load * (1.0 - f) + 4.0 * s + self.rng.f64();
            let up_len = ((3.0 * up) as i32).min(TRACE_MAX).min(world.max_y() - o.y + 1).max(0);
            let down_len = (down as i32).min(TRACE_MAX).min(o.y - 1 - world.min_y() + 1).max(0);
            let mut cost = self.trace(world, x, z, o.y, 1, up_len, power, rf, false, &mut handled, &mut destroyed);
            cost += self.trace(world, x, z, o.y - 1, -1, down_len, power, rf, true, &mut handled, &mut destroyed);
            if p < 0.8 {
                let add = cost / load.max(1e-9);
                self.sectors[i0] += add * (1.0 - w);
                self.sectors[i1] += add * w;
            }
        }
        if self.col >= self.cols.len() {
            self.mean = self.sectors.iter().sum::<f64>() / SECTORS as f64;
            self.rings.push(destroyed);
            self.ring += 1;
            self.cols.clear();
            self.col = 0;
        } else {
            self.handled = handled;
            self.destroyed = destroyed;
        }
        self.done()
    }

    /// Blocks destroyed so far (all finished rings).
    pub fn destroyed_count(&self) -> usize {
        self.rings.iter().map(Vec::len).sum()
    }

    /// One vertical trace; returns its summed cost.
    #[allow(clippy::too_many_arguments)]
    fn trace(
        &mut self,
        world: &dyn BlastWorld,
        x: i32,
        z: i32,
        y0: i32,
        dy: i32,
        len: i32,
        mut power: f64,
        r: f64,
        down: bool,
        handled: &mut HashSet<Pos>,
        destroyed: &mut Vec<Pos>,
    ) -> f64 {
        let mut total = 0.0;
        let big_r = self.radius;
        for k in 0..len {
            let pos = Pos::new(x, y0 + dy * k, z);
            let t = (k + 1) as f64;
            let d = (len - k - 1) as f64;
            let last = d == 0.0;
            if !handled.insert(pos) {
                if last {
                    break;
                }
                continue;
            }
            let eff = (power / 10.0) * d / (d + t);
            let mut was_destroyed = false;
            let cost = match world.block(pos) {
                BlastBlock::Air => 1.0 / r / t,
                BlastBlock::Fluid => {
                    if eff > 5.0 {
                        destroyed.push(pos);
                        was_destroyed = true;
                    } else {
                        self.marked.push(pos);
                    }
                    10.0 / r / t
                }
                BlastBlock::Solid { resistance, falling } => {
                    let mut q = resistance;
                    if q > 25.0 && q < 1_000_000.0 && d < 0.75 * big_r {
                        q = 25.0;
                    }
                    q = q.min(1000.0);
                    if eff >= q {
                        destroyed.push(pos);
                        was_destroyed = true;
                    } else if falling {
                        self.marked.push(pos);
                    }
                    q / r / t
                }
            };
            total += cost;
            power -= cost;
            let stop = power <= 0.0 || last;
            // S22: the block where a down trace stops may become a lava source (1 in 250) if the block below is
            // not air; it then replaces the destroyed block or the survivor.
            if stop && down {
                let below = Pos::new(x, pos.y - 1, z);
                if world.block(below) != BlastBlock::Air && self.rng.range(0, 249) == 0 {
                    if was_destroyed {
                        destroyed.pop();
                    }
                    self.lava.push(pos);
                }
            }
            if stop {
                break;
            }
        }
        total
    }
}

/// The entity damage waves: (ticks after detonation, wave radius c) for i = 0, 10, 20, ... up to R.
pub fn entity_waves(radius: f64) -> Vec<(u32, f64)> {
    let mut out = Vec::new();
    let mut i = 0u32;
    while (i as f64) <= radius {
        out.push((30 + i, i as f64));
        i += 10;
    }
    out
}

/// A wave of radius c hits an entity at `offset` from the core centre when inside the box +-2.5c: damage
/// 1000 (1 - distance / 1.2c) if positive (`fusion_explosion`), else 0.
pub fn wave_damage(c: f64, offset: (f64, f64, f64)) -> f64 {
    let (x, y, z) = offset;
    let b = 2.5 * c;
    if c <= 0.0 || x.abs() > b || y.abs() > b || z.abs() > b {
        return 0.0;
    }
    let dist = (x * x + y * y + z * z).sqrt();
    (1000.0 * (1.0 - dist / (1.2 * c))).max(0.0)
}

/// 2D simplex noise (S22: the spec names no seed; the permutation is shuffled from the blast's seed).
#[derive(Clone, Debug)]
struct Simplex {
    perm: Vec<u8>,
}

impl Simplex {
    fn new(rng: &mut Rng) -> Self {
        let mut p: Vec<u8> = (0..=255u8).collect();
        for i in (1..256usize).rev() {
            let j = rng.range(0, i as i64) as usize;
            p.swap(i, j);
        }
        let perm = (0..512).map(|i| p[i & 255]).collect();
        Simplex { perm }
    }

    fn noise(&self, xin: f64, yin: f64) -> f64 {
        const GRAD: [(f64, f64); 8] =
            [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
        let sq3 = 3f64.sqrt();
        let f2 = 0.5 * (sq3 - 1.0);
        let g2 = (3.0 - sq3) / 6.0;
        let s = (xin + yin) * f2;
        let i = (xin + s).floor();
        let j = (yin + s).floor();
        let t = (i + j) * g2;
        let x0 = xin - (i - t);
        let y0 = yin - (j - t);
        let (i1, j1) = if x0 > y0 { (1usize, 0usize) } else { (0, 1) };
        let x1 = x0 - i1 as f64 + g2;
        let y1 = y0 - j1 as f64 + g2;
        let x2 = x0 - 1.0 + 2.0 * g2;
        let y2 = y0 - 1.0 + 2.0 * g2;
        let ii = ((i as i64) & 255) as usize;
        let jj = ((j as i64) & 255) as usize;
        let pm = |k: usize| self.perm[k] as usize;
        let g = [pm(ii + pm(jj)) % 8, pm(ii + i1 + pm(jj + j1)) % 8, pm(ii + 1 + pm(jj + 1)) % 8];
        let corner = |gi: usize, x: f64, y: f64| {
            let t = 0.5 - x * x - y * y;
            if t < 0.0 { 0.0 } else { t.powi(4) * (GRAD[gi].0 * x + GRAD[gi].1 * y) }
        };
        70.0 * (corner(g[0], x0, y0) + corner(g[1], x1, y1) + corner(g[2], x2, y2))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Tests (tests.md "Reactor (08)")
// ---------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: f64 = 10_368.0;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    fn cfg() -> ReactorConfig {
        ReactorConfig::default()
    }

    fn cold(fuel: f64) -> Reactor {
        let mut r = Reactor { fuel, ..Reactor::default() };
        r.set_structure_valid(true);
        assert_eq!(r.state, State::Cold);
        r
    }

    /// Charged and through the first Warming up tick.
    fn warming(fuel: f64) -> Reactor {
        let mut r = cold(fuel);
        assert!(r.charge());
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        r
    }

    /// Running with saturation fraction `s` and temperature `temp`.
    fn running(s: f64, temp: f64) -> Reactor {
        let mut r = warming(FULL);
        r.state = State::Running;
        r.saturation = (r.max_sat as f64 * s) as i64;
        r.field = r.max_field / 2.0;
        r.temp = temp;
        r
    }

    fn who(distance: f64) -> Requester {
        Requester { distance, screen_open: true, alive: true }
    }

    #[test]
    fn t_rx_1_startup_maxima() {
        let r = warming(FULL);
        assert_eq!(r.state, State::WarmingUp);
        assert!(r.started);
        assert_eq!(r.max_field, 100_000_000.0);
        assert_eq!(r.max_sat, 1_000_000_000);
    }

    #[test]
    fn t_rx_2_charge_needs_144() {
        let mut r = cold(143.0);
        assert!(!r.charge());
        assert_eq!(r.state, State::Cold);
        let mut r = cold(144.0);
        assert!(r.charge());
        // Not from Invalid.
        let mut r = Reactor { fuel: FULL, ..Reactor::default() };
        assert!(!r.charge());
    }

    #[test]
    fn t_rx_3_field_stage_takes_missing_plus_one() {
        let mut r = warming(FULL);
        let accepted = r.accept_energy(60_000_000);
        assert!(accepted <= 50_000_001);
        assert_eq!(accepted, 50_000_001);
        assert_eq!(r.field, 50_000_000.0);
        // Next stage: saturation to half.
        assert_eq!(r.accept_energy(600_000_000), 500_000_000);
        assert_eq!(r.saturation, 500_000_000);
        // Before the startup tick nothing is taken.
        let mut r = cold(FULL);
        r.charge();
        assert_eq!(r.accept_energy(1000), 0);
    }

    #[test]
    fn t_rx_4_heating_stage() {
        let mut r = warming(FULL);
        r.field = r.max_field / 2.0;
        r.saturation = r.max_sat / 2;
        r.temp = 20.0;
        assert_eq!(r.accept_energy(1_000_000), 1_000_000);
        assert!(close(r.temp - 20.0, 1_000_000.0 / (1000.0 + 10.0 * FULL), 1e-9));
        assert!(close(r.temp - 20.0, 9.5529, 1e-4));
        // Capped at 2500; nothing accepted once at 2000.
        r.accept_energy(i64::MAX / 2);
        assert_eq!(r.temp, 2500.0);
        assert_eq!(r.accept_energy(1000), 0);
    }

    #[test]
    fn t_rx_5_activate_at_2000() {
        let mut r = warming(FULL);
        r.field = r.max_field / 2.0;
        r.saturation = r.max_sat / 2;
        r.temp = 1999.0;
        assert!(!r.activate());
        r.temp = 2000.0;
        assert!(r.activate());
        assert_eq!(r.state, State::Running);
        // Stopping may re-activate without the halves.
        r.shutdown();
        r.field = 0.0;
        r.saturation = 0;
        assert!(r.activate());
    }

    #[test]
    fn t_rx_6_running_rates() {
        let mut r = running(0.5, 5000.0);
        let rt = r.rates(&cfg());
        assert_eq!(rt.base_max, 15_000_000.0);
        assert!(close(rt.max_gen, 6_000_000.0, 1.0));
        assert!(close(rt.generation, 3_000_000.0, 1.0));
        assert_eq!(rt.field_drain, 686_589.0);
        assert!(close(rt.fuel_use, 0.0025, 1e-12));
        assert!(close(rt.temp_change, -4.2244, 1e-4));
        let (sat, field, fuel) = (r.saturation, r.field, r.fuel);
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        assert!(close((r.saturation - sat) as f64, 3_000_000.0, 1.0));
        assert_eq!(field - r.field, 686_589.0);
        assert!(close(fuel - r.fuel, 0.0025, 1e-9));
        assert!(close(r.converted, 0.0025, 1e-9));
        assert!(close(r.temp, 5000.0 - 4.2244, 1e-4));
        assert_eq!(r.state, State::Running);
    }

    #[test]
    fn t_rx_7_temperature_with_conversion() {
        let mut r = running(0.9, 7000.0);
        r.converted = FULL * 0.6153846;
        r.fuel = FULL - r.converted;
        let rt = r.rates(&cfg());
        assert!(close(rt.conversion, 0.5, 1e-6));
        assert!(close(rt.temp_change, -10.5878, 1e-3));
    }

    #[test]
    fn t_rx_8_drain_factor() {
        assert_eq!(drain_factor(9000.0), 3.5);
        assert_eq!(drain_factor(1500.0), 0.5);
        assert_eq!(drain_factor(500.0), 0.0);
        assert_eq!(drain_factor(5000.0), 1.0);
    }

    #[test]
    fn t_rx_9_running_field_input() {
        let mut r = running(0.5, 5000.0);
        let before = r.field;
        assert_eq!(r.accept_energy(1_000_000), 1_000_000);
        assert_eq!(r.field - before, 500_000.0);
    }

    #[test]
    fn t_rx_10_hot_field_input_halved() {
        assert_eq!(field_temp_factor(20_000.0), 0.5);
        assert_eq!(field_temp_factor(15_000.0), 1.0);
        assert_eq!(field_temp_factor(30_000.0), 0.0);
        let mut r = running(0.5, 20_000.0);
        r.field = 0.0;
        r.accept_energy(1000);
        assert_eq!(r.field, 500.0);
    }

    fn plus_structure(injectors: usize) -> Structure {
        let core = Pos::new(0, 64, 0);
        let probe = move |p: Pos| {
            let d = p - core;
            let comp = |part, dir: Dir| Probe::Component(part, dir);
            match (d.x, d.y, d.z) {
                (5, 0, 0) => comp(Part::Stabilizer, Dir::West),
                (-5, 0, 0) => comp(Part::Stabilizer, Dir::East),
                (0, 0, 5) => comp(Part::Stabilizer, Dir::North),
                (0, 0, -5) => comp(Part::Stabilizer, Dir::South),
                (0, 6, 0) if injectors >= 1 => comp(Part::Injector, Dir::Down),
                (0, -6, 0) if injectors >= 2 => comp(Part::Injector, Dir::Up),
                _ => Probe::Air,
            }
        };
        check_structure(core, &probe).expect("valid")
    }

    #[test]
    fn t_rx_11_meltdown() {
        let mut r = running(0.5, 2500.0);
        r.field = 1.0;
        let out = r.tick(&cfg(), TickInput::default(), &mut Rng(3));
        assert_eq!(r.state, State::BeyondHope);
        assert!(out.events.contains(&Event::ComponentBlasts { power: 4.0 }));
        assert!(out.events.iter().any(|e| matches!(e, Event::ComputeBlast { .. })));
        let s = plus_structure(0);
        let pts = component_blast_points(&s);
        assert_eq!(pts.len(), 4);
        assert!(pts.contains(&Pos::new(4, 64, 0)));
        assert!(pts.contains(&Pos::new(0, 64, -4)));
        assert_eq!(component_blast_points(&plus_structure(2)).len(), 6);
        assert!(component_blast_points(&plus_structure(2)).contains(&Pos::new(0, 69, 0)));
        // Nothing more is accepted.
        assert!(!r.shutdown());
        assert!(!r.charge());
        assert!(!r.toggle_fail_safe());
    }

    #[test]
    fn t_rx_12_blast_radius() {
        assert!(close(blast_radius(5256.0, 1.0), 200.0, 1e-9));
        assert!(close(blast_radius(144.0, 1.0), 50.0, 1e-9));
        assert!(close(blast_radius(10_368.0, 1.0), 350.0, 1e-9));
        assert!(close(blast_radius(10_368.0, 0.5), 175.0, 1e-9));
    }

    #[test]
    fn t_rx_13_small_blast() {
        let c = ReactorConfig { small_blast_only: true, ..cfg() };
        for seed in 1..40u64 {
            let mut rng = Rng(seed * 7919);
            let mut r = running(0.5, 2500.0);
            r.field = 1.0;
            let out = r.tick(&c, TickInput::default(), &mut rng);
            assert_eq!(r.state, State::BeyondHope);
            assert!(!out.events.iter().any(|e| matches!(e, Event::ComputeBlast { .. })));
            let mut ticks = 0;
            let blast = loop {
                ticks += 1;
                assert!(ticks <= 3599, "no blast by 3599");
                let out = r.tick(&c, TickInput::default(), &mut rng);
                if let Some(e) = out.events.iter().find(|e| matches!(e, Event::SmallBlast { .. })) {
                    break *e;
                }
            };
            assert!((1200..=3599).contains(&ticks), "{ticks}");
            let Event::SmallBlast { power, lava } = blast else { unreachable!() };
            assert_eq!(power, 8.0);
            assert!((25..=49).contains(&lava));
            assert!(r.shown_field < 0.01 * r.max_field);
        }
    }

    #[test]
    fn large_blast_countdown() {
        let mut rng = Rng(11);
        let mut r = running(0.5, 2500.0);
        r.field = 1.0;
        r.tick(&cfg(), TickInput::default(), &mut rng);
        let min = r.meltdown.as_ref().unwrap().min_delay;
        assert!((1200..=3599).contains(&min));
        // Computation takes 100 ticks: the final countdown is 1200 + (min - 100).
        for _ in 0..100 {
            r.tick(&cfg(), TickInput::default(), &mut rng);
        }
        r.tick(&cfg(), TickInput { blast_computed: true }, &mut rng);
        assert_eq!(r.countdown(), Some(1200 + min - 100));
        let mut n = 0;
        loop {
            n += 1;
            let out = r.tick(&cfg(), TickInput { blast_computed: true }, &mut rng);
            if out.events.iter().any(|e| matches!(e, Event::Detonate { .. })) {
                break;
            }
            assert!(n < 10_000);
        }
        assert_eq!(n, 1200 + min - 100);
        assert!(r.temp > 2500.0 && r.temp < 12_000.0);
    }

    #[test]
    fn t_rx_14_fail_safe() {
        let mut r = running(0.99, 2400.0);
        r.fail_safe = true;
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        assert_eq!(r.state, State::Stopping);
        // Off: keeps running.
        let mut r = running(0.99, 2400.0);
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        assert_eq!(r.state, State::Running);
    }

    #[test]
    fn t_rx_15_stopping_to_cooling_to_cold() {
        let mut r = running(0.5, 2001.0);
        r.shutdown();
        let field = r.field;
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        assert_eq!(r.state, State::Cooling);
        assert!(!r.started);
        assert_eq!(r.field, field, "nothing else this tick");
        r.temp = 100.0;
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        assert_eq!(r.state, State::Cold);
        // Shut down while warming at low temperature: Stopping -> Cooling at once (S20).
        let mut r = warming(FULL);
        r.shutdown();
        r.tick(&cfg(), TickInput::default(), &mut Rng(1));
        assert_eq!(r.state, State::Cooling);
    }

    #[test]
    fn t_rx_16_offline_cooling() {
        let mut r = Reactor { temp: 500.0, ..Reactor::default() };
        let mut rng = Rng(5);
        for _ in 0..10 {
            r.tick(&cfg(), TickInput::default(), &mut rng);
        }
        assert_eq!(r.temp, 495.0);
        // Field and saturation leak, never below 0.
        let mut r = Reactor { temp: 20.0, max_field: 1000.0, field: 1.0, max_sat: 1_000_000_000, saturation: 10, ..Reactor::default() };
        for _ in 0..10_000 {
            r.tick(&cfg(), TickInput::default(), &mut rng);
        }
        assert_eq!(r.temp, 20.0);
        assert_eq!(r.field, 0.0);
        assert_eq!(r.saturation, 0);
    }

    #[test]
    fn t_rx_17_core_diameter() {
        assert!(close(core_diameter(1296.0, 20.0), 1.3746, 1e-4));
        assert_eq!(core_diameter(0.0, 20.0), 0.5);
        assert_eq!(burn_radius(4.0), 2.0);
        assert!(burns(2.4, 2.0));
        assert!(!burns(2.5, 2.0));
    }

    #[test]
    fn t_rx_18_comparator() {
        let mut r = running(0.5, 5000.0);
        assert_eq!(r.comparator(ComparatorMode::Temperature), 7);
        assert_eq!(r.comparator(ComparatorMode::TemperatureInverted), 8);
        assert_eq!(r.comparator(ComparatorMode::Field), 8);
        assert_eq!(r.comparator(ComparatorMode::Saturation), 7);
        r.converted = FULL / 2.0;
        r.fuel = FULL / 2.0;
        // map(0.6, 0.1 -> 0, 1 -> 1) = 0.5556 -> 8.33 -> 8
        assert_eq!(r.comparator(ComparatorMode::Conversion), 8);
        assert_eq!(ComparatorMode::default(), ComparatorMode::Temperature);
    }

    #[test]
    fn t_rx_19_scan_distance() {
        let core = Pos::new(0, 0, 0);
        for dist in 3..=8 {
            let probe = move |p: Pos| {
                let d = p - core;
                let at = |v: i32| v.abs() == dist;
                if d.y == 0 && ((at(d.x) && d.z == 0) || (at(d.z) && d.x == 0)) {
                    let dir = Dir::nearest((-(d.x as f64), 0.0, -(d.z as f64)));
                    Probe::Component(Part::Stabilizer, dir)
                } else {
                    Probe::Air
                }
            };
            let ok = check_structure(core, &probe).is_some();
            assert_eq!(ok, (4..=7).contains(&dist), "distance {dist}");
        }
        // A stabilizer not facing the core does not count; a block in front hides one further out.
        let probe = |p: Pos| match (p.x, p.y, p.z) {
            (5, 0, 0) => Probe::Component(Part::Stabilizer, Dir::East),
            (-5, 0, 0) => Probe::Component(Part::Stabilizer, Dir::East),
            (0, 0, 5) => Probe::Component(Part::Stabilizer, Dir::North),
            (0, 0, -5) => Probe::Component(Part::Stabilizer, Dir::South),
            _ => Probe::Air,
        };
        assert!(check_structure(core, &probe).is_none());
        let probe = |p: Pos| match (p.x, p.y, p.z) {
            (4, 0, 0) => Probe::Other,
            (5, 0, 0) => Probe::Component(Part::Stabilizer, Dir::West),
            (-5, 0, 0) => Probe::Component(Part::Stabilizer, Dir::East),
            (0, 0, 5) => Probe::Component(Part::Stabilizer, Dir::North),
            (0, 0, -5) => Probe::Component(Part::Stabilizer, Dir::South),
            _ => Probe::Air,
        };
        assert!(check_structure(core, &probe).is_none());
        // A fifth stabilizer on the axis makes it invalid; vertical planes work.
        let probe = |p: Pos| match (p.x, p.y, p.z) {
            (5, 0, 0) => Probe::Component(Part::Stabilizer, Dir::West),
            (-5, 0, 0) => Probe::Component(Part::Stabilizer, Dir::East),
            (0, 5, 0) => Probe::Component(Part::Stabilizer, Dir::Down),
            (0, -5, 0) => Probe::Component(Part::Stabilizer, Dir::Up),
            (0, 0, 6) => Probe::Component(Part::Injector, Dir::North),
            _ => Probe::Air,
        };
        let s = check_structure(core, &probe).unwrap();
        assert_eq!(s.axis, Axis::Z);
        assert_eq!(s.injectors, vec![(Pos::new(0, 0, 6), Dir::North)]);
        let probe = |p: Pos| match (p.x, p.y, p.z) {
            (0, 0, 6) => Probe::Component(Part::Stabilizer, Dir::North),
            _ => probe(p),
        };
        assert!(check_structure(core, &probe).is_none());
        // Structure lost while running: Invalid; found again while hot: Cooling.
        let mut r = running(0.5, 5000.0);
        r.set_structure_valid(false);
        assert_eq!(r.state, State::Invalid);
        r.set_structure_valid(true);
        assert_eq!(r.state, State::Cooling);
    }

    #[test]
    fn t_rx_20_injector_back_face_only() {
        // An injector east of the core faces west; its core-facing side is west, its back east.
        assert!(!injector_accepts_side(Dir::West, Dir::West));
        assert!(injector_accepts_side(Dir::West, Dir::East));
        assert!(!injector_accepts_side(Dir::West, Dir::Up));
        assert_eq!(stabilizer_output_side(Dir::West), Dir::East);
    }

    #[test]
    fn t_rx_21_fuel_only_when_cold() {
        let slot = FuelSlot { converted: false, size: 1 };
        let ingots = Held::Fuel(FuelItem::RadiantIngot, 64);
        let mut r = Reactor { temp: 500.0, ..Reactor::default() };
        r.set_structure_valid(true);
        assert_eq!(r.state, State::Cooling);
        assert_eq!(r.fuel_click(slot, Click::Left, ingots), FuelClick::Nothing);
        let mut r = Reactor::default();
        assert_eq!(r.state, State::Invalid);
        assert_eq!(r.fuel_click(slot, Click::Left, ingots), FuelClick::Nothing);
        assert_eq!(r.fuel, 0.0);
        let mut r = cold(0.0);
        assert_eq!(r.fuel_click(slot, Click::Left, ingots), FuelClick::Inserted(FuelItem::RadiantIngot, 64));
        assert_eq!(r.fuel, 64.0 * 144.0);
        assert_eq!(r.fuel_click(slot, Click::Right, ingots), FuelClick::Inserted(FuelItem::RadiantIngot, 1));
        assert_eq!(r.fuel, 65.0 * 144.0);
        assert_eq!(r.fuel_click(slot, Click::Other, ingots), FuelClick::Nothing);
        assert_eq!(r.fuel_click(slot, Click::Left, Held::Other), FuelClick::Nothing);
        // 65 ingots = 7 blocks + 2 ingots; empty hand takes the displayed stack.
        assert_eq!(r.slot_display(FuelSlot { converted: false, size: 0 }), (FuelItem::RadiantBlock, 7));
        assert_eq!(r.fuel_click(slot, Click::Left, Held::Empty), FuelClick::Taken(FuelItem::RadiantIngot, 2));
        assert_eq!(r.fuel, 7.0 * 1296.0);
        // Fragments add to X.
        let frag = Held::Fuel(FuelItem::SmallFragment, 3);
        assert_eq!(r.fuel_click(slot, Click::Left, frag), FuelClick::Inserted(FuelItem::SmallFragment, 3));
        assert_eq!(r.converted, 48.0);
        // Over the network: too far is ignored.
        assert_eq!(r.request_fuel_click(&who(20.0), slot, Click::Left, ingots), FuelClick::Nothing);
    }

    #[test]
    fn t_rx_22_free_space() {
        let mut r = cold(10_368.0);
        let slot = FuelSlot { converted: false, size: 2 };
        assert_eq!(r.fuel_click(slot, Click::Left, Held::Fuel(FuelItem::RadiantIngot, 64)), FuelClick::Nothing);
        assert_eq!(r.fuel_click(slot, Click::Left, Held::Fuel(FuelItem::RadiantNugget, 64)), FuelClick::Nothing);
        let mut r = cold(10_352.0);
        assert_eq!(
            r.fuel_click(slot, Click::Left, Held::Fuel(FuelItem::RadiantNugget, 64)),
            FuelClick::Inserted(FuelItem::RadiantNugget, 1)
        );
        assert_eq!(r.total(), 10_368.0);
        assert_eq!(floor_amounts(10_383.0), [8, 0, 0]);
        assert_eq!(floor_amounts(1296.0 + 144.0 * 3.0 + 16.0 * 5.0 + 7.5), [1, 3, 5]);
    }

    #[test]
    fn t_rx_23_comparator_clamped() {
        let mut r = running(0.5, 5000.0);
        r.field = r.max_field;
        assert_eq!(r.comparator(ComparatorMode::Field), 15);
        assert_eq!(r.comparator(ComparatorMode::FieldInverted), 0);
        r.field = 0.0;
        assert_eq!(r.comparator(ComparatorMode::Field), 0);
        assert_eq!(r.comparator(ComparatorMode::FieldInverted), 15);
        r.temp = 12_000.0;
        assert_eq!(r.comparator(ComparatorMode::Temperature), 15);
        assert_eq!(r.comparator(ComparatorMode::TemperatureInverted), 0);
        r.converted = FULL;
        r.fuel = 0.0;
        assert_eq!(r.comparator(ComparatorMode::Conversion), 15);
        assert_eq!(r.comparator(ComparatorMode::ConversionInverted), 0);
        let r = Reactor::default();
        assert_eq!(r.comparator(ComparatorMode::Conversion), 0);
        assert_eq!(r.comparator(ComparatorMode::ConversionInverted), 15);
    }

    #[test]
    fn t_rx_24_mode_button_needs_component() {
        assert!(!mode_button_enabled(ScreenOrigin::Core));
        assert!(mode_button_enabled(ScreenOrigin::Component(Pos::new(5, 0, 0))));
        assert_eq!(accept_mode_change(&who(5.0), 2, true), Some(ComparatorMode::Field));
        assert_eq!(accept_mode_change(&who(5.0), 8, true), None);
        assert_eq!(accept_mode_change(&who(5.0), -1, true), None);
        assert_eq!(accept_mode_change(&who(5.0), 2, false), None);
        assert_eq!(accept_mode_change(&who(17.0), 2, true), None);
    }

    /// A flat test world: bedrock at y <= 0, stone 1..=10, air above.
    struct Flat;
    impl BlastWorld for Flat {
        fn block(&self, p: Pos) -> BlastBlock {
            if p.y <= 0 {
                BlastBlock::Solid { resistance: 3_600_000.0, falling: false }
            } else if p.y <= 10 {
                BlastBlock::Solid { resistance: 6.0, falling: false }
            } else {
                BlastBlock::Air
            }
        }
        fn min_y(&self) -> i32 {
            -64
        }
        fn max_y(&self) -> i32 {
            319
        }
    }

    #[test]
    fn t_rx_25_large_blast() {
        // Radius 50 for one ingot. Drops: the game clears blocks to air without drops (game side).
        let radius = blast_radius(144.0, 1.0);
        assert_eq!(radius, 50.0);
        let origin = Pos::new(0, 10, 0);
        let mut b = BlastCalc::new(origin, radius, 42);
        b.run(&Flat);
        assert_eq!(b.rings.len(), 50);
        let all: Vec<Pos> = b.rings.iter().flatten().copied().collect();
        assert!(!all.is_empty());
        assert!(all.iter().all(|p| p.y > 0), "bedrock survives");
        assert!(all.contains(&origin), "the centre is destroyed");
        assert!(all.iter().all(|p| {
            let (dx, dz) = ((p.x - origin.x) as f64, (p.z - origin.z) as f64);
            (dx * dx + dz * dz).sqrt() < 50.0
        }));
        let unique: HashSet<Pos> = all.iter().copied().collect();
        assert_eq!(unique.len(), all.len());
        // Entity waves: every 10 blocks, 30 + i ticks after detonation.
        let waves = entity_waves(radius);
        assert_eq!(waves.first(), Some(&(30, 0.0)));
        assert_eq!(waves.last(), Some(&(80, 50.0)));
        assert_eq!(waves.len(), 6);
        assert!(waves.contains(&(40, 10.0)));
        assert_eq!(wave_damage(10.0, (6.0, 0.0, 0.0)), 500.0);
        assert_eq!(wave_damage(0.0, (0.0, 0.0, 0.0)), 0.0);
        assert_eq!(wave_damage(10.0, (13.0, 0.0, 0.0)), 0.0);
        assert_eq!(wave_damage(10.0, (26.0, 0.0, 0.0)), 0.0);
    }

    /// The game spreads a ring over ticks (`step_columns`); the result must equal the whole-ring steps.
    #[test]
    fn blast_by_columns_equals_by_rings() {
        let origin = Pos::new(3, 10, -2);
        let mut a = BlastCalc::new(origin, 30.0, 7);
        a.run(&Flat);
        let mut b = BlastCalc::new(origin, 30.0, 7);
        let mut calls = 0;
        while !b.step_columns(&Flat, 7) {
            calls += 1;
        }
        assert!(calls > 30, "a ring takes several calls");
        assert_eq!(a.rings, b.rings);
        assert_eq!(a.lava, b.lava);
        assert_eq!(a.marked, b.marked);
        assert_eq!(a.destroyed_count(), b.destroyed_count());
    }

    #[test]
    fn simplex_noise_is_bounded_and_seeded() {
        let a = Simplex::new(&mut Rng(9));
        let b = Simplex::new(&mut Rng(9));
        for i in 0..200 {
            let (x, y) = (i as f64 * 0.37 - 30.0, i as f64 * -0.21 + 4.0);
            let v = a.noise(x, y);
            assert!(v.abs() <= 1.0001, "{v}");
            assert_eq!(v, b.noise(x, y));
        }
    }

    #[test]
    fn t_rx_26_requests_checked() {
        let mut r = cold(FULL);
        assert!(!r.request(&who(20.0), Action::Charge));
        assert_eq!(r.state, State::Cold);
        assert!(!r.request(&Requester { distance: 10.0, screen_open: false, alive: true }, Action::Charge));
        assert!(!r.request(&Requester { distance: 10.0, screen_open: true, alive: false }, Action::Charge));
        assert!(r.request(&who(10.0), Action::Charge));
        assert_eq!(r.state, State::WarmingUp);
        // Each button re-checks its own state rule.
        assert!(!r.request(&who(10.0), Action::Charge));
        assert!(!r.request(&who(10.0), Action::Activate));
        assert!(r.request(&who(10.0), Action::ToggleFailSafe));
        assert!(r.fail_safe);
        assert!(r.request(&who(10.0), Action::Shutdown));
        assert_eq!(r.state, State::Stopping);
    }

    #[test]
    fn states_round_trip() {
        for s in State::ALL {
            assert_eq!(State::from_name(s.name()), Some(s));
        }
        for (i, m) in ComparatorMode::ALL.into_iter().enumerate() {
            assert_eq!(m.index(), i);
        }
        for it in FuelItem::ALL {
            assert_eq!(FuelItem::of(it.is_converted(), it.size()), it);
        }
    }
}
