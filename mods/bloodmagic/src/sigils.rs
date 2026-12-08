//! The sigils: ItemSigilDivination (simple, and the Seer's), ItemSigilWater, ItemSigilLava, ItemSigilVoid
//! (ItemSigilFluidBase), ItemSigilAir, and the toggled ones (ItemSigilToggleable): Green Grove, Haste
//! (ItemSigilFastMiner), Magnetism and Frost. Each is bound on first use (`orbs::on_right_click`) and pays its
//! LP from the bound network with SoulNetwork.syphonAndDamage: what the network can't pay, the user's health does.

use crate::altar_block;
use crate::network::{Ticket, with_networks};
use crate::orbs::{self, Binding};
use crate::util::*;
use mod_api::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sigil {
    Divination,
    Water,
    Lava,
    Void,
    GreenGrove,
    Seer,
    FastMiner,
    Magnetism,
    Frost,
    Air,
    Teleposition,
    BloodLight,
    Suppression,
}

/// The sigils, their ids and LP costs (ConfigManager's defaults: water 100, lava 1000, void 50, green_grove 150
/// every 5 seconds while active).
/// Milestone 3 adds the Seer's (0), fast_miner 100, magnetism 50 and frost 100 (every 5 seconds while active) and
/// air 50 a use.
pub const SIGILS: [(&str, Sigil, i32); 13] = [
    ("bloodmagic:divinationsigil", Sigil::Divination, 0),
    ("bloodmagic:watersigil", Sigil::Water, 100),
    ("bloodmagic:lavasigil", Sigil::Lava, 1000),
    ("bloodmagic:voidsigil", Sigil::Void, 50),
    ("bloodmagic:growthsigil", Sigil::GreenGrove, 150),
    ("bloodmagic:seersigil", Sigil::Seer, 0),
    ("bloodmagic:miningsigil", Sigil::FastMiner, 100),
    ("bloodmagic:sigilofmagnetism", Sigil::Magnetism, 50),
    ("bloodmagic:icesigil", Sigil::Frost, 100),
    ("bloodmagic:airsigil", Sigil::Air, 50),
    // ItemSigilTeleposition: sigilTelepositionCost 1000 a use (src/teleposer.rs).
    ("bloodmagic:telepositionsigil", Sigil::Teleposition, 1000),
    // ItemSigilBloodLight: sigilBloodLightCost 10 a light (src/bloodlight.rs).
    ("bloodmagic:bloodlightsigil", Sigil::BloodLight, 10),
    // ItemSigilSuppression: 400 LP upkeep.
    ("bloodmagic:sigilofsuppression", Sigil::Suppression, 400),
];

/// ItemSigilToggleable: the sigils sneak-use turns on and off, which act while on.
pub fn toggleable(s: Sigil) -> bool {
    matches!(s, Sigil::GreenGrove | Sigil::FastMiner | Sigil::Magnetism | Sigil::Frost | Sigil::Suppression)
}

pub fn sigil(id: &str) -> Option<(Sigil, i32)> {
    SIGILS.iter().find(|(i, _, _)| *i == id).map(|(_, s, c)| (*s, *c))
}

/// ItemSigilBase's tooltip root, `tooltip.bloodmagic.sigil.<name>.`.
fn tooltip_base(s: Sigil) -> &'static str {
    match s {
        Sigil::Divination => "tooltip.bloodmagic.sigil.divination.",
        Sigil::Water => "tooltip.bloodmagic.sigil.water.",
        Sigil::Lava => "tooltip.bloodmagic.sigil.lava.",
        Sigil::Void => "tooltip.bloodmagic.sigil.void.",
        Sigil::GreenGrove => "tooltip.bloodmagic.sigil.green_grove.",
        Sigil::Seer => "tooltip.bloodmagic.sigil.seer.",
        Sigil::FastMiner => "tooltip.bloodmagic.sigil.fast_miner.",
        Sigil::Magnetism => "tooltip.bloodmagic.sigil.magnetism.",
        Sigil::Frost => "tooltip.bloodmagic.sigil.frost.",
        Sigil::Air => "tooltip.bloodmagic.sigil.air.",
        Sigil::Teleposition => "tooltip.bloodmagic.sigil.teleposition.",
        Sigil::BloodLight => "tooltip.bloodmagic.sigil.bloodlight.",
        Sigil::Suppression => "tooltip.bloodmagic.sigil.suppression.",
    }
}

