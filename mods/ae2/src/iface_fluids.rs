//! The ME interface's fluid stock (InterfaceLogic's generic storage for fluids): a config cell holding a fluid keeps
//! the tank under it at that many millibuckets (at most four buckets, InterfaceLogic's fluid capacity) from the network,
//! what is over it or not wanted going back; with a Crafting Card, what the network lacks is asked for (`craft_cards`).
//! The tanks are the block entity's mod tanks (`nbt["fluids"]`, a cable bus side's run of its cell's), so pipes reach
//! them through FLUIDS (`interface_fluids`, each taking only its configured fluid), and a bucket clicked on a stored
//! cell fills or empties its tank (AEBaseMenu's FILL_ITEM / EMPTY_ITEM, a menu button checked on the server).
//!
//! Upstream: `interface_tanks`, `interface_fluids`, `interface_bucket_press` (`../ae2-horizon/mixins/ae2/me.rs`).

use crate::cells::*;
use crate::core::{AeKey, AmountFormat, KeyType};
use crate::storage::{self, Scope};
use crate::util::*;
use mod_api::*;
use std::sync::Mutex;

pub(crate) const TANKS: usize = 9;
/// InterfaceLogic: fluids up to four buckets a slot.
pub(crate) const TANK_MB: i64 = 4000;
/// `TANK_BUTTON | cell`: a bucket clicked on stored cell `cell`.
pub(crate) const TANK_BUTTON: i32 = 1 << 19;
/// The interface's card slot (after its nine stored stacks).
const CARD_SLOT: usize = 9;

type Tank = (Option<String>, i64);

// ---- The tanks as saved (the mod tanks' `fluids` list: `Fluid`, `Amount`)

pub(crate) fn read_tanks(nbt: &Compound) -> Vec<Tank> {
    read_tanks_n(nbt, TANKS)
}

fn read_tanks_n(nbt: &Compound, count: usize) -> Vec<Tank> {
    let mut out = vec![(None, 0); count];
    if let Some(Tag::List(list)) = nbt.get(&java("fluids")) {
        for (i, t) in list.iter().take(count).enumerate() {
            let Tag::Compound(c) = t else { continue };
            let fluid = match c.get(&java("Fluid")) {
                Some(Tag::String(f)) => Some(f.to_string_lossy()).filter(|f| !f.is_empty() && f != "minecraft:empty"),
                _ => None,
            };
            let amount = match c.get(&java("Amount")) {
                Some(Tag::Int(n)) => i64::from(*n),
                Some(Tag::Long(n)) => *n,
                _ => 0,
            };
            out[i] = if amount > 0 && fluid.is_some() { (fluid, amount) } else { (None, 0) };
        }
    }
    out
}

/// Writes the tanks back, keeping what else each entry holds (and any entries past the ninth).
pub(crate) fn write_tanks(nbt: &mut Compound, tanks: &[Tank]) {
    let mut list = match nbt.get(&java("fluids")) {
        Some(Tag::List(l)) => l.clone(),
        _ => Vec::new(),
    };
    while list.len() < tanks.len() {
        list.push(Tag::Compound(Compound::new()));
    }
    for (i, (fluid, amount)) in tanks.iter().enumerate() {
        let mut c = match &list[i] {
            Tag::Compound(c) => c.clone(),
            _ => Compound::new(),
        };
        let (f, n) = match fluid {
            Some(f) if *amount > 0 => (f.as_str(), *amount),
            _ => ("minecraft:empty", 0),
        };
        c.insert(java("Fluid"), Tag::String(java(f)));
        c.insert(java("Amount"), Tag::Int(n.clamp(0, i64::from(i32::MAX)) as i32));
        list[i] = Tag::Compound(c);
    }
    nbt.insert(java("fluids"), Tag::List(list));
}

/// A config cell's fluid and amount (clamped to the tank).
fn wanted(cell: &Option<(AeKey, i64)>) -> Option<(String, i64)> {
    match cell {
        Some((k, n)) if k.key_type() == KeyType::Fluids => Some((k.id().to_owned(), (*n).clamp(0, TANK_MB))),
        _ => None,
    }
}

