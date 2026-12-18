//! The Tag, Mod, Precise and Threshold Export Buses (upstream `tag_export_bus`, `mod_export_bus`, `precise_export_bus`, `threshold_export_bus`).

mod fields;
mod grid_screen;
mod logic;
mod text_screen;

use super::{MOD_EXPORT_BUS, PRECISE_EXPORT_BUS, TAG_EXPORT_BUS, THRESHOLD_EXPORT_BUS};
use crate::api::hosts::{BusLogic, HostKind, HostSpec, register_bus_logic, register_host};
use mod_api::{Registrar, RegistrationContext, ScreenSlot};

/// Both screens are as wide as AE2's part screens, with the card panel beside them.
const WIDTH: f32 = 176.0;

pub(crate) const TAG_EXPORT_BUS_MENU: &str = "extendedae:tag_export_bus";
pub(crate) const MOD_EXPORT_BUS_MENU: &str = "extendedae:mod_export_bus";
pub(crate) const PRECISE_EXPORT_BUS_MENU: &str = "extendedae:precise_export_bus";
pub(crate) const THRESHOLD_EXPORT_BUS_MENU: &str = "extendedae:threshold_export_bus";

const CAPACITY: &str = "ae2:capacity_card";
const REDSTONE: &str = "ae2:redstone_card";
const CRAFTING: &str = "ae2:crafting_card";
const SPEED: &str = "ae2:speed_card";
const FUZZY: &str = "ae2:fuzzy_card";

/// Upstream's tag and mod buses take four cards: redstone and speed.
const TEXT_CARDS: &[(&str, usize)] = &[(REDSTONE, 1), (SPEED, 4), (CAPACITY, 0), (FUZZY, 0), (CRAFTING, 0)];
const PRECISE_CARDS: &[(&str, usize)] = &[(CAPACITY, 5), (REDSTONE, 1), (CRAFTING, 1), (SPEED, 4), (FUZZY, 0)];
const THRESHOLD_CARDS: &[(&str, usize)] = &[(CAPACITY, 5), (REDSTONE, 1), (SPEED, 4), (FUZZY, 0), (CRAFTING, 0)];

/// Upstream `EPPConfig.busSpeed`: the precise bus runs at the Extended Export Bus's pace.
const PRECISE_SPEED: u32 = 8;

struct Bus {
    id: &'static str,
    menu: &'static str,
    speed: u32,
    cards: &'static [(&'static str, usize)],
    logic: &'static dyn BusLogic,
}

impl Bus {
    fn spec(&self) -> HostSpec {
        HostSpec::new(self.id, HostKind::ExportBus).with_menu(self.menu).with_speed(self.speed).with_extra_cards(self.cards)
    }
}

static BUSES: [Bus; 4] = [
    Bus { id: TAG_EXPORT_BUS, menu: TAG_EXPORT_BUS_MENU, speed: 1, cards: TEXT_CARDS, logic: &logic::TagBus },
    Bus { id: MOD_EXPORT_BUS, menu: MOD_EXPORT_BUS_MENU, speed: 1, cards: TEXT_CARDS, logic: &logic::ModBus },
    Bus { id: PRECISE_EXPORT_BUS, menu: PRECISE_EXPORT_BUS_MENU, speed: PRECISE_SPEED, cards: PRECISE_CARDS, logic: &logic::PreciseBus },
    Bus { id: THRESHOLD_EXPORT_BUS, menu: THRESHOLD_EXPORT_BUS_MENU, speed: 1, cards: THRESHOLD_CARDS, logic: &logic::ThresholdBus },
];

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn card_slots(cards: usize) -> Vec<Option<ScreenSlot>> {
    (0..cards).map(|i| Some(ScreenSlot { position: [WIDTH + 10.0, 8.0 + 18.0 * i as f32], no_item_icon: None })).collect()
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for bus in &BUSES {
        if let Err(e) = register_host(r, bus.spec()) {
            panic!("extendedae: register_host {}: {e:?}", bus.id);
        }
        if let Err(e) = register_bus_logic(bus.id, bus.logic) {
            panic!("extendedae: register_bus_logic {}: {e:?}", bus.id);
        }
    }
    text_screen::register();
    grid_screen::register();
}

pub(crate) fn client_forget() {
    text_screen::client_forget();
    grid_screen::client_forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::hosts::{base_of, bus_logic, menu_of, record_host, setting_declared};

    fn card(spec: &HostSpec, card: &str) -> Option<usize> {
        spec.extra_cards.iter().find(|(c, _)| *c == card).map(|(_, n)| *n)
    }

    #[test]
    fn ids_and_menus_follow_the_cross_lane_contract() {
        let ids = BUSES.iter().map(|b| (b.id, b.menu)).collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                ("extendedae:tag_export_bus", "extendedae:tag_export_bus"),
                ("extendedae:mod_export_bus", "extendedae:mod_export_bus"),
                ("extendedae:precise_export_bus", "extendedae:precise_export_bus"),
                ("extendedae:threshold_export_bus", "extendedae:threshold_export_bus"),
            ]
        );
    }

    #[test]
    fn specs_are_export_buses_with_their_own_menu_and_pace() {
        let speeds = BUSES.iter().map(|b| b.spec().speed).collect::<Vec<_>>();
        assert_eq!(speeds, [1, 1, 8, 1]);
        for bus in &BUSES {
            let spec = bus.spec();
            assert_eq!(spec.kind, HostKind::ExportBus);
            assert_eq!(spec.menu, Some(bus.menu));
            assert_eq!(spec.idle_power, None);
        }
        assert_eq!(BUSES[2].spec(), HostSpec::new(PRECISE_EXPORT_BUS, HostKind::ExportBus).with_menu(PRECISE_EXPORT_BUS_MENU).with_speed(8).with_extra_cards(PRECISE_CARDS));
    }

    #[test]
    fn card_tables_match_upstream() {
        let table = |i: usize| ["ae2:capacity_card", "ae2:redstone_card", "ae2:crafting_card", "ae2:speed_card", "ae2:fuzzy_card"].map(|c| card(&BUSES[i].spec(), c));
        assert_eq!(table(0), [Some(0), Some(1), Some(0), Some(4), Some(0)]);
        assert_eq!(table(1), table(0));
        assert_eq!(table(2), [Some(5), Some(1), Some(1), Some(4), Some(0)]);
        assert_eq!(table(3), [Some(5), Some(1), Some(0), Some(4), Some(0)]);
    }

    #[test]
    fn the_four_hosts_take_their_logic() {
        for bus in &BUSES {
            assert!(record_host(bus.spec()).is_ok());
            assert_eq!(register_bus_logic(bus.id, bus.logic), Ok(()));
            assert_eq!(register_bus_logic(bus.id, bus.logic), Ok(()));
            assert_eq!(base_of(bus.id), "ae2:export_bus");
            assert_eq!(menu_of(bus.id), Some(bus.menu));
            assert!(bus_logic(bus.id).is_some_and(|l| std::ptr::addr_eq(l, bus.logic)));
        }
        assert!(setting_declared(TAG_EXPORT_BUS, "oreExp") && setting_declared(TAG_EXPORT_BUS, "oreExp2"));
        assert!(setting_declared(MOD_EXPORT_BUS, "modid"));
        assert!(setting_declared(PRECISE_EXPORT_BUS, "mode"));
        assert!(setting_declared(THRESHOLD_EXPORT_BUS, "cmod"));
        assert!(!setting_declared(THRESHOLD_EXPORT_BUS, "mode"));
        assert!(!setting_declared("ae2:export_bus", "mode"));
    }
}
