//! The electric canning machine's rules, pure: the recipe table, Modern Industrialization's
//! `CrafterComponent` tick, and the two tanks and four slots it works on.
//!
//! Nothing here touches the game. The glue ([`crate::support`]) reads a block entity into the
//! [`Ports`] view, calls [`Canning::tick`], and writes the result back. Every number is the
//! jar's: the machine is EI 1.16.5's `machines/recipe/CanningMachineRecipeType` on MI 2.5.12's
//! `ElectricCraftingMachineBlockEntity` at `MachineTier.LV` (3,200 EU, base 8 EU a tick, cap 32),
//! with `ioBucketCapacity = 16` for each tank and `itemInputs(.., 1, 2)` / `itemOutputs(.., 1, 2)`
//! for the slots.

/// The block's id, and the namespace the package registers.
pub const MACHINE_ID: &str = "extended_industrialization:electric_canning_machine";

/// The LV machine buffer in FE: `registerMachineTiers` passes `3200` EU, and this mod's own
/// default is 1 EU = 10 FE, so 3,200 EU = 32,000 FE.
pub const CAPACITY_FE: i32 = 32_000;
/// FE in one EU (Modern Industrialization's `MIEnergyStorage` convention).
pub const FE_PER_EU: i32 = 10;
/// The LV tier's base rate (`MachineTier.LV` `baseEu`).
pub const BASE_EU: i32 = 8;
/// The LV tier's ceiling (`MachineTier.LV` `maxEu`).
pub const MAX_EU: i32 = 32;
/// `20 * 30` in `CrafterComponent.getRecipeMaxEu`: the ticks the overclock divides by.
pub const OVERCLOCK_DIVISOR: i64 = 600;

/// The machine's item input slots (`itemInputs(58, 27, 1, 2)`).
pub const INPUT_SLOTS: usize = 2;
/// The machine's item output slots (`itemOutputs(102, 27, 1, 2)`).
pub const OUTPUT_SLOTS: usize = 2;
/// Slots in all: the input pair, then the output pair.
pub const SLOTS: usize = INPUT_SLOTS + OUTPUT_SLOTS;
/// Vanilla's stack limit, for an item this world does not know.
pub const STACK_SIZE: u32 = 64;

/// One tank's capacity: `ioBucketCapacity` 16 buckets.
pub const TANK_CAPACITY_MB: i32 = 16_000;
/// The tank a recipe fills itself from (`MachineInventoryComponent.fluidInputs`).
pub const INPUT_TANK: usize = 0;
/// The tank a recipe fills (`fluidOutputs`), which follows the inputs in the saved list.
pub const OUTPUT_TANK: usize = 1;

/// The one fluid this slice's recipes use.
pub const WATER: &str = "minecraft:water";
/// The item a recipe fills, and the one it empties.
pub const POTION: &str = "minecraft:potion";
/// The empty container both water recipes move.
pub const GLASS_BOTTLE: &str = "minecraft:glass_bottle";
/// The component that makes a potion a *water* bottle (`neoforge:components` in the jar's
/// emptying recipe names it).
pub const POTION_CONTENTS: &str = "minecraft:potion_contents";
/// The potion value a water bottle carries.
pub const WATER_POTION: &str = "minecraft:water";

/// An item a recipe asks for, or gives: its id and, where the jar narrows it, the potion its
/// `minecraft:potion_contents` must name. `None` matches the plain item, as an ingredient without
/// components does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemSpec {
    /// The item id.
    pub id: &'static str,
    /// The `minecraft:potion_contents.potion` value it must carry, if any.
    pub potion: Option<&'static str>,
}

impl ItemSpec {
    /// The plain item, with no component requirement.
    pub const fn plain(id: &'static str) -> Self {
        Self { id, potion: None }
    }

    /// A potion with this `potion_contents.potion` value.
    pub const fn potion(potion: &'static str) -> Self {
        Self {
            id: POTION,
            potion: Some(potion),
        }
    }

    /// Whether `(id, potion)` is this item.
    pub fn is(&self, id: &str, potion: Option<&str>) -> bool {
        self.id == id && self.potion == potion
    }
}

/// One item an operation takes, at the start of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemInput {
    /// The item.
    pub item: ItemSpec,
    /// How many.
    pub amount: u32,
}

/// One item an operation gives, at the end of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemOutput {
    /// The item.
    pub item: ItemSpec,
    /// How many.
    pub amount: u32,
}

/// One fluid a recipe takes, at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidInput {
    /// The fluid id.
    pub fluid: &'static str,
    /// How many millibuckets.
    pub amount: i32,
}

/// One fluid a recipe gives, at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidOutput {
    /// The fluid id.
    pub fluid: &'static str,
    /// How many millibuckets.
    pub amount: i32,
}

/// One canning recipe, as the jar holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanningRecipe {
    /// The jar's recipe id, saved in the block entity's compound.
    pub id: &'static str,
    /// EU a tick before the tier's base rate and the overclock (`eu`).
    pub eu: i32,
    /// Ticks at `eu` before the overclock (`duration`).
    pub duration: i32,
    /// What one run takes, at the start.
    pub item_inputs: &'static [ItemInput],
    /// What it takes from the input tank, at the start.
    pub fluid_inputs: &'static [FluidInput],
    /// What one run gives, at the end.
    pub item_outputs: &'static [ItemOutput],
    /// What it puts in the output tank, at the end.
    pub fluid_outputs: &'static [FluidOutput],
}

impl CanningRecipe {
    /// The energy one run costs, `eu * duration`, overclock or not.
    pub fn total_eu(&self) -> i64 {
        i64::from(self.eu) * i64::from(self.duration)
    }
}

/// The machine's slots and tanks: the glue's block entity, or a test's bench.
pub trait Ports {
    /// How many of `item` the input slots hold.
    fn count(&self, item: &ItemSpec) -> u32;
    /// Takes up to `amount` of `item` from the input slots, answering how many.
    fn take(&mut self, item: &ItemSpec, amount: u32) -> u32;
    /// How many of `amount` fit in the output slots, without changing them.
    fn room(&self, item: &ItemSpec, amount: u32) -> u32;
    /// Puts `amount` into the output slots, answering how many did not fit.
    fn put(&mut self, item: &ItemSpec, amount: u32) -> u32;
    /// How much of `fluid` tank `tank` holds.
    fn fluid(&self, tank: usize, fluid: &str) -> i32;
    /// Takes up to `amount` of `fluid` out of tank `tank`, answering how much.
    fn take_fluid(&mut self, tank: usize, fluid: &str, amount: i32) -> i32;
    /// How much of `amount` tank `tank` can still take, without changing it.
    fn fluid_room(&self, tank: usize, fluid: &str, amount: i32) -> i32;
    /// Puts `amount` of `fluid` into tank `tank`, answering how much did not fit.
    fn put_fluid(&mut self, tank: usize, fluid: &str, amount: i32) -> i32;
}

/// What the block entity saves, so a reload resumes the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Saved {
    /// Stored FE.
    pub energy: i32,
    /// EU the active run has used.
    pub used_eu: i64,
    /// EU the active run costs in all.
    pub recipe_energy: i64,
    /// EU a tick the active run takes now.
    pub recipe_max_eu: i64,
    /// Overclock ticks earned.
    pub efficiency: i32,
    /// The most overclock ticks this machine can hold.
    pub max_efficiency: i32,
    /// The active recipe's id.
    pub active: Option<&'static str>,
}

/// What `/extended_industrialization info` prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// Stored FE.
    pub energy: i32,
    /// EU the active run has used.
    pub used_eu: i64,
    /// EU the active run costs in all.
    pub recipe_energy: i64,
    /// EU a tick the active run takes now.
    pub recipe_max_eu: i64,
    /// Overclock ticks earned.
    pub efficiency: i32,
    /// The most overclock ticks this machine can hold.
    pub max_efficiency: i32,
    /// The active recipe's id.
    pub active: Option<&'static str>,
    /// Progress through the active run, in thousandths.
    pub progress_permille: u16,
}

/// What one tick did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tick {
    /// EU the tick consumed from the buffer.
    pub energy_used_eu: i64,
    /// The recipe that finished this tick, if one did.
    pub crafted: Option<&'static str>,
    /// Whether the machine ran this tick.
    pub active: bool,
}

/// The electric canning machine's state: the buffer, the run in progress and the overclock
/// ticks. The slots and tanks belong to the block entity, not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Canning {
    /// Stored FE (the block entity's saved `energy`).
    pub energy: i32,
    /// EU the active run has used.
    pub used_eu: i64,
    /// EU the active run costs in all.
    pub recipe_energy: i64,
    /// EU a tick the active run takes now.
    pub recipe_max_eu: i64,
    /// Overclock ticks earned.
    pub efficiency: i32,
    /// The most overclock ticks this machine can hold.
    pub max_efficiency: i32,
    /// The active recipe's id; a warm machine stays locked to it.
    pub active: Option<&'static str>,
}

impl Canning {
    /// Whether the block entity type is this machine's.
    pub fn is_machine(id: &str) -> bool {
        id == MACHINE_ID
    }

    /// The machine a saved compound describes; a recipe the table no longer holds resets the
    /// run, as upstream resets `usedEnergy` for a lost recipe.
    pub fn from_saved(saved: &Saved) -> Self {
        let active = saved.active.filter(|id| recipe(id).is_some());
        let (used_eu, recipe_energy, recipe_max_eu) = match active {
            Some(_) => (
                saved.used_eu.max(0),
                saved.recipe_energy.max(0),
                saved.recipe_max_eu.max(0),
            ),
            None => (0, 0, 0),
        };
        Self {
            energy: saved.energy.clamp(0, CAPACITY_FE),
            used_eu,
            recipe_energy,
            recipe_max_eu,
            efficiency: saved.efficiency.max(0),
            max_efficiency: saved.max_efficiency.max(0),
            active,
        }
    }

    /// What to save.
    pub fn saved(&self) -> Saved {
        Saved {
            energy: self.energy,
            used_eu: self.used_eu,
            recipe_energy: self.recipe_energy,
            recipe_max_eu: self.recipe_max_eu,
            efficiency: self.efficiency,
            max_efficiency: self.max_efficiency,
            active: self.active,
        }
    }

    /// Takes up to `amount` FE into the buffer, answering how many it took.
    pub fn insert_fe(&mut self, amount: i32) -> i32 {
        let taken = amount.clamp(0, CAPACITY_FE - self.energy);
        self.energy += taken;
        taken
    }

    /// What the info command prints.
    pub fn status(&self) -> Status {
        let progress = if self.recipe_energy > 0 {
            (self.used_eu * 1_000 / self.recipe_energy).clamp(0, 1_000)
        } else {
            0
        };
        Status {
            energy: self.energy,
            used_eu: self.used_eu,
            recipe_energy: self.recipe_energy,
            recipe_max_eu: self.recipe_max_eu,
            efficiency: self.efficiency,
            max_efficiency: self.max_efficiency,
            active: self.active,
            progress_permille: u16::try_from(progress).unwrap_or(0),
        }
    }

