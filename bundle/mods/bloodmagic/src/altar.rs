//! The Blood Altar's state and maths: BloodAltar (wayoftime.bloodmagic.altar.BloodAltar) field for field, with its
//! update, updateAltar, startCycle, checkTier, sacrificialDaggerCall, fillMainTank, fill/drain and
//! getAnalogSignalStrength. The world is behind `AltarWorld` (the item slot, the recipes, the structure, the soul
//! network, particles), so this file is the Java class's arithmetic and order of events, and unit-tested as such.
//!
//! Java's casts are kept: `(int)` of a float expression truncates toward zero (`as i32`), and the float maths is
//! done in `f32` where the Java is float and `f64` where it is double.

use crate::tiers::{Rune, Tier, Upgrades};
use crate::util::{get_b, get_f32, get_i, get_s, set_b, set_f32, set_i, set_s};
use mod_api::Compound;

/// FluidType.BUCKET_VOLUME.
pub const BUCKET: i32 = 1000;

/// A recipe the altar runs (RecipeBloodAltar's numbers).
#[derive(Clone, Debug, PartialEq)]
pub struct AltarRecipe {
    /// getMinimumTier: the tier's ordinal (0 for tier one).
    pub minimum_tier: i32,
    /// getSyphon: LP per item.
    pub syphon: i32,
    /// getConsumeRate: LP a tick.
    pub consume_rate: i32,
    /// getDrainRate: progress lost a tick without blood.
    pub drain_rate: i32,
    /// getOutput.
    pub output: Option<mod_api::ItemStack>,
}

/// What the altar holds in its slot, as startCycle and updateAltar look at it.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    Empty,
    /// An item with an altar recipe (BloodMagicRecipeRegistrar.getBloodAltar), and the stack's count.
    Recipe(AltarRecipe, i32),
    /// A blood orb: its fill rate and capacity (BloodOrb), and its binding's owner if bound.
    Orb { fill_rate: i32, capacity: i32, owner: Option<u128> },
    /// Anything else, and its count.
    Other(i32),
}

/// Particles updateAltar sends (ServerLevel.sendParticles at the altar's top centre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Puff {
    /// DustParticleOptions.REDSTONE, 1, spread 0.2 x 0.2: blood being drawn into an item.
    Crafting,
    /// ParticleTypes.LARGE_SMOKE, 1, spread 0.1: progress lost without blood.
    Smoke,
    /// DustParticleOptions.REDSTONE, 40, spread 0.3: a finished item.
    Done,
    /// ParticleTypes.WITCH, 1: blood going into an orb.
    Orb,
}

/// What the altar reaches in the world.
pub trait AltarWorld {
    /// The slot's contents, with the recipe or orb they are.
    fn held(&mut self) -> Held;
    /// AltarUtil.getTier and getUpgrades for the structure around the altar.
    fn structure(&mut self) -> (Tier, Upgrades);
    /// The recipe's output in the slot, `count` of it (copyStackWithSize(recipe.getOutput(), stackSize)).
    fn finish(&mut self, recipe: &AltarRecipe, count: i32);
    /// Whether the block below is a redstone lamp (RedstoneLampBlock).
    fn lamp_below(&mut self) -> bool;
    /// SoulNetwork.add for the orb's owner: how much went in, at most `maximum` in total.
    fn network_add(&mut self, owner: u128, amount: i32, maximum: i32) -> i32;
    /// LP in the owner's network (getAnalogSignalStrength's orb mode).
    fn network_essence(&mut self, owner: u128) -> i32;
    fn particles(&mut self, puff: Puff);
    /// World.sendBlockUpdated: the client's copy and comparators.
    fn block_updated(&mut self);
    /// `onNeighborChange` for the six neighbours (every 20 ticks).
    fn neighbors_changed(&mut self);
    /// TileAltar.setOutputState: the redstone signal the altar gives after a craft over a lamp.
    fn set_output(&mut self, on: bool);
    /// TileAltar.getOutputState.
    fn output(&mut self) -> bool;
}

