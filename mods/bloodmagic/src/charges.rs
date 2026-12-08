//! The explosive charges (BlockShapedExplosive, BlockRectangularShapedExplosive, BlockDeforesterCharge,
//! BlockVeinMineCharge, BlockFungalCharge and their TileShapedExplosive / TileDeforesterCharge / TileVeinMineCharge /
//! TileFungalCharge).
//!
//! A charge sits on the face it was placed against (`attached`) and blows into the block behind it. Its fuse: a
//! flint-and-steel click and flames at 20 ticks, the TNT hiss at 30, smoke from then on, and at 100 the blast. A
//! shaped charge clears a (2r+1)x(2r+1) square, `depth` blocks deep (r 2, depth 5; augmented r 3, depth 7; deep r 2,
//! depth 20). The deforester first maps the tree it sits on (logs and leaves touching, up to 128 logs, 512 for the
//! strong one), the vein-miner the vein (the same block, diagonals too, up to 128 or 512 blocks) and the fungal charge
//! the giant mushroom (stems and caps): the fuse starts once nothing new turns up. Every block cleared drops what a
//! diamond pickaxe would, merged into stacks of up to 16 where they fell; unbreakable blocks stay. Broken by hand, a
//! charge drops itself.
//!
//! Differences: a charge forged with anointments (the Hellfire Forge's anointed charges) isn't made here, so a charge
//! carries none; block protection (BlockProtectionHelper) isn't asked; a charge doesn't fall off when its support
//! goes.

use crate::util::*;
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;

const DIR_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const DIR_STEP: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Charge {
    /// Radius and depth.
    Shaped(i32, i32),
    /// The most logs.
    Deforester(i32),
    /// The most blocks.
    VeinMine(i32),
    /// The most blocks.
    Fungal(i32),
}

pub const CHARGES: [(&str, Charge); 9] = [
    ("bloodmagic:shaped_charge", Charge::Shaped(2, 5)),
    ("bloodmagic:aug_shaped_charge", Charge::Shaped(3, 7)),
    ("bloodmagic:shaped_charge_deep", Charge::Shaped(2, 20)),
    ("bloodmagic:deforester_charge", Charge::Deforester(128)),
    ("bloodmagic:deforester_charge_2", Charge::Deforester(512)),
    ("bloodmagic:veinmine_charge", Charge::VeinMine(128)),
    ("bloodmagic:veinmine_charge_2", Charge::VeinMine(512)),
    ("bloodmagic:fungal_charge", Charge::Fungal(128)),
    ("bloodmagic:fungal_charge_2", Charge::Fungal(512)),
];

pub fn charge_of(id: &str) -> Option<Charge> {
    CHARGES.iter().find(|(c, _)| *c == id).map(|(_, k)| *k)
}

/// getStateForPlacement: attached to the clicked face (getNearestLookingDirections' first, opposite).
pub fn placement_state(host: &dyn LevelHost, id: &str, face: Direction) -> Option<BlockState> {
    let name = match face {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    };
    host.block_state_id(&format!("{id}[attached={name}]"))
}

static MUSHROOM_TAGS: std::sync::OnceLock<[TagKey<BlockKey>; 2]> = std::sync::OnceLock::new();

pub fn register_tags(r: &mut dyn Registrar) {
    let _ = MUSHROOM_TAGS.set([
        r.tag_key("bloodmagic:mushroom_hyphae").typed::<BlockKey>(),
        r.tag_key("bloodmagic:mushroom_stem").typed::<BlockKey>(),
    ]);
}

fn in_tag(host: &dyn Host, state: BlockState, tag: TagKey<BlockKey>) -> bool {
    state.is_in_tag(host.tags(), tag) == Some(true)
}

fn unbreakable(host: &dyn Host, state: BlockState) -> bool {
    host.block_states().destroy_speed(state).is_some_and(|s| s < 0.0)
}

fn is_air(host: &dyn Host, state: BlockState) -> bool {
    host.block_states().is_air(state).unwrap_or(true)
}

/// Whether `state` belongs to the structure the charge maps, given the block it sits on.
fn part_of(host: &dyn Host, kind: Charge, origin: BlockState, state: BlockState) -> (bool, bool) {
    match kind {
        // (belongs, counts toward the limit): logs count, leaves don't.
        Charge::Deforester(_) => {
            let Some(keys) = crate::keys() else { return (false, false) };
            if in_tag(host, state, keys.logs) {
                (true, true)
            } else {
                (in_tag(host, state, keys.leaves), false)
            }
        }
        Charge::VeinMine(_) => {
            let same = state.block() == origin.block();
            (same, same)
        }
        Charge::Fungal(_) => {
            let ok = MUSHROOM_TAGS.get().is_some_and(|t| t.iter().any(|&k| in_tag(host, state, k)));
            (ok, ok)
        }
        Charge::Shaped(..) => (false, false),
    }
}

