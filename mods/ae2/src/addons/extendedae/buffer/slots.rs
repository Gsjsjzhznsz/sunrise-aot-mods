//! The 36 generic slots (`GenericStackInv`): each holds one item or one fluid, saved as the `buffer` list.

use mod_api::{Compound, JavaString, Tag};

pub(super) const SLOTS: usize = 36;
pub(super) const FLUID_CAPACITY: u32 = 64_000;
pub(super) const KEY: &str = "buffer";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Item,
    Fluid,
}

impl Kind {
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Item => ("id", "count"),
            Self::Fluid => ("fluid", "amount"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct What {
    pub(super) kind: Kind,
    pub(super) id: String,
    pub(super) components: Compound,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stored {
    pub(super) what: What,
    pub(super) amount: u32,
}

pub(super) type Slots = [Option<Stored>; SLOTS];

pub(super) fn empty() -> Slots {
    std::array::from_fn(|_| None)
}

/// Puts up to `amount` of `what` into the slot; what went in.
pub(super) fn insert(slot: &mut Option<Stored>, what: &What, amount: u32, capacity: u32) -> u32 {
    let held = match slot {
        Some(s) if s.what != *what => return 0,
        Some(s) => s.amount,
        None => 0,
    };
    let moved = amount.min(capacity.saturating_sub(held));
    if moved > 0 {
        *slot = Some(Stored { what: what.clone(), amount: held + moved });
    }
    moved
}

/// Takes up to `amount` of `what` out of the slot; what came out.
pub(super) fn extract(slot: &mut Option<Stored>, what: &What, amount: u32) -> u32 {
    let Some(s) = slot.as_mut().filter(|s| s.what == *what) else { return 0 };
    let moved = amount.min(s.amount);
    s.amount -= moved;
    if s.amount == 0 {
        *slot = None;
    }
    moved
}

/// `GenericStackInv.insert`: slot by slot, in order; what went in.
pub(super) fn insert_anywhere(slots: &mut Slots, what: &What, amount: u32, capacity: u32) -> u32 {
    slots.iter_mut().fold(0, |done, slot| done + insert(slot, what, amount - done, capacity))
}

/// A vanilla slot click with an item cursor or an empty one; whether anything moved.
pub(super) fn click(slot: &mut Option<Stored>, cursor: &mut Option<Stored>, right: bool, capacity: &dyn Fn(&What) -> u32) -> bool {
    if slot.as_ref().is_some_and(|s| s.what.kind == Kind::Fluid) {
        return false;
    }
    let Some(held) = cursor.clone() else {
        let Some(s) = slot.clone() else { return false };
        let take = if right { s.amount.div_ceil(2) } else { s.amount };
        extract(slot, &s.what, take);
        *cursor = Some(Stored { what: s.what, amount: take });
        return true;
    };
    let room_for = capacity(&held.what);
    if slot.as_ref().is_none_or(|s| s.what == held.what) {
        let moved = insert(slot, &held.what, if right { 1 } else { held.amount }, room_for);
        extract(cursor, &held.what, moved);
        return moved > 0;
    }
    if held.amount > room_for {
        return false;
    }
    std::mem::swap(slot, cursor);
    true
}

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

fn read_slot(tag: &Tag) -> Option<Stored> {
    let Tag::Compound(c) = tag else { return None };
    [Kind::Item, Kind::Fluid].into_iter().find_map(|kind| {
        let (id_key, amount_key) = kind.names();
        let Some(Tag::String(id)) = c.get(&js(id_key)) else { return None };
        let Some(Tag::Int(amount)) = c.get(&js(amount_key)) else { return None };
        let amount = u32::try_from(*amount).ok().filter(|n| *n > 0)?;
        let components = match c.get(&js("components")) {
            Some(Tag::Compound(patch)) => patch.clone(),
            _ => Compound::new(),
        };
        Some(Stored { what: What { kind, id: id.to_string_lossy(), components }, amount })
    })
}

fn write_slot(slot: Option<&Stored>) -> Tag {
    let mut c = Compound::new();
    if let Some(s) = slot {
        let (id_key, amount_key) = s.what.kind.names();
        c.insert(js(id_key), Tag::String(js(&s.what.id)));
        c.insert(js(amount_key), Tag::Int(i32::try_from(s.amount).unwrap_or(i32::MAX)));
        if !s.what.components.is_empty() {
            c.insert(js("components"), Tag::Compound(s.what.components.clone()));
        }
    }
    Tag::Compound(c)
}

pub(super) fn read(nbt: &Compound) -> Slots {
    let mut out = empty();
    if let Some(Tag::List(list)) = nbt.get(&js(KEY)) {
        for (slot, tag) in out.iter_mut().zip(list) {
            *slot = read_slot(tag);
        }
    }
    out
}

pub(super) fn write(slots: &Slots) -> Tag {
    Tag::List(slots.iter().map(|s| write_slot(s.as_ref())).collect())
}

/// A compound holding only the `buffer` list.
pub(super) fn compound(slots: &Slots) -> Compound {
    let mut out = Compound::new();
    out.insert(js(KEY), write(slots));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn what(kind: Kind, id: &str) -> What {
        What { kind, id: id.to_owned(), components: Compound::new() }
    }

    fn iron() -> What {
        what(Kind::Item, "minecraft:iron_ingot")
    }

    fn lava() -> What {
        what(Kind::Fluid, "minecraft:lava")
    }

    fn stored(what: What, amount: u32) -> Option<Stored> {
        Some(Stored { what, amount })
    }

    #[test]
    fn an_item_and_a_fluid_never_share_a_slot() {
        let mut slot = stored(iron(), 1);
        assert_eq!(insert(&mut slot, &lava(), 1000, FLUID_CAPACITY), 0);
        assert_eq!(extract(&mut slot, &lava(), 1), 0);
        assert_eq!(slot, stored(iron(), 1));
        let mut slots = empty();
        assert_eq!(insert_anywhere(&mut slots, &iron(), 4, 64), 4);
        assert_eq!(insert_anywhere(&mut slots, &lava(), 1000, FLUID_CAPACITY), 1000);
        assert_eq!(slots[..2], [stored(iron(), 4), stored(lava(), 1000)]);
    }

    #[test]
    fn an_id_shared_by_an_item_and_a_fluid_stays_apart() {
        let mut slot = stored(what(Kind::Item, "mod:goo"), 1);
        assert_eq!(insert(&mut slot, &what(Kind::Fluid, "mod:goo"), 1, FLUID_CAPACITY), 0);
    }

    #[test]
    fn a_slot_holds_at_most_64000_mb() {
        let mut slot = None;
        assert_eq!(insert(&mut slot, &lava(), 100_000, FLUID_CAPACITY), 64_000);
        assert_eq!(insert(&mut slot, &lava(), 1, FLUID_CAPACITY), 0);
        assert_eq!(extract(&mut slot, &lava(), 100_000), 64_000);
        assert_eq!(slot, None);
    }

    #[test]
    fn the_overflow_goes_to_the_next_slot_and_stops_at_36() {
        let mut slots = empty();
        assert_eq!(insert_anywhere(&mut slots, &iron(), 100, 64), 100);
        assert_eq!(slots[..2], [stored(iron(), 64), stored(iron(), 36)]);
        assert_eq!(insert_anywhere(&mut slots, &iron(), u32::MAX, 64), 36 * 64 - 100);
    }

    #[test]
    fn components_keep_stacks_apart() {
        let mut named = iron();
        named.components.insert(js("minecraft:custom_name"), Tag::String(js("a")));
        let mut slot = stored(iron(), 1);
        assert_eq!(insert(&mut slot, &named, 1, 64), 0);
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut slots = empty();
        let mut worn = what(Kind::Item, "minecraft:iron_pickaxe");
        worn.components.insert(js("minecraft:damage"), Tag::Int(7));
        slots[0] = stored(worn, 1);
        slots[17] = stored(lava(), 64_000);
        slots[35] = stored(iron(), 64);
        let nbt = compound(&slots);
        let Some(Tag::List(list)) = nbt.get(&js("buffer")) else { panic!("buffer") };
        assert_eq!(list.len(), 36);
        assert_eq!(read(&nbt), slots);
        assert_eq!(read(&Compound::new()), empty());
    }

    #[test]
    fn a_left_click_takes_and_places_whole_stacks() {
        let cap = |_: &What| 64;
        let (mut slot, mut cursor) = (stored(iron(), 40), None);
        assert!(click(&mut slot, &mut cursor, false, &cap));
        assert_eq!((slot.clone(), cursor.clone()), (None, stored(iron(), 40)));
        assert!(click(&mut slot, &mut cursor, false, &cap));
        assert_eq!((slot, cursor), (stored(iron(), 40), None));
    }

    #[test]
    fn a_right_click_takes_half_and_places_one() {
        let cap = |_: &What| 64;
        let (mut slot, mut cursor) = (stored(iron(), 5), None);
        assert!(click(&mut slot, &mut cursor, true, &cap));
        assert_eq!((slot.clone(), cursor.clone()), (stored(iron(), 2), stored(iron(), 3)));
        assert!(click(&mut slot, &mut cursor, true, &cap));
        assert_eq!((slot, cursor), (stored(iron(), 3), stored(iron(), 2)));
    }

    #[test]
    fn another_item_swaps_and_a_fluid_slot_refuses() {
        let cap = |_: &What| 64;
        let gold = what(Kind::Item, "minecraft:gold_ingot");
        let (mut slot, mut cursor) = (stored(iron(), 5), stored(gold.clone(), 2));
        assert!(click(&mut slot, &mut cursor, false, &cap));
        assert_eq!((slot, cursor.clone()), (stored(gold, 2), stored(iron(), 5)));
        let mut tank = stored(lava(), 500);
        assert!(!click(&mut tank, &mut cursor, false, &cap));
        assert!(!click(&mut tank, &mut None, false, &cap));
        assert_eq!(tank, stored(lava(), 500));
    }
}