/// What a tank should give back to the network now: all of a fluid it isn't set to, what is over its amount.
pub(crate) fn excess(tank: &Tank, want: &Option<(String, i64)>) -> i64 {
    match (tank, want) {
        ((Some(f), n), Some((w, keep))) if f == w => (n - keep).max(0),
        ((Some(_), n), _) => *n,
        _ => 0,
    }
}

/// What a tank should take from the network now.
pub(crate) fn missing(tank: &Tank, want: &Option<(String, i64)>) -> i64 {
    match (tank, want) {
        ((None, _), Some((_, n))) => *n,
        ((Some(f), have), Some((w, n))) if f == w => (n - have).max(0),
        _ => 0,
    }
}

// ---- The server

/// InterfaceLogic.updateStorage for fluids, on the interface's fields (a cable bus side's are its own run of tanks).
pub(crate) fn tick(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields) {
    let n = crate::api::hosts::interface_slots(block);
    let config = crate::parts::ghosts(&fields.nbt, n);
    let wants: Vec<Option<(String, i64)>> = config.iter().map(wanted).collect();
    let mut tanks = read_tanks_n(&fields.nbt, n);
    if wants.iter().all(Option::is_none) && tanks.iter().all(|t| t.0.is_none()) {
        return;
    }
    let scope = Scope::Grid(pos);
    let crafting = crate::machines::cards(&fields.items, n, 1, "ae2:crafting_card") > 0;
    let before = tanks.clone();
    for i in 0..n {
        let back = excess(&tanks[i], &wants[i]);
        if back > 0
            && let Some(f) = tanks[i].0.clone()
        {
            let stored = storage::insert(host, scope, None, &AeKey::fluid(&f, ""), back).clamp(0, back);
            tanks[i].1 -= stored;
            if tanks[i].1 <= 0 {
                tanks[i] = (None, 0);
            }
        }
        let need = missing(&tanks[i], &wants[i]);
        let Some((fluid, _)) = wants[i].clone() else { continue };
        if need <= 0 {
            continue;
        }
        let key = AeKey::fluid(&fluid, "");
        let got = storage::extract(host, scope, None, &key, need).clamp(0, need);
        if got > 0 {
            tanks[i] = (Some(fluid), tanks[i].1 + got);
        }
        if crafting && got < need {
            crate::craft_cards::want(host.dimension(), pos, &key, need - got, crate::craft_cards::Who::Interface);
        }
    }
    if tanks != before {
        write_tanks(&mut fields.nbt, &tanks);
    }
}

/// The interface's tanks to other mods: each takes only its configured fluid (any while it has none), up to four
/// buckets.
struct InterfaceFluids {
    inner: Box<dyn ResourceHandler<FluidResource>>,
    config: Vec<Option<String>>,
}

impl InterfaceFluids {
    fn allows(&self, host: &dyn Host, index: usize, resource: &FluidResource) -> bool {
        match self.config.get(index) {
            Some(Some(want)) => crate::parts::fluid_id(host, resource).as_deref() == Some(want.as_str()),
            _ => true,
        }
    }
}

impl ResourceHandler<FluidResource> for InterfaceFluids {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner.size(host).min(self.config.len())
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.inner.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&FluidResource>) -> u32 {
        self.inner.capacity(host, index, resource).min(TANK_MB as u32)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        index < self.config.len() && self.allows(&*host, index, resource) && self.inner.is_valid(host, index, resource)
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index >= self.config.len() || !self.allows(&*host, index, resource) {
            return Ok(0);
        }
        let room = (TANK_MB as u32).saturating_sub(self.inner.amount(host, index));
        self.inner.insert_at(host, tx, index, resource, amount.min(room)).map(|n| n.min(amount))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index >= self.config.len() {
            return Ok(0);
        }
        self.inner.extract_at(host, tx, index, resource, amount).map(|n| n.min(amount))
    }
}

/// FLUIDS for an interface block, asked before the game's (which, asked with no side, gives the tanks themselves).
pub(crate) fn interface_fluids(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    at.side?;
    let inner = at.level.capability(host, &FLUIDS, at.pos, None)?;
    let n = crate::api::hosts::interface_slots(&crate::net::block_id(&*host, at.level, at.pos));
    fluids_over(host, at.level, at.pos, Box::new(crate::bus::Slice { inner, base: 0, len: n }))
}

