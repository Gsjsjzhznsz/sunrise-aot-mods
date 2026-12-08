//! What each export bus does differently from AE2's: the steps of a run (upstream `PartSpecialExportBus`, `PartPreciseExportBus`, `PartThresholdExportBus`).

use crate::addons::extendedae::filter::{ModList, TagList};
use crate::api::AeKey;
use crate::api::hosts::{BusLogic, ExportStep, PartView};
use mod_api::Host;
use std::collections::HashMap;

pub(super) const ORE_EXP: &str = "oreExp";
pub(super) const ORE_EXP_2: &str = "oreExp2";
pub(super) const MOD_ID: &str = "modid";
pub(super) const MODE: &str = "mode";
pub(super) const CMOD: &str = "cmod";

/// `PreciseInventory.getMaxAmount`: a cell holds at most this many units of its key.
const MAX_UNITS: i64 = 64;
/// AE2's `RedstoneMode.SIGNAL_PULSE` as the part saves it (`redstone`).
const PULSE: i64 = 2;
/// `BatchMode.BATCH` and `ThresholdMode.LOWER`, the second value of their settings.
const SECOND: i64 = 1;

pub(super) fn grid_cells(capacity: usize) -> (usize, usize) {
    (63, (18 + 9 * capacity).min(63))
}

fn text(part: &PartView<'_>, key: &str) -> String {
    part.setting(key).unwrap_or_default()
}

fn number(part: &PartView<'_>, key: &str) -> i64 {
    part.setting(key).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// PartSpecialExportBus.doBusWork: every network key the list passes, in the network's order.
fn listed_steps(network: &[(AeKey, i64)], listed: impl Fn(&AeKey) -> bool) -> Vec<ExportStep> {
    network.iter().filter(|(key, held)| *held > 0 && listed(key)).map(|(key, _)| ExportStep::Key(key.clone())).collect()
}

/// PartPreciseExportBus.useExactAmount's inverse: with a Redstone Card only the pulse mode is exact, else the mode setting decides.
pub(super) fn exports_many(redstone_card: bool, redstone: i64, mode: i64) -> bool {
    if redstone_card { redstone != PULSE } else { mode == SECOND }
}

/// One batch of each configured key: its amount, at most 64 units (`PreciseInventory.getMaxAmount`).
pub(super) fn precise_steps(config: &[Option<(AeKey, i64)>], many: bool) -> Vec<ExportStep> {
    config
        .iter()
        .flatten()
        .filter(|(_, amount)| *amount > 0)
        .map(|(key, amount)| ExportStep::Batch { key: key.clone(), batch: (*amount).min(MAX_UNITS * key.key_type().amount_per_unit()), many })
        .collect()
}

/// PartThresholdExportBus.checkAmount: each configured key while the network holds at least (GREATER) or at most (LOWER) its amount.
pub(super) fn threshold_steps(config: &[Option<(AeKey, i64)>], network: &[(AeKey, i64)], lower: bool) -> Vec<ExportStep> {
    let mut held: HashMap<&AeKey, i64> = config.iter().flatten().map(|(key, _)| (key, 0)).collect();
    for (key, n) in network {
        if let Some(total) = held.get_mut(key) {
            *total += n;
        }
    }
    config
        .iter()
        .flatten()
        .filter(|(key, amount)| {
            let total = held[key];
            if lower { total <= *amount } else { total >= *amount }
        })
        .map(|(key, _)| ExportStep::Key(key.clone()))
        .collect()
}

pub(super) struct TagBus;

impl BusLogic for TagBus {
    fn settings(&self) -> &'static [&'static str] {
        &[ORE_EXP, ORE_EXP_2]
    }

    fn wants_network(&self) -> bool {
        true
    }

    fn export_steps(&self, host: &dyn Host, part: &PartView<'_>, network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        let list = TagList::new(&text(part, ORE_EXP), &text(part, ORE_EXP_2));
        Some(listed_steps(network, |key| list.listed(host, key)))
    }
}

pub(super) struct ModBus;

impl BusLogic for ModBus {
    fn settings(&self) -> &'static [&'static str] {
        &[MOD_ID]
    }

    fn wants_network(&self) -> bool {
        true
    }

    fn export_steps(&self, _host: &dyn Host, part: &PartView<'_>, network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        let list = ModList::new(&text(part, MOD_ID));
        Some(listed_steps(network, |key| list.listed(key)))
    }
}

pub(super) struct PreciseBus;

impl BusLogic for PreciseBus {
    fn settings(&self) -> &'static [&'static str] {
        &[MODE]
    }

    fn config_cells(&self, capacity: usize) -> Option<(usize, usize)> {
        Some(grid_cells(capacity))
    }

    fn config_amounts(&self) -> bool {
        true
    }

    fn export_steps(&self, _host: &dyn Host, part: &PartView<'_>, _network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        let many = exports_many(part.cards("ae2:redstone_card") > 0, part.flag("redstone"), number(part, MODE));
        Some(precise_steps(&part.config(), many))
    }
}

