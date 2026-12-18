//! Mounted in `merequester::block`: a loaded requester without a world.

use super::*;

pub(crate) fn seed(dimension: &str, pos: Pos) -> RequesterState {
    ensure_loaded(dimension, pos, &Compound::new())
}
