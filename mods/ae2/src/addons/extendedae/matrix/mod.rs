//! The six Assembler Matrix blocks (`BlockAssemblerMatrix*`, `TileAssemblerMatrix*`) and their matrix roles.

mod frame;

use crate::api::hosts::{MatrixRole, register_matrix_block};
use mod_api::{Registrar, RegistrationContext};

const FRAME: &str = "extendedae:assembler_matrix_frame";
const WALL: &str = "extendedae:assembler_matrix_wall";
const GLASS: &str = "extendedae:assembler_matrix_glass";
const PATTERN: &str = "extendedae:assembler_matrix_pattern";
const CRAFTER: &str = "extendedae:assembler_matrix_crafter";
const SPEED: &str = "extendedae:assembler_matrix_speed";

/// Each block's role and idle AE a tick.
const BLOCKS: [(&str, MatrixRole, f64); 6] = [
    (FRAME, MatrixRole::Casing, 0.5),
    (WALL, MatrixRole::Casing, 0.5),
    (GLASS, MatrixRole::Casing, 0.5),
    (PATTERN, MatrixRole::Pattern { slots: 36 }, 1.0),
    (CRAFTER, MatrixRole::Crafter { threads: 8 }, 1.0),
    (SPEED, MatrixRole::Speed, 1.0),
];

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for (block, role, idle) in BLOCKS {
        if let Err(e) = register_matrix_block(r, block, role, idle) {
            panic!("extendedae: matrix block {block}: {e}");
        }
    }
    let frame = r.block_key(FRAME);
    r.block_part(frame, frame::Frame);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn block_data_declares_the_states_the_matrix_writes() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/extendedae/sunrise/block");
        for (block, ..) in BLOCKS {
            let path = dir.join(format!("{}.json", block.strip_prefix("extendedae:").unwrap()));
            let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for property in ["\"formed\"", "\"powered\""] {
                assert!(json.contains(property), "{block} lacks {property}");
            }
            assert_eq!(json.contains("\"shape\""), block == FRAME, "{block}");
            if block == FRAME {
                for shape in frame::SHAPES {
                    assert!(json.contains(&format!("\"{shape}\"")), "{block} lacks shape {shape}");
                }
            }
        }
    }
}
