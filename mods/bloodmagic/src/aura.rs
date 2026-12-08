//! The demon will aura (milestone 3): each chunk's will by type (WorldDemonWillHandler with WillChunk and
//! DemonWillHolder), kept on the chunk as Java keeps it in the chunk's data (`base`, and `current` with an
//! `EnumWill<TYPE>` double per type), and the Demon Crucible (TileDemonCrucible), which burns a gem's will into the
//! aura (10 a tick, up to 100 of a type in the chunk) or, powered by redstone, fills the gem from its own store.
//!
//! The aura's users so far: the crucible (which also burns crystals, 50 each), the Hellfire Forge (which draws up to
//! 1 of each type a tick into its gem), the crystals, the crystallizer and the pylon (`crystal.rs`), and the will
//! gauge (`gauge.rs`). The rituals' will comes later.

use crate::util::*;
use crate::will::{self, WillType};
use mod_api::*;
use std::sync::OnceLock;

/// DemonWillHolder: will by type (only what is above 0 is kept).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Holder {
    pub will: [f64; 5],
}

fn index(t: WillType) -> usize {
    will::TYPES.iter().position(|&k| k == t).unwrap_or(0)
}

/// EnumDemonWillType.name(): upper case.
fn enum_name(t: WillType) -> String {
    t.name().to_ascii_uppercase()
}

impl Holder {
    pub fn get(&self, t: WillType) -> f64 {
        self.will[index(t)]
    }

    /// readFromNBT(tag, key).
    pub fn read(tag: &Compound, key: &str) -> Holder {
        let inner = get_c(tag, key).unwrap_or_default();
        let mut h = Holder::default();
        for t in will::TYPES {
            let v = get_d(&inner, &format!("EnumWill{}", enum_name(t)));
            if v > 0.0 {
                h.will[index(t)] = v;
            }
        }
        h
    }

    /// writeToNBT(tag, key).
    pub fn write(&self, tag: &mut Compound, key: &str) {
        let mut inner = Compound::new();
        for t in will::TYPES {
            let v = self.get(t);
            if v > 0.0 {
                set_d(&mut inner, &format!("EnumWill{}", enum_name(t)), v);
            }
        }
        tag.insert(java(key), Tag::Compound(inner));
    }

    /// drainWill: up to what there is.
    pub fn drain(&mut self, t: WillType, amount: f64) -> f64 {
        let current = self.get(t);
        let reduced = current.min(amount);
        self.will[index(t)] = if reduced >= current { 0.0 } else { current - reduced };
        reduced
    }

    /// addWill(type, amount, max): adds all of `amount` (as Java does) and says how much fitted under `max`.
    pub fn add_to_max(&mut self, t: WillType, amount: f64, max: f64) -> f64 {
        let added = (max - self.get(t)).min(amount);
        self.will[index(t)] += amount;
        added
    }
}

/// WorldDemonWillHandler.fillWillToMaximum: up to `max` in the chunk; with `doFill`, as Java, all of `amount` goes in.
pub fn fill_to_max(h: &mut Holder, t: WillType, amount: f64, max: f64, do_fill: bool) -> f64 {
    let fill = amount.min(max - h.get(t));
    if !do_fill || fill <= 0.0 {
        return fill.max(0.0);
    }
    h.add_to_max(t, amount, max)
}

// ---- The chunks.

static CHUNK_WILL: OnceLock<AttachmentKey<Compound>> = OnceLock::new();

const CODEC: AttachmentCodec<Compound> = AttachmentCodec {
    encode: |c, _| Ok(Some(c.clone())),
    decode: |c, _| Ok(c.clone()),
};

pub fn register(r: &mut dyn Registrar) {
    if let Ok(key) = r.register_attachment_type(AttachmentDescriptor::new("bloodmagic:will", Compound::new).serialize(CODEC)) {
        let _ = CHUNK_WILL.set(key);
    }
}

fn chunk_of(pos: Pos) -> Holder_ {
    Holder_::Chunk([pos[0] >> 4, pos[2] >> 4])
}

use mod_api::Holder as Holder_;

