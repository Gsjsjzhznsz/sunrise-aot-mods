//! Using modular tools (07): tree and forest harvest while the axe or staff is held in use, hoe area tilling, and the
//! chestpiece's jump and fall rules. The algorithms are `logic::harvest`; this file is their world.

use super::util::*;
use crate::logic::harvest::{ForestJob, HarvestWorld, TreeJob};
use crate::logic::modules::{self as m, Host as HostKind, Kind};
use crate::logic::{Dir, Pos, Rng};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

enum Job {
    Tree(TreeJob),
    Forest(ForestJob, Rng),
}

static JOBS: Mutex<Option<HashMap<u128, (Job, usize)>>> = Mutex::new(None);

fn with_jobs<T>(f: impl FnOnce(&mut HashMap<u128, (Job, usize)>) -> T) -> T {
    let mut g = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// The world for a harvest job: one player's level, their main-hand tool paying 256 E a block.
struct World<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    player: u128,
    creative: bool,
}

impl World<'_> {
    fn block(&self, p: Pos) -> Option<BlockKey> {
        self.level.block(&*self.host, arr(p))
    }
    fn tag(&self, p: Pos, tag: &str) -> bool {
        self.block(p).is_some_and(|b| block_in_tag(&*self.host, b, tag).unwrap_or(false))
    }
}

impl HarvestWorld for World<'_> {
    fn is_log(&self, p: Pos) -> bool {
        self.tag(p, "minecraft:logs")
    }
    fn leaf(&self, p: Pos) -> Option<Option<u8>> {
        if !self.tag(p, "minecraft:leaves") {
            return None;
        }
        Some(self.level.block_property(&*self.host, arr(p), "distance").and_then(|d| d.parse().ok()))
    }
    fn is_ground(&self, p: Pos) -> bool {
        let Some(state) = self.level.block_state(&*self.host, arr(p)) else { return false };
        let id = self.block(p).and_then(|b| b.id(&*self.host).map(str::to_owned)).unwrap_or_default();
        id != "minecraft:air" && !self.host.block_states().replaceable(state).unwrap_or(true)
            && !self.tag(p, "minecraft:flowers") && !self.is_log(p) && self.leaf(p).is_none() && !id.contains("water") && !id.contains("lava")
    }
    fn is_open(&self, p: Pos) -> bool {
        let Some(state) = self.level.block_state(&*self.host, arr(p)) else { return true };
        let id = self.block(p).and_then(|b| b.id(&*self.host).map(str::to_owned)).unwrap_or_default();
        (self.host.block_states().replaceable(state).unwrap_or(true) || self.tag(p, "minecraft:flowers") || self.is_log(p)
            || self.leaf(p).is_some()) && !id.contains("water") && !id.contains("lava")
    }
    fn min_y(&self) -> i32 {
        -64
    }
    fn break_block(&mut self, p: Pos) -> bool {
        let Some(pl) = self.host.player(self.player) else { return false };
        if !self.creative {
            let slot = pl.selected_slot(&*self.host).unwrap_or(0) as i32;
            let place = ItemPlace::PlayerSlot { player: self.player, slot };
            let Some(stack) = place.owned(self.host) else { return false };
            if super::items::energy(&stack) < super::config().energy_per_block {
                return false;
            }
        }
        let ok = pl.destroy_block(self.host, arr(p), false);
        if ok && !self.creative {
            super::items::block_broken(self.host, self.player);
        }
        ok
    }
}

/// The harvest module's (range, speed) on a tool, or None.
fn harvest_values(g: &m::Grid) -> Option<(i32, usize)> {
    let mo = g.of(Kind::TreeHarvest).next()?;
    let v = m::values(mo.kind, mo.tier);
    Some((v.tree_range, v.tree_speed as usize))
}