fn start_ok(host: &dyn Host, kind: Charge, state: BlockState) -> bool {
    match kind {
        Charge::Deforester(_) => {
            let Some(keys) = crate::keys() else { return false };
            in_tag(host, state, keys.logs) || in_tag(host, state, keys.leaves)
        }
        Charge::VeinMine(_) => !unbreakable(host, state),
        Charge::Fungal(_) => part_of(host, kind, state, state).0,
        Charge::Shaped(..) => true,
    }
}

const DIAGONALS: [Pos; 12] = [
    [0, 1, 1],
    [0, 1, -1],
    [0, -1, 1],
    [0, -1, -1],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
];


/// The mapped blocks as x, y, z, checked (0/1).
fn checked_list(nbt: &Compound) -> Vec<(Pos, bool)> {
    match nbt.get(&java("bmParts")) {
        Some(Tag::IntArray(v)) => v.as_chunks::<4>().0.iter().map(|c| ([c[0], c[1], c[2]], c[3] != 0)).collect(),
        _ => Vec::new(),
    }
}

fn store_parts(nbt: &mut Compound, parts: &[(Pos, bool)]) {
    let flat: Vec<i32> = parts.iter().flat_map(|(p, c)| [p[0], p[1], p[2], i32::from(*c)]).collect();
    nbt.insert(java("bmParts"), Tag::IntArray(flat));
}

/// One tick of mapping (the Java onUpdate's analysis pass): true when something new turned up.
fn map_step(host: &dyn Host, level: LevelRef, kind: Charge, origin: BlockState, parts: &mut Vec<(Pos, bool)>, counted: &mut i32) -> bool {
    let limit = match kind {
        Charge::Deforester(n) | Charge::VeinMine(n) | Charge::Fungal(n) => n,
        Charge::Shaped(..) => return false,
    };
    let diagonals = !matches!(kind, Charge::Deforester(_));
    let mut found = false;
    let mut new: Vec<(Pos, bool)> = Vec::new();
    let known = |p: Pos, parts: &[(Pos, bool)], new: &[(Pos, bool)]| parts.iter().chain(new.iter()).any(|(q, _)| *q == p);
    let mut i = 0;
    while i < parts.len() {
        if parts[i].1 {
            i += 1;
            continue;
        }
        let current = parts[i].0;
        let steps: Vec<Pos> = DIR_STEP.iter().copied().chain(if diagonals { DIAGONALS.to_vec() } else { Vec::new() }).collect();
        for step in steps {
            let check = offset(current, step);
            if known(check, parts, &new) || *counted >= limit {
                continue;
            }
            let Some(state) = level.block_state(host, check) else { continue };
            let (belongs, counts) = part_of(host, kind, origin, state);
            if belongs {
                if counts {
                    *counted += 1;
                }
                new.push((check, false));
                found = true;
            }
        }
        parts[i].1 = true;
        if *counted >= limit {
            break;
        }
        i += 1;
    }
    parts.extend(new);
    found
}

/// handleExplosionDrops: a drop merged into an earlier one of its kind (up to 16), else kept where it fell.
fn gather(drops: &mut Vec<(ItemStack, Pos)>, stack: ItemStack, at: Pos) {
    let mut stack = stack;
    for (have, _) in drops.iter_mut() {
        if have.item() == stack.item() && have.components() == stack.components() && have.count() < 16 {
            let n = (16 - have.count()).min(stack.count());
            let _ = have.set_count(have.count() + n);
            if stack.count() == n {
                return;
            }
            let _ = stack.set_count(stack.count() - n);
        }
    }
    drops.push((stack, at));
}

fn harvesting_tool(host: &dyn Host) -> Option<ItemStack> {
    ItemStack::new(item_key(host, "minecraft:diamond_pickaxe")?, 1)
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, id: &str, volume: f32, pitch: f32) {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let _ = level.play_sound(host, id, at, SoundSource::Blocks, volume, pitch, None);
}

fn particles(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], key: Option<ParticleKey>, count: i32, spread: [f64; 3]) {
    if let Some(key) = key {
        level.send_particles(host, &ParticleOptions::simple(key), None, at, spread, 0.0, count);
    }
}

