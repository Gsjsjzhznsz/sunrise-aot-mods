//! Modules and the module grid (07 "The module grid", "Modules"): kinds, tiers, sizes, limits, the categories each
//! host accepts, the install checks and how values combine.

use super::Tier;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Energy,
    EnergyLink,
    Speed,
    Damage,
    Area,
    MiningStability,
    TreeHarvest,
    JunkFilter,
    EnderCollection,
    ProjVelocity,
    ProjAccuracy,
    ProjGravComp,
    ProjPenetration,
    ProjDamage,
    AutoFire,
    ProjAntiImmune,
    ShieldControl,
    ShieldCapacity,
    LargeShieldCapacity,
    ShieldRecovery,
    Flight,
    Undying,
    AutoFeed,
    NightVision,
    HillStep,
    Jump,
    AquaAdept,
}

pub const KINDS: [(Kind, &str); 27] = [
    (Kind::Energy, "energy"), (Kind::EnergyLink, "energy_link"), (Kind::Speed, "speed"), (Kind::Damage, "damage"),
    (Kind::Area, "area"), (Kind::MiningStability, "mining_stability"), (Kind::TreeHarvest, "tree_harvest"),
    (Kind::JunkFilter, "junk_filter"), (Kind::EnderCollection, "ender_collection"), (Kind::ProjVelocity, "proj_velocity"),
    (Kind::ProjAccuracy, "proj_accuracy"), (Kind::ProjGravComp, "proj_grav_comp"), (Kind::ProjPenetration, "proj_penetration"),
    (Kind::ProjDamage, "proj_damage"), (Kind::AutoFire, "auto_fire"), (Kind::ProjAntiImmune, "proj_anti_immune"),
    (Kind::ShieldControl, "shield_control"), (Kind::ShieldCapacity, "shield_capacity"),
    (Kind::LargeShieldCapacity, "large_shield_capacity"), (Kind::ShieldRecovery, "shield_recovery"), (Kind::Flight, "flight"),
    (Kind::Undying, "undying"), (Kind::AutoFeed, "auto_feed"), (Kind::NightVision, "night_vision"), (Kind::HillStep, "hill_step"),
    (Kind::Jump, "jump"), (Kind::AquaAdept, "aqua_adept"),
];

impl Kind {
    pub fn name(self) -> &'static str {
        KINDS.iter().find(|(k, _)| *k == self).unwrap().1
    }
    pub fn from_name(s: &str) -> Option<Kind> {
        KINDS.iter().find(|(_, n)| *n == s).map(|(k, _)| *k)
    }
}

/// Parse `<tier>_<kind>_module` (an item path).
pub fn parse_id(path: &str) -> Option<(Tier, Kind)> {
    let rest = path.strip_suffix("_module")?;
    let (t, k) = rest.split_once('_')?;
    Some((Tier::from_name(t)?, Kind::from_name(k)?))
}

/// Host categories (07 "Hosts and grid sizes").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Energy,
    MiningTool,
    Melee,
    Ranged,
    Chestpiece,
    Axe,
    Hoe,
    Shovel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Host {
    Pickaxe,
    Shovel,
    Axe,
    Hoe,
    Sword,
    Bow,
    Staff,
    Chestpiece,
    Capacitor,
    CreativeCapacitor,
}

