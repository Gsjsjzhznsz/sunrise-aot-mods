//! Soul drops (11 "Reaper enchantment"): the chance modifier from the weapon's reaper level and the Reaper
//! enchantment, the odds for mobs and animals, and which kills and which mobs can drop a `bottled_soul`.

/// Souls and spawner options (12 "Souls and spawner"; the spawner delays wait for the spawner's second pass).
#[derive(Clone, Debug, PartialEq)]
pub struct SoulConfig {
    /// `soulChance`: a non-animal drops with 1 / max(1, floor(soulChance / m)).
    pub chance: u32,
    /// `animalSoulChance`: the same for animals (land or water).
    pub animal_chance: u32,
    /// `soulEntityList`: entity type ids, a blacklist unless `allow_list`.
    pub entity_list: Vec<String>,
    /// `soulEntityListIsAllowList`.
    pub allow_list: bool,
    /// `bossSouls`: bosses (`c:bosses`) drop souls too.
    pub boss_souls: bool,
}

impl Default for SoulConfig {
    fn default() -> Self {
        SoulConfig { chance: 1000, animal_chance: 800, entity_list: Vec::new(), allow_list: false, boss_souls: false }
    }
}

/// The Reaper enchantment's levels (00-index, 11).
pub const REAPER_MAX_LEVEL: u32 = 5;

/// The chance modifier m: the held item's reaper level (02) plus its Reaper enchantment level.
pub fn modifier(item_reaper_level: u8, reaper_enchantment: u32) -> u32 {
    item_reaper_level as u32 + reaper_enchantment
}

/// The soul chance as 1 in n, or None when m = 0 (no soul).
pub fn one_in(m: u32, animal: bool, cfg: &SoulConfig) -> Option<u32> {
    if m == 0 {
        return None;
    }
    let base = if animal { cfg.animal_chance } else { cfg.chance };
    Some((base / m).max(1))
}

/// The kill that can give a soul: a player's direct melee hit or an arrow they shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blow {
    Melee,
    Arrow,
    Other,
}

/// What died.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Victim<'a> {
    /// Its entity type id (`minecraft:zombie`).
    pub kind: &'a str,
    pub is_player: bool,
    pub is_boss: bool,
}

/// Whether this victim can drop a soul at all: never players; bosses only with `bossSouls`; the entity list as a
/// blacklist or, with `soulEntityListIsAllowList`, the only ones allowed.
pub fn may_drop(v: &Victim<'_>, cfg: &SoulConfig) -> bool {
    if v.is_player || (v.is_boss && !cfg.boss_souls) {
        return false;
    }
    let listed = cfg.entity_list.iter().any(|e| e == v.kind);
    listed == cfg.allow_list
}

/// One roll: `r` uniform in 0..1 against 1 in `n`.
pub fn rolls(n: u32, r: f64) -> bool {
    r * (n.max(1) as f64) < 1.0
}

/// The whole decision for one death: a soul drops when the blow counts, the victim may drop one, m > 0 and the
/// roll wins.
pub fn drops_soul(blow: Blow, v: &Victim<'_>, animal: bool, m: u32, r: f64, cfg: &SoulConfig) -> bool {
    if blow == Blow::Other || !may_drop(v, cfg) {
        return false;
    }
    one_in(m, animal, cfg).is_some_and(|n| rolls(n, r))
}

/// Reaper's enchanting costs per level (11): min 1 + 10 (level - 1), max 51 + 10 (level - 1).
pub fn enchanting_cost(level: u32) -> (u32, u32) {
    let k = level.max(1) - 1;
    (1 + 10 * k, 51 + 10 * k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::reaper_level;
    use crate::logic::modules::Host;
    use crate::logic::Tier;

    fn zombie() -> Victim<'static> {
        Victim { kind: "minecraft:zombie", is_player: false, is_boss: false }
    }

    /// T-SL-1: a corona sword (reaper 1) without the enchantment: zombie 1/1000, cow 1/800.
    #[test]
    fn t_sl_1_corona_sword() {
        let cfg = SoulConfig::default();
        let m = modifier(reaper_level(Host::Sword, Tier::Corona), 0);
        assert_eq!(m, 1);
        assert_eq!(one_in(m, false, &cfg), Some(1000));
        assert_eq!(one_in(m, true, &cfg), Some(800));
        assert!(drops_soul(Blow::Melee, &zombie(), false, m, 0.0009, &cfg));
        assert!(!drops_soul(Blow::Melee, &zombie(), false, m, 0.0011, &cfg));
    }

    /// T-SL-2: a radiant staff (reaper 3) with Reaper V: m = 8, the zombie chance 1/125.
    #[test]
    fn t_sl_2_radiant_staff_reaper_v() {
        let cfg = SoulConfig::default();
        let m = modifier(reaper_level(Host::Staff, Tier::Radiant), REAPER_MAX_LEVEL);
        assert_eq!(m, 8);
        assert_eq!(one_in(m, false, &cfg), Some(125));
        assert_eq!(one_in(m, true, &cfg), Some(100));
    }

    /// T-SL-3: a non-reaper item (a stick) never drops a soul.
    #[test]
    fn t_sl_3_no_reaper_no_soul() {
        let cfg = SoulConfig::default();
        assert_eq!(one_in(0, false, &cfg), None);
        assert!(!drops_soul(Blow::Melee, &zombie(), false, 0, 0.0, &cfg));
        // Tools without a reaper level count only the enchantment.
        assert_eq!(modifier(reaper_level(Host::Pickaxe, Tier::Eclipse), 0), 0);
    }

    #[test]
    fn who_and_how() {
        let mut cfg = SoulConfig::default();
        let player = Victim { kind: "minecraft:player", is_player: true, is_boss: false };
        let dragon = Victim { kind: "minecraft:ender_dragon", is_player: false, is_boss: true };
        assert!(!drops_soul(Blow::Melee, &player, false, 100, 0.0, &cfg));
        assert!(!drops_soul(Blow::Other, &zombie(), false, 100, 0.0, &cfg), "only melee or arrow kills");
        assert!(drops_soul(Blow::Arrow, &zombie(), false, 1000, 0.99, &cfg), "1 in max(1, 1) always wins");
        assert!(!may_drop(&dragon, &cfg));
        cfg.boss_souls = true;
        assert!(may_drop(&dragon, &cfg));
        cfg.entity_list = vec!["minecraft:zombie".into()];
        assert!(!may_drop(&zombie(), &cfg), "a blacklist by default");
        cfg.allow_list = true;
        assert!(may_drop(&zombie(), &cfg));
        assert!(!may_drop(&Victim { kind: "minecraft:skeleton", ..zombie() }, &cfg));
        assert_eq!(enchanting_cost(1), (1, 51));
        assert_eq!(enchanting_cost(5), (41, 91));
    }
}
