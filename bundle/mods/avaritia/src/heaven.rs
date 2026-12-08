//! Longbow of the Heavens projectiles, using vanilla arrows on the pinned SDK.

use mod_api::*;
use std::collections::HashMap;
use std::f64::consts::TAU;

const ARROW: &str = "minecraft:arrow";
const PRIMARY: &str = "avaritia:heaven_arrow";
const RAIN_PENDING: &str = "avaritia:heaven_rain_pending";
const CHILD: &str = "avaritia:heaven_sub_arrow";
const PUNCH: &str = "avaritia:heaven_punch_";
const BARRAGE_COUNT: usize = 35;
const MAX_DRAW_TICKS: u32 = 13;

/// Options from the bow's use state and enchantments.
pub struct Shot {
    pub draw_ticks: u32,
    pub sword_rain: bool,
    pub power: u8,
    pub punch: u8,
    pub flame: bool,
}

/// Fires one primary arrow from the shooter's current aim and plays the bow sound
/// on success. Use the elapsed draw ticks, including for rapid fire. Returns
/// `None` when underdrawn or when Sunrise refuses the summon.
pub fn fire(host: &mut dyn ServerHost, shooter: LivingRef, shot: Shot) -> Option<EntityRef> {
    let draw = draw_strength(shot.draw_ticks)?;
    let shooter = shooter.entity();
    let level = shooter.level(host)?;
    let [yaw, pitch] = shooter
        .rotation(host)?
        .map(|degrees| f64::from(degrees).to_radians());
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let mut origin = shooter.eye_position(host)?;
    let eye = origin;
    origin[0] -= cos_yaw * 0.16;
    origin[1] -= 0.1;
    origin[2] -= sin_yaw * 0.16;
    let aim = [-sin_yaw * cos_pitch, -sin_pitch, cos_yaw * cos_pitch];
    let (velocity, sound_pitch) = level.with_random(host, |rng| {
        let speed = f64::from(draw * 3.0);
        let velocity = aim.map(|v| (v + rng.next_gaussian() * 0.0075) * speed);
        let sound_pitch = 1.0 / (rng.next_float() * 0.4 + 1.2) + draw * 0.5;
        (velocity, sound_pitch)
    })?;
    let owner = Tag::IntArray(
        shooter
            .uuid(host)?
            .to_be_bytes()
            .chunks_exact(4)
            .map(|word| i32::from_be_bytes(word.try_into().unwrap()))
            .collect(),
    );
    let damage = arrow_damage(shot.power);
    let mut nbt = arrow_nbt(velocity, damage, draw == 1.0, 2, Some(owner), PRIMARY);
    if shot.sword_rain
        && let Some(Tag::List(tags)) = nbt.get_mut(&"Tags".into())
    {
        tags.push(Tag::String(RAIN_PENDING.into()));
    }
    if shot.flame {
        nbt.insert("Fire".into(), Tag::Short(100 * 20));
    }
    if shot.punch > 0 {
        if let Some(Tag::List(tags)) = nbt.get_mut(&"Tags".into()) {
            tags.push(Tag::String(format!("{PUNCH}{}", shot.punch).as_str().into()));
        }
    }

    let arrow = level.summon(host, ARROW, origin, nbt).ok().flatten()?;
    level.play_sound(
        host,
        "minecraft:entity.arrow.shoot",
        eye,
        SoundSource::Players,
        1.0,
        sound_pitch,
        None,
    );
    Some(arrow)
}

pub(crate) fn tick(host: &mut dyn ServerHost, event: &EntityTickPostEvent<'_>) {
    if event.kind != ARROW {
        return;
    }
    let Some(arrow) = host.entity(event.entity) else {
        return;
    };
    let Some(tags) = arrow.tags(host) else { return };
    let primary = tags.contains(PRIMARY);
    let pending = tags.contains(RAIN_PENDING);
    if !primary && !tags.contains(CHILD) {
        return;
    }

    let Some(nbt) = arrow.nbt(host) else { return };
    let in_ground = matches!(nbt.get(&"inGround".into()), Some(Tag::Byte(1)));
    let life = match nbt.get(&"life".into()) {
        Some(Tag::Short(life)) => *life,
        _ => 0,
    };
    let (rain, discard) = embedded_actions(primary, pending, in_ground, life);
    if rain && arrow.remove_tag(host, RAIN_PENDING) {
        rain_from(host, arrow, &nbt);
    }
    if discard {
        arrow.discard(host);
    }
}

