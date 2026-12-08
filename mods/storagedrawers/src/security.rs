//! SecurityManager with the default provider (the personal key): an owned drawer answers only its owner.

use crate::data::Drawer;

pub(crate) fn has_access(d: &Drawer, player: u128) -> bool {
    d.owner.is_none_or(|o| o == player)
}
