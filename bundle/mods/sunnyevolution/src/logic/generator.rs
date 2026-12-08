//! The combustion generator (06 "Combustion generator").

pub const CAPACITY: i64 = 100_000;
pub const PUSH_RATE: i64 = 32_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    EcoPlus,
    Eco,
    #[default]
    Normal,
    Performance,
    PerformancePlus,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::EcoPlus, Mode::Eco, Mode::Normal, Mode::Performance, Mode::PerformancePlus];
    /// Max output P (E/tick).
    pub fn output(self) -> f64 {
        [5.0, 20.0, 40.0, 80.0, 300.0][self as usize]
    }
    /// Energy per fuel unit k.
    pub fn per_unit(self) -> f64 {
        [50.0, 15.0, 10.0, 8.0, 5.0][self as usize]
    }
    /// Efficiency shown: k / 10 * 100 %.
    pub fn efficiency(self) -> u32 {
        (self.per_unit() * 10.0) as u32
    }
    pub fn next(self) -> Mode {
        Mode::ALL[(self as usize + 1) % 5]
    }
    pub fn prev(self) -> Mode {
        Mode::ALL[(self as usize + 4) % 5]
    }
    pub fn from_index(i: i32) -> Mode {
        Mode::ALL[i.rem_euclid(5) as usize]
    }
    pub fn key(self) -> &'static str {
        ["eco_plus", "eco", "normal", "performance", "performance_plus"][self as usize]
    }
}

/// Redstone control (13 "Redstone switch").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Redstone {
    #[default]
    Always,
    WithSignal,
    WithoutSignal,
}