fn rain_from(host: &mut dyn ServerHost, arrow: EntityRef, nbt: &Compound) {
    let (Some(level), Some(center), Some(Tag::Double(damage))) = (
        arrow.level(host),
        arrow.position(host),
        nbt.get(&"damage".into()),
    ) else {
        return;
    };
    // The saved owner survives even when the shooter is away or has logged out.
    let owner = nbt.get(&"Owner".into());
    let Some(barrage) = level.with_random(host, |rng| {
        std::array::from_fn::<_, BARRAGE_COUNT, _>(|_| {
            rain_arrow(
                center,
                rng.next_double(),
                rng.next_gaussian(),
                rng.next_double(),
                rng.next_double(),
                rng.next_double(),
            )
        })
    }) else {
        return;
    };
    for (position, velocity) in barrage {
        let nbt = arrow_nbt(
            velocity,
            f64::from_bits(*damage),
            true,
            0,
            owner.cloned(),
            CHILD,
        );
        let _ = level.summon(host, ARROW, position, nbt);
    }
}

fn arrow_nbt(
    velocity: [f64; 3],
    damage: f64,
    critical: bool,
    pickup: i8,
    owner: Option<Tag>,
    marker: &str,
) -> Compound {
    let [x, y, z] = velocity;
    let yaw = x.atan2(z).to_degrees() as f32;
    let pitch = y.atan2(x.hypot(z)).to_degrees() as f32;
    let mut nbt = Compound::from([
        (
            "Motion".into(),
            Tag::List(velocity.map(|v| Tag::Double(v.to_bits())).to_vec()),
        ),
        (
            "Rotation".into(),
            Tag::List([yaw, pitch].map(|v| Tag::Float(v.to_bits())).to_vec()),
        ),
        ("damage".into(), Tag::Double(damage.to_bits())),
        ("crit".into(), Tag::Byte(i8::from(critical))),
        ("pickup".into(), Tag::Byte(pickup)),
        ("Tags".into(), Tag::List(vec![Tag::String(marker.into())])),
    ]);
    if let Some(owner) = owner {
        nbt.insert("Owner".into(), owner);
    }
    nbt
}

/// A projectile impact supplies the arrow's motion, but only the later damage hook
/// can tell whether the target accepted the hit. The latter has no movement writer.
#[derive(Default)]
pub(crate) struct PunchHits {
    pending: HashMap<u32, PunchHit>,
    landed: Vec<PunchHit>,
}

struct PunchHit {
    level: LevelRef,
    target: EntityRef,
    impulse: [f64; 3],
    player: bool,
}

impl PunchHits {
    pub(crate) fn impact(&mut self, host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) {
        if event.kind != ARROW {
            return;
        }
        let Some(target) = event.entity.and_then(|id| host.entity(id)) else { return };
        let Some(arrow) = host.entity(event.projectile) else { return };
        let Some(tags) = arrow.tags(host) else { return };
        if !tags.contains(PRIMARY) {
            return;
        }
        let Some(punch) = tags.iter_utf16().find_map(|tag| punch_level(&String::from_utf16_lossy(tag))) else { return };
        let (Some(level), Some(nbt)) = (arrow.level(host), arrow.nbt(host)) else { return };
        let Some(Tag::List(motion)) = nbt.get(&"Motion".into()) else { return };
        let [Tag::Double(x), _, Tag::Double(z)] = motion.as_slice() else { return };
        let Some(impulse) = punch_impulse(punch, f64::from_bits(*x), f64::from_bits(*z)) else { return };
        self.pending.insert(event.projectile, PunchHit { level, target, impulse, player: event.entity_kind == "minecraft:player" });
    }

    pub(crate) fn damage_post(&mut self, host: &dyn HitHost, event: &LivingDamagePostEvent<'_>) {
        if event.source.damage_type != "minecraft:arrow" {
            return;
        }
        // At the pinned Sunrise a server player's damage names no direct entity (`direct` 0) for an arrow hit,
        // so a hit on a player is matched by its victim.
        let victim = host.victim().map(|victim| victim.entity());
        let key = match event.source.direct {
            0 => self.pending.iter().find(|(_, hit)| Some(hit.target) == victim).map(|(key, _)| *key),
            direct => Some(direct as u32),
        };
        let Some(hit) = key.and_then(|key| self.pending.remove(&key)) else { return };
        if victim == Some(hit.target)
            && (event.container.blocked() == 0.0 || event.container.blocked() < event.container.original())
        {
            self.landed.push(hit);
        }
    }

    pub(crate) fn flush(&mut self, host: &mut dyn ServerHost, level: LevelRef) {
        self.pending.retain(|_, hit| hit.level != level);
        self.landed.retain(|hit| {
            if hit.level != level {
                return true;
            }
            if hit.target.level(host) == Some(level) && hit.target.push(host, hit.impulse).is_ok() && hit.player {
                let _ = hit.target.sync_velocity(host);
            }
            false
        });
    }
}