/// `unusable` in the stack's tag (ItemSigil.isUnusable).
fn unusable(stack: &ItemStack) -> bool {
    get_b(&custom_data(stack), "unusable")
}

/// ItemSigilToggleable.getActivated: `activated` in the stack's tag.
pub fn activated(stack: &ItemStack) -> bool {
    get_b(&custom_data(stack), "activated")
}

/// syphonAndDamage from the network `owner`, the user paying with health what it can't.
fn syphon_and_damage(host: &mut dyn ServerHost, player: PlayerRef, owner: u128, ticket: Ticket) -> bool {
    let (ok, hits) = with_networks(|n| n.get(owner).syphon_and_damage(ticket));
    orbs::hurt_player(host, player, hits);
    ok
}

/// What `Item.getPlayerPOVHitResult` finds: the block the player looks at within their reach (their
/// `block_interaction_range`), by outline, with fluids or not.
pub(crate) fn pov_hit(host: &dyn Host, player: PlayerRef, fluids: ClipFluid) -> Option<ClipHit> {
    let entity = player.entity();
    let level = player.level(host)?;
    let eye = entity.eye_position(host)?;
    let [yaw, pitch] = entity.rotation(host)?;
    let reach = LivingRef::new(entity).attribute_value(host, "minecraft:block_interaction_range").unwrap_or(4.5);
    // Entity.calculateViewVector, in floats as Mth does.
    let f = pitch * (std::f32::consts::PI / 180.0);
    let g = -yaw * (std::f32::consts::PI / 180.0);
    let (h, i) = (g.cos(), g.sin());
    let (j, k) = (f.cos(), f.sin());
    let view = [f64::from(i * j), f64::from(-k), f64::from(h * j)];
    let to = [eye[0] + view[0] * reach, eye[1] + view[1] * reach, eye[2] + view[2] * reach];
    // Player.pick: the player's own collision context.
    match level.clip(host, eye, to, ClipBlock::Outline, fluids, CollisionContext::Entity(entity)).ok()? {
        ClipOutcome::Hit(hit) => Some(hit),
        _ => None,
    }
}

/// Level.mayInteract: inside the world border (the server's spawn protection is not readable here).
fn may_interact(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    match level.world_border(host) {
        Some([min_x, min_z, max_x, max_z]) => {
            let (x, z) = (f64::from(pos[0]), f64::from(pos[2]));
            x >= min_x && x + 1.0 <= max_x && z >= min_z && z + 1.0 <= max_z
        }
        None => true,
    }
}

/// ItemSigil.use for the sigils, on the server. `None` is the item's own (nothing).
pub fn use_sigil(host: &mut dyn ServerHost, player: u128, hand: Hand, kind: Sigil, cost: i32) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if p.is_fake(host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let stack = orbs::held(host, player, hand)?;
    match kind {
        Sigil::Divination | Sigil::Seer => {
            divination_of(host, p, &stack, kind);
            None
        }
        Sigil::Air => air_sigil(host, p, &stack, cost),
        Sigil::Teleposition => crate::teleposer::sigil_use(host, player, hand, cost),
        Sigil::BloodLight => crate::bloodlight::sigil_use(host, player, hand, cost),
        Sigil::Water | Sigil::Lava => fluid_sigil(host, p, &stack, kind == Sigil::Water, cost),
        Sigil::Void => void_sigil(host, p, &stack, cost),
        Sigil::GreenGrove | Sigil::FastMiner | Sigil::Magnetism | Sigil::Frost | Sigil::Suppression => {
            // ItemSigilToggleable.use: sneaking toggles it.
            if !unusable(&stack) && orbs_sneaking(host, p) {
                let on = !activated(&stack);
                orbs::edit_held_tag(host, player, hand, |tag| set_b(tag, "activated", on));
            }
            None
        }
    }
}

fn orbs_sneaking(host: &dyn Host, p: PlayerRef) -> bool {
    p.entity().is_shift_key_down(host).unwrap_or(false)
}

/// ItemSigilDivination.use (the simple sigil), on the server: the altar looked at, or the bound network's LP.
pub fn divination(host: &mut dyn ServerHost, p: PlayerRef, stack: &ItemStack) {
    divination_of(host, p, stack, Sigil::Divination);
}

