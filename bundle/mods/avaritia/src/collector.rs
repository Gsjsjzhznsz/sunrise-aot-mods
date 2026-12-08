//! `TileEntityNeutron` and `ContainerNeutron`: the Neutron Collector.
//!
//! - One slot (slot 0), the collector's neutrons. Nothing goes in (`isItemValidForSlot` is false); hoppers and pipes
//!   take from any side (a plain `IInventory`).
//! - Every 7111 ticks a Neutron Pile (`resource` meta 2) appears in it, or one more if it holds fewer than 64; the
//!   count restarts either way. The count is saved as `Progress`, as in Java.
//! - The menu (`avaritia:neutron_collector`) shows the slot at (80, 35); the Java screen has no progress bar.
//! - Breaking it scatters the slot as `breakBlock` does (`scatter.rs`: entities of 10-30, Java's motion).

use mod_api::*;

pub(crate) const BLOCK: &str = "avaritia:neutron_collector";
pub(crate) const MENU: &str = "avaritia:neutron_collector";
pub(crate) const PILE: &str = "avaritia:neutron_pile";
/// `if (++progress >= 7111)`.
pub(crate) const INTERVAL: i32 = 7111;
const PROGRESS: &str = "Progress";

/// One tick of the count: the next count, and whether a pile is made now.
pub(crate) fn step(progress: i32) -> (i32, bool) {
    let next = progress.saturating_add(1);
    if next >= INTERVAL { (0, true) } else { (next, false) }
}

/// What the slot holds after a pile is made: `held` is `(is a pile, count)`. `None` when it stays as it is (a full
/// stack, or something else put there by a command).
pub(crate) fn with_pile(held: Option<(bool, u32)>) -> Option<u32> {
    match held {
        None => Some(1),
        Some((true, n)) if n < 64 => Some(n + 1),
        Some(_) => None,
    }
}

pub(crate) fn container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: Vec::new(),
        outputs: vec![0],
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
    }
}

fn progress_of(nbt: &Compound) -> i32 {
    match nbt.get(&PROGRESS.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

/// `updateEntity`.
pub(crate) fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((progress, held, handle)) = event.subject.with_view(|view| {
        let held = view.item_slot(0).map(|s| (s.item(), s.count()));
        (progress_of(view.nbt()), held, view.handle())
    }) else {
        return;
    };
    let (next, make) = step(progress);
    let mut write = None;
    if make {
        let host = event.subject.host();
        let Some(pile) = host.item_key(&Identifier::parse(PILE).expect("a valid id")) else { return };
        let held = held.map(|(item, n)| (item == Some(pile), n));
        write = with_pile(held).and_then(|n| ItemStack::new(pile, n));
    }
    let _ = event.subject.with_view(|mut view| {
        view.set_nbt(PROGRESS.into(), Some(Tag::Int(next)));
        if let Some(stack) = write {
            let _ = view.set_item_slot(0, Some(stack));
        }
    });
    if make {
        // `markDirty`. The count itself is saved with the chunk's next save of the entity.
        let _ = handle.set_changed(event.subject.host());
    }
}

/// `BlockNeutronCollector.breakBlock`.
pub(crate) fn before_removal(level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
    let stack = event.entity.copy_item_slot(0);
    crate::scatter::scatter(level, event.effects, event.pos, [stack]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pile_every_7111_ticks() {
        let mut p = 0;
        let mut made = 0;
        for _ in 0..INTERVAL * 3 {
            let (next, make) = step(p);
            p = next;
            made += i32::from(make);
        }
        assert_eq!(made, 3);
        assert_eq!(p, 0);
        assert_eq!(step(INTERVAL - 2), (INTERVAL - 1, false));
        assert_eq!(step(INTERVAL - 1), (0, true));
        // A count saved past the interval (an edited save) fires on the next tick.
        assert_eq!(step(INTERVAL + 50), (0, true));
    }

    #[test]
    fn piles_stack_to_64_and_nothing_else_grows() {
        assert_eq!(with_pile(None), Some(1));
        assert_eq!(with_pile(Some((true, 1))), Some(2));
        assert_eq!(with_pile(Some((true, 63))), Some(64));
        assert_eq!(with_pile(Some((true, 64))), None);
        assert_eq!(with_pile(Some((false, 3))), None);
    }

    #[test]
    fn hoppers_take_from_every_side_and_put_nothing() {
        let c = container();
        assert!(c.faces.iter().all(|f| f == &vec![0]));
        assert!(c.inputs.is_empty());
        assert_eq!(c.outputs, vec![0]);
    }
}
