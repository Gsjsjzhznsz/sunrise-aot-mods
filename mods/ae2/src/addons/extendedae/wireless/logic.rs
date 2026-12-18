//! The connector's and hub's rules without the world: range, power, status, ports, colour and saved keys.

use crate::api::Pos;
use mod_api::{Compound, JavaString, Tag};

/// `wirelessMaxRange`.
pub(super) const MAX_RANGE: f64 = 1000.0;
/// `wirelessPowerMultiplier`.
const POWER_MULTIPLIER: f64 = 1.0;
pub(super) const HUB_PORTS: usize = 8;
pub(super) const CARD_SLOTS: usize = 4;
pub(super) const ENERGY_CARD: &str = "ae2:energy_card";
/// A `DENSE_CAPACITY` node's channels.
pub(super) const CHANNELS: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Connector,
    Hub,
}

impl Kind {
    pub(super) const ALL: [Self; 2] = [Self::Connector, Self::Hub];

    pub(super) const fn block(self) -> &'static str {
        match self {
            Self::Connector => "extendedae:wireless_connect",
            Self::Hub => "extendedae:wireless_hub",
        }
    }

    pub(super) const fn menu(self) -> &'static str {
        match self {
            Self::Connector => super::WIRELESS_CONNECTOR_MENU,
            Self::Hub => super::WIRELESS_HUB_MENU,
        }
    }

    pub(super) const fn ports(self) -> usize {
        match self {
            Self::Connector => 1,
            Self::Hub => HUB_PORTS,
        }
    }

    pub(super) fn of_block(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.block() == id)
    }

    pub(super) fn of_menu(menu: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.menu() == menu)
    }

    /// Upstream's saved key of a port's frequency.
    pub(super) fn freq_key(self, port: usize) -> JavaString {
        match self {
            Self::Connector => JavaString::from("freq"),
            Self::Hub => JavaString::from(format!("freq{port}").as_str()),
        }
    }
}

/// Each port's saved frequency, 0 for none.
pub(super) fn read_freqs(nbt: &Compound, kind: Kind) -> Vec<i64> {
    (0..kind.ports())
        .map(|port| match nbt.get(&kind.freq_key(port)) {
            Some(Tag::Long(f)) => *f,
            _ => 0,
        })
        .collect()
}

/// `AEColor`'s names in ordinal order, which the `color` blockstate numbers.
const COLORS: [&str; 17] = [
    "WHITE", "ORANGE", "MAGENTA", "LIGHT_BLUE", "YELLOW", "LIME", "PINK", "GRAY", "LIGHT_GRAY", "CYAN", "PURPLE", "BLUE", "BROWN", "GREEN",
    "RED", "BLACK", "TRANSPARENT",
];
const COLOR_STATES: [&str; 17] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];

/// The `color` blockstate value for the saved colour; transparent when none is saved.
pub(super) fn color_state(nbt: &Compound) -> &'static str {
    let saved = match nbt.get(&JavaString::from("color")) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    COLOR_STATES[COLORS.iter().position(|c| *c == saved).unwrap_or(COLORS.len() - 1)]
}

pub(super) fn distance(a: Pos, b: Pos) -> f64 {
    (0..3).map(|i| (f64::from(a[i]) - f64::from(b[i])).powi(2)).sum::<f64>().sqrt()
}

pub(super) fn in_range(a: Pos, b: Pos) -> bool {
    distance(a, b) <= MAX_RANGE
}

/// `max(1, d·ln d·(1 − 0.1·cards)) × multiplier` with `d` at least e.
fn link_power(distance: f64, cards: u32) -> f64 {
    let d = distance.max(std::f64::consts::E);
    let saved = 0.1 * f64::from(cards.min(CARD_SLOTS as u32));
    (d * d.ln() * (1.0 - saved)).max(1.0) * POWER_MULTIPLIER
}

/// The node's idle draw: the sum over its connected links, or the multiplier alone without one.
pub(super) fn idle_power(distances: impl IntoIterator<Item = f64>, cards: u32) -> f64 {
    distances.into_iter().map(|d| link_power(d, cards)).reduce(|a, b| a + b).unwrap_or(POWER_MULTIPLIER)
}

/// `WirelessStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Unconnected,
    Working,
    RemoteError,
    NoPower,
}

impl Status {
    const ALL: [Self; 4] = [Self::Unconnected, Self::Working, Self::RemoteError, Self::NoPower];

    pub(super) fn of(freq: i64, linked: bool, powered: bool) -> Self {
        match (freq, linked, powered) {
            (0, ..) => Self::Unconnected,
            (_, false, _) => Self::RemoteError,
            (_, true, true) => Self::Working,
            (_, true, false) => Self::NoPower,
        }
    }

    pub(super) fn code(self) -> u8 {
        self as u8
    }