/// ItemSigilDivination.use, simple or the Seer's (the same lines under its own keys): the Blood Altar looked at, an
/// Incense Altar looked at (its tranquility and bonus, after a recheck), or the bound network's LP.
fn divination_of(host: &mut dyn ServerHost, p: PlayerRef, stack: &ItemStack, kind: Sigil) {
    if orbs_sneaking(host, p) {
        return;
    }
    let base = tooltip_base(kind);
    let player = p.entity().uuid(host).unwrap_or(0);
    let hit = pov_hit(host, p, ClipFluid::None);
    if let Some(hit) = hit
        && let Some(level) = p.level(host)
        && let Some(altar) = altar_block::read_altar(host, level, hit.block)
    {
        // The tier, blood and capacity it had, then checkTier.
        let lines = [
            Text::translate(format!("{base}currentAltarTier"), vec![Text::literal(roman(altar.tier.to_int()))]),
            Text::translate(format!("{base}currentEssence"), vec![Text::literal(altar.fluid.to_string())]),
            Text::translate(format!("{base}currentAltarCapacity"), vec![Text::literal(altar.capacity.to_string())]),
        ];
        altar_block::check_tier_at(host, level, hit.block);
        send_no_spam(host, p, &lines);
        return;
    }
    if let Some(hit) = hit
        && let Some(level) = p.level(host)
        && let Some((tranquility, bonus)) = crate::incense::recheck_at(host, level, hit.block)
    {
        // (int) ((100D * (int) (100 * tranquility)) / 100d) and (int) (100 * incenseAddition).
        let shown = ((100.0 * f64::from((100.0 * tranquility) as i32)) / 100.0) as i32;
        let lines = [
            Text::translate(format!("{base}currentTranquility"), vec![Text::literal(shown.to_string())]),
            Text::translate(format!("{base}currentBonus"), vec![Text::literal(((100.0 * bonus) as i32).to_string())]),
        ];
        send_no_spam(host, p, &lines);
        return;
    }
    let Some(binding) = Binding::of(stack) else { return };
    let essence = with_networks(|n| n.essence(binding.owner));
    let mut lines = Vec::new();
    if binding.owner != player {
        lines.push(Text::translate(format!("{base}otherNetwork"), vec![Text::literal(binding.name.clone())]));
    }
    lines.push(Text::translate(format!("{base}currentEssence"), vec![Text::literal(essence.to_string())]));
    send_no_spam(host, p, &lines);
}

/// ChatUtil.sendNoSpam: the lines in chat (Java also deletes its previous lines; see the README).
fn send_no_spam(host: &mut dyn ServerHost, p: PlayerRef, lines: &[Text]) {
    for line in lines {
        let _ = p.tell(host, line.clone());
    }
}

/// The block entity's fluid handler at `pos` from `side` (FluidUtil.getFluidHandler: block entities only).
fn fluid_handler(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Option<Direction>) -> bool {
    host.block_entity(level, pos).is_some() && level.capability(host, &FLUIDS, pos, side).is_some()
}

/// tryInsertSigilFluid: 10 buckets of the sigil's fluid into the handler; `simulate` or not. True if any went in.
fn insert_fluid(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Option<Direction>, water: bool, simulate: bool) -> bool {
    let fluid = if water { "minecraft:water" } else { "minecraft:lava" };
    let Some(key) = host.fluid_key(fluid) else { return false };
    let resource = FluidResource::of(&FluidStack::new(key, 1000));
    let moved = host.transaction(|host, tx| {
        let Some(handler) = level.capability(host, &FLUIDS, pos, side) else { return Err(0u32) };
        let n = handler.insert(host, tx, &resource, 10_000).unwrap_or(0);
        // A simulation aborts what it moved.
        if simulate || n == 0 { Err(n) } else { Ok(n) }
    });
    match moved {
        Ok(n) => n > 0,
        Err(TransactionError::Aborted(n)) => simulate && n > 0,
        Err(_) => false,
    }
}