/// Use on a block (tree mode) or in the air (forest mode): start the job and keep the item in use.
pub(crate) fn start(host: &mut dyn ServerHost, uuid: u128, hand: Hand, clicked: Option<(Pos, Dir)>) -> bool {
    let Some(player) = host.player(uuid) else { return false };
    let Some(level) = player.level(&*host) else { return false };
    let Some(stack) = main_hand(&*host, player) else { return false };
    let Some(g) = super::items::grid(&*host, &stack) else { return false };
    if !matches!(g.host, HostKind::Axe | HostKind::Staff) {
        return false;
    }
    let Some((max_range, speed)) = harvest_values(&g) else { return false };
    let leaves = super::screens::setting(&stack, "tree_leaves", 1.0) != 0.0;
    let range = (super::screens::setting(&stack, "tree_range", max_range as f64) as i32).clamp(0, max_range);
    let creative = player.is_creative(&*host).unwrap_or(false);
    let world = World { host: &mut *host, level, player: uuid, creative };
    let job = match clicked {
        Some((p, face)) => TreeJob::start(&world, p, face, leaves).map(Job::Tree),
        None => {
            let at = player.entity().position(&*world.host).unwrap_or([0.0; 3]);
            let here = Pos::new(at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32);
            ForestJob::start(&world, here, max_range.max(1), leaves).map(|mut j| {
                j.range = range as f64;
                Job::Forest(j, Rng(uuid as u64 | 1))
            })
        }
    };
    let Some(job) = job else { return false };
    with_jobs(|j| j.insert(uuid, (job, speed)));
    if let Some(l) = host.living(player.entity()) {
        let _ = l.start_using_item(host, hand);
    }
    true
}

/// While the use is held: run the job; finished jobs play the XP pickup sound at volume 0.1.
pub(crate) fn tick(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else { return };
    let Some(level) = player.level(&*host) else { return };
    let creative = player.is_creative(&*host).unwrap_or(false);
    let Some((mut job, speed)) = with_jobs(|j| j.remove(&uuid)) else { return };
    let finished = {
        let mut world = World { host: &mut *host, level, player: uuid, creative };
        match &mut job {
            Job::Tree(t) => {
                t.tick(&mut world, speed);
                t.finished()
            }
            Job::Forest(f, rng) => {
                f.tick(&mut world, speed, rng);
                f.finished()
            }
        }
    };
    if finished {
        let at = player.entity().position(&*host).unwrap_or([0.0; 3]);
        let _ = level.play_sound(host, "minecraft:entity.experience_orb.pickup", at, SoundSource::Players, 0.1, 1.0, None);
    } else {
        with_jobs(|j| j.insert(uuid, (job, speed)));
    }
}

/// Releasing use stops the job at once.
pub(crate) fn stop(uuid: u128) {
    with_jobs(|j| j.remove(&uuid));
}

// ---- Hoe tilling ----------------------------------------------------------------------------------------------------

fn tillable(id: &str) -> bool {
    matches!(id, "minecraft:grass_block" | "minecraft:dirt" | "minecraft:dirt_path" | "minecraft:coarse_dirt" | "minecraft:rooted_dirt")
}

fn till_one(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    let id = super::vault::block_id(&*host, level, p).unwrap_or_default();
    if !tillable(&id) {
        return false;
    }
    let above = super::vault::block_id(&*host, level, p + Pos::new(0, 1, 0)).unwrap_or_default();
    if above != "minecraft:air" {
        return false;
    }
    let next = if id == "minecraft:coarse_dirt" || id == "minecraft:rooted_dirt" { "minecraft:dirt" } else { "minecraft:farmland" };
    let Some(state) = host.block_state_id(next) else { return false };
    level.set_block(host, arr(p), state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).unwrap_or(false)
}