    /// One server tick (`CrafterComponent.tickRecipe`): start a run if the buffer holds at least
    /// 1 EU, feed it `recipe_max_eu` EU, finish it into the outputs, and move the overclock ticks.
    pub fn tick(&mut self, ports: &mut dyn Ports) -> Tick {
        let mut started = false;

        // START. A warm machine only restarts its own recipe, as upstream's `getRecipes` answers
        // the active recipe while efficiency ticks remain. `active` is only None when the machine
        // is cold, so a set efficiency without a run (the harness control, and a state upstream
        // cannot reach) still searches the table.
        if self.used_eu == 0 && self.energy >= FE_PER_EU {
            let locked = if self.efficiency > 0 {
                self.active.and_then(recipe)
            } else {
                None
            };
            let candidate = locked.or_else(|| {
                RECIPES
                    .iter()
                    .find(|recipe| recipe.eu <= MAX_EU && can_start(recipe, ports))
            });
            if let Some(found) = candidate
                && can_start(found, ports)
            {
                if self.active != Some(found.id) || self.efficiency == 0 {
                    self.max_efficiency = max_efficiency_ticks(found);
                    // `CrafterComponent` clamps the earned ticks to the new recipe's own maximum
                    // when the tier or recipe changes.
                    self.efficiency = self.efficiency.min(self.max_efficiency);
                }
                take_inputs(found, ports);
                self.active = Some(found.id);
                self.used_eu = 0;
                self.recipe_energy = found.total_eu();
                self.recipe_max_eu = recipe_max_eu(found.eu, self.recipe_energy, self.efficiency);
                started = true;
            }
        }

        // PROCESS.
        let mut energy_used_eu = 0;
        let mut finished = false;
        let mut crafted = None;
        if let Some(found) = self.active.and_then(recipe) {
            self.recipe_max_eu = recipe_max_eu(found.eu, self.recipe_energy, self.efficiency);
            if self.used_eu > 0 || started {
                let needed_eu = (self.recipe_energy - self.used_eu)
                    .max(0)
                    .min(self.recipe_max_eu);
                let moved_eu = (needed_eu * i64::from(FE_PER_EU)).min(i64::from(self.energy))
                    / i64::from(FE_PER_EU);
                self.energy -= i32::try_from(moved_eu * i64::from(FE_PER_EU)).unwrap_or(0);
                self.used_eu += moved_eu;
                energy_used_eu = moved_eu;
                if self.recipe_energy > 0 && self.used_eu == self.recipe_energy {
                    apply_outputs(found, ports);
                    self.used_eu = 0;
                    finished = true;
                    crafted = Some(found.id);
                }
            }
        }
        let active = energy_used_eu > 0;

        // EFFICIENCY.
        if finished {
            if self.efficiency < self.max_efficiency {
                self.efficiency += 1;
            }
        } else if energy_used_eu < self.recipe_max_eu && self.efficiency > 0 {
            self.efficiency -= 1;
        }
        if self.efficiency == 0 && self.used_eu == 0 {
            self.active = None;
        }

        Tick {
            energy_used_eu,
            crafted,
            active,
        }
    }
}

// ---------------------------------------------------------------------------
// The solar panels (slice 2)
// ---------------------------------------------------------------------------

/// A solar panel's (and a photovoltaic cell's) cable tier: the three the jar registers
/// (`EIMachines.java:381`, `EIItems.java:105-107`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTier {
    /// `CableTier.LV`.
    Lv,
    /// `CableTier.MV`.
    Mv,
    /// `CableTier.HV`.
    Hv,
}

impl PanelTier {
    /// The jar's tiers, lowest first.
    pub const ALL: [Self; 3] = [Self::Lv, Self::Mv, Self::Hv];

    /// The id part the block and the cell share (`lv`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Lv => "lv",
            Self::Mv => "mv",
            Self::Hv => "hv",
        }
    }

    /// The tier's cable limit in EU a tick (`CableTier.getEu`).
    pub const fn cable_eu(self) -> i32 {
        match self {
            Self::Lv => 32,
            Self::Mv => 128,
            Self::Hv => 512,
        }
    }

    /// The panel's buffer in EU: `new EnergyComponent(this, () -> tier.getEu() * 100)`.
    pub const fn capacity_eu(self) -> i32 {
        self.cable_eu() * 100
    }

    /// The panel's buffer in FE, the unit this port stores.
    pub const fn capacity_fe(self) -> i32 {
        self.capacity_eu() * FE_PER_EU
    }

    /// The tier an id part names.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.id() == id)
    }
}

/// One solar panel block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSpec {
    /// The block's id.
    pub id: &'static str,
    /// The tier it is built at, which its cell must match.
    pub tier: PanelTier,
}

/// The jar's three panels (`EIMachines.java:381-391`).
pub const PANELS: &[PanelSpec] = &[
    PanelSpec {
        id: "extended_industrialization:lv_solar_panel",
        tier: PanelTier::Lv,
    },
    PanelSpec {
        id: "extended_industrialization:mv_solar_panel",
        tier: PanelTier::Mv,
    },
    PanelSpec {
        id: "extended_industrialization:hv_solar_panel",
        tier: PanelTier::Hv,
    },
];

/// The panel with this id, if it is one of ours.
pub fn panel(id: &str) -> Option<&'static PanelSpec> {
    PANELS.iter().find(|panel| panel.id == id)
}

/// Ticks in a Minecraft day (`SolarSunlightComponent.getTime`: `dayTime % 24000`).
pub const DAY_TICKS: i64 = 24_000;
/// The first tick of the day (`isSolarTime`: `0 <= time <= 12000`).
pub const SUNRISE: i64 = 0;
/// The last tick the sun shines (`isSolarTime`).
pub const SUNSET: i64 = 12_000;
/// From here to [`NOON_TO`] the efficiency is exactly 1 (`getSolarEfficiency`).
pub const NOON_FROM: i64 = 1_500;
/// The last tick of full efficiency.
pub const NOON_TO: i64 = 10_500;
/// `15750000` in `getSolarEfficiency`'s parabola.
pub const PARABOLA_DIVISOR: f32 = 15_750_000.0;
/// `2 / 2625` in the same parabola.
pub const PARABOLA_SLOPE: f32 = 2.0 / 2_625.0;
/// `usedDistilledWater ? 1.5 : 1` in `SolarGeneratorComponent.getEnergyPerTick`.
pub const DISTILLED_WATER_BONUS: f32 = 1.5;

/// The time of day a day time names, as upstream's `getTime` wraps it.
pub fn solar_time_of_day(day_time: i64) -> i64 {
    day_time.rem_euclid(DAY_TICKS)
}

/// Whether the sky above the panel can be seen (`SolarSunlightComponent.hasSunlight`'s first half).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    /// `level.canSeeSky(pos.above())`: nothing above the panel.
    Clear,
    /// A block above it: full sky light does not reach the panel.
    Blocked,
}

/// The level's weather, which `hasSunlight` also refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    /// Neither raining nor thundering.
    Clear,
    /// `Level.isRaining`.
    Raining,
    /// `Level.isThundering` (it rains too).
    Thundering,
}

/// What the panel can see of the sky this tick: `SolarSunlightComponent`'s inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sun {
    time: i64,
    sky: Sky,
    weather: Weather,
}

impl Sun {
    /// The sky at `time` (a day time, wrapped), as a clear day shows it.
    pub fn at(time: i64) -> Self {
        Self {
            time: solar_time_of_day(time),
            sky: Sky::Clear,
            weather: Weather::Clear,
        }
    }

    /// The same moment with the sky covered.
    pub fn blocked(self) -> Self {
        Self {
            sky: Sky::Blocked,
            ..self
        }
    }

    /// The same moment in this weather.
    pub fn weather(self, weather: Weather) -> Self {
        Self { weather, ..self }
    }

    /// The time of day, 0 to 23,999.
    pub fn time(self) -> i64 {
        self.time
    }

    /// Whether the sky above is open.
    pub fn sky(self) -> Sky {
        self.sky
    }

    /// The weather.
    pub fn weather_now(self) -> Weather {
        self.weather
    }

    /// `isSolarTime`: the day half of the clock, both ends included.
    pub fn is_solar_time(self) -> bool {
        (SUNRISE..=SUNSET).contains(&self.time)
    }

    /// `hasSunlight`: open sky, no rain, no thunder.
    pub fn has_sunlight(self) -> bool {
        self.sky == Sky::Clear && self.weather == Weather::Clear
    }

    /// `canOperate`: daylight and sunlight.
    pub fn can_operate(self) -> bool {
        self.is_solar_time() && self.has_sunlight()
    }

    /// `getSolarEfficiency`: 0 when the panel cannot operate, 1 from 1,500 to 10,500, else the
    /// parabola through (0, 0), (1500, 1), (12000, 0).
    pub fn efficiency(self) -> f32 {
        if !self.can_operate() {
            return 0.0;
        }
        if (NOON_FROM..=NOON_TO).contains(&self.time) {
            return 1.0;
        }
        let time = self.time as f32;
        // The ends of the curve are 0 in the jar's algebra; f32 rounding can leave a hair below
        // zero there, and the jar's own guard only reads `> 0`, so the clamp changes nothing.
        (-(time * time) / PARABOLA_DIVISOR + PARABOLA_SLOPE * time).max(0.0)
    }
}

/// What a water tank holds: the two fluids upstream's solar machines accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Water {
    /// Nothing in the tank.
    None,
    /// `minecraft:water`: the panel's plain water, and the boiler's calcifying water.
    Plain,
    /// `extended_industrialization:distilled_water`: 1.5 times the energy, half the wear, and no
    /// calcification in a boiler.
    Distilled,
}

/// A photovoltaic cell's component (`component/PhotovoltaicCell.java`): the jar's record, as the
/// item carries it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellSpec {
    /// The tier the cell belongs to; a panel only uses its own tier's cell.
    pub tier: PanelTier,
    /// EU a tick at full sunlight, before the weather and the water.
    pub eu_per_tick: i32,
    /// Ticks of sunlight it lasts; 0 means it never wears out (`lastsForever`).
    pub lifetime_ticks: i32,
    /// The efficiency floor it guarantees (`minimumEfficiency`); the jar's three ship 0.
    pub minimum_efficiency: f32,
}

impl CellSpec {
    /// `lastsForever`: a cell with no lifetime.
    pub fn lasts_forever(&self) -> bool {
        self.lifetime_ticks <= 0
    }
}

/// The cell in the panel's slot: its component and the `solar_ticks` the stack has served.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellInSlot {
    /// The item's component.
    pub spec: CellSpec,
    /// The `extended_industrialization:solar_ticks` component on the stack.
    pub solar_ticks: i32,
}

impl CellInSlot {
    /// A fresh cell, as the item's own components give it.
    pub fn fresh(spec: CellSpec) -> Self {
        Self {
            spec,
            solar_ticks: 0,
        }
    }

