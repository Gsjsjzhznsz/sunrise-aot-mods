//! The Quantum Computer's blocks: CPU registration, the cluster rule and item tooltips.

use crate::addons::advanced_ae::quantum::rule::RULE;
use crate::addons::advanced_ae::quantum::wire::{
    ACCELERATOR_THREADS, BLOCKS, DATA_ENTANGLER_MULTIPLIER, Kind, MAX_DATA_ENTANGLERS, MAX_MULTI_THREADERS, MAX_SIZE,
    MULTI_THREADER_MULTIPLIER,
};
use crate::api::hosts::{register_cluster_rule, register_cpu_block};
use mod_api::*;

const GRAY: u32 = 0xFFAA_AAAA;

/// A block item's gray line (AAECraftingBlockItem.addCheckedInformation).
struct Tooltip {
    key: &'static str,
    args: Vec<String>,
}

impl Tooltip {
    fn of(kind: Kind) -> Option<Self> {
        let (key, args) = match kind {
            Kind::Accelerator => ("gui.tooltips.advanced_ae.AcceleratorThreads", vec![ACCELERATOR_THREADS.to_string()]),
            Kind::MultiThreader => (
                "gui.tooltips.advanced_ae.MultiThreaderMultiplication",
                vec![MULTI_THREADER_MULTIPLIER.to_string(), MAX_MULTI_THREADERS.to_string()],
            ),
            Kind::Entangler => (
                "gui.tooltips.advanced_ae.DataEntanglerMultiplication",
                vec![DATA_ENTANGLER_MULTIPLIER.to_string(), MAX_DATA_ENTANGLERS.to_string()],
            ),
            Kind::Core => ("gui.tooltips.advanced_ae.CoreTooltip", vec![ACCELERATOR_THREADS.to_string()]),
            Kind::Structure => ("gui.tooltips.advanced_ae.QuantumStructureTooltip", vec![MAX_SIZE.to_string()]),
            Kind::Unit | Kind::Storage128 | Kind::Storage256 => return None,
        };
        Some(Self { key, args })
    }

    fn line(&self) -> Text {
        Text::translate(self.key, self.args.iter().map(|arg| Text::literal(arg.as_str())).collect())
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Tooltip {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((self.line(), GRAY));
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for (id, kind) in BLOCKS {
        register_cpu_block(r, id, kind.role()).unwrap_or_else(|e| panic!("advanced_ae: cpu block {id}: {e}"));
    }
    register_cluster_rule(&RULE).unwrap_or_else(|e| panic!("advanced_ae: quantum rule: {e}"));
    for (id, kind) in BLOCKS {
        if let Some(tooltip) = Tooltip::of(kind) {
            let item = r.item_key(id);
            r.item_part(item, tooltip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::{
        DATA_ENTANGLER_BLOCK, QUANTUM_ACCELERATOR_BLOCK, QUANTUM_CORE_BLOCK, QUANTUM_MULTI_THREADER_BLOCK,
        QUANTUM_STORAGE_128M_BLOCK, QUANTUM_STORAGE_256M_BLOCK, QUANTUM_STRUCTURE_BLOCK, QUANTUM_UNIT_BLOCK,
    };
    use crate::api::hosts::CpuRole;

    #[test]
    fn five_kinds_have_upstreams_tooltip() {
        let lines: Vec<(Kind, Text)> = BLOCKS.iter().filter_map(|(_, kind)| Some((*kind, Tooltip::of(*kind)?.line()))).collect();
        let line = |key: &str, args: &[&str]| {
            Text::translate(format!("gui.tooltips.advanced_ae.{key}"), args.iter().map(|a| Text::literal(*a)).collect())
        };
        assert_eq!(
            lines,
            vec![
                (Kind::Core, line("CoreTooltip", &["8"])),
                (Kind::Entangler, line("DataEntanglerMultiplication", &["4", "1"])),
                (Kind::Accelerator, line("AcceleratorThreads", &["8"])),
                (Kind::MultiThreader, line("MultiThreaderMultiplication", &["4", "1"])),
                (Kind::Structure, line("QuantumStructureTooltip", &["7"])),
            ]
        );
    }

    #[test]
    fn each_block_has_upstreams_role() {
        let mib = 1024 * 1024;
        let roles: Vec<(&str, CpuRole)> = BLOCKS.iter().map(|(id, kind)| (*id, kind.role())).collect();
        assert_eq!(
            roles,
            vec![
                (QUANTUM_UNIT_BLOCK, CpuRole::Unit),
                (QUANTUM_CORE_BLOCK, CpuRole::Storage { bytes: 256 * mib }),
                (QUANTUM_STORAGE_128M_BLOCK, CpuRole::Storage { bytes: 128 * mib }),
                (QUANTUM_STORAGE_256M_BLOCK, CpuRole::Storage { bytes: 256 * mib }),
                (DATA_ENTANGLER_BLOCK, CpuRole::Unit),
                (QUANTUM_ACCELERATOR_BLOCK, CpuRole::Accelerator { threads: 8 }),
                (QUANTUM_MULTI_THREADER_BLOCK, CpuRole::Unit),
                (QUANTUM_STRUCTURE_BLOCK, CpuRole::Unit),
            ]
        );
    }
}
