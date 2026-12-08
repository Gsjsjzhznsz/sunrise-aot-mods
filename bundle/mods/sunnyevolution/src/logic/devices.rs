//! The M3 devices of 11-misc-items.md: entity sensors, flow gates, the rain sensor, the signal dial, the creative
//! energy source, the charging station and the sky controller. Every rule here is pure; `game::devices` and
//! `game::sky` apply them to the world.

// ---- Entity sensors ------------------------------------------------------------------------------------------------

/// The energy store of both sensors (11 "Entity sensors").
pub const SENSOR_STORE: i64 = 512_000;
/// What a sensor accepts per tick (it gives none).
pub const SENSOR_ACCEPT: i64 = 32_000;
/// Ticks to wait before trying again when a scan cannot be paid.
pub const SENSOR_RETRY: i32 = 10;
/// How long a pulse holds its signal.
pub const PULSE_TICKS: i32 = 2;

/// The two sensor tiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorTier {
    Basic,
    Advanced,
}

impl SensorTier {
    /// The range limits (blocks, cube half-size).
    pub fn range(self) -> (i32, i32) {
        match self {
            SensorTier::Basic => (1, 16),
            SensorTier::Advanced => (1, 64),
        }
    }
    /// The scan interval limits (ticks).
    pub fn rate(self) -> (i32, i32) {
        match self {
            SensorTier::Basic => (30, 1200),
            SensorTier::Advanced => (5, 1200),
        }
    }
}

/// Scan cost = floor(125 x range^1.5) E.
pub fn scan_cost(range: i32) -> i64 {
    let r = range.max(0) as f64;
    (125.0 * r * r.sqrt()).floor() as i64
}

/// The redstone output for `n` counted entities with settings min / max: lo = min - 1, hi = max; if hi - lo = 15 the
/// output is n - lo, else 15 (n - lo) / (hi - lo); truncated toward zero and clamped to 0..15.
pub fn sensor_output(n: i64, min: i32, max: i32) -> i32 {
    let lo = min as i64 - 1;
    let hi = max as i64;
    let span = hi - lo;
    let v = if span == 15 {
        (n - lo) as f64
    } else if span == 0 {
        if n > lo { 15.0 } else { 0.0 }
    } else {
        15.0 * (n - lo) as f64 / span as f64
    };
    (v.trunc() as i64).clamp(0, 15) as i32
}

/// A sensor's saved settings and state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sensor {
    pub tier: SensorTier,
    pub range: i32,
    pub rate: i32,
    pub min: i32,
    pub max: i32,
    pub pulse: bool,
    /// Ticks until the next scan.
    pub timer: i32,
    /// The signal of the last scan.
    pub last: i32,
    /// Ticks the pulse still holds its signal.
    pub hold: i32,
}

/// The screen's settings and their buttons (11: Range, Min, Max, Rate, Mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorSetting {
    Range,
    Min,
    Max,
    Rate,
}

impl Sensor {
    pub fn new(tier: SensorTier) -> Sensor {
        Sensor { tier, range: 10, rate: 30, min: 1, max: 1, pulse: false, timer: 30, last: 0, hold: 0 }
    }

    /// Clamp every value to its tier's limits (a loaded or edited sensor).
    pub fn clamp(&mut self) {
        let (r0, r1) = self.tier.range();
        let (t0, t1) = self.tier.rate();
        self.range = self.range.clamp(r0, r1);
        self.rate = self.rate.clamp(t0, t1);
        self.max = self.max.clamp(0, 127);
        self.min = self.min.clamp(0, self.max);
        self.timer = self.timer.clamp(0, t1);
        self.last = self.last.clamp(0, 15);
        self.hold = self.hold.clamp(0, PULSE_TICKS);
    }

