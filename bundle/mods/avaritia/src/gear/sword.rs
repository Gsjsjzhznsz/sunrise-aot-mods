//! `ItemSwordInfinity` (Sword of the Cosmos), `DamageSourceInfinitySword` and `ItemSwordSkulls` (Skullfire Sword,
//! with `LudicrousEvents.onLivingDrops`).

use super::{INFINITY_DAMAGE_VARIANTS, blocking_with_sword, is_infinite, keys};
use mod_api::*;

pub(crate) struct InfinitySword;

/// `ItemSword`'s block: `getMaxItemUseDuration`.
const BLOCK_DURATION: i32 = 72000;

/// The `Achievements.creative_kill` advancement.
const CREATIVE_KILL: &str = "avaritia:creative_kill";

fn living_player(host: &dyn Host, entity: EntityRef) -> Option<(LivingRef, PlayerRef)> {
    let l = host.living(entity)?;
    Some((l, l.player(host)?))
}

/// DamageSourceInfinitySword.java:16-21. Each damage type supplies one message ID.
fn damage_source(host: &mut dyn ServerHost, armored_hit: bool) -> &'static str {
    let index = host.level(host.dimension())
        .and_then(|level| level.with_random(host, |rng| rng.next_int_bound(INFINITY_DAMAGE_VARIANTS.len() as i32)))
        .unwrap_or(0) as usize;
    let (execution, hit) = INFINITY_DAMAGE_VARIANTS[index];
    if armored_hit { hit } else { execution }
}

#[mod_api::sunrise_part]
impl ItemPart for InfinitySword {
    /// `hitEntity` for a mob: it dies outright (the execution: `setHealth(0)` and `onDeath` with the infinity
    /// source). A player hit is `on_left_click_entity`'s; the player branches stay for a game that tells this hook.
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        let Some(attacker) = host.players().acting_player() else { return };
        let Some(victim) = host.entity(event.entity) else { return };
        let by = Some(attacker.entity());
        if let Some((l, _)) = living_player(&*host, victim) {
            if is_infinite(&*host, l) {
                let damage = damage_source(host, true);
                let _ = victim.hurt(host, damage, 4.0, by, by);
                return;
            }
            if blocking_with_sword(&*host, l) {
                return;
            }
        }
        if host.living(victim).is_some() {
            let damage = damage_source(host, false);
            let _ = victim.hurt(host, damage, f32::MAX, by, by);
        }
    }

    /// `onLeftClickEntity`: a creative player (alive, not in full Infinity armour) dies at the first blow, and the
    /// attacker gets the creative kill. `hitEntity` for a player hit (the game tells `hurt_enemy` of mobs only):
    /// one in full Infinity armour takes 4, one blocking with this sword nothing, any other dies.
    fn on_left_click_entity(&self, host: &mut dyn ServerHost, event: &mut OnLeftClickEntityEvent<'_>) -> Flow {
        let Some(victim) = host.entity(event.entity as u32) else { return Flow::Continue };
        let Some((l, p)) = living_player(&*host, victim) else { return Flow::Continue };
        let Some(attacker) = host.player(event.player) else { return Flow::Continue };
        let by = Some(attacker.entity());
        let alive = l.alive(&*host).unwrap_or(false) && l.health(&*host).is_some_and(|h| h > 0.0);
        if !alive {
            return Flow::Continue;
        }
        let creative = p.is_creative(&*host).unwrap_or(false);
        if is_infinite(&*host, l) {
            // A creative player is never hurt by `attackEntityFrom` (its source doesn't bypass that).
            if !creative {
                let damage = damage_source(host, true);
                let _ = victim.hurt(host, damage, 4.0, by, by);
            }
            return Flow::Continue;
        }
        if blocking_with_sword(&*host, l) {
            return Flow::Continue;
        }
        let damage = damage_source(host, false);
        let _ = victim.hurt(host, damage, f32::MAX, by, by);
        if !creative {
            return Flow::Continue;
        }
        if let Ok(id) = Identifier::parse(CREATIVE_KILL) {
            let _ = attacker.award_advancement(host, &id, None);
        }
        Flow::Cancel
    }

    /// `ItemSword.onItemRightClick`: the 1.7 sword block, which Avaritia's damage events read. `use_duration` above
    /// 0 makes the game's own use run it (`Item.use` with `startUsingItem` on both sides), so the client lets go of
    /// it when the button comes up.
    fn use_item(&self, _host: HostSide, _event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        None
    }

    fn use_animation(&self, _host: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Block;
    }

    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = BLOCK_DURATION;
    }
}

/// `onLivingDrops`: a skeleton killed by a player holding the Skullfire Sword drops a wither skeleton skull. Its
/// own skeleton skulls become wither skulls; with none at all, one is added.
pub(crate) fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(k) = keys() else { return };
    if !event.recently_hit || !crate::config::current().is_skeleton(event.kind) {
        return;
    }
    // The killer is the blow's causing entity: `event.player` is the dying entity's own UUID (a player's death).
    let Some(killer) = u32::try_from(event.source.causing).ok().filter(|&id| id > 0).and_then(|id| host.entity(id)) else { return };
    let Some((_, player)) = living_player(&*host, killer) else { return };
    if super::held_item(&*host, player) != Some(k.skull_sword) {
        return;
    }
    let mut skulls = 0;
    for drop in event.drops.iter_mut() {
        let item = drop.stack.item();
        if item == k.wither_skull {
            skulls += 1;
        } else if item == k.skeleton_skull {
            skulls += 1;
            let mut s = ItemStack::of(k.wither_skull);
            let _ = s.set_count(drop.stack.count());
            drop.stack = s;
        }
    }
    if skulls == 0 {
        let pos = host.entity(event.entity).and_then(|e| e.position(&*host)).unwrap_or([0.0; 3]);
        event.drops.push(ItemDrop::new(ItemStack::of(k.wither_skull), pos, [0.0; 3], 10));
    }
}