/// BloodAltar's fields. `recipe` and the upgrades are not saved, as in Java.
#[derive(Clone, Debug, PartialEq)]
pub struct Altar {
    pub is_active: bool,
    pub fluid_output: i32,
    pub fluid_input: i32,
    pub internal_counter: i32,
    pub tier: Tier,
    pub upgrade: Option<Upgrades>,
    pub capacity: i32,
    pub fluid: i32,
    pub liquid_required: i32,
    pub can_be_filled: bool,
    pub consumption_rate: i32,
    pub drain_rate: i32,
    pub consumption_multiplier: f32,
    pub efficiency_multiplier: f32,
    pub sacrifice_efficiency_multiplier: f32,
    pub self_sacrifice_efficiency_multiplier: f32,
    pub capacity_multiplier: f32,
    pub orb_capacity_multiplier: f32,
    pub dislocation_multiplier: f32,
    pub acceleration_upgrades: i32,
    pub is_upgraded: bool,
    pub is_result_block: bool,
    pub buffer_capacity: i32,
    pub progress: i32,
    pub lockdown_duration: i32,
    pub demon_blood_duration: i32,
    pub total_charge: i32,
    pub charging_rate: i32,
    pub charging_frequency: i32,
    pub max_charge: i32,
    pub cooldown_after_crafting: i32,
    pub recipe: Option<AltarRecipe>,
    pub current_tier_displayed: Tier,
}

impl Default for Altar {
    /// A new altar: BloodAltar's field initialisers.
    fn default() -> Self {
        Altar {
            is_active: false,
            fluid_output: 0,
            fluid_input: 0,
            internal_counter: 0,
            tier: Tier::One,
            upgrade: None,
            capacity: BUCKET * 10,
            fluid: 0,
            liquid_required: 0,
            can_be_filled: false,
            consumption_rate: 0,
            drain_rate: 0,
            consumption_multiplier: 0.0,
            efficiency_multiplier: 0.0,
            sacrifice_efficiency_multiplier: 0.0,
            self_sacrifice_efficiency_multiplier: 0.0,
            capacity_multiplier: 1.0,
            orb_capacity_multiplier: 0.0,
            dislocation_multiplier: 0.0,
            acceleration_upgrades: 0,
            is_upgraded: false,
            is_result_block: false,
            buffer_capacity: BUCKET,
            progress: 0,
            lockdown_duration: 0,
            demon_blood_duration: 0,
            total_charge: 0,
            charging_rate: 0,
            charging_frequency: 0,
            max_charge: 0,
            cooldown_after_crafting: 60,
            recipe: None,
            current_tier_displayed: Tier::One,
        }
    }
}

impl Altar {
    /// readFromNBT. A compound that was never written (a new altar) keeps the defaults, as a new TileAltar does.
    pub fn read(tag: &Compound) -> Altar {
        let mut a = Altar::default();
        if tag.is_empty() {
            return a;
        }
        // FluidStack.loadFluidStackFromNBT: its `Amount` (always life essence).
        a.fluid = get_i(tag, "Amount");
        a.fluid_output = get_i(tag, "outputAmount");
        a.fluid_input = get_i(tag, "inputAmount");
        a.internal_counter = get_i(tag, "internalCounter");
        a.tier = Tier::from_name(&get_s(tag, "upgradeLevel"));
        a.is_active = get_b(tag, "isActive");
        a.liquid_required = get_i(tag, "liquidRequired");
        a.can_be_filled = get_b(tag, "fillable");
        a.is_upgraded = get_b(tag, "isUpgraded");
        a.consumption_rate = get_i(tag, "consumptionRate");
        a.drain_rate = get_i(tag, "drainRate");
        a.consumption_multiplier = get_f32(tag, "consumptionMultiplier");
        a.efficiency_multiplier = get_f32(tag, "efficiencyMultiplier");
        a.self_sacrifice_efficiency_multiplier = get_f32(tag, "selfSacrificeMultiplier");
        a.sacrifice_efficiency_multiplier = get_f32(tag, "sacrificeMultiplier");
        a.capacity_multiplier = get_f32(tag, "capacityMultiplier");
        a.orb_capacity_multiplier = get_f32(tag, "orbCapacityMultiplier");
        a.dislocation_multiplier = get_f32(tag, "dislocationMultiplier");
        a.capacity = get_i(tag, "capacity");
        a.buffer_capacity = get_i(tag, "bufferCapacity");
        a.progress = get_i(tag, "progress");
        a.is_result_block = get_b(tag, "isResultBlock");
        a.lockdown_duration = get_i(tag, "lockdownDuration");
        a.acceleration_upgrades = get_i(tag, "accelerationUpgrades");
        a.demon_blood_duration = get_i(tag, "demonBloodDuration");
        a.cooldown_after_crafting = get_i(tag, "cooldownAfterCrafting");
        a.charging_rate = get_i(tag, "chargeRate");
        a.charging_frequency = get_i(tag, "chargeFrequency");
        a.total_charge = get_i(tag, "totalCharge");
        a.max_charge = get_i(tag, "maxCharge");
        a.current_tier_displayed = Tier::from_name(&get_s(tag, "currentTierDisplayed"));
        a
    }

