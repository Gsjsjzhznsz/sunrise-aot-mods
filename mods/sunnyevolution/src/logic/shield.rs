//! The chestpiece shield (07 "Shield") and undying's trigger rules.

use super::config::Config;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shield {
    pub points: f64,
    pub capacity: f64,
    /// Recharge per tick.
    pub rate: f64,
    pub cooldown: f64,
    pub boost: f64,
    pub boost_ticks: u32,
    pub max_boost: f64,
    pub enabled: bool,
    /// Shield control's recovery delay in ticks.
    pub delay: f64,
    drain: f64,
    pub hit_flash: f32,
}

/// Damage the shield is asked about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DamageKind {
    /// Drowning, starving, in-wall, /kill, anything that bypasses invulnerability: never blocked.
    Unblockable,
    /// Environmental: the points cost per hit (fire 1, burning 0.5, lava 4, hot floor 1, cactus 1, cramming 0), /20.
    Environmental(f64),
    Normal { bypasses_armour: bool, magic: bool },
}

impl DamageKind {
    /// From a vanilla damage type id.
    pub fn of(id: &str, bypasses_armour: bool, magic: bool, bypasses_invul: bool) -> DamageKind {
        if bypasses_invul {
            return DamageKind::Unblockable;
        }
        match id {
            "minecraft:drown" | "minecraft:starve" | "minecraft:in_wall" | "minecraft:generic_kill" | "minecraft:out_of_world" => DamageKind::Unblockable,
            "minecraft:in_fire" | "minecraft:campfire" => DamageKind::Environmental(1.0),
            "minecraft:on_fire" => DamageKind::Environmental(0.5),
            "minecraft:lava" => DamageKind::Environmental(4.0),
            "minecraft:hot_floor" => DamageKind::Environmental(1.0),
            "minecraft:cactus" => DamageKind::Environmental(1.0),
            "minecraft:cramming" => DamageKind::Environmental(0.0),
            _ => DamageKind::Normal { bypasses_armour, magic },
        }
    }
}

/// The outcome of a hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    /// Cancelled entirely.
    Blocked,
    /// This much passes through.
    Through(f32),
    /// The shield had nothing to do with it.
    Untouched,
}

impl Shield {
    /// Server tick: `energy` = the item's stored energy, returns energy to take.
    pub fn tick(&mut self, c: &Config, energy: i64) -> i64 {
        let mut cost = 0.0f64;
        self.points = self.points.min(self.capacity);
        if self.enabled && self.points > 0.0 {
            if energy > 0 {
                self.drain += self.points * self.points * c.shield_upkeep_factor;
            } else {
                self.points = (self.points - self.capacity / 1200.0).max(0.0);
            }
        }
        if self.boost_ticks > 0 {
            self.boost_ticks -= 1;
            if self.boost_ticks == 0 {
                self.boost = 0.0;
            }
        }
        let mut avail = energy as f64 - self.drain.floor();
        if self.cooldown > 0.0 {
            self.cooldown = (self.cooldown - if self.enabled { 1.0 } else { 1.25 }).max(0.0);
        } else if self.points < self.capacity && self.rate > 0.0 && avail > 0.0 {
            let r = if self.enabled { self.rate } else { self.rate * 1.25 };
            let mut add = r.min(self.capacity - self.points);
            let per_point = (r * c.energy_per_shield_point as f64).max(c.energy_per_shield_point as f64);
            // Energy moves in whole units: what can be paid, rounded down, buys add points (T-SH-2: 40 E, 40/8192).
            let paid = (add * per_point).min(avail).floor();
            add = paid / per_point;
            self.points += add;
            cost += add * per_point;
            avail -= add * per_point;
        }
        let _ = avail;
        let whole = self.drain.floor();
        self.drain -= whole;
        (whole + cost).round() as i64
    }

