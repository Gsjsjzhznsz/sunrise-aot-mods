//! The inscriber's entity as the host holds it: slots by position, settings and threads in its saved compound.

use super::logic::{self, SLOTS, Settings, THREADS, Thread};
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

/// The item named `id`; None before the registries are there (or for an unknown id).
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

/// The entity's slots and saved compound at one moment.
pub(super) struct Snapshot {
    pub(super) nbt: Compound,
    pub(super) items: Vec<Option<ItemStack>>,
}

pub(super) fn snapshot(v: &BlockEntityView<'_>) -> Snapshot {
    let items = (0..SLOTS).map(|i| v.item_slot(i as u32).and_then(|s| s.to_owned())).collect();
    Snapshot { nbt: v.nbt().clone(), items }
}

pub(super) fn threads_of(nbt: &Compound) -> [Thread; THREADS] {
    std::array::from_fn(|t| Thread::from_nbt(nbt, t))
}

/// Saves each of `tmp`'s entries that differs from the entity's; whether any did.
fn write_changed(v: &mut BlockEntityView<'_>, tmp: &Compound) -> bool {
    let mut changed = false;
    for (k, t) in tmp.iter() {
        if v.nbt().get(k) != Some(t) {
            changed |= v.set_nbt(k.clone(), Some(t.clone()));
        }
    }
    changed
}

pub(super) fn write_settings(v: &mut BlockEntityView<'_>, settings: &Settings) -> bool {
    let mut tmp = Compound::new();
    settings.write(&mut tmp);
    write_changed(v, &tmp)
}

pub(super) fn write_threads(v: &mut BlockEntityView<'_>, threads: &[Thread; THREADS]) -> bool {
    let mut tmp = Compound::new();
    for (t, thread) in threads.iter().enumerate() {
        thread.write(&mut tmp, t);
    }
    write_changed(v, &tmp)
}

/// The FE the game's buffer holds (`energy`).
pub(super) fn held_fe(nbt: &Compound) -> i32 {
    match nbt.get(&js("energy")) {
        Some(Tag::Int(n)) => *n,
        _ => 0,
    }
}

/// The saved key of what the clients' render shows: each thread's four item ids and the press count while it is shut.
pub(super) const LOOK: &str = "look";

/// `top,bottom,middle,output,press` for each thread, threads joined by `;`; the press is 0 with it open.
pub(super) fn look_of(host: &dyn Host, items: &[Option<ItemStack>], threads: &[Thread; THREADS]) -> String {
    (0..THREADS)
        .map(|t| {
            let mut parts: Vec<String> = logic::Part::ALL.iter().map(|p| items[logic::slot(t, *p)].as_ref().and_then(|s| id_of(host, s)).unwrap_or_default()).collect();
            parts.push(if threads[t].smash > 0 { threads[t].presses.to_string() } else { "0".to_owned() });
            parts.join(",")
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub(super) fn write_look(v: &mut BlockEntityView<'_>, look: &str) -> bool {
    let tag = Tag::String(js(look));
    if v.nbt().get(&js(LOOK)) == Some(&tag) {
        return false;
    }
    v.set_nbt(js(LOOK), Some(tag))
}

/// What the clients are sent (`writeToStream`): the look and the stack size their slots limit to.
pub(super) fn update_tag(nbt: &Compound) -> Compound {
    let mut out = Compound::new();
    for key in [LOOK, logic::K_STACK] {
        if let Some(t) = nbt.get(&js(key)) {
            out.insert(js(key), t.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_tag_carries_the_look_and_the_stack_size_only() {
        let mut nbt = Compound::new();
        nbt.insert(js(LOOK), Tag::String(js("a,b,c,d,0;;;")));
        nbt.insert(js(logic::K_STACK), Tag::Int(1));
        nbt.insert(js("energy"), Tag::Int(5));
        nbt.insert(js("processingTime0"), Tag::Int(5));
        let tag = update_tag(&nbt);
        assert_eq!(tag.iter().count(), 2);
        assert!(tag.get(&js(LOOK)).is_some() && tag.get(&js(logic::K_STACK)).is_some());
        assert!(update_tag(&Compound::new()).iter().next().is_none());
    }

    #[test]
    fn the_fe_buffer_reads_ints_only() {
        let mut nbt = Compound::new();
        assert_eq!(held_fe(&nbt), 0);
        nbt.insert(js("energy"), Tag::Int(42));
        assert_eq!(held_fe(&nbt), 42);
        nbt.insert(js("energy"), Tag::String(js("x")));
        assert_eq!(held_fe(&nbt), 0);
    }
}
