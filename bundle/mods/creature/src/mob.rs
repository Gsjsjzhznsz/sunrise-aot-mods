//! What every creature of the series needs from its mob, since each is a copy of a vanilla mob (the wandering trader):
//! its own size (SPECS §3.2), its template's goals taken off for its own (§6.8), monsters leaving it alone (§3.4), and
//! for small wild ones, despawning far from players. Its silence is its entity type's (`"sounds"` in its JSON).
//!
//! A mod registers each of its creatures once, from its `register` hook (`ours`); the library's hooks do the rest:
//! `entity_size` gives the creature its box, `entity_join_level` takes its template's goals off, `living_change_target`
//! keeps monsters off it.
use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::{
    ActiveEffect, EntityRef, EntitySizeEvent, EntityTickPostEvent, Host, HostSide, LevelRef, MobCategory, MobRef,
    ServerHost, Tag,
};

use crate::colours::Random;
use crate::sync::Locked;

/// A creature's box: width, height and eye height, in blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
}

/// One entity `entity_tick_post` tells: the level it ticked in, its ID and its type.
pub struct Ticked<'a> {
    pub dimension: &'a str,
    pub entity: u32,
    pub kind: &'a str,
}

/// From a mod's `entity_tick_post`: `tick` for each entity the server tells, one at a time (the game tells them in
/// batches, on both sides; the series' creatures live on the server, so a client's are left alone).
pub fn each_ticked(
    host: HostSide,
    event: &EntityTickPostEvent<'_>,
    mut tick: impl FnMut(&mut dyn ServerHost, &Ticked<'_>),
) {
    let HostSide::Server(host) = host else {
        return;
    };
    for (&entity, &kind) in event.entities.iter().zip(event.kinds) {
        tick(
            host,
            &Ticked {
                dimension: event.dimension,
                entity,
                kind,
            },
        );
    }
}

/// The series' creatures by entity type, with their size.
static OURS: Mutex<BTreeMap<&'static str, Size>> = Mutex::new(BTreeMap::new());

/// The prefix of our goals' names (`Goal::name`): every other goal of one of our creatures is its template's, taken off
/// when it joins the level.
pub const GOAL_PREFIX: &str = "creature:";

/// From the mod's `register` hook, for each of its creatures (`worms:worm`): its own box, its template's goals taken
/// off for the mod's own (the mod adds them from its `EntityPart`), and spared by monsters (`spared`).
pub fn ours(kind: &'static str, size: Size) {
    OURS.locked().insert(kind, size);
}

/// The box of one of the series' creatures.
pub fn size_of(kind: &str) -> Option<Size> {
    OURS.locked().get(kind).copied()
}

/// Our creatures' template's height (`minecraft:wandering_trader`), which a client keeps for them: `entity_size` isn't
/// asked for a client's copies (sunrise-org/sunrise#1134).
pub const TEMPLATE_HEIGHT: f32 = 1.95;

/// The base `minecraft:scale` of a creature much taller than its template, set so a client's box (the template's,
/// scaled) is as tall as its own: the player's melee and clicks pick it there (sunrise-org/sunrise#1134). Its renderer
/// divides it back out (`client_box_scale`).
static CLIENT_SCALE: Mutex<BTreeMap<&'static str, f32>> = Mutex::new(BTreeMap::new());

/// From the mod's `register`, for a creature much taller than its template: the scale each one gets as it joins (the
/// mod sets `minecraft:scale` on it), its height over the template's. A creature made only for drawing (the book's)
/// never joins: it keeps the template's size.
pub fn scale_client_box(kind: &'static str) -> f32 {
    let scale = size_of(kind).map_or(1.0, |s| s.height / TEMPLATE_HEIGHT);
    CLIENT_SCALE.locked().insert(kind, scale);
    scale
}

/// `scale_client_box` with the client box's height given: for a creature much lower than its template (the gecko), a
/// box its own height would be too narrow to hit (the template's width scaled as much), so a client gets one a little
/// taller and about its width.
pub fn scale_client_box_to(kind: &'static str, height: f32) -> f32 {
    let scale = height / TEMPLATE_HEIGHT;
    CLIENT_SCALE.locked().insert(kind, scale);
    scale
}

/// The base scale `scale_client_box` gave `kind`, 1 for the others.
pub fn client_box_scale(kind: &str) -> f32 {
    CLIENT_SCALE.locked().get(kind).copied().unwrap_or(1.0)
}

/// Whether entity type `kind` is a boat or a raft (vanilla's, or a mod's named so): one sitting in it is out of the
/// water's reach (the jellyfish's sting), frightens a shoal (the flying fish), is followed (the seagull).
pub fn is_boat(kind: &str) -> bool {
    kind.ends_with("boat") || kind.ends_with("raft")
}

/// Whether `kind` is one of the series' creatures.
pub fn is_ours(kind: &str) -> bool {
    OURS.locked().contains_key(kind)
}

/// From the library's `entity_size`: our creature's own box in place of its template's (a trader's), as much larger
/// or smaller as its `minecraft:scale` beyond its client box's (`scale_client_box`): a young elephant's stage. The
/// answer is its box as it is: the game scales it no further.
pub fn size(host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
    let Some(kind) = event.entity.kind(host) else {
        return;
    };
    let id = kind.id(host);
    let Some(s) = OURS.locked().get(id.as_str()).copied() else {
        return;
    };
    let scale = host
        .living(event.entity)
        .and_then(|l| l.attribute_value(host, "minecraft:scale"))
        .map_or(1.0, |v| v as f32 / client_box_scale(&id));
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    *event.size = [s.width * scale, s.height * scale, s.eye_height * scale];
}

/// From the library's `entity_join_level`: our creature `mob` loses its template's goals, keeping ours (named with
/// `GOAL_PREFIX`) and, but for a water creature (`aquatic`), `float` (it swims up in water). Goals are not saved, so
/// this runs at every join, a load from disk included.
pub fn clear_template_goals(host: &mut dyn ServerHost, mob: MobRef, aquatic: bool) {
    for list in [mob.goals(host), mob.target_goals(host)].into_iter().flatten() {
        for goal in list {
            // Float keeps a land creature from drowning; a water creature (`aquatic`) would float to the surface.
            if !goal.id.starts_with(GOAL_PREFIX) && (goal.id != "float" || aquatic) {
                mob.remove_goal(host, goal.id);
                mob.remove_target_goal(host, goal.id);
            }
        }
    }
}

/// Whether a mob of kind `entity` may not take a mob of kind `target` as its target (SPECS §3.4): our creatures are
/// copies of the wandering trader, which zombies and illagers hunt as they hunt villagers. From the library's
/// `living_change_target`, which cancels the change. Our own creatures may still target each other.
pub fn spared(entity: &str, target: &str) -> bool {
    is_ours(target) && !is_ours(entity)
}

/// Gives `target` (a mob or a player) effect `id` (`minecraft:poison`) for `ticks`.
pub fn give_effect(host: &mut dyn ServerHost, target: u32, id: &str, ticks: i32) {
    give_effect_level(host, target, id, ticks, 0);
}

/// `give_effect` at a level above the first (`amplifier` 1 for Luck II: the ladybugs).
pub fn give_effect_level(host: &mut dyn ServerHost, target: u32, id: &str, ticks: i32, amplifier: i32) {
    let (Some(effect), Some(living)) = (host.effect_key(id), host.entity(target).and_then(|e| host.living(e))) else {
        return;
    };
    living.add_effect(host, &ActiveEffect::new(effect, ticks, amplifier, false, true, true));
}

/// Entity `id`'s level and position, raised by `lift` blocks (where its particles and signs go).
pub fn place(host: &dyn ServerHost, id: u32, lift: f64) -> Option<(mod_api::LevelRef, [f64; 3])> {
    let e = host.entity(id)?;
    let at = e.position(host)?;
    Some((e.level(host)?, [at[0], at[1] + lift, at[2]]))
}

/// The UUID of the player whose entity is `entity`, if it is a player.
pub fn player_of(host: &dyn ServerHost, entity: u32) -> Option<u128> {
    host.players()
        .server_players()
        .into_iter()
        .find(|p| p.entity().id() == entity)
        .map(|p| p.uuid())
}

/// How far the nearest player in level `dimension` is from `at`, in blocks (`f64::MAX` with none there).
pub fn nearest_player(host: &dyn ServerHost, dimension: &str, at: [f64; 3]) -> f64 {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.dimension(host).is_some_and(|d| d.to_string() == dimension))
        .filter_map(|p| p.entity().position(host))
        .map(|p| crate::body::distance(p, at))
        .fold(f64::MAX, f64::min)
}

