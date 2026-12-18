//! The Quantum Computer's shape and capacity (AdvCraftingCPUCalculator, AdvCraftingCPUCluster).

use crate::addons::advanced_ae::quantum::wire::{
    self, Kind, MAX_DATA_ENTANGLERS, MAX_MULTI_THREADERS, MAX_SIZE, kind_of,
};
use crate::api::Pos;
use crate::api::hosts::{ClusterRule, CpuCapacity};

pub(crate) struct QuantumRule;
pub(crate) static RULE: QuantumRule = QuantumRule;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    NotCuboid,
    TooBig,
    NoCore,
    TwoCores,
    CoreOnShell,
    StructureInside,
    InnerOnShell,
    TooManyEntanglers,
    TooManyThreaders,
    NotQuantum,
}

/// AAEConfig's [quantum computer] limits.
#[derive(Clone, Copy)]
struct Limits {
    max_size: i32,
    max_entanglers: usize,
    max_threaders: usize,
}

const DEFAULT_LIMITS: Limits =
    Limits { max_size: MAX_SIZE, max_entanglers: MAX_DATA_ENTANGLERS, max_threaders: MAX_MULTI_THREADERS };

pub(crate) fn verify(blocks: &[(Pos, &str)]) -> Result<(), Refusal> {
    verify_with(DEFAULT_LIMITS, blocks)
}

fn verify_with(limits: Limits, blocks: &[(Pos, &str)]) -> Result<(), Refusal> {
    let kinds = blocks.iter().map(|(_, id)| kind_of(id)).collect::<Option<Vec<Kind>>>().ok_or(Refusal::NotQuantum)?;
    if kinds.is_empty() {
        return Err(Refusal::NoCore);
    }
    if let [Kind::Core] = kinds[..] {
        return Ok(());
    }

    let axis = |a: usize| {
        let lo = blocks.iter().map(|(p, _)| p[a]).min().unwrap_or(0);
        let hi = blocks.iter().map(|(p, _)| p[a]).max().unwrap_or(0);
        (lo, hi)
    };
    let bounds = [axis(0), axis(1), axis(2)];
    let volume: i64 = bounds.iter().map(|(lo, hi)| i64::from(*hi) - i64::from(*lo) + 1).product();
    if volume != blocks.len() as i64 {
        return Err(Refusal::NotCuboid);
    }
    if bounds.iter().any(|(lo, hi)| i64::from(*hi) - i64::from(*lo) + 1 > i64::from(limits.max_size)) {
        return Err(Refusal::TooBig);
    }

    let (mut cores, mut entanglers, mut threaders) = (0usize, 0usize, 0usize);
    for ((pos, _), kind) in blocks.iter().zip(&kinds) {
        let shell = (0..3).any(|a| pos[a] == bounds[a].0 || pos[a] == bounds[a].1);
        match kind {
            Kind::Structure if !shell => return Err(Refusal::StructureInside),
            Kind::Structure => {}
            Kind::Core if shell => return Err(Refusal::CoreOnShell),
            Kind::Core => cores += 1,
            _ if shell => return Err(Refusal::InnerOnShell),
            Kind::Entangler => entanglers += 1,
            Kind::MultiThreader => threaders += 1,
            _ => {}
        }
    }
    match cores {
        0 => Err(Refusal::NoCore),
        1 if entanglers > limits.max_entanglers => Err(Refusal::TooManyEntanglers),
        1 if threaders > limits.max_threaders => Err(Refusal::TooManyThreaders),
        1 => Ok(()),
        _ => Err(Refusal::TwoCores),
    }
}

/// AdvCraftingCPUCluster's math: the multipliers of several blocks add, and none means x1.
pub(crate) fn capacity(blocks: &[(Pos, &str)]) -> CpuCapacity {
    let kinds = blocks.iter().filter_map(|(_, id)| kind_of(id));
    let (mut storage, mut storage_mult, mut threads, mut thread_mult) = (0i64, 0i64, 0i32, 0i32);
    for kind in kinds {
        storage += kind.storage_bytes();
        storage_mult += kind.storage_multiplier();
        threads += kind.threads();
        thread_mult += kind.thread_multiplier();
    }
    let bytes = if storage_mult > 0 { storage * storage_mult } else { storage };
    let co_processors = if thread_mult > 0 { threads * thread_mult } else { threads };
    CpuCapacity::new(bytes, co_processors)
}