/// ItemSigilWater.use / ItemSigilLava.use, on the server.
fn fluid_sigil(host: &mut dyn ServerHost, p: PlayerRef, stack: &ItemStack, water: bool, cost: i32) -> Option<InteractionResult> {
    if unusable(stack) {
        return None;
    }
    let Some(hit) = pov_hit(host, p, ClipFluid::None) else { return Some(InteractionResult::Fail) };
    let level = p.level(host)?;
    let player = p.entity().uuid(host)?;
    let pos = hit.block;
    let side = hit.face;
    let pos1 = relative(pos, side);
    if !(may_interact(host, level, pos) && p.may_use_item_at(host, pos1, side, stack).unwrap_or(false)) {
        return None;
    }
    let owner = Binding::of(stack).map_or(player, |b| b.owner);
    let t0 = orbs::item_ticket(&*host, stack.item(), player, cost);
    let ticket = || t0.clone();
    let direction = face_dir(side);
    let destination = fluid_handler(host, level, pos, None);
    if destination && insert_fluid(host, level, pos, None, water, true) {
        let t = ticket();
        if syphon_and_damage(host, p, owner, t) && insert_fluid(host, level, pos, None, water, false) {
            return Some(InteractionResult::Success);
        }
    }
    let destination_side = fluid_handler(host, level, pos, Some(direction));
    if destination_side && insert_fluid(host, level, pos, Some(direction), water, true) {
        let t = ticket();
        if syphon_and_damage(host, p, owner, t) && insert_fluid(host, level, pos, Some(direction), water, false) {
            return Some(InteractionResult::Success);
        }
    }
    if water && (waterlog(host, p, owner, stack, level, pos) || waterlog(host, p, owner, stack, level, pos1)) {
        return Some(InteractionResult::Success);
    }
    if !destination && !destination_side && place_fluid(host, level, pos1, water) {
        let t = ticket();
        if syphon_and_damage(host, p, owner, t) {
            return Some(InteractionResult::Success);
        }
    }
    None
}