/// An interface's tanks over `inner` (its block's, or its side's run of a cable bus's), with its config.
pub(crate) fn fluids_over(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, inner: Box<dyn ResourceHandler<FluidResource>>) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    let nbt = crate::bus::nbt_at(&*host, level, pos)?;
    let block = crate::net::block_id(&*host, level, pos);
    if crate::parts::is_oversize(&block) {
        return Some(Box::new(crate::parts::OversizeStock::<FluidResource>::new(&*host, level, pos, &block, &nbt)));
    }
    let n = crate::api::hosts::interface_slots(&block);
    let config = crate::parts::ghosts(&nbt, n).iter().map(|c| wanted(c).map(|(f, _)| f)).collect();
    Some(Box::new(InterfaceFluids { inner, config }))
}

/// What a bucket used on a tank leaves in the player's hands: the cursor, and a stack handed over besides.
struct Bucketed {
    carried: Option<ItemStack>,
    give: Option<ItemStack>,
}

/// What a bucket does to a tank.
#[derive(Debug, PartialEq)]
enum Pour {
    /// A filled bucket's fluid goes in (FILL_ITEM's reverse).
    In(String),
    /// A bucket's worth of the tank's fluid comes out (EMPTY_ITEM).
    Out(String),
}

/// A filled bucket of `filled` empties into `tank` (which holds at most `cap`) when it is the same fluid or an empty
/// tank, with room for a bucket, and the fluid its cell is set to; an empty bucket fills from a tank holding a bucket's
/// worth. `count` is the stack held.
fn pour(tank: &Tank, cap: i64, configured: Option<&str>, filled: Option<&str>, empty: bool, count: u32) -> Option<Pour> {
    if let Some(fluid) = filled {
        let fits = match tank {
            (None, _) => true,
            (Some(f), n) => f == fluid && n + 1000 <= cap,
        };
        return (fits && count == 1 && configured.is_none_or(|c| c == fluid)).then(|| Pour::In(fluid.to_owned()));
    }
    match tank {
        (Some(f), n) if empty && *n >= 1000 => Some(Pour::Out(f.clone())),
        _ => None,
    }
}

/// `held` (a bucket) used on `tank`, which holds at most `cap`: see `pour`. None when nothing happens; the tank changes
/// only then.
fn bucket_click(host: &dyn Host, tank: &mut Tank, cap: i64, configured: Option<&str>, held: &ItemStack) -> Option<Bucketed> {
    let item = sid(held);
    let filled = bucket_fluid(item);
    match pour(tank, cap, configured, filled.as_deref(), item == "minecraft:bucket", held.count())? {
        Pour::In(fluid) => {
            let empty = new_stack(host, "minecraft:bucket", 1)?;
            *tank = (Some(fluid), tank.1 + 1000);
            Some(Bucketed { carried: Some(empty), give: None })
        }
        Pour::Out(fluid) => {
            let full = new_stack(host, &fluid_bucket(&fluid), 1)?;
            if bucket_fluid(sid(&full)).as_deref() != Some(fluid.as_str()) {
                return None;
            }
            *tank = if tank.1 == 1000 { (None, 0) } else { (Some(fluid), tank.1 - 1000) };
            if held.count() == 1 {
                Some(Bucketed { carried: Some(full), give: None })
            } else {
                Some(Bucketed { carried: with_count(held, held.count() - 1), give: Some(full) })
            }
        }
    }
}

/// The player's cursor and inventory after a bucket click that happened.
fn hand_over(host: &mut dyn ServerHost, player: u128, carried: &mut Option<ItemStack>, b: Bucketed) {
    *carried = b.carried;
    if let Some(give) = b.give {
        crate::wrench::give_or_drop(host, player, give);
    }
}

