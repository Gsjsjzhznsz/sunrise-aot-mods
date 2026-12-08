//! The chamber's entity as the host holds it: items by id, tanks and settings in its saved compound, the grid it
//! draws from and the neighbours it exports to.

use super::logic::{self, Bench, Grid, Sink, State, Tank};
use crate::addons::advanced_ae::wire::{CARDS, INPUTS, OUTPUT, TANK_IN, TANK_OUT};
use crate::api::storage::{extract_energy, idle_power};
use crate::api::{Actionable, Pos};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

static KEYS: Mutex<Option<HashMap<String, ItemKey>>> = Mutex::new(None);

pub(super) fn forget() {
    *KEYS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

pub(super) fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    let mut g = KEYS.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let by_id: HashMap<String, ItemKey> = host.item_keys().into_iter().filter_map(|k| Some((k.id(host)?.to_owned(), k))).collect();
        if by_id.is_empty() {
            return None;
        }
        *g = Some(by_id);
    }
    g.as_ref().and_then(|m| m.get(id).copied())
}

pub(super) fn id_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

pub(super) fn max_stack(host: &dyn Host, id: &str) -> u32 {
    item_key(host, id).and_then(|k| host.max_stack_size(k)).unwrap_or(64).max(1)
}

/// `stack` with `count` (None for 0).
pub(super) fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    let mut out = stack.clone();
    out.set_count(count).ok()?;
    Some(out)
}

// ---- Tanks (mod_api's `fluids`: a list of `{Fluid, Amount}` in tank order)

pub(super) fn read_tanks(nbt: &Compound) -> [Tank; 2] {
    let mut out: [Tank; 2] = [None, None];
    if let Some(Tag::List(list)) = nbt.get(&js("fluids")) {
        for (slot, tag) in out.iter_mut().zip(list) {
            let Tag::Compound(c) = tag else { continue };
            let fluid = match c.get(&js("Fluid")) {
                Some(Tag::String(f)) => f.to_string_lossy(),
                _ => continue,
            };
            let amount = match c.get(&js("Amount")) {
                Some(Tag::Int(n)) => *n,
                Some(Tag::Long(n)) => (*n).clamp(0, i64::from(i32::MAX)) as i32,
                _ => 0,
            };
            if amount > 0 && !fluid.is_empty() && fluid != "minecraft:empty" {
                *slot = Some((fluid, amount));
            }
        }
    }
    out
}

pub(super) fn tanks_tag(tanks: &[Tank; 2]) -> Tag {
    let list = tanks
        .iter()
        .map(|t| {
            let (fluid, amount) = t.as_ref().map_or(("minecraft:empty", 0), |(f, n)| (f.as_str(), *n));
            let mut c = Compound::new();
            c.insert(js("Fluid"), Tag::String(js(fluid)));
            c.insert(js("Amount"), Tag::Int(amount));
            Tag::Compound(c)
        })
        .collect();
    Tag::List(list)
}

/// The saved key of the input slots' item ids, which the clients' render reads (the update tag has no host to name
/// an item by).
pub(super) const VIEW: &str = "view";

pub(super) fn view_tag(bench: &Bench) -> Tag {
    Tag::List(bench.inputs.iter().map(|s| Tag::String(js(s.as_ref().map_or("", |(id, _)| id.as_str())))).collect())
}

pub(super) fn write_view(v: &mut BlockEntityView<'_>, bench: &Bench) -> bool {
    let tag = view_tag(bench);
    if v.nbt().get(&js(VIEW)) == Some(&tag) {
        return false;
    }
    v.set_nbt(js(VIEW), Some(tag))
}

pub(super) fn tank_ids(tanks: &[Tank; 2]) -> (Option<String>, Option<String>) {
    (tanks[TANK_IN].as_ref().map(|t| t.0.clone()), tanks[TANK_OUT].as_ref().map(|t| t.0.clone()))
}

// ---- The entity's slots and saved compound

pub(super) struct Snapshot {
    pub(super) nbt: Compound,
    pub(super) items: Vec<Option<ItemStack>>,
}

pub(super) fn snapshot(v: &BlockEntityView<'_>) -> Snapshot {
    let items = (0..crate::addons::advanced_ae::wire::SLOTS).map(|i| v.item_slot(i as u32).and_then(|s| s.to_owned())).collect();
    Snapshot { nbt: v.nbt().clone(), items }
}

pub(super) fn bench_of(host: &dyn Host, s: &Snapshot) -> Bench {
    let held = |i: usize| -> Option<(String, u32)> {
        let stack = s.items.get(i)?.as_ref()?;
        Some((id_of(host, stack)?, stack.count()))
    };
    let cards = CARDS.filter_map(held).filter(|(id, _)| id == logic::SPEED_CARD).map(|(_, n)| n as usize).sum();
    Bench { inputs: INPUTS.map(held).collect(), output: held(OUTPUT), tanks: read_tanks(&s.nbt), cards }
}