    /// `getSolarTicksRemaining`: what the cell has left.
    pub fn remaining(&self) -> i32 {
        (self.spec.lifetime_ticks - self.solar_ticks).max(0)
    }
}

/// What one tick of a panel decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PanelTick {
    /// FE the cell's rate asked for this tick (a full buffer keeps the rest).
    pub produced_fe: i32,
    /// FE that actually entered the buffer.
    pub inserted_fe: i32,
    /// The cell the panel used, if one matched its tier.
    pub used: bool,
    /// The `solar_ticks` to write on the stack, when it wore this tick.
    pub worn_ticks: Option<i32>,
    /// Whether the cell reached its lifetime and left the slot.
    pub broke: bool,
    /// The panel's 1-in-20 phase counter after this tick (upstream's `SolarGeneratorComponent.tick`).
    pub phase: i32,
}

/// A solar panel's saved state: its buffer. The cell and its wear live on the item stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Panel {
    /// Stored FE (the block entity's saved `energy`).
    pub energy: i32,
}

impl Panel {
    /// A panel holding `energy`, clamped to its tier's buffer (`readNbt` clamps nothing; the
    /// capability does, and this is the same bound).
    pub fn from_energy(energy: i32, tier: PanelTier) -> Self {
        Self {
            energy: energy.clamp(0, tier.capacity_fe()),
        }
    }

    /// Takes up to `amount` FE into the buffer, answering how many it took.
    pub fn insert_fe(&mut self, amount: i32, tier: PanelTier) -> i32 {
        let room = (tier.capacity_fe() - self.energy).max(0);
        let taken = amount.clamp(0, room);
        self.energy += taken;
        taken
    }

    /// `getEnergyEfficiency`: the sun's efficiency, floored by the cell's own minimum. The jar's
    /// three cells ship 0, so this is the sun's; the floor is why a cell may keep working in poor
    /// light.
    pub fn efficiency(cell: Option<&CellInSlot>, sun: Sun) -> f32 {
        let sun = sun.efficiency();
        match cell {
            Some(held) => sun.max(held.spec.minimum_efficiency),
            None => sun,
        }
    }

    /// `getEnergyPerTick`: the cell's EU a tick, times the efficiency, times the water's bonus,
    /// in FE. The jar truncates the float to `long` before storing EU; so does this.
    pub fn rate_fe(cell: &CellSpec, efficiency: f32, water: Water) -> i32 {
        if efficiency <= 0.0 || cell.eu_per_tick <= 0 {
            return 0;
        }
        let multiplier = if water == Water::Distilled {
            DISTILLED_WATER_BONUS
        } else {
            1.0
        };
        let eu = (cell.eu_per_tick as f32 * efficiency * multiplier) as i64;
        i32::try_from(eu * i64::from(FE_PER_EU)).unwrap_or(i32::MAX)
    }

    /// Whether the cell wears this tick: one tick per run without water, one every other tick with
    /// it (`(!usedDistilledWater || tick % 2 == 0) && !lastsForever`).
    pub fn wears(cell: &CellSpec, water: Water, phase: i32) -> bool {
        !cell.lasts_forever() && (water != Water::Distilled || phase % 2 == 0)
    }

    /// `SolarPanelMachineBlockEntity.tick` and `SolarGeneratorComponent.tick` for one tick: only in
    /// usable light (`getEnergyEfficiency() > 0`), the panel advances its phase, uses a cell of its
    /// own tier, inserts the cell's rate and wears the cell.
    pub fn tick(
        &mut self,
        cell: Option<CellInSlot>,
        sun: Sun,
        water: Water,
        tier: PanelTier,
        phase: i32,
    ) -> PanelTick {
        let mut tick = PanelTick {
            phase,
            ..PanelTick::default()
        };
        // `if generator.getEnergyEfficiency() > 0 && ... { generator.tick() }`: with no usable
        // light the panel does nothing at all, its phase included.
        if Self::efficiency(cell.as_ref(), sun) <= 0.0 {
            return tick;
        }
        tick.phase = phase % 20 + 1;
        // A cell of another tier is not used, and stays in its slot: upstream's
        // `photovoltaicCellTest` answers false and the else branch only forgets the cell.
        let Some(mut held) = cell.filter(|held| held.spec.tier == tier) else {
            return tick;
        };
        let efficiency = Self::efficiency(Some(&held), sun);
        tick.produced_fe = Self::rate_fe(&held.spec, efficiency, water);
        tick.inserted_fe = self.insert_fe(tick.produced_fe, tier);
        tick.used = true;
        if Self::wears(&held.spec, water, tick.phase) {
            held.solar_ticks += 1;
            if held.remaining() <= 0 {
                tick.broke = true;
            } else {
                tick.worn_ticks = Some(held.solar_ticks);
            }
        }
        tick
    }
}

/// What `/extended_industrialization info` prints for a panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelStatus {
    /// Stored FE.
    pub energy: i32,
    /// The tier's capacity in FE.
    pub capacity_fe: i32,
    /// Stored FE in EU (`energy / FE_PER_EU`), as upstream reports EU.
    pub eu: i32,
    /// The rate this tick's light gives, in FE a tick.
    pub rate_fe: i32,
    /// The light's efficiency in thousandths, for the readout.
    pub efficiency_permille: u16,
    /// The cell in the slot and its wear, if there is one.
    pub cell: Option<CellInSlot>,
    /// Whether the cell's tier is the panel's, so it is used.
    pub cell_matches: bool,
    /// What the sky is.
    pub sun: Sun,
    /// What the water tank holds.
    pub water: Water,
}

impl Panel {
    /// The readout's numbers for this panel, its cell and the sky now.
    pub fn status(
        &self,
        cell: Option<CellInSlot>,
        sun: Sun,
        water: Water,
        tier: PanelTier,
    ) -> PanelStatus {
        let efficiency = Self::efficiency(cell.as_ref(), sun);
        // A cell of another tier is not used, so the readout shows no rate for it, as the tick
        // generates nothing from it.
        let cell_matches = cell.is_some_and(|held| held.spec.tier == tier);
        let rate_fe = cell
            .filter(|_| cell_matches)
            .map(|held| Self::rate_fe(&held.spec, efficiency, water))
            .unwrap_or(0);
        PanelStatus {
            energy: self.energy,
            capacity_fe: tier.capacity_fe(),
            eu: self.energy / FE_PER_EU,
            rate_fe,
            efficiency_permille: (efficiency * 1_000.0).clamp(0.0, 1_000.0) as u16,
            cell,
            cell_matches,
            sun,
            water,
        }
    }
}

// ---------------------------------------------------------------------------
// The solar boilers (slice 3)
// ---------------------------------------------------------------------------

/// The steam a boiler makes. Upstream names `MIFluids.STEAM`; the campaign's
/// `modern_industrialization` port keeps steam as an FE buffer rather than a fluid, and a package
/// may only declare a fluid in its own namespace, so this is declared tank-only (see notes.md).
pub const STEAM: &str = "extended_industrialization:steam";
/// `SteamProductionComponent`'s `waterToSteam` argument in `SolarBoilerMachineBlockEntity`: one
/// millibucket of water becomes sixteen of steam.
pub const WATER_TO_STEAM: i64 = 16;
/// `SolarBoilerCalcificationComponent.START_AFTER_TICKS`: three hours of plain water.
pub const CALCIFICATION_START_TICKS: i64 = 3 * 60 * 60 * 20;
/// `CALCIFICATION_DURATION`: another three hours to reach the floor.
pub const CALCIFICATION_DURATION: i64 = 3 * 60 * 60 * 20;
/// `MINIMUM_EFFICIENCY`: a fully calcified boiler still makes a third.
pub const MINIMUM_EFFICIENCY: f32 = 0.33;

/// A solar boiler's tier: the two the jar registers (`EIMachines.java:301-306`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoilerTier {
    /// The bronze boiler: 4 EU a tick and two 8-bucket tanks.
    Bronze,
    /// The steel boiler: 8 EU a tick and two 16-bucket tanks.
    Steel,
}

impl BoilerTier {
    /// The jar's tiers, lowest first.
    pub const ALL: [Self; 2] = [Self::Bronze, Self::Steel];

    /// The id part the block shares its name with (`bronze`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Bronze => "bronze",
            Self::Steel => "steel",
        }
    }

    /// The steam a tick at full efficiency (`maxEuProduction`, where 1 mB of steam is 1 EU).
    pub const fn eu_per_tick(self) -> i32 {
        match self {
            Self::Bronze => 4,
            Self::Steel => 8,
        }
    }

    /// `FluidType.BUCKET_VOLUME * (bronze ? 8 : 16)` for each of the two tanks.
    pub const fn tank_capacity_mb(self) -> i32 {
        match self {
            Self::Bronze => 8_000,
            Self::Steel => 16_000,
        }
    }

    /// The block's id.
    pub const fn block_id(self) -> &'static str {
        match self {
            Self::Bronze => "extended_industrialization:bronze_solar_boiler",
            Self::Steel => "extended_industrialization:steel_solar_boiler",
        }
    }

    /// The tier an id part names.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.id() == id)
    }
}

/// One solar boiler block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoilerSpec {
    /// The block's id.
    pub id: &'static str,
    /// The tier it is built at.
    pub tier: BoilerTier,
}

/// The jar's two boilers (`EIMachines.java:301-306`).
pub const BOILERS: &[BoilerSpec] = &[
    BoilerSpec {
        id: "extended_industrialization:bronze_solar_boiler",
        tier: BoilerTier::Bronze,
    },
    BoilerSpec {
        id: "extended_industrialization:steel_solar_boiler",
        tier: BoilerTier::Steel,
    },
];

/// The boiler with this id, if it is one of ours.
pub fn boiler(id: &str) -> Option<&'static BoilerSpec> {
    BOILERS.iter().find(|boiler| boiler.id == id)
}

/// `SolarBoilerCalcificationComponent`: the ticks a boiler has run on plain water, and the
/// efficiency they cost. Upstream saves the tick count (`calcification_ticks`) and resets it to
/// zero when a player uses an axe on the boiler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Calcification {
    ticks: i64,
}

impl Calcification {
    /// The component at `ticks`, clamped to the range upstream's `tick` can reach.
    pub fn from_ticks(ticks: i64) -> Self {
        Self {
            ticks: ticks.clamp(0, CALCIFICATION_START_TICKS + CALCIFICATION_DURATION),
        }
    }

    /// The saved tick count.
    pub fn ticks(self) -> i64 {
        self.ticks
    }

    /// `tick`: one more tick on plain water, never past the floor.
    pub fn advance(&mut self) {
        self.ticks = (self.ticks + 1).min(CALCIFICATION_START_TICKS + CALCIFICATION_DURATION);
    }

    /// `reset`: what an axe does to the boiler.
    pub fn reset(&mut self) {
        self.ticks = 0;
    }