/// A button of the interface's stored row on the interface the player has open: `TANK_BUTTON | cell` (a bucket on a
/// tank of AE2's interface) or `STORAGE_CELL | cell << 3 | flags` (a cell of an interface with a stack multiplier).
/// True when the button is this module's (acted on or refused).
pub(crate) fn menu_button(host: &mut dyn ServerHost, player: u128, pos: Pos, block: &str, id: i32, fields: &mut Fields, carried: &mut Option<ItemStack>) -> bool {
    if id < 0 || crate::parts::kind(block) != Some(crate::parts::Kind::Interface) {
        return false;
    }
    let tank = id & !0xF == TANK_BUTTON;
    let stored = id & !crate::parts::STORAGE_MASK == crate::parts::STORAGE_CELL;
    if !tank && !stored {
        return false;
    }
    if tank == crate::parts::is_oversize(block) || !storage::rate_ok(player) {
        return true;
    }
    let Some((at, viewed, _)) = storage::viewer_for_button(&*host, player) else { return true };
    if at != pos || viewed != block {
        return true;
    }
    if stored {
        let cell = ((id & crate::parts::STORAGE_MASK) >> 3) as usize;
        stored_click(host, player, block, cell, id & 7, fields, carried);
        return true;
    }
    let i = (id & 0xF) as usize;
    if i >= TANKS {
        return true;
    }
    let Some(held) = carried.clone() else { return true };
    let mut tanks = read_tanks(&fields.nbt);
    let configured = wanted(&crate::parts::ghosts(&fields.nbt, TANKS)[i]).map(|(f, _)| f);
    if let Some(b) = bucket_click(&*host, &mut tanks[i], TANK_MB, configured.as_deref(), &held) {
        hand_over(host, player, carried, b);
        write_tanks(&mut fields.nbt, &tanks);
    }
    true
}

/// A click on stored cell `cell` of an interface with a stack multiplier (`flags`: bit 0 right, bit 1 shift). A held
/// stack goes in (all of it, one with the right button) where the cell is empty or holds it and its config allows; a
/// bucket fills or empties a fluid cell; an empty hand takes up to a stack (half with the right button) of an item
/// to the cursor, shift-click to the inventory.
fn stored_click(host: &mut dyn ServerHost, player: u128, block: &str, cell: usize, flags: i32, fields: &mut Fields, carried: &mut Option<ItemStack>) {
    use crate::parts::{read_stock, stock_limit, write_stock};
    let slots = crate::api::hosts::interface_slots(block);
    if cell >= slots {
        return;
    }
    let (right, shift) = (flags & 1 != 0, flags & 2 != 0);
    let mut stock = read_stock(&fields.nbt, slots);
    let configured = crate::parts::ghosts(&fields.nbt, slots)[cell].clone().map(|(k, _)| k);
    match carried.clone() {
        Some(held) => {
            if let Some(fluid) = bucket_cell(&*host, &mut stock[cell], &configured, block, &held) {
                hand_over(host, player, carried, fluid);
                write_stock(&mut fields.nbt, &stock);
                return;
            }
            let key = key_of(&*host, &held);
            let fits = stock[cell].as_ref().is_none_or(|(k, _)| *k == key) && configured.as_ref().is_none_or(|c| *c == key);
            if !fits {
                return;
            }
            let have = stock[cell].as_ref().map_or(0, |(_, n)| *n);
            let room = (stock_limit(&*host, block, &key) - have).max(0);
            let moved = room.min(if right { 1 } else { i64::from(held.count()) });
            if moved <= 0 {
                return;
            }
            stock[cell] = Some((key, have + moved));
            *carried = with_count(&held, held.count() - moved as u32);
        }
        None => {
            let Some((key, have)) = stock[cell].clone().filter(|(k, _)| k.key_type() == KeyType::Items) else { return };
            crate::parts::note_max_stack(&*host, &key);
            let most = have.min(crate::parts::max_stack_of(&key));
            let take = if right { (most + 1) / 2 } else { most };
            let Some(taken) = stack_of(&*host, &key, take as u32) else { return };
            stock[cell] = (have > take).then(|| (key, have - take));
            if shift {
                crate::wrench::give_or_drop(host, player, taken);
            } else {
                *carried = Some(taken);
            }
        }
    }
    write_stock(&mut fields.nbt, &stock);
}

