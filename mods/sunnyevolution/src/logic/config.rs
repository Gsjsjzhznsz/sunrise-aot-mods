//! Config options and defaults (12-config.md), M1 parts. Read from `config/sunnyevolution.toml` by the game side;
//! every value here is the default and every check is done once at load.

use super::modules::Kind;
use super::Tier;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub armour_speed_cap: f64,
    pub elytra_flight: bool,
    pub creative_flight: bool,
    pub boss_dust_drops: i32,
    pub egg_every_dragon_kill: bool,
    /// Capacity per vault tier 1..8; -1 = unlimited.
    pub vault_capacity: [i64; 8],
    pub fusion_range: i32,
    pub fusion_min_distance: i32,
    pub fusion_charge_ticks: [i32; 4],
    pub fusion_craft_ticks: [i32; 4],
    pub grinder_energy_per_health: i64,
    pub grinder_blocklist: Vec<String>,
    pub grinder_hits_players: bool,
    pub harvest_speed: [f64; 4],
    pub base_damage: [f64; 4],
    pub swing_speed: [f64; 4],
    pub enchantability: [i32; 4],
    /// staff, sword, axe, pickaxe, shovel, hoe
    pub damage_mult: [f64; 6],
    pub swing_mult: [f64; 6],
    pub staff_efficiency_mult: f64,
    pub energy_per_block: i64,
    pub energy_per_damage: i64,
    pub energy_per_shield_point: i64,
    pub shield_upkeep_factor: f64,
    pub elytra_energy: i64,
    pub creative_flight_energy: i64,
    /// corona, radiant, eclipse
    pub elytra_boost_energy: [i64; 3],
    pub bow_energy_per_damage: i64,
    pub ender_collect_energy_per_item: i64,
    pub night_vision_energy: i64,
    pub drop_unsupported_modules: bool,
    /// Base energy per tier, and its multiplier for staff, tool, capacitor, chestpiece (capacity = base x mult,
    /// base transfer = capacity / 64).
    pub base_energy: [i64; 4],
    pub energy_mult: [f64; 4],
    /// `module.<tier>_<kind>.<value>` overrides of the module value table (07), applied over the spec defaults.
    pub module_overrides: Vec<(Tier, Kind, String, f64)>,
    /// Reactor options (12 "Reactor").
    pub reactor: super::reactor::ReactorConfig,
    /// Displacer and portal options (12 "Displacers and portals").
    pub displacer: super::displacer::DisplacerConfig,
    /// Eclipse Isle options (12 "Warden fight / isle").
    pub isle: super::eclipse::IsleConfig,
    /// Warden fight options (12 "Warden fight / isle").
    pub warden: super::warden::WardenConfig,
    /// `magnetSound`: the item magnet's pickup sound (11).
    pub magnet_sound: bool,
    /// `skyControllerQuietSound` (client, 12 "Misc blocks"): the sky controller's loud sounds at volume 1.
    pub sky_controller_quiet_sound: bool,
    /// Souls options (12 "Souls and spawner").
    pub souls: super::souls::SoulConfig,
    /// `spawnerDelayTicks` (12 "Souls and spawner"; the steady spawner, 11).
    pub spawner: super::spawner::SpawnerConfig,
    /// `chestBlockedNames` (12; the solarium chest, 11).
    pub chest: super::chest::ChestConfig,
    /// `extractorCostMultiplier` (12 "Misc blocks").
    pub extractor_cost_multiplier: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            armour_speed_cap: 16.0,
            elytra_flight: true,
            creative_flight: true,
            boss_dust_drops: 64,
            egg_every_dragon_kill: true,
            vault_capacity: [45_500_000, 273_000_000, 1_640_000_000, 9_880_000_000, 59_300_000_000, 356_000_000_000,
                2_140_000_000_000, -1],
            fusion_range: 16,
            fusion_min_distance: 2,
            fusion_charge_ticks: [300, 220, 140, 60],
            fusion_craft_ticks: [300, 220, 140, 60],
            grinder_energy_per_health: 80,
            grinder_blocklist: vec!["evilcraft:vengeance_spirit".into(), "minecraft:armor_stand".into()],
            grinder_hits_players: false,
            harvest_speed: [10.0, 15.0, 25.0, 50.0],
            base_damage: [1.125, 1.25, 1.75, 2.5],
            swing_speed: [1.125, 1.25, 1.5, 2.0],
            enchantability: [12, 15, 25, 35],
            damage_mult: [9.0, 7.0, 9.0, 5.0, 5.5, 1.0],
            swing_mult: [0.5, 1.6, 1.0, 1.2, 1.0, 4.0],
            staff_efficiency_mult: 3.0,
            energy_per_block: 256,
            energy_per_damage: 1024,
            energy_per_shield_point: 8192,
            shield_upkeep_factor: 0.0005,
            elytra_energy: 1024,
            creative_flight_energy: 4096,
            elytra_boost_energy: [1024, 2048, 8192],
            bow_energy_per_damage: 1024,
            ender_collect_energy_per_item: 32,
            night_vision_energy: 20,
            drop_unsupported_modules: false,
            base_energy: [0; 4],
            energy_mult: [3.0, 1.0, 8.0, 2.0],
            module_overrides: Vec::new(),
            reactor: super::reactor::ReactorConfig::default(),
            displacer: super::displacer::DisplacerConfig::default(),
            isle: super::eclipse::IsleConfig::default(),
            warden: super::warden::WardenConfig::default(),
            magnet_sound: true,
            sky_controller_quiet_sound: false,
            souls: super::souls::SoulConfig::default(),
            spawner: super::spawner::SpawnerConfig::default(),
            chest: super::chest::ChestConfig::default(),
            extractor_cost_multiplier: 1.0,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum ConfigError {
    /// `vaultCapacity` must have exactly 8 entries (T-VLT-12).
    VaultCapacityLength(usize),
    /// A vault capacity must be positive, or -1 for unlimited.
    VaultCapacityValue(usize, i64),
    /// fusionCraftTicks values are at most 32767.
    CraftTicks(i32),
    Range(&'static str),
}

/// `<tier>_<kind>.<value>` = number (or true/false) -> an override entry.
fn parse_module_key(rest: &str, v: &str) -> Result<(Tier, Kind, String, f64), String> {
    let (id, field) = rest.split_once('.').ok_or("expected module.<tier>_<module>.<value>")?;
    let (tier, kind) = Tier::ALL
        .into_iter()
        .find_map(|t| {
            let k = id.strip_prefix(t.name())?.strip_prefix('_')?;
            Some((t, Kind::from_name(k)?))
        })
        .ok_or_else(|| format!("unknown module {id}"))?;
    if !super::modules::field_known(kind, field) {
        return Err(format!("unknown value {field} for {id}"));
    }
    let x = match v {
        "true" => 1.0,
        "false" => 0.0,
        _ => v.replace('_', "").parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| format!("bad value {v}"))?,
    };
    Ok((tier, kind, field.to_string(), x))
}