impl Host {
    pub fn from_name(s: &str) -> Option<Host> {
        Some(match s {
            "pickaxe" => Host::Pickaxe,
            "shovel" => Host::Shovel,
            "axe" => Host::Axe,
            "hoe" => Host::Hoe,
            "sword" => Host::Sword,
            "bow" => Host::Bow,
            "staff" => Host::Staff,
            "chestpiece" => Host::Chestpiece,
            "capacitor" => Host::Capacitor,
            _ => return None,
        })
    }
    pub fn accepts(self) -> &'static [Category] {
        use Category::*;
        match self {
            Host::Pickaxe => &[Energy, MiningTool],
            Host::Shovel => &[Energy, MiningTool, Shovel],
            Host::Axe => &[Energy, MiningTool, Melee, Axe],
            Host::Hoe => &[Energy, Hoe],
            Host::Sword => &[Energy, Melee],
            Host::Bow => &[Energy, Ranged],
            Host::Staff => &[Energy, MiningTool, Melee, Axe, Hoe, Shovel],
            Host::Chestpiece => &[Energy, Chestpiece],
            Host::Capacitor => &[Energy],
            Host::CreativeCapacitor => &[],
        }
    }
    /// Grid width x height for the host's tier.
    pub fn grid(self, tier: Tier) -> (u8, u8) {
        let i = tier.index().saturating_sub(1).min(2);
        match self {
            Host::Pickaxe | Host::Shovel | Host::Axe | Host::Hoe | Host::Sword | Host::Bow => [(4, 4), (6, 5), (8, 6)][i],
            Host::Staff => [(8, 6), (8, 6), (10, 8)][i],
            Host::Chestpiece => [(6, 5), (8, 6), (10, 8)][i],
            Host::Capacitor => [(4, 4), (5, 5), (8, 6)][i],
            Host::CreativeCapacitor => (1, 1),
        }
    }
    /// Sweeps with an AoE module and pays energy per hit (Q15).
    pub fn sweeps(self) -> bool {
        matches!(self, Host::Sword | Host::Staff)
    }
    pub fn is_mining(self) -> bool {
        self.accepts().contains(&Category::MiningTool)
    }
}

pub fn categories(k: Kind) -> &'static [Category] {
    use Category::*;
    match k {
        Kind::Energy | Kind::EnergyLink => &[Energy],
        Kind::Speed => &[MiningTool, Melee, Ranged, Chestpiece],
        Kind::Damage => &[Melee],
        Kind::Area => &[MiningTool, Melee, Hoe],
        Kind::TreeHarvest => &[Axe],
        Kind::JunkFilter | Kind::EnderCollection => &[MiningTool, Melee],
        Kind::ProjVelocity | Kind::ProjAccuracy | Kind::ProjGravComp | Kind::ProjPenetration | Kind::ProjDamage
        | Kind::AutoFire | Kind::ProjAntiImmune => &[Ranged],
        _ => &[Chestpiece],
    }
}

/// Module size in cells (w, h).
pub fn size(k: Kind, t: Tier) -> (u8, u8) {
    match k {
        Kind::EnergyLink => (4, 4),
        Kind::Area => (3, 3),
        Kind::TreeHarvest | Kind::JunkFilter | Kind::ProjPenetration | Kind::ProjAntiImmune | Kind::ShieldControl
        | Kind::LargeShieldCapacity | Kind::Undying => (2, 2),
        Kind::EnderCollection => if t == Tier::Corona { (1, 1) } else { (2, 2) },
        Kind::Flight => if t == Tier::Corona { (2, 2) } else { (3, 3) },
        Kind::ProjAccuracy | Kind::ProjGravComp | Kind::AutoFire | Kind::AutoFeed | Kind::NightVision | Kind::HillStep => (2, 1),
        _ => (1, 1),
    }
}

/// Max of that kind (for undying, per tier: corona 1, radiant 2, eclipse 3).
pub fn max(k: Kind, t: Tier) -> Option<usize> {
    match k {
        Kind::EnergyLink | Kind::Area | Kind::TreeHarvest | Kind::EnderCollection | Kind::AutoFire | Kind::ProjAntiImmune
        | Kind::ShieldControl | Kind::Flight | Kind::AutoFeed | Kind::NightVision | Kind::HillStep => Some(1),
        Kind::Speed | Kind::ProjVelocity => Some(8),
        Kind::Undying => Some(match t { Tier::Corona => 1, Tier::Radiant => 2, _ => 3 }),
        _ => None,
    }
}

/// Modules that override "use item" (install rule 4): two of them cannot coexist.
pub fn overrides_use(k: Kind) -> bool {
    matches!(k, Kind::TreeHarvest)
}

/// A module's own values (07 table). Fractions are 0.25 = 25 %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Values {
    pub capacity: i64,
    pub transfer: i64,
    pub speed: f64,
    pub damage: f64,
    pub aoe: i32,
    pub tree_range: i32,
    pub tree_speed: i32,
    pub filter_slots: u8,
    pub velocity: f64,
    pub accuracy: f64,
    pub penetration: f64,
    pub proj_damage: f64,
    pub grav: f64,
    pub shield_delay_s: f64,
    pub shield_points: f64,
    pub shield_recharge_s: f64,
    pub flight_elytra: bool,
    pub flight_creative: bool,
    pub flight_boost: f64,
    pub food: f64,
    pub jump: f64,
    pub link_activation: i64,
    pub link_upkeep: i64,
    pub link_transfer: i64,
    pub link_any_dim: bool,
}