    /// A "-" / "+" click: Range, Min and Max by 1 (Shift 5), Rate by 5 (Shift 100); clamped to the limits. Changing the
    /// rate restarts the timer at the new value.
    pub fn step(&mut self, s: SensorSetting, up: bool, shift: bool) {
        let sign = if up { 1 } else { -1 };
        match s {
            SensorSetting::Range => {
                let (a, b) = self.tier.range();
                self.range = (self.range + sign * if shift { 5 } else { 1 }).clamp(a, b);
            }
            SensorSetting::Min => self.min = (self.min + sign * if shift { 5 } else { 1 }).clamp(0, self.max),
            SensorSetting::Max => self.max = (self.max + sign * if shift { 5 } else { 1 }).clamp(self.min, 127),
            SensorSetting::Rate => {
                let (a, b) = self.tier.rate();
                self.rate = (self.rate + sign * if shift { 100 } else { 5 }).clamp(a, b);
                self.timer = self.rate;
            }
        }
    }

    /// The signal the block gives now.
    pub fn signal(&self) -> i32 {
        if self.pulse && self.hold <= 0 { 0 } else { self.last }
    }

    /// One server tick. `count` counts the matching entities (called only when a scan runs). Returns the signal the
    /// block gives after this tick.
    pub fn tick(&mut self, stored: &mut i64, count: impl FnOnce(i32) -> i64) -> i32 {
        if self.hold > 0 {
            self.hold -= 1;
        }
        self.timer -= 1;
        if self.timer <= 0 {
            let cost = scan_cost(self.range);
            if *stored >= cost {
                *stored -= cost;
                let n = count(self.range);
                self.last = sensor_output(n, self.min, self.max);
                self.hold = PULSE_TICKS;
                self.timer = self.rate;
            } else {
                self.timer = SENSOR_RETRY;
            }
        }
        self.signal()
    }
}

// ---- Flow gates ----------------------------------------------------------------------------------------------------

/// The energy gate's settings range 0 .. 2^63 - 1.
pub const ENERGY_FLOW_MAX: i64 = i64::MAX;
/// The fluid gate's settings range 0 .. 2^31 - 1.
pub const FLUID_FLOW_MAX: i64 = i32::MAX as i64;

/// Flow = L + floor(s / 15 x (H - L)) for the strongest signal s (0..15); H below L gives less flow for more signal.
pub fn flow(high: i64, low: i64, signal: i32) -> i64 {
    let s = signal.clamp(0, 15) as i128;
    let (h, l) = (high as i128, low as i128);
    let d = (s * (h - l)).div_euclid(15);
    (l + d).clamp(0, i64::MAX as i128) as i64
}

/// A setting typed in the screen, clamped to the gate's range (negative numbers go to 0).
pub fn clamp_setting(v: i128, max: i64) -> i64 {
    v.clamp(0, max as i128) as i64
}

/// What may still pass this tick: the counter resets when the game tick moves on (Q50: a per-tick total for both
/// gates). Returns the room left, given the tick the counter was last written in and its value.
pub fn room(flow: i64, counter_tick: i64, used: i64, now: i64) -> i64 {
    let used = if counter_tick == now { used } else { 0 };
    (flow - used).max(0)
}

/// The flow shown on the screen: commas below one million, short form ("1.2M") above.
pub fn flow_text(v: i64) -> String {
    if v < 1_000_000 {
        super::energy::grouped(&v.to_string())
    } else {
        super::energy::short(v as f64)
    }
}

// ---- Rain sensor, signal dial, creative source --------------------------------------------------------------------

/// Active when it rains or thunders and the sensor's own block can see the sky (no biome check).
pub fn rain_active(raining: bool, thundering: bool, sees_sky: bool) -> bool {
    (raining || thundering) && sees_sky
}

/// The signal dial: use = +1 (15 wraps to 0), sneak + use = -1 (0 wraps to 15).
pub fn dial_step(strength: i32, down: bool) -> i32 {
    if down { (strength + 15) % 16 } else { (strength + 1) % 16 }
}

/// The dial's click pitch: 0.8 + strength / 15.
pub fn dial_pitch(strength: i32) -> f32 {
    0.8 + strength as f32 / 15.0
}

/// The creative source's "unlimited" rate.
pub const UNLIMITED: i64 = i64::MAX;
/// Its default rate (11).
pub const CREATIVE_DEFAULT: i64 = 1_000_000_000;

/// The rate steps (Q54): 1, 10, ..., 10^18, then unlimited.
fn creative_steps() -> Vec<i64> {
    let mut v: Vec<i64> = (0..=18).map(|k| 10i64.pow(k)).collect();
    v.push(UNLIMITED);
    v
}

