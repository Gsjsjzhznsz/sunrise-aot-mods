//! The Eclipse Warden fight (09): the warden crystals (positions, shields, the unstable state), the boss's shield,
//! healing and damage pipeline, its death sequence and rewards, the eclipse crystal block's rules, the boss bar's
//! numbers and the fight manager (summoning sequence, crystal re-counts, defeat). The attack phases live in
//! `warden_ai` and reach these rules through the `PhaseReaction` trait (immune phases, stationary phases, the
//! reactions to hits). Inputs are plain numbers and flags (the game resolves damage tags and entity lookups);
//! outputs are events.

use super::{Pos, Rng};

// ---------------------------------------------------------------------------------------------------------------
// Config (12-config.md "Warden fight / isle")
// ---------------------------------------------------------------------------------------------------------------

/// Warden fight options (12).
#[derive(Clone, Debug, PartialEq)]
pub struct WardenConfig {
    /// `wardenCrystalShield` (min 20)
    pub crystal_shield: f64,
    /// `wardenCrystalUnstableTicks`
    pub crystal_unstable_ticks: u32,
    /// `wardenHealth`
    pub health: f64,
    /// `wardenShield`
    pub shield: f64,
    /// `eclipseWeaponsBreakCrystalShield`
    pub eclipse_weapons_break_crystal_shield: bool,
    /// `eclipseShardDrops`
    pub shard_drops: u32,
    /// `eclipseCrystalExplosion` (our key, S47): the explosion when the eclipse crystal is broken after the fight.
    pub crystal_explosion: bool,
    /// `wardenChargeAttack` (Q29, the owner: the intended bite attack, default true).
    pub charge_attack: bool,
}

impl Default for WardenConfig {
    fn default() -> Self {
        WardenConfig {
            crystal_shield: 512.0,
            crystal_unstable_ticks: 200,
            health: 1000.0,
            shield: 16_000.0,
            eclipse_weapons_break_crystal_shield: true,
            shard_drops: 5,
            crystal_explosion: true,
            charge_attack: true,
        }
    }
}

impl WardenConfig {
    /// The crystal shield maximum (at least 20).
    pub fn crystal_max_shield(&self) -> f64 {
        self.crystal_shield.max(20.0)
    }
}

/// Fight constants (09).
pub const PROJECTILE_POWER: f64 = 15.0;
pub const CHARGE_DAMAGE: f64 = 150.0;
pub const COVER_FIRE_POWER: f64 = 15.0;

pub const CRYSTAL_COUNT: usize = 14;
pub const CRYSTAL_ANGLE_STEP: f64 = 0.45;
pub const CRYSTAL_RING_RADIUS: f64 = 90.0;
pub const CRYSTAL_HEIGHT: i32 = 40;
/// Crystal shield regeneration: full in 1200 ticks.
pub const CRYSTAL_REGEN_TICKS: f64 = 1200.0;
/// A destroyed crystal's explosion power (block-breaking), unless an explosion destroyed it.
pub const CRYSTAL_EXPLOSION_POWER: f64 = 10.0;
/// The warden's own hits on a shielded crystal count 10 %.
pub const WARDEN_HIT_SHARE: f64 = 0.1;
/// Unstable crystals flick their beam 1 tick in 3; stable ones pulse every 20 while recharging.
pub const FLICKER_EVERY: u64 = 3;
pub const RECHARGE_PULSE_EVERY: u64 = 20;
/// Warden shield regeneration: full in 200 ticks while a crystal lives.
pub const WARDEN_SHIELD_REGEN_TICKS: f64 = 200.0;
/// The warden heals 1 health on ticks divisible by 10 while it has a living healer; it re-picks 1 tick in 10.
pub const HEAL_EVERY: u64 = 10;
pub const HEALER_PICK_CHANCE: f64 = 0.1;
/// The healer crystal's destruction hurts the warden's head this much (explosion damage).
pub const HEALER_LOSS_DAMAGE: f64 = 20.0;
pub const HIT_COOLDOWN: u32 = 5;
pub const HIT_OVERRIDE: f64 = 1.1;
pub const PRE_SHIELD_CAP: f64 = 500.0;
pub const POST_SHIELD_CAP: f64 = 100.0;
pub const MIN_HEALTH_DAMAGE: f64 = 0.01;
/// The hurt flash after losing health (contact effects pause meanwhile).
pub const HURT_FLASH_TICKS: u32 = 10;
pub const DEATH_TICKS: u32 = 200;
pub const DEATH_RISE_PER_TICK: f64 = 0.1;
pub const DEATH_SPIN_PER_TICK: f64 = 20.0;
pub const DEATH_XP_TOTAL: u32 = 24_000;
/// XP: 8 % every 5 ticks after tick 150 (ticks 155..200, 10 times), plus 20 % at tick 200: 100 % in all.
pub const DEATH_XP_STEP: u32 = DEATH_XP_TOTAL * 8 / 100;
pub const DEATH_XP_FINAL: u32 = DEATH_XP_TOTAL * 20 / 100;
pub const DEATH_PARTICLES_FROM: u32 = 180;
/// The warden appears this far above the arena origin (the point the new crystals' beams aim at, 14).
pub const WARDEN_SPAWN_HEIGHT: i32 = 80;
/// The drake heart appears at the centre of O + 20 on defeat.
pub const DRAKE_HEART_HEIGHT: i32 = 20;
/// The eclipse crystal block (09).
pub const ECLIPSE_CRYSTAL_HARDNESS: f32 = 100.0;
pub const ECLIPSE_CRYSTAL_RESISTANCE: f32 = 4000.0;

