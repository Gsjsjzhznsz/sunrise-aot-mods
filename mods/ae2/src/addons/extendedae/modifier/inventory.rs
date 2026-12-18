//! The 35 slots: what each page takes, and upstream `PatternModifierInventory`'s lists on the item.

use super::{BLANKS, CLONE, CLONE_PAGE, MULTIPLY_PAGE, PATTERNS, REPLACE, REPLACE_PAGE, SLOTS, TARGET, WITH};
use mod_api::{Compound, JavaString, Tag};
use std::ops::Range;

const GROUPS: [(&str, Range<usize>); 5] = [
    ("patternInv", PATTERNS),
    ("targetInv", TARGET..TARGET + 1),
    ("blankPatternInv", BLANKS),
    ("clonePatternInv", CLONE..CLONE + 1),
    ("replaceInv", REPLACE..WITH + 1),
];

pub(super) fn shown(slot: usize, page: u8) -> bool {
    if PATTERNS.contains(&slot) {
        page == MULTIPLY_PAGE || page == REPLACE_PAGE
    } else if slot == REPLACE || slot == WITH {
        page == REPLACE_PAGE
    } else {
        slot < SLOTS && page == CLONE_PAGE
    }
}

pub(super) fn is_fake(slot: usize) -> bool {
    slot == REPLACE || slot == WITH
}

/// The player may put an item in; `encoded` and `blank` say what it is.
pub(super) fn may_place(slot: usize, page: u8, encoded: bool, blank: bool) -> bool {
    shown(slot, page)
        && if PATTERNS.contains(&slot) || slot == TARGET {
            encoded
        } else {
            BLANKS.contains(&slot) && blank
        }
}

pub(super) fn may_pickup(slot: usize, page: u8) -> bool {
    shown(slot, page) && !is_fake(slot)
}

fn slot_key() -> JavaString {
    JavaString::from("Slot")
}

/// `AppEngInternalInventory.writeToNBT` per group (None removes the key); None when a stack can't be saved.
pub(super) fn save<S>(slots: &[Option<S>], encode: impl Fn(&S) -> Option<Compound>) -> Option<Vec<(&'static str, Option<Tag>)>> {
    GROUPS
        .into_iter()
        .map(|(name, range)| {
            let mut list = Vec::new();
            for (at, slot) in range.enumerate() {
                let Some(stack) = slots.get(slot).and_then(Option::as_ref) else { continue };
                let mut entry = encode(stack)?;
                entry.insert(slot_key(), Tag::Int(i32::try_from(at).ok()?));
                list.push(Tag::Compound(entry));
            }
            Some((name, (!list.is_empty()).then(|| Tag::List(list.into()))))
        })
        .collect()
}

pub(super) fn load<S: Clone>(data: &Compound, decode: impl Fn(&Compound) -> Option<S>) -> Vec<Option<S>> {
    let mut slots = vec![None; SLOTS];
    for (name, range) in GROUPS {
        let Some(Tag::List(list)) = data.get(&JavaString::from(name)) else { continue };
        for tag in list.iter() {
            let Tag::Compound(entry) = tag else { continue };
            let Some(Tag::Int(at)) = entry.get(&slot_key()) else { continue };
            let Some(slot) = usize::try_from(*at).ok().map(|at| range.start + at).filter(|s| range.contains(s)) else { continue };
            slots[slot] = decode(entry);
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(id: &&str) -> Option<Compound> {
        let mut c = Compound::new();
        c.insert(JavaString::from("id"), Tag::String(JavaString::from(*id)));
        Some(c)
    }

    fn decode(c: &Compound) -> Option<String> {
        match c.get(&JavaString::from("id")) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    #[test]
    fn slots_round_trip_under_upstreams_names() {
        let mut slots: Vec<Option<&str>> = vec![None; SLOTS];
        for (i, id) in [(0, "a"), (26, "b"), (TARGET, "c"), (31, "d"), (CLONE, "e"), (WITH, "f")] {
            slots[i] = Some(id);
        }
        let lists = save(&slots, encode).unwrap();
        assert_eq!(lists.iter().map(|(n, _)| *n).collect::<Vec<_>>(), ["patternInv", "targetInv", "blankPatternInv", "clonePatternInv", "replaceInv"]);
        let mut data = Compound::new();
        for (name, tag) in lists {
            data.insert(JavaString::from(name), tag.unwrap());
        }
        let loaded = load(&data, decode);
        assert_eq!(loaded, slots.iter().map(|s| s.map(str::to_owned)).collect::<Vec<_>>());
    }

    #[test]
    fn empty_groups_are_removed() {
        let lists = save(&vec![None::<&str>; SLOTS], encode).unwrap();
        assert!(lists.iter().all(|(_, tag)| tag.is_none()));
        assert_eq!(load(&Compound::new(), decode), vec![None; SLOTS]);
    }

    #[test]
    fn each_page_shows_and_takes_its_own_slots() {
        let count = |page| (0..SLOTS).filter(|&s| shown(s, page)).count();
        assert_eq!([count(0), count(1), count(2)], [27, 29, 6]);
        assert!(may_place(0, 0, true, false) && may_place(26, 1, true, false));
        assert!(!may_place(0, 0, false, true) && !may_place(0, 2, true, false));
        assert!(may_place(TARGET, 2, true, false) && !may_place(TARGET, 0, true, false));
        assert!(may_place(28, 2, false, true) && !may_place(28, 2, true, false));
        assert!(!may_place(CLONE, 2, true, true) && may_pickup(CLONE, 2));
        assert!(!may_place(REPLACE, 1, true, true) && !may_pickup(REPLACE, 1) && !may_pickup(WITH, 1));
        assert!(!may_pickup(28, 0));
    }
}