/// ItemSigilWater.tryWaterlogBlock: a SimpleWaterloggedBlock that isn't waterlogged yet takes the water, then pays.
fn waterlog(host: &mut dyn ServerHost, p: PlayerRef, owner: u128, stack: &ItemStack, level: LevelRef, pos: Pos) -> bool {
    let Some(state) = level.block_state(&*host, pos) else { return false };
    let Some(text) = host.block_state_string(state) else { return false };
    if !text.contains("waterlogged=false") {
        return false;
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if !matches!(level.set_block_property(host, pos, "waterlogged", "true", flags), Ok(true)) {
        return false;
    }
    let player = p.entity().uuid(host).unwrap_or(0);
    let t = orbs::item_ticket(&*host, stack.item(), player, crate::sigils::cost(Sigil::Water));
    // (`world.scheduleTick(blockPos, Fluids.WATER, ...)`: the game's own waterlogged write schedules the water's tick.)
    syphon_and_damage(host, p, owner, t)
}

pub fn cost(s: Sigil) -> i32 {
    SIGILS.iter().find(|(_, k, _)| *k == s).map_or(0, |(_, _, c)| *c)
}

/// ItemSigilFluidBase.tryPlaceSigilFluid: the fluid's source block where there is air or a replaceable block; in
/// a dimension where water boils away, the hiss instead (FluidType.onVaporize).
fn place_fluid(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, water: bool) -> bool {
    let Some(state) = level.block_state(&*host, pos) else { return false };
    let states = host.block_states();
    let air = states.is_air(state).unwrap_or(false);
    if !air && !states.replaceable(state).unwrap_or(false) {
        return false;
    }
    let evaporates = level.dimension_type(&*host).is_some_and(|d| d.water_evaporates);
    if water && evaporates {
        let Some(key) = host.fluid_key("minecraft:water") else { return false };
        return host
            .transaction(|host, tx| match level.place_fluid(host, pos, key, None, false, tx) {
                Ok(true) => Ok(()),
                _ => Err(()),
            })
            .is_ok();
    }
    let Some(source) = host.block_state_id(if water { "minecraft:water" } else { "minecraft:lava" }) else { return false };
    // BlockWrapper.fill: world.setBlock(pos, state, 11).
    let flags = BlockUpdateFlags::from_bits_retain(11);
    matches!(level.set_block(host, pos, source, flags), Ok(true))
}

/// ItemSigilVoid.use, on the server: the fluid source looked at is taken (BucketPickup.pickupBlock).
fn void_sigil(host: &mut dyn ServerHost, p: PlayerRef, stack: &ItemStack, cost: i32) -> Option<InteractionResult> {
    if unusable(stack) {
        return None;
    }
    let Some(hit) = pov_hit(host, p, ClipFluid::SourceOnly) else { return Some(InteractionResult::Fail) };
    let level = p.level(host)?;
    let player = p.entity().uuid(host)?;
    let pos = hit.block;
    if !(may_interact(host, level, pos) && p.may_use_item_at(host, pos, hit.face, stack).unwrap_or(false)) {
        return None;
    }
    let state = level.block_state(&*host, pos)?;
    let id = host.block_state_string(state)?;
    let fluid = state.fluid_state(&host.block_states()).is_some_and(|f| !f.is_empty());
    let powder_snow = id == "minecraft:powder_snow";
    // BucketPickup: a fluid's block, a waterlogged block, a bubble column, powder snow.
    if !(fluid || powder_snow) {
        return None;
    }
    let owner = Binding::of(stack).map_or(player, |b| b.owner);
    let t = orbs::item_ticket(&*host, stack.item(), player, cost);
    if !syphon_and_damage(host, p, owner, t) {
        return None;
    }
    if powder_snow {
        let air = host.block_state_id("minecraft:air")?;
        let flags = BlockUpdateFlags::from_bits_retain(11);
        let _ = level.set_block(host, pos, air, flags);
    } else {
        let _ = host.transaction(|host, tx| match level.pickup_fluid(host, pos, None, tx) {
            Ok(Some(_)) => Ok(()),
            _ => Err(()),
        });
    }
    Some(InteractionResult::Success)
}

/// ItemSigilToggleable.useOn with ItemSigilGreenGrove.onSigilUse: bone meal on the block clicked, paid from the
/// user's own network first.
pub fn green_grove_use_on(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let stack = orbs::held(host, player, hand)?;
    if Binding::of(&stack).is_none() || orbs_sneaking(host, p) {
        return Some(InteractionResult::Pass);
    }
    if p.is_fake(host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let level = p.level(host)?;
    let t = orbs::item_ticket(&*host, stack.item(), player, cost(Sigil::GreenGrove));
    // NetworkHelper.getSoulNetwork(player): the user's network, not the binding's.
    if syphon_and_damage(host, p, player, t) && level.bone_meal(host, pos) {
        return Some(InteractionResult::Success);
    }
    Some(InteractionResult::Fail)
}

/// ItemSigil.inventoryTick for the sigil at `place` (or the Holding sigil's inner one standing in for it): the Blood
/// Lamp's cooldown, a toggled sigil's upkeep and effect while active.
pub fn inner_tick(host: &mut dyn ServerHost, player: u128, place: &ItemPlace, kind: Sigil) {
    let Some(stack) = orbs::place_stack(host, place) else { return };
    if kind == Sigil::BloodLight {
        crate::bloodlight::inventory_tick(host, place, &stack);
        return;
    }
    if toggleable(kind) && activated(&stack) {
        toggled_tick(host, player, place, &stack, kind);
    }
}

/// ItemSigilToggleable.inventoryTick, while active: the upkeep every 100 ticks of the player's life (a network that
/// can't pay turns the sigil off), then the sigil's onSigilUpdate.
pub fn toggled_tick(host: &mut dyn ServerHost, player: u128, place: &ItemPlace, stack: &ItemStack, kind: Sigil) {
    let Some(p) = host.player(player) else { return };
    if p.is_fake(host).unwrap_or(false) {
        return;
    }
    if kind == Sigil::GreenGrove {
        green_grove_tick(host, player, place, stack);
        return;
    }
    upkeep(host, p, player, place, stack, kind);
    match kind {
        Sigil::FastMiner => fast_miner_update(host, p),
        Sigil::Magnetism => magnetism_update(host, p),
        Sigil::Frost => frost_update(host, p),
        Sigil::Suppression => crate::spectral::suppress(host, p),
        _ => {}
    }
}

fn upkeep(host: &mut dyn ServerHost, p: PlayerRef, player: u128, place: &ItemPlace, stack: &ItemStack, kind: Sigil) {
    if p.entity().tick_count(host).unwrap_or(1) % 100 != 0 {
        return;
    }
    let owner = Binding::of(stack).map_or(player, |b| b.owner);
    let t = orbs::item_ticket(&*host, stack.item(), player, cost(kind));
    if !syphon_and_damage(host, p, owner, t) {
        orbs::edit_place_tag(host, place, |tag| set_b(tag, "activated", false));
    }
}

/// ItemSigilFastMiner.onSigilUpdate: Haste I for 2 ticks, ambient, no particles or icon.
fn fast_miner_update(host: &mut dyn ServerHost, p: PlayerRef) {
    let Some(haste) = crate::keys().map(|k| k.haste) else { return };
    // new MobEffectInstance(DIG_SPEED, 2, 0, true, false): the icon follows `visible`.
    let effect = ActiveEffect::new(haste, 2, 0, true, false, false);
    let _ = LivingRef::new(p.entity()).add_effect(host, &effect);
}

/// ItemSigilMagnetism.onSigilUpdate: the items and experience orbs within 5 blocks around (a box about the player's
/// rounded position at feet minus eye height, as Java has it) touch the player. No API runs `playerTouch`, so they are
/// moved onto the player, whose own pickup takes them (the same tick or the next; pickup delays still count).
fn magnetism_update(host: &mut dyn ServerHost, p: PlayerRef) {
    let entity = p.entity();
    let (Some(level), Some(at), Some(eye)) = (p.level(&*host), entity.position(&*host), entity.eye_position(&*host)) else { return };
    let (x, z) = ((at[0] as f32).round() as f64, (at[2] as f32).round() as f64);
    let y = (at[1] as f32 - (eye[1] - at[1]) as f32) as f64;
    let (r, v) = (5.0, 5.0);
    let min = [x - 0.5 - r, y - 0.5 - v, z - 0.5 - r];
    let max = [x + 0.5 + r, y + 0.5 + v, z + 0.5 + r];
    let mut found = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if e.is_alive(&*host).unwrap_or(false) {
            found.push(e);
        }
        std::ops::ControlFlow::Continue(())
    });
    // Java: entityItem.playerTouch(player) for each item, then xpOrb.playerTouch(player) for each orb.
    let items: Vec<_> = found.iter().filter_map(|&e| host.item_entity(e)).collect();
    let orbs: Vec<_> = found.iter().filter_map(|&e| host.experience_orb(e).ok().flatten()).collect();
    for item in items {
        let _ = p.touch_item(host, item);
    }
    for orb in orbs {
        let _ = p.touch_orb(host, orb);
    }
}