    /// writeToNBT.
    pub fn write(&self, tag: &mut Compound) {
        set_s(tag, "FluidName", "bloodmagic:life_essence_fluid");
        set_i(tag, "Amount", self.fluid);
        set_i(tag, "outputAmount", self.fluid_output);
        set_i(tag, "inputAmount", self.fluid_input);
        set_i(tag, "internalCounter", self.internal_counter);
        set_s(tag, "upgradeLevel", self.tier.name());
        set_b(tag, "isActive", self.is_active);
        set_i(tag, "liquidRequired", self.liquid_required);
        set_b(tag, "fillable", self.can_be_filled);
        set_b(tag, "isUpgraded", self.is_upgraded);
        set_i(tag, "consumptionRate", self.consumption_rate);
        set_i(tag, "drainRate", self.drain_rate);
        set_f32(tag, "consumptionMultiplier", self.consumption_multiplier);
        set_f32(tag, "efficiencyMultiplier", self.efficiency_multiplier);
        set_f32(tag, "sacrificeMultiplier", self.sacrifice_efficiency_multiplier);
        set_f32(tag, "selfSacrificeMultiplier", self.self_sacrifice_efficiency_multiplier);
        set_b(tag, "isResultBlock", self.is_result_block);
        set_f32(tag, "capacityMultiplier", self.capacity_multiplier);
        set_f32(tag, "orbCapacityMultiplier", self.orb_capacity_multiplier);
        set_f32(tag, "dislocationMultiplier", self.dislocation_multiplier);
        set_i(tag, "capacity", self.capacity);
        set_i(tag, "progress", self.progress);
        set_i(tag, "bufferCapacity", self.buffer_capacity);
        set_i(tag, "lockdownDuration", self.lockdown_duration);
        set_i(tag, "accelerationUpgrades", self.acceleration_upgrades);
        set_i(tag, "demonBloodDuration", self.demon_blood_duration);
        set_i(tag, "cooldownAfterCrafting", self.cooldown_after_crafting);
        set_i(tag, "chargeRate", self.charging_rate);
        set_i(tag, "chargeFrequency", self.charging_frequency);
        set_i(tag, "totalCharge", self.total_charge);
        set_i(tag, "maxCharge", self.max_charge);
        set_s(tag, "currentTierDisplayed", self.current_tier_displayed.name());
    }

    /// getChargingFrequency.
    pub fn charging_frequency(&self) -> i32 {
        if self.charging_frequency == 0 { 1 } else { self.charging_frequency }
    }

    /// startCycle.
    pub fn start_cycle(&mut self, world: &mut dyn AltarWorld) {
        world.block_updated();
        self.check_tier(world);
        if self.fluid <= 0 && self.total_charge <= 0 {
            return;
        }
        if !self.is_active {
            self.progress = 0;
        }
        match world.held() {
            Held::Recipe(recipe, _) => {
                if recipe.minimum_tier <= self.tier.ordinal() {
                    self.is_active = true;
                    self.liquid_required = recipe.syphon;
                    self.consumption_rate = recipe.consume_rate;
                    self.drain_rate = recipe.drain_rate;
                    self.recipe = Some(recipe);
                    self.can_be_filled = false;
                    return;
                }
            }
            Held::Orb { .. } => {
                self.is_active = true;
                self.can_be_filled = true;
                return;
            }
            Held::Empty | Held::Other(_) => {}
        }
        self.is_active = false;
    }