/// The step a saved rate stands on (the largest step not above it; anything below 1 is 1).
fn creative_index(rate: i64) -> usize {
    let steps = creative_steps();
    steps.iter().rposition(|s| *s <= rate.max(1)).unwrap_or(0)
}

/// Use: x 10; up from unlimited wraps to 1. Sneak + use: / 10; down from 1 wraps to unlimited.
pub fn creative_rate_step(rate: i64, down: bool) -> i64 {
    let steps = creative_steps();
    let i = creative_index(rate);
    let n = steps.len();
    steps[if down { (i + n - 1) % n } else { (i + 1) % n }]
}

/// The chat line's number: commas, or the unlimited word handled by the caller.
pub fn creative_rate_text(rate: i64) -> String {
    super::energy::grouped(&rate.to_string())
}

// ---- Charging station ----------------------------------------------------------------------------------------------

/// A holder's mode (11 "Charging station").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolderMode {
    Charge = 0,
    Discharge = 1,
    Buffer = 2,
    Disabled = 3,
}

impl HolderMode {
    pub const ALL: [HolderMode; 4] = [HolderMode::Charge, HolderMode::Discharge, HolderMode::Buffer, HolderMode::Disabled];
    pub fn from_index(i: i32) -> HolderMode {
        HolderMode::ALL[i.clamp(0, 3) as usize]
    }
    pub fn index(self) -> i32 {
        self as i32
    }
    /// Charge -> Discharge -> Buffer -> Disabled -> Charge.
    pub fn next(self) -> HolderMode {
        HolderMode::ALL[(self as usize + 1) % 4]
    }
    pub fn prev(self) -> HolderMode {
        HolderMode::ALL[(self as usize + 3) % 4]
    }
    pub fn key(self) -> &'static str {
        ["charge", "discharge", "buffer", "disabled"][self as usize]
    }
    /// Takes energy pushed in through the top / bottom faces.
    pub fn takes_input(self) -> bool {
        matches!(self, HolderMode::Charge | HolderMode::Buffer)
    }
    /// Gives energy pulled out through the top / bottom faces (and pushes it each tick).
    pub fn gives_output(self) -> bool {
        matches!(self, HolderMode::Discharge | HolderMode::Buffer)
    }
    /// Whether automation may take the item out (full / empty: the item's energy).
    pub fn may_remove(self, full: bool, empty: bool) -> bool {
        match self {
            HolderMode::Charge => full,
            HolderMode::Discharge => empty,
            HolderMode::Buffer | HolderMode::Disabled => false,
        }
    }
    /// Whether automation may put an item in (the slot must also be empty and the item an energy item).
    pub fn may_insert(self) -> bool {
        self != HolderMode::Disabled
    }
}

/// A source holder may feed `target` in the tick transfer: Charge holders always, Buffer holders only from a
/// Discharge source.
pub fn feeds(source: HolderMode, target: HolderMode) -> bool {
    match target {
        HolderMode::Charge => true,
        HolderMode::Buffer => source == HolderMode::Discharge,
        _ => false,
    }
}

/// How much each holder is offered of `offer` pushed in through an energy face: Sequential = each takes what it can
/// of what is left (in the order given); Balanced = each takes at most a quarter of the offer. `room[i]` is what
/// holder i can take (0 for one that takes no input). Returns the amount per holder.
pub fn split_offer(offer: i64, room: [i64; 4], balanced: bool) -> [i64; 4] {
    let mut out = [0i64; 4];
    let mut left = offer.max(0);
    let cap = if balanced { offer.max(0) / 4 } else { i64::MAX };
    for i in 0..4 {
        let take = room[i].max(0).min(left).min(cap);
        out[i] = take;
        left -= take;
    }
    out
}

// ---- Sky controller ------------------------------------------------------------------------------------------------

/// Its energy store and per-tick limits (11; Q52 keeps the 4,000,000 E/t pull).
pub const SKY_STORE: i64 = 8_000_000;
pub const SKY_IO: i64 = 4_000_000;
/// The weather show's length: the server sets the weather at tick 230 (the client show ends at 220).
pub const WEATHER_TICKS: i32 = 230;
/// The time show's wind-up.
pub const WIND_UP: i32 = 100;
/// Energy per skipped tick and the most energy one game tick may use.
pub const SKIP_COST: i64 = 320;
pub const SKIP_BUDGET: i64 = 16_000;