/// The charge's tick on the server.
pub fn server_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut ModBlockEntityFields) {
    let Some(id) = block_id(&*host, level, pos) else { return };
    let Some(kind) = charge_of(&id) else { return };
    let Some(attached) = level.block_property(&*host, pos, "attached").and_then(|a| DIR_NAMES.iter().position(|&n| n == a)) else { return };
    // explosiveDirection = ATTACHED.getOpposite().
    let toward = attached ^ 1;
    let front = offset(pos, DIR_STEP[toward]);
    let mut counter = get_d(&fields.nbt, "internalCounter");
    if !matches!(kind, Charge::Shaped(..)) {
        let Some(origin) = level.block_state(&*host, front) else { return };
        if !start_ok(&*host, kind, origin) {
            return;
        }
        let mut parts = checked_list(&fields.nbt);
        let mut counted = get_i(&fields.nbt, "bmCounted");
        if parts.is_empty() {
            parts.push((front, false));
            counter = 0.0;
            counted = 1;
        }
        let found = map_step(&*host, level, kind, origin, &mut parts, &mut counted);
        store_parts(&mut fields.nbt, &parts);
        set_i(&mut fields.nbt, "bmCounted", counted);
        if found {
            set_d(&mut fields.nbt, "internalCounter", counter);
            return;
        }
    }
    counter += 1.0;
    set_d(&mut fields.nbt, "internalCounter", counter);
    let keys = crate::keys();
    let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    if counter == 20.0 {
        sound(host, level, pos, "minecraft:item.flintandsteel.use", 1.0, next_float() * 0.4 + 0.8);
        particles(host, level, centre, keys.map(|k| k.flame), 5, [0.02, 0.03, 0.02]);
    }
    if counter == 30.0 {
        sound(host, level, pos, "minecraft:entity.tnt.primed", 1.0, 1.0);
    }
    if counter < 30.0 {
        return;
    }
    if next_double() < 0.3 {
        particles(host, level, centre, keys.map(|k| k.smoke), 1, [0.0, 0.0, 0.0]);
    }
    if counter != 100.0 {
        return;
    }
    sound(host, level, pos, "minecraft:entity.generic.explode", 4.0, (1.0 + (next_float() - next_float()) * 0.2) * 0.7);
    let targets: Vec<Pos> = match kind {
        Charge::Shaped(radius, depth) => {
            let step = DIR_STEP[toward];
            let blast = [
                centre[0] + f64::from(step[0]) * f64::from(depth) / 2.0,
                centre[1] + f64::from(step[1]) * f64::from(depth) / 2.0,
                centre[2] + f64::from(step[2]) * f64::from(depth) / 2.0,
            ];
            particles(host, level, blast, keys.map(|k| k.explosion), depth * (radius + 1), [1.0, 1.0, 1.0]);
            // The square across the blast: UP/DOWN sweep north and east, EAST/WEST north and up, NORTH/SOUTH east and up.
            let (a, b) = match toward {
                0 | 1 => (DIR_STEP[2], DIR_STEP[5]),
                4 | 5 => (DIR_STEP[2], DIR_STEP[1]),
                _ => (DIR_STEP[5], DIR_STEP[1]),
            };
            let mut list = Vec::new();
            for i in 1..=depth {
                for j in -radius..=radius {
                    for k in -radius..=radius {
                        let p = [
                            pos[0] + step[0] * i + a[0] * j + b[0] * k,
                            pos[1] + step[1] * i + a[1] * j + b[1] * k,
                            pos[2] + step[2] * i + a[2] * j + b[2] * k,
                        ];
                        list.push(p);
                    }
                }
            }
            list
        }
        _ => {
            let step = DIR_STEP[toward];
            let at = [centre[0] + f64::from(step[0]), centre[1] + f64::from(step[1]), centre[2] + f64::from(step[2])];
            particles(host, level, at, keys.map(|k| k.explosion), 10, [1.0, 1.0, 1.0]);
            checked_list(&fields.nbt).into_iter().map(|(p, _)| p).collect()
        }
    };
    let tool = harvesting_tool(&*host);
    let mut drops: Vec<(ItemStack, Pos)> = Vec::new();
    let air = host.block_state_id("minecraft:air");
    for p in targets {
        let Some(state) = level.block_state(&*host, p) else { continue };
        if is_air(&*host, state) || unbreakable(&*host, state) {
            continue;
        }
        if let Ok(Some(list)) = level.block_drops(host, p, tool.as_ref(), None) {
            for d in list {
                gather(&mut drops, d, p);
            }
        }
        if let Some(air) = air {
            let _ = level.set_block(host, p, air, BlockUpdateFlags::from_bits_retain(3));
        }
    }
    for (stack, at) in drops {
        let _ = level.pop_resource(host, at, stack);
    }
    if let Some(air) = air {
        let _ = level.set_block(host, pos, air, BlockUpdateFlags::from_bits_retain(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_and_their_sizes() {
        assert_eq!(charge_of("bloodmagic:aug_shaped_charge"), Some(Charge::Shaped(3, 7)));
        assert_eq!(charge_of("bloodmagic:veinmine_charge_2"), Some(Charge::VeinMine(512)));
        assert_eq!(charge_of("minecraft:tnt"), None);
    }

    #[test]
    fn parts_round_trip() {
        let mut nbt = Compound::new();
        let parts = vec![([1, 2, 3], true), ([-4, 5, -6], false)];
        store_parts(&mut nbt, &parts);
        assert_eq!(checked_list(&nbt), parts);
    }
}
