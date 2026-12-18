//! The packed device's NBT (upstream `ItemMEPackingTape` / `ItemPackage` keys) and the tape whitelist.

use mod_api::{Compound, JavaString, Tag};

pub(super) const TAPE: &str = "extendedae:me_packing_tape";
pub(super) const PACKAGE: &str = "extendedae:package";

/// `EPPConfig.tapeWhitelist`, block entries (upstream's `expatternprovider:` ids are `extendedae:`).
const BLOCKS: [&str; 6] = [
    "extendedae:ex_interface",
    "extendedae:ex_pattern_provider",
    "extendedae:ex_drive",
    "ae2:interface",
    "ae2:pattern_provider",
    "ae2:drive",
];

/// `EPPConfig.tapeWhitelist`, cable-bus part entries; the `ex_*_part` ids wait for D-1 (F-32).
const PARTS: [&str; 4] = [
    "extendedae:ex_interface_part",
    "extendedae:ex_pattern_provider_part",
    "ae2:cable_interface",
    "ae2:cable_pattern_provider",
];

pub(super) fn block_allowed(id: &str) -> bool {
    BLOCKS.contains(&id)
}

pub(super) fn part_allowed(id: &str) -> bool {
    PARTS.contains(&id)
}

const PART: &str = "part";
const ID: &str = "id";
const BLOCK_ID: &str = "block_id";
const STATE: &str = "state";
const CTX: &str = "ctx";
const SLOTS: &str = "slots";
/// The slot index inside one `slots` entry, beside the stack's own `id`, `count` and `components`.
pub(super) const SLOT: &str = "slot";

fn key(s: &str) -> JavaString {
    JavaString::from(s)
}

/// What a package holds: a block (its type, state, data) or a cable-bus part (its item id and data).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Packed {
    Block { id: String, block_id: String, state: String, ctx: Compound, slots: Vec<Compound> },
    Part { id: String, ctx: Compound, slots: Vec<Compound> },
}

impl Packed {
    /// The id the tooltip names: the block id, or the part's item id.
    pub(super) fn device(&self) -> (bool, &str) {
        match self {
            Self::Block { block_id, .. } => (false, block_id),
            Self::Part { id, .. } => (true, id),
        }
    }

    /// `{part, id, [block_id, state,] ctx, slots}`.
    pub(super) fn to_tag(&self) -> Compound {
        let mut out = Compound::new();
        let (ctx, slots) = match self {
            Self::Block { id, block_id, state, ctx, slots } => {
                out.insert(key(PART), Tag::Byte(0));
                out.insert(key(ID), Tag::String(key(id)));
                out.insert(key(BLOCK_ID), Tag::String(key(block_id)));
                out.insert(key(STATE), Tag::String(key(state)));
                (ctx, slots)
            }
            Self::Part { id, ctx, slots } => {
                out.insert(key(PART), Tag::Byte(1));
                out.insert(key(ID), Tag::String(key(id)));
                (ctx, slots)
            }
        };
        out.insert(key(CTX), Tag::Compound(ctx.clone()));
        out.insert(key(SLOTS), Tag::List(slots.iter().cloned().map(Tag::Compound).collect()));
        out
    }

    /// None for a malformed tag or an id outside the whitelist (a package from `/give` carries anything).
    pub(super) fn from_tag(tag: &Compound) -> Option<Self> {
        let string = |k: &str| match tag.get(&key(k))? {
            Tag::String(s) => s.to_string().ok(),
            _ => None,
        };
        let part = match tag.get(&key(PART))? {
            Tag::Byte(b) => *b != 0,
            _ => return None,
        };
        let ctx = match tag.get(&key(CTX))? {
            Tag::Compound(c) => c.clone(),
            _ => return None,
        };
        let slots = match tag.get(&key(SLOTS)) {
            None => Vec::new(),
            Some(Tag::List(list)) => list.iter().map(|t| if let Tag::Compound(c) = t { Some(c.clone()) } else { None }).collect::<Option<_>>()?,
            Some(_) => return None,
        };
        let id = string(ID)?;
        if part {
            return part_allowed(&id).then_some(Self::Part { id, ctx, slots });
        }
        let (block_id, state) = (string(BLOCK_ID)?, string(STATE)?);
        let stated = state.split('[').next().unwrap_or(&state) == block_id;
        (block_allowed(&block_id) && stated).then_some(Self::Block { id, block_id, state, ctx, slots })
    }
}