/// FrostWalkerEnchantment.onEntityMoved at level 1 (radius 3): standing on the ground, still water sources under the
/// player's feet within 3 blocks, with air above, turn to frosted ice, its first melt tick 60 to 120 ticks away.
fn frost_update(host: &mut dyn ServerHost, p: PlayerRef) {
    let entity = p.entity();
    if !entity.on_ground(&*host).unwrap_or(false) {
        return;
    }
    let (Some(level), Some(at), Some(feet)) = (p.level(&*host), entity.position(&*host), entity.block_position(&*host)) else { return };
    let (Some(ice), Some(water)) = (host.block_state_id("minecraft:frosted_ice"), host.block_state_id("minecraft:water")) else { return };
    let r = 3;
    for dx in -r..=r {
        for dz in -r..=r {
            let pos = [feet[0] + dx, feet[1] - 1, feet[2] + dz];
            // closerToCenterThan(position, 3).
            let d = [f64::from(pos[0]) + 0.5 - at[0], f64::from(pos[1]) + 0.5 - at[1], f64::from(pos[2]) + 0.5 - at[2]];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] >= f64::from(r * r) {
                continue;
            }
            let above = level.block_state(&*host, [pos[0], pos[1] + 1, pos[2]]);
            if !above.is_some_and(|s| host.block_states().is_air(s).unwrap_or(false)) || level.block_state(&*host, pos) != Some(water) {
                continue;
            }
            // isUnobstructed: no entity in the block.
            let lo = pos.map(f64::from);
            let hi = [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0];
            let mut blocked = false;
            let _ = level.visit_entities_in(&*host, lo, hi, &mut |_| {
                blocked = true;
                std::ops::ControlFlow::Break(())
            });
            if !blocked && matches!(level.set_block(host, pos, ice, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
                // level.scheduleTick(pos, FROSTED_ICE, Mth.nextInt(random, 60, 120)).
                if let Some(block) = host.block_key("minecraft:frosted_ice") {
                    let _ = level.schedule_block_tick(host, pos, block, 60 + next_int(61), TickPriority::Normal);
                }
            }
        }
    }
}