/// The 14 warden crystal positions around an arena origin: crystal i at angle 0.45 i, 90 blocks out (truncated),
/// 40 blocks above.
pub fn crystal_positions(origin: Pos) -> [Pos; CRYSTAL_COUNT] {
    std::array::from_fn(|i| {
        let a = i as f64 * CRYSTAL_ANGLE_STEP;
        Pos::new(
            origin.x + (a.sin() * CRYSTAL_RING_RADIUS) as i32,
            origin.y + CRYSTAL_HEIGHT,
            origin.z + (a.cos() * CRYSTAL_RING_RADIUS) as i32,
        )
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Warden crystals
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct WardenCrystal {
    /// The obelisk position P (the entity stands at P + (0.5, 1, 0.5)).
    pub pos: Pos,
    pub shield: f64,
    pub max_shield: f64,
    /// Ticks left unstable (0 = stable).
    pub unstable: u32,
    pub alive: bool,
    /// From its appearance until the summoning sequence ends (09 "Fight start").
    pub invulnerable: bool,
    pub age: u64,
}

/// A hit on a warden crystal. `eclipse_tier` = the damage type is in `#sunnyevolution:eclipse_damage`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrystalHit {
    pub amount: f64,
    /// Caused by the warden itself (its projectiles, laser, contact).
    pub from_warden: bool,
    pub eclipse_tier: bool,
    pub explosion: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CrystalHitEffect {
    /// Nothing happens (stable and shielded with a plain hit: the recharge pulse plays; or invulnerable / gone).
    Ignored,
    /// The shield took `dealt`; this much is left.
    Shield { left: f64, dealt: f64 },
    /// The shield ran out: the crystal is gone; `explosion` = power of the block-breaking blast to set off.
    Destroyed { explosion: Option<f64>, dealt: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrystalHitOutcome {
    /// This hit made the crystal unstable (or restarted the timer).
    pub destabilised: bool,
    /// It was stable before: play `crystal_destabilize`.
    pub newly_unstable: bool,
    /// The shield was above 0: play `shield_strike` (pitch 0.5 + this fraction).
    pub strike: Option<f64>,
    /// A plain hit on a stable crystal: it shows its recharge pulse.
    pub pulse: bool,
    pub effect: CrystalHitEffect,
}

impl CrystalHitOutcome {
    fn nothing() -> Self {
        CrystalHitOutcome { destabilised: false, newly_unstable: false, strike: None, pulse: false, effect: CrystalHitEffect::Ignored }
    }
}

/// Per-tick crystal effects for the game to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrystalEvent {
    /// Unstable: 3 firework sparks this tick.
    Sparks,
    /// Unstable: the beam flicks to the arena centre (with the unstable sound).
    Flicker,
    /// Just became stable again (restore sound).
    Stabilised,
    /// Stable and recharging: a 20-tick beam pulse to the arena centre starts.
    RechargePulse,
}

impl WardenCrystal {
    pub fn new(pos: Pos, cfg: &WardenConfig) -> Self {
        let m = cfg.crystal_max_shield();
        WardenCrystal { pos, shield: m, max_shield: m, unstable: 0, alive: true, invulnerable: false, age: 0 }
    }

    pub fn is_unstable(&self) -> bool {
        self.unstable > 0
    }

    /// Damage rules (09 "Warden crystals"): while the shield is above 0, the warden's own hits make the crystal
    /// unstable and count 10 %; eclipse-tier hits (if enabled) make it unstable and count fully; any other hit counts
    /// fully only if it is already unstable, else nothing happens (its recharge pulse shows). The new shield is
    /// rounded down; at 0 the crystal is destroyed with a power-10 blast unless the damage was an explosion.
    pub fn hurt(&mut self, hit: CrystalHit, cfg: &WardenConfig) -> CrystalHitOutcome {
        if !self.alive || self.invulnerable || self.shield <= 0.0 {
            return CrystalHitOutcome::nothing();
        }
        let strike = Some((self.shield / self.max_shield).clamp(0.0, 1.0));
        let was_unstable = self.is_unstable();
        let eclipse = hit.eclipse_tier && cfg.eclipse_weapons_break_crystal_shield;
        let share = if hit.from_warden {
            WARDEN_HIT_SHARE
        } else if eclipse || was_unstable {
            1.0
        } else {
            return CrystalHitOutcome { strike, pulse: true, ..CrystalHitOutcome::nothing() };
        };
        let destabilised = hit.from_warden || eclipse;
        if destabilised {
            self.unstable = cfg.crystal_unstable_ticks.max(1);
        }
        let mut out = CrystalHitOutcome { destabilised, newly_unstable: destabilised && !was_unstable, strike, ..CrystalHitOutcome::nothing() };
        let dealt = (hit.amount * share).max(0.0);
        self.shield = (self.shield - dealt).floor();
        out.effect = if self.shield <= 0.0 {
            self.shield = 0.0;
            self.alive = false;
            CrystalHitEffect::Destroyed { explosion: (!hit.explosion).then_some(CRYSTAL_EXPLOSION_POWER), dealt }
        } else {
            CrystalHitEffect::Shield { left: self.shield, dealt }
        };
        out
    }

    /// One server tick.
    pub fn tick(&mut self) -> Vec<CrystalEvent> {
        let mut ev = Vec::new();
        if !self.alive {
            return ev;
        }
        self.age += 1;
        if self.unstable > 0 {
            self.unstable -= 1;
            ev.push(CrystalEvent::Sparks);
            if self.age % FLICKER_EVERY == 0 {
                ev.push(CrystalEvent::Flicker);
            }
            if self.unstable == 0 {
                ev.push(CrystalEvent::Stabilised);
            }
        } else {
            self.shield = (self.shield + self.max_shield / CRYSTAL_REGEN_TICKS).min(self.max_shield);
            if self.shield < self.max_shield && self.age % RECHARGE_PULSE_EVERY == 0 {
                ev.push(CrystalEvent::RechargePulse);
            }
        }
        ev
    }

    /// Shield render alpha (14): 1.5 x shield / max, none when empty.
    pub fn shield_alpha(&self) -> f32 {
        if self.shield <= 0.0 { 0.0 } else { (1.5 * self.shield / self.max_shield) as f32 }
    }

    /// The entity's position (top centre of the obelisk position).
    pub fn entity_pos(&self) -> [f64; 3] {
        [self.pos.x as f64 + 0.5, self.pos.y as f64 + 1.0, self.pos.z as f64 + 0.5]
    }
}

/// The living crystal nearest the warden, at any distance (the one that heals it and shows the healing beam).
pub fn nearest_healer(warden: (f64, f64, f64), crystals: &[WardenCrystal]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, c) in crystals.iter().enumerate().filter(|(_, c)| c.alive) {
        let [x, y, z] = c.entity_pos();
        let (dx, dy, dz) = (x - warden.0, y - warden.1, z - warden.2);
        let d2 = dx * dx + dy * dy + dz * dz;
        if best.is_none_or(|(_, b)| d2 < b) {
            best = Some((i, d2));
        }
    }
    best.map(|(i, _)| i)
}

// ---------------------------------------------------------------------------------------------------------------
// The warden
// ---------------------------------------------------------------------------------------------------------------

/// A hit on the warden, as the game sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WardenHit {
    pub amount: f64,
    /// Caused by the warden itself.
    pub from_warden: bool,
    /// Caused (directly or indirectly) by a player.
    pub player: bool,
    pub explosion: bool,
    /// Hit the head part (other parts take damage / 4 + min(damage, 1)).
    pub head: bool,
}

/// What the current attack phase does with hits (09 "Phase loop", "Stationary phases", "Immune phases").
pub trait PhaseReaction {
    /// Every hit that reaches the phase (also those blocked by the crystals), with the warden's shield before it.
    fn on_hit(&mut self, _hit: &WardenHit, _blocked_by_crystals: bool, _shield: f64) {}
    /// Immune phases turn every hit's damage to 0 after the hit cooldown check.
    fn immune(&self) -> bool {
        false
    }
    /// Lethal damage in a stationary phase kills on the spot (no dying flight).
    fn stationary(&self) -> bool {
        false
    }
}

/// A phase that changes nothing (tests, and before the AI exists).
pub struct NoPhase;
impl PhaseReaction for NoPhase {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WardenHitResult {
    /// Crystals alive: blocked entirely.
    Blocked,
    /// Dying, self-inflicted, hit cooldown, or too small.
    Ignored,
    /// An immune phase: the damage became 0.
    Immune,
    /// The shield took everything that would have reached health (or the source cannot hurt health).
    Shielded { shield: f64 },
    /// Health lost.
    Damaged { amount: f64 },
    /// Lethal outside a stationary phase: health is 1 and the Dying phase (flight to O + 15) starts.
    Dying,
    /// Lethal in a stationary phase: the death animation starts where it is.
    Killed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warden {
    pub health: f64,
    pub max_health: f64,
    pub shield: f64,
    pub max_shield: f64,
    /// Hit cooldown ticks left and the hit that started it.
    pub hurt_cooldown: u32,
    pub last_hit: f64,
    /// Ticks of the red hurt flash left.
    pub hurt_flash: u32,
    /// The Dying phase (flying to its resting point at 1 health).
    pub dying_flight: bool,
    /// Death animation ticks (Some while the animation runs).
    pub death_ticks: Option<u32>,
    pub age: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WardenEvent {
    /// Death tick 1: the vanilla dragon death sound (global level event).
    DeathSound,
    /// Drop this many experience points at the warden.
    Xp(u32),
    /// Death ticks 180..200: huge explosion emitter this tick.
    DeathBlast,
    /// The animation is over: dust shower (01), drake heart, the eclipse crystal becomes breakable, remove it.
    Died,
}

impl Warden {
    /// A new warden: full health, shield 0 (09 "Summoning the warden").
    pub fn new(cfg: &WardenConfig) -> Self {
        Warden {
            health: cfg.health,
            max_health: cfg.health,
            shield: 0.0,
            max_shield: cfg.shield,
            hurt_cooldown: 0,
            last_hit: 0.0,
            hurt_flash: 0,
            dying_flight: false,
            death_ticks: None,
            age: 0,
        }
    }

    /// In the Dying phase or the death animation: hits are ignored.
    pub fn dying(&self) -> bool {
        self.dying_flight || self.death_ticks.is_some()
    }

    /// The damage pipeline (09 "The warden").
    pub fn hurt(&mut self, hit: WardenHit, crystals_alive: usize, phase: &mut dyn PhaseReaction) -> WardenHitResult {
        if crystals_alive > 0 {
            phase.on_hit(&hit, true, self.shield);
            return WardenHitResult::Blocked;
        }
        if self.dying() || hit.from_warden {
            return WardenHitResult::Ignored;
        }
        if self.hurt_cooldown > 0 && hit.amount < HIT_OVERRIDE * self.last_hit {
            return WardenHitResult::Ignored;
        }
        self.hurt_cooldown = HIT_COOLDOWN;
        self.last_hit = hit.amount;
        phase.on_hit(&hit, false, self.shield);
        if phase.immune() {
            return WardenHitResult::Immune;
        }
        let mut d = hit.amount.min(PRE_SHIELD_CAP);
        if d <= 0.0 {
            return WardenHitResult::Ignored;
        }
        let absorbed = d.min(self.shield);
        self.shield -= absorbed;
        d -= absorbed;
        d = d.min(POST_SHIELD_CAP);
        if !hit.head {
            d = d / 4.0 + d.min(1.0);
        }
        if !(hit.player || hit.explosion) || d < MIN_HEALTH_DAMAGE {
            return if absorbed > 0.0 { WardenHitResult::Shielded { shield: self.shield } } else { WardenHitResult::Ignored };
        }
        self.hurt_flash = HURT_FLASH_TICKS;
        if d >= self.health {
            if phase.stationary() {
                self.start_death();
                return WardenHitResult::Killed;
            }
            self.health = 1.0;
            self.dying_flight = true;
            return WardenHitResult::Dying;
        }
        self.health -= d;
        WardenHitResult::Damaged { amount: d }
    }

    /// Health 0 and the 200-tick death animation from now (the Dying phase arrived, or a stationary kill).
    pub fn start_death(&mut self) {
        self.health = 0.0;
        self.dying_flight = false;
        if self.death_ticks.is_none() {
            self.death_ticks = Some(0);
        }
    }

    /// One server tick. `crystals_alive` = live warden crystals; `healer` = it has a living healer;
    /// `mob_loot` = the doMobLoot rule.
    pub fn tick(&mut self, crystals_alive: usize, healer: bool, mob_loot: bool) -> Vec<WardenEvent> {
        let mut ev = Vec::new();
        self.age += 1;
        if let Some(t) = self.death_ticks.as_mut() {
            *t += 1;
            let t = *t;
            if t == 1 {
                ev.push(WardenEvent::DeathSound);
            }
            if t > 150 && t % 5 == 0 && t < DEATH_TICKS && mob_loot {
                ev.push(WardenEvent::Xp(DEATH_XP_STEP));
            }
            if t >= DEATH_PARTICLES_FROM {
                ev.push(WardenEvent::DeathBlast);
            }
            if t == DEATH_TICKS {
                if mob_loot {
                    ev.push(WardenEvent::Xp(DEATH_XP_STEP + DEATH_XP_FINAL));
                }
                ev.push(WardenEvent::Died);
            }
            return ev;
        }
        if self.hurt_cooldown > 0 {
            self.hurt_cooldown -= 1;
        }
        if self.hurt_flash > 0 {
            self.hurt_flash -= 1;
        }
        if crystals_alive > 0 {
            self.shield = (self.shield + self.max_shield / WARDEN_SHIELD_REGEN_TICKS).min(self.max_shield);
        }
        if healer && self.age % HEAL_EVERY == 0 && !self.dying_flight {
            self.health = (self.health + 1.0).min(self.max_health);
        }
        ev
    }

    /// Death pose at the current death tick: (blocks risen, degrees spun).
    pub fn death_pose(&self) -> (f64, f64) {
        let t = self.death_ticks.unwrap_or(0) as f64;
        (t * DEATH_RISE_PER_TICK, t * DEATH_SPIN_PER_TICK)
    }

    /// Shield layer (14): cyan alpha 2 while immune, else red alpha 1.5 x shield / max; None when not drawn.
    pub fn shield_layer(&self, immune: bool) -> Option<((f32, f32, f32), f32)> {
        if immune {
            Some(((0.0, 1.0, 1.0), 2.0))
        } else if self.shield > 0.0 && self.max_shield > 0.0 {
            Some(((1.0, 0.0, 0.0), (1.5 * self.shield / self.max_shield) as f32))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Boss bar
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarColour {
    Red,
    Purple,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossBar {
    pub health: f32,
    pub shield: f32,
    /// Purple while the shield is above 0, red otherwise.
    pub colour: BarColour,
    /// Remaining crystals ("xN" icon).
    pub crystals: u32,
    /// Shield bar cyan while immune, red otherwise.
    pub immune: bool,
}

pub fn boss_bar(w: &Warden, crystals_alive: usize, immune: bool) -> BossBar {
    let frac = |a: f64, b: f64| if b > 0.0 { (a / b).clamp(0.0, 1.0) as f32 } else { 0.0 };
    BossBar {
        health: frac(w.health, w.max_health),
        shield: frac(w.shield, w.max_shield),
        colour: if w.shield > 0.0 { BarColour::Purple } else { BarColour::Red },
        crystals: crystals_alive as u32,
        immune,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The eclipse crystal block
// ---------------------------------------------------------------------------------------------------------------

/// Whether mining may progress (break progress -1 while the warden is undefeated).
pub fn crystal_block_breakable(defeated: bool) -> bool {
    defeated
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrystalBlockBreak {
    /// Broken before the warden was defeated (creative): put it back next tick.
    Restore,
    /// Drop `shards` eclipse shards, remove the part blocks, maybe explode.
    Shatter { shards: u32, explode: bool },
}

/// Breaking the eclipse crystal. `moved` = it is not at its isle's centre (placed by hand elsewhere).
pub fn crystal_block_broken(defeated: bool, moved: bool, cfg: &WardenConfig) -> CrystalBlockBreak {
    if !defeated {
        CrystalBlockBreak::Restore
    } else {
        CrystalBlockBreak::Shatter { shards: cfg.shard_drops, explode: cfg.crystal_explosion && !moved }
    }
}

/// The explosion power when the eclipse crystal shatters (09 "second pass"; our pick S47).
pub const CRYSTAL_BLOCK_EXPLOSION_POWER: f32 = 10.0;

/// Placing an eclipse crystal by hand in survival kills the placer ("implosion" damage).
pub fn crystal_placement_kills(survival: bool) -> bool {
    survival
}

// ---------------------------------------------------------------------------------------------------------------
// Fight manager (09 "Fight manager and fight start")
// ---------------------------------------------------------------------------------------------------------------

/// The summoning sequence and the fight's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FightStage {
    /// Generated: waiting for a player within 15 blocks of O + 15.
    Waiting,
    /// The roars (70 ticks).
    Preparing(u32),
    /// One crystal every 15 ticks (`next` = the next crystal index).
    Raising { t: u32, next: usize },
    /// The roars over O + 80; at tick 50 the warden appears.
    Summoning(u32),
    Active,
    Defeated,
}

impl FightStage {
    pub fn id(self) -> (u8, u32, u32) {
        match self {
            FightStage::Waiting => (0, 0, 0),
            FightStage::Preparing(t) => (1, t, 0),
            FightStage::Raising { t, next } => (2, t, next as u32),
            FightStage::Summoning(t) => (3, t, 0),
            FightStage::Active => (4, 0, 0),
            FightStage::Defeated => (5, 0, 0),
        }
    }
    pub fn from_id(k: u8, t: u32, n: u32) -> FightStage {
        match k {
            1 => FightStage::Preparing(t),
            2 => FightStage::Raising { t, next: (n as usize).min(CRYSTAL_COUNT) },
            3 => FightStage::Summoning(t),
            4 => FightStage::Active,
            5 => FightStage::Defeated,
            _ => FightStage::Waiting,
        }
    }
    /// The boss bar shows from the end of "waiting" until the defeat.
    pub fn bar_visible(self) -> bool {
        !matches!(self, FightStage::Waiting | FightStage::Defeated)
    }
}

pub const TRIGGER_RADIUS: i64 = 15;
pub const TRIGGER_HEIGHT: i32 = 15;
pub const PREPARE_TICKS: u32 = 70;
pub const RAISE_EVERY: u32 = 15;
pub const SUMMON_TICKS: u32 = 50;
pub const TRACK_RADIUS: f64 = 250.0;
pub const CHUNK_RADIUS: i32 = 12;
pub const RECOUNT_EVERY: u64 = 100;

#[derive(Clone, Debug, PartialEq)]
pub enum FightEvent {
    /// The vanilla dragon summon roar (growl, volume 64) at this point.
    Roar([f64; 3]),
    /// Clear the 21-cube around `pos`, build its obelisk (eclipse::obelisk), set charged obsidian at `pos` and spawn
    /// the (invulnerable) crystal entity at its top centre, beam to O + 80.
    SpawnCrystal { index: usize, pos: Pos },
    /// The warden appears here (O + 80, a random heading), shield 0, full health; the crystals become vulnerable.
    SpawnWarden { pos: Pos, yaw: f32 },
    Crystal { index: usize, event: CrystalEvent },
    CrystalDestroyed { index: usize, explosion: Option<f64> },
    Warden(WardenEvent),
    /// The fight is won: boss bar hidden, the eclipse crystal can be mined, the drake heart at O + 20.
    Defeated,
}

/// One isle's fight: started at the eclipse crystal (the arena origin O).
#[derive(Clone, Debug, PartialEq)]
pub struct Fight {
    pub origin: Pos,
    pub stage: FightStage,
    pub crystals: Vec<WardenCrystal>,
    pub warden: Option<Warden>,
    /// The crystal currently healing the warden.
    pub healer: Option<usize>,
    pub ticks: u64,
}

impl Fight {
    pub fn new(origin: Pos) -> Self {
        Fight { origin, stage: FightStage::Waiting, crystals: Vec::new(), warden: None, healer: None, ticks: 0 }
    }

    /// The trigger point O + 15.
    pub fn trigger_point(&self) -> Pos {
        self.origin + Pos::new(0, TRIGGER_HEIGHT, 0)
    }

    /// Whether a player's block position starts the fight (within 15 blocks of O + 15, inclusive).
    pub fn triggers(&self, player_block: Pos) -> bool {
        player_block.dist_sq(self.trigger_point()) <= TRIGGER_RADIUS * TRIGGER_RADIUS
    }

    pub fn crystals_alive(&self) -> usize {
        self.crystals.iter().filter(|c| c.alive).count()
    }

    pub fn defeated(&self) -> bool {
        self.stage == FightStage::Defeated
    }

    /// The summoning sequence, one tick, while players are tracked. `trigger` = some tracked player is within
    /// the trigger range this tick (checked by the sequence every 20 ticks); `rng` rolls the warden's heading.
    pub fn tick_summoning(&mut self, trigger: bool, cfg: &WardenConfig, rng: &mut Rng) -> Vec<FightEvent> {
        let mut ev = Vec::new();
        let o = self.origin;
        let roar_low = [o.x as f64 + 0.5, 128.0, o.z as f64 + 0.5];
        let above = [o.x as f64 + 0.5, (o.y + WARDEN_SPAWN_HEIGHT) as f64, o.z as f64 + 0.5];
        self.stage = match self.stage {
            FightStage::Waiting => {
                self.ticks += 1;
                if self.ticks % 20 == 0 && trigger { FightStage::Preparing(0) } else { FightStage::Waiting }
            }
            FightStage::Preparing(t) => {
                if matches!(t, 0 | 20 | 21 | 22 | 65..=69) {
                    ev.push(FightEvent::Roar(roar_low));
                }
                if t >= PREPARE_TICKS { FightStage::Raising { t: 0, next: 0 } } else { FightStage::Preparing(t + 1) }
            }
            FightStage::Raising { t, next } => {
                if t % RAISE_EVERY == 0 {
                    if next < CRYSTAL_COUNT {
                        let pos = crystal_positions(o)[next];
                        if self.crystals.len() <= next {
                            let mut c = WardenCrystal::new(pos, cfg);
                            c.invulnerable = true;
                            self.crystals.push(c);
                        }
                        ev.push(FightEvent::SpawnCrystal { index: next, pos });
                        FightStage::Raising { t: t + 1, next: next + 1 }
                    } else {
                        FightStage::Summoning(0)
                    }
                } else {
                    FightStage::Raising { t: t + 1, next }
                }
            }
            FightStage::Summoning(t) => {
                if matches!(t, 0..=4 | 30..=49) {
                    ev.push(FightEvent::Roar(above));
                }
                if t >= SUMMON_TICKS {
                    for c in &mut self.crystals {
                        c.invulnerable = false;
                    }
                    self.warden = Some(Warden::new(cfg));
                    ev.push(FightEvent::SpawnWarden { pos: o + Pos::new(0, WARDEN_SPAWN_HEIGHT, 0), yaw: (rng.f64() * 360.0) as f32 });
                    FightStage::Active
                } else {
                    FightStage::Summoning(t + 1)
                }
            }
            s => s,
        };
        ev
    }

    pub fn hurt_crystal(&mut self, index: usize, hit: CrystalHit, cfg: &WardenConfig) -> Option<CrystalHitOutcome> {
        self.crystals.get_mut(index).map(|c| c.hurt(hit, cfg))
    }

    /// A crystal is gone: whether it was the warden's healer (the warden then takes 20 explosion damage on its head,
    /// through `hurt_warden` so the phase reaction runs).
    pub fn crystal_destroyed(&mut self, index: usize) -> bool {
        if self.healer == Some(index) {
            self.healer = None;
            true
        } else {
            false
        }
    }

    pub fn hurt_warden(&mut self, hit: WardenHit, phase: &mut dyn PhaseReaction) -> WardenHitResult {
        let alive = self.crystals_alive();
        match self.warden.as_mut() {
            Some(w) => w.hurt(hit, alive, phase),
            None => WardenHitResult::Ignored,
        }
    }

    /// One server tick of an active fight; `warden_pos` = the warden entity's position (for the healer).
    pub fn tick(&mut self, warden_pos: (f64, f64, f64), mob_loot: bool, rng: &mut Rng) -> Vec<FightEvent> {
        let mut ev = Vec::new();
        if self.stage != FightStage::Active {
            return ev;
        }
        self.ticks += 1;
        for (index, c) in self.crystals.iter_mut().enumerate() {
            for e in c.tick() {
                ev.push(FightEvent::Crystal { index, event: e });
            }
        }
        if self.healer.is_some_and(|h| !self.crystals.get(h).is_some_and(|c| c.alive)) {
            self.healer = None;
        }
        if rng.f64() < HEALER_PICK_CHANCE {
            self.healer = nearest_healer(warden_pos, &self.crystals);
        }
        let alive = self.crystals_alive();
        let healer = self.healer.is_some();
        if let Some(w) = self.warden.as_mut() {
            for e in w.tick(alive, healer, mob_loot) {
                ev.push(FightEvent::Warden(e));
                if e == WardenEvent::Died {
                    self.stage = FightStage::Defeated;
                    ev.push(FightEvent::Defeated);
                }
            }
        }
        if self.stage == FightStage::Defeated {
            self.warden = None;
            self.healer = None;
        }
        ev
    }

    /// Record a crystal hit's outcome as fight events (convenience for the game side).
    pub fn crystal_hit_events(index: usize, out: &CrystalHitOutcome) -> Vec<FightEvent> {
        match out.effect {
            CrystalHitEffect::Destroyed { explosion, .. } => vec![FightEvent::CrystalDestroyed { index, explosion }],
            _ => Vec::new(),
        }
    }

    pub fn boss_bar(&self, immune: bool) -> Option<BossBar> {
        self.warden.as_ref().map(|w| boss_bar(w, self.crystals_alive(), immune))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> WardenConfig {
        WardenConfig::default()
    }

    fn player(amount: f64) -> WardenHit {
        WardenHit { amount, player: true, head: true, ..Default::default() }
    }

    fn full(w: &mut Warden) {
        w.shield = w.max_shield;
    }

    #[test]
    fn crystal_ring() {
        let o = Pos::new(10_000, 80, 0);
        let p = crystal_positions(o);
        assert_eq!(p[0], Pos::new(10_000, 120, 90));
        // i = 1: sin(0.45) * 90 = 39.15 -> 39, cos(0.45) * 90 = 81.04 -> 81.
        assert_eq!(p[1], Pos::new(10_039, 120, 81));
        for q in p {
            let (dx, dz) = ((q.x - o.x) as f64, (q.z - o.z) as f64);
            assert!((dx * dx + dz * dz).sqrt() <= 90.0 && (dx * dx + dz * dz).sqrt() > 88.0);
            assert_eq!(q.y, 120);
        }
        let mut v = p.to_vec();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), 14);
    }

    #[test]
    fn crystal_shield_rules() {
        let c = cfg();
        let mut k = WardenCrystal::new(Pos::new(0, 0, 0), &c);
        assert_eq!(k.shield, 512.0);
        // Plain player damage on a stable shielded crystal: nothing but the strike sound and the recharge pulse.
        let o = k.hurt(CrystalHit { amount: 100.0, ..Default::default() }, &c);
        assert_eq!(o.effect, CrystalHitEffect::Ignored);
        assert!(o.pulse && !o.destabilised && o.strike == Some(1.0));
        assert_eq!(k.shield, 512.0);
        // The warden's own hit destabilises and counts 10 % (rounded down): 512 - 12.5 = 499.5 -> 499.
        let o = k.hurt(CrystalHit { amount: 125.0, from_warden: true, ..Default::default() }, &c);
        assert!(o.destabilised && o.newly_unstable);
        assert_eq!(o.effect, CrystalHitEffect::Shield { left: 499.0, dealt: 12.5 });
        assert_eq!(k.unstable, 200);
        // A repeat warden hit restarts the timer but is not "newly" unstable.
        k.unstable = 50;
        let o = k.hurt(CrystalHit { amount: 10.0, from_warden: true, ..Default::default() }, &c);
        assert!(o.destabilised && !o.newly_unstable);
        assert_eq!((k.unstable, k.shield), (200, 498.0));
        // Unstable: player hits count 1:1.
        assert_eq!(k.hurt(CrystalHit { amount: 98.0, ..Default::default() }, &c).effect, CrystalHitEffect::Shield { left: 400.0, dealt: 98.0 });
        // Lethal: destroyed with a power-10 blast, unless the damage was an explosion.
        let mut k2 = k.clone();
        let o = k.hurt(CrystalHit { amount: 400.0, ..Default::default() }, &c);
        assert_eq!(o.effect, CrystalHitEffect::Destroyed { explosion: Some(10.0), dealt: 400.0 });
        assert!(!k.alive);
        let o = k2.hurt(CrystalHit { amount: 1000.0, explosion: true, ..Default::default() }, &c);
        assert_eq!(o.effect, CrystalHitEffect::Destroyed { explosion: None, dealt: 1000.0 });
        // Dead crystals ignore hits.
        assert_eq!(k.hurt(CrystalHit { amount: 1.0, from_warden: true, ..Default::default() }, &c), CrystalHitOutcome::nothing());
        // Invulnerable (summoning) crystals too.
        let mut k3 = WardenCrystal::new(Pos::default(), &c);
        k3.invulnerable = true;
        assert_eq!(k3.hurt(CrystalHit { amount: 50.0, eclipse_tier: true, ..Default::default() }, &c), CrystalHitOutcome::nothing());
    }

    #[test]
    fn eclipse_weapons_and_option() {
        let mut c = cfg();
        let mut k = WardenCrystal::new(Pos::default(), &c);
        let o = k.hurt(CrystalHit { amount: 50.0, eclipse_tier: true, ..Default::default() }, &c);
        assert!(o.destabilised);
        assert_eq!(o.effect, CrystalHitEffect::Shield { left: 462.0, dealt: 50.0 });
        c.eclipse_weapons_break_crystal_shield = false;
        let mut k = WardenCrystal::new(Pos::default(), &c);
        let o = k.hurt(CrystalHit { amount: 50.0, eclipse_tier: true, ..Default::default() }, &c);
        assert!(!o.destabilised && o.pulse);
        assert_eq!(o.effect, CrystalHitEffect::Ignored);
        c.crystal_shield = 5.0;
        assert_eq!(WardenCrystal::new(Pos::default(), &c).max_shield, 20.0);
    }

    #[test]
    fn crystal_ticks() {
        let c = cfg();
        let mut k = WardenCrystal::new(Pos::default(), &c);
        k.shield = 0.0001;
        for _ in 0..1200 {
            k.tick();
        }
        assert!((k.shield - 512.0).abs() < 1e-6);
        k.shield = 100.0;
        k.age = 19;
        assert_eq!(k.tick(), vec![CrystalEvent::RechargePulse]);
        k.hurt(CrystalHit { amount: 0.0, from_warden: true, ..Default::default() }, &c);
        let s = k.shield;
        let mut flickers = 0;
        let mut last = Vec::new();
        for _ in 0..200 {
            last = k.tick();
            assert!(last.contains(&CrystalEvent::Sparks));
            flickers += last.contains(&CrystalEvent::Flicker) as u32;
        }
        assert_eq!(k.shield, s);
        assert!((66..=67).contains(&flickers));
        assert!(last.contains(&CrystalEvent::Stabilised));
        assert!(!k.is_unstable());
        k.tick();
        assert!(k.shield > s);
    }

    #[test]
    fn warden_blocked_while_crystals_live() {
        struct Count(u32);
        impl PhaseReaction for Count {
            fn on_hit(&mut self, _: &WardenHit, blocked: bool, _: f64) {
                assert!(blocked);
                self.0 += 1;
            }
        }
        let mut w = Warden::new(&cfg());
        full(&mut w);
        let mut ph = Count(0);
        assert_eq!(w.hurt(player(400.0), 3, &mut ph), WardenHitResult::Blocked);
        assert_eq!(ph.0, 1);
        assert_eq!((w.health, w.shield), (1000.0, 16_000.0));
    }

    #[test]
    fn warden_spawns_with_no_shield() {
        let w = Warden::new(&cfg());
        assert_eq!((w.health, w.shield, w.max_shield), (1000.0, 0.0, 16_000.0));
    }

    #[test]
    fn warden_damage_pipeline() {
        let c = cfg();
        let mut w = Warden::new(&c);
        full(&mut w);
        assert_eq!(w.hurt(player(800.0), 0, &mut NoPhase), WardenHitResult::Shielded { shield: 15_500.0 });
        // Cooldown: under 1.1 x 800 is ignored; 881 gets through (and applies fully, capped to 500).
        assert_eq!(w.hurt(player(870.0), 0, &mut NoPhase), WardenHitResult::Ignored);
        assert_eq!(w.hurt(player(881.0), 0, &mut NoPhase), WardenHitResult::Shielded { shield: 15_000.0 });
        for _ in 0..5 {
            w.tick(0, false, true);
        }
        w.shield = 300.0;
        assert_eq!(w.hurt(player(500.0), 0, &mut NoPhase), WardenHitResult::Damaged { amount: 100.0 });
        assert_eq!((w.health, w.hurt_flash), (900.0, 10));
        for _ in 0..5 {
            w.tick(0, false, true);
        }
        let body = WardenHit { amount: 40.0, player: true, head: false, ..Default::default() };
        assert_eq!(w.hurt(body, 0, &mut NoPhase), WardenHitResult::Damaged { amount: 11.0 });
        for _ in 0..5 {
            w.tick(0, false, true);
        }
        let mob = WardenHit { amount: 20.0, head: true, ..Default::default() };
        assert_eq!(w.hurt(mob, 0, &mut NoPhase), WardenHitResult::Ignored);
        for _ in 0..5 {
            w.tick(0, false, true);
        }
        let boom = WardenHit { amount: 20.0, explosion: true, head: true, ..Default::default() };
        assert_eq!(w.hurt(boom, 0, &mut NoPhase), WardenHitResult::Damaged { amount: 20.0 });
        let own = WardenHit { amount: 50.0, from_warden: true, player: true, head: true, ..Default::default() };
        assert_eq!(w.hurt(own, 0, &mut NoPhase), WardenHitResult::Ignored);
    }

    #[test]
    fn immune_phase_zeroes_damage() {
        struct Immune(u32);
        impl PhaseReaction for Immune {
            fn on_hit(&mut self, _: &WardenHit, _: bool, _: f64) {
                self.0 += 1;
            }
            fn immune(&self) -> bool {
                true
            }
        }
        let mut w = Warden::new(&cfg());
        let mut ph = Immune(0);
        assert_eq!(w.hurt(player(60.0), 0, &mut ph), WardenHitResult::Immune);
        assert_eq!((w.health, ph.0), (1000.0, 1));
        // The cooldown check comes first.
        assert_eq!(w.hurt(player(10.0), 0, &mut ph), WardenHitResult::Ignored);
        assert_eq!(ph.0, 1);
    }

    #[test]
    fn lethal_and_death_sequence() {
        let c = cfg();
        let mut w = Warden::new(&c);
        w.health = 50.0;
        assert_eq!(w.hurt(player(80.0), 0, &mut NoPhase), WardenHitResult::Dying);
        assert_eq!(w.health, 1.0);
        assert!(w.dying() && w.death_ticks.is_none());
        assert_eq!(w.hurt(player(1000.0), 0, &mut NoPhase), WardenHitResult::Ignored);
        w.start_death();
        let mut xp = 0;
        let mut blasts = 0;
        let mut died_at = 0;
        let mut sound = 0;
        for t in 1..=200 {
            for e in w.tick(0, false, true) {
                match e {
                    WardenEvent::Xp(n) => xp += n,
                    WardenEvent::DeathBlast => blasts += 1,
                    WardenEvent::Died => died_at = t,
                    WardenEvent::DeathSound => sound = t,
                }
            }
        }
        assert_eq!((xp, blasts, died_at, sound), (24_000, 21, 200, 1));
        let (rise, spin) = w.death_pose();
        assert!((rise - 20.0).abs() < 1e-9 && (spin - 4000.0).abs() < 1e-9);
        let mut w = Warden::new(&c);
        w.start_death();
        let xp: u32 = (0..200).flat_map(|_| w.tick(0, false, false)).filter_map(|e| if let WardenEvent::Xp(n) = e { Some(n) } else { None }).sum();
        assert_eq!(xp, 0);
    }

    #[test]
    fn stationary_phase_kills_on_the_spot() {
        struct Still;
        impl PhaseReaction for Still {
            fn stationary(&self) -> bool {
                true
            }
        }
        let mut w = Warden::new(&cfg());
        w.health = 10.0;
        assert_eq!(w.hurt(player(50.0), 0, &mut Still), WardenHitResult::Killed);
        assert_eq!((w.health, w.death_ticks, w.dying_flight), (0.0, Some(0), false));
    }

    #[test]
    fn shield_regen_and_healing() {
        let c = cfg();
        let mut w = Warden::new(&c);
        w.health = 500.0;
        for _ in 0..200 {
            w.tick(1, true, true);
        }
        assert!((w.shield - 16_000.0).abs() < 1e-6);
        assert_eq!(w.health, 520.0);
        w.shield = 0.0;
        for _ in 0..200 {
            w.tick(0, false, true);
        }
        assert_eq!((w.shield, w.health), (0.0, 520.0));
        // Healer search: the nearest living crystal at any distance.
        let mut cs = vec![WardenCrystal::new(Pos::new(0, 0, 1000), &c), WardenCrystal::new(Pos::new(0, 0, 10), &c)];
        assert_eq!(nearest_healer((0.5, 0.5, 0.5), &cs), Some(1));
        cs[1].alive = false;
        assert_eq!(nearest_healer((0.5, 0.5, 0.5), &cs), Some(0));
        cs[0].alive = false;
        assert_eq!(nearest_healer((0.5, 0.5, 0.5), &cs), None);
    }

    #[test]
    fn eclipse_crystal_block() {
        let c = cfg();
        assert!(!crystal_block_breakable(false));
        assert!(crystal_block_breakable(true));
        assert_eq!(crystal_block_broken(false, false, &c), CrystalBlockBreak::Restore);
        assert_eq!(crystal_block_broken(true, false, &c), CrystalBlockBreak::Shatter { shards: 5, explode: true });
        assert_eq!(crystal_block_broken(true, true, &c), CrystalBlockBreak::Shatter { shards: 5, explode: false });
        assert!(crystal_placement_kills(true));
        assert!(!crystal_placement_kills(false));
    }

    #[test]
    fn boss_bar_numbers() {
        let c = cfg();
        let mut w = Warden::new(&c);
        full(&mut w);
        let b = boss_bar(&w, 14, true);
        assert_eq!((b.colour, b.crystals, b.immune, b.health, b.shield), (BarColour::Purple, 14, true, 1.0, 1.0));
        w.shield = 0.0;
        w.health = 250.0;
        let b = boss_bar(&w, 0, false);
        assert_eq!((b.colour, b.immune, b.health), (BarColour::Red, false, 0.25));
        assert_eq!(w.shield_layer(true), Some(((0.0, 1.0, 1.0), 2.0)));
        assert_eq!(w.shield_layer(false), None);
    }

    /// The summoning sequence: trigger checks every 20 ticks, 70 ticks of roars, a crystal every 15 ticks (210),
    /// the warden at tick 50 of the summon.
    #[test]
    fn summoning_sequence() {
        let c = cfg();
        let origin = Pos::new(10_000, 80, 0);
        let mut f = Fight::new(origin);
        let mut rng = Rng(5);
        assert!(f.triggers(Pos::new(10_000, 95 + 15, 0)) && !f.triggers(Pos::new(10_000, 95 + 16, 0)));
        for _ in 0..40 {
            assert!(f.tick_summoning(false, &c, &mut rng).is_empty());
        }
        let mut t = 0;
        let mut roars = 0;
        let mut crystals_at = Vec::new();
        let mut warden_at = None;
        while f.stage != FightStage::Active && t < 1000 {
            for e in f.tick_summoning(true, &c, &mut rng) {
                match e {
                    FightEvent::Roar(_) => roars += 1,
                    FightEvent::SpawnCrystal { index, .. } => crystals_at.push((index, t)),
                    FightEvent::SpawnWarden { pos, .. } => {
                        assert_eq!(pos, Pos::new(10_000, 160, 0));
                        warden_at = Some(t)
                    }
                    _ => {}
                }
            }
            if t < 5 {
                assert!(f.crystals.iter().all(|k| k.invulnerable));
            }
            t += 1;
        }
        // The trigger is seen on the next 20-tick check (tick 60 of waiting).
        assert_eq!(crystals_at.len(), 14);
        let first = crystals_at[0].1;
        for (i, (index, at)) in crystals_at.iter().enumerate() {
            assert_eq!((*index, *at), (i, first + 15 * i as i32));
        }
        // 9 roars low + 25 over the arena.
        assert_eq!(roars, 9 + 25);
        // The 15th check (tick 210) moves on; the summon's tick 0 is the next tick.
        assert_eq!(warden_at.unwrap() - first, 210 + 1 + 50);
        assert!(f.crystals.iter().all(|k| !k.invulnerable));
        assert_eq!(f.warden.as_ref().unwrap().shield, 0.0);
    }

    #[test]
    fn healer_loss_and_whole_fight() {
        let c = cfg();
        let origin = Pos::new(10_000, 80, 0);
        let mut f = Fight::new(origin);
        let mut rng = Rng(9);
        f.stage = FightStage::Summoning(SUMMON_TICKS);
        for p in crystal_positions(origin) {
            f.crystals.push(WardenCrystal::new(p, &c));
        }
        f.tick_summoning(true, &c, &mut rng);
        assert_eq!(f.stage, FightStage::Active);
        // Within ~100 ticks the warden picks a healer (1 in 10 per tick).
        for _ in 0..200 {
            f.tick((10_000.5, 160.0, 90.5), true, &mut rng);
        }
        assert_eq!(f.healer, Some(0));
        assert!(f.crystal_destroyed(0));
        assert!(!f.crystal_destroyed(1));
        assert_eq!(f.hurt_warden(player(100.0), &mut NoPhase), WardenHitResult::Blocked);
        for i in 0..14 {
            f.hurt_crystal(i, CrystalHit { amount: 10.0, from_warden: true, ..Default::default() }, &c);
            let o = f.hurt_crystal(i, CrystalHit { amount: 600.0, ..Default::default() }, &c).unwrap();
            assert_eq!(Fight::crystal_hit_events(i, &o), vec![FightEvent::CrystalDestroyed { index: i, explosion: Some(10.0) }]);
        }
        assert_eq!(f.crystals_alive(), 0);
        f.warden.as_mut().unwrap().shield = 0.0;
        f.warden.as_mut().unwrap().health = 5.0;
        assert_eq!(f.hurt_warden(player(100.0), &mut NoPhase), WardenHitResult::Dying);
        f.warden.as_mut().unwrap().start_death();
        let mut defeated = false;
        for _ in 0..200 {
            defeated |= f.tick((10_000.0, 160.0, 0.0), true, &mut rng).contains(&FightEvent::Defeated);
        }
        assert!(defeated && f.defeated() && f.warden.is_none());
        assert!(f.tick((0.0, 0.0, 0.0), true, &mut rng).is_empty());
    }
}
