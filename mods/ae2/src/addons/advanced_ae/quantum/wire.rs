//! What the Quantum Computer's rule and blocks share (AAECraftingUnitType, AAEConfig [quantum computer]).

use crate::addons::advanced_ae::{
    DATA_ENTANGLER_BLOCK, QUANTUM_ACCELERATOR_BLOCK, QUANTUM_CORE_BLOCK, QUANTUM_MULTI_THREADER_BLOCK, QUANTUM_STORAGE_128M_BLOCK,
    QUANTUM_STORAGE_256M_BLOCK, QUANTUM_STRUCTURE_BLOCK, QUANTUM_UNIT_BLOCK,
};
use crate::api::hosts::CpuRole;

pub(crate) const MIB: i64 = 1024 * 1024;
// AAEConfig [quantum computer] defaults (aae4.md D-3).
pub(crate) const MAX_SIZE: i32 = 7;
pub(crate) const ACCELERATOR_THREADS: i32 = 8;
pub(crate) const MAX_MULTI_THREADERS: usize = 1;
pub(crate) const MAX_DATA_ENTANGLERS: usize = 1;
pub(crate) const MULTI_THREADER_MULTIPLIER: i32 = 4;
pub(crate) const DATA_ENTANGLER_MULTIPLIER: i64 = 4;
pub(crate) const CORE_LIGHT: u8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Unit,
    Core,
    Storage128,
    Storage256,
    Entangler,
    Accelerator,
    MultiThreader,
    Structure,
}

/// AAECraftingUnitType order.
pub(crate) const BLOCKS: [(&str, Kind); 8] = [
    (QUANTUM_UNIT_BLOCK, Kind::Unit),
    (QUANTUM_CORE_BLOCK, Kind::Core),
    (QUANTUM_STORAGE_128M_BLOCK, Kind::Storage128),
    (QUANTUM_STORAGE_256M_BLOCK, Kind::Storage256),
    (DATA_ENTANGLER_BLOCK, Kind::Entangler),
    (QUANTUM_ACCELERATOR_BLOCK, Kind::Accelerator),
    (QUANTUM_MULTI_THREADER_BLOCK, Kind::MultiThreader),
    (QUANTUM_STRUCTURE_BLOCK, Kind::Structure),
];

pub(crate) fn kind_of(block: &str) -> Option<Kind> {
    BLOCKS.iter().find(|(id, _)| *id == block).map(|(_, kind)| *kind)
}

impl Kind {
    pub(crate) fn storage_bytes(self) -> i64 {
        match self {
            Self::Core | Self::Storage256 => 256 * MIB,
            Self::Storage128 => 128 * MIB,
            _ => 0,
        }
    }

    pub(crate) fn threads(self) -> i32 {
        match self {
            Self::Core | Self::Accelerator => ACCELERATOR_THREADS,
            _ => 0,
        }
    }

    pub(crate) fn storage_multiplier(self) -> i64 {
        match self {
            Self::Entangler => DATA_ENTANGLER_MULTIPLIER,
            _ => 0,
        }
    }

    pub(crate) fn thread_multiplier(self) -> i32 {
        match self {
            Self::MultiThreader => MULTI_THREADER_MULTIPLIER,
            _ => 0,
        }
    }

    /// The role AE2 sees per block; the core's threads count only through the rule's capacity.
    pub(crate) fn role(self) -> CpuRole {
        match self {
            Self::Core | Self::Storage128 | Self::Storage256 => CpuRole::Storage { bytes: self.storage_bytes() },
            Self::Accelerator => CpuRole::Accelerator { threads: self.threads() },
            Self::Unit | Self::Entangler | Self::MultiThreader | Self::Structure => CpuRole::Unit,
        }
    }
}