    /// `getCalcification`: 0 during the first three hours, then the fraction of the second three.
    pub fn ratio(self) -> f32 {
        if self.ticks <= CALCIFICATION_START_TICKS {
            return 0.0;
        }
        let past = (self.ticks - CALCIFICATION_START_TICKS) as f32;
        (past / CALCIFICATION_DURATION as f32).clamp(0.0, 1.0)
    }

    /// `getEfficiency`: 1 until the start, then a straight line down to [`MINIMUM_EFFICIENCY`].
    pub fn efficiency(self) -> f32 {
        if self.ticks <= CALCIFICATION_START_TICKS {
            return 1.0;
        }
        let range = 1.0 - MINIMUM_EFFICIENCY;
        MINIMUM_EFFICIENCY + range * (1.0 - self.ratio())
    }
}

/// What one tick of a boiler decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BoilerTick {
    /// Steam the tick's efficiency asked for, in millibuckets.
    pub produced_mb: i32,
    /// Steam that actually entered the output tank.
    pub inserted_mb: i32,
    /// Water the tick spent, in millibuckets.
    pub water_used_mb: i32,
    /// Whether the boiler ran (it had water and usable sunlight).
    pub active: bool,
    /// Whether this tick counted towards calcification.
    pub calcified: bool,
}

/// The boiler's own state: how calcified it is, and the fractional steam its water has earned but
/// the tank had no room for (`SteamProductionComponent`'s `steamBuffer`, saved by fluid id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Boiler {
    /// The saved `calcification_ticks`.
    pub calcification_ticks: i64,
    /// Millibuckets of steam owed to the boiler, not yet in the tank.
    pub steam_buffer: i64,
}

/// The tanks a boiler's tick reads and writes: the glue's view without the game.
pub trait BoilerPorts {
    /// What the input tank holds.
    fn water(&self) -> Water;
    /// How much of it, in millibuckets.
    fn water_amount(&self) -> i32;
    /// Takes up to `amount` millibuckets of the water, answering what it took.
    fn take_water(&mut self, amount: i32) -> i32;
    /// How much steam the output tank holds.
    fn steam(&self) -> i32;
    /// How much steam the output tank can still take.
    fn steam_room(&self) -> i32;
    /// Puts up to `amount` millibuckets of steam in the output tank, answering how many went in.
    fn put_steam(&mut self, amount: i32) -> i32;
}

/// What `/extended_industrialization info` prints for a boiler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoilerStatus {
    /// What the input tank holds.
    pub water: Water,
    /// How much water, in millibuckets.
    pub water_mb: i32,
    /// How much steam, in millibuckets.
    pub steam_mb: i32,
    /// The output tank's capacity, in millibuckets.
    pub capacity_mb: i32,
    /// Steam a tick this light and this calcification give, in millibuckets.
    pub rate_mb: i32,
    /// The calcification component.
    pub calcification: Calcification,
    /// What the sky is.
    pub sun: Sun,
    /// Whether the boiler has water and usable sunlight.
    pub active: bool,
}

impl Boiler {
    /// A fresh boiler: no calcification, no steam owed.
    pub fn new() -> Self {
        Self::default()
    }

    /// The boiler a saved compound describes; a tampered count is clamped to the range upstream
    /// can reach and a negative buffer to zero.
    pub fn from_saved(calcification_ticks: i64, steam_buffer: i64) -> Self {
        Self {
            calcification_ticks: Calcification::from_ticks(calcification_ticks).ticks(),
            steam_buffer: steam_buffer.max(0),
        }
    }

    /// The calcification component this boiler's ticks describe.
    pub fn calcification(&self) -> Calcification {
        Calcification::from_ticks(self.calcification_ticks)
    }

    /// `SolarBoilerCalcificationComponent.reset`: what a player's axe does to the boiler.
    pub fn reset_calcification(&mut self) {
        self.calcification_ticks = 0;
    }

    /// The steam a tick's rate asks for, in millibuckets: `(long) (maxEuProduction *
    /// getEfficiency(true))`, the java truncating the float as this does.
    pub fn rate_mb(&self, sun: Sun, tier: BoilerTier) -> i32 {
        let efficiency = sun.efficiency() * self.calcification().efficiency();
        let rate = (tier.eu_per_tick() as f32 * efficiency) as i64;
        i32::try_from(rate.max(0)).unwrap_or(i32::MAX)
    }

    /// What the readout says now.
    pub fn status(
        &self,
        sun: Sun,
        water: Water,
        water_mb: i32,
        steam_mb: i32,
        tier: BoilerTier,
    ) -> BoilerStatus {
        BoilerStatus {
            water,
            water_mb,
            steam_mb,
            capacity_mb: tier.tank_capacity_mb(),
            rate_mb: self.rate_mb(sun, tier),
            calcification: self.calcification(),
            sun,
            active: sun.can_operate() && water != Water::None && water_mb > 0,
        }
    }

    /// `SolarBoilerMachineBlockEntity.tick` and `SteamProductionComponent.tryMakeSteam` for one
    /// tick: in usable sunlight with water, the day's and the calcification's efficiency make
    /// steam; plain water calcifies the boiler, distilled water does not.
    pub fn tick(&mut self, ports: &mut dyn BoilerPorts, sun: Sun, tier: BoilerTier) -> BoilerTick {
        let mut tick = BoilerTick::default();
        let water = ports.water();
        // `tryMakeSteam` answers blank with no water, and the caller marks the boiler inactive;
        // `canOperate` is the sun's own day/sky/weather answer.
        if !sun.can_operate() || water == Water::None || ports.water_amount() <= 0 {
            return tick;
        }
        tick.active = true;
        tick.produced_mb = self.rate_mb(sun, tier);
        let room = i64::from(ports.steam_room().max(0));
        // The simulation `tryMakeSteam` runs first: how much of the rate the tank would take.
        let simulated = i64::from(tick.produced_mb).min(room);
        if simulated > 0 {
            // `(steamProducedSimulation - buffer + waterToSteam - 1) / waterToSteam`, java's
            // truncating division included, then clamped by what the tank holds.
            let owed = simulated - self.steam_buffer;
            let need = ((owed + WATER_TO_STEAM - 1) / WATER_TO_STEAM).max(0);
            let available = i64::from(ports.water_amount().max(0));
            let used = ports.take_water(i32::try_from(need.min(available)).unwrap_or(i32::MAX));
            tick.water_used_mb = used;
            self.steam_buffer += i64::from(used) * WATER_TO_STEAM;
            let amount = i64::from(tick.produced_mb).min(self.steam_buffer).min(room);
            let inserted = ports.put_steam(i32::try_from(amount).unwrap_or(i32::MAX));
            self.steam_buffer -= i64::from(inserted);
            tick.inserted_mb = inserted;
        }
        // The caller's own rule: `!waterFluid.isOf(DISTILLED_WATER)` ticks the component, whether
        // or not the tank had room for the steam.
        if water == Water::Plain {
            let mut calcification = self.calcification();
            calcification.advance();
            self.calcification_ticks = calcification.ticks();
            tick.calcified = true;
        }
        tick
    }
}

/// The recipe with this id, if the table holds it.
pub fn recipe(id: &str) -> Option<&'static CanningRecipe> {
    RECIPES.iter().find(|recipe| recipe.id == id)
}

/// Whether a run can start now: every item input is in the slots, every fluid input is in the
/// input tank, and every output has room (`CrafterComponent.canStartRecipe`, without the locks).
pub fn can_start(recipe: &CanningRecipe, ports: &dyn Ports) -> bool {
    if recipe
        .item_inputs
        .iter()
        .any(|input| ports.count(&input.item) < input.amount)
    {
        return false;
    }
    if recipe
        .fluid_inputs
        .iter()
        .any(|input| ports.fluid(INPUT_TANK, input.fluid) < input.amount)
    {
        return false;
    }
    if recipe
        .item_outputs
        .iter()
        .any(|output| ports.room(&output.item, output.amount) < output.amount)
    {
        return false;
    }
    recipe
        .fluid_outputs
        .iter()
        .all(|output| ports.fluid_room(OUTPUT_TANK, output.fluid, output.amount) >= output.amount)
}

/// Takes the inputs of a run (`CrafterComponent.takeItemInputs` and `takeFluidInputs`).
fn take_inputs(recipe: &CanningRecipe, ports: &mut dyn Ports) {
    for input in recipe.item_inputs {
        ports.take(&input.item, input.amount);
    }
    for input in recipe.fluid_inputs {
        ports.take_fluid(INPUT_TANK, input.fluid, input.amount);
    }
}

/// Gives the outputs of a finished run (`CrafterComponent.putItemOutputs` and
/// `putFluidOutputs`). Upstream inserts what fits and loses the rest; the start check keeps that
/// unreachable unless a player fills an output mid-run.
pub fn apply_outputs(recipe: &CanningRecipe, ports: &mut dyn Ports) {
    for output in recipe.item_outputs {
        let leftover = ports.put(&output.item, output.amount);
        debug_assert_eq!(leftover, 0, "an item output without room is lost");
    }
    for output in recipe.fluid_outputs {
        let leftover = ports.put_fluid(OUTPUT_TANK, output.fluid, output.amount);
        debug_assert_eq!(leftover, 0, "a fluid output without room is lost");
    }
}

/// `CrafterComponent.getRecipeMaxEu`: the EU a tick, with the tier's base rate and the overclock
/// ticks, never above the recipe's total or the tier's cap.
pub fn recipe_max_eu(recipe_eu: i32, total_eu: i64, efficiency: i32) -> i64 {
    let base = i64::from(BASE_EU).max(i64::from(recipe_eu));
    let overclocked = base + i64::from(efficiency) * total_eu / OVERCLOCK_DIVISOR;
    total_eu.min(overclocked.min(i64::from(MAX_EU)))
}

/// `CrafterComponent.getRecipeMaxEfficiencyTicks`: the overclock ticks at which a recipe reaches
/// `min(maxEu, totalEu)`.
pub fn max_efficiency_ticks(recipe: &CanningRecipe) -> i32 {
    let total = recipe.total_eu();
    let target = total.min(i64::from(MAX_EU));
    if recipe_max_eu(recipe.eu, total, 0) >= target {
        return 0;
    }
    let base = i64::from(BASE_EU).max(i64::from(recipe.eu));
    let product = (target - base) * OVERCLOCK_DIVISOR;
    let ticks = (product + total - 1) / total;
    i32::try_from(ticks).unwrap_or(i32::MAX)
}