/// The config-driven part of module and equipment values, set once when the server reads the config file.
#[derive(Clone, Debug, Default)]
pub struct Tuning {
    pub overrides: Vec<(Tier, Kind, String, f64)>,
    /// Base energy per tier and its multiplier per host kind (staff, tool, capacitor, chestpiece).
    pub base_energy: [i64; 4],
    pub energy_mult: [f64; 4],
}

static TUNING: std::sync::OnceLock<Tuning> = std::sync::OnceLock::new();

/// Install the config's overrides (first call wins; the game calls it once from `load_config`).
pub fn set_tuning(t: Tuning) {
    let _ = TUNING.set(t);
}

/// Set one named value; false when the name is not a [`Values`] field.
pub fn set_field(v: &mut Values, name: &str, x: f64) -> bool {
    match name {
        "capacity" => v.capacity = x as i64,
        "transfer" => v.transfer = x as i64,
        "speed" => v.speed = x,
        "damage" => v.damage = x,
        "aoe" => v.aoe = x as i32,
        "tree_range" => v.tree_range = x as i32,
        "tree_speed" => v.tree_speed = x as i32,
        "filter_slots" => v.filter_slots = x.clamp(0.0, 255.0) as u8,
        "velocity" => v.velocity = x,
        "accuracy" => v.accuracy = x,
        "penetration" => v.penetration = x,
        "proj_damage" => v.proj_damage = x,
        "grav" => v.grav = x,
        "shield_delay_s" => v.shield_delay_s = x,
        "shield_points" => v.shield_points = x,
        "shield_recharge_s" => v.shield_recharge_s = x,
        "flight_elytra" => v.flight_elytra = x != 0.0,
        "flight_creative" => v.flight_creative = x != 0.0,
        "flight_boost" => v.flight_boost = x,
        "food" => v.food = x,
        "jump" => v.jump = x,
        "link_activation" => v.link_activation = x as i64,
        "link_upkeep" => v.link_upkeep = x as i64,
        "link_transfer" => v.link_transfer = x as i64,
        "link_any_dim" => v.link_any_dim = x != 0.0,
        _ => return false,
    }
    true
}

fn set_undying_field(u: &mut Undying, name: &str, x: f64) -> bool {
    match name {
        "heal" => u.heal = x as f32,
        "boost" => u.boost = x,
        "boost_ticks" => u.boost_ticks = x.max(0.0) as u32,
        "recharge_ticks" => u.recharge_ticks = x.max(0.0) as u32,
        "energy" => u.energy = x as i64,
        "invulnerable_ticks" => u.invulnerable_ticks = x.max(0.0) as u32,
        _ => return false,
    }
    true
}

/// Whether `name` is a valid last part of a module key for `kind` (undying has its own fields).
pub fn field_known(kind: Kind, name: &str) -> bool {
    if kind == Kind::Undying {
        set_undying_field(&mut undying_spec(Tier::Corona), name, 0.0)
    } else {
        set_field(&mut Values::default(), name, 0.0)
    }
}

/// A module's values: the spec table with the config's overrides on top.
pub fn values(k: Kind, t: Tier) -> Values {
    let mut v = spec_values(k, t);
    if let Some(tu) = TUNING.get() {
        for (ot, ok, name, x) in &tu.overrides {
            if *ot == t && *ok == k {
                set_field(&mut v, name, *x);
            }
        }
    }
    v
}

/// Base energy of a host at its tier: base per tier x the host's multiplier (staff 3, tool 1, capacitor 8,
/// chestpiece 2 by default); the base transfer is that / 64. (0, 0) when the config leaves the base at 0.
pub fn base_energy(h: Host, t: Tier) -> (i64, i64) {
    let Some(tu) = TUNING.get() else { return (0, 0) };
    let m = match h {
        Host::Staff => tu.energy_mult[0],
        Host::Chestpiece => tu.energy_mult[3],
        Host::Capacitor => tu.energy_mult[2],
        Host::CreativeCapacitor => return (0, 0),
        _ => tu.energy_mult[1],
    };
    let e = (tu.base_energy[t.index()] as f64 * m).round() as i64;
    (e, e / 64)
}