    /// update: one server tick.
    pub fn update(&mut self, world: &mut dyn AltarWorld) {
        self.internal_counter = self.internal_counter.wrapping_add(1);
        if self.lockdown_duration > 0 {
            self.lockdown_duration -= 1;
        }
        if self.internal_counter % 20 == 0 {
            world.neighbors_changed();
        }
        if self.internal_counter % (20 - self.acceleration_upgrades).max(1) == 0 {
            let syphon_max = (20.0f32 * self.dislocation_multiplier) as i32;
            let mut inputted = syphon_max.min(-self.fluid + self.capacity);
            inputted = self.fluid_input.min(inputted);
            self.fluid += inputted;
            self.fluid_input -= inputted;
            let mut outputted = syphon_max.min(self.buffer_capacity - self.fluid_output);
            outputted = self.fluid.min(outputted);
            self.fluid_output += outputted;
            self.fluid -= outputted;
            world.block_updated();
        }
        if self.internal_counter % self.charging_frequency() == 0 && !self.is_active {
            let mut charge = self.charging_rate.min(self.fluid);
            charge = charge.min(self.max_charge - self.total_charge);
            self.total_charge += charge;
            self.fluid -= charge;
            world.block_updated();
        }
        if self.internal_counter % 100 == 0 && (self.is_active || self.cooldown_after_crafting <= 0) {
            self.start_cycle(world);
        }
        self.update_altar(world);
    }

    /// updateAltar.
    fn update_altar(&mut self, world: &mut dyn AltarWorld) {
        if world.output() {
            world.set_output(false);
        }
        if !self.is_active {
            if self.cooldown_after_crafting > 0 {
                self.cooldown_after_crafting -= 1;
                if self.cooldown_after_crafting <= 0 {
                    self.start_cycle(world);
                }
            }
            return;
        }
        if !self.can_be_filled && self.recipe.is_none() {
            self.start_cycle(world);
            return;
        }
        let held = world.held();
        if held == Held::Empty {
            return;
        }
        if !self.can_be_filled {
            let mut has_operated = false;
            // The stack in the slot now; the recipe is the one startCycle found.
            let stack_size = match &held {
                Held::Recipe(_, count) | Held::Other(count) => *count,
                _ => 1,
            };
            let needed = self.liquid_required.wrapping_mul(stack_size);
            if self.total_charge > 0 {
                let drained = (needed - self.progress).min(self.total_charge);
                self.total_charge -= drained;
                self.progress += drained;
                has_operated = true;
            }
            if self.fluid >= 1 {
                let mut drained =
                    ((self.consumption_rate as f32 * (1.0 + self.consumption_multiplier)) as i32).min(self.fluid);
                if drained > needed - self.progress {
                    drained = needed - self.progress;
                }
                self.fluid -= drained;
                self.progress += drained;
                has_operated = true;
                if self.internal_counter % 4 == 0 {
                    world.particles(Puff::Crafting);
                }
            } else if !has_operated && self.progress > 0 {
                self.progress -= (self.efficiency_multiplier * self.drain_rate as f32) as i32;
                if self.progress < 0 {
                    self.progress = 0;
                }
                if self.internal_counter % 2 == 0 {
                    world.particles(Puff::Smoke);
                }
            }
            if has_operated && self.progress >= needed {
                if let Some(recipe) = &self.recipe {
                    world.finish(recipe, stack_size);
                }
                if world.lamp_below() {
                    world.set_output(true);
                }
                self.progress = 0;
                world.particles(Puff::Done);
                self.cooldown_after_crafting = 30;
                self.is_active = false;
            }
        } else {
            let Held::Orb { fill_rate, capacity, owner: Some(owner) } = held else {
                return;
            };
            if self.fluid >= 1 {
                let drained = ((fill_rate as f32 * (1.0 + self.consumption_multiplier)) as i32).min(self.fluid);
                let maximum = (capacity as f32 * self.orb_capacity_multiplier) as i32;
                let drain = world.network_add(owner, drained, maximum);
                self.fluid -= drain;
                if drain > 0 && self.internal_counter % 4 == 0 {
                    world.particles(Puff::Orb);
                }
            }
        }
        world.block_updated();
    }

    /// checkTier.
    pub fn check_tier(&mut self, world: &mut dyn AltarWorld) {
        let (tier, upgrades) = world.structure();
        self.apply_tier(tier, upgrades);
        world.block_updated();
    }

