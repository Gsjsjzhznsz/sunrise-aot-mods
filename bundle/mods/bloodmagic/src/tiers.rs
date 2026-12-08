//! The altar's structure: AltarTier (each tier's components, offsets from the altar), ComponentType, AltarComponent
//! and BloodRuneType, as the Java mod builds them. Pure data: `altar_world.rs` reads the world against it.

/// ComponentType: what a position of the structure must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Component {
    Glowstone,
    Bloodstone,
    Beacon,
    BloodRune,
    Crystal,
    /// Any block that is neither air nor a liquid (AltarComponent's one-argument constructor).
    NotAir,
}

impl Component {
    /// ComponentType's lang key, `chat.bloodmagic.altar.comp.<name>`.
    #[allow(dead_code, reason = "AltarUtil's API, kept for the altar HUD and guide (later milestones)")]
    pub fn key(self) -> &'static str {
        match self {
            Component::Glowstone => "chat.bloodmagic.altar.comp.glowstone",
            Component::Bloodstone => "chat.bloodmagic.altar.comp.bloodstone",
            Component::Beacon => "chat.bloodmagic.altar.comp.beacon",
            Component::BloodRune => "chat.bloodmagic.altar.comp.bloodrune",
            Component::Crystal => "chat.bloodmagic.altar.comp.crystal",
            Component::NotAir => "chat.bloodmagic.altar.comp.notair",
        }
    }
}

/// AltarComponent: an offset from the altar, what it must hold, and whether a rune there upgrades the altar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub offset: [i32; 3],
    pub component: Component,
    pub upgrade_slot: bool,
}

const fn part(x: i32, y: i32, z: i32, component: Component, upgrade_slot: bool) -> Part {
    Part { offset: [x, y, z], component, upgrade_slot }
}

/// AltarTier: ONE to SIX, by ordinal. `to_int` is AltarTier.toInt (ordinal + 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Tier {
    #[default]
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
}

pub const TIERS: [Tier; 6] = [Tier::One, Tier::Two, Tier::Three, Tier::Four, Tier::Five, Tier::Six];

impl Tier {
    pub fn ordinal(self) -> i32 {
        self as i32
    }

    pub fn to_int(self) -> i32 {
        self.ordinal() + 1
    }

    /// `name()`, as the Java altar saves it (`upgradeLevel`, `currentTierDisplayed`).
    pub fn name(self) -> &'static str {
        ["ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX"][self as usize]
    }

    /// `Enums.getIfPresent(AltarTier.class, name).or(AltarTier.ONE)`.
    pub fn from_name(name: &str) -> Tier {
        TIERS.into_iter().find(|t| t.name() == name).unwrap_or(Tier::One)
    }

    /// AltarTier.getAltarComponents: tier FOUR and up repeat the tier below's components first, as the Java
    /// builders do (THREE does not repeat TWO's: its upgrade slots differ).
    pub fn parts(self) -> Vec<Part> {
        use Component::*;
        let mut out = Vec::new();
        match self {
            Tier::One => {}
            Tier::Two => {
                out.extend([
                    part(-1, -1, -1, BloodRune, false),
                    part(0, -1, -1, BloodRune, true),
                    part(1, -1, -1, BloodRune, false),
                    part(-1, -1, 0, BloodRune, true),
                    part(1, -1, 0, BloodRune, true),
                    part(-1, -1, 1, BloodRune, false),
                    part(0, -1, 1, BloodRune, true),
                    part(1, -1, 1, BloodRune, false),
                ]);
            }
            Tier::Three => {
                for (x, z) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    out.push(part(x, -1, z, BloodRune, true));
                }
                for (x, z) in [(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                    out.push(part(x, -1, z, NotAir, false));
                    out.push(part(x, 0, z, NotAir, false));
                }
                for (x, z) in [(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                    out.push(part(x, 1, z, Glowstone, false));
                }
                for i in -2..=2 {
                    out.push(part(3, -2, i, BloodRune, true));
                    out.push(part(-3, -2, i, BloodRune, true));
                    out.push(part(i, -2, 3, BloodRune, true));
                    out.push(part(i, -2, -3, BloodRune, true));
                }
            }
            Tier::Four => {
                out.extend(Tier::Three.parts());
                for i in -3..=3 {
                    out.push(part(5, -3, i, BloodRune, true));
                    out.push(part(-5, -3, i, BloodRune, true));
                    out.push(part(i, -3, 5, BloodRune, true));
                    out.push(part(i, -3, -5, BloodRune, true));
                }
                for i in -2..=1 {
                    out.push(part(5, i, 5, NotAir, false));
                    out.push(part(5, i, -5, NotAir, false));
                    out.push(part(-5, i, -5, NotAir, false));
                    out.push(part(-5, i, 5, NotAir, false));
                }
                for (x, z) in [(5, 5), (5, -5), (-5, -5), (-5, 5)] {
                    out.push(part(x, 2, z, Bloodstone, false));
                }
            }
            Tier::Five => {
                out.extend(Tier::Four.parts());
                for (x, z) in [(-8, 8), (-8, -8), (8, -8), (8, 8)] {
                    out.push(part(x, -4, z, Beacon, false));
                }
                for i in -6..=6 {
                    out.push(part(8, -4, i, BloodRune, true));
                    out.push(part(-8, -4, i, BloodRune, true));
                    out.push(part(i, -4, 8, BloodRune, true));
                    out.push(part(i, -4, -8, BloodRune, true));
                }
            }
            Tier::Six => {
                out.extend(Tier::Five.parts());
                for i in -4..=2 {
                    out.push(part(11, i, 11, NotAir, false));
                    out.push(part(-11, i, -11, NotAir, false));
                    out.push(part(11, i, -11, NotAir, false));
                    out.push(part(-11, i, 11, NotAir, false));
                }
                for (x, z) in [(11, 11), (-11, -11), (11, -11), (-11, 11)] {
                    out.push(part(x, 3, z, Crystal, false));
                }
                for i in -9..=9 {
                    out.push(part(11, -5, i, BloodRune, true));
                    out.push(part(-11, -5, i, BloodRune, true));
                    out.push(part(i, -5, 11, BloodRune, true));
                    out.push(part(i, -5, -11, BloodRune, true));
                }
            }
        }
        out
    }
}