/// The ten actions in the redstone panel's order (0..9), plus Stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyAction {
    Clear,
    Rain,
    Storm,
    Sunrise,
    Noon,
    Sunset,
    Moonrise,
    Midnight,
    Moonset,
    Skip24,
    Stop,
}

impl SkyAction {
    pub const REDSTONE: [SkyAction; 10] = [
        SkyAction::Clear, SkyAction::Rain, SkyAction::Storm, SkyAction::Sunrise, SkyAction::Noon, SkyAction::Sunset,
        SkyAction::Moonrise, SkyAction::Midnight, SkyAction::Moonset, SkyAction::Skip24,
    ];
    pub fn from_index(i: i32) -> Option<SkyAction> {
        if i == 10 { Some(SkyAction::Stop) } else { usize::try_from(i).ok().and_then(|i| SkyAction::REDSTONE.get(i).copied()) }
    }
    pub fn index(self) -> i32 {
        SkyAction::REDSTONE.iter().position(|a| *a == self).map_or(10, |i| i as i32)
    }
    pub fn key(self) -> &'static str {
        ["clear", "rain", "storm", "sunrise", "noon", "sunset", "moonrise", "midnight", "moonset", "skip24", "stop"][self.index() as usize]
    }
    pub fn is_weather(self) -> bool {
        matches!(self, SkyAction::Clear | SkyAction::Rain | SkyAction::Storm)
    }
    /// The weather action's cost.
    pub fn cost(self) -> i64 {
        match self {
            SkyAction::Clear | SkyAction::Rain => 256_000,
            SkyAction::Storm => 384_000,
            _ => 0,
        }
    }
    /// The time of day a skip runs to (None for Skip24 and the weather actions).
    pub fn time_of_day(self) -> Option<i64> {
        match self {
            SkyAction::Sunrise => Some(0),
            SkyAction::Noon => Some(5900),
            SkyAction::Sunset => Some(12000),
            SkyAction::Moonrise => Some(13000),
            SkyAction::Midnight => Some(17900),
            SkyAction::Moonset => Some(22500),
            _ => None,
        }
    }
}

/// Where a time skip stops: the next time the day reaches the chosen time of day (0 ticks when exactly on it; wraps
/// to the next day when past it), or 24,000 ticks on for Skip24.
pub fn skip_target(day_time: i64, action: SkyAction) -> i64 {
    match action.time_of_day() {
        Some(t) => {
            let now = day_time.rem_euclid(24_000);
            day_time + (t - now).rem_euclid(24_000)
        }
        None => day_time + 24_000,
    }
}

/// One skipping tick: when the store holds more than 320 E, ticks skipped = floor(min(16,000, store, extract
/// limit) / 320), paid 320 E each, never past the target. None: not enough energy (the skip stops).
pub fn skip_step(stored: i64, limit: i64, day_time: i64, target: i64) -> Option<(i64, i64)> {
    if stored <= SKIP_COST {
        return None;
    }
    let ticks = (SKIP_BUDGET.min(stored).min(limit) / SKIP_COST).min((target - day_time).max(0));
    Some((ticks, ticks * SKIP_COST))
}

/// Why a request was refused (the clicking player gets a message; redstone gets none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyRefusal {
    Busy,
    NothingToClear,
    AlreadyRaining,
    AlreadyStorming,
    NotEnoughEnergy(i64),
    NotSkipping,
}

/// What the controller is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyPhase {
    Idle,
    /// The weather show, t = 0..230.
    Weather { action: SkyAction, t: i32 },
    /// A time skip: `t` counts from the start (wind-up while t <= 100); runs to `target`.
    Skip { target: i64, t: i32 },
    /// The wind-down after a skip: `p` (0..100) falls by 1 per tick.
    WindDown { p: i32 },
}

