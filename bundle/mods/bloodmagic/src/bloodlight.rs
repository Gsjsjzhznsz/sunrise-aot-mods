//! The Blood Light (milestone 3): BlockBloodLight (light 15, no collision, invisible but for its red dust), the Sigil
//! of the Blood Lamp (ItemSigilBloodLight) and its thrown light (EntityBloodLight).
//!
//! The sigil, used on a block, puts a light on the face looked at when that spot is air; used at nothing in reach,
//! it throws a light (1.5 blocks a tick, no gravity) that becomes a light where it lands, in air, fire, a liquid or
//! anything replaceable. Each costs 10 LP (health when the network runs dry) and starts a half-second cooldown
//! (`ticksRemaining`, counted down while the sigil is in the inventory).
//!
//! Differences: Java's BlockProtectionHelper (a block-place event other mods may refuse) has no counterpart, and the
//! thrown light, a snowball underneath, is gone after any hit, where Java's flies on through what it can't light.

use crate::orbs::{self, Binding};
use crate::util::*;
use mod_api::*;

pub const LIGHT: &str = "bloodmagic:bloodlight";
pub const ENTITY: &str = "bloodmagic:bloodlight";
const REAGENT: &str = "bloodmagic:reagentbloodlight";
const COOLDOWN: i32 = 10;

fn cooldown(stack: &ItemStack) -> i32 {
    get_i(&custom_data(stack), "ticksRemaining")
}

/// ItemSigilBloodLight.inventoryTick: the cooldown counts down.
pub fn inventory_tick(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack) {
    let left = cooldown(stack);
    if left <= 0 {
        return;
    }
    crate::orbs::edit_place_tag(host, place, |tag| set_i(tag, "ticksRemaining", left - 1));
}

/// ItemSigilBloodLight.use on the server.
pub fn sigil_use(host: &mut dyn ServerHost, player: u128, hand: Hand, cost: i32) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if p.is_fake(&*host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let stack = orbs::held(host, player, hand)?;
    if cooldown(&stack) > 0 {
        return None;
    }
    let level = p.level(&*host)?;
    let owner = Binding::of(&stack).map(|b| b.owner);
    let pay = |host: &mut dyn ServerHost| {
        if let Some(owner) = owner {
            let ticket = orbs::item_ticket(&*host, stack.item(), player, cost);
            let (_, hits) = crate::network::with_networks(|n| n.get(owner).syphon_and_damage(ticket));
            orbs::hurt_player(host, p, hits);
        }
        orbs::edit_held_tag(host, player, hand, |tag| set_i(tag, "ticksRemaining", COOLDOWN));
    };
    match crate::sigils::pov_hit(&*host, p, ClipFluid::None) {
        Some(hit) => {
            let at = relative(hit.block, hit.face);
            let empty = level.block_state(&*host, at).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
            if empty && place_light(host, level, at) {
                pay(host);
                let _ = LivingRef::new(p.entity()).swing(host, hand, true);
            }
        }
        None => {
            if throw(host, p).is_some() {
                pay(host);
            }
        }
    }
    None
}

/// BlockTags.FIRE.
static FIRE: std::sync::OnceLock<TagKey<BlockKey>> = std::sync::OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = FIRE.set(r.tag_key("minecraft:fire").typed::<BlockKey>());
}

fn place_light(host: &mut dyn ServerHost, level: LevelRef, at: Pos) -> bool {
    let Some(state) = host.block_state_id(LIGHT) else { return false };
    matches!(level.set_block(host, at, state, BlockUpdateFlags::from_bits_retain(3)), Ok(true))
}

/// The direction `shootFromRotation` aims along (Entity.calculateViewVector's sines and cosines of the rotation).
pub fn shot_direction(yaw: f32, pitch: f32) -> [f64; 3] {
    let rad = std::f32::consts::PI / 180.0;
    let x = -(yaw * rad).sin() * (pitch * rad).cos();
    let y = -(pitch * rad).sin();
    let z = (yaw * rad).cos() * (pitch * rad).cos();
    [f64::from(x), f64::from(y), f64::from(z)]
}

/// EntityBloodLight thrown from the player's eyes (0.1 below): shootFromRotation(player, pitch, yaw, 0, 1.5, 1.0),
/// with the player's own motion added (its vertical part only off the ground).
fn throw(host: &mut dyn ServerHost, p: PlayerRef) -> Option<EntityRef> {
    let e = p.entity();
    let level = p.level(&*host)?;
    let [yaw, pitch] = e.rotation(&*host)?;
    let eye = e.eye_position(&*host)?;
    let at = e.position(&*host)?;
    let dir = shot_direction(yaw, pitch);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-9);
    // Projectile.shoot's inaccuracy: a triangle spread of 0.0172275 a component.
    let spread = |_: usize| (next_double() - next_double()) * 0.0172275;
    let mut v: [f64; 3] = std::array::from_fn(|i| (dir[i] / len + spread(i)) * 1.5);
    if let Some(m) = e.delta_movement(&*host) {
        v[0] += m[0];
        v[2] += m[2];
        if !e.on_ground(&*host).unwrap_or(true) {
            v[1] += m[1];
        }
    }
    let item = ItemStack::new(item_key(&*host, REAGENT)?, 1)?;
    let mut spawn = EntitySpawn::new(SpawnBody::Thrown { item });
    spawn.velocity = v;
    spawn.owner = Some(e);
    let light = level.spawn_entity(host, ENTITY, [at[0], eye[1] - 0.1, at[2]], &spawn)?;
    let _ = light.set_no_gravity(host, true);
    Some(light)
}

/// EntityBloodLight.tick's block hit: a light on the side hit, where air, fire, a liquid or a replaceable block is.
pub fn impact(host: &mut dyn ServerHost, dimension: &str, block: Pos, face: Pos) {
    let Some(level) = host.level(dimension) else { return };
    let at = offset(block, face);
    let Some(state) = level.block_state(&*host, at) else { return };
    let states = host.block_states();
    let fire = FIRE.get().is_some_and(|&k| state.is_in_tag(host.tags(), k).unwrap_or(false));
    let liquid = level.fluid_state(&*host, at).is_some_and(|f| !f.is_empty());
    if states.is_air(state).unwrap_or(false) || fire || states.replaceable(state).unwrap_or(false) || liquid {
        place_light(host, level, at);
    }
}

/// BlockBloodLight.animateTick: two times in three, a redstone-dust speck near its middle.
pub fn animate(host: &mut dyn ClientHost, pos: Pos, random: &mut dyn RandomSource) {
    if random.next_int_bound(3) == 0 {
        return;
    }
    let Some(dust) = crate::keys().map(|k| k.dust) else { return };
    let x = f64::from(pos[0]) + 0.5 + random.next_gaussian() / 8.0;
    let z = f64::from(pos[2]) + 0.5 + random.next_gaussian() / 8.0;
    let _ = host.add_particle(&ParticleOptions::dust(dust, [1.0, 0.0, 0.0], 1.0), [x, f64::from(pos[1]) + 0.5, z], [0.0; 3]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aims_where_the_player_looks() {
        let d = shot_direction(0.0, 0.0);
        assert!((d[2] - 1.0).abs() < 1e-6 && d[0].abs() < 1e-6);
        let up = shot_direction(0.0, -90.0);
        assert!((up[1] - 1.0).abs() < 1e-6);
        let west = shot_direction(90.0, 0.0);
        assert!((west[0] + 1.0).abs() < 1e-6);
    }
}