    /// checkTier's arithmetic, for a tier and its upgrades.
    pub fn apply_tier(&mut self, tier: Tier, upgrade: Upgrades) {
        self.tier = tier;
        self.upgrade = Some(upgrade);
        if tier == self.current_tier_displayed {
            self.current_tier_displayed = Tier::One;
        }
        if tier == Tier::One {
            // (Java returns here, before the capacities: a tier one altar keeps the capacity it last had.)
            self.upgrade = None;
            self.is_upgraded = false;
            self.consumption_multiplier = 0.0;
            self.efficiency_multiplier = 1.0;
            self.sacrifice_efficiency_multiplier = 0.0;
            self.self_sacrifice_efficiency_multiplier = 0.0;
            self.capacity_multiplier = 1.0;
            self.orb_capacity_multiplier = 1.0;
            self.dislocation_multiplier = 1.0;
            self.acceleration_upgrades = 0;
            self.charging_frequency = 20;
            self.charging_rate = 0;
            self.max_charge = 0;
            self.total_charge = 0;
            return;
        }
        self.is_upgraded = true;
        self.acceleration_upgrades = upgrade.level(Rune::Acceleration);
        self.consumption_multiplier = (0.20 * f64::from(upgrade.level(Rune::Speed))) as f32;
        self.efficiency_multiplier = java_pow(0.85, upgrade.level(Rune::Efficiency)) as f32;
        self.sacrifice_efficiency_multiplier = (0.10 * f64::from(upgrade.level(Rune::Sacrifice))) as f32;
        self.self_sacrifice_efficiency_multiplier = (0.10 * f64::from(upgrade.level(Rune::SelfSacrifice))) as f32;
        let cap = upgrade.level(Rune::Capacity);
        let cap_aug = upgrade.level(Rune::AugmentedCapacity);
        self.capacity_multiplier = ((1.0 + 0.20 * f64::from(cap)) * java_pow(1.075, cap_aug)) as f32;
        self.dislocation_multiplier = java_pow(1.2, upgrade.level(Rune::Displacement)) as f32;
        self.orb_capacity_multiplier = (1.0 + 0.02 * f64::from(upgrade.level(Rune::Orb))) as f32;
        self.charging_frequency = (20 - self.acceleration_upgrades).max(1);
        let charging = upgrade.level(Rune::Charging);
        self.charging_rate = ((10 * charging) as f32 * (1.0 + self.consumption_multiplier / 2.0)) as i32;
        self.max_charge =
            (f64::from(BUCKET) * (0.5 * f64::from(self.capacity_multiplier)).max(1.0) * f64::from(charging)) as i32;

        self.capacity = ((BUCKET * 10) as f32 * self.capacity_multiplier) as i32;
        self.buffer_capacity = (BUCKET as f32 * self.capacity_multiplier) as i32;
        if self.fluid > self.capacity {
            self.fluid = self.capacity;
        }
        if self.fluid_output > self.buffer_capacity {
            self.fluid_output = self.buffer_capacity;
        }
        if self.fluid_input > self.buffer_capacity {
            self.fluid_input = self.buffer_capacity;
        }
        if self.total_charge > self.max_charge {
            self.total_charge = self.max_charge;
        }
    }

    /// fillMainTank.
    #[allow(dead_code, reason = "Java API kept for later milestones (incense, rituals)")]
    pub fn fill_main_tank(&mut self, amount: i32) -> i32 {
        let filled = (self.capacity - self.fluid).min(amount);
        self.fluid += filled;
        filled
    }

    /// sacrificialDaggerCall: `amount` LP from a sacrifice (a mob) or a self-sacrifice, with the altar's runes.
    pub fn sacrificial_dagger_call(&mut self, amount: i32, is_sacrifice: bool) {
        let multiplier = 1.0
            + if is_sacrifice { self.sacrifice_efficiency_multiplier } else { self.self_sacrifice_efficiency_multiplier };
        let boosted = multiplier * amount as f32;
        if self.lockdown_duration > 0 {
            let amt = ((self.buffer_capacity - self.fluid_input) as f32).min(boosted) as i32;
            self.fluid_input += amt;
        } else {
            self.fluid = (self.fluid as f32 + ((self.capacity - self.fluid) as f32).min(boosted)) as i32;
        }
    }

    /// requestPauseAfterCrafting.
    #[allow(dead_code, reason = "Java API kept for later milestones (incense, rituals)")]
    pub fn request_pause_after_crafting(&mut self, amount: i32) {
        if self.is_active {
            self.cooldown_after_crafting = amount;
        }
    }