/// A bucket held over a fluid cell (or an empty one) of an interface with a stack multiplier: the cell changes and
/// the hands are returned; None when `held` is not a bucket that does anything there.
fn bucket_cell(host: &dyn Host, cell: &mut crate::parts::Stock, configured: &Option<AeKey>, block: &str, held: &ItemStack) -> Option<Bucketed> {
    let item = sid(held);
    if bucket_fluid(item).is_none() && item != "minecraft:bucket" {
        return None;
    }
    let mut tank: Tank = match cell {
        Some((k, n)) if k.key_type() == KeyType::Fluids => (Some(k.id().to_owned()), *n),
        Some(_) => return None,
        None => (None, 0),
    };
    let cap = TANK_MB.saturating_mul(i64::from(crate::parts::multiplier(block)));
    let want = configured.as_ref().filter(|k| k.key_type() == KeyType::Fluids).map(|k| k.id().to_owned());
    if configured.as_ref().is_some_and(|k| k.key_type() != KeyType::Fluids) {
        return None;
    }
    let done = bucket_click(host, &mut tank, cap, want.as_deref(), held)?;
    *cell = match tank {
        (Some(f), n) if n > 0 => Some((AeKey::fluid(&f, ""), n)),
        _ => None,
    };
    Some(done)
}

/// The tank lines of an interface's screen stream (`parts::stream`): `t <cell> <mB> <fluid>`.
pub(crate) fn stream_lines(host: &dyn Host, level: LevelRef, pos: Pos) -> String {
    let tanks = if is_hosted(pos) {
        let (cell, side) = host_cell(pos);
        let Some(nbt) = host.block_entity(level, cell).and_then(|b| b.data(host)) else { return String::new() };
        let mut slice = Compound::new();
        if let Some(Tag::List(t)) = nbt.get(&java("fluids")) {
            slice.insert(java("fluids"), Tag::List(t.iter().skip(side * crate::bus::TANKS).take(TANKS).cloned().collect()));
        }
        read_tanks(&slice)
    } else {
        read_tanks(&crate::bus::nbt_at(host, level, pos).unwrap_or_default())
    };
    let mut out = String::new();
    for (i, (f, n)) in tanks.iter().enumerate() {
        if let Some(f) = f {
            out.push_str(&format!("t {i} {n} {f}\n"));
        }
    }
    out
}

// ---- The client

static CLIENT: Mutex<Vec<Option<(String, i64)>>> = Mutex::new(Vec::new());

/// An `ae2:part` message: its tank lines replace what the screen shows.
pub(crate) fn client_message(text: &str) {
    let mut tanks = vec![None; TANKS];
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("t ") else { continue };
        let mut w = rest.splitn(3, ' ');
        if let (Some(Ok(i)), Some(Ok(n)), Some(f)) = (w.next().map(str::parse::<usize>), w.next().map(str::parse::<i64>), w.next())
            && i < TANKS
        {
            tanks[i] = Some((f.to_owned(), n));
        }
    }
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = tanks;
}

pub(crate) fn client_clear() {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn client_tank(i: usize) -> Option<(String, i64)> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner()).get(i).cloned().flatten()
}

/// The stored cell under `at` (screen pixels from its corner).
pub(crate) fn tank_under(at: [f32; 2]) -> Option<usize> {
    (0..TANKS).find(|i| {
        let x = 8.0 + 18.0 * *i as f32;
        at[0] >= x && at[0] < x + 16.0 && at[1] >= 71.0 && at[1] < 87.0
    })
}

/// The tanks in the stored row, with their amounts.
pub(crate) fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    for i in 0..TANKS {
        let Some((f, n)) = client_tank(i) else { continue };
        let at = [o[0] + 8.0 + 18.0 * i as f32, o[1] + 71.0];
        if let Some(key) = host.fluid_key(&f) {
            let stack = FluidStack::new(key, 1);
            let rect = [at[0], at[1], 16.0, 16.0];
            let _ = d.draw_gui(&mut |canvas| canvas.fluid(&stack, rect));
        }
        let label = AeKey::fluid(&f, "").format_amount(n, AmountFormat::SlotLargeFont);
        let w = d.text_width(&label);
        d.text(&label, [at[0] + 17.0 - w, at[1] + 9.0], 0xFFFF_FFFF, true);
    }
}

