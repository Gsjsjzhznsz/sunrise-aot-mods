//! The Weak and Strong Tau (BlockTau): crops on farmland, ages 0 to 7, that don't take bone meal.
//!
//! A random tick, in light 9 or more and with CropBlock's growth chance, pricks every living thing within a block
//! around (2 cactus damage). Weak tau grows anyway, and a prick turns it into Strong Tau one time in five; Strong Tau
//! grows only when it pricked something.
//!
//! Differences: the random tick is queued and carried out in the level's tick right after (a random tick can't hurt
//! entities here); Forge's crop-grow events aren't fired.

use crate::util::*;
use mod_api::*;
use std::sync::Mutex;

pub const WEAK: &str = "bloodmagic:weak_tau";
pub const STRONG: &str = "bloodmagic:strong_tau";
const TRANSFORM_CHANCE: f64 = 0.2;
const MAX_AGE: i32 = 7;

/// Random ticks waiting for their level's tick: (dimension, position, strong).
static PENDING: Mutex<Vec<(String, Pos, bool)>> = Mutex::new(Vec::new());

pub fn random_tick(dimension: &str, pos: Pos, strong: bool) {
    let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 4096 {
        q.push((dimension.to_owned(), pos, strong));
    }
}

fn age(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<i32> {
    level.block_property(host, pos, "age")?.parse().ok()
}

fn state_for(host: &dyn Host, strong: bool, age: i32) -> Option<BlockState> {
    host.block_state_id(&format!("{}[age={}]", if strong { STRONG } else { WEAK }, age.min(MAX_AGE)))
}

fn is_tau(id: &str) -> bool {
    id == WEAK || id == STRONG
}

/// CropBlock.getGrowthSpeed: farmland under and around (moist counts 3, dry 1, a quarter for the eight around), halved
/// when the same crop stands in a row on both sides or on a diagonal.
fn growth_speed(host: &dyn Host, level: LevelRef, pos: Pos, own: &str) -> f32 {
    let mut f = 1.0f32;
    let below = [pos[0], pos[1] - 1, pos[2]];
    for dx in -1..=1 {
        for dz in -1..=1 {
            let at = [below[0] + dx, below[1], below[2] + dz];
            let mut g = 0.0f32;
            if block_id(host, level, at).as_deref() == Some("minecraft:farmland") {
                g = 1.0;
                if level.block_property(host, at, "moisture").and_then(|m| m.parse::<i32>().ok()).unwrap_or(0) > 0 {
                    g = 3.0;
                }
            }
            if dx != 0 || dz != 0 {
                g /= 4.0;
            }
            f += g;
        }
    }
    let same = |d: Pos| block_id(host, level, offset(pos, d)).as_deref() == Some(own);
    let (n, s, w, e) = (same([0, 0, -1]), same([0, 0, 1]), same([-1, 0, 0]), same([1, 0, 0]));
    let row = (w || e) && (n || s);
    let diagonal = same([-1, 0, -1]) || same([1, 0, -1]) || same([1, 0, 1]) || same([-1, 0, 1]);
    if row || diagonal {
        f /= 2.0;
    }
    f
}

/// The level's tick: the queued random ticks of this level carried out (BlockTau.randomTick).
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = host.dimension().to_owned();
    let mine: Vec<(Pos, bool)> = {
        let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = q.drain(..).partition(|(d, _, _)| *d == dimension);
        *q = rest;
        here.into_iter().map(|(_, p, s)| (p, s)).collect()
    };
    for (pos, strong) in mine {
        let Some(id) = block_id(&*host, level, pos) else { continue };
        if !is_tau(&id) || (id == STRONG) != strong {
            continue;
        }
        // getRawBrightness(pos, 0): the brighter of block and sky light.
        let light = level
            .brightness(&*host, LightLayer::Block, pos)
            .unwrap_or(0)
            .max(level.brightness(&*host, LightLayer::Sky, pos).unwrap_or(0));
        if light < 9 {
            continue;
        }
        let Some(a) = age(&*host, level, pos) else { continue };
        if a >= MAX_AGE {
            continue;
        }
        let f = growth_speed(&*host, level, pos, &id);
        if next_int((25.0 / f) as i32 + 1) != 0 {
            continue;
        }
        let mut transform = false;
        let mut grow = !strong;
        let lo = [f64::from(pos[0]) - 1.0, f64::from(pos[1]), f64::from(pos[2]) - 1.0];
        let hi = [f64::from(pos[0]) + 2.0, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 2.0];
        let mut living = Vec::new();
        let _ = level.visit_entities_in(&*host, lo, hi, &mut |e| {
            living.push(e);
            std::ops::ControlFlow::Continue(())
        });
        for e in living {
            if host.living(e).is_none() {
                continue;
            }
            if e.hurt(host, "minecraft:cactus", 2.0, None, None) == Some(true) {
                if strong {
                    grow = true;
                    break;
                } else if next_double() <= TRANSFORM_CHANCE {
                    transform = true;
                    break;
                }
            }
        }
        if grow && let Some(state) = state_for(&*host, strong || transform, a + 1) {
            let _ = level.set_block(host, pos, state, BlockUpdateFlags::from_bits_retain(2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tau_ids() {
        assert!(is_tau(WEAK) && is_tau(STRONG) && !is_tau("minecraft:wheat"));
    }
}