/// The face's `Direction` index (down, up, north, south, west, east); None for a vector that is not a face.
pub(super) fn side_of(face: [i32; 3]) -> Option<usize> {
    [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]].iter().position(|d| *d == face)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(n: i32) -> Compound {
        let mut c = Compound::new();
        c.insert(key("n"), Tag::Int(n));
        c
    }

    fn block() -> Packed {
        Packed::Block {
            id: "ae2:interface".into(),
            block_id: "ae2:interface".into(),
            state: "ae2:interface[omni_direction=true]".into(),
            ctx: data(1),
            slots: vec![data(2)],
        }
    }

    #[test]
    fn whitelist_is_upstreams_with_extendedae_ids() {
        for id in ["extendedae:ex_interface", "extendedae:ex_pattern_provider", "extendedae:ex_drive", "ae2:interface", "ae2:pattern_provider", "ae2:drive"] {
            assert!(block_allowed(id) && !part_allowed(id), "{id}");
        }
        for id in ["extendedae:ex_interface_part", "extendedae:ex_pattern_provider_part", "ae2:cable_interface", "ae2:cable_pattern_provider"] {
            assert!(part_allowed(id) && !block_allowed(id), "{id}");
        }
        for id in ["ae2:controller", "ae2:cable_bus", "minecraft:chest", "expatternprovider:ex_drive", "ae2:import_bus"] {
            assert!(!block_allowed(id) && !part_allowed(id), "{id}");
        }
    }

    #[test]
    fn a_block_package_has_upstreams_keys() {
        let tag = block().to_tag();
        let keys: Vec<String> = tag.iter().map(|(k, _)| k.to_string_lossy()).collect();
        for k in ["part", "id", "block_id", "state", "ctx", "slots"] {
            assert!(keys.iter().any(|x| x == k), "{k} missing from {keys:?}");
        }
        assert_eq!(tag.get(&key("part")), Some(&Tag::Byte(0)));
        assert_eq!(Packed::from_tag(&tag), Some(block()));
    }

    #[test]
    fn a_part_package_has_no_block_keys() {
        let part = Packed::Part { id: "ae2:cable_interface".into(), ctx: data(3), slots: vec![data(4), data(5)] };
        let tag = part.to_tag();
        assert_eq!(tag.get(&key("part")), Some(&Tag::Byte(1)));
        assert!(tag.get(&key("block_id")).is_none() && tag.get(&key("state")).is_none());
        assert_eq!(Packed::from_tag(&tag), Some(part));
    }

    #[test]
    fn a_non_whitelisted_id_is_refused() {
        let mut tag = block().to_tag();
        tag.insert(key("block_id"), Tag::String(key("minecraft:chest")));
        tag.insert(key("state"), Tag::String(key("minecraft:chest")));
        assert_eq!(Packed::from_tag(&tag), None);
        let part = Packed::Part { id: "ae2:import_bus".into(), ctx: data(0), slots: vec![] };
        assert_eq!(Packed::from_tag(&part.to_tag()), None);
    }

    #[test]
    fn a_state_of_another_block_is_refused() {
        let mut tag = block().to_tag();
        tag.insert(key("state"), Tag::String(key("minecraft:chest[facing=north]")));
        assert_eq!(Packed::from_tag(&tag), None);
    }

    #[test]
    fn a_malformed_package_is_refused() {
        assert_eq!(Packed::from_tag(&Compound::new()), None);
        let mut tag = block().to_tag();
        tag.remove(&key("ctx"));
        assert_eq!(Packed::from_tag(&tag), None);
        let mut tag = block().to_tag();
        tag.insert(key("slots"), Tag::Int(1));
        assert_eq!(Packed::from_tag(&tag), None);
    }

    #[test]
    fn faces_index_in_direction_order() {
        assert_eq!(side_of([0, -1, 0]), Some(0));
        assert_eq!(side_of([0, 1, 0]), Some(1));
        assert_eq!(side_of([0, 0, -1]), Some(2));
        assert_eq!(side_of([1, 0, 0]), Some(5));
        assert_eq!(side_of([1, 1, 0]), None);
    }
}