impl Config {
    /// The module-side part of the config (overrides, base energy), handed to `modules::set_tuning` at load.
    pub fn tuning(&self) -> super::modules::Tuning {
        super::modules::Tuning {
            overrides: self.module_overrides.clone(),
            base_energy: self.base_energy,
            energy_mult: self.energy_mult,
        }
    }

    /// Apply a `vaultCapacity` list from the file: exactly 8 entries, each > 0 or -1.
    pub fn set_vault_capacity(&mut self, list: &[i64]) -> Result<(), ConfigError> {
        if list.len() != 8 {
            return Err(ConfigError::VaultCapacityLength(list.len()));
        }
        for (i, &v) in list.iter().enumerate() {
            if v == 0 || v < -1 {
                return Err(ConfigError::VaultCapacityValue(i, v));
            }
        }
        self.vault_capacity.copy_from_slice(list);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        for &t in &self.fusion_craft_ticks {
            if !(1..=32767).contains(&t) {
                return Err(ConfigError::CraftTicks(t));
            }
        }
        if self.fusion_charge_ticks.iter().any(|&t| t < 1) {
            return Err(ConfigError::Range("fusionChargeTicks"));
        }
        if self.fusion_range < 1 || self.fusion_min_distance < 0 {
            return Err(ConfigError::Range("fusionRange"));
        }
        Ok(())
    }