    /// The first check on incoming damage (before armour).
    pub fn attack(&mut self, kind: DamageKind, amount: f32) -> Block {
        if !self.enabled || self.capacity <= 0.0 && self.boost <= 0.0 {
            return Block::Untouched;
        }
        match kind {
            DamageKind::Unblockable => Block::Untouched,
            DamageKind::Environmental(v) => {
                let cost = v / 20.0;
                if self.points >= cost {
                    self.points -= cost;
                    self.cooldown = self.delay;
                    Block::Blocked
                } else {
                    Block::Untouched
                }
            }
            DamageKind::Normal { bypasses_armour, magic } => {
                let mut eff = amount as f64;
                if bypasses_armour {
                    eff *= 3.0;
                }
                if magic {
                    eff *= 2.0;
                }
                self.hit_flash = 1.0;
                self.cooldown = self.delay;
                if eff <= self.points + self.boost {
                    let from_boost = eff.min(self.boost);
                    self.boost -= from_boost;
                    self.points -= eff - from_boost;
                    Block::Blocked
                } else {
                    // Passes through (scaled back to the hit's own units).
                    let left = eff - (self.points + self.boost);
                    let scale = if eff > 0.0 { amount as f64 / eff } else { 1.0 };
                    self.points = 0.0;
                    self.boost = 0.0;
                    Block::Through((left * scale) as f32)
                }
            }
        }
    }

    /// Bubble alpha: (63 + 192 * hitFlash) * min(1, (P+B)/(0.1*C)).
    pub fn alpha(&self) -> f32 {
        if self.capacity <= 0.0 {
            return 0.0;
        }
        (63.0 + 192.0 * self.hit_flash) * ((self.points + self.boost) / (0.1 * self.capacity)).min(1.0) as f32
    }

    /// Hit sound pitch base: 0.7 + 0.3 * min(1, (P+B) / (0.1 * (C + maxBoost))).
    pub fn pitch(&self) -> f32 {
        let d = 0.1 * (self.capacity + self.max_boost);
        0.7 + 0.3 * if d > 0.0 { ((self.points + self.boost) / d).min(1.0) as f32 } else { 0.0 }
    }
}

/// Two or more shield controls equipped: the shield is disabled (C = P = 0).
pub fn conflict(controls: usize) -> bool {
    controls > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(points: f64, capacity: f64) -> Shield {
        Shield { points, capacity, enabled: true, delay: 400.0, ..Default::default() }
    }

    /// T-SH-1: P = 100: 5 E/t upkeep.
    #[test]
    fn t_sh_1_upkeep() {
        let mut sh = s(100.0, 100.0);
        assert_eq!(sh.tick(&Config::default(), 1_000_000), 5);
    }

    /// T-SH-2: C = 25 recharging at 0.1/s: 40 E per tick (8192 minimum per point basis) and 40/8192 points.
    #[test]
    fn t_sh_2_recharge() {
        let mut sh = s(0.0, 25.0);
        sh.rate = 0.1 / 20.0;
        let cost = sh.tick(&Config::default(), 1_000_000);
        assert_eq!(cost, 40);
        assert!((sh.points - 40.0 / 8192.0).abs() < 1e-12);
    }

    /// T-SH-3: P = 30, 10 magic: blocked, P = 10, cooldown 400.
    #[test]
    fn t_sh_3_magic() {
        let mut sh = s(30.0, 50.0);
        assert_eq!(sh.attack(DamageKind::Normal { bypasses_armour: false, magic: true }, 10.0), Block::Blocked);
        assert!((sh.points - 10.0).abs() < 1e-9);
        assert_eq!(sh.cooldown, 400.0);
    }

    /// T-SH-4: P = 5, 10 normal: 5 passes, P = 0.
    #[test]
    fn t_sh_4_through() {
        let mut sh = s(5.0, 50.0);
        assert_eq!(sh.attack(DamageKind::Normal { bypasses_armour: false, magic: false }, 10.0), Block::Through(5.0));
        assert_eq!(sh.points, 0.0);
    }

    /// T-SH-5/6: drowning never blocked; lava costs 0.2.
    #[test]
    fn t_sh_5_6_kinds() {
        let mut sh = s(50.0, 50.0);
        assert_eq!(sh.attack(DamageKind::of("minecraft:drown", true, false, false), 2.0), Block::Untouched);
        assert_eq!(sh.attack(DamageKind::of("minecraft:lava", false, false, false), 4.0), Block::Blocked);
        assert!((sh.points - 49.8).abs() < 1e-9);
    }

    /// T-SH-7: two controls conflict.
    #[test]
    fn t_sh_7_conflict() {
        assert!(conflict(2));
        assert!(!conflict(1));
    }

    /// T-SH-8: no energy, C = P = 1200: after 600 ticks P = 600.
    #[test]
    fn t_sh_8_decay() {
        let mut sh = s(1200.0, 1200.0);
        for _ in 0..600 {
            sh.tick(&Config::default(), 0);
        }
        assert!((sh.points - 600.0).abs() < 1e-6);
    }
}