/// The spec's values for a module, before any override.
pub fn spec_values(k: Kind, t: Tier) -> Values {
    let i = t.index();
    let mut v = Values::default();
    match k {
        Kind::Energy => {
            v.capacity = [1_000_000, 4_000_000, 16_000_000, 64_000_000][i];
            v.transfer = [16_000, 64_000, 256_000, 1_024_000][i];
        }
        Kind::EnergyLink => {
            let j = i.saturating_sub(1).min(2);
            v.link_activation = [4_000_000, 16_000_000, 64_000_000][j];
            v.link_upkeep = [512, 2_048, 8_192][j];
            v.link_transfer = [2_048, 16_000, 128_000][j];
            v.link_any_dim = t != Tier::Corona;
        }
        Kind::Speed => v.speed = [0.10, 0.25, 0.50, 1.50][i],
        Kind::Damage => v.damage = [2.0, 4.0, 8.0, 16.0][i],
        Kind::Area => v.aoe = [1, 2, 3, 5][i],
        Kind::TreeHarvest => {
            let j = i.saturating_sub(1).min(2);
            v.tree_range = [16, 48, 144][j];
            v.tree_speed = [5, 15, 45][j];
        }
        Kind::JunkFilter => v.filter_slots = 9,
        Kind::EnderCollection => v.filter_slots = if t == Tier::Corona { 0 } else { 9 },
        Kind::ProjVelocity => {
            let m = [0.0, 0.15, 0.35, 0.75][i];
            let p = [1.0, 1.0, 0.5, 0.0][i];
            v.velocity = m;
            v.accuracy = -0.125 * m * p;
            v.penetration = 0.25 * m * (1.0 - p);
        }
        Kind::ProjAccuracy => {
            let m = [0.0, 0.125, 0.20, 0.25][i];
            let p = penalty(t);
            v.accuracy = m;
            v.velocity = -0.25 * m * p;
            v.penetration = 0.25 * v.velocity;
        }
        Kind::ProjGravComp => {
            let m = [0.0, 0.20, 0.25, 0.50][i];
            let p = penalty(t);
            v.grav = m;
            v.velocity = -0.0625 * m * p;
            v.accuracy = -0.125 * m * p;
            v.proj_damage = -0.15 * m * p;
            v.penetration = 0.25 * v.velocity;
        }
        Kind::ProjPenetration => {
            let m = [0.0, 0.25, 0.50, 0.75][i];
            v.penetration = m;
            v.accuracy = -0.25 * m * penalty(t);
        }
        Kind::ProjDamage => {
            let m = [0.0, 0.25, 0.50, 0.75][i];
            v.proj_damage = m;
            v.accuracy = -0.125 * m * penalty(t);
        }
        Kind::ShieldControl => v.shield_delay_s = [20.0, 20.0, 10.0, 5.0][i],
        Kind::ShieldCapacity => {
            v.shield_points = [25.0, 25.0, 50.0, 100.0][i];
            v.shield_recharge_s = [0.1, 0.1, 0.25, 0.5][i];
        }
        Kind::LargeShieldCapacity => v.shield_points = [125.0, 125.0, 250.0, 500.0][i],
        Kind::ShieldRecovery => {
            v.shield_points = [5.0, 5.0, 10.0, 20.0][i];
            v.shield_recharge_s = [1.0, 1.0, 2.5, 5.0][i];
        }
        Kind::Flight => {
            v.flight_elytra = true;
            v.flight_creative = t >= Tier::Radiant;
            v.flight_boost = [1.0, 1.0, 2.0, 3.5][i];
        }
        Kind::AutoFeed => v.food = [40.0, 150.0, 400.0, 400.0][i],
        Kind::Jump => v.jump = [0.25, 0.75, 1.25, 4.0][i],
        _ => {}
    }
    v
}

fn penalty(t: Tier) -> f64 {
    match t {
        Tier::Corona => 2.0,
        Tier::Radiant => 1.0,
        _ => 0.0,
    }
}

/// Undying (07 table): heal, shield boost, boost ticks, recharge ticks, recharge energy, invulnerable ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Undying {
    pub heal: f32,
    pub boost: f64,
    pub boost_ticks: u32,
    pub recharge_ticks: u32,
    pub energy: i64,
    pub invulnerable_ticks: u32,
}