    /// Vault tier 1..8 capacity; None = unlimited.
    pub fn vault_cap(&self, tier: u8) -> Option<i64> {
        let v = self.vault_capacity[(tier.clamp(1, 8) - 1) as usize];
        (v >= 0).then_some(v)
    }

    /// Parse the simple `key = value` file the game side keeps (our own format: TOML subset, one value per line,
    /// lists as `[a, b, c]`). Unknown keys are ignored; a bad value keeps the default and is reported.
    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut c = Config::default();
        let mut errors = Vec::new();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let list = || -> Vec<String> {
                v.trim_start_matches('[').trim_end_matches(']').split(',').map(|s| s.trim().trim_matches('"').to_string())
                    .filter(|s| !s.is_empty()).collect()
            };
            let ints = || -> Option<Vec<i64>> { list().iter().map(|s| s.replace('_', "").parse().ok()).collect() };
            let mut bad = false;
            let floats = |n: usize| -> Option<Vec<f64>> {
                let l: Option<Vec<f64>> = list().iter().map(|s| s.replace('_', "").parse().ok()).collect();
                l.filter(|l| l.len() == n && l.iter().all(|x| x.is_finite()))
            };
            let int_n = |n: usize| -> Option<Vec<i64>> { ints().filter(|l| l.len() == n) };
            if let Some(rest) = k.strip_prefix("module.") {
                match parse_module_key(rest, v) {
                    Ok(o) => {
                        c.module_overrides.retain(|e| !(e.0 == o.0 && e.1 == o.1 && e.2 == o.2));
                        c.module_overrides.push(o);
                    }
                    Err(e) => errors.push(format!("{k}: {e}")),
                }
                continue;
            }
            match k {
                "harvestSpeed" => match floats(4) { Some(l) => c.harvest_speed.copy_from_slice(&l), None => bad = true },
                "baseDamage" => match floats(4) { Some(l) => c.base_damage.copy_from_slice(&l), None => bad = true },
                "swingSpeed" => match floats(4) { Some(l) => c.swing_speed.copy_from_slice(&l), None => bad = true },
                // Vanilla's `minecraft:enchantable` takes a positive whole number; a list with any value below 1
                // (or above i32) keeps the defaults.
                "enchantability" => match int_n(4) {
                    Some(l) if l.iter().all(|x| (1..=i64::from(i32::MAX)).contains(x)) => {
                        for (d, x) in c.enchantability.iter_mut().zip(l) {
                            *d = x as i32;
                        }
                    }
                    _ => bad = true,
                },
                "damageMult" => match floats(6) { Some(l) => c.damage_mult.copy_from_slice(&l), None => bad = true },
                "swingMult" => match floats(6) { Some(l) => c.swing_mult.copy_from_slice(&l), None => bad = true },
                "staffEfficiencyMult" => c.staff_efficiency_mult = v.parse().unwrap_or_else(|_| { bad = true; c.staff_efficiency_mult }),
                "baseEnergy" => match int_n(4) { Some(l) => c.base_energy.copy_from_slice(&l), None => bad = true },
                "energyMult" => match floats(4) { Some(l) => c.energy_mult.copy_from_slice(&l), None => bad = true },
                "energyPerBlock" => c.energy_per_block = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.energy_per_block }),
                "energyPerDamage" => c.energy_per_damage = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.energy_per_damage }),
                "energyPerShieldPoint" => c.energy_per_shield_point = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.energy_per_shield_point }),
                "shieldUpkeepFactor" => c.shield_upkeep_factor = v.parse().unwrap_or_else(|_| { bad = true; c.shield_upkeep_factor }),
                "elytraEnergy" => c.elytra_energy = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.elytra_energy }),
                "creativeFlightEnergy" => c.creative_flight_energy = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.creative_flight_energy }),
                "elytraBoostEnergy" => match int_n(3) { Some(l) => c.elytra_boost_energy.copy_from_slice(&l), None => bad = true },
                "bowEnergyPerDamage" => c.bow_energy_per_damage = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.bow_energy_per_damage }),
                "enderCollectEnergyPerItem" => c.ender_collect_energy_per_item = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.ender_collect_energy_per_item }),
                "nightVisionEnergy" => c.night_vision_energy = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; c.night_vision_energy }),
                "dropUnsupportedModules" => c.drop_unsupported_modules = v == "true",
                "armourSpeedCap" => c.armour_speed_cap = v.parse().unwrap_or_else(|_| { bad = true; c.armour_speed_cap }),
                "elytraFlight" => c.elytra_flight = v == "true",
                "creativeFlight" => c.creative_flight = v == "true",
                "bossDustDrops" => c.boss_dust_drops = v.parse().unwrap_or_else(|_| { bad = true; 64 }),
                "eggEveryDragonKill" => c.egg_every_dragon_kill = v == "true",
                "vaultCapacity" => match ints() {
                    Some(l) => {
                        if let Err(e) = c.set_vault_capacity(&l) {
                            errors.push(format!("vaultCapacity: {e:?}"));
                        }
                    }
                    None => bad = true,
                },
                "fusionRange" => c.fusion_range = v.parse().unwrap_or_else(|_| { bad = true; 16 }),
                "fusionMinDistance" => c.fusion_min_distance = v.parse().unwrap_or_else(|_| { bad = true; 2 }),
                "fusionChargeTicks" | "fusionCraftTicks" => match ints() {
                    Some(l) if l.len() == 4 => {
                        let a = [l[0] as i32, l[1] as i32, l[2] as i32, l[3] as i32];
                        if k == "fusionChargeTicks" { c.fusion_charge_ticks = a } else { c.fusion_craft_ticks = a }
                    }
                    _ => bad = true,
                },
                "grinderEnergyPerHealth" => c.grinder_energy_per_health = v.parse().unwrap_or_else(|_| { bad = true; 80 }),
                "grinderBlocklist" => c.grinder_blocklist = list(),
                "grinderHitsPlayers" => c.grinder_hits_players = v == "true",
                "reactorOutputMult" => c.reactor.output_mult = v.parse().ok().filter(|x: &f64| x.is_finite() && *x >= 0.0).unwrap_or_else(|| { bad = true; 1.0 }),
                "reactorFuelMult" => c.reactor.fuel_mult = v.parse().ok().filter(|x: &f64| x.is_finite() && *x >= 0.0).unwrap_or_else(|| { bad = true; 1.0 }),
                "reactorBlastScale" => c.reactor.blast_scale = v.parse().ok().filter(|x: &f64| x.is_finite() && *x >= 0.0).unwrap_or_else(|| { bad = true; 1.0 }),
                "reactorSmallBlastOnly" => c.reactor.small_blast_only = v == "true",
                "blinkRange" => c.displacer.blink_range = v.parse().ok().filter(|x: &f64| x.is_finite() && *x >= 1.0 && *x <= 256.0).unwrap_or_else(|| { bad = true; 32.0 }),
                "blinksPerPearl" => c.displacer.blinks_per_pearl = v.parse().ok().filter(|x: &u32| *x >= 1).unwrap_or_else(|| { bad = true; 4 }),
                "displacerMaxFuel" => c.displacer.max_fuel = v.replace('_', "").parse().ok().filter(|x: &u32| *x >= 1).unwrap_or_else(|| { bad = true; 1024 }),
                "blinkCooldownTicks" => c.displacer.blink_cooldown = v.parse().unwrap_or_else(|_| { bad = true; 5 }),
                "portalMaxArea" => c.displacer.portal_max_area = v.replace('_', "").parse().ok().filter(|x: &usize| *x >= 1).unwrap_or_else(|| { bad = true; 65_536 }),
                "portalMaxDistance" => c.displacer.portal_max_distance = v.parse().ok().filter(|x: &i32| *x >= 1).unwrap_or_else(|| { bad = true; 256 }),
                "displacerMaxPlaces" => c.displacer.max_places = v.replace('_', "").parse().ok().filter(|x: &usize| (1..=65_535).contains(x)).unwrap_or_else(|| { bad = true; 256 }),
                "displacerNameMaxLength" => c.displacer.name_max_length = v.parse().ok().filter(|x: &usize| (1..=1024).contains(x)).unwrap_or_else(|| { bad = true; 64 }),
                "pedestalLabelsInverted" => c.displacer.pedestal_labels_inverted = v == "true",
                "isleEnabled" => c.isle.enabled = v == "true",
                "isleVoidMode" => c.isle.void_mode = v == "true",
                "isleCrystalY" => c.isle.crystal_y = v.parse().ok().filter(|y: &i32| (-64..=300).contains(y)).unwrap_or_else(|| { bad = true; 80 }),
                "isleSpacing" => c.isle.spacing = v.replace('_', "").parse().ok().filter(|x: &i32| *x >= 2000).unwrap_or_else(|| { bad = true; 10_000 }),
                "isleRadius" => c.isle.radius = v.parse().ok().filter(|x: &i32| (16..=400).contains(x)).unwrap_or_else(|| { bad = true; 160 }),
                "wardenCrystalShield" => c.warden.crystal_shield = v.parse().ok().filter(|x: &f64| x.is_finite()).map(|x: f64| x.max(20.0)).unwrap_or_else(|| { bad = true; 512.0 }),
                "wardenCrystalUnstableTicks" => c.warden.crystal_unstable_ticks = v.parse().ok().filter(|x: &u32| *x >= 1).unwrap_or_else(|| { bad = true; 200 }),
                "wardenHealth" => c.warden.health = v.parse().ok().filter(|x: &f64| x.is_finite() && *x >= 1.0).unwrap_or_else(|| { bad = true; 1000.0 }),
                "wardenShield" => c.warden.shield = v.replace('_', "").parse().ok().filter(|x: &f64| x.is_finite() && *x >= 0.0).unwrap_or_else(|| { bad = true; 16_000.0 }),
                "eclipseWeaponsBreakCrystalShield" => c.warden.eclipse_weapons_break_crystal_shield = v == "true",
                "eclipseShardDrops" => c.warden.shard_drops = v.parse().ok().filter(|x: &u32| *x <= 6400).unwrap_or_else(|| { bad = true; 5 }),
                "eclipseCrystalExplosion" => c.warden.crystal_explosion = v == "true",
                "wardenChargeAttack" => c.warden.charge_attack = v == "true",
                "magnetSound" => c.magnet_sound = v == "true",
                "skyControllerQuietSound" => c.sky_controller_quiet_sound = v == "true",
                "soulChance" => c.souls.chance = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; 1000 }),
                "animalSoulChance" => c.souls.animal_chance = v.replace('_', "").parse().unwrap_or_else(|_| { bad = true; 800 }),
                "soulEntityList" => c.souls.entity_list = list(),
                "soulEntityListIsAllowList" => c.souls.allow_list = v == "true",
                "bossSouls" => c.souls.boss_souls = v == "true",
                "spawnerDelayTicks" => match ints().as_deref().and_then(super::spawner::parse_delays) {
                    Some(d) => c.spawner.delays = d,
                    None => bad = true,
                },
                "chestBlockedNames" => c.chest.blocked_names = list(),
                "extractorCostMultiplier" => c.extractor_cost_multiplier = v.parse().ok().filter(|x: &f64| x.is_finite() && *x >= 0.0).unwrap_or_else(|| { bad = true; 1.0 }),
                _ => {}
            }
            if bad {
                errors.push(format!("{k}: bad value {v}"));
            }
        }
        if let Err(e) = c.validate() {
            errors.push(format!("{e:?}"));
            let d = Config::default();
            c.fusion_craft_ticks = d.fusion_craft_ticks;
            c.fusion_charge_ticks = d.fusion_charge_ticks;
        }
        (c, errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-VLT-12: a vaultCapacity list of 7 entries is rejected.
    #[test]
    fn t_vlt_12_seven_entries_rejected() {
        let mut c = Config::default();
        assert_eq!(c.set_vault_capacity(&[1, 2, 3, 4, 5, 6, 7]), Err(ConfigError::VaultCapacityLength(7)));
        let (parsed, errors) = Config::parse("vaultCapacity = [1, 2, 3, 4, 5, 6, 7]\n");
        assert_eq!(parsed.vault_capacity, Config::default().vault_capacity);
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn enchantability_must_be_positive() {
        let (c, errors) = Config::parse("enchantability = [10, 20, 30, 40]");
        assert_eq!(c.enchantability, [10, 20, 30, 40]);
        assert!(errors.is_empty());
        let (c, errors) = Config::parse("enchantability = [10, 0, 30, 40]");
        assert_eq!(c.enchantability, [12, 15, 25, 35]);
        assert_eq!(errors.len(), 1);
        let (c, errors) = Config::parse("enchantability = [10, 20]");
        assert_eq!(c.enchantability, [12, 15, 25, 35]);
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn equipment_keys_parse() {
        let (c, e) = Config::parse(
            "harvestSpeed = [1, 2, 3, 4]\nswingMult = [1, 1, 1, 1, 1, 1]\nenergyPerBlock = 1_000\n\
             baseEnergy = [1, 2, 3, 4]\nelytraBoostEnergy = [5, 6, 7]\nshieldUpkeepFactor = 0.001\n\
             dropUnsupportedModules = true\n",
        );
        assert!(e.is_empty(), "{e:?}");
        assert_eq!(c.harvest_speed, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(c.swing_mult, [1.0; 6]);
        assert_eq!(c.energy_per_block, 1000);
        assert_eq!(c.base_energy, [1, 2, 3, 4]);
        assert_eq!(c.elytra_boost_energy, [5, 6, 7]);
        assert_eq!(c.shield_upkeep_factor, 0.001);
        assert!(c.drop_unsupported_modules);
        let (d, e) = Config::parse("harvestSpeed = [1, 2]\n");
        assert_eq!(d.harvest_speed, Config::default().harvest_speed);
        assert_eq!(e.len(), 1);
    }

    #[test]
    fn module_overrides_parse() {
        let (c, e) = Config::parse(
            "module.eclipse_energy.capacity = 5_000\nmodule.corona_undying.heal = 8\n\
             module.corona_flight.flight_creative = true\nmodule.eclipse_nope.capacity = 1\n\
             module.eclipse_energy.bogus = 1\nmodule.eclipse_speed.speed = abc\n",
        );
        assert_eq!(c.module_overrides.len(), 3);
        assert_eq!(e.len(), 3, "{e:?}");
        assert_eq!(c.module_overrides[0], (Tier::Eclipse, Kind::Energy, "capacity".to_string(), 5000.0));
        // The same key twice keeps the last value.
        let (c, _) = Config::parse("module.eclipse_speed.speed = 1\nmodule.eclipse_speed.speed = 2\n");
        assert_eq!(c.module_overrides.len(), 1);
        assert_eq!(c.module_overrides[0].3, 2.0);
    }

    #[test]
    fn displacer_keys_parse() {
        let (c, e) = Config::parse(
            "blinkRange = 16
blinksPerPearl = 8
displacerMaxFuel = 2_048
blinkCooldownTicks = 10
             portalMaxArea = 100
portalMaxDistance = 12
displacerMaxPlaces = 32
displacerNameMaxLength = 20
pedestalLabelsInverted = true
",
        );
        assert!(e.is_empty(), "{e:?}");
        assert_eq!((c.displacer.blink_range, c.displacer.blinks_per_pearl, c.displacer.max_fuel), (16.0, 8, 2048));
        assert_eq!((c.displacer.blink_cooldown, c.displacer.portal_max_area, c.displacer.portal_max_distance), (10, 100, 12));
        assert_eq!((c.displacer.max_places, c.displacer.name_max_length, c.displacer.pedestal_labels_inverted), (32, 20, true));
        let (c, e) = Config::parse("blinksPerPearl = 0
blinkRange = -3
");
        assert_eq!((c.displacer.blinks_per_pearl, c.displacer.blink_range), (4, 32.0));
        assert_eq!(e.len(), 2);
    }

    #[test]
    fn defaults_and_parse() {
        let c = Config::default();
        assert_eq!(c.vault_cap(1), Some(45_500_000));
        assert_eq!(c.vault_cap(8), None);
        assert!(c.validate().is_ok());
        let (p, e) = Config::parse("fusionRange = 20\nfusionCraftTicks = [1, 2, 3, 40000]\n");
        assert_eq!(p.fusion_range, 20);
        assert_eq!(p.fusion_craft_ticks, [300, 220, 140, 60]);
        assert!(!e.is_empty());
    }

    #[test]
    fn device_keys_parse() {
        assert!(!Config::default().sky_controller_quiet_sound);
        let (c, e) = Config::parse("skyControllerQuietSound = true\n");
        assert!(e.is_empty(), "{e:?}");
        assert!(c.sky_controller_quiet_sound);
    }

    #[test]
    fn magnet_and_soul_keys_parse() {
        let d = Config::default();
        assert!(d.magnet_sound);
        assert_eq!((d.souls.chance, d.souls.animal_chance, d.souls.allow_list, d.souls.boss_souls), (1000, 800, false, false));
        assert!(d.souls.entity_list.is_empty());
        let (c, e) = Config::parse("magnetSound = false
soulChance = 2_000
animalSoulChance = 400
soulEntityList = [minecraft:zombie, \"minecraft:cow\"]
soulEntityListIsAllowList = true
bossSouls = true
");
        assert!(e.is_empty(), "{e:?}");
        assert!(!c.magnet_sound);
        assert_eq!((c.souls.chance, c.souls.animal_chance, c.souls.allow_list, c.souls.boss_souls), (2000, 400, true, true));
        assert_eq!(c.souls.entity_list, vec!["minecraft:zombie".to_string(), "minecraft:cow".to_string()]);
        let (c, e) = Config::parse("soulChance = -5
animalSoulChance = many
");
        assert_eq!(e.len(), 2);
        assert_eq!((c.souls.chance, c.souls.animal_chance), (1000, 800));
    }

    #[test]
    fn isle_and_warden_keys_parse() {
        let (c, e) = Config::parse("isleEnabled = false
isleVoidMode = true
isleCrystalY = 100
isleSpacing = 20_000
isleRadius = 80
wardenCrystalShield = 5
wardenCrystalUnstableTicks = 100
wardenHealth = 2000
wardenShield = 8000
eclipseWeaponsBreakCrystalShield = false
eclipseShardDrops = 9
eclipseCrystalExplosion = false
wardenChargeAttack = false
");
        assert!(e.is_empty(), "{e:?}");
        assert_eq!((c.isle.enabled, c.isle.void_mode, c.isle.crystal_y, c.isle.spacing, c.isle.radius), (false, true, 100, 20_000, 80));
        // The crystal shield is at least 20.
        assert_eq!((c.warden.crystal_shield, c.warden.crystal_unstable_ticks, c.warden.health, c.warden.shield), (20.0, 100, 2000.0, 8000.0));
        assert_eq!((c.warden.eclipse_weapons_break_crystal_shield, c.warden.shard_drops, c.warden.crystal_explosion, c.warden.charge_attack), (false, 9, false, false));
        let (c, e) = Config::parse("isleSpacing = 10
wardenHealth = -1
");
        assert_eq!(e.len(), 2);
        assert_eq!((c.isle.spacing, c.warden.health), (10_000, 1000.0));
        // The defaults (12): the charge bite on (Q29), the crystal explosion on.
        let d = Config::default();
        assert!(d.warden.charge_attack && d.warden.crystal_explosion && d.isle.enabled);
    }
}
