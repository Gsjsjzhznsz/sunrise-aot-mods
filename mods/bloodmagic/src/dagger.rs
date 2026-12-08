//! The Sacrificial Dagger (ItemSacrificialDagger) and self-sacrifice (PlayerSacrificeHelper.findAndFillAltar): a
//! right click costs the player 2 health (1 heart) and puts `sacrificialDaggerConversion * 2` = 200 LP into the
//! nearest Blood Altar, before its self-sacrifice runes. A creative player sneaking fills the altar.
//!
//! Under incense (milestone 2) the knife is held instead (canUseForSacrifice, the stack's `sacrifice` flag kept by its
//! inventory tick); letting go gives most of the player's health at once (`incense::sacrifice_health`). The Dagger of
//! Sacrifice (ItemDaggerOfSacrifice) kills a mob it hits into the nearest altar.

use crate::altar_block;
use crate::orbs;
use crate::util::*;
use mod_api::*;

/// ConfigManager.COMMON.sacrificialDaggerConversion's default.
pub const DAGGER_CONVERSION: i32 = 100;

/// ItemSacrificialDagger.canUseForSacrifice.
pub fn prepared(stack: &ItemStack) -> bool {
    get_b(&custom_data(stack), "sacrifice")
}

/// ItemSacrificialDagger.use, on the server.
pub fn use_dagger(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if p.is_fake(host).unwrap_or(false) {
        return None;
    }
    if orbs::held(host, player, hand).is_some_and(|s| prepared(&s)) {
        // player.startUsingItem(hand): the sacrifice comes when it is let go.
        let _ = LivingRef::new(p.entity()).start_using_item(host, hand);
        return Some(InteractionResult::Success);
    }
    let entity = p.entity();
    let living = LivingRef::new(entity);
    let mut lp = DAGGER_CONVERSION * 2;
    let creative = p.abilities(host).is_some_and(|a| a.instabuild);
    if !creative {
        // SacrificeKnifeUsedEvent(player, shouldDrainHealth, shouldFillAltar, 2, lp): Living Armour's self sacrifice.
        if let Some(modifier) = crate::living::self_sacrifice(entity.id(), 2.0) {
            lp = (f64::from(lp) * modifier).round() as i32;
        }
        let _ = entity.set_invulnerable_time(host, 0);
        let _ = entity.hurt(host, "bloodmagic:sacrifice", 0.001, None, None);
        let health = living.health(host).unwrap_or(0.0);
        let _ = living.set_health(host, (health - 1.998).max(0.0001));
        if living.health(host).unwrap_or(0.0) <= 0.001 {
            let _ = entity.set_invulnerable_time(host, 0);
            let _ = entity.hurt(host, "bloodmagic:sacrifice", 10.0, None, None);
        }
    } else if entity.is_shift_key_down(host).unwrap_or(false) {
        lp = i32::MAX;
    }
    let level = p.level(host)?;
    let at = entity.position(host)?;
    // world.playSound(player, ...) on both sides: everyone near hears it.
    level.play_sound(host, "minecraft:block.fire.extinguish", at, SoundSource::Blocks, 0.5, orbs::hiss_pitch(), None);
    // The client's 8 redstone dust particles around the player.
    if let Some(key) = crate::keys().map(|k| k.dust) {
        let dust = ParticleOptions::dust(key, [1.0, 0.0, 0.0], 1.0);
        level.send_particles(host, &dust, None, at, [0.5, 0.5, 0.5], 0.0, 8);
    }
    let feet = entity.block_position(host)?;
    altar_block::find_and_fill_altar(host, level, feet, lp, false);
    None
}

/// ItemSacrificialDagger.inventoryTick: the knife is ready while the player has incense.
pub fn inventory_tick(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack) {
    let Some(player) = host.players().acting_player().and_then(|p| p.entity().uuid(host)) else { return };
    let ready = crate::incense::player_incense(host, player) > 0.0;
    if prepared(stack) == ready {
        return;
    }
    let _ = host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let mut tag = editor.get(&CustomData).unwrap_or_default();
                set_b(&mut tag, "sacrifice", ready);
                let _ = editor.set(&CustomData, tag);
            })
            .map_err(|_| ())
    });
}