pub fn undying(t: Tier) -> Undying {
    let mut u = undying_spec(t);
    if let Some(tu) = TUNING.get() {
        for (ot, ok, name, x) in &tu.overrides {
            if *ot == t && *ok == Kind::Undying {
                set_undying_field(&mut u, name, *x);
            }
        }
    }
    u
}

fn undying_spec(t: Tier) -> Undying {
    match t {
        Tier::Corona | Tier::Solarium => Undying { heal: 6.0, boost: 25.0, boost_ticks: 300, recharge_ticks: 2400, energy: 5_000_000, invulnerable_ticks: 40 },
        Tier::Radiant => Undying { heal: 12.0, boost: 50.0, boost_ticks: 600, recharge_ticks: 1200, energy: 10_000_000, invulnerable_ticks: 60 },
        Tier::Eclipse => Undying { heal: 20.0, boost: 100.0, boost_ticks: 2400, recharge_ticks: 900, energy: 20_000_000, invulnerable_ticks: 60 },
    }
}

/// Per-module saved state (rides on the module item when it is removed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModuleState {
    /// Energy kept by a removed energy module (excess of the host).
    pub energy: i64,
    /// Undying charge ticks.
    pub charge: u32,
    /// Auto feed stored food.
    pub food: f64,
    /// Energy link: (x, y, z, dimension, link id).
    pub link: Option<(i32, i32, i32, String, u64)>,
    /// Filter item ids (junk filter / ender collection).
    pub filters: Vec<String>,
    /// Module's own toggles: name -> value.
    pub settings: Vec<(String, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub kind: Kind,
    pub tier: Tier,
    pub x: u8,
    pub y: u8,
    pub state: ModuleState,
}

impl Installed {
    pub fn size(&self) -> (u8, u8) {
        size(self.kind, self.tier)
    }
    pub fn covers(&self, x: u8, y: u8) -> bool {
        let (w, h) = self.size();
        x >= self.x && x < self.x + w && y >= self.y && y < self.y + h
    }
    pub fn id(&self) -> String {
        format!("{}_{}_module", self.tier.name(), self.kind.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    TierTooHigh,
    NotSupported,
    WontFit,
    Incompatible,
    LimitReached,
}

impl InstallError {
    pub fn key(&self) -> &'static str {
        match self {
            InstallError::TierTooHigh => "tier_too_high",
            InstallError::NotSupported => "not_supported",
            InstallError::WontFit => "wont_fit",
            InstallError::Incompatible => "incompatible",
            InstallError::LimitReached => "limit_reached",
        }
    }
}

/// An item's module grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub host: Host,
    pub tier: Tier,
    pub width: u8,
    pub height: u8,
    pub modules: Vec<Installed>,
}

impl Grid {
    pub fn new(host: Host, tier: Tier) -> Self {
        let (w, h) = host.grid(tier);
        Grid { host, tier, width: w, height: h, modules: Vec::new() }
    }

    pub fn at(&self, x: u8, y: u8) -> Option<usize> {
        self.modules.iter().position(|m| m.covers(x, y))
    }

    /// The install checks in order (07 rules 1..5).
    pub fn can_install(&self, kind: Kind, tier: Tier, x: u8, y: u8) -> Result<(), InstallError> {
        if tier > self.tier {
            return Err(InstallError::TierTooHigh);
        }
        let accepts = self.host.accepts();
        if !categories(kind).iter().any(|c| accepts.contains(c)) {
            return Err(InstallError::NotSupported);
        }
        let (w, h) = size(kind, tier);
        if x as u16 + w as u16 > self.width as u16 || y as u16 + h as u16 > self.height as u16 {
            return Err(InstallError::WontFit);
        }
        for dx in 0..w {
            for dy in 0..h {
                if self.at(x + dx, y + dy).is_some() {
                    return Err(InstallError::WontFit);
                }
            }
        }
        if overrides_use(kind) && self.modules.iter().any(|m| overrides_use(m.kind) && m.kind != kind) {
            return Err(InstallError::Incompatible);
        }
        // Rule 5: for every module M of that kind (the new one included), the count of that kind with tier <= M's
        // tier must be <= M's max.
        let mut tiers: Vec<Tier> = self.modules.iter().filter(|m| m.kind == kind).map(|m| m.tier).collect();
        tiers.push(tier);
        for &mt in &tiers {
            if let Some(mx) = max(kind, mt) {
                if tiers.iter().filter(|&&t| t <= mt).count() > mx {
                    return Err(InstallError::LimitReached);
                }
            }
        }
        Ok(())
    }