/// The world a controller changes.
pub trait SkyWorld {
    fn raining(&self) -> bool;
    fn thundering(&self) -> bool;
    fn day_time(&self) -> i64;
    fn set_day_time(&mut self, t: i64);
    /// Raining / thundering on or off for `duration` ticks.
    fn set_weather(&mut self, raining: bool, thundering: bool, duration: i32);
    /// A random duration offset 0..23,999.
    fn random_extra(&mut self) -> i32;
}

/// Rain lasts (or clear weather lasts) 12,000 + random 0..23,999 ticks.
pub fn weather_duration(extra: i32) -> i32 {
    12_000 + extra.clamp(0, 23_999)
}

impl SkyPhase {
    pub fn busy(self) -> bool {
        self != SkyPhase::Idle
    }

    /// The time show's strength p = min(timer / 100, 1) (0..1), or the falling wind-down value.
    pub fn show_p(self) -> f64 {
        match self {
            SkyPhase::Skip { t, .. } => (t as f64 / WIND_UP as f64).min(1.0),
            SkyPhase::WindDown { p } => p as f64 / 100.0,
            _ => 0.0,
        }
    }

    /// A request (screen click or redstone edge). On success the store is charged for weather actions.
    pub fn request(&mut self, action: SkyAction, stored: &mut i64, world: &dyn SkyWorld) -> Result<(), SkyRefusal> {
        if action == SkyAction::Stop {
            return match *self {
                SkyPhase::Skip { t, .. } => {
                    *self = SkyPhase::WindDown { p: t.min(WIND_UP) };
                    Ok(())
                }
                _ => Err(SkyRefusal::NotSkipping),
            };
        }
        if self.busy() {
            return Err(SkyRefusal::Busy);
        }
        if action.is_weather() {
            match action {
                SkyAction::Clear if !world.raining() => return Err(SkyRefusal::NothingToClear),
                SkyAction::Rain if world.raining() => return Err(SkyRefusal::AlreadyRaining),
                SkyAction::Storm if world.raining() && world.thundering() => return Err(SkyRefusal::AlreadyStorming),
                _ => {}
            }
            let cost = action.cost();
            if *stored < cost {
                return Err(SkyRefusal::NotEnoughEnergy(cost));
            }
            *stored -= cost;
            *self = SkyPhase::Weather { action, t: 0 };
        } else {
            *self = SkyPhase::Skip { target: skip_target(world.day_time(), action), t: 0 };
        }
        Ok(())
    }

    /// One server tick. `limit` = the store's extract limit per tick.
    pub fn tick(&mut self, stored: &mut i64, limit: i64, world: &mut dyn SkyWorld) {
        match *self {
            SkyPhase::Idle => {}
            SkyPhase::Weather { action, t } => {
                let t = t + 1;
                if t >= WEATHER_TICKS {
                    let d = weather_duration(world.random_extra());
                    match action {
                        SkyAction::Clear => world.set_weather(false, false, d),
                        SkyAction::Rain => world.set_weather(true, false, d),
                        _ => world.set_weather(true, true, d),
                    }
                    *self = SkyPhase::Idle;
                } else {
                    *self = SkyPhase::Weather { action, t };
                }
            }
            SkyPhase::Skip { target, t } => {
                let t = t + 1;
                if t <= WIND_UP {
                    *self = SkyPhase::Skip { target, t };
                    return;
                }
                let now = world.day_time();
                if now >= target {
                    *self = SkyPhase::WindDown { p: WIND_UP };
                    return;
                }
                match skip_step(*stored, limit, now, target) {
                    Some((ticks, cost)) if ticks > 0 => {
                        *stored -= cost;
                        world.set_day_time(now + ticks);
                        *self = if now + ticks >= target { SkyPhase::WindDown { p: WIND_UP } } else { SkyPhase::Skip { target, t } };
                    }
                    _ => *self = SkyPhase::WindDown { p: WIND_UP },
                }
            }
            SkyPhase::WindDown { p } => {
                *self = if p <= 1 { SkyPhase::Idle } else { SkyPhase::WindDown { p: p - 1 } };
            }
        }
    }
}

/// The redstone input: a rising edge triggers the chosen action (silently refused when busy or short of energy); a
/// falling edge stops a running skip only when the chosen action is Skip24. Returns the action to run, if any.
pub fn sky_redstone(was: bool, now: bool, chosen: SkyAction) -> Option<SkyAction> {
    match (was, now) {
        (false, true) => Some(chosen),
        (true, false) if chosen == SkyAction::Skip24 => Some(SkyAction::Stop),
        _ => None,
    }
}