/// ItemSacrificialDagger.releaseUsing on the server: the held sacrifice.
pub fn release(host: &mut dyn ServerHost, entity: Option<i32>) {
    let Some(entity) = entity.and_then(|id| host.entity(id as u32)) else { return };
    let Some(player) = entity.uuid(host) else { return };
    if host.player(player).is_some() {
        crate::incense::sacrifice_health(host, player);
    }
}

/// ConfigManager's sacrificialValues (LP per health point by entity) and defaultSacrificeValue.
pub(crate) fn sacrificial_value(kind: &str) -> i32 {
    match kind {
        "minecraft:villager" | "minecraft:cow" | "minecraft:chicken" | "minecraft:horse" | "minecraft:sheep" | "minecraft:wolf"
        | "minecraft:ocelot" | "minecraft:pig" | "minecraft:rabbit" => 100,
        "minecraft:slime" => 15,
        "minecraft:enderman" => 10,
        "dummmmmmy:target_dummy" => 0,
        _ => 25,
    }
}

/// The vanilla mobs that are both `Enemy` and can be babies (no API reads `instanceof Enemy`): a baby of these is
/// sacrificed, other babies are not.
const BABY_ENEMIES: [&str; 8] = [
    "minecraft:zombie",
    "minecraft:husk",
    "minecraft:drowned",
    "minecraft:zombie_villager",
    "minecraft:zombified_piglin",
    "minecraft:piglin",
    "minecraft:hoglin",
    "minecraft:zoglin",
];

/// The LP a mob gives (ItemDaggerOfSacrifice.hurtEnemy): its value times its health, halved for a baby.
pub fn mob_essence(value: i32, health: f32, baby: bool) -> i32 {
    let essence = (value as f32 * health) as i32;
    if baby { (essence as f32 * 0.5) as i32 } else { essence }
}

/// ItemDaggerOfSacrifice.hurtEnemy (a player's hit on a mob): a mob that can change dimension, alive and not a
/// baby animal goes into the nearest altar, its value times its health in LP, and dies.
pub fn dagger_of_sacrifice(host: &mut dyn ServerHost, target: u32, kind: &str) {
    if host.players().acting_player().is_some_and(|p| p.is_fake(&*host).unwrap_or(false)) {
        return;
    }
    let Some(entity) = host.entity(target) else { return };
    let living = LivingRef::new(entity);
    // canChangeDimensions: bosses and the like can't be sacrificed.
    if !living.can_use_portal(&*host).unwrap_or(false) {
        return;
    }
    let baby = living.baby(&*host).unwrap_or(false);
    let enemy = BABY_ENEMIES.contains(&kind);
    if baby && !enemy {
        return;
    }
    let health = living.health(&*host).unwrap_or(0.0);
    if !entity.is_alive(&*host).unwrap_or(false) || health < 0.5 {
        return;
    }
    let value = sacrificial_value(kind);
    if value <= 0 {
        return;
    }
    let essence = mob_essence(value, health, baby);
    let (Some(level), Some(feet), Some(at)) = (entity.level(&*host), entity.block_position(&*host), entity.position(&*host)) else { return };
    if altar_block::find_and_fill_altar(host, level, feet, essence, true) {
        level.play_sound(host, "minecraft:block.fire.extinguish", at, SoundSource::Blocks, 0.5, orbs::hiss_pitch(), None);
        let _ = living.set_health(host, 0.00001);
        let _ = entity.set_invulnerable_time(host, 0);
        let _ = entity.hurt(host, "bloodmagic:sacrifice", 10.0, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mob_values() {
        assert_eq!(mob_essence(sacrificial_value("minecraft:cow"), 10.0, false), 1000);
        assert_eq!(mob_essence(sacrificial_value("minecraft:zombie"), 20.0, false), 500);
        assert_eq!(mob_essence(sacrificial_value("minecraft:pig"), 10.0, true), 500);
        assert_eq!(sacrificial_value("minecraft:enderman"), 10);
    }
}