pub(crate) fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let Some((f, n)) = tank_under(at).and_then(client_tank) else { return false };
    let key = AeKey::fluid(&f, "");
    lines.push(crate::screens::key_name(host, &key));
    lines.push(format!("§7{}", key.format_amount(n, AmountFormat::Full)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water(n: i64) -> Tank {
        (Some("minecraft:water".to_owned()), n)
    }

    #[test]
    fn tanks_keep_their_config() {
        let want = Some(("minecraft:water".to_owned(), 2000));
        assert_eq!(missing(&(None, 0), &want), 2000);
        assert_eq!(missing(&water(500), &want), 1500);
        assert_eq!(excess(&water(500), &want), 0);
        assert_eq!(excess(&water(3000), &want), 1000);
        // Another fluid goes back whole and nothing comes in until it has.
        let lava = (Some("minecraft:lava".to_owned()), 700);
        assert_eq!(excess(&lava, &want), 700);
        assert_eq!(missing(&lava, &want), 0);
        // No config: all of it back.
        assert_eq!(excess(&water(300), &None), 300);
        assert_eq!(missing(&(None, 0), &None), 0);
    }

    #[test]
    fn config_is_clamped_to_four_buckets() {
        let k = AeKey::fluid("minecraft:water", "");
        assert_eq!(wanted(&Some((k.clone(), 64_000))), Some(("minecraft:water".to_owned(), TANK_MB)));
        assert_eq!(wanted(&Some((AeKey::item("minecraft:stone", "", 0, 0), 5))), None);
    }

    #[test]
    fn saved_tanks_round_trip() {
        let mut nbt = Compound::new();
        let mut tanks = vec![(None, 0); TANKS];
        tanks[2] = water(1234);
        write_tanks(&mut nbt, &tanks);
        assert_eq!(read_tanks(&nbt), tanks);
        tanks[2] = (None, 0);
        write_tanks(&mut nbt, &tanks);
        assert!(read_tanks(&nbt).iter().all(|t| t.0.is_none()));
    }

    #[test]
    fn a_filled_bucket_pours_in_to_the_cap() {
        let water_in = |tank: &Tank, cap, configured: Option<&str>, count| pour(tank, cap, configured, Some("minecraft:water"), false, count);
        assert_eq!(water_in(&(None, 0), TANK_MB, None, 1), Some(Pour::In("minecraft:water".to_owned())));
        assert_eq!(water_in(&water(3000), TANK_MB, None, 1), Some(Pour::In("minecraft:water".to_owned())));
        // Four buckets is AE2's tank; a multiplier of 16 holds 64 of them.
        assert_eq!(water_in(&water(3500), TANK_MB, None, 1), None);
        assert_eq!(water_in(&water(63_000), TANK_MB * 16, None, 1), Some(Pour::In("minecraft:water".to_owned())));
        assert_eq!(water_in(&water(63_500), TANK_MB * 16, None, 1), None);
        // Another fluid, a stack of buckets, or a cell set to another fluid refuses.
        assert_eq!(pour(&(Some("minecraft:lava".to_owned()), 10), TANK_MB, None, Some("minecraft:water"), false, 1), None);
        assert_eq!(water_in(&(None, 0), TANK_MB, None, 2), None);
        assert_eq!(water_in(&(None, 0), TANK_MB, Some("minecraft:lava"), 1), None);
        assert!(water_in(&(None, 0), TANK_MB, Some("minecraft:water"), 1).is_some());
    }

    #[test]
    fn an_empty_bucket_takes_a_buckets_worth() {
        let take = |tank: &Tank| pour(tank, TANK_MB, None, None, true, 1);
        assert_eq!(take(&water(1000)), Some(Pour::Out("minecraft:water".to_owned())));
        assert_eq!(take(&water(999)), None);
        assert_eq!(take(&(None, 0)), None);
        // Not a bucket at all.
        assert_eq!(pour(&water(4000), TANK_MB, None, None, false, 1), None);
    }
}