/// Where the nearest entity within `range` blocks of `at` that `keep` takes is (a monster, a fox or a wolf), if any.
pub fn nearest(
    host: &dyn Host,
    level: LevelRef,
    at: [f64; 3],
    range: f64,
    keep: impl Fn(EntityRef) -> bool,
) -> Option<[f64; 3]> {
    let r = range;
    let distance = |p: [f64; 3]| crate::body::distance(p, at);
    level
        .entities_in(
            host,
            [at[0] - r, at[1] - r, at[2] - r],
            [at[0] + r, at[1] + r, at[2] + r],
        )
        .unwrap_or_default()
        .into_iter()
        .filter(|e| keep(*e))
        .filter_map(|e| e.position(host))
        .filter(|p| distance(*p) <= r)
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
}

/// Where the nearest monster within `range` blocks of `at` is (what the toucan and the blackbird flee).
pub fn nearest_monster(host: &dyn Host, level: LevelRef, at: [f64; 3], range: f64) -> Option<[f64; 3]> {
    nearest(host, level, at, range, |e| {
        e.classification(host) == Some(MobCategory::Monster)
    })
}

/// Despawning, as vanilla's `Mob.checkDespawn` for ambient creatures: gone at once with no player within `GONE`
/// blocks, and one chance in `CHANCE` a tick with none within `NEAR`.
const GONE: f64 = 128.0;
const NEAR: f64 = 32.0;
const CHANCE: u64 = 800;

/// From the mod's `entity_tick_post`, for a small wild creature (a butterfly, a moth, a firefly, a worm): takes it out
/// of the world far from every player, unless `keep` (settled, say) or it has a name. Whether it was taken out.
pub fn despawn_far(host: &mut dyn ServerHost, dimension: &str, entity: u32, keep: bool) -> bool {
    if keep {
        return false;
    }
    let Some(e) = host.entity(entity) else {
        return false;
    };
    let Some(at) = e.position(host) else {
        return false;
    };
    let nearest = nearest_player(&*host, dimension, at);
    let gone = nearest > GONE || (nearest > NEAR && Random::new(entity).next().is_multiple_of(CHANCE));
    if !gone {
        return false;
    }
    // A name tag keeps it, as in vanilla, and so does being let out of a bucket (`aquatic::KEPT`).
    let named = e.nbt(host).is_some_and(|nbt| {
        let kept = matches!(nbt.get(&"Tags".into()), Some(Tag::List(tags))
            if tags.iter().any(|t| matches!(t, Tag::String(s) if s.to_string_lossy() == crate::aquatic::KEPT)));
        kept || matches!(nbt.get(&"CustomName".into()), Some(t) if !matches!(t, Tag::End))
    });
    !named && e.discard(host)
}
