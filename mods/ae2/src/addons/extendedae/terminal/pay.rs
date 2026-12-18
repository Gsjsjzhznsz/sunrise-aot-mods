//! What an anvil craft costs: XP fluid in the network first, then the player's levels.

use crate::api::Pos;
use crate::api::storage::{extract, list};
use crate::api::{Actionable, AeKey, KeyType};
use mod_api::{FluidKey, Host, Identifier, PlayerRef, ServerHost};

/// Upstream's rate: millibuckets of experience fluid for one point.
pub(super) const MB_PER_POINT: i64 = 20;

/// The fluids that count as experience (`#c:experience`).
const XP_TAG: &str = "c:experience";

/// The points a player needs from level 0 to reach `levels` (`ExperienceUtil`'s total for a level).
pub(super) fn points_for_levels(levels: i32) -> i64 {
    let l = i64::from(levels.max(0));
    match l {
        0..=16 => l * l + 6 * l,
        17..=31 => (5 * l * l - 81 * l + 720) / 2,
        _ => (9 * l * l - 325 * l + 4440) / 2,
    }
}

/// Where the cost can come from.
pub(super) trait Funds {
    /// Creative players pay nothing.
    fn free(&self) -> bool;
    /// The experience fluid the network holds, in mB.
    fn fluid_mb(&mut self) -> i64;
    /// Takes exactly `mb` of experience fluid from the network; false (and nothing taken) when it cannot.
    fn draw_fluid(&mut self, mb: i64) -> bool;
    /// The player's experience level.
    fn levels(&mut self) -> Option<i32>;
    fn set_levels(&mut self, levels: i32) -> bool;
}

/// Pays `levels` levels of cost: all from the network's experience fluid when it holds enough, else from the
/// player's levels. False, with nothing changed, when neither can.
pub(super) fn pay(funds: &mut dyn Funds, levels: i32) -> bool {
    if levels <= 0 || funds.free() {
        return true;
    }
    let mb = points_for_levels(levels).saturating_mul(MB_PER_POINT);
    if funds.fluid_mb() >= mb && funds.draw_fluid(mb) {
        return true;
    }
    match funds.levels() {
        Some(have) if have >= levels => funds.set_levels(have - levels),
        _ => false,
    }
}

/// The network of the terminal at `pos` and the player at the anvil.
pub(super) struct HostFunds<'a> {
    pub(super) host: &'a mut dyn ServerHost,
    pub(super) pos: Pos,
    pub(super) player: PlayerRef,
}

impl HostFunds<'_> {
    fn fluids(&mut self) -> Vec<(AeKey, i64)> {
        let host: &dyn Host = &*self.host;
        let Some(tag) = Identifier::parse(XP_TAG).ok().and_then(|id| host.tags().key(&id)) else { return Vec::new() };
        let held: Vec<(AeKey, i64)> = list(self.host, self.pos)
            .into_iter()
            .filter(|(key, amount)| *amount > 0 && key.key_type() == KeyType::Fluids)
            .collect();
        let host: &dyn Host = &*self.host;
        held.into_iter()
            .filter(|(key, _)| {
                host.fluid_key(key.id())
                    .is_some_and(|fluid| host.tags().fluid_in_tag(fluid, tag.typed::<FluidKey>()) == Some(true))
            })
            .collect()
    }
}

impl Funds for HostFunds<'_> {
    fn free(&self) -> bool {
        self.player.is_creative(&*self.host) == Some(true)
    }

    fn fluid_mb(&mut self) -> i64 {
        self.fluids().iter().map(|(_, amount)| amount).sum()
    }

    fn draw_fluid(&mut self, mb: i64) -> bool {
        let mut plan = Vec::new();
        let mut left = mb;
        for (key, amount) in self.fluids() {
            let take = amount.min(left);
            let can = extract(self.host, self.pos, &key, take, Actionable::Simulate);
            left -= can;
            plan.push((key, can));
            if left <= 0 {
                break;
            }
        }
        if left > 0 {
            return false;
        }
        for (key, take) in plan {
            extract(self.host, self.pos, &key, take, Actionable::Modulate);
        }
        true
    }

    fn levels(&mut self) -> Option<i32> {
        Some(self.player.experience(&*self.host)?.level)
    }

    fn set_levels(&mut self, levels: i32) -> bool {
        self.player.set_experience_levels(self.host, levels)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[derive(Default)]
    pub(crate) struct Wallet {
        pub(crate) creative: bool,
        pub(crate) fluid: i64,
        pub(crate) level: i32,
        pub(crate) drawn: i64,
    }

    impl Funds for Wallet {
        fn free(&self) -> bool {
            self.creative
        }

        fn fluid_mb(&mut self) -> i64 {
            self.fluid
        }

        fn draw_fluid(&mut self, mb: i64) -> bool {
            if mb > self.fluid {
                return false;
            }
            self.fluid -= mb;
            self.drawn += mb;
            true
        }

        fn levels(&mut self) -> Option<i32> {
            Some(self.level)
        }

        fn set_levels(&mut self, levels: i32) -> bool {
            self.level = levels;
            true
        }
    }

    #[test]
    fn points_follow_vanillas_level_curve() {
        let known = [
            (0, 0),
            (1, 7),
            (5, 55),
            (10, 160),
            (16, 352),
            (17, 394),
            (20, 550),
            (30, 1395),
            (31, 1507),
            (32, 1628),
            (39, 2727),
        ];
        for (levels, points) in known {
            assert_eq!(points_for_levels(levels), points, "level {levels}");
        }
        assert_eq!(points_for_levels(-3), 0);
    }

    #[test]
    fn the_network_fluid_pays_first_at_20_mb_a_point() {
        let mut w = Wallet { fluid: 2_000, level: 30, ..Wallet::default() };
        assert!(pay(&mut w, 5));
        assert_eq!((w.drawn, w.fluid, w.level), (55 * MB_PER_POINT, 900, 30));
    }

    #[test]
    fn levels_pay_when_the_fluid_falls_short_and_the_fluid_stays_whole() {
        let mut w = Wallet { fluid: 1_099, level: 8, ..Wallet::default() };
        assert!(pay(&mut w, 5));
        assert_eq!((w.drawn, w.fluid, w.level), (0, 1_099, 3));
    }

    #[test]
    fn without_fluid_or_levels_nothing_changes() {
        let mut w = Wallet { fluid: 10, level: 4, ..Wallet::default() };
        assert!(!pay(&mut w, 5));
        assert_eq!((w.drawn, w.fluid, w.level), (0, 10, 4));
    }

    #[test]
    fn creative_pays_nothing_and_a_free_craft_asks_nothing() {
        let mut w = Wallet { creative: true, ..Wallet::default() };
        assert!(pay(&mut w, 39));
        assert!(pay(&mut Wallet::default(), 0));
        assert_eq!((w.drawn, w.level), (0, 0));
    }
}