pub(super) struct ThresholdBus;

impl BusLogic for ThresholdBus {
    fn settings(&self) -> &'static [&'static str] {
        &[CMOD]
    }

    fn config_cells(&self, capacity: usize) -> Option<(usize, usize)> {
        Some(grid_cells(capacity))
    }

    fn config_amounts(&self) -> bool {
        true
    }

    fn wants_network(&self) -> bool {
        true
    }

    fn export_steps(&self, _host: &dyn Host, part: &PartView<'_>, network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        Some(threshold_steps(&part.config(), network, number(part, CMOD) == SECOND))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{JavaString, ModBlockEntity, Tag};

    type Fields = <ModBlockEntity as std::ops::Deref>::Target;

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn water() -> AeKey {
        AeKey::fluid("minecraft:water", "")
    }

    fn key_step(id: &str) -> ExportStep {
        ExportStep::Key(item(id))
    }

    fn network() -> Vec<(AeKey, i64)> {
        vec![(item("minecraft:iron_ingot"), 64), (item("ae2:certus_quartz_crystal"), 5), (item("minecraft:oak_log"), 64), (item("ae2:fluix_crystal"), 0)]
    }

    struct Stub;
    impl Host for Stub {}
    mod_api::impl_host_areas!(Stub);

    fn fields_with(settings: &[(&str, &str)]) -> Fields {
        let mut fields = Fields::default();
        for (key, value) in settings {
            fields.nbt.insert(JavaString::from(format!("x:{key}").as_str()), Tag::String(JavaString::from(*value)));
        }
        fields
    }

    fn with_ghosts(mut fields: Fields, ghosts: &str) -> Fields {
        fields.nbt.insert(JavaString::from("ghosts"), Tag::String(JavaString::from(ghosts)));
        fields
    }

    fn recorded(bus: usize) -> &'static str {
        let bus = &crate::addons::extendedae::export_bus::BUSES[bus];
        crate::api::hosts::record_host(bus.spec()).unwrap();
        bus.id
    }

    #[test]
    fn grid_cells_open_nine_a_capacity_card() {
        assert_eq!((0..=5).map(grid_cells).collect::<Vec<_>>(), [(63, 18), (63, 27), (63, 36), (63, 45), (63, 54), (63, 63)]);
        assert_eq!(PreciseBus.config_cells(3), Some((63, 45)));
        assert_eq!(ThresholdBus.config_cells(5), Some((63, 63)));
        assert_eq!(TagBus.config_cells(5), None);
        assert_eq!(ModBus.config_cells(5), None);
    }

    #[test]
    fn declared_settings_and_flags_per_part() {
        assert_eq!(TagBus.settings(), ["oreExp", "oreExp2"]);
        assert_eq!(ModBus.settings(), ["modid"]);
        assert_eq!(PreciseBus.settings(), ["mode"]);
        assert_eq!(ThresholdBus.settings(), ["cmod"]);
        let flags = [&TagBus as &dyn BusLogic, &ModBus, &PreciseBus, &ThresholdBus].map(|l| (l.wants_network(), l.config_amounts()));
        assert_eq!(flags, [(true, false), (true, false), (false, true), (true, true)]);
    }

    #[test]
    fn listed_keys_walk_in_network_order_without_empty_stacks() {
        let steps = listed_steps(&network(), |key| key.mod_id() != "minecraft" || key.id() == "minecraft:oak_log");
        assert_eq!(steps, [key_step("ae2:certus_quartz_crystal"), key_step("minecraft:oak_log")]);
        let all = listed_steps(&network(), |_| true);
        assert_eq!(all, [key_step("minecraft:iron_ingot"), key_step("ae2:certus_quartz_crystal"), key_step("minecraft:oak_log")]);
        assert!(listed_steps(&[], |_| true).is_empty());
    }

    #[test]
    fn the_tag_bus_lists_every_key_while_both_boxes_are_blank() {
        let every = || [key_step("minecraft:iron_ingot"), key_step("ae2:certus_quartz_crystal"), key_step("minecraft:oak_log")].to_vec();
        let blank = fields_with(&[("oreExp", "  "), ("oreExp2", "")]);
        let view = crate::api::hosts::part_view("extendedae:tag_export_bus", &blank);
        assert_eq!(TagBus.export_steps(&Stub, &view, &network()), Some(every()));
        assert_eq!(TagBus.export_steps(&Stub, &crate::api::hosts::part_view("extendedae:tag_export_bus", &Fields::default()), &network()), Some(every()));
    }

    #[test]
    fn the_mod_bus_walks_the_keys_of_the_listed_mods() {
        let steps = |modid: &str| {
            let fields = fields_with(&[("modid", modid)]);
            ModBus.export_steps(&Stub, &crate::api::hosts::part_view("extendedae:mod_export_bus", &fields), &network()).unwrap()
        };
        assert_eq!(steps("ae2"), [key_step("ae2:certus_quartz_crystal")]);
        assert_eq!(steps("minecraft, ae2"), [key_step("minecraft:iron_ingot"), key_step("ae2:certus_quartz_crystal"), key_step("minecraft:oak_log")]);
        assert!(steps("").is_empty());
        assert!(steps("botania").is_empty());
    }

    #[test]
    fn use_exact_amount_table() {
        let cases = [
            (false, 0, 0, false),
            (false, 2, 0, false),
            (false, 0, 1, true),
            (false, 2, 1, true),
            (true, 0, 0, true),
            (true, 1, 0, true),
            (true, 0, 1, true),
            (true, 2, 0, false),
            (true, 2, 1, false),
        ];
        for (card, redstone, mode, many) in cases {
            assert_eq!(exports_many(card, redstone, mode), many, "card {card}, redstone {redstone}, mode {mode}");
        }
    }

    #[test]
    fn precise_steps_batch_each_set_cell() {
        let config = vec![Some((item("minecraft:cobblestone"), 7)), None, Some((item("minecraft:stick"), 0)), Some((item("minecraft:oak_log"), 64))];
        let batch = |id: &str, batch: i64, many: bool| ExportStep::Batch { key: item(id), batch, many };
        assert_eq!(precise_steps(&config, false), [batch("minecraft:cobblestone", 7, false), batch("minecraft:oak_log", 64, false)]);
        assert_eq!(precise_steps(&config, true), [batch("minecraft:cobblestone", 7, true), batch("minecraft:oak_log", 64, true)]);
        assert!(precise_steps(&vec![None; 63], true).is_empty());
    }

    #[test]
    fn the_batch_is_capped_at_64_units_which_is_64000_mb_for_fluids() {
        let config = vec![Some((item("minecraft:cobblestone"), 4096)), Some((water(), 1_000_000)), Some((water(), 8_000))];
        let batches = precise_steps(&config, false)
            .into_iter()
            .map(|s| match s {
                ExportStep::Batch { batch, .. } => batch,
                other => panic!("{other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(batches, [64, 64_000, 8_000]);
    }

    #[test]
    fn the_precise_bus_reads_its_cells_mode_and_redstone_card_from_the_part() {
        let id = recorded(2);
        let steps = |settings: &[(&str, &str)]| {
            let fields = with_ghosts(fields_with(settings), "minecraft:cobblestone|0|0| 7");
            PreciseBus.export_steps(&Stub, &crate::api::hosts::part_view(id, &fields), &[]).unwrap()
        };
        let cobble = |many: bool| vec![ExportStep::Batch { key: item("minecraft:cobblestone"), batch: 7, many }];
        assert_eq!(steps(&[("mode", "0")]), cobble(false));
        assert_eq!(steps(&[]), cobble(false));
        assert_eq!(steps(&[("mode", "1")]), cobble(true));
        assert_eq!(steps(&[("mode", "garbage")]), cobble(false));
        assert_eq!(number(&crate::api::hosts::part_view(id, &fields_with(&[("mode", " 1 ")])), MODE), 1);
    }

    #[test]
    fn threshold_greater_exports_while_the_network_holds_at_least_the_amount() {
        let config = vec![Some((item("minecraft:oak_log"), 32)), Some((item("minecraft:iron_ingot"), 65)), None, Some((item("minecraft:gold_ingot"), 1))];
        let net = network();
        assert_eq!(threshold_steps(&config, &net, false), [key_step("minecraft:oak_log")]);
        let net = vec![(item("minecraft:oak_log"), 31), (item("minecraft:iron_ingot"), 65), (item("minecraft:oak_log"), 1)];
        assert_eq!(threshold_steps(&config, &net, false), [key_step("minecraft:oak_log"), key_step("minecraft:iron_ingot")]);
    }

    #[test]
    fn threshold_lower_exports_while_the_network_holds_at_most_the_amount() {
        let config = vec![Some((item("minecraft:oak_log"), 32)), Some((item("minecraft:iron_ingot"), 64)), Some((item("minecraft:gold_ingot"), 0))];
        let net = network();
        assert_eq!(threshold_steps(&config, &net, true), [key_step("minecraft:iron_ingot"), key_step("minecraft:gold_ingot")]);
        assert!(threshold_steps(&vec![None; 63], &net, true).is_empty());
    }

    #[test]
    fn threshold_reads_its_cells_and_mode_from_the_part() {
        let id = recorded(3);
        let steps = |cmod: &str, logs: i64| {
            let fields = with_ghosts(fields_with(&[("cmod", cmod)]), "minecraft:oak_log|0|0| 32");
            let net = [(item("minecraft:oak_log"), logs)];
            ThresholdBus.export_steps(&Stub, &crate::api::hosts::part_view(id, &fields), &net).unwrap()
        };
        assert_eq!(steps("0", 64), [key_step("minecraft:oak_log")]);
        assert_eq!(steps("0", 32), [key_step("minecraft:oak_log")]);
        assert!(steps("0", 31).is_empty());
        assert!(steps("1", 33).is_empty());
        assert_eq!(steps("1", 32), [key_step("minecraft:oak_log")]);
    }
}