    /// Find the first free cell that fits (row by row), for shift-installs.
    pub fn first_fit(&self, kind: Kind, tier: Tier) -> Option<(u8, u8)> {
        for y in 0..self.height {
            for x in 0..self.width {
                if self.can_install(kind, tier, x, y).is_ok() {
                    return Some((x, y));
                }
            }
        }
        None
    }

    /// Install (after `can_install`); the module's kept energy goes back into the host. Returns the host's new
    /// stored energy.
    pub fn install(&mut self, kind: Kind, tier: Tier, x: u8, y: u8, mut state: ModuleState, stored: i64) -> i64 {
        let kept = std::mem::take(&mut state.energy);
        if kind == Kind::EnergyLink {
            // Installing a module resets its link charge (07 Energy link).
            state.settings.retain(|(k, _)| k != "link_charge");
        }
        self.modules.push(Installed { kind, tier, x, y, state });
        (stored + kept).min(self.capacity().max(stored))
    }

    /// Remove the module at a cell; the excess energy over the new capacity rides on the module.
    /// Returns (module, host's new stored energy).
    pub fn remove(&mut self, index: usize, stored: i64) -> (Installed, i64) {
        let mut m = self.modules.remove(index);
        let cap = self.capacity();
        if stored > cap {
            m.state.energy += stored - cap;
            (m, cap)
        } else {
            (m, stored)
        }
    }

    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Installed> {
        self.modules.iter().filter(move |m| m.kind == kind)
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.of(kind).next().is_some()
    }

    pub fn sum<F: Fn(&Values) -> f64>(&self, kind: Kind, f: F) -> f64 {
        self.of(kind).map(|m| f(&values(m.kind, m.tier))).sum()
    }

    /// Energy capacity = sum of energy modules (the creative capacitor: unlimited).
    pub fn capacity(&self) -> i64 {
        if self.host == Host::CreativeCapacitor {
            return i64::MAX;
        }
        base_energy(self.host, self.tier).0 + self.of(Kind::Energy).map(|m| values(m.kind, m.tier).capacity).sum::<i64>()
    }
    pub fn transfer(&self) -> i64 {
        if self.host == Host::CreativeCapacitor {
            return i64::MAX;
        }
        base_energy(self.host, self.tier).1 + self.of(Kind::Energy).map(|m| values(m.kind, m.tier).transfer).sum::<i64>()
    }
    pub fn speed(&self) -> f64 {
        self.sum(Kind::Speed, |v| v.speed)
    }
    pub fn damage(&self) -> f64 {
        self.sum(Kind::Damage, |v| v.damage)
    }
    pub fn aoe(&self) -> i32 {
        self.of(Kind::Area).map(|m| values(m.kind, m.tier).aoe).sum()
    }
    pub fn jump(&self) -> f64 {
        self.sum(Kind::Jump, |v| v.jump)
    }
    /// The projectile sums: (velocity, accuracy, penetration, damage, grav).
    pub fn projectile(&self) -> (f64, f64, f64, f64, f64) {
        let mut out = (0.0, 0.0, 0.0, 0.0, 0.0);
        for m in &self.modules {
            let v = values(m.kind, m.tier);
            if categories(m.kind) == [Category::Ranged] {
                out.0 += v.velocity;
                out.1 += v.accuracy;
                out.2 += v.penetration;
                out.3 += v.proj_damage;
                out.4 += v.grav;
            }
        }
        out
    }
    /// Flight: the most recently installed module wins.
    pub fn flight(&self) -> Option<&Installed> {
        self.of(Kind::Flight).last()
    }
    pub fn auto_feed(&self) -> Option<&Installed> {
        self.of(Kind::AutoFeed).last()
    }
    /// Shield capacity points and recharge per second from this item's modules.
    pub fn shield(&self) -> (f64, f64) {
        let mut c = 0.0;
        let mut r = 0.0;
        for m in &self.modules {
            if matches!(m.kind, Kind::ShieldCapacity | Kind::LargeShieldCapacity | Kind::ShieldRecovery) {
                let v = values(m.kind, m.tier);
                c += v.shield_points;
                r += v.shield_recharge_s;
            }
        }
        (c, r)
    }
    /// Energy link: transfer adds; activation and upkeep take the smaller; any dimension if any.
    pub fn energy_link(&self) -> Option<(i64, i64, i64, bool)> {
        let mut it = self.of(Kind::EnergyLink).peekable();
        it.peek()?;
        let mut out = (i64::MAX, i64::MAX, 0, false);
        for m in it {
            let v = values(m.kind, m.tier);
            out.0 = out.0.min(v.link_activation);
            out.1 = out.1.min(v.link_upkeep);
            out.2 += v.link_transfer;
            out.3 |= v.link_any_dim;
        }
        Some(out)
    }

