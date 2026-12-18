//! The Assembler Matrix's shape and pace (upstream `CalculatorAssemblerMatrix`, `ClusterAssemblerMatrix.addSpeedCore`).

use crate::api::Pos;
use crate::api::hosts::{MatrixRule, register_matrix_rule};
use mod_api::*;
use std::collections::HashSet;

const FRAME: &str = "extendedae:assembler_matrix_frame";
const WALL: &str = "extendedae:assembler_matrix_wall";
const GLASS: &str = "extendedae:assembler_matrix_glass";
const PATTERN: &str = "extendedae:assembler_matrix_pattern";
const CRAFTER: &str = "extendedae:assembler_matrix_crafter";
const SPEED: &str = "extendedae:assembler_matrix_speed";

const MENU: &str = "extendedae:assembler_matrix";
const MAX_EDGE: i32 = 7;
const MIN_SPAN: i32 = 2;
const MAX_SPEED_CORES: usize = 5;
const PACE: u32 = 2;

/// Where a position sits in the box, by how many of its three coordinates lie on the box's min or max plane.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Interior,
    Face,
    Edge,
}

fn place(pos: Pos, min: Pos, max: Pos) -> Place {
    let on_boundary = (0..3).filter(|&a| pos[a] == min[a] || pos[a] == max[a]).count();
    match on_boundary {
        0 => Place::Interior,
        1 => Place::Face,
        _ => Place::Edge,
    }
}

fn fits(block: &str, place: Place) -> bool {
    match place {
        Place::Interior => matches!(block, PATTERN | CRAFTER | SPEED),
        Place::Face => matches!(block, WALL | GLASS),
        Place::Edge => block == FRAME,
    }
}

struct AssemblerMatrixRule;

static RULE: AssemblerMatrixRule = AssemblerMatrixRule;

impl MatrixRule for AssemblerMatrixRule {
    fn owns(&self, block: &str) -> bool {
        matches!(block, FRAME | WALL | GLASS | PATTERN | CRAFTER | SPEED)
    }

    fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
        let Some(&(first, _)) = blocks.first() else {
            return false;
        };
        let (mut min, mut max) = (first, first);
        for &(pos, _) in blocks {
            for a in 0..3 {
                min[a] = min[a].min(pos[a]);
                max[a] = max[a].max(pos[a]);
            }
        }
        if (0..3).any(|a| !(MIN_SPAN..=MAX_EDGE - 1).contains(&(max[a] - min[a]))) {
            return false;
        }
        let volume: usize = (0..3).map(|a| (max[a] - min[a] + 1) as usize).product();
        let distinct: HashSet<Pos> = blocks.iter().map(|&(pos, _)| pos).collect();
        if blocks.len() != volume || distinct.len() != volume {
            return false;
        }
        if !blocks.iter().all(|&(pos, block)| fits(block, place(pos, min, max))) {
            return false;
        }
        let has = |id: &str| blocks.iter().any(|&(_, block)| block == id);
        has(PATTERN) && has(CRAFTER)
    }

    fn max_edge(&self) -> i32 {
        MAX_EDGE
    }

    fn pace(&self, speed_cores: usize) -> (usize, u32) {
        (speed_cores.min(MAX_SPEED_CORES), PACE)
    }

    fn menu(&self) -> &'static str {
        MENU
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = register_matrix_rule(r, &RULE) {
        panic!("extendedae: register_matrix_rule {MENU}: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 6] = [FRAME, WALL, GLASS, PATTERN, CRAFTER, SPEED];

    /// A full box with the right casing; `core` picks the interior block at each interior position.
    fn matrix(size: [i32; 3], core: impl Fn(Pos) -> &'static str) -> Vec<(Pos, &'static str)> {
        let (min, max) = ([0; 3], [size[0] - 1, size[1] - 1, size[2] - 1]);
        let mut blocks = Vec::new();
        for x in 0..size[0] {
            for y in 0..size[1] {
                for z in 0..size[2] {
                    let pos = [x, y, z];
                    let block = match place(pos, min, max) {
                        Place::Interior => core(pos),
                        Place::Face => WALL,
                        Place::Edge => FRAME,
                    };
                    blocks.push((pos, block));
                }
            }
        }
        blocks
    }

    /// Pattern and craft cores alternating through the interior, speed cores elsewhere.
    fn working(size: [i32; 3]) -> Vec<(Pos, &'static str)> {
        matrix(size, |p| match (p[0] + p[1] + p[2]) % 3 {
            0 => PATTERN,
            1 => CRAFTER,
            _ => SPEED,
        })
    }

    fn valid(blocks: &[(Pos, &str)]) -> bool {
        RULE.valid(blocks)
    }

    fn replace(blocks: &mut [(Pos, &'static str)], pos: Pos, block: &'static str) {
        blocks.iter_mut().find(|(p, _)| *p == pos).unwrap().1 = block;
    }

    #[test]
    fn owns_exactly_the_six_matrix_blocks() {
        for id in ALL {
            assert!(RULE.owns(id), "{id}");
        }
        assert!(!RULE.owns("extendedae:ex_drive"));
        assert!(!RULE.owns("ae2:crafting_unit"));
        assert!(!RULE.owns("extendedae:assembler_matrix"));
        assert!(!RULE.owns(""));
    }

    #[test]
    fn three_by_three_by_four_forms() {
        let blocks = matrix([3, 3, 4], |p| if p[2] == 1 { PATTERN } else { CRAFTER });
        assert_eq!(blocks.len(), 36);
        assert!(valid(&blocks));
    }

    #[test]
    fn three_by_three_by_three_never_forms() {
        for core in [PATTERN, CRAFTER, SPEED] {
            assert!(!valid(&matrix([3, 3, 3], |_| core)), "{core}");
        }
    }

    #[test]
    fn the_box_may_be_oriented_on_any_axis() {
        for size in [[4, 3, 3], [3, 4, 3], [3, 3, 4]] {
            assert!(valid(&working(size)), "{size:?}");
        }
    }

    #[test]
    fn positions_need_not_start_at_the_origin() {
        let shifted: Vec<(Pos, &str)> = working([3, 4, 5]).into_iter().map(|(p, b)| ([p[0] - 20, p[1] + 64, p[2] - 3], b)).collect();
        assert!(valid(&shifted));
    }

    #[test]
    fn seven_per_edge_forms_and_eight_does_not() {
        assert!(valid(&working([7, 7, 7])));
        assert!(valid(&working([7, 3, 3])));
        assert!(valid(&working([3, 7, 5])));
        assert!(!valid(&working([8, 3, 3])));
        assert!(!valid(&working([3, 8, 3])));
        assert!(!valid(&working([3, 3, 8])));
        assert!(!valid(&working([8, 8, 8])));
    }

    #[test]
    fn a_flat_or_thin_box_does_not_form() {
        assert!(!valid(&working([2, 3, 4])));
        assert!(!valid(&working([4, 4, 2])));
        assert!(!valid(&working([1, 5, 5])));
    }

    #[test]
    fn empty_and_single_blocks_do_not_form() {
        assert!(!valid(&[]));
        assert!(!valid(&[([0, 0, 0], PATTERN)]));
    }

    #[test]
    fn a_hollow_does_not_form() {
        let mut blocks = working([4, 4, 4]);
        blocks.retain(|(p, _)| *p != [1, 1, 1]);
        assert!(!valid(&blocks));
        let mut face = working([4, 4, 4]);
        face.retain(|(p, _)| *p != [0, 1, 1]);
        assert!(!valid(&face));
    }

    #[test]
    fn a_duplicated_position_does_not_stand_in_for_a_missing_one() {
        let mut blocks = working([3, 3, 4]);
        let missing = blocks.iter().position(|(p, _)| *p == [1, 1, 1]).unwrap();
        blocks[missing] = ([1, 1, 2], SPEED);
        assert_eq!(blocks.len(), 36);
        assert!(!valid(&blocks));
    }

    #[test]
    fn a_stray_block_outside_the_box_does_not_form() {
        let mut blocks = working([3, 3, 4]);
        blocks.push(([5, 1, 1], SPEED));
        assert!(!valid(&blocks));
    }

    #[test]
    fn a_core_on_a_face_does_not_form() {
        for core in [PATTERN, CRAFTER, SPEED] {
            let mut blocks = working([4, 4, 4]);
            replace(&mut blocks, [0, 1, 1], core);
            assert!(!valid(&blocks), "{core}");
        }
    }

    #[test]
    fn a_core_on_an_edge_does_not_form() {
        for core in [PATTERN, CRAFTER, SPEED] {
            let mut blocks = working([4, 4, 4]);
            replace(&mut blocks, [0, 0, 1], core);
            assert!(!valid(&blocks), "{core}");
            let mut corner = working([4, 4, 4]);
            replace(&mut corner, [3, 3, 3], core);
            assert!(!valid(&corner), "{core} corner");
        }
    }

    #[test]
    fn a_wall_on_an_edge_does_not_form() {
        let mut blocks = working([4, 4, 4]);
        replace(&mut blocks, [0, 0, 1], WALL);
        assert!(!valid(&blocks));
        replace(&mut blocks, [3, 3, 3], WALL);
        assert!(!valid(&blocks));
    }

    #[test]
    fn glass_on_an_edge_does_not_form() {
        let mut blocks = working([4, 4, 4]);
        replace(&mut blocks, [0, 0, 1], GLASS);
        assert!(!valid(&blocks));
    }

    #[test]
    fn glass_on_a_face_forms() {
        let mut blocks = working([4, 4, 4]);
        replace(&mut blocks, [0, 1, 1], GLASS);
        assert!(valid(&blocks));
        for pos in [[3, 2, 2], [1, 0, 2], [2, 3, 1], [1, 2, 0], [2, 1, 3]] {
            replace(&mut blocks, pos, GLASS);
        }
        assert!(valid(&blocks));
    }

    #[test]
    fn a_frame_on_a_face_or_in_the_interior_does_not_form() {
        let mut face = working([4, 4, 4]);
        replace(&mut face, [0, 1, 1], FRAME);
        assert!(!valid(&face));
        let mut interior = working([4, 4, 4]);
        replace(&mut interior, [1, 1, 1], FRAME);
        assert!(!valid(&interior));
    }

    #[test]
    fn a_wall_or_glass_in_the_interior_does_not_form() {
        for casing in [WALL, GLASS] {
            let mut blocks = working([4, 4, 4]);
            replace(&mut blocks, [2, 2, 2], casing);
            assert!(!valid(&blocks), "{casing}");
        }
    }

    #[test]
    fn a_block_of_another_rule_does_not_form() {
        let mut blocks = working([4, 4, 4]);
        replace(&mut blocks, [1, 2, 1], "extendedae:ex_drive");
        assert!(!valid(&blocks));
        let mut casing = working([4, 4, 4]);
        replace(&mut casing, [0, 0, 0], "ae2:crafting_unit");
        assert!(!valid(&casing));
    }

    #[test]
    fn it_needs_a_pattern_core_and_a_craft_core() {
        assert!(!valid(&matrix([3, 3, 4], |_| CRAFTER)));
        assert!(!valid(&matrix([3, 3, 4], |_| PATTERN)));
        assert!(!valid(&matrix([3, 3, 4], |_| SPEED)));
        assert!(!valid(&matrix([4, 4, 4], |_| SPEED)));
        assert!(valid(&matrix([3, 3, 4], |p| if p[2] == 1 { PATTERN } else { CRAFTER })));
    }

    #[test]
    fn one_of_each_core_is_enough_and_speed_cores_are_optional() {
        let blocks = matrix([3, 3, 4], |p| if p[2] == 1 { PATTERN } else { CRAFTER });
        assert!(!blocks.iter().any(|(_, b)| *b == SPEED));
        assert!(valid(&blocks));
        let mut many = working([5, 5, 5]);
        replace(&mut many, [2, 2, 2], PATTERN);
        replace(&mut many, [1, 2, 2], CRAFTER);
        assert!(valid(&many));
    }

    #[test]
    fn the_order_of_the_blocks_does_not_matter() {
        let mut blocks = working([4, 5, 3]);
        blocks.reverse();
        assert!(valid(&blocks));
    }

    #[test]
    fn pace_counts_speed_cores_up_to_five_at_double_speed() {
        let expected = [(0, 2), (1, 2), (2, 2), (3, 2), (4, 2), (5, 2), (5, 2), (5, 2)];
        for (n, want) in expected.into_iter().enumerate() {
            assert_eq!(RULE.pace(n), want, "{n} speed cores");
        }
        assert_eq!(RULE.pace(4096), (5, 2));
    }

    #[test]
    fn the_rule_passes_the_apis_registration_bounds() {
        assert!((3..=17).contains(&RULE.max_edge()));
        assert_eq!(RULE.max_edge(), 7);
        assert_eq!(RULE.menu(), "extendedae:assembler_matrix");
        for n in 0..=4096 {
            let (cards, speed) = RULE.pace(n);
            assert!(cards <= 5 && (1..=8).contains(&speed), "pace({n})");
        }
    }

    #[test]
    fn the_largest_box_is_the_largest_valid_one() {
        let largest = working([MAX_EDGE; 3]);
        assert!(valid(&largest));
        assert_eq!(largest.len(), 343);
    }
}