// ---- Sky controller show (client) ----------------------------------------------------------------------------------

/// The weather show's numbers at client time t (0..220): (focus height above the block centre, ring radius, ring
/// spin in radians, orb scale, expansion e).
pub fn weather_show(t: f64) -> (f64, f64, f64, f64, f64) {
    let rise = (t / 20.0).clamp(0.0, 1.0) * 3.0;
    let a = ((t - 140.0) / 60.0).max(0.0);
    let height = rise + if t >= 140.0 { 500.0 * a * a } else { 0.0 };
    let e = ((t - 60.0) / 40.0).clamp(0.0, 1.0);
    let radius = e * (3.0 + 100.0 * a * a);
    let spin = t * e * 0.05;
    let orb = e * (1.0 + 5.0 * a);
    (height, radius, spin, orb, e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_costs() {
        assert_eq!(scan_cost(1), 125);
        assert_eq!(scan_cost(10), 3952);
        assert_eq!(scan_cost(16), 8000);
        assert_eq!(scan_cost(64), 64000);
    }

    #[test]
    fn sensor_output_rules() {
        // Defaults (min 1, max 1): one or more gives 15, none 0.
        assert_eq!(sensor_output(0, 1, 1), 0);
        assert_eq!(sensor_output(1, 1, 1), 15);
        assert_eq!(sensor_output(7, 1, 1), 15);
        // min 1, max 15: the count up to 15.
        for n in 0..20 {
            assert_eq!(sensor_output(n, 1, 15), (n as i32).min(15));
        }
        // min 1, max 30: 15 n / 30, truncated.
        assert_eq!(sensor_output(3, 1, 30), 1);
        assert_eq!(sensor_output(30, 1, 30), 15);
        // min 0: lo = -1, so no entities still gives some signal.
        assert_eq!(sensor_output(0, 0, 4), 3);
    }

    #[test]
    fn sensor_scans_and_pulses() {
        let mut s = Sensor::new(SensorTier::Basic);
        let mut e = 10_000i64;
        // The timer starts at the interval (30): 29 quiet ticks, then a scan.
        for _ in 0..29 {
            assert_eq!(s.tick(&mut e, |_| 5), 0);
        }
        assert_eq!(s.tick(&mut e, |_| 5), 15);
        assert_eq!(e, 10_000 - 3952);
        // Pulse mode: held 2 ticks, then 0.
        let mut p = Sensor::new(SensorTier::Advanced);
        p.pulse = true;
        p.timer = 1;
        let mut e = 10_000;
        assert_eq!(p.tick(&mut e, |_| 1), 15);
        assert_eq!(p.tick(&mut e, |_| 1), 15);
        assert_eq!(p.tick(&mut e, |_| 1), 0);
        // Too little energy: retry in 10 ticks, signal unchanged.
        let mut q = Sensor::new(SensorTier::Basic);
        q.timer = 1;
        let mut none = 100;
        q.tick(&mut none, |_| 9);
        assert_eq!(q.timer, SENSOR_RETRY);
        assert_eq!(none, 100);
    }

    #[test]
    fn sensor_settings() {
        let mut s = Sensor::new(SensorTier::Basic);
        s.step(SensorSetting::Range, true, true);
        assert_eq!(s.range, 15);
        s.step(SensorSetting::Range, true, true);
        assert_eq!(s.range, 16);
        s.step(SensorSetting::Min, true, false);
        assert_eq!(s.min, 1, "min cannot pass max");
        s.step(SensorSetting::Max, true, true);
        s.step(SensorSetting::Min, true, true);
        assert_eq!((s.min, s.max), (6, 6));
        s.step(SensorSetting::Rate, false, false);
        assert_eq!(s.rate, 30, "basic minimum");
        s.step(SensorSetting::Rate, true, true);
        assert_eq!((s.rate, s.timer), (130, 130));
        let mut a = Sensor::new(SensorTier::Advanced);
        a.step(SensorSetting::Rate, false, true);
        assert_eq!(a.rate, 5);
    }

    #[test]
    fn flow_values() {
        assert_eq!(flow(0, 0, 15), 0);
        assert_eq!(flow(1500, 0, 15), 1500);
        assert_eq!(flow(1500, 0, 7), 700);
        assert_eq!(flow(0, 1500, 15), 0);
        assert_eq!(flow(0, 1500, 0), 1500);
        assert_eq!(flow(100, 0, 1), 6);
        assert_eq!(flow(i64::MAX, 0, 15), i64::MAX);
        assert_eq!(flow(i64::MAX, 0, 1), i64::MAX / 15);
        assert_eq!(clamp_setting(-5, FLUID_FLOW_MAX), 0);
        assert_eq!(clamp_setting(1 << 40, FLUID_FLOW_MAX), i32::MAX as i64);
        assert_eq!(room(1000, 5, 400, 5), 600);
        assert_eq!(room(1000, 4, 400, 5), 1000);
        assert_eq!(flow_text(999_999), "999,999");
    }

    #[test]
    fn small_devices() {
        assert!(rain_active(true, false, true));
        assert!(rain_active(false, true, true));
        assert!(!rain_active(true, true, false));
        assert_eq!(dial_step(15, false), 0);
        assert_eq!(dial_step(0, true), 15);
        assert_eq!(dial_step(7, false), 8);
        assert_eq!(creative_rate_step(CREATIVE_DEFAULT, false), 10_000_000_000);
        assert_eq!(creative_rate_step(CREATIVE_DEFAULT, true), 100_000_000);
        assert_eq!(creative_rate_step(1, true), UNLIMITED);
        assert_eq!(creative_rate_step(UNLIMITED, false), 1);
        assert_eq!(creative_rate_step(10i64.pow(18), false), UNLIMITED);
        assert_eq!(creative_rate_step(UNLIMITED, true), 10i64.pow(18));
    }

    #[test]
    fn charging_station_rules() {
        assert_eq!(HolderMode::Charge.next(), HolderMode::Discharge);
        assert_eq!(HolderMode::Charge.prev(), HolderMode::Disabled);
        assert!(HolderMode::Charge.may_remove(true, false));
        assert!(!HolderMode::Charge.may_remove(false, false));
        assert!(HolderMode::Discharge.may_remove(false, true));
        assert!(!HolderMode::Buffer.may_remove(true, true));
        assert!(!HolderMode::Disabled.may_insert());
        assert!(feeds(HolderMode::Buffer, HolderMode::Charge));
        assert!(!feeds(HolderMode::Buffer, HolderMode::Buffer));
        assert!(feeds(HolderMode::Discharge, HolderMode::Buffer));
        assert_eq!(split_offer(1000, [300, 2000, 0, 2000], false), [300, 700, 0, 0]);
        assert_eq!(split_offer(1000, [300, 2000, 0, 2000], true), [250, 250, 0, 250]);
    }

    struct W {
        rain: bool,
        thunder: bool,
        time: i64,
        set: Option<(bool, bool, i32)>,
    }

    impl SkyWorld for W {
        fn raining(&self) -> bool {
            self.rain
        }
        fn thundering(&self) -> bool {
            self.thunder
        }
        fn day_time(&self) -> i64 {
            self.time
        }
        fn set_day_time(&mut self, t: i64) {
            self.time = t;
        }
        fn set_weather(&mut self, raining: bool, thundering: bool, duration: i32) {
            self.set = Some((raining, thundering, duration));
            self.rain = raining;
            self.thunder = thundering;
        }
        fn random_extra(&mut self) -> i32 {
            500
        }
    }

    #[test]
    fn sky_weather() {
        let mut w = W { rain: false, thunder: false, time: 1000, set: None };
        let mut ph = SkyPhase::Idle;
        let mut e = 300_000;
        assert_eq!(ph.request(SkyAction::Clear, &mut e, &w), Err(SkyRefusal::NothingToClear));
        assert_eq!(ph.request(SkyAction::Storm, &mut e, &w), Err(SkyRefusal::NotEnoughEnergy(384_000)));
        assert_eq!(ph.request(SkyAction::Rain, &mut e, &w), Ok(()));
        assert_eq!(e, 44_000);
        assert_eq!(ph.request(SkyAction::Noon, &mut e, &w), Err(SkyRefusal::Busy));
        for _ in 0..229 {
            ph.tick(&mut e, SKY_IO, &mut w);
        }
        assert!(w.set.is_none());
        ph.tick(&mut e, SKY_IO, &mut w);
        assert_eq!(w.set, Some((true, false, 12_500)));
        assert_eq!(ph, SkyPhase::Idle);
        assert_eq!(ph.request(SkyAction::Rain, &mut e, &w), Err(SkyRefusal::AlreadyRaining));
    }

    #[test]
    fn sky_time_skip() {
        assert_eq!(skip_target(1000, SkyAction::Noon), 5900);
        assert_eq!(skip_target(6000, SkyAction::Noon), 24_000 + 5900);
        assert_eq!(skip_target(24_000 + 5900, SkyAction::Noon), 24_000 + 5900);
        assert_eq!(skip_target(77, SkyAction::Skip24), 24_077);
        assert_eq!(skip_step(320, SKY_IO, 0, 100), None);
        assert_eq!(skip_step(1_000_000, SKY_IO, 0, 10_000), Some((50, 16_000)));
        assert_eq!(skip_step(1_000, SKY_IO, 0, 10_000), Some((3, 960)));
        assert_eq!(skip_step(1_000_000, SKY_IO, 0, 20), Some((20, 6_400)));
        let mut w = W { rain: false, thunder: false, time: 0, set: None };
        let mut ph = SkyPhase::Idle;
        let mut e = 8_000_000;
        ph.request(SkyAction::Noon, &mut e, &w).unwrap();
        // The wind-up: 100 ticks, nothing used, time unchanged.
        for _ in 0..100 {
            ph.tick(&mut e, SKY_IO, &mut w);
        }
        assert_eq!((w.time, e), (0, 8_000_000));
        assert_eq!(ph.show_p(), 1.0);
        ph.tick(&mut e, SKY_IO, &mut w);
        assert_eq!(w.time, 50);
        // 5900 ticks at 50 a tick: 118 ticks, then the wind-down.
        for _ in 0..117 {
            ph.tick(&mut e, SKY_IO, &mut w);
        }
        assert_eq!(w.time, 5900);
        assert_eq!(ph, SkyPhase::WindDown { p: 100 });
        assert_eq!(e, 8_000_000 - 5900 * 320);
        for _ in 0..100 {
            ph.tick(&mut e, SKY_IO, &mut w);
        }
        assert_eq!(ph, SkyPhase::Idle);
        // Stop during the wind-up winds down from where it got to.
        ph.request(SkyAction::Skip24, &mut e, &w).unwrap();
        for _ in 0..40 {
            ph.tick(&mut e, SKY_IO, &mut w);
        }
        ph.request(SkyAction::Stop, &mut e, &w).unwrap();
        assert_eq!(ph, SkyPhase::WindDown { p: 40 });
        assert_eq!(ph.request(SkyAction::Clear, &mut e, &w), Err(SkyRefusal::Busy));
    }

    #[test]
    fn sky_redstone_edges() {
        assert_eq!(sky_redstone(false, true, SkyAction::Clear), Some(SkyAction::Clear));
        assert_eq!(sky_redstone(true, false, SkyAction::Clear), None);
        assert_eq!(sky_redstone(true, false, SkyAction::Skip24), Some(SkyAction::Stop));
        assert_eq!(sky_redstone(true, true, SkyAction::Skip24), None);
        for (i, a) in SkyAction::REDSTONE.iter().enumerate() {
            assert_eq!(SkyAction::from_index(i as i32), Some(*a));
        }
        assert_eq!(SkyAction::from_index(11), None);
    }

    #[test]
    fn weather_show_numbers() {
        let (h, r, _, orb, e) = weather_show(20.0);
        assert_eq!((h, r, orb, e), (3.0, 0.0, 0.0, 0.0));
        let (h, r, _, orb, e) = weather_show(100.0);
        assert_eq!((h, r, orb, e), (3.0, 3.0, 1.0, 1.0));
        let (h, r, _, _, _) = weather_show(200.0);
        assert_eq!(h, 503.0);
        assert_eq!(r, 103.0);
    }
}