/// BloodRuneType, by ordinal (AltarUpgrade's EnumMap keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rune {
    Blank,
    Speed,
    Efficiency,
    Sacrifice,
    SelfSacrifice,
    Displacement,
    Capacity,
    AugmentedCapacity,
    Orb,
    Acceleration,
    Charging,
}

/// The rune blocks: id, BloodRuneType and getRuneCount (BlockBloodRune's strength: the `2` runes count twice).
pub const RUNE_BLOCKS: [(&str, Rune, i32); 19] = [
    ("bloodmagic:blankrune", Rune::Blank, 1),
    ("bloodmagic:speedrune", Rune::Speed, 1),
    ("bloodmagic:sacrificerune", Rune::Sacrifice, 1),
    ("bloodmagic:selfsacrificerune", Rune::SelfSacrifice, 1),
    ("bloodmagic:dislocationrune", Rune::Displacement, 1),
    ("bloodmagic:altarcapacityrune", Rune::Capacity, 1),
    ("bloodmagic:bettercapacityrune", Rune::AugmentedCapacity, 1),
    ("bloodmagic:orbcapacityrune", Rune::Orb, 1),
    ("bloodmagic:accelerationrune", Rune::Acceleration, 1),
    ("bloodmagic:chargingrune", Rune::Charging, 1),
    ("bloodmagic:selfsacrificerune2", Rune::SelfSacrifice, 2),
    ("bloodmagic:speedrune2", Rune::Speed, 2),
    ("bloodmagic:sacrificerune2", Rune::Sacrifice, 2),
    ("bloodmagic:dislocationrune2", Rune::Displacement, 2),
    ("bloodmagic:altarcapacityrune2", Rune::Capacity, 2),
    ("bloodmagic:bettercapacityrune2", Rune::AugmentedCapacity, 2),
    ("bloodmagic:orbcapacityrune2", Rune::Orb, 2),
    ("bloodmagic:accelerationrune2", Rune::Acceleration, 2),
    ("bloodmagic:chargingrune2", Rune::Charging, 2),
];

/// BloodMagicCorePlugin's registerAltarComponent calls: the default state of each block that counts as a component.
/// (Hellforged blocks, the BEACON components of tier five, come with a later milestone; with no block registered
/// under the id, nothing matches, as an absent block would in Java.)
pub fn component_blocks(component: Component) -> Vec<&'static str> {
    match component {
        Component::Glowstone => vec![
            "minecraft:glowstone",
            "minecraft:sea_lantern",
            "minecraft:shroomlight",
            "minecraft:ochre_froglight",
            "minecraft:pearlescent_froglight",
            "minecraft:verdant_froglight",
        ],
        Component::Bloodstone => vec!["bloodmagic:largebloodstonebrick", "bloodmagic:bloodstonebrick"],
        Component::Beacon => vec![
            "bloodmagic:dungeon_metal",
            "bloodmagic:dungeon_metal_corrosive",
            "bloodmagic:dungeon_metal_destructive",
            "bloodmagic:dungeon_metal_steadfast",
            "bloodmagic:dungeon_metal_vengeful",
        ],
        Component::BloodRune => RUNE_BLOCKS.iter().map(|(id, _, _)| *id).collect(),
        // "literally call this to get t6 in your pack/add-on": none by default.
        Component::Crystal => Vec::new(),
        Component::NotAir => Vec::new(),
    }
}

/// AltarUpgrade: the summed rune levels of the upgrade slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Upgrades([i32; 11]);

impl Upgrades {
    pub fn upgrade(&mut self, rune: Rune, count: i32) {
        self.0[rune as usize] += count;
    }