    /// Move modules from an older grid at exactly the same cells (Q13) when the new grid is at least as big.
    pub fn take_from(&mut self, old: &Grid) -> bool {
        if !super::fusion::modules_transfer((old.width, old.height), (self.width, self.height)) {
            return false;
        }
        self.modules = old.modules.clone();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-TL-15: a second AoE module fails with "install limit".
    #[test]
    fn t_tl_15_second_aoe() {
        let mut g = Grid::new(Host::Pickaxe, Tier::Corona);
        assert_eq!(g.can_install(Kind::Area, Tier::Corona, 0, 0), Ok(()));
        g.install(Kind::Area, Tier::Corona, 0, 0, ModuleState::default(), 0);
        // 4x4 grid: a second 3x3 would not fit anyway; check the limit on a bigger grid as well.
        let mut big = Grid::new(Host::Pickaxe, Tier::Eclipse);
        big.install(Kind::Area, Tier::Corona, 0, 0, ModuleState::default(), 0);
        assert_eq!(big.can_install(Kind::Area, Tier::Corona, 3, 0), Err(InstallError::LimitReached));
    }

    /// T-TL-16: a radiant module in a corona host is "tier too high".
    #[test]
    fn t_tl_16_tier_too_high() {
        let g = Grid::new(Host::Sword, Tier::Corona);
        assert_eq!(g.can_install(Kind::Damage, Tier::Radiant, 0, 0), Err(InstallError::TierTooHigh));
    }

    /// T-TL-17: the 9th speed module fails.
    #[test]
    fn t_tl_17_speed_max() {
        let mut g = Grid::new(Host::Pickaxe, Tier::Eclipse);
        for i in 0..8 {
            assert_eq!(g.can_install(Kind::Speed, Tier::Solarium, i, 0), Ok(()));
            g.install(Kind::Speed, Tier::Solarium, i, 0, ModuleState::default(), 0);
        }
        assert_eq!(g.can_install(Kind::Speed, Tier::Solarium, 0, 1), Err(InstallError::LimitReached));
    }

    /// T-TL-18: 1 corona + 1 radiant + 1 eclipse undying install; 2 corona do not.
    #[test]
    fn t_tl_18_undying_limits() {
        let mut g = Grid::new(Host::Chestpiece, Tier::Eclipse);
        g.install(Kind::Undying, Tier::Corona, 0, 0, ModuleState::default(), 0);
        assert_eq!(g.can_install(Kind::Undying, Tier::Corona, 2, 0), Err(InstallError::LimitReached));
        assert_eq!(g.can_install(Kind::Undying, Tier::Radiant, 2, 0), Ok(()));
        g.install(Kind::Undying, Tier::Radiant, 2, 0, ModuleState::default(), 0);
        assert_eq!(g.can_install(Kind::Undying, Tier::Eclipse, 4, 0), Ok(()));
        let mut e = Grid::new(Host::Chestpiece, Tier::Eclipse);
        for x in [0, 2, 4] {
            assert_eq!(e.can_install(Kind::Undying, Tier::Eclipse, x, 0), Ok(()));
            e.install(Kind::Undying, Tier::Eclipse, x, 0, ModuleState::default(), 0);
        }
        assert_eq!(e.can_install(Kind::Undying, Tier::Eclipse, 6, 0), Err(InstallError::LimitReached));
    }

    /// T-TL-19: removing an energy module keeps the excess on the module and gives it back.
    #[test]
    fn t_tl_19_energy_excess() {
        let mut g = Grid::new(Host::Capacitor, Tier::Corona);
        g.install(Kind::Energy, Tier::Corona, 0, 0, ModuleState::default(), 0);
        g.install(Kind::Energy, Tier::Corona, 1, 0, ModuleState::default(), 0);
        assert_eq!(g.capacity(), 8_000_000);
        let (m, stored) = g.remove(1, 7_000_000);
        assert_eq!(stored, 4_000_000);
        assert_eq!(m.state.energy, 3_000_000);
        let back = g.install(m.kind, m.tier, 1, 0, m.state, stored);
        assert_eq!(back, 7_000_000);
    }

    /// T-TL-21: damage modules don't go in a pickaxe, shovel or hoe; the axe takes them.
    #[test]
    fn t_tl_21_melee_hosts() {
        for h in [Host::Pickaxe, Host::Shovel, Host::Hoe] {
            assert_eq!(Grid::new(h, Tier::Eclipse).can_install(Kind::Damage, Tier::Corona, 0, 0), Err(InstallError::NotSupported));
        }
        assert_eq!(Grid::new(Host::Axe, Tier::Eclipse).can_install(Kind::Damage, Tier::Corona, 0, 0), Ok(()));
        assert!(Host::Sword.sweeps() && Host::Staff.sweeps() && !Host::Axe.sweeps());
        // The hoe takes AoE but not speed.
        assert_eq!(Grid::new(Host::Hoe, Tier::Eclipse).can_install(Kind::Area, Tier::Eclipse, 0, 0), Ok(()));
        assert_eq!(Grid::new(Host::Hoe, Tier::Eclipse).can_install(Kind::Speed, Tier::Corona, 0, 0), Err(InstallError::NotSupported));
    }

    /// T-FUS-16 / Q13: modules keep their exact cells on upgrade.
    #[test]
    fn t_fus_16_exact_cells() {
        let mut g = Grid::new(Host::Pickaxe, Tier::Corona);
        g.install(Kind::Area, Tier::Corona, 1, 1, ModuleState::default(), 0);
        g.install(Kind::Energy, Tier::Corona, 0, 3, ModuleState { energy: 0, charge: 0, ..Default::default() }, 0);
        let mut r = Grid::new(Host::Pickaxe, Tier::Radiant);
        assert!(r.take_from(&g));
        assert_eq!(r.at(1, 1), Some(0));
        assert_eq!((r.modules[1].x, r.modules[1].y), (0, 3));
    }

    #[test]
    fn projectile_secondaries() {
        let v = values(Kind::ProjVelocity, Tier::Radiant);
        assert!((v.accuracy + 0.021875).abs() < 1e-12 && (v.penetration - 0.04375).abs() < 1e-12);
        let g = values(Kind::ProjGravComp, Tier::Corona);
        assert!((g.velocity + 0.025).abs() < 1e-12 && (g.accuracy + 0.05).abs() < 1e-12);
        assert!((g.proj_damage + 0.06).abs() < 1e-12 && (g.penetration + 0.00625).abs() < 1e-12);
        let a = values(Kind::ProjAccuracy, Tier::Corona);
        assert!((a.velocity + 0.0625).abs() < 1e-12 && (a.penetration + 0.015625).abs() < 1e-12);
        assert_eq!(parse_id("corona_shield_capacity_module"), Some((Tier::Corona, Kind::ShieldCapacity)));
        assert_eq!(parse_id("eclipse_speed_module"), Some((Tier::Eclipse, Kind::Speed)));
    }

    /// An override changes a value (applied through `set_field`); an unknown field is reported.
    #[test]
    fn config_override_fields() {
        let mut v = spec_values(Kind::Energy, Tier::Eclipse);
        assert_eq!(v.capacity, 64_000_000);
        assert!(set_field(&mut v, "capacity", 5_000.0));
        assert_eq!(v.capacity, 5_000);
        assert!(!set_field(&mut v, "bogus", 1.0));
        assert!(field_known(Kind::Undying, "heal") && !field_known(Kind::Undying, "capacity"));
        assert!(field_known(Kind::Energy, "capacity") && !field_known(Kind::Energy, "heal"));
        // Without a tuning installed `values` is the spec table.
        assert_eq!(values(Kind::Speed, Tier::Corona), spec_values(Kind::Speed, Tier::Corona));
    }
}