    /// fill (VariableSizeFluidHandler.fill): life essence into the input buffer. `simulate` is `!doFill`.
    pub fn fill(&mut self, amount: i32, simulate: bool) -> i32 {
        if simulate {
            if self.fluid_input <= 0 {
                return self.buffer_capacity.min(amount);
            }
            return (self.buffer_capacity - self.fluid_input).min(amount);
        }
        if self.fluid_input <= 0 {
            self.fluid_input = self.buffer_capacity.min(amount);
            return self.fluid_input;
        }
        let mut filled = self.buffer_capacity - self.fluid_input;
        if amount < filled {
            self.fluid_input += amount;
            filled = amount;
        } else {
            self.fluid_input = self.buffer_capacity;
        }
        filled
    }

    /// drain(int, boolean): life essence out of the output buffer.
    pub fn drain(&mut self, max: i32, simulate: bool) -> i32 {
        let drained = max.min(self.fluid_output);
        if !simulate {
            self.fluid_output -= drained;
        }
        drained
    }

    /// getAnalogSignalStrength: mode 0 the blood in the altar, 1 (bloodstone below) the orb's network, else 0.
    pub fn analog_signal(&self, mode: i32, orb: Option<(i32, i32)>) -> i32 {
        match mode {
            0 => {
                if self.capacity == 0 {
                    // (Java divides by zero here: no altar has capacity 0 after its first checkTier.)
                    return 0;
                }
                self.fluid.wrapping_mul(15) / self.capacity
            }
            1 => {
                let Some((essence, capacity)) = orb else { return 0 };
                let fill = (essence as f32 / capacity as f32 * 14.0).floor() as i32;
                15.min(fill + if essence > 0 { 1 } else { 0 })
            }
            _ => 0,
        }
    }
}