/// The canning recipes this slice carries: the jar's two water recipes.
///
/// `data/extended_industrialization/recipe/canning_machine/{filling,emptying}/minecraft/water_bottle.json`,
/// every `eu`, `duration` and amount copied. The jar's honey pair is not here: honey is a mod
/// fluid, and the pin's `native_fluid_insert` takes only water and lava, so a tank cannot be
/// filled with it (recorded as `blocked(mod-fluid-tank)` in notes.md). The machine's
/// runtime-generated families (canned food, every bucket) are not data, so they are not carried.
pub const RECIPES: &[CanningRecipe] = &[
    CanningRecipe {
        // canning_machine/filling/minecraft/water_bottle.json
        id: "extended_industrialization:canning_machine/filling/minecraft/water_bottle",
        eu: 2,
        duration: 100,
        item_inputs: &[ItemInput {
            item: ItemSpec::plain(GLASS_BOTTLE),
            amount: 1,
        }],
        fluid_inputs: &[FluidInput {
            fluid: WATER,
            amount: 350,
        }],
        item_outputs: &[ItemOutput {
            item: ItemSpec::potion(WATER_POTION),
            amount: 1,
        }],
        fluid_outputs: &[],
    },
    CanningRecipe {
        // canning_machine/emptying/minecraft/water_bottle.json
        id: "extended_industrialization:canning_machine/emptying/minecraft/water_bottle",
        eu: 2,
        duration: 100,
        item_inputs: &[ItemInput {
            item: ItemSpec::potion(WATER_POTION),
            amount: 1,
        }],
        fluid_inputs: &[],
        item_outputs: &[ItemOutput {
            item: ItemSpec::plain(GLASS_BOTTLE),
            amount: 1,
        }],
        fluid_outputs: &[FluidOutput {
            fluid: WATER,
            amount: 350,
        }],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A bench the machine works on: two input slots, two output slots, and the machine's two
    /// tanks. It is the glue's view without the game.
    #[derive(Debug, Default)]
    struct Bench {
        inputs: Vec<(ItemSpec, u32)>,
        outputs: Vec<(ItemSpec, u32)>,
        tanks: [(Option<String>, i32); 2],
    }

    impl Bench {
        /// A machine with nothing in it.
        fn new() -> Self {
            Self::default()
        }

        /// A bench with `item` x`count` in the input slots.
        fn with_input(mut self, item: ItemSpec, count: u32) -> Self {
            self.inputs.push((item, count));
            self
        }

        /// A bench with `mb` of `fluid` in tank `tank`.
        fn with_fluid(mut self, tank: usize, fluid: &str, mb: i32) -> Self {
            self.tanks[tank] = (Some(fluid.to_owned()), mb);
            self
        }

        /// A bench whose output slots already hold `item` x`count` and no room left.
        fn with_output_full(mut self, item: ItemSpec, count: u32) -> Self {
            self.outputs.push((item, count));
            self.outputs.push((item, count));
            self
        }

        /// How many of `item` the output slots hold, for the assertions.
        fn output_count(&self, item: ItemSpec) -> u32 {
            self.outputs
                .iter()
                .filter(|(held, _)| *held == item)
                .map(|(_, count)| *count)
                .sum()
        }
    }

    impl Ports for Bench {
        fn count(&self, item: &ItemSpec) -> u32 {
            self.inputs
                .iter()
                .filter(|(held, _)| held == item)
                .map(|(_, count)| *count)
                .sum()
        }

        fn take(&mut self, item: &ItemSpec, amount: u32) -> u32 {
            let mut left = amount;
            let mut taken = 0;
            self.inputs.retain_mut(|(held, count)| {
                if left == 0 || held != item {
                    return true;
                }
                let moved = (*count).min(left);
                *count -= moved;
                left -= moved;
                taken += moved;
                *count > 0
            });
            taken
        }

        fn room(&self, item: &ItemSpec, amount: u32) -> u32 {
            let mut room = 0;
            for (held, count) in &self.outputs {
                room += if held == item {
                    STACK_SIZE.saturating_sub(*count)
                } else {
                    0
                };
            }
            room += STACK_SIZE.saturating_sub(0) * (OUTPUT_SLOTS - self.outputs.len()) as u32;
            room.min(amount)
        }

        fn put(&mut self, item: &ItemSpec, amount: u32) -> u32 {
            let mut left = amount;
            for (held, count) in &mut self.outputs {
                if left == 0 {
                    break;
                }
                if held != item {
                    continue;
                }
                let fits = STACK_SIZE.saturating_sub(*count).min(left);
                *count += fits;
                left -= fits;
            }
            while left > 0 && self.outputs.len() < OUTPUT_SLOTS {
                let fits = STACK_SIZE.min(left);
                self.outputs.push((*item, fits));
                left -= fits;
            }
            left
        }

        fn fluid(&self, tank: usize, fluid: &str) -> i32 {
            match self.tanks.get(tank) {
                Some((Some(held), amount)) if held == fluid => *amount,
                _ => 0,
            }
        }

        fn take_fluid(&mut self, tank: usize, fluid: &str, amount: i32) -> i32 {
            let Some((held, current)) = self.tanks.get_mut(tank) else {
                return 0;
            };
            if held.as_deref() != Some(fluid) {
                return 0;
            }
            let taken = (*current).min(amount);
            *current -= taken;
            if *current == 0 {
                *held = None;
            }
            taken
        }

        fn fluid_room(&self, tank: usize, fluid: &str, amount: i32) -> i32 {
            match self.tanks.get(tank) {
                Some((Some(held), _)) if held != fluid => 0,
                Some((_, current)) => (TANK_CAPACITY_MB - *current).min(amount),
                None => 0,
            }
        }

        fn put_fluid(&mut self, tank: usize, fluid: &str, amount: i32) -> i32 {
            let Some((held, current)) = self.tanks.get_mut(tank) else {
                return amount;
            };
            if let Some(other) = held
                && other != fluid
            {
                return amount;
            }
            let fits = (TANK_CAPACITY_MB - *current).min(amount);
            if fits > 0 {
                *current += fits;
                *held = Some(fluid.to_owned());
            }
            amount - fits
        }
    }

    /// How many ticks the machine takes to finish one run, the crafting tick included.
    fn ticks_to_finish(machine: &mut Canning, bench: &mut Bench) -> usize {
        for ticks in 1..=1_000 {
            if machine.tick(bench).crafted.is_some() {
                return ticks;
            }
        }
        panic!("no run finished in 1000 ticks");
    }

    /// A machine with a full buffer: 32,000 FE is 3,200 EU.
    fn charged() -> Canning {
        Canning {
            energy: CAPACITY_FE,
            ..Canning::default()
        }
    }

    /// Runs the machine until nothing is active and no recipe starts, at most `ticks` ticks;
    /// answers whether a run finished and which.
    fn run_to_completion(
        machine: &mut Canning,
        bench: &mut Bench,
        ticks: usize,
    ) -> Option<&'static str> {
        let mut crafted = None;
        for _ in 0..ticks {
            let tick = machine.tick(bench);
            if let Some(id) = tick.crafted {
                crafted = Some(id);
            }
        }
        crafted
    }

    #[test]
    fn the_table_holds_the_jars_two_water_recipes() {
        assert_eq!(
            RECIPES.len(),
            2,
            "the jar's canning machine has two water recipes"
        );
        let fill =
            recipe("extended_industrialization:canning_machine/filling/minecraft/water_bottle")
                .expect("the filling recipe");
        assert_eq!((fill.eu, fill.duration), (2, 100));
        assert_eq!(fill.item_inputs.len(), 1);
        assert_eq!(
            fill.item_inputs[0],
            ItemInput {
                item: ItemSpec::plain(GLASS_BOTTLE),
                amount: 1
            }
        );
        assert_eq!(
            fill.fluid_inputs[0],
            FluidInput {
                fluid: WATER,
                amount: 350
            }
        );
        assert_eq!(
            fill.item_outputs[0],
            ItemOutput {
                item: ItemSpec::potion(WATER_POTION),
                amount: 1
            }
        );
        assert!(fill.fluid_outputs.is_empty());

        let empty =
            recipe("extended_industrialization:canning_machine/emptying/minecraft/water_bottle")
                .expect("the emptying recipe");
        assert_eq!((empty.eu, empty.duration), (2, 100));
        assert_eq!(
            empty.item_inputs[0],
            ItemInput {
                item: ItemSpec::potion(WATER_POTION),
                amount: 1
            }
        );
        assert!(empty.fluid_inputs.is_empty());
        assert_eq!(
            empty.item_outputs[0],
            ItemOutput {
                item: ItemSpec::plain(GLASS_BOTTLE),
                amount: 1
            }
        );
        assert_eq!(
            empty.fluid_outputs[0],
            FluidOutput {
                fluid: WATER,
                amount: 350
            }
        );
    }

    #[test]
    fn filling_takes_the_bottle_and_350_mb_and_gives_a_water_bottle() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 1_000);
        let crafted = run_to_completion(&mut machine, &mut bench, 40);
        assert_eq!(
            crafted,
            Some("extended_industrialization:canning_machine/filling/minecraft/water_bottle")
        );
        assert_eq!(bench.output_count(ItemSpec::potion(WATER_POTION)), 1);
        assert_eq!(
            bench.count(&ItemSpec::plain(GLASS_BOTTLE)),
            0,
            "the one bottle is used"
        );
        assert_eq!(bench.fluid(INPUT_TANK, WATER), 650, "350 mB spent");
        assert_eq!(machine.status().progress_permille, 0, "the run is over");
    }

    #[test]
    fn emptying_gives_350_mb_and_a_glass_bottle() {
        let mut machine = charged();
        let mut bench = Bench::new().with_input(ItemSpec::potion(WATER_POTION), 1);
        let crafted = run_to_completion(&mut machine, &mut bench, 200);
        assert_eq!(
            crafted,
            Some("extended_industrialization:canning_machine/emptying/minecraft/water_bottle")
        );
        assert_eq!(bench.output_count(ItemSpec::plain(GLASS_BOTTLE)), 1);
        assert_eq!(bench.count(&ItemSpec::potion(WATER_POTION)), 0);
        assert_eq!(bench.fluid(OUTPUT_TANK, WATER), 350);
    }

    #[test]
    fn a_plain_or_other_potion_is_not_a_water_bottle() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(POTION), 1)
            .with_input(ItemSpec::potion("minecraft:awkward"), 1);
        assert_eq!(run_to_completion(&mut machine, &mut bench, 40), None);
        assert_eq!(bench.fluid(OUTPUT_TANK, WATER), 0);
        assert_eq!(bench.output_count(ItemSpec::plain(GLASS_BOTTLE)), 0);
    }

    #[test]
    fn a_water_bottle_is_not_a_glass_bottle() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::potion(WATER_POTION), 1)
            .with_fluid(INPUT_TANK, WATER, 1_000);
        // The emptying recipe needs the output tank, which has room; it must not fill the
        // bottle it was given. The filling recipe must refuse a water bottle as its input.
        run_to_completion(&mut machine, &mut bench, 200);
        assert_eq!(bench.output_count(ItemSpec::potion(WATER_POTION)), 0);
        assert_eq!(bench.fluid(INPUT_TANK, WATER), 1_000, "nothing was filled");
    }

    #[test]
    fn the_filling_recipe_needs_water_in_the_tank() {
        let mut machine = charged();
        let mut bench = Bench::new().with_input(ItemSpec::plain(GLASS_BOTTLE), 1);
        assert_eq!(run_to_completion(&mut machine, &mut bench, 40), None);
        assert_eq!(
            bench.count(&ItemSpec::plain(GLASS_BOTTLE)),
            1,
            "the bottle stays"
        );
        assert_eq!(bench.output_count(ItemSpec::potion(WATER_POTION)), 0);
    }

    #[test]
    fn the_filling_recipe_needs_a_bottle() {
        let mut machine = charged();
        let mut bench = Bench::new().with_fluid(INPUT_TANK, WATER, 1_000);
        assert_eq!(run_to_completion(&mut machine, &mut bench, 40), None);
        assert_eq!(bench.fluid(INPUT_TANK, WATER), 1_000, "the water stays");
    }

    #[test]
    fn a_run_takes_its_inputs_at_the_start() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 350);
        let first = machine.tick(&mut bench);
        assert!(first.active, "the machine started");
        assert_eq!(
            bench.count(&ItemSpec::plain(GLASS_BOTTLE)),
            0,
            "the bottle is taken"
        );
        assert_eq!(bench.fluid(INPUT_TANK, WATER), 0, "the water is taken");
        assert!(machine.status().used_eu > 0, "the run is under way");
    }

    #[test]
    fn a_full_output_tank_refuses_the_emptying_recipe() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::potion(WATER_POTION), 1)
            .with_fluid(OUTPUT_TANK, WATER, TANK_CAPACITY_MB);
        assert_eq!(run_to_completion(&mut machine, &mut bench, 40), None);
        assert_eq!(machine.status().active, None, "no run started");
        assert_eq!(
            bench.count(&ItemSpec::potion(WATER_POTION)),
            1,
            "the bottle stays"
        );
    }

    #[test]
    fn full_output_slots_refuse_the_filling_recipe() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 1_000)
            .with_output_full(ItemSpec::plain("minecraft:stone"), 64);
        assert_eq!(run_to_completion(&mut machine, &mut bench, 40), None);
        assert_eq!(
            bench.count(&ItemSpec::plain(GLASS_BOTTLE)),
            1,
            "the bottle stays"
        );
    }

    #[test]
    fn a_water_tank_is_one_fluid_at_a_time() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, "minecraft:lava", 1_000);
        // The input tank holds lava, so the filling recipe, which needs water, does not start.
        assert_eq!(run_to_completion(&mut machine, &mut bench, 40), None);
        assert_eq!(bench.count(&ItemSpec::plain(GLASS_BOTTLE)), 1);
        assert_eq!(
            bench.fluid(INPUT_TANK, "minecraft:lava"),
            1_000,
            "the lava stays"
        );
    }

    #[test]
    fn a_200_eu_recipe_takes_25_ticks_at_the_base_rate() {
        let recipe =
            recipe("extended_industrialization:canning_machine/filling/minecraft/water_bottle")
                .expect("the filling recipe");
        assert_eq!(recipe.total_eu(), 200);
        assert_eq!(recipe_max_eu(recipe.eu, 200, 0), 8);
        assert_eq!(max_efficiency_ticks(recipe), 72, "8 + 72 * 200 / 600 = 32");
        assert_eq!(recipe_max_eu(recipe.eu, 200, 72), 32);
        assert_eq!(
            recipe_max_eu(recipe.eu, 200, 10_000),
            32,
            "never above the tier's cap"
        );

        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 350);
        let ticks = ticks_to_finish(&mut machine, &mut bench);
        assert_eq!(ticks, 25, "200 EU at 8 EU a tick");
    }

    #[test]
    fn the_overclocked_run_takes_fewer_ticks_and_the_same_energy() {
        let mut machine = charged();
        machine.efficiency = 72;
        machine.max_efficiency = 72;
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 350);
        let before = machine.energy;
        let ticks = ticks_to_finish(&mut machine, &mut bench);
        assert_eq!(ticks, 7, "200 EU at 32 EU a tick, rounded up");
        assert_eq!(before - machine.energy, 200 * FE_PER_EU, "the same 200 EU");
        assert_eq!(
            machine.efficiency, 72,
            "a finished run stays at the maximum"
        );
    }

    #[test]
    fn a_warm_machine_stays_on_its_recipe() {
        let mut machine = charged();
        machine.efficiency = 1;
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_input(ItemSpec::potion(WATER_POTION), 1)
            .with_fluid(INPUT_TANK, WATER, 1_000);
        machine.tick(&mut bench);
        assert_eq!(
            machine.active,
            Some("extended_industrialization:canning_machine/filling/minecraft/water_bottle"),
            "the bottle recipe is taken first"
        );
        // A water bottle is in the other slot, which the emptying recipe would take; a warm
        // machine does not switch to it.
        assert_eq!(bench.count(&ItemSpec::potion(WATER_POTION)), 1);
    }

    #[test]
    fn no_energy_means_no_run() {
        let mut machine = Canning::default();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 1_000);
        let tick = machine.tick(&mut bench);
        assert!(!tick.active);
        assert_eq!(bench.count(&ItemSpec::plain(GLASS_BOTTLE)), 1);
    }

    #[test]
    fn one_eu_is_enough_to_start() {
        let mut machine = Canning {
            energy: FE_PER_EU,
            ..Canning::default()
        };
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 350);
        let tick = machine.tick(&mut bench);
        assert!(tick.active);
        assert_eq!(tick.energy_used_eu, 1, "one EU in the buffer buys one");
    }

    #[test]
    fn a_buffer_takes_no_more_than_it_holds() {
        let mut machine = Canning::default();
        assert_eq!(machine.insert_fe(CAPACITY_FE + 50), CAPACITY_FE);
        assert_eq!(machine.energy, CAPACITY_FE);
        assert_eq!(machine.insert_fe(1), 0);
        assert_eq!(machine.insert_fe(-5), 0);
    }

    #[test]
    fn putting_nothing_into_an_empty_tank_leaves_it_empty() {
        let mut bench = Bench::new();
        assert_eq!(bench.put_fluid(OUTPUT_TANK, WATER, 0), 0);
        assert_eq!(
            bench.tanks[OUTPUT_TANK].0, None,
            "an empty tank keeps no fluid label when nothing was put in"
        );
        assert_eq!(bench.fluid(OUTPUT_TANK, WATER), 0);
    }

    #[test]
    fn a_full_tank_takes_nothing_more() {
        let mut bench = Bench::new().with_fluid(OUTPUT_TANK, WATER, TANK_CAPACITY_MB);
        assert_eq!(
            bench.put_fluid(OUTPUT_TANK, WATER, 350),
            350,
            "all of it is refused"
        );
        assert_eq!(bench.fluid(OUTPUT_TANK, WATER), TANK_CAPACITY_MB);
        assert_eq!(
            bench.fluid_room(OUTPUT_TANK, WATER, 350),
            0,
            "a full tank has no room"
        );
    }

    #[test]
    fn a_tank_of_another_fluid_takes_none_of_this_one() {
        let mut bench = Bench::new().with_fluid(OUTPUT_TANK, "minecraft:lava", 100);
        assert_eq!(bench.put_fluid(OUTPUT_TANK, WATER, 350), 350);
        assert_eq!(bench.fluid(OUTPUT_TANK, "minecraft:lava"), 100);
        assert_eq!(bench.fluid(OUTPUT_TANK, WATER), 0);
    }

    #[test]
    fn the_saved_state_round_trips() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 350);
        for _ in 0..3 {
            machine.tick(&mut bench);
        }
        let saved = machine.saved();
        assert_eq!(Canning::from_saved(&saved), machine);
        assert_eq!(
            saved.active,
            Some("extended_industrialization:canning_machine/filling/minecraft/water_bottle")
        );
        assert!(saved.used_eu > 0);
    }

    #[test]
    fn a_lost_recipe_resets_the_run() {
        let saved = Saved {
            energy: 1_000,
            used_eu: 50,
            recipe_energy: 200,
            recipe_max_eu: 8,
            efficiency: 3,
            max_efficiency: 72,
            active: Some("extended_industrialization:canning_machine/removed"),
        };
        let machine = Canning::from_saved(&saved);
        assert_eq!(machine.used_eu, 0);
        assert_eq!(machine.recipe_energy, 0);
        assert_eq!(machine.active, None);
        assert_eq!(machine.energy, 1_000, "the buffer is kept");
        assert_eq!(machine.efficiency, 3);
    }

    #[test]
    fn the_status_reports_progress_in_thousandths() {
        let mut machine = charged();
        let mut bench = Bench::new()
            .with_input(ItemSpec::plain(GLASS_BOTTLE), 1)
            .with_fluid(INPUT_TANK, WATER, 350);
        machine.tick(&mut bench);
        machine.tick(&mut bench);
        let status = machine.status();
        assert_eq!(status.used_eu, 16);
        assert_eq!(status.recipe_energy, 200);
        assert_eq!(status.progress_permille, 80);
        assert_eq!(
            status.active,
            Some("extended_industrialization:canning_machine/filling/minecraft/water_bottle")
        );
    }

    // -----------------------------------------------------------------------
    // The solar panels (slice 2)
    // -----------------------------------------------------------------------

    /// The jar's LV cell (`EIItems.java:105`): 32 EU a tick, 12,000 ticks, no floor.
    fn lv_cell() -> CellSpec {
        CellSpec {
            tier: PanelTier::Lv,
            eu_per_tick: 32,
            lifetime_ticks: 12_000,
            minimum_efficiency: 0.0,
        }
    }

    /// The jar's MV cell (`EIItems.java:106`).
    fn mv_cell() -> CellSpec {
        CellSpec {
            tier: PanelTier::Mv,
            eu_per_tick: 128,
            lifetime_ticks: 12_000,
            minimum_efficiency: 0.0,
        }
    }

    /// Noon: the sun at full efficiency, no cloud.
    fn noon() -> Sun {
        Sun::at(6_000)
    }

    #[test]
    fn the_three_panels_are_the_jars_tiers_and_the_cell_sets_their_buffer() {
        assert_eq!(PANELS.len(), 3, "the jar registers LV, MV and HV");
        let lv = panel("extended_industrialization:lv_solar_panel").expect("the LV panel");
        assert_eq!(lv.tier, PanelTier::Lv);
        assert_eq!(lv.tier.capacity_eu(), 3_200, "tier.getEu() * 100");
        assert_eq!(
            lv.tier.capacity_fe(),
            32_000,
            "the same buffer as the canning machine"
        );
        assert_eq!(PanelTier::Mv.capacity_fe(), 128_000);
        assert_eq!(PanelTier::Hv.capacity_fe(), 512_000);
        assert_eq!(
            panel("extended_industrialization:mv_solar_panel").map(|p| p.tier),
            Some(PanelTier::Mv)
        );
        assert_eq!(
            panel("extended_industrialization:hv_solar_panel").map(|p| p.tier),
            Some(PanelTier::Hv)
        );
        assert!(panel("extended_industrialization:electric_canning_machine").is_none());
        assert!(panel("extended_industrialization:lv_solar_boiler").is_none());
        assert_eq!(PanelTier::from_id("hv"), Some(PanelTier::Hv));
        assert_eq!(PanelTier::from_id("ev"), None);
    }

    #[test]
    fn the_sun_is_up_from_zero_to_twelve_thousand_ticks() {
        assert_eq!(solar_time_of_day(6_000), 6_000);
        assert_eq!(solar_time_of_day(30_000), 6_000, "the clock wraps at a day");
        assert!(Sun::at(0).is_solar_time());
        assert!(Sun::at(12_000).is_solar_time());
        assert!(!Sun::at(12_001).is_solar_time());
        assert!(!Sun::at(18_000).is_solar_time(), "midnight");
    }

    #[test]
    fn the_middle_of_the_day_is_full_efficiency_and_the_edges_fall_to_nothing() {
        assert_eq!(Sun::at(1_500).efficiency(), 1.0);
        assert_eq!(Sun::at(6_000).efficiency(), 1.0);
        assert_eq!(Sun::at(10_500).efficiency(), 1.0);
        assert_eq!(
            Sun::at(12_000).efficiency(),
            0.0,
            "(12000, 0) is on the curve"
        );
        assert_eq!(Sun::at(0).efficiency(), 0.0, "(0, 0) is on the curve");
        // (750, 0.5357…): -(750²)/15750000 + 2*750/2625.
        let dawn = Sun::at(750).efficiency();
        assert!(
            (dawn - 0.535_714).abs() < 1e-5,
            "the dawn parabola gave {dawn}"
        );
        let dusk = Sun::at(11_250).efficiency();
        assert!(
            (dusk - 0.535_714).abs() < 1e-5,
            "the dusk parabola gave {dusk}"
        );
        assert_eq!(Sun::at(18_000).efficiency(), 0.0, "no sun at night");
    }

    #[test]
    fn a_covered_sky_rain_and_thunder_all_stop_the_sun() {
        assert_eq!(noon().efficiency(), 1.0);
        assert!(
            !noon().blocked().can_operate(),
            "canSeeSky above the panel is what makes it a solar panel"
        );
        assert_eq!(noon().blocked().efficiency(), 0.0);
        assert_eq!(noon().weather(Weather::Raining).efficiency(), 0.0);
        assert_eq!(noon().weather(Weather::Thundering).efficiency(), 0.0);
        assert!(
            noon().weather(Weather::Raining).is_solar_time(),
            "it is still day"
        );
    }

    #[test]
    fn the_rate_is_the_cells_eu_a_tick_times_the_light() {
        let cell = lv_cell();
        assert_eq!(
            Panel::rate_fe(&cell, noon().efficiency(), Water::None),
            320,
            "32 EU a tick at full sun, in FE"
        );
        assert_eq!(
            Panel::rate_fe(&cell, Sun::at(750).efficiency(), Water::None),
            170,
            "32 * 0.5357 truncated to 17 EU"
        );
        assert_eq!(
            Panel::rate_fe(&cell, noon().efficiency(), Water::Distilled),
            480,
            "1.5x with distilled water"
        );
        assert_eq!(
            Panel::rate_fe(&mv_cell(), noon().efficiency(), Water::None),
            1_280
        );
        assert_eq!(
            Panel::rate_fe(
                &CellSpec {
                    tier: PanelTier::Hv,
                    eu_per_tick: 512,
                    lifetime_ticks: 12_000,
                    minimum_efficiency: 0.0,
                },
                noon().efficiency(),
                Water::None
            ),
            5_120
        );
        assert_eq!(
            Panel::rate_fe(&cell, 0.0, Water::None),
            0,
            "no light, no FE"
        );
    }

    #[test]
    fn a_panel_generates_at_its_cells_rate_and_fills_its_buffer() {
        let mut panel = Panel::default();
        let tick = panel.tick(
            Some(CellInSlot::fresh(lv_cell())),
            noon(),
            Water::None,
            PanelTier::Lv,
            0,
        );
        assert!(tick.used, "the cell is the panel's tier");
        assert_eq!(tick.produced_fe, 320);
        assert_eq!(tick.inserted_fe, 320);
        assert_eq!(panel.energy, 320);
        assert_eq!(
            tick.worn_ticks,
            Some(1),
            "one tick of sunshine is one tick of wear"
        );
        assert!(!tick.broke);
        assert_eq!(tick.phase, 1);

        // The buffer stops at the tier's capacity, and reports only what fitted.
        panel.energy = PanelTier::Lv.capacity_fe() - 100;
        let tick = panel.tick(
            Some(CellInSlot::fresh(lv_cell())),
            noon(),
            Water::None,
            PanelTier::Lv,
            1,
        );
        assert_eq!(tick.produced_fe, 320);
        assert_eq!(tick.inserted_fe, 100);
        assert_eq!(panel.energy, PanelTier::Lv.capacity_fe());
    }

    #[test]
    fn night_and_a_covered_sky_give_nothing_and_do_not_wear_the_cell() {
        for sun in [
            Sun::at(18_000),
            noon().blocked(),
            noon().weather(Weather::Raining),
        ] {
            let mut panel = Panel::default();
            let tick = panel.tick(
                Some(CellInSlot::fresh(lv_cell())),
                sun,
                Water::None,
                PanelTier::Lv,
                5,
            );
            assert_eq!(tick.produced_fe, 0, "no sun at {sun:?}");
            assert!(!tick.used, "the cell is not used in the dark");
            assert_eq!(tick.worn_ticks, None, "no sunshine, no wear");
            assert_eq!(
                tick.phase, 5,
                "the phase only advances while the panel runs"
            );
            assert_eq!(panel.energy, 0);
        }
    }

    #[test]
    fn a_cell_of_another_tier_is_not_used() {
        let mut panel = Panel::default();
        let tick = panel.tick(
            Some(CellInSlot::fresh(mv_cell())),
            noon(),
            Water::None,
            PanelTier::Lv,
            0,
        );
        assert!(!tick.used, "an MV cell in an LV panel");
        assert_eq!(tick.produced_fe, 0);
        assert_eq!(tick.worn_ticks, None, "an unused cell does not wear");
        assert_eq!(panel.energy, 0);
        assert_eq!(tick.phase, 1, "the panel still ran");
    }

    #[test]
    fn a_panel_with_no_cell_makes_nothing() {
        let mut panel = Panel::default();
        let tick = panel.tick(None, noon(), Water::None, PanelTier::Lv, 0);
        assert!(!tick.used);
        assert_eq!(tick.produced_fe, 0);
        assert_eq!(panel.energy, 0);
        assert_eq!(
            tick.phase, 1,
            "upstream advances the phase before it reads the slot"
        );
    }

    #[test]
    fn distilled_water_raises_the_rate_and_halves_the_wear() {
        let mut panel = Panel::default();
        let fresh = CellInSlot::fresh(lv_cell());
        // Without water: wear on every tick.
        assert_eq!(
            panel
                .tick(Some(fresh), noon(), Water::None, PanelTier::Lv, 0)
                .worn_ticks,
            Some(1)
        );
        assert_eq!(
            panel
                .tick(Some(fresh), noon(), Water::None, PanelTier::Lv, 1)
                .worn_ticks,
            Some(1)
        );
        // With distilled water: only on the even phase, and at 1.5x the rate.
        let odd = panel.tick(Some(fresh), noon(), Water::Distilled, PanelTier::Lv, 0);
        assert_eq!(odd.worn_ticks, None, "phase 1 does not wear a watered cell");
        assert_eq!(odd.produced_fe, 480);
        let even = panel.tick(Some(fresh), noon(), Water::Distilled, PanelTier::Lv, 1);
        assert_eq!(even.worn_ticks, Some(1), "phase 2 wears it");
    }

    #[test]
    fn a_cell_breaks_when_its_lifetime_is_spent() {
        let short = CellSpec {
            lifetime_ticks: 2,
            ..lv_cell()
        };
        let mut panel = Panel::default();
        let first = panel.tick(
            Some(CellInSlot::fresh(short)),
            noon(),
            Water::None,
            PanelTier::Lv,
            0,
        );
        assert_eq!(first.worn_ticks, Some(1));
        assert!(!first.broke);
        let second = panel.tick(
            Some(CellInSlot {
                spec: short,
                solar_ticks: 1,
            }),
            noon(),
            Water::None,
            PanelTier::Lv,
            1,
        );
        assert!(
            second.broke,
            "the second tick spends the second of two ticks"
        );
        assert_eq!(second.worn_ticks, None);
        assert!(second.used, "it still generated on the tick it broke");
    }

    #[test]
    fn a_cell_that_lasts_forever_never_wears() {
        let forever = CellSpec {
            lifetime_ticks: 0,
            ..lv_cell()
        };
        assert!(forever.lasts_forever());
        let mut panel = Panel::default();
        for phase in 0..5 {
            let tick = panel.tick(
                Some(CellInSlot::fresh(forever)),
                noon(),
                Water::None,
                PanelTier::Lv,
                phase,
            );
            assert_eq!(tick.worn_ticks, None);
            assert!(!tick.broke);
        }
        assert_eq!(panel.energy, 320 * 5);
    }

    #[test]
    fn the_hv_panel_holds_five_hundred_and_twelve_thousand_fe() {
        let mut panel = Panel::from_energy(PanelTier::Hv.capacity_fe() + 1, PanelTier::Hv);
        assert_eq!(panel.energy, PanelTier::Hv.capacity_fe());
        assert_eq!(panel.insert_fe(1, PanelTier::Hv), 0);
        panel.energy = 0;
        assert_eq!(panel.insert_fe(-5, PanelTier::Hv), 0);
        assert_eq!(Panel::from_energy(-1, PanelTier::Lv).energy, 0);
    }

    #[test]
    fn the_readout_says_what_the_panel_makes_now() {
        let panel = Panel { energy: 12_800 };
        let status = panel.status(
            Some(CellInSlot {
                spec: lv_cell(),
                solar_ticks: 40,
            }),
            noon(),
            Water::None,
            PanelTier::Lv,
        );
        assert_eq!(status.energy, 12_800);
        assert_eq!(status.capacity_fe, 32_000);
        assert_eq!(status.eu, 1_280);
        assert_eq!(status.rate_fe, 320);
        assert_eq!(status.efficiency_permille, 1_000);
        assert!(status.cell_matches);
        assert_eq!(status.cell.map(|cell| cell.remaining()), Some(11_960));
        assert_eq!(status.sun.time(), 6_000);

        let mismatched = panel.status(
            Some(CellInSlot::fresh(mv_cell())),
            noon(),
            Water::None,
            PanelTier::Lv,
        );
        assert!(!mismatched.cell_matches);
        assert_eq!(mismatched.rate_fe, 0, "the panel would not use this cell");
    }

    #[test]
    fn only_the_three_panel_ids_are_panels() {
        for tier in PanelTier::ALL {
            let id = format!("extended_industrialization:{}_solar_panel", tier.id());
            assert!(panel(&id).is_some(), "{id}");
        }
        assert!(
            panel(MACHINE_ID).is_none(),
            "the canning machine is no panel"
        );
        assert!(
            !Canning::is_machine("extended_industrialization:hv_solar_panel"),
            "a panel is no canning machine"
        );
    }

    /// A boiler's two tanks without the game: the input holds water, the output steam.
    #[derive(Debug)]
    struct SteamBench {
        water: Water,
        water_mb: i32,
        steam: i32,
        capacity: i32,
    }

    impl SteamBench {
        /// A bronze boiler's tanks with one bucket of plain water and nothing made yet.
        fn with_water() -> Self {
            Self {
                water: Water::Plain,
                water_mb: 1_000,
                steam: 0,
                capacity: BoilerTier::Bronze.tank_capacity_mb(),
            }
        }

        /// The same bench for another tier, its tanks at that tier's size.
        fn for_tier(tier: BoilerTier) -> Self {
            Self {
                capacity: tier.tank_capacity_mb(),
                ..Self::with_water()
            }
        }
    }

    impl BoilerPorts for SteamBench {
        fn water(&self) -> Water {
            self.water
        }

        fn water_amount(&self) -> i32 {
            self.water_mb
        }

        fn take_water(&mut self, amount: i32) -> i32 {
            let taken = self.water_mb.clamp(0, amount.max(0));
            self.water_mb -= taken;
            if self.water_mb == 0 {
                self.water = Water::None;
            }
            taken
        }

        fn steam(&self) -> i32 {
            self.steam
        }

        fn steam_room(&self) -> i32 {
            (self.capacity - self.steam).max(0)
        }

        fn put_steam(&mut self, amount: i32) -> i32 {
            let fits = self.steam_room().min(amount.max(0));
            self.steam += fits;
            fits
        }
    }

    #[test]
    fn a_bronze_boiler_makes_four_millibuckets_of_steam_a_tick_at_noon() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Bronze);
        assert_eq!(tick.produced_mb, 4);
        assert_eq!(tick.inserted_mb, 4);
        assert_eq!(bench.steam, 4);
        assert_eq!(tick.water_used_mb, 1, "the first steam costs one water");
        assert_eq!(bench.water_mb, 999);
        assert!(tick.active);
    }

    #[test]
    fn a_steel_boiler_makes_eight_millibuckets_of_steam_a_tick_at_noon() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::for_tier(BoilerTier::Steel);
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Steel);
        assert_eq!(tick.produced_mb, 8);
        assert_eq!(tick.inserted_mb, 8);
        assert_eq!(bench.steam, 8);
        assert_eq!(tick.water_used_mb, 1);
    }

    #[test]
    fn one_millibucket_of_water_is_sixteen_of_steam() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        let mut used = Vec::new();
        for _ in 0..5 {
            used.push(
                boiler
                    .tick(&mut bench, noon(), BoilerTier::Bronze)
                    .water_used_mb,
            );
        }
        assert_eq!(used, vec![1, 0, 0, 0, 1], "16 mB of steam per water");
        assert_eq!(bench.water_mb, 998);
        assert_eq!(bench.steam, 20);
        assert_eq!(boiler.steam_buffer, 12, "20 made from 32 mB earned");
    }

    #[test]
    fn a_full_steam_tank_stops_the_steam_but_not_the_calcification() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        bench.steam = bench.capacity;
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Bronze);
        assert_eq!(
            tick.produced_mb, 4,
            "the rate is the machine's, tank or no tank"
        );
        assert_eq!(tick.inserted_mb, 0, "a full tank takes no steam");
        assert_eq!(tick.water_used_mb, 0, "no water is spent on steam lost");
        assert!(tick.active, "upstream reports active while it has water");
        assert!(tick.calcified, "plain water calcifies even at a full tank");
        assert_eq!(boiler.calcification_ticks, 1);
    }

    #[test]
    fn a_covered_sky_makes_no_steam_and_no_calcification() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        let tick = boiler.tick(&mut bench, noon().blocked(), BoilerTier::Bronze);
        assert_eq!(tick.produced_mb, 0);
        assert_eq!(bench.steam, 0);
        assert_eq!(bench.water_mb, 1_000, "no water is spent in the dark");
        assert!(!tick.active);
        assert_eq!(boiler.calcification_ticks, 0);
    }

    #[test]
    fn no_water_makes_no_steam() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        bench.water = Water::None;
        bench.water_mb = 0;
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Bronze);
        assert_eq!(tick.produced_mb, 0);
        assert_eq!(bench.steam, 0);
        assert!(!tick.active);
        assert_eq!(boiler.calcification_ticks, 0);
    }

    #[test]
    fn distilled_water_does_not_calcify_the_boiler() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        bench.water = Water::Distilled;
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Bronze);
        assert_eq!(tick.produced_mb, 4);
        assert_eq!(tick.water_used_mb, 1);
        assert!(!tick.calcified);
        assert_eq!(boiler.calcification_ticks, 0);
    }

    #[test]
    fn the_calcification_curve_starts_after_three_hours_and_floors_at_a_third() {
        assert_eq!(
            Calcification::from_ticks(CALCIFICATION_START_TICKS).efficiency(),
            1.0
        );
        let half =
            Calcification::from_ticks(CALCIFICATION_START_TICKS + CALCIFICATION_DURATION / 2);
        assert!((half.ratio() - 0.5).abs() < 0.001, "{}", half.ratio());
        assert!(
            (half.efficiency() - 0.665).abs() < 0.001,
            "{}",
            half.efficiency()
        );
        let spent =
            Calcification::from_ticks(CALCIFICATION_START_TICKS + CALCIFICATION_DURATION + 1);
        assert_eq!(spent.ratio(), 1.0);
        assert!((spent.efficiency() - MINIMUM_EFFICIENCY).abs() < 0.001);
        assert_eq!(
            spent.ticks(),
            CALCIFICATION_START_TICKS + CALCIFICATION_DURATION
        );
    }

    #[test]
    fn plain_water_advances_calcification_one_tick_at_a_time() {
        let mut calcification = Calcification::default();
        for _ in 0..3 {
            calcification.advance();
        }
        assert_eq!(calcification.ticks(), 3);
        // Reaching the end caps the count rather than running past it.
        let mut spent =
            Calcification::from_ticks(CALCIFICATION_START_TICKS + CALCIFICATION_DURATION);
        spent.advance();
        assert_eq!(
            spent.ticks(),
            CALCIFICATION_START_TICKS + CALCIFICATION_DURATION
        );
    }

    #[test]
    fn an_axe_resets_the_calcification() {
        let mut boiler = Boiler::from_saved(CALCIFICATION_START_TICKS + 40_000, 0);
        assert!(boiler.calcification().efficiency() < 1.0);
        boiler.reset_calcification();
        assert_eq!(boiler.calcification_ticks, 0);
        assert_eq!(boiler.calcification().efficiency(), 1.0);
    }

    #[test]
    fn a_calcified_boiler_makes_less_steam() {
        let mut boiler =
            Boiler::from_saved(CALCIFICATION_START_TICKS + CALCIFICATION_DURATION / 2, 0);
        let mut bench = SteamBench::with_water();
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Bronze);
        assert_eq!(tick.produced_mb, 2, "4 * 0.665 truncates to 2");
        assert_eq!(boiler.rate_mb(noon(), BoilerTier::Bronze), 2);
    }

    #[test]
    fn dawn_makes_less_than_noon() {
        let boiler = Boiler::new();
        // `Sun::at(750)`: the parabola gives about 0.536 of full efficiency, and 4 * that floors to 2.
        assert_eq!(boiler.rate_mb(Sun::at(750), BoilerTier::Bronze), 2);
        assert_eq!(boiler.rate_mb(Sun::at(6_000), BoilerTier::Bronze), 4);
        assert_eq!(boiler.rate_mb(Sun::at(18_000), BoilerTier::Bronze), 0);
    }

    #[test]
    fn the_bronze_and_steel_tanks_are_eight_and_sixteen_buckets() {
        assert_eq!(BoilerTier::Bronze.tank_capacity_mb(), 8_000);
        assert_eq!(BoilerTier::Steel.tank_capacity_mb(), 16_000);
        assert_eq!(BoilerTier::Bronze.eu_per_tick(), 4);
        assert_eq!(BoilerTier::Steel.eu_per_tick(), 8);
    }

    #[test]
    fn a_saved_boiler_round_trips_and_clamps() {
        let saved = Boiler::from_saved(120, 11);
        assert_eq!((saved.calcification_ticks, saved.steam_buffer), (120, 11));
        let tampered = Boiler::from_saved(-5, -3);
        assert_eq!(
            (tampered.calcification_ticks, tampered.steam_buffer),
            (0, 0)
        );
        let over = Boiler::from_saved(i64::MAX, i64::MAX);
        assert_eq!(
            over.calcification_ticks,
            CALCIFICATION_START_TICKS + CALCIFICATION_DURATION
        );
    }

    #[test]
    fn only_the_two_boiler_ids_are_boilers() {
        for tier in BoilerTier::ALL {
            assert_eq!(
                boiler(tier.block_id()).map(|spec| spec.tier),
                Some(tier),
                "{}",
                tier.block_id()
            );
        }
        assert!(boiler(MACHINE_ID).is_none(), "the machine is no boiler");
        assert!(
            boiler("extended_industrialization:lv_solar_panel").is_none(),
            "a panel is no boiler"
        );
        assert_eq!(BOILERS.len(), 2);
    }

    #[test]
    fn the_readout_says_what_the_boiler_makes_now() {
        let mut boiler = Boiler::new();
        let mut bench = SteamBench::with_water();
        let tick = boiler.tick(&mut bench, noon(), BoilerTier::Bronze);
        assert_eq!(tick.produced_mb, 4);
        let status = boiler.status(
            noon(),
            Water::Plain,
            bench.water_mb,
            bench.steam,
            BoilerTier::Bronze,
        );
        assert_eq!(status.rate_mb, 4);
        assert_eq!(status.capacity_mb, 8_000);
        assert_eq!(status.steam_mb, 4);
        assert_eq!(status.water_mb, 999);
        assert_eq!(status.calcification.ratio(), 0.0);
        assert!(status.active);
        let dark = boiler.status(
            noon().blocked(),
            Water::Plain,
            bench.water_mb,
            bench.steam,
            BoilerTier::Bronze,
        );
        assert_eq!(dark.rate_mb, 0);
        assert!(!dark.active);
    }

    #[test]
    fn only_this_machines_block_entity_is_answered() {
        assert!(Canning::is_machine(MACHINE_ID));
        assert!(!Canning::is_machine(
            "modern_industrialization:electric_macerator"
        ));
        assert!(!Canning::is_machine(
            "extended_industrialization:electric_bending_machine"
        ));
    }
}