/// Hoe use on a block (07 "Hoe area tilling").
pub(crate) fn till(host: &mut dyn ServerHost, uuid: u128, clicked: Pos) -> bool {
    let Some(player) = host.player(uuid) else { return false };
    let Some(level) = player.level(&*host) else { return false };
    let Some(stack) = main_hand(&*host, player) else { return false };
    let Some(g) = super::items::grid(&*host, &stack) else { return false };
    if g.host != HostKind::Hoe && g.host != HostKind::Staff {
        return false;
    }
    let clicked_id = super::vault::block_id(&*host, level, clicked).unwrap_or_default();
    if !till_one(host, level, clicked) && clicked_id != "minecraft:farmland" {
        return false;
    }
    let creative = player.is_creative(&*host).unwrap_or(false);
    let t = (super::screens::setting(&stack, "tool_aoe", g.aoe() as f64) as i32).clamp(0, g.aoe());
    if sneaking(&*host, player) || t == 0 {
        return true;
    }
    for p in crate::logic::harvest::till_area(clicked, t) {
        let id = super::vault::block_id(&*host, level, p).unwrap_or_default();
        let below = super::vault::block_id(&*host, level, p - Pos::new(0, 1, 0)).unwrap_or_default();
        // 1. Fill holes over sturdy ground with dirt (one from the inventory; creative free).
        if (id == "minecraft:air" || id == "minecraft:short_grass") && below != "minecraft:air" {
            let paid = creative || take_dirt(host, uuid);
            if paid && let Some(dirt) = host.block_state_id("minecraft:dirt") {
                let _ = level.set_block(host, arr(p), dirt, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
        }
        // 2. Clear a dirt, grass or farmland block above when the one over it is open.
        let up = p + Pos::new(0, 1, 0);
        let up_id = super::vault::block_id(&*host, level, up).unwrap_or_default();
        let up2 = super::vault::block_id(&*host, level, up + Pos::new(0, 1, 0)).unwrap_or_default();
        if matches!(up_id.as_str(), "minecraft:dirt" | "minecraft:grass_block" | "minecraft:farmland" | "minecraft:short_grass")
            && (up2 == "minecraft:air" || up2 == "minecraft:short_grass")
        {
            let _ = level.remove_block(host, arr(up), false);
            if up_id != "minecraft:short_grass" && let Some(d) = stack_of(&*host, "minecraft:dirt", 1) {
                let at = player.entity().position(&*host).unwrap_or(centre(p));
                let _ = level.spawn_item(host, at[0], at[1], at[2], d, 0);
            }
        }
        // 3. Till.
        till_one(host, level, p);
    }
    true
}

fn take_dirt(host: &mut dyn ServerHost, uuid: u128) -> bool {
    for slot in 0..36 {
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let Some(s) = place.owned(host) else { continue };
        if id_of(&*host, &s) != "minecraft:dirt" {
            continue;
        }
        let res = ItemResource::of(&s);
        if host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) }).is_ok() {
            return true;
        }
    }
    false
}

// ---- Jump and fall (chestpiece) --------------------------------------------------------------------------------------

/// Per wearer: (J, jump setting, run jump setting, sprinting), refreshed by the chestpiece tick.
static JUMPS: Mutex<Option<HashMap<u32, (f64, f64, f64, bool, bool)>>> = Mutex::new(None);

pub(crate) fn set_jump(entity: u32, j: f64, jump: f64, run_jump: f64, sprinting: bool, sneaking: bool) {
    let mut g = JUMPS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if j > 0.0 {
        map.insert(entity, (j, jump, run_jump, sprinting, sneaking));
    } else {
        map.remove(&entity);
    }
}

fn jump_of(entity: u32) -> Option<(f64, f64, f64, bool, bool)> {
    JUMPS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&entity).copied()
}

/// On jump (not sneaking): extra upward push 0.1 * (J' + 1).
pub(crate) fn jump(entity: u32, velocity: &mut [f64; 3]) {
    let Some((j, s, rs, sprint, sneaking)) = jump_of(entity) else { return };
    if sneaking {
        return;
    }
    velocity[1] += crate::logic::items::jump_push(j, if sprint { rs } else { s });
}

/// Fall distance reduced by 2 * J.
pub(crate) fn fall(entity: u32, distance: &mut f64) {
    if let Some((j, ..)) = jump_of(entity) {
        *distance = crate::logic::items::fall_after_jump(*distance, j);
    }
}