impl Redstone {
    pub fn enabled(self, powered: bool) -> bool {
        match self {
            Redstone::Always => true,
            Redstone::WithSignal => powered,
            Redstone::WithoutSignal => !powered,
        }
    }
    pub fn next(self) -> Redstone {
        match self {
            Redstone::Always => Redstone::WithSignal,
            Redstone::WithSignal => Redstone::WithoutSignal,
            Redstone::WithoutSignal => Redstone::Always,
        }
    }
    pub fn from_index(i: i32) -> Redstone {
        [Redstone::Always, Redstone::WithSignal, Redstone::WithoutSignal][i.rem_euclid(3) as usize]
    }
    pub fn index(self) -> i32 {
        self as i32
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Generator {
    pub stored: i64,
    pub mode: Mode,
    pub redstone: Redstone,
    /// Fuel units left in the current item (fractional use is accumulated).
    pub fuel: f64,
    /// Fuel value of the last item taken (for the burn bar).
    pub fuel_value: f64,
    /// Output this tick (for the screen).
    pub production: f64,
    carry: f64,
}

/// What the generator asks the world for during a tick.
pub trait Fuel {
    /// Take one fuel item from the first non-empty fuel slot (slot order 1..3), leaving its crafting remainder.
    /// Returns its burn time, or None when there is none.
    fn take_fuel(&mut self) -> Option<i32>;
}

impl Generator {
    pub fn active(&self, powered: bool) -> bool {
        self.fuel > 0.0 && self.stored < CAPACITY && self.redstone.enabled(powered)
    }

    /// One server tick.
    pub fn tick(&mut self, powered: bool, fuel: &mut dyn Fuel) {
        self.production = 0.0;
        if !self.redstone.enabled(powered) || self.stored >= CAPACITY {
            return;
        }
        if self.fuel <= 0.0 {
            match fuel.take_fuel() {
                Some(t) if t > 0 => {
                    self.fuel = t as f64;
                    self.fuel_value = t as f64;
                }
                _ => return,
            }
        }
        let f = self.stored as f64 / CAPACITY as f64;
        let g = (4.0 * (1.0 - f)).min(1.0);
        let k = self.mode.per_unit();
        let mut output = (g * self.mode.output()).max(1.0);
        let mut need = output / k;
        if self.fuel + 1e-9 < need {
            if let Some(t) = fuel.take_fuel().filter(|&t| t > 0) {
                self.fuel += t as f64;
                self.fuel_value = t as f64;
            }
            if self.fuel + 1e-9 < need {
                need = self.fuel;
                output = need * k;
            }
        }
        self.fuel -= need;
        if self.fuel < 1e-9 {
            self.fuel = 0.0;
        }
        // Whole energy units are added; the fraction is carried.
        self.carry += output;
        let whole = self.carry.floor();
        self.carry -= whole;
        let add = (whole as i64).min(CAPACITY - self.stored);
        self.stored += add;
        self.production = output;
    }

    /// Push to neighbours: offer each up to 32,000 in turn, never more than held. `offer(n)` returns taken.
    pub fn push(&mut self, neighbours: &mut [&mut dyn FnMut(i64) -> i64]) {
        let mut budget = PUSH_RATE.min(self.stored);
        for n in neighbours.iter_mut() {
            if budget <= 0 {
                break;
            }
            let took = n(budget.min(self.stored)).clamp(0, budget);
            self.stored -= took;
            budget -= took;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Slots(Vec<i32>);
    impl Fuel for Slots {
        fn take_fuel(&mut self) -> Option<i32> {
            if self.0.is_empty() { None } else { Some(self.0.remove(0)) }
        }
    }

    /// T-GEN-1: Normal mode, 1 coal: 40 E/t for 400 ticks, 16,000 E.
    #[test]
    fn t_gen_1_coal_normal() {
        let mut g = Generator::default();
        let mut s = Slots(vec![1600]);
        let mut ticks = 0;
        for _ in 0..1000 {
            g.tick(false, &mut s);
            if g.production > 0.0 {
                assert_eq!(g.production, 40.0);
                ticks += 1;
            }
        }
        assert_eq!(ticks, 400);
        assert_eq!(g.stored, 16_000);
    }

    /// T-GEN-2: at 90 % the output is 16 E/t.
    #[test]
    fn t_gen_2_throttle() {
        let mut g = Generator { stored: 90_000, ..Default::default() };
        g.tick(false, &mut Slots(vec![1600]));
        assert!((g.production - 16.0).abs() < 1e-9);
    }

    /// T-GEN-3: Eco Plus, 1 coal: 80,000 E at 5 E/t.
    #[test]
    fn t_gen_3_eco_plus() {
        let mut g = Generator { mode: Mode::EcoPlus, ..Default::default() };
        let mut s = Slots(vec![1600]);
        for _ in 0..20000 {
            g.tick(false, &mut s);
            // 5 E/t until the buffer passes 75 % (then it throttles); the total is the same.
            if g.production > 0.0 && g.stored < 75_000 {
                assert_eq!(g.production, 5.0);
            }
        }
        assert!((g.stored - 80_000).abs() <= 1, "{}", g.stored);
    }

    /// T-GEN-5: a full buffer burns nothing.
    #[test]
    fn t_gen_5_full() {
        let mut g = Generator { stored: CAPACITY, ..Default::default() };
        let mut s = Slots(vec![1600]);
        g.tick(false, &mut s);
        assert_eq!(s.0.len(), 1);
        assert!(!g.active(false));
    }

    /// T-GEN-6: at most 32,000 E/t leave the generator.
    #[test]
    fn t_gen_6_push_cap() {
        let mut g = Generator { stored: CAPACITY, ..Default::default() };
        let mut taken = 0;
        let mut sink = |n: i64| { taken += n; n };
        g.push(&mut [&mut sink]);
        assert_eq!(taken, 32_000);
        assert_eq!(g.stored, 68_000);
    }

    #[test]
    fn modes_cycle() {
        assert_eq!(Mode::PerformancePlus.next(), Mode::EcoPlus);
        assert_eq!(Mode::EcoPlus.prev(), Mode::PerformancePlus);
        assert_eq!(Mode::Eco.efficiency(), 150);
        assert!(!Redstone::WithSignal.enabled(false));
    }
}