/// getWillChunk: the chunk's will (a new chunk's is empty, base 1).
pub fn chunk_will(host: &mut dyn ServerHost, pos: Pos) -> Holder {
    let Some(key) = CHUNK_WILL.get() else { return Holder::default() };
    let data = key.get_existing(host, chunk_of(pos), |v| v.cloned()).ok().flatten().unwrap_or_default();
    Holder::read(&data, "current")
}

pub fn store(host: &mut dyn ServerHost, pos: Pos, h: &Holder) {
    let Some(key) = CHUNK_WILL.get() else { return };
    let mut data = key.get_existing(host, chunk_of(pos), |v| v.cloned()).ok().flatten().unwrap_or_default();
    if !data.contains_key(&java("base")) {
        data.insert(java("base"), Tag::Short(1));
    }
    h.write(&mut data, "current");
    let _ = key.set(host, chunk_of(pos), data);
}

/// getCurrentWill.
pub fn current(host: &mut dyn ServerHost, pos: Pos, t: WillType) -> f64 {
    chunk_will(host, pos).get(t)
}

/// drainWill.
pub fn drain(host: &mut dyn ServerHost, pos: Pos, t: WillType, amount: f64, do_drain: bool) -> f64 {
    let mut h = chunk_will(host, pos);
    let drain = h.get(t).min(amount);
    if !do_drain {
        return drain;
    }
    let drained = h.drain(t, drain);
    store(host, pos, &h);
    drained
}

/// fillWillToMaximum.
pub fn fill_max(host: &mut dyn ServerHost, pos: Pos, t: WillType, amount: f64, max: f64, do_fill: bool) -> f64 {
    let mut h = chunk_will(host, pos);
    let filled = fill_to_max(&mut h, t, amount, max, do_fill);
    if do_fill && filled > 0.0 {
        store(host, pos, &h);
    }
    filled
}

// ---- The Demon Crucible.

pub const CRUCIBLE: &str = "bloodmagic:demoncrucible";
const MAX_WILL: f64 = 100.0;
const GEM_DRAIN_RATE: f64 = 10.0;

/// TileDemonCrucible.tick on the server: unpowered, the gem in it empties into the chunk (10 a tick a type, up to 100
/// in the chunk); powered, the crucible's own store fills the gem.
pub fn crucible_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    fields.items.resize(1, None);
    let Some(mut stack) = fields.items[0].clone() else { return };
    let powered = level.has_neighbor_signal(&*host, pos);
    // IDiscreteDemonWill (a crystal), unpowered: one crystal's 50 into the chunk when 50 fit under 100.
    if let Some(t) = crate::crystal::crystal_type(&stack) {
        if !powered && MAX_WILL - current(host, pos, t) >= crate::crystal::DISCRETE {
            fill_max(host, pos, t, crate::crystal::DISCRETE, MAX_WILL, true);
            let left = stack.count() - 1;
            fields.items[0] = if left == 0 || stack.set_count(left).is_err() { None } else { Some(stack) };
        }
        return;
    }
    let Some(mut gem) = will::gem_of(&*host, &stack) else { return };
    // The crucible's own store sits flat in its tag (EnumWill<TYPE>).
    let mut own = Holder::default();
    for t in will::TYPES {
        own.will[index(t)] = get_d(&fields.nbt, &format!("EnumWill{}", enum_name(t)));
    }
    if powered {
        for t in will::TYPES {
            let current = own.get(t);
            let fill = GEM_DRAIN_RATE.min(current);
            if fill > 0.0 {
                let filled = gem.fill(t, fill);
                own.will[index(t)] = (current - filled).max(0.0);
            }
        }
        for t in will::TYPES {
            let v = own.get(t);
            if v > 0.0 {
                set_d(&mut fields.nbt, &format!("EnumWill{}", enum_name(t)), v);
            } else {
                fields.nbt.remove(&java(&format!("EnumWill{}", enum_name(t))));
            }
        }
    } else {
        for t in will::TYPES {
            let in_chunk = current(host, pos, t);
            let want = (MAX_WILL - in_chunk).min(GEM_DRAIN_RATE);
            let room = fill_max(host, pos, t, want, MAX_WILL, false);
            let taken = gem.drain(t, room);
            if taken > 0.0 {
                fill_max(host, pos, t, taken, MAX_WILL, true);
            }
        }
    }
    will::with_gem(&mut stack, &gem);
    fields.items[0] = Some(stack);
}