impl ClusterRule for QuantumRule {
    fn owns(&self, block: &str) -> bool {
        wire::kind_of(block).is_some()
    }

    fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
        verify(blocks).is_ok()
    }

    fn capacity(&self, blocks: &[(Pos, &str)]) -> Option<CpuCapacity> {
        Some(capacity(blocks))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::{
        DATA_ENTANGLER_BLOCK as ENTANGLER, QUANTUM_ACCELERATOR_BLOCK as ACCELERATOR, QUANTUM_CORE_BLOCK as CORE,
        QUANTUM_MULTI_THREADER_BLOCK as THREADER, QUANTUM_STORAGE_128M_BLOCK as S128, QUANTUM_STORAGE_256M_BLOCK as S256,
        QUANTUM_STRUCTURE_BLOCK as GLASS, QUANTUM_UNIT_BLOCK as UNIT,
    };

    type Layout = Vec<(Pos, &'static str)>;

    /// A glass-shelled cuboid of `size`, `inner(rel)` choosing each inside block.
    fn cuboid(size: [i32; 3], inner: impl Fn(Pos) -> &'static str) -> Layout {
        let mut out = Vec::new();
        for x in 0..size[0] {
            for y in 0..size[1] {
                for z in 0..size[2] {
                    let at = [x, y, z];
                    let shell = (0..3).any(|a| at[a] == 0 || at[a] == size[a] - 1);
                    out.push(([x + 299, y + 100, z + 3], if shell { GLASS } else { inner(at) }));
                }
            }
        }
        out
    }

    /// The aae4.md 5.3 layout: core, entangler, multi-threader, 2 x 256M, 2 x 128M, 2 accelerators, 18 units.
    fn five() -> Layout {
        cuboid([5; 3], |p| match p {
            [2, 2, 2] => CORE,
            [1, 1, 1] => ENTANGLER,
            [3, 1, 1] => THREADER,
            [1, 1, 3] | [3, 1, 3] => S256,
            [1, 3, 1] | [3, 3, 1] => S128,
            [1, 3, 3] | [3, 3, 3] => ACCELERATOR,
            _ => UNIT,
        })
    }

    /// The 3x3x3 minimum: 26 glass and a core.
    fn three() -> Layout {
        cuboid([3; 3], |_| CORE)
    }

    fn with(mut layout: Layout, rel: Pos, id: &'static str) -> Layout {
        let at = [rel[0] + 299, rel[1] + 100, rel[2] + 3];
        layout.iter_mut().find(|(p, _)| *p == at).expect("position in layout").1 = id;
        layout
    }

    fn without(mut layout: Layout, rel: Pos) -> Layout {
        let at = [rel[0] + 299, rel[1] + 100, rel[2] + 3];
        layout.retain(|(p, _)| *p != at);
        layout
    }

    fn check(layout: &Layout) -> Result<(), Refusal> {
        let blocks: Vec<(Pos, &str)> = layout.iter().map(|(p, id)| (*p, *id)).collect();
        verify(&blocks)
    }

    fn cap(layout: &Layout) -> CpuCapacity {
        let blocks: Vec<(Pos, &str)> = layout.iter().map(|(p, id)| (*p, *id)).collect();
        capacity(&blocks)
    }

    #[test]
    fn owns_the_eight_quantum_blocks_and_nothing_else() {
        for id in [UNIT, CORE, S128, S256, ENTANGLER, ACCELERATOR, THREADER, GLASS] {
            assert!(RULE.owns(id), "{id}");
        }
        assert!(!RULE.owns("ae2:crafting_unit"));
        assert!(!RULE.owns("ae2:1k_crafting_storage"));
        assert!(!RULE.owns("advanced_ae:reaction_chamber"));
    }

    #[test]
    fn a_lone_core_is_a_cpu() {
        let lone = vec![([0, 0, 0], CORE)];
        assert_eq!(check(&lone), Ok(()));
        assert_eq!(cap(&lone), CpuCapacity::new(268_435_456, 8));
    }

    #[test]
    fn a_lone_block_of_any_other_kind_is_refused() {
        assert_eq!(check(&vec![([0, 0, 0], GLASS)]), Err(Refusal::NoCore));
        for id in [UNIT, S128, S256, ENTANGLER, ACCELERATOR, THREADER] {
            assert_eq!(check(&vec![([0, 0, 0], id)]), Err(Refusal::InnerOnShell), "{id}");
        }
        assert_eq!(check(&Vec::new()), Err(Refusal::NoCore));
    }

    #[test]
    fn the_minimum_shell_forms_with_the_cores_bytes_and_threads() {
        let three = three();
        assert_eq!(three.len(), 27);
        assert_eq!(check(&three), Ok(()));
        assert_eq!(cap(&three), CpuCapacity::new(268_435_456, 8));
    }

    #[test]
    fn the_five_cube_has_exact_bytes_and_co_processors() {
        let five = five();
        assert_eq!(five.len(), 125);
        assert_eq!(five.iter().filter(|(_, id)| *id == UNIT).count(), 18);
        assert_eq!(check(&five), Ok(()));
        assert_eq!(cap(&five), CpuCapacity::new(4_294_967_296, 96));
        assert_eq!(cap(&five).bytes, (256 + 512 + 256) * 1024 * 1024 * 4);
        assert_eq!(cap(&five).co_processors, (8 + 16) * 4);
    }

    #[test]
    fn the_full_seven_cube_is_the_biggest_shape() {
        let seven = cuboid([7; 3], |p| if p == [3, 3, 3] { CORE } else { UNIT });
        assert_eq!(check(&seven), Ok(()));
        let storage_filled = cuboid([7; 3], |p| match p {
            [3, 3, 3] => CORE,
            [1, 1, 1] => ENTANGLER,
            [5, 5, 5] => THREADER,
            _ => S256,
        });
        assert_eq!(check(&storage_filled), Ok(()));
        let c = cap(&storage_filled);
        assert_eq!(c.bytes, 123 * 256 * 4 * 1024 * 1024);
        assert_eq!(c.co_processors, 8 * 4);
    }

    #[test]
    fn seven_long_forms_and_eight_long_is_too_big() {
        assert_eq!(check(&seven_by_three(7)), Ok(()));
        assert_eq!(check(&seven_by_three(8)), Err(Refusal::TooBig));
    }

    /// An n x 3 x 3 glass box whose 1-wide inside is units and one core.
    fn seven_by_three(n: i32) -> Layout {
        cuboid([n, 3, 3], |p| if p[0] == 1 { CORE } else { UNIT })
    }

    #[test]
    fn a_non_cuboid_is_refused() {
        assert_eq!(check(&without(five(), [2, 2, 2])), Err(Refusal::NotCuboid));
        assert_eq!(check(&without(five(), [0, 2, 2])), Err(Refusal::NotCuboid));
        assert_eq!(check(&without(three(), [0, 0, 0])), Err(Refusal::NotCuboid));
        let mut extra = five();
        extra.push(([299, 100, 8], GLASS));
        assert_eq!(check(&extra), Err(Refusal::NotCuboid));
    }

    #[test]
    fn a_hollow_shell_with_no_inside_blocks_has_no_core() {
        let flat = cuboid([3, 3, 3], |_| UNIT);
        assert_eq!(check(&flat), Err(Refusal::NoCore));
        let two_layers: Layout = (0..2).flat_map(|y| (0..2).map(move |x| ([x, y, 0], GLASS))).collect();
        assert_eq!(check(&two_layers), Err(Refusal::NoCore));
    }

    #[test]
    fn more_than_seven_on_any_axis_is_too_big() {
        for size in [[8, 3, 3], [3, 8, 3], [3, 3, 8], [9, 9, 9]] {
            let layout = cuboid(size, |p| if p == [1, 1, 1] { CORE } else { UNIT });
            assert_eq!(check(&layout), Err(Refusal::TooBig), "{size:?}");
        }
    }

    #[test]
    fn a_shell_without_a_core_is_refused() {
        assert_eq!(check(&with(five(), [2, 2, 2], UNIT)), Err(Refusal::NoCore));
    }

    #[test]
    fn a_second_core_is_refused() {
        assert_eq!(check(&with(five(), [2, 3, 2], CORE)), Err(Refusal::TwoCores));
    }

    #[test]
    fn a_core_on_the_shell_is_refused() {
        assert_eq!(check(&with(five(), [0, 2, 2], CORE)), Err(Refusal::CoreOnShell));
        assert_eq!(check(&with(three(), [0, 0, 0], CORE)), Err(Refusal::CoreOnShell));
    }

    #[test]
    fn a_second_entangler_is_refused() {
        assert_eq!(check(&with(five(), [2, 1, 3], ENTANGLER)), Err(Refusal::TooManyEntanglers));
    }

    #[test]
    fn a_second_multi_threader_is_refused() {
        assert_eq!(check(&with(five(), [2, 1, 3], THREADER)), Err(Refusal::TooManyThreaders));
    }

    #[test]
    fn a_shell_block_that_is_not_glass_is_refused() {
        for id in [UNIT, S128, S256, ENTANGLER, ACCELERATOR, THREADER] {
            assert_eq!(check(&with(five(), [0, 2, 2], id)), Err(Refusal::InnerOnShell), "{id}");
            assert_eq!(check(&with(five(), [2, 4, 2], id)), Err(Refusal::InnerOnShell), "{id}");
        }
        assert_eq!(check(&with(five(), [0, 0, 0], UNIT)), Err(Refusal::InnerOnShell));
    }

    #[test]
    fn glass_inside_is_refused() {
        assert_eq!(check(&with(five(), [2, 2, 3], GLASS)), Err(Refusal::StructureInside));
    }

    #[test]
    fn a_foreign_block_is_refused() {
        assert_eq!(check(&with(five(), [2, 2, 3], "ae2:crafting_unit")), Err(Refusal::NotQuantum));
        assert_eq!(check(&vec![([0, 0, 0], "ae2:crafting_unit")]), Err(Refusal::NotQuantum));
    }

    #[test]
    fn the_rule_trait_agrees_with_verify_and_capacity() {
        let five = five();
        let blocks: Vec<(Pos, &str)> = five.iter().map(|(p, id)| (*p, *id)).collect();
        assert!(RULE.valid(&blocks));
        assert_eq!(RULE.capacity(&blocks), Some(CpuCapacity::new(4_294_967_296, 96)));
        let broken: Vec<(Pos, &str)> = without(five.clone(), [2, 2, 2]).iter().map(|(p, id)| (*p, *id)).collect();
        assert!(!RULE.valid(&broken));
    }

    #[test]
    fn a_limit_of_two_lets_a_second_entangler_or_threader_in() {
        let limits = Limits { max_size: 7, max_entanglers: 2, max_threaders: 2 };
        let two_entanglers = with(five(), [2, 1, 3], ENTANGLER);
        let two_threaders = with(five(), [2, 1, 3], THREADER);
        let as_blocks = |l: &Layout| l.iter().map(|(p, id)| (*p, *id)).collect::<Vec<(Pos, &str)>>();
        assert_eq!(verify_with(limits, &as_blocks(&two_entanglers)), Ok(()));
        assert_eq!(verify_with(limits, &as_blocks(&two_threaders)), Ok(()));
        let three_entanglers = with(two_entanglers.clone(), [2, 1, 2], ENTANGLER);
        assert_eq!(verify_with(limits, &as_blocks(&three_entanglers)), Err(Refusal::TooManyEntanglers));
        assert_eq!(verify_with(Limits { max_size: 5, ..limits }, &as_blocks(&five())), Ok(()));
        assert_eq!(
            verify_with(Limits { max_size: 4, ..limits }, &as_blocks(&five())),
            Err(Refusal::TooBig)
        );
    }

    #[test]
    fn multipliers_add_not_multiply() {
        let two_entanglers = with(five(), [2, 1, 3], ENTANGLER);
        assert_eq!(cap(&two_entanglers).bytes, 1024 * 1024 * 1024 * 8);
        assert_eq!(cap(&two_entanglers).co_processors, (8 + 16) * 4);
        let two_threaders = with(five(), [2, 1, 3], THREADER);
        assert_eq!(cap(&two_threaders).co_processors, (8 + 16) * 8);
        assert_eq!(cap(&two_threaders).bytes, 4_294_967_296);
    }

    #[test]
    fn without_a_multiplier_the_sums_stand() {
        let plain = cuboid([5; 3], |p| match p {
            [2, 2, 2] => CORE,
            [1, 1, 1] => S128,
            [3, 3, 3] => S256,
            [1, 1, 3] => ACCELERATOR,
            _ => UNIT,
        });
        assert_eq!(check(&plain), Ok(()));
        assert_eq!(cap(&plain), CpuCapacity::new((256 + 128 + 256) * 1024 * 1024, 16));
    }
}