/// Math.pow for an integer exponent, through the same `f64` pow Java uses (StrictMath agrees on these).
fn java_pow(base: f64, exponent: i32) -> f64 {
    base.powf(f64::from(exponent))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An altar in a test world: what its slot holds and the network it fills.
    struct World {
        held: Held,
        tier: Tier,
        upgrades: Upgrades,
        network: i32,
        finished: Option<i32>,
        output: bool,
        lamp: bool,
    }

    impl World {
        fn new(held: Held) -> World {
            World { held, tier: Tier::One, upgrades: Upgrades::default(), network: 0, finished: None, output: false, lamp: false }
        }
    }

    impl AltarWorld for World {
        fn held(&mut self) -> Held {
            self.held.clone()
        }
        fn structure(&mut self) -> (Tier, Upgrades) {
            (self.tier, self.upgrades)
        }
        fn finish(&mut self, _recipe: &AltarRecipe, count: i32) {
            self.finished = Some(count);
            self.held = Held::Other(count);
        }
        fn lamp_below(&mut self) -> bool {
            self.lamp
        }
        fn network_add(&mut self, _owner: u128, amount: i32, maximum: i32) -> i32 {
            crate::network::SoulNetwork::add_amount(&mut self.network, amount, maximum)
        }
        fn network_essence(&mut self, _owner: u128) -> i32 {
            self.network
        }
        fn particles(&mut self, _puff: Puff) {}
        fn block_updated(&mut self) {}
        fn neighbors_changed(&mut self) {}
        fn set_output(&mut self, on: bool) {
            self.output = on;
        }
        fn output(&mut self) -> bool {
            self.output
        }
    }

    fn slate() -> AltarRecipe {
        // altar/slate.json: 1000 LP, 5 a tick, drain 5, tier one.
        AltarRecipe { minimum_tier: 0, syphon: 1000, consume_rate: 5, drain_rate: 5, output: None }
    }

    #[test]
    fn a_new_altar_holds_ten_buckets() {
        let a = Altar::default();
        assert_eq!(a.capacity, 10_000);
        assert_eq!(a.buffer_capacity, 1000);
        assert_eq!(a.cooldown_after_crafting, 60);
        // An unwritten compound is a new altar, not one of zeros.
        assert_eq!(Altar::read(&Compound::new()), a);
    }

    #[test]
    fn saving_keeps_every_field() {
        let mut a = Altar::default();
        a.apply_tier(Tier::Three, {
            let mut u = Upgrades::default();
            u.upgrade(Rune::Capacity, 3);
            u.upgrade(Rune::Speed, 2);
            u
        });
        a.fluid = 4321;
        a.progress = 77;
        a.is_active = true;
        let mut tag = Compound::new();
        a.write(&mut tag);
        let mut back = Altar::read(&tag);
        // (The upgrades and recipe are not saved; checkTier and startCycle find them again.)
        back.upgrade = a.upgrade;
        assert_eq!(back, a);
    }

    #[test]
    fn tier_one_multipliers() {
        let mut a = Altar::default();
        a.apply_tier(Tier::One, Upgrades::default());
        assert_eq!(a.efficiency_multiplier, 1.0);
        assert_eq!(a.dislocation_multiplier, 1.0);
        assert_eq!(a.charging_frequency, 20);
        assert_eq!(a.capacity, 10_000);
    }

    #[test]
    fn capacity_runes() {
        let mut a = Altar::default();
        let mut u = Upgrades::default();
        u.upgrade(Rune::Capacity, 8);
        a.apply_tier(Tier::Two, u);
        // (1 + 0.2 * 8) = 2.6f (2.5999999...), and Java's int * float is a float product: 10000 * 2.6f rounds to
        // 26000.0f and 1000 * 2.6f to 2600.0f.
        assert_eq!(a.capacity_multiplier, 2.6);
        assert_eq!(a.capacity, 26_000);
        assert_eq!(a.buffer_capacity, 2600);
        let mut u = Upgrades::default();
        u.upgrade(Rune::Capacity, 4);
        u.upgrade(Rune::AugmentedCapacity, 4);
        a.apply_tier(Tier::Three, u);
        // (1 + 0.8) * 1.075^4 = 2.4038443f: Java's (int)(10000 * 2.4038443f), the float product 24038.443.
        assert_eq!(a.capacity, (10_000.0f32 * ((1.8f64 * 1.075f64.powf(4.0)) as f32)) as i32);
        assert_eq!(a.capacity, 24_038);
    }

    #[test]
    fn tier_one_keeps_the_last_capacity() {
        let mut a = Altar::default();
        let mut u = Upgrades::default();
        u.upgrade(Rune::Capacity, 8);
        a.apply_tier(Tier::Two, u);
        a.apply_tier(Tier::One, Upgrades::default());
        assert_eq!(a.capacity, 26_000);
        assert_eq!(a.capacity_multiplier, 1.0);
    }

    #[test]
    fn charging_and_acceleration() {
        let mut a = Altar::default();
        let mut u = Upgrades::default();
        u.upgrade(Rune::Charging, 4);
        u.upgrade(Rune::Speed, 2);
        u.upgrade(Rune::Acceleration, 3);
        a.apply_tier(Tier::Four, u);
        assert_eq!(a.charging_frequency, 17);
        // (int)(40 * (1 + 0.4f / 2)) = (int)(40 * 1.2f) = 48.
        assert_eq!(a.charging_rate, 48);
        // 1000 * max(0.5 * 1.0, 1) * 4.
        assert_eq!(a.max_charge, 4000);
    }

    #[test]
    fn self_sacrifice_fills_by_its_runes() {
        let mut a = Altar::default();
        let mut u = Upgrades::default();
        u.upgrade(Rune::SelfSacrifice, 3);
        a.apply_tier(Tier::Two, u);
        // The dagger's 200 LP with three self-sacrifice runes: 1.3f * 200.
        a.sacrificial_dagger_call(200, false);
        assert_eq!(a.fluid, (1.3f32 * 200.0) as i32);
        a.fluid = a.capacity - 10;
        a.sacrificial_dagger_call(200, false);
        assert_eq!(a.fluid, a.capacity);
        // During a lockdown it goes into the input buffer.
        a.lockdown_duration = 5;
        a.sacrificial_dagger_call(200, true);
        assert_eq!(a.fluid_input, 200);
    }

    #[test]
    fn crafting_a_slate() {
        let mut a = Altar::default();
        let mut w = World::new(Held::Recipe(slate(), 1));
        a.fluid = 2000;
        a.start_cycle(&mut w);
        assert!(a.is_active && !a.can_be_filled);
        assert_eq!(a.liquid_required, 1000);
        // 5 LP a tick: 200 ticks.
        let mut ticks = 0;
        while w.finished.is_none() {
            a.update(&mut w);
            ticks += 1;
            assert!(ticks < 1000);
        }
        assert_eq!(ticks, 200);
        assert_eq!(w.finished, Some(1));
        // Every 20 ticks 20 LP also went on to the output buffer (syphonMax at dislocation 1).
        assert_eq!(a.fluid_output, 200);
        assert_eq!(a.fluid, 800);
        assert_eq!(a.cooldown_after_crafting, 30);
        assert!(!a.is_active);
    }

    #[test]
    fn a_stack_costs_its_count() {
        let mut a = Altar::default();
        let mut w = World::new(Held::Recipe(slate(), 3));
        a.fluid = 10_000;
        a.start_cycle(&mut w);
        while w.finished.is_none() {
            a.update(&mut w);
        }
        assert_eq!(w.finished, Some(3));
        assert_eq!(a.fluid_output, 600);
        assert_eq!(a.fluid, 6400);
    }

    #[test]
    fn speed_runes_draw_faster() {
        let mut a = Altar::default();
        let mut u = Upgrades::default();
        u.upgrade(Rune::Speed, 4);
        let mut w = World::new(Held::Recipe(slate(), 1));
        w.tier = Tier::Two;
        w.upgrades = u;
        a.fluid = 5000;
        a.start_cycle(&mut w);
        a.update(&mut w);
        // (int)(5 * 1.8f) = 9.
        assert_eq!(a.progress, 9);
    }

    #[test]
    fn progress_drains_without_blood() {
        let mut a = Altar::default();
        let mut w = World::new(Held::Recipe(slate(), 1));
        a.fluid = 10;
        a.start_cycle(&mut w);
        a.apply_tier(Tier::One, Upgrades::default());
        a.update(&mut w);
        a.update(&mut w);
        assert_eq!(a.progress, 10);
        a.update(&mut w);
        // efficiencyMultiplier 1 * drainRate 5.
        assert_eq!(a.progress, 5);
    }

    #[test]
    fn a_recipe_above_the_tier_does_not_start() {
        let mut a = Altar::default();
        let recipe = AltarRecipe { minimum_tier: 1, ..slate() };
        let mut w = World::new(Held::Recipe(recipe, 1));
        a.fluid = 5000;
        a.start_cycle(&mut w);
        assert!(!a.is_active);
        w.tier = Tier::Two;
        a.start_cycle(&mut w);
        assert!(a.is_active);
    }

    #[test]
    fn an_orb_fills_the_network_to_its_capacity() {
        let mut a = Altar::default();
        // The weak orb: 5000 LP, 2 a tick.
        let mut w = World::new(Held::Orb { fill_rate: 2, capacity: 5000, owner: Some(7) });
        a.fluid = 10_000;
        a.start_cycle(&mut w);
        assert!(a.is_active && a.can_be_filled);
        for _ in 0..10 {
            a.update(&mut w);
        }
        assert_eq!(w.network, 20);
        assert_eq!(a.fluid, 10_000 - 20);
        w.network = 4999;
        a.update(&mut w);
        assert_eq!(w.network, 5000);
        a.update(&mut w);
        assert_eq!(w.network, 5000);
    }

    #[test]
    fn displacement_moves_buffers() {
        let mut a = Altar::default();
        let mut u = Upgrades::default();
        u.upgrade(Rune::Displacement, 2);
        a.apply_tier(Tier::Two, u);
        a.fluid_input = 500;
        let mut w = World::new(Held::Empty);
        a.internal_counter = 19;
        a.update(&mut w);
        // (int)(20 * 1.44f) = 28 in, then 28 out to the output buffer.
        assert_eq!(a.fluid_input, 472);
        assert_eq!(a.fluid_output, 28);
        // No capacity runes: the buffers hold 1000 (displacement only speeds the transfer).
        assert_eq!(a.fill(10_000, true), 1000 - 472);
        assert_eq!(a.drain(100, false), 28);
    }

    #[test]
    fn comparator_signal() {
        let a = Altar { fluid: 5000, ..Default::default() };
        assert_eq!(a.analog_signal(0, None), 7);
        assert_eq!(a.analog_signal(1, Some((2500, 5000))), 8);
        assert_eq!(a.analog_signal(1, Some((0, 5000))), 0);
        assert_eq!(a.analog_signal(1, Some((99_999, 5000))), 15);
        assert_eq!(a.analog_signal(2, None), 0);
    }
}