/// The Hellfire Forge's draw on the aura (TileSoulForge.tick: worldWillTransferRate 1): each type, up to 1 a tick
/// from the chunk into the gem in the will slot.
pub fn forge_draw(host: &mut dyn ServerHost, pos: Pos, gem_slot: &mut Option<ItemStack>) {
    let Some(stack) = gem_slot.as_mut() else { return };
    let Some(mut gem) = will::gem_of(&*host, stack) else { return };
    let mut changed = false;
    for t in will::TYPES {
        let in_chunk = current(host, pos, t);
        let wanted = in_chunk.min(1.0);
        if wanted <= 0.0 {
            continue;
        }
        // fillDemonWill(type, filled, false): what the gem would take.
        let fits = { gem }.fill(t, wanted);
        let drained = drain(host, pos, t, fits, true);
        if drained > 0.0 {
            gem.fill(t, drained);
            changed = true;
        }
    }
    if changed {
        will::with_gem(stack, &gem);
    }
}

/// BlockDemonCrucible.use: sneaking fails; with a gem or a crystal in hand (or nothing), Utils.insertItemToTile: one
/// in if empty, out to the hand if the hand is empty; anything else in hand does nothing.
pub fn crucible_use(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    let Some(entity) = host.block_entity(level, click.pos) else { return InteractionResult::Fail };
    if p.entity().is_shift_key_down(&*host).unwrap_or(false) {
        return InteractionResult::Fail;
    }
    let held = crate::orbs::held(host, click.player, click.hand);
    if let Some(h) = held.as_ref()
        && will::gem_of(&*host, h).is_none()
        && crate::crystal::crystal_type(h).is_none()
    {
        return InteractionResult::Success;
    }
    let main = crate::orbs::held(host, click.player, Hand::Main);
    let slot = entity.item_slot(&*host, 0).ok().flatten();
    match (slot, main) {
        (None, Some(hand)) => {
            let Some(one) = hand.clone().split(1).taken else { return InteractionResult::Success };
            let selected = p.selected_slot(&*host).unwrap_or(0) as i32;
            let place = ItemPlace::PlayerSlot { player: click.player, slot: selected };
            let resource = ItemResource::of(&hand);
            let _ = host.transaction(|host, tx| {
                if place.extract(host, tx, &resource, 1) != Ok(1) {
                    return Err(());
                }
                match entity.set_item_slot(host, tx, 0, Some(one)) {
                    Ok(true) => Ok(()),
                    _ => Err(()),
                }
            });
        }
        (Some(item), None) => {
            let cleared = host.transaction(|host, tx| match entity.set_item_slot(host, tx, 0, None) {
                Ok(true) => Ok(()),
                _ => Err(()),
            });
            if cleared.is_ok()
                && let Ok(Some(rest)) = p.give_stack(host, item)
            {
                let _ = p.drop_stack(host, rest, false);
            }
        }
        _ => {}
    }
    InteractionResult::Success
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holder_tags_under_javas_keys() {
        let mut h = Holder::default();
        h.will[index(WillType::Vengeful)] = 12.5;
        let mut tag = Compound::new();
        h.write(&mut tag, "current");
        let inner = get_c(&tag, "current").unwrap();
        assert_eq!(get_d(&inner, "EnumWillVENGEFUL"), 12.5);
        assert!(!inner.contains_key(&java("EnumWillDEFAULT")));
        assert_eq!(Holder::read(&tag, "current"), h);
    }

    #[test]
    fn filling_to_a_maximum() {
        let mut h = Holder::default();
        assert_eq!(fill_to_max(&mut h, WillType::Default, 10.0, 100.0, true), 10.0);
        h.will[0] = 95.0;
        // Java adds all of it while saying 5 fitted.
        assert_eq!(fill_to_max(&mut h, WillType::Default, 10.0, 100.0, true), 5.0);
        assert_eq!(h.get(WillType::Default), 105.0);
        assert_eq!(fill_to_max(&mut h, WillType::Default, 10.0, 100.0, false), 0.0);
        assert_eq!(h.drain(WillType::Default, 200.0), 105.0);
        assert_eq!(h.get(WillType::Default), 0.0);
    }
}
