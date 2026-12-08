//! `ItemPickaxeInfinity` (World Breaker, hammer mode), `ItemShovelInfinity` (Planet Eater, destroyer mode),
//! `ItemAxeInfinity` (Nature's Ruin: sneak-use clearing and felling), `ToolHelper.removeBlocksInIteration` /
//! `removeBlockWithDrops`, and `LudicrousEvents`' `onPlayerMine` (bedrock), `handleExtraLuck`, `diggity` and
//! `canHarvest`.
//!
//! Every block an area break or a felling takes is broken as the player breaks it (`PlayerRef::destroy_block`),
//! so loot, fortune, statistics and protection follow the player's break, as `removedByPlayer` + `harvestBlock` did.
//! Vanilla's spawn protection, which that break doesn't ask, is asked first (`crate::protection`).
//! An area break's drops are kept while it runs (`block_drops`) and come out as Matter Clusters at the block mined.

use super::area::{self, Felling, Neighbour, Tool};
use super::{block_in, cluster, held, keys, stack_flag, toggled, view_flag, with_enchantment_at_least};
use crate::config;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) struct Pickaxe;
pub(crate) struct Shovel;
pub(crate) struct Axe;

/// `ToolHelper.hammering` / `hammerdrops`: the area break running now, and the drops it kept.
struct Hammering {
    player: u128,
    tool: Tool,
    drops: Vec<ItemStack>,
}

static HAMMERING: Mutex<Option<Hammering>> = Mutex::new(None);

/// Java's `World.setBlock(x, y, z, block)` flags (3): neighbours notified and the change sent to clients.
/// `BlockUpdateFlags::default()` is none of them, which left the clients showing the old block.
fn set_block_flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

/// `ItemAxeInfinity.blockSwappers`: fellings waiting for their level's next tick.
static FELLINGS: Mutex<Vec<(LevelRef, u128, Felling)>> = Mutex::new(Vec::new());

/// Each item: does it place a block, and its stack limit. `block_drops`' host can't ask; read once from a full
/// host (`cache_items`).
static ITEMS: Mutex<Option<HashMap<ItemKey, (bool, u32)>>> = Mutex::new(None);

pub(crate) fn cache_items(host: &dyn Host) {
    let mut items = lock(&ITEMS);
    if items.is_some() {
        return;
    }
    let map = host
        .item_keys()
        .into_iter()
        .map(|k| (k, (host.item_block(k).is_some(), host.max_stack_size(k).unwrap_or(64))))
        .collect();
    *items = Some(map);
}