fn punch_level(tag: &str) -> Option<u8> {
    tag.strip_prefix(PUNCH)?.parse::<u8>().ok().filter(|&level| level > 0)
}

fn punch_impulse(level: u8, x: f64, z: f64) -> Option<[f64; 3]> {
    let horizontal = x.hypot(z);
    if level == 0 || horizontal == 0.0 || !horizontal.is_finite() {
        return None;
    }
    let push = f64::from(0.6_f32) * f64::from(level);
    Some([x / horizontal * push, 0.1, z / horizontal * push])
}

/// The arrow's damage: 60, and with Power `+ level + 1` (Avaritia's own sum, not vanilla's half steps).
pub(crate) fn arrow_damage(power: u8) -> f64 {
    60.0 + if power == 0 { 0.0 } else { f64::from(power) + 1.0 }
}

pub(crate) fn draw_strength(ticks: u32) -> Option<f32> {
    let draw = ticks.min(MAX_DRAW_TICKS) as f32 / MAX_DRAW_TICKS as f32;
    let strength = (draw * draw + draw * 2.0) / 3.0;
    (strength >= 0.1).then_some(strength)
}

fn rain_arrow(
    center: [f64; 3],
    angle_fraction: f64,
    gaussian: f64,
    drift_angle_fraction: f64,
    drift: f64,
    fall: f64,
) -> ([f64; 3], [f64; 3]) {
    let (sin, cos) = (angle_fraction * TAU).sin_cos();
    let offset = gaussian * 0.75;
    let position = [
        center[0] + sin * offset,
        center[1] + 25.0,
        center[2] + cos * offset,
    ];
    let (sin, cos) = (drift_angle_fraction * TAU).sin_cos();
    let speed = drift * 0.35;
    (position, [sin * speed, -(fall * 1.85 + 0.15), cos * speed])
}

fn embedded_actions(primary: bool, pending: bool, in_ground: bool, life: i16) -> (bool, bool) {
    let limit = if primary { 100 } else { 20 };
    (in_ground && primary && pending, in_ground && life >= limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punch_uses_the_java_horizontal_direction_and_adds_a_vertical_impulse() {
        let [x, y, z] = punch_impulse(2, 3.0, -4.0).unwrap();
        let push = f64::from(0.6_f32) * 2.0;
        assert!((x - 0.6 * push).abs() < 1e-12);
        assert_eq!(y, 0.1);
        assert!((z + 0.8 * push).abs() < 1e-12);
        assert_eq!(punch_impulse(1, 0.0, 0.0), None);
        assert_eq!(punch_impulse(0, 1.0, 0.0), None);
    }

    #[test]
    fn only_a_nonzero_punch_marker_is_read() {
        assert_eq!(punch_level("avaritia:heaven_punch_2"), Some(2));
        assert_eq!(punch_level("avaritia:heaven_punch_0"), None);
        assert_eq!(punch_level("avaritia:heaven_punch_256"), None);
        assert_eq!(punch_level(CHILD), None);
    }

    #[test]
    fn draw_matches_java_threshold_and_full_charge() {
        assert_eq!(draw_strength(0), None);
        assert_eq!(draw_strength(1), None);
        assert!(draw_strength(2).unwrap() > 0.1);
        assert_eq!(draw_strength(13), Some(1.0));
        assert_eq!(draw_strength(1000), Some(1.0));
    }

    #[test]
    fn barrage_uses_signed_gaussian_offsets_and_independent_downward_motion() {
        assert_eq!(BARRAGE_COUNT, 35);
        let center = [4.0, 64.0, 8.0];
        let (position, motion) = rain_arrow(center, 0.0, -2.0, 0.25, 0.5, 0.0);
        assert_eq!(position, [4.0, 89.0, 6.5]);
        assert_eq!(motion[..2], [0.175, -0.15]);
        assert!(motion[2].abs() < 1e-12);
        let (_, motion) = rain_arrow(center, 0.0, 0.0, 0.0, 1.0, 1.0);
        assert_eq!(motion, [0.0, -2.0, 0.35]);
    }

    #[test]
    fn first_embedding_rains_once_and_cleanup_only_counts_embedded_ticks() {
        assert_eq!(embedded_actions(true, true, false, 150), (false, false));
        assert_eq!(embedded_actions(true, true, true, 0), (true, false));
        assert_eq!(embedded_actions(true, false, true, 0), (false, false));
        assert_eq!(embedded_actions(true, false, true, 99), (false, false));
        assert_eq!(embedded_actions(true, false, true, 100), (false, true));
        assert_eq!(embedded_actions(false, false, false, 20), (false, false));
        assert_eq!(embedded_actions(false, false, true, 19), (false, false));
        assert_eq!(embedded_actions(false, false, true, 20), (false, true));
    }
}