    pub fn level(&self, rune: Rune) -> i32 {
        self.0[rune as usize]
    }
}

/// What the world holds at one component position, for `tier_of`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Air, or a liquid block.
    AirOrLiquid,
    /// A block that is one of the component's states (`validStates.contains(worldState)`).
    Matches,
    /// Any other block.
    Other,
}

/// AltarUtil.getTier: the highest tier whose components (and every lower tier's) are all in place. `cell` answers
/// for an offset and component.
pub fn tier_of(mut cell: impl FnMut([i32; 3], Component) -> Cell) -> Tier {
    let mut last = Tier::One;
    for tier in TIERS {
        for part in tier.parts() {
            let here = cell(part.offset, part.component);
            if part.component == Component::NotAir && here != Cell::AirOrLiquid {
                continue;
            }
            if here != Cell::Matches {
                return last;
            }
        }
        last = tier;
    }
    last
}

/// AltarUtil.getUpgrades: the runes in `tier`'s upgrade slots. `rune` answers the rune type and count at an offset.
pub fn upgrades_of(tier: Tier, mut rune: impl FnMut([i32; 3]) -> Option<(Rune, i32)>) -> Upgrades {
    let mut out = Upgrades::default();
    for part in tier.parts() {
        if !part.upgrade_slot || part.component != Component::BloodRune {
            continue;
        }
        if let Some((kind, count)) = rune(part.offset) {
            out.upgrade(kind, count);
        }
    }
    out
}

/// AltarUtil.getFirstMissingComponent: the first component, in tier order, that is not in place.
#[allow(dead_code, reason = "AltarUtil's API, kept for the altar HUD and guide (later milestones)")]
pub fn first_missing(mut cell: impl FnMut([i32; 3], Component) -> Cell) -> Option<([i32; 3], Component)> {
    for tier in TIERS {
        for part in tier.parts() {
            let here = cell(part.offset, part.component);
            if part.component == Component::NotAir && here != Cell::AirOrLiquid {
                continue;
            }
            if here != Cell::Matches {
                return Some((part.offset, part.component));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn world(blocks: &HashMap<[i32; 3], Component>) -> impl FnMut([i32; 3], Component) -> Cell + '_ {
        move |pos, component| match blocks.get(&pos) {
            None => Cell::AirOrLiquid,
            Some(c) if *c == component => Cell::Matches,
            Some(_) => Cell::Other,
        }
    }

    fn build(tier: Tier) -> HashMap<[i32; 3], Component> {
        let mut blocks = HashMap::new();
        for t in TIERS.into_iter().filter(|t| *t <= tier) {
            for p in t.parts() {
                // A NOTAIR pillar is any block: stone, here.
                let c = if p.component == Component::NotAir { Component::Crystal } else { p.component };
                blocks.insert(p.offset, c);
            }
        }
        blocks
    }

    #[test]
    fn tier_counts_match_java() {
        assert_eq!(Tier::Two.parts().len(), 8);
        // 8 runes, 8 pillar blocks, 4 glowstone, 20 runes.
        assert_eq!(Tier::Three.parts().len(), 40);
        assert_eq!(Tier::Four.parts().len(), 40 + 28 + 16 + 4);
        assert_eq!(Tier::Five.parts().len(), 88 + 4 + 52);
        assert_eq!(Tier::Six.parts().len(), 144 + 28 + 4 + 76);
    }

    #[test]
    fn a_bare_altar_is_tier_one() {
        assert_eq!(tier_of(world(&HashMap::new())), Tier::One);
    }

    #[test]
    fn each_built_tier_is_found() {
        for tier in [Tier::Two, Tier::Three, Tier::Four] {
            assert_eq!(tier_of(world(&build(tier))), tier, "{tier:?}");
        }
    }

    #[test]
    fn one_missing_rune_drops_a_tier() {
        let mut blocks = build(Tier::Three);
        blocks.remove(&[3, -2, 0]);
        assert_eq!(tier_of(world(&blocks)), Tier::Two);
        assert_eq!(first_missing(world(&blocks)), Some(([3, -2, 0], Component::BloodRune)));
    }

    #[test]
    fn a_liquid_pillar_is_missing() {
        let mut blocks = build(Tier::Three);
        blocks.remove(&[-3, 0, -3]);
        assert_eq!(tier_of(world(&blocks)), Tier::Two);
    }

    #[test]
    fn tier_two_corners_are_no_upgrade_slots() {
        let upgrades = upgrades_of(Tier::Two, |pos| Some(if pos[0] != 0 && pos[2] != 0 {
            (Rune::Speed, 1)
        } else {
            (Rune::Capacity, 2)
        }));
        assert_eq!(upgrades.level(Rune::Speed), 0);
        assert_eq!(upgrades.level(Rune::Capacity), 8);
    }

    #[test]
    fn tier_names_round_trip() {
        for tier in TIERS {
            assert_eq!(Tier::from_name(tier.name()), tier);
        }
        assert_eq!(Tier::from_name("SEVEN"), Tier::One);
    }
}