/// Set while this mod breaks blocks itself, so those breaks don't start another area break or felling
/// (Java called `removedByPlayer`, not `onBlockStartBreak`).
static BUSY: Mutex<bool> = Mutex::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `CommonHooks.fireBlockBreak` asked for `player` at `pos` without breaking anything
/// (`PlayerRef::break_canceled`): the player's own break checks and every `break_block` veto (protection mods).
/// This mod's own `break_block` stays quiet meanwhile, and vanilla's spawn protection (`crate::protection`), which
/// Sunrise's ask leaves out, comes first. True when the break would be refused, or the game can't say.
pub(crate) fn break_refused(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> bool {
    break_canceled(host, player, pos) != Some(false)
}

/// [`break_refused`]'s raw answer: None when the game can't say (the player isn't here, an unloaded block, too
/// deeply nested).
pub(crate) fn break_canceled(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> Option<bool> {
    if crate::protection::protects(&*host, player, pos) {
        return Some(true);
    }
    let was = std::mem::replace(&mut *lock(&BUSY), true);
    let canceled = player.break_canceled(host, pos);
    *lock(&BUSY) = was;
    canceled
}

fn sneaking(host: &dyn Host, entity: EntityRef) -> bool {
    entity.is_shift_key_down(host).unwrap_or(false)
}

/// `onItemRightClick` of the pickaxe and shovel: sneaking toggles the mode (the pickaxe also gets Fortune X back).
fn toggle_mode(host: HostSide, event: &UseItemEvent<'_>, key: &str, fortune: bool) -> Option<InteractionResult> {
    match host {
        HostSide::Server(h) => {
            let entity = h.entity(event.player_entity_id as u32)?;
            if !sneaking(&*h, entity) {
                return None;
            }
            let mut stack = toggled(event.stack, key);
            if fortune {
                stack = with_enchantment_at_least(&stack, "minecraft:fortune", 10);
            }
            let _ = LivingRef::new(entity).set_hand_item(h, event.hand, Some(stack));
            Some(InteractionResult::Success)
        }
        HostSide::Client(h) => {
            let entity = h.entity(event.player_entity_id as u32)?;
            sneaking(&*h, entity).then_some(InteractionResult::Success)
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Pickaxe {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        toggle_mode(host, event, "hammer", true)
    }

    /// `hitEntity`: in hammer mode the victim flies (unless it is a player in full Infinity armour).
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        if !view_flag(&event.stack, "hammer") {
            return;
        }
        let Some(attacker) = host.players().acting_player() else { return };
        let Some(victim) = host.entity(event.entity) else { return };
        if let Some(l) = host.living(victim)
            && l.player(&*host).is_some()
            && super::is_infinite(&*host, l)
        {
            return;
        }
        let yaw = attacker.entity().rotation(&*host).map_or(0.0, |r| r[0]);
        let _ = victim.push(host, area::hammer_knockback(yaw));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Shovel {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        toggle_mode(host, event, "destroyer", false)
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Axe {
    /// `onItemRightClick`: sneaking clears the area around the player (`ToolHelper.materialsAxe`, three below the
    /// feet up to 23 above, 13 out), its drops as Matter Clusters.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(h) => {
                let entity = h.entity(event.player_entity_id as u32)?;
                if !sneaking(&*h, entity) {
                    return None;
                }
                let player = h.player(event.player)?;
                let pos = entity.position(&*h)?;
                let origin = area::java_int_pos(pos);
                area_break(h, player, Tool::Axe, origin, area::axe_clear_area(area::AXE_RANGE));
                Some(InteractionResult::Success)
            }
            HostSide::Client(h) => {
                let entity = h.entity(event.player_entity_id as u32)?;
                sneaking(&*h, entity).then_some(InteractionResult::Success)
            }
        }
    }
}

/// Which Infinity tool (with its mode) a held stack is.
fn tool_of(stack: &ItemStack) -> Option<(Tool, bool)> {
    let k = keys()?;
    let item = stack.item();
    if item == k.pickaxe {
        Some((Tool::Pickaxe, stack_flag(stack, "hammer")))
    } else if item == k.shovel {
        Some((Tool::Shovel, stack_flag(stack, "destroyer")))
    } else if item == k.axe {
        Some((Tool::Axe, false))
    } else {
        None
    }
}

/// `removeBlocksInIteration` around `origin`, then the kept drops as clusters at `origin`.
fn area_break(host: &mut dyn ServerHost, player: PlayerRef, tool: Tool, origin: [i32; 3], shape: area::Area) {
    let Some(k) = keys() else { return };
    let Some(level) = player.level(&*host) else { return };
    let tag = if tool == Tool::Axe { k.axe_blocks } else { k.hammer_blocks };
    let creative = player.is_creative(&*host).unwrap_or(false);
    *lock(&HAMMERING) = Some(Hammering { player: player.uuid(), tool, drops: Vec::new() });
    *lock(&BUSY) = true;
    let mut extra = Vec::new();
    for pos in shape.positions(origin) {
        if let Some(stack) = remove_block(host, player, level, pos, tag, tool, creative) {
            extra.push(stack);
        }
    }
    *lock(&BUSY) = false;
    let kept = lock(&HAMMERING).take().map(|h| h.drops).unwrap_or_default();
    let mut drops = kept;
    drops.extend(extra);
    let [x, y, z] = origin.map(f64::from);
    for c in cluster::clusters_of(&*host, k.matter_cluster, drops) {
        let _ = level.spawn_item(host, x, y, z, c, 0);
    }
}

/// `removeBlockWithDrops`: break the block at `pos` as the player when it is in `tag` and the player can harvest
/// it. Returns the item Java's `harvestBlock` gave for an unbreakable block (bedrock), which has no loot here.
fn remove_block(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    tag: TagKey<BlockKey>,
    tool: Tool,
    creative: bool,
) -> Option<ItemStack> {
    let k = keys()?;
    let state = level.block_state(&*host, pos)?;
    let block = state.block();
    if block_air(&*host, state) {
        return None;
    }
    // The axe turns grass into dirt where it passes (and goes no further with it: grass isn't wood).
    // The conversion is a block change of the player's own: it asks the same vetoes a break does.
    if tool == Tool::Axe && block == k.grass_block {
        if break_refused(host, player, pos) {
            return None;
        }
        if let Some(dirt) = host.block_state_default(k.dirt) {
            let _ = level.set_block(host, pos, dirt, set_block_flags());
        }
        return None;
    }
    if !block_in(&*host, block, tag) || !player.has_correct_tool_for_drops(host, level, pos, state).unwrap_or(false) {
        return None;
    }
    // `PlayerRef::destroy_block` breaks under spawn protection (Sunrise asks it only of the player's own dig).
    if crate::protection::protects(&*host, player, pos) {
        return None;
    }
    let unbreakable = player.destroy_progress(host, level, pos, state).is_some_and(|p| p <= 0.0);
    if !player.destroy_block(host, pos, false) || creative || !unbreakable {
        return None;
    }
    host.block_item(block).map(ItemStack::of)
}

fn block_air(host: &dyn Host, state: BlockState) -> bool {
    host.block_state_string(state).is_none_or(|s| s.ends_with("air"))
}

/// The face the player is looking at (`ToolHelper.raytraceFromEntity(world, player, true, 10)`'s `sideHit`).
fn face_looked_at(host: &dyn Host, player: PlayerRef) -> Option<[i32; 3]> {
    let hit = player.entity().pick(host, 10.0, true)?;
    if hit.miss {
        return None;
    }
    Some(match hit.face {
        BlockFace::Down => [0, -1, 0],
        BlockFace::Up => [0, 1, 0],
        BlockFace::North => [0, 0, -1],
        BlockFace::South => [0, 0, 1],
        BlockFace::West => [-1, 0, 0],
        BlockFace::East => [1, 0, 0],
        _ => return None,
    })
}

/// `onBlockStartBreak` of the three tools (`break_block`): the hammer's and destroyer's area, the axe's felling.
pub(crate) fn break_block(host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
    if event.cancelled || *lock(&BUSY) {
        return Flow::Continue;
    }
    let Some(player) = host.players().acting_player() else { return Flow::Continue };
    let Some(stack) = held(&*host, player) else { return Flow::Continue };
    let Some((tool, mode)) = tool_of(&stack) else { return Flow::Continue };
    let Some(k) = keys() else { return Flow::Continue };
    match tool {
        Tool::Pickaxe | Tool::Shovel if mode => {
            // `breakOtherBlock`: only from a block of the pickaxe's materials (both tools use that list).
            if !block_in(&*host, event.state.block(), k.hammer_blocks) || block_air(&*host, event.state) {
                return Flow::Continue;
            }
            let Some(face) = face_looked_at(&*host, player) else { return Flow::Continue };
            let range = if tool == Tool::Pickaxe { area::HAMMER_RANGE } else { area::DESTROYER_RANGE };
            area_break(host, player, tool, event.pos, area::hammer_area(range, face));
            // The area took the block itself; if it couldn't, the ordinary break goes on.
            let level = player.level(&*host);
            let gone = level.and_then(|l| l.block_state(&*host, event.pos)).is_none_or(|s| block_air(&*host, s));
            if gone { Flow::Cancel } else { Flow::Continue }
        }
        Tool::Axe => {
            let sneak = sneaking(&*host, player.entity());
            if !sneak && let Some(level) = player.level(&*host) {
                let steps = area::felling_steps(area::AXE_RANGE);
                let uuid = player.uuid();
                let mut all = lock(&FELLINGS);
                // A break during this player's felling (a held attack) joins it: one reach, one visit cap.
                let joined = all.iter_mut().any(|(l, p, f)| *l == level && *p == uuid && f.join(event.pos, steps));
                if !joined {
                    all.push((level, uuid, Felling::start(event.pos, steps)));
                }
            }
            Flow::Continue
        }
        _ => Flow::Continue,
    }
}

/// The server stopped: fellings still running belong to its levels, not to the next world's.
pub(crate) fn forget_fellings() {
    lock(&FELLINGS).clear();
}

/// `ItemAxeInfinity.EventHandler.onTickEnd`: the fellings of this level break their queued blocks in order and queue
/// those blocks' log and leaf neighbours behind them. At most [`area::FELLING_BLOCKS_PER_TICK`] blocks a tick for the
/// level; what is left carries over to the next tick.
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mine: Vec<(u128, Felling)> = {
        let mut all = lock(&FELLINGS);
        if all.is_empty() {
            return;
        }
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *all).into_iter().partition(|(l, _, _)| *l == level);
        *all = rest;
        here.into_iter().map(|(_, p, f)| (p, f)).collect()
    };
    let Some(k) = keys() else { return };
    let mut keep = Vec::new();
    let mut budget = area::FELLING_BLOCKS_PER_TICK;
    *lock(&BUSY) = true;
    for (uuid, mut felling) in mine {
        let Some(player) = host.player(uuid) else { continue };
        let creative = player.is_creative(&*host).unwrap_or(false);
        let now = felling.take(budget);
        budget -= now.len();
        for s in now {
            let air = level.block_state(&*host, s.pos).is_none_or(|st| block_air(&*host, st));
            if !s.force && air {
                continue;
            }
            if let Some(extra) = remove_block(host, player, level, s.pos, k.axe_blocks, Tool::Axe, creative) {
                let _ = level.pop_resource(host, s.pos, extra);
            }
            let tags_host: &dyn Host = &*host;
            felling.spread_from(s, |p| match level.block_state(tags_host, p) {
                Some(st) if block_in(tags_host, st.block(), k.logs) => Neighbour::Log,
                Some(st) if block_in(tags_host, st.block(), k.leaves) => Neighbour::Leaf,
                _ => Neighbour::Other,
            });
        }
        if !felling.is_done() {
            keep.push((level, uuid, felling));
        }
    }
    *lock(&BUSY) = false;
    lock(&FELLINGS).extend(keep);
}

/// `handleExtraLuck`: the pickaxe's ×4 on rock drops; during an area break, its drops kept for the clusters (the
/// destroyer throws its trash away).
pub(crate) fn block_drops(host: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let Some(k) = keys() else { return Flow::Continue };
    let Some(tool) = event.tool.as_ref() else { return Flow::Continue };
    let item = tool.item();
    if item == k.pickaxe && host.tags().block_in_tag(event.state.block(), k.rock_blocks).unwrap_or(false) {
        let items = lock(&ITEMS);
        for i in 0..event.drops.len() {
            let Some(mut d) = event.drops.get_mut(i) else { continue };
            let Some(stack) = d.stack().and_then(|s| s.project()) else { continue };
            // Not the block's own item, nor any block's (`instanceof ItemBlock`).
            let Some(&(is_block, max)) = items.as_ref().and_then(|m| m.get(&stack.item())) else { continue };
            if is_block {
                if let Some(frac) = crate::fractured::try_fracture(host, event.state.block(), &stack, max, 4) {
                    let _ = d.set_stack(frac);
                }
                continue;
            }
            let mut more = stack.clone();
            if more.set_count(area::extra_luck(stack.count(), max, 4)).is_ok() {
                let _ = d.set_stack(more);
            }
        }
    }
    let mut guard = lock(&HAMMERING);
    let Some(h) = guard.as_mut() else { return Flow::Continue };
    if event.breaker != Some(h.player) {
        return Flow::Continue;
    }
    let kept_by = match h.tool {
        Tool::Pickaxe => item == k.pickaxe,
        Tool::Shovel => item == k.shovel,
        Tool::Axe => item == k.axe,
    };
    if !kept_by {
        return Flow::Continue;
    }
    let destroyer = h.tool == Tool::Shovel;
    let mut kept = Vec::new();
    event.drops.retain(|d| {
        if let Some(stack) = d.stack().and_then(|s| s.project()) {
            let trash = destroyer && host.tags().is_in_tag(stack.item(), k.trash_items).unwrap_or(false);
            if !trash {
                kept.push(stack);
            }
            false
        } else {
            true
        }
    });
    h.drops.extend(kept);
    Flow::Continue
}

/// `diggity` and the tools' `getDigSpeed`.
pub(crate) fn break_speed(host: &dyn Host, event: &mut PlayerBreakSpeedEvent) {
    let Some(k) = keys() else { return };
    let Some(entity) = host.entity(event.player) else { return };
    // Through the living entity, not `PlayerRef`: the client, which times the break, has no `PlayerRef` for itself.
    let Some(stack) = LivingRef::new(entity).with_hand_item(host, Hand::Main, |s| s.project()).flatten() else { return };
    let Some((tool, mode)) = tool_of(&stack) else { return };
    let Some(level) = entity.level(host) else { return };
    let Some(state) = level.block_state(host, event.pos) else { return };
    let vanilla = level.block_break_speed(host, event.pos, Some(&stack)).unwrap_or(1.0);
    let effective = vanilla > 1.0;
    let leaves = block_in(host, state.block(), k.leaves);
    let java = area::tool_speed(tool, effective, mode, leaves);
    let on_ground = entity.on_ground(host).unwrap_or(true);
    let in_water = entity.eye_fluid(host).flatten().is_some_and(|f| f.contains("water"));
    let aqua = LivingRef::new(entity)
        .with_equipment(host, EquipmentSlot::Head, |s| s.project())
        .flatten()
        .is_some_and(|h| super::enchantment_level(&h, "minecraft:aqua_affinity") > 0);
    event.new_speed = area::break_speed(event.new_speed, vanilla, java, tool, on_ground, !in_water && !aqua, mode);
}

/// `canHarvest`: the destroyer harvests cobblestone, stone and netherrack.
pub(crate) fn harvest_check(host: &dyn Host, event: &mut PlayerHarvestCheckEvent) {
    let Some(k) = keys() else { return };
    let Some(entity) = host.entity(event.player) else { return };
    // Through the living entity, not `PlayerRef`: the client, which times the break, has no `PlayerRef` for itself.
    let Some(stack) = LivingRef::new(entity).with_hand_item(host, Hand::Main, |s| s.project()).flatten() else { return };
    if stack.item() != k.shovel || !stack_flag(&stack, "destroyer") {
        return;
    }
    let Some(state) = entity.level(host).and_then(|l| l.block_state(host, event.pos)) else { return };
    if block_in(host, state.block(), k.garbage_blocks) {
        event.can_harvest = true;
    }
}

/// `onPlayerMine`: with `bedrockBreaker`, a survival left click with the World Breaker on an unbreakable rock or
/// metal block breaks it (in hammer mode, the hammer's area instead) and drops its item.
pub(crate) fn left_click_block(host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
    if !config::current().bedrock_breaker {
        return Flow::Continue;
    }
    let Some(k) = keys() else { return Flow::Continue };
    let Some(player) = host.players().acting_player() else { return Flow::Continue };
    if player.is_creative(&*host).unwrap_or(false) {
        return Flow::Continue;
    }
    let Some(stack) = held(&*host, player) else { return Flow::Continue };
    if stack.item() != k.pickaxe {
        return Flow::Continue;
    }
    let Some(level) = player.level(&*host) else { return Flow::Continue };
    let (pos, state) = (event.pos, event.state);
    let unbreakable = player.destroy_progress(host, level, pos, state).is_some_and(|p| p <= 0.0);
    if !unbreakable || !block_in(&*host, state.block(), k.hammer_blocks) || block_air(&*host, state) {
        return Flow::Continue;
    }
    if stack_flag(&stack, "hammer") {
        if let Some(face) = face_looked_at(&*host, player) {
            area_break(host, player, Tool::Pickaxe, pos, area::hammer_area(area::HAMMER_RANGE, face));
        }
        return Flow::Continue;
    }
    // The bedrock comes out by a block change of this mod's own: it asks the break vetoes and spawn protection a
    // break does (the hammer's area asks them per block above).
    if break_refused(host, player, pos) {
        return Flow::Continue;
    }
    // `quantityDropped == 0` ? the pick block : `harvestBlock`; bedrock has no loot here, so its item either way.
    if let Some(item) = host.block_item(state.block()) {
        drop_item(host, level, pos, ItemStack::of(item));
    }
    if let Some(air) = host.block_state_id("minecraft:air") {
        let _ = level.set_block(host, pos, air, set_block_flags());
    }
    let _ = level.block_break_effect(host, pos, state);
    Flow::Continue
}

/// `LudicrousEvents.dropItem`: at a random point inside the block, pickup after 10 ticks.
fn drop_item(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], stack: ItemStack) {
    let f = 0.7_f32;
    let d = level
        .with_random(&mut *host, |rng| [0; 3].map(|_| f64::from(rng.next_float() * f) + f64::from(1.0 - f) * 0.5))
        .unwrap_or([0.5; 3]);
    let _ = level.spawn_item(host, f64::from(pos[0]) + d[0], f64::from(pos[1]) + d[1], f64::from(pos[2]) + d[2], stack, 10);
}
