//! The cutter's entity as the host holds it: items by id, the tank and settings in its saved compound.

use super::logic::{Bench, State, Tank};
use super::{CARDS, INPUT, OUTPUT, SLOTS};
use mod_api::*;

pub(super) fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

/// mod_api's saved list of `{Fluid, Amount}` in tank order; the cutter has the one tank.
const FLUIDS: &str = "fluids";

pub(super) fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

pub(super) fn id_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

pub(super) fn max_stack(host: &dyn Host, id: &str) -> u32 {
    item_key(host, id).and_then(|k| host.max_stack_size(k)).unwrap_or(64).max(1)
}

/// `stack` with `count` (None for 0).
fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    let mut out = stack.clone();
    out.set_count(count).ok()?;
    Some(out)
}

// ---- The tank

pub(super) fn read_tank(nbt: &Compound) -> Tank {
    let Some(Tag::List(list)) = nbt.get(&js(FLUIDS)) else { return None };
    let Some(Tag::Compound(c)) = list.first() else { return None };
    let fluid = match c.get(&js("Fluid")) {
        Some(Tag::String(f)) => f.to_string_lossy(),
        _ => return None,
    };
    let amount = match c.get(&js("Amount")) {
        Some(Tag::Int(n)) => *n,
        Some(Tag::Long(n)) => (*n).clamp(0, i64::from(i32::MAX)) as i32,
        _ => 0,
    };
    (amount > 0 && !fluid.is_empty() && fluid != "minecraft:empty").then_some((fluid, amount))
}

pub(super) fn tank_tag(tank: &Tank) -> Tag {
    let (fluid, amount) = tank.as_ref().map_or(("minecraft:empty", 0), |(f, n)| (f.as_str(), *n));
    let mut c = Compound::new();
    c.insert(js("Fluid"), Tag::String(js(fluid)));
    c.insert(js("Amount"), Tag::Int(amount));
    Tag::List(vec![Tag::Compound(c)])
}

pub(super) fn write_tank(v: &mut BlockEntityView<'_>, tank: &Tank) -> bool {
    let tag = tank_tag(tank);
    if v.nbt().get(&js(FLUIDS)) == Some(&tag) {
        return false;
    }
    v.set_nbt(js(FLUIDS), Some(tag))
}

// ---- The entity's slots and saved compound

pub(super) struct Snapshot {
    pub(super) nbt: Compound,
    pub(super) items: Vec<Option<ItemStack>>,
}

pub(super) fn snapshot(v: &BlockEntityView<'_>) -> Snapshot {
    let items = (0..SLOTS).map(|i| v.item_slot(i as u32).and_then(|s| s.to_owned())).collect();
    Snapshot { nbt: v.nbt().clone(), items }
}

pub(super) fn bench_of(host: &dyn Host, s: &Snapshot) -> Bench {
    let held = |i: usize| -> Option<(String, u32)> {
        let stack = s.items.get(i)?.as_ref()?;
        Some((id_of(host, stack)?, stack.count()))
    };
    let cards = CARDS.filter_map(held).filter(|(id, _)| id == super::logic::SPEED_CARD).map(|(_, n)| n as usize).sum();
    Bench { input: held(INPUT), output: held(OUTPUT), tank: read_tank(&s.nbt), cards }
}

/// Every working slot `bench` holds differently from `old`, as the stacks to put there (the stack kept where only
/// its count changed, a new one where the item did).
pub(super) fn slot_changes(host: &dyn Host, old: &[Option<ItemStack>], bench: &Bench) -> Vec<(usize, Option<ItemStack>)> {
    let mut out = Vec::new();
    for (slot, want) in [(INPUT, &bench.input), (OUTPUT, &bench.output)] {
        let was = old.get(slot).and_then(Option::as_ref);
        let was_pair = was.and_then(|s| Some((id_of(host, s)?, s.count())));
        if was_pair == *want {
            continue;
        }
        let stack = want.as_ref().and_then(|(id, n)| match was {
            Some(s) if id_of(host, s).as_deref() == Some(id) => with_count(s, *n),
            _ => ItemStack::new(item_key(host, id)?, *n),
        });
        out.push((slot, stack));
    }
    out
}

pub(super) fn write_state(v: &mut BlockEntityView<'_>, state: &State) -> bool {
    let mut tmp = Compound::new();
    state.write(&mut tmp);
    let mut changed = false;
    for (k, t) in tmp.iter() {
        if v.nbt().get(k) != Some(t) {
            changed |= v.set_nbt(k.clone(), Some(t.clone()));
        }
    }
    changed
}