    pub(super) fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(usize::from(code)).copied()
    }

    /// The lang key and its English text.
    pub(super) fn name(self) -> (&'static str, &'static str) {
        match self {
            Self::Unconnected => ("gui.wireless_connect.status.unconnected", "Unconnected"),
            Self::Working => ("gui.wireless_connect.status.working", "Working"),
            Self::RemoteError => ("gui.wireless_connect.status.remote_error", "Remote Error"),
            Self::NoPower => ("gui.wireless_connect.status.no_power", "No Power"),
        }
    }

    pub(super) fn description(self) -> (&'static str, &'static str) {
        match self {
            Self::Unconnected => ("gui.wireless_connect.status.unconnected.desc", "This Wireless Connector hasn't been connected to a connector."),
            Self::Working => ("gui.wireless_connect.status.working.desc", "Everything is running fine."),
            Self::RemoteError => ("gui.wireless_connect.status.remote_error.desc", "The bounded connector is missing or not working."),
            Self::NoPower => ("gui.wireless_connect.status.no_power.desc", "This Wireless Connector needs more power."),
        }
    }
}

/// The port a new frequency goes to: a connector's one port, else the hub's first without a link; None when full.
pub(super) fn open_port(kind: Kind, linked: impl Fn(usize) -> bool) -> Option<usize> {
    match kind {
        Kind::Connector => Some(0),
        Kind::Hub => (0..HUB_PORTS).find(|port| !linked(*port)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::E;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn power_follows_d_ln_d_with_a_tenth_off_a_card() {
        for (d, base) in [(1.0, E), (E, E), (100.0, 100.0 * 100f64.ln()), (1000.0, 1000.0 * 1000f64.ln())] {
            for cards in 0..=4 {
                let want = base * (1.0 - 0.1 * f64::from(cards));
                assert!(close(idle_power([d], cards), want), "d {d} cards {cards}");
            }
        }
        assert!((idle_power([36.0], 0) - 129.0).abs() < 0.05);
        assert!((idle_power([36.0], 4) - 77.4).abs() < 0.05);
        assert!(close(idle_power([100.0], 9), idle_power([100.0], 4)));
    }

    #[test]
    fn a_hub_draws_the_sum_of_its_links_and_an_unlinked_end_the_multiplier() {
        assert_eq!(idle_power([], 4), 1.0);
        assert!(close(idle_power([10.0, 100.0], 1), link_power(10.0, 1) + link_power(100.0, 1)));
    }

    #[test]
    fn range_is_a_thousand_blocks_straight_line() {
        assert!(in_range([0, 0, 0], [1000, 0, 0]));
        assert!(!in_range([0, 0, 0], [1001, 0, 0]));
        assert!(in_range([0, 0, 0], [600, 0, 800]));
        assert!(!in_range([0, 0, 0], [600, 1, 800]));
        assert!(!in_range([-30_000_000, 0, 0], [30_000_000, 0, 0]));
    }

    #[test]
    fn status_is_upstreams() {
        assert_eq!(Status::of(0, false, true), Status::Unconnected);
        assert_eq!(Status::of(5, false, true), Status::RemoteError);
        assert_eq!(Status::of(5, true, true), Status::Working);
        assert_eq!(Status::of(-5, true, false), Status::NoPower);
        for status in Status::ALL {
            assert_eq!(Status::from_code(status.code()), Some(status));
        }
        assert_eq!(Status::from_code(4), None);
    }

    #[test]
    fn a_hub_gives_its_first_unlinked_port_and_has_none_when_full() {
        assert_eq!(open_port(Kind::Hub, |_| false), Some(0));
        assert_eq!(open_port(Kind::Hub, |p| p < 3), Some(3));
        assert_eq!(open_port(Kind::Hub, |p| p != 5), Some(5));
        assert_eq!(open_port(Kind::Hub, |_| true), None);
        assert_eq!(open_port(Kind::Connector, |_| true), Some(0));
    }

    #[test]
    fn frequencies_load_from_upstreams_keys() {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("freq"), Tag::Long(-7));
        nbt.insert(JavaString::from("freq0"), Tag::Long(11));
        nbt.insert(JavaString::from("freq7"), Tag::Long(i64::MAX));
        assert_eq!(read_freqs(&nbt, Kind::Connector), vec![-7]);
        assert_eq!(read_freqs(&nbt, Kind::Hub), vec![11, 0, 0, 0, 0, 0, 0, i64::MAX]);
        assert_eq!(read_freqs(&Compound::new(), Kind::Connector), vec![0]);
        assert_eq!(Kind::Hub.freq_key(3), JavaString::from("freq3"));
    }

    #[test]
    fn the_saved_colour_is_the_blockstate_ordinal() {
        let saved = |name: &str| {
            let mut nbt = Compound::new();
            nbt.insert(JavaString::from("color"), Tag::String(JavaString::from(name)));
            color_state(&nbt)
        };
        assert_eq!(saved("WHITE"), "0");
        assert_eq!(saved("BLACK"), "15");
        assert_eq!(saved("TRANSPARENT"), "16");
        assert_eq!(color_state(&Compound::new()), "16");
    }

    #[test]
    fn kinds_name_their_blocks_and_menus() {
        for kind in Kind::ALL {
            assert_eq!(Kind::of_block(kind.block()), Some(kind));
            assert_eq!(Kind::of_menu(kind.menu()), Some(kind));
        }
        assert_eq!(Kind::of_block("ae2:wireless_access_point"), None);
    }
}