/// Every slot `bench` holds differently from `old`, as the stacks to put there (the stack kept where only its count
/// changed, a new one where the item did).
pub(super) fn slot_changes(host: &dyn Host, old: &[Option<ItemStack>], bench: &Bench) -> Vec<(usize, Option<ItemStack>)> {
    let wanted = INPUTS.map(|i| (i, &bench.inputs[i])).chain(std::iter::once((OUTPUT, &bench.output)));
    let mut out = Vec::new();
    for (slot, want) in wanted {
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

/// The FE that came in, into the AE buffer as far as it has room (`fe_into_buffer`); the FE left.
pub(super) fn fe_into_buffer(held: i32, state: &mut State, ratio: f64) -> i32 {
    if held <= 0 || !(ratio.is_finite() && ratio > 0.0) {
        return held.max(0);
    }
    let room = ((logic::MAX_INTERNAL_AE - state.internal).max(0.0) / ratio).floor();
    let fe = f64::from(held).min(room) as i32;
    state.internal += f64::from(fe) * ratio;
    held - fe
}

pub(super) fn held_fe(nbt: &Compound) -> i32 {
    match nbt.get(&js("energy")) {
        Some(Tag::Int(n)) => *n,
        _ => 0,
    }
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

pub(super) fn write_tanks(v: &mut BlockEntityView<'_>, tanks: &[Tank; 2]) -> bool {
    let tag = tanks_tag(tanks);
    if v.nbt().get(&js("fluids")) == Some(&tag) {
        return false;
    }
    v.set_nbt(js("fluids"), Some(tag))
}

/// The menu's data slots (`ContainerData`): progress, its end, flags, tanks' mB, allowed sides.
pub(super) fn data_slots(state: &State, tanks: &[Tank; 2]) -> [i32; crate::addons::advanced_ae::wire::DATA_SLOTS] {
    use crate::addons::advanced_ae::wire::{D_FLAGS, D_IN_MB, D_MAX, D_OUT_MB, D_PROGRESS, D_SIDES, DATA_SLOTS, MAX_STEPS};
    let mut d = [0; DATA_SLOTS];
    d[D_PROGRESS] = state.progress;
    d[D_MAX] = MAX_STEPS;
    d[D_FLAGS] = state.flag_bits();
    d[D_IN_MB] = tanks[TANK_IN].as_ref().map_or(0, |t| t.1);
    d[D_OUT_MB] = tanks[TANK_OUT].as_ref().map_or(0, |t| t.1);
    d[D_SIDES] = state.side_bits();
    d
}

// ---- The grid

pub(super) struct NetGrid<'a> {
    pub(super) host: &'a dyn Host,
    pub(super) pos: Pos,
}

impl Grid for NetGrid<'_> {
    fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
        let mode = if modulate { Actionable::Modulate } else { Actionable::Simulate };
        extract_energy(self.host, self.pos, ae, mode)
    }

    fn idle(&self) -> f64 {
        idle_power(self.host, self.pos).unwrap_or(0.0)
    }
}

// ---- The neighbours (each move one transaction with the chamber's own slot or tank)

pub(super) struct Neighbours<'a, 'b> {
    pub(super) scope: &'a mut BlockEntityScope<'b>,
    pub(super) pos: Pos,
}

fn neighbour(pos: Pos, side: Direction) -> Pos {
    let n = side.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

impl Sink for Neighbours<'_, '_> {
    fn items(&mut self, side: Direction, _id: &str, count: u32) -> u32 {
        let target = neighbour(self.pos, side);
        let moved = self.scope.transaction(|scope, tx| {
            let level = {
                let host = scope.host();
                host.level(host.dimension()).ok_or(())?
            };
            let handler = level.capability(scope.host(), &ITEMS, target, Some(side.opposite())).ok_or(())?;
            let out = scope.with_view(|v| v.item_slot(OUTPUT as u32).and_then(|s| s.to_owned())).flatten().ok_or(())?;
            let n = count.min(out.count());
            let went = handler.insert(scope.host(), tx, &ItemResource::of(&out), n).map_err(|_| ())?.min(n);
            if went == 0 {
                return Err(());
            }
            let left = with_count(&out, out.count() - went);
            scope.with_view(|mut v| v.set_item_slot(OUTPUT as u32, left)).ok_or(())?.map_err(|_| ())?;
            Ok::<u32, ()>(went)
        });
        moved.unwrap_or(0)
    }

    fn fluid(&mut self, side: Direction, id: &str, amount: i32) -> i32 {
        let target = neighbour(self.pos, side);
        let moved = self.scope.transaction(|scope, tx| {
            let (level, key) = {
                let host = scope.host();
                (host.level(host.dimension()).ok_or(())?, host.fluid_key(id).ok_or(())?)
            };
            let handler = level.capability(scope.host(), &FLUIDS, target, Some(side.opposite())).ok_or(())?;
            let mut tanks = scope.with_view(|v| read_tanks(v.nbt())).ok_or(())?;
            let have = tanks[TANK_OUT].as_ref().filter(|(f, _)| f == id).map_or(0, |t| t.1);
            let want = have.min(amount);
            if want <= 0 {
                return Err(());
            }
            let stack = FluidStack::new(key, want as u32);
            let went = handler.insert(scope.host(), tx, &FluidResource::of(&stack), want as u32).map_err(|_| ())?.min(want as u32) as i32;
            if went == 0 {
                return Err(());
            }
            tanks[TANK_OUT] = (have > went).then(|| (id.to_owned(), have - went));
            scope.with_view(|mut v| write_tanks(&mut v, &tanks)).ok_or(())?;
            Ok::<i32, ()>(went)
        });
        moved.unwrap_or(0)
    }
}