/// ItemSigilAir.use on the server: the player flung along their look at 1.7 blocks a tick, their fall forgotten, the
/// hiss, and the LP (not in creative; a network that can't pay leaves the sigil unusable until it can).
fn air_sigil(host: &mut dyn ServerHost, p: PlayerRef, stack: &ItemStack, cost: i32) -> Option<InteractionResult> {
    let was_unusable = unusable(stack);
    let entity = p.entity();
    let player = entity.uuid(host)?;
    if !was_unusable && let Some(look) = entity.view_vector(&*host) {
        let _ = crate::util::set_synced_delta_movement(host, entity, [look[0] * 1.7, look[1] * 1.7, look[2] * 1.7]);
    }
    if let (Some(level), Some(at)) = (p.level(&*host), entity.position(&*host)) {
        level.play_sound(host, "minecraft:block.fire.extinguish", at, SoundSource::Blocks, 0.5, orbs::hiss_pitch(), None);
    }
    if !p.is_creative(&*host).unwrap_or(false) {
        let owner = Binding::of(stack).map_or(player, |b| b.owner);
        let t = orbs::item_ticket(&*host, stack.item(), player, cost);
        let paid = syphon_and_damage(host, p, owner, t);
        let hand = if orbs::held(host, player, Hand::Main).is_some_and(|s| s.item() == stack.item()) { Hand::Main } else { Hand::Off };
        orbs::edit_held_tag(host, player, hand, |tag| set_b(tag, "unusable", !paid));
    }
    if !was_unusable {
        let _ = entity.reset_fall_distance(host);
    }
    None
}

/// ItemSigilGreenGrove.onSigilUpdate, with the upkeep: a 1 in 50 chance each tick to grow each plant in 7 x 5 x 7
/// around the player.
fn green_grove_tick(host: &mut dyn ServerHost, player: u128, place: &ItemPlace, stack: &ItemStack) {
    let Some(p) = host.player(player) else { return };
    if p.is_fake(host).unwrap_or(false) {
        return;
    }
    let entity = p.entity();
    if entity.tick_count(host).unwrap_or(1) % 100 == 0 {
        let owner = Binding::of(stack).map_or(player, |b| b.owner);
        let t = orbs::item_ticket(&*host, stack.item(), player, cost(Sigil::GreenGrove));
        if !syphon_and_damage(host, p, owner, t) {
            orbs::edit_place_tag(host, place, |tag| set_b(tag, "activated", false));
        }
    }
    let Some(level) = p.level(host) else { return };
    let Some(at) = entity.position(host) else { return };
    let (range, vertical) = (3, 2);
    // `(int) Math.round(player.getX() - 0.5f)`, `(int) player.getY()`.
    let px = (at[0] - 0.5).round() as i32;
    let py = at[1] as i32;
    let pz = (at[2] - 0.5).round() as i32;
    for ix in px - range..=px + range {
        for iz in pz - range..=pz + range {
            for iy in py - vertical..=py + vertical {
                let pos = [ix, iy, iz];
                let Some(state) = level.block_state(&*host, pos) else { continue };
                let bonemealable = matches!(host.block_states().block_class(state, BlockClass::Bonemealable), Ok(Some(true)));
                if !bonemealable || block_id(&*host, level, pos).as_deref() == Some("minecraft:grass_block") {
                    continue;
                }
                if next_int(50) == 0 {
                    let _ = level.bone_meal(host, pos);
                }
            }
        }
    }
}

/// The sigils' tooltips (ItemSigilBase, ItemSigil, ItemSigilToggleableBase).
pub fn tooltip(kind: Sigil, stack: &ItemStack, lines: &mut Vec<Text>) {
    if !toggleable(kind) {
        let mut line = gray(Text::translate(format!("{}desc", tooltip_base(kind)), Vec::new()));
        line.style.italic = Some(true);
        lines.push(line);
    }
    if let Some(binding) = Binding::of(stack) {
        lines.push(gray(Text::translate("tooltip.bloodmagic.currentOwner", vec![Text::literal(binding.name)])));
    }
    if toggleable(kind) && stack.components().is_some() {
        let key = if activated(stack) { "tooltip.bloodmagic.activated" } else { "tooltip.bloodmagic.deactivated" };
        lines.push(gray(Text::translate(key, Vec::new())));
    }
}

pub fn gray(mut text: Text) -> Text {
    text.style.color = Some("gray".into());
    text
}
