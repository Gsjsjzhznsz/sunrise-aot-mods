//! Incense (milestone 2): the Incense Altar (BlockIncenseAltar, TileIncenseAltar, IncenseAltarHandler), the path blocks
//! (BlockPath, IIncensePath), tranquility (IncenseTranquilityRegistry with BloodMagicCorePlugin's handlers and values),
//! the player's incense (IncenseHelper) and what it is for: the Sacrificial Dagger held under incense gives most of
//! the player's health at once (PlayerSacrificeHelper.sacrificePlayerHealth).
//!
//! The altar looks every 100 ticks for square rings of path around it (ring `d` blocks out, from 2, of paths whose
//! level is at least `d - 2`, at one height within five blocks of it) and adds up the tranquility of the blocks on
//! and above each ring; its incense (`incenseAddition`) follows from the tranquility, capped by the rings. Players
//! within five blocks gain a hundredth of it a tick, up to it.
//!
//! IncenseAltarHandler's components: Java registers none, so the components never cap the bonus (4.5, the top tier);
//! the Weak and Strong Tau crops of a later milestone are left out of the tranquility table until they are ported.

use crate::util::*;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const INCENSE_ALTAR: &str = "bloodmagic:incensealtar";

/// EnumTranquilityType.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tranquility {
    Plant,
    Crop,
    Tree,
    Earthen,
    Water,
    Fire,
    Lava,
}

/// IncenseAltarHandler's tables.
pub const INCENSE_BONUSES: [f64; 6] = [0.2, 0.6, 1.2, 2.0, 3.0, 4.5];
pub const TRANQUILITY_REQUIRED: [f64; 6] = [0.0, 6.0, 14.14, 28.0, 44.09, 83.14];
pub const ROADS_REQUIRED: [i32; 7] = [0, 1, 4, 6, 8, 10, 12];

/// getMaxIncenseBonusFromComponents with no components registered: every tier's step, the top bonus.
pub fn max_bonus_from_components() -> f64 {
    let mut accumulated = 0.0;
    for i in 0..INCENSE_BONUSES.len() {
        let previous = if i == 0 { 0.0 } else { INCENSE_BONUSES[i - 1] };
        accumulated += INCENSE_BONUSES[i] - previous;
    }
    accumulated
}

/// getMaxIncenseBonusFromRoads.
pub fn max_bonus_from_roads(roads: i32) -> f64 {
    let mut previous = 0.0;
    for i in 0..INCENSE_BONUSES.len() {
        if roads >= ROADS_REQUIRED[i] {
            previous = INCENSE_BONUSES[i];
        } else {
            return previous;
        }
    }
    previous
}

/// getIncenseBonusFromComponents: the bonus the tranquility reaches (between two tiers, in proportion), capped.
pub fn incense_bonus(tranquility: f64, roads: i32) -> f64 {
    let max = max_bonus_from_components().min(max_bonus_from_roads(roads));
    let mut possible = 0.0;
    for i in 0..INCENSE_BONUSES.len() {
        if tranquility >= TRANQUILITY_REQUIRED[i] {
            possible = INCENSE_BONUSES[i];
        } else if i >= 1 {
            possible += (INCENSE_BONUSES[i] - possible) * (tranquility - TRANQUILITY_REQUIRED[i - 1])
                / (TRANQUILITY_REQUIRED[i] - TRANQUILITY_REQUIRED[i - 1]);
            break;
        }
    }
    max.min(possible)
}

/// What TileIncenseAltar.recheckConstruction finds.
#[derive(Clone, Debug, PartialEq)]
pub struct Construction {
    pub road_distance: i32,
    pub tranquility: f64,
    pub incense_addition: f64,
}

/// Direction.from2DDataValue(0..4) as x/z steps, with getClockWise of each.
const FACINGS: [([i32; 2], [i32; 2]); 4] = [
    ([0, 1], [-1, 0]),  // south, clockwise west
    ([-1, 0], [0, -1]), // west, clockwise north
    ([0, -1], [1, 0]),  // north, clockwise east
    ([1, 0], [0, 1]),   // east, clockwise south
];

/// TileIncenseAltar.recheckConstruction, over the world through `path` (a block's IIncensePath level) and `calm`
/// (its tranquility).
pub fn recheck(center: Pos, path: impl Fn(Pos) -> Option<i32>, calm: impl Fn(Pos) -> Option<(Tranquility, f64)>) -> Construction {
    const MAX_CHECK_RANGE: i32 = 5;
    let mut y_offset = 0;
    let mut map: BTreeMap<Tranquility, f64> = BTreeMap::new();
    let road_distance;
    let mut distance = 2;
    loop {
        let mut can_form_road = false;
        for i in (-MAX_CHECK_RANGE + y_offset)..=(MAX_CHECK_RANGE + y_offset) {
            can_form_road = FACINGS.iter().all(|&(facing, clockwise)| {
                (-1..=1).all(|j| {
                    let at = [
                        center[0] + facing[0] * distance + clockwise[0] * j,
                        center[1] + i,
                        center[2] + facing[1] * distance + clockwise[1] * j,
                    ];
                    path(at).is_some_and(|level| level >= distance - 2)
                })
            });
            if can_form_road {
                y_offset = i;
                break;
            }
        }
        if !can_form_road {
            road_distance = distance - 2;
            break;
        }
        for i in -distance..=distance {
            for j in -distance..=distance {
                if i.abs() != distance && j.abs() != distance {
                    continue;
                }
                for y in y_offset..=2 + y_offset {
                    if let Some((kind, value)) = calm(offset(center, [i, y, j])) {
                        *map.entry(kind).or_insert(0.0) += value;
                    }
                }
            }
        }
        distance += 1;
    }
    let applied: f64 = map.values().map(|v| v.sqrt()).sum();
    Construction { road_distance, tranquility: applied, incense_addition: incense_bonus(applied, road_distance) }
}

/// PlayerSacrificeHelper.incrementIncense: the player's incense rises by `increment`, up to `addition`; false when
/// it is already there (or below `min`). The second value is the new incense, the third whether it reached the top
/// (IncenseHelper.setMaxIncense).
pub fn increment(current: f64, min: f64, addition: f64, step: f64) -> Option<(f64, bool)> {
    if current < min || current >= addition {
        return None;
    }
    let amount = current + step.min(addition - current);
    Some((amount, amount == addition))
}

/// PlayerSacrificeHelper.sacrificePlayerHealth's numbers: the health given (down to a tenth of the maximum) and the
/// LP it makes (`(int) (sacrificedHealth * sacrificialDaggerConversion * (1 + incense))`, float then double).
pub fn health_sacrifice(health: f32, max_health: f32, incense: f64) -> Option<(f32, i32)> {
    if incense < 0.0 || health <= max_health / 10.0 {
        return None;
    }
    let sacrificed = health - max_health / 10.0f32;
    let lp = (f64::from(sacrificed * crate::dagger::DAGGER_CONVERSION as f32) * (1.0 + incense)) as i32;
    Some((max_health / 10.0f32, lp))
}

// ---- In the world.

/// Tags and keys looked up at registration.
pub struct Keys {
    candles: TagKey<BlockKey>,
    logs: TagKey<BlockKey>,
    leaves: TagKey<BlockKey>,
    fire: TagKey<BlockKey>,
    grass: TagKey<BlockKey>,
    pub flame: ParticleKey,
    pub incense: AttachmentKey<Compound>,
}

pub static KEYS: OnceLock<Keys> = OnceLock::new();

const INCENSE_CODEC: AttachmentCodec<Compound> = AttachmentCodec {
    encode: |c, _| Ok(Some(c.clone())),
    decode: |c, _| Ok(c.clone()),
};

pub fn register(r: &mut dyn Registrar) {
    let Ok(incense) = r.register_attachment_type(AttachmentDescriptor::new("bloodmagic:incense", Compound::new).serialize(INCENSE_CODEC)) else {
        return;
    };
    let mut tag = |id: &str| r.tag_key(id).typed::<BlockKey>();
    let keys = Keys {
        candles: tag("minecraft:candles"),
        logs: tag("minecraft:logs"),
        leaves: tag("sunrise:class/leaves"),
        fire: tag("sunrise:class/fire"),
        grass: tag("sunrise:class/grass"),
        flame: r.particle_key("minecraft:flame"),
        incense,
    };
    let _ = KEYS.set(keys);
}

/// IncenseHelper: the player's incense (`BM:CurrentIncense`, `BM:MaxIncenseFromLastAltar`), kept on the player as
/// Java keeps it in the player's persistent data.
pub fn player_incense(host: &mut dyn ServerHost, player: u128) -> f64 {
    let Some(keys) = KEYS.get() else { return 0.0 };
    key_get(host, keys, player).map_or(0.0, |c| get_d(&c, "BM:CurrentIncense"))
}

fn key_get(host: &mut dyn ServerHost, keys: &Keys, player: u128) -> Option<Compound> {
    keys.incense.get_existing(host, Holder::Player(player), |v| v.cloned()).ok().flatten()
}

pub fn set_player_incense(host: &mut dyn ServerHost, player: u128, amount: f64, max: Option<f64>) {
    let Some(keys) = KEYS.get() else { return };
    let mut data = key_get(host, keys, player).unwrap_or_default();
    set_d(&mut data, "BM:CurrentIncense", amount);
    if let Some(max) = max {
        set_d(&mut data, "BM:MaxIncenseFromLastAltar", max);
    }
    let _ = keys.incense.set(host, Holder::Player(player), data);
}

/// The IIncensePath level of the block at `pos`.
fn path_level(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<i32> {
    match block_id(host, level, pos)?.strip_prefix("bloodmagic:")? {
        "woodbrickpath" | "woodtilepath" => Some(2),
        "stonebrickpath" | "stonetilepath" => Some(4),
        "wornstonebrickpath" | "wornstonetilepath" => Some(6),
        "obsidianbrickpath" | "obsidiantilepath" => Some(8),
        _ => None,
    }
}

/// IncenseTranquilityRegistry.getTranquilityOfBlock: the first handler that answers, in BloodMagicCorePlugin's order
/// (candles, leaves, fire, grass, logs, a waterlogged block holding a source, then the value table).
fn tranquility_of(host: &dyn Host, keys: &Keys, level: LevelRef, pos: Pos) -> Option<(Tranquility, f64)> {
    use Tranquility::*;
    let state = level.block_state(host, pos)?;
    let tags = host.tags();
    let is = |tag: TagKey<BlockKey>| state.is_in_tag(tags, tag) == Some(true);
    if is(keys.candles) {
        return Some((Fire, 0.2));
    }
    if is(keys.leaves) {
        return Some((Plant, 1.0));
    }
    if is(keys.fire) {
        return Some((Fire, 1.0));
    }
    if is(keys.grass) {
        return Some((Earthen, 0.5));
    }
    if is(keys.logs) {
        return Some((Tree, 1.0));
    }
    let states = host.block_states();
    let waterlogged = level.block_property(host, pos, "waterlogged") == Some("true");
    if waterlogged && state.fluid_state(&states).is_some_and(|f| f.is_source()) {
        return Some((Water, 1.0));
    }
    let id = block_id(host, level, pos)?;
    Some(match id.as_str() {
        "minecraft:lava" => (Lava, 1.2),
        "minecraft:water" => (Water, 1.0),
        "bloodmagic:life_essence_fluid" => (Water, 1.5),
        "minecraft:netherrack" => (Fire, 0.5),
        "minecraft:dirt" => (Earthen, 0.25),
        "minecraft:farmland" => (Earthen, 1.0),
        "minecraft:potatoes" | "minecraft:carrots" | "minecraft:wheat" | "minecraft:nether_wart" | "minecraft:beetroots" => (Crop, 1.0),
        "minecraft:crimson_nylium" | "minecraft:warped_nylium" => (Fire, 0.75),
        "minecraft:nether_wart_block" | "minecraft:warped_wart_block" => (Plant, 1.0),
        "minecraft:soul_sand" | "minecraft:soul_soil" => (Earthen, 0.75),
        "minecraft:soul_fire" => (Fire, 1.2),
        "minecraft:vine" => (Plant, 0.25),
        "minecraft:weeping_vines" | "minecraft:twisting_vines" | "minecraft:cave_vines" => (Plant, 0.5),
        _ => return None,
    })
}

/// TileIncenseAltar.tick on the server.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let Some(keys) = KEYS.get() else { return };
    // incenseArea: the 11-block cube from -5 to +5 around the altar; players whose boxes touch it.
    let lo = [pos[0] - 5, pos[1] - 5, pos[2] - 5].map(f64::from);
    let hi = [pos[0] + 6, pos[1] + 6, pos[2] + 6].map(f64::from);
    let players: Vec<PlayerRef> = host
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(&*host) == Some(level))
        .filter(|p| {
            p.entity().bounding_box(&*host).is_some_and(|[a, b]| (0..3).all(|k| a[k] < hi[k] && b[k] > lo[k]))
        })
        .collect();
    if players.is_empty() {
        return;
    }
    if level.game_time(&*host).unwrap_or(0) % 100 == 0 {
        let found = recheck(pos, |at| path_level(&*host, level, at), |at| tranquility_of(&*host, keys, level, at));
        set_d(&mut fields.nbt, "tranquility", found.tranquility);
        set_d(&mut fields.nbt, "incenseAddition", found.incense_addition);
    }
    let addition = get_d(&fields.nbt, "incenseAddition");
    let mut performed = false;
    for p in players {
        let Some(uuid) = p.entity().uuid(host) else { continue };
        let current = player_incense(host, uuid);
        if let Some((amount, top)) = increment(current, 0.0, addition, addition / 100.0) {
            set_player_incense(host, uuid, amount, top.then_some(addition));
            performed = true;
        }
    }
    if performed && next_int(4) == 0 {
        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.2, f64::from(pos[2]) + 0.5];
        level.send_particles(host, &ParticleOptions::simple(keys.flame), None, at, [0.02, 0.03, 0.02], 0.0, 1);
    }
}

/// TileIncenseAltar.recheckConstruction from outside its tick (the Seer's and Divination Sigils): its tranquility
/// and bonus, saved back.
pub fn recheck_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> Option<(f64, f64)> {
    if block_id(&*host, level, pos).as_deref() != Some(INCENSE_ALTAR) {
        return None;
    }
    let keys = KEYS.get()?;
    let entity = host.block_entity(level, pos)?;
    let found = recheck(pos, |at| path_level(&*host, level, at), |at| tranquility_of(&*host, keys, level, at));
    let mut tag = Compound::new();
    set_d(&mut tag, "tranquility", found.tranquility);
    set_d(&mut tag, "incenseAddition", found.incense_addition);
    let _ = entity.merge_data(host, tag);
    Some((found.tranquility, found.incense_addition))
}

/// PlayerSacrificeHelper.sacrificePlayerHealth: with an altar within reach, the player's health down to a tenth of
/// its maximum, the LP into the altar (as self-sacrifice), and the incense gone.
pub fn sacrifice_health(host: &mut dyn ServerHost, player: u128) -> bool {
    let Some(p) = host.player(player) else { return false };
    let living = LivingRef::new(p.entity());
    let (Some(health), Some(max)) = (living.health(&*host), living.max_health(&*host)) else { return false };
    let incense = player_incense(host, player);
    let Some((left, lp)) = health_sacrifice(health, max, incense) else { return false };
    let (Some(level), Some(feet)) = (p.level(&*host), p.entity().block_position(&*host)) else { return false };
    if !crate::altar_block::find_and_fill_altar(host, level, feet, lp, false) {
        return false;
    }
    let _ = living.set_health(host, left);
    set_player_incense(host, player, 0.0, None);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonus_tables() {
        assert_eq!(max_bonus_from_components(), 4.5);
        assert_eq!(max_bonus_from_roads(0), 0.2);
        assert_eq!(max_bonus_from_roads(3), 0.6);
        assert_eq!(max_bonus_from_roads(10), 4.5);
        // Nothing around: tier 0's 0.2.
        assert_eq!(incense_bonus(0.0, 0), 0.2);
        // Half way from 6 to 14.14 with roads enough: between 0.6 and 1.2.
        let b = incense_bonus(10.07, 4);
        assert!((b - (0.6 + 0.6 * (10.07 - 6.0) / 8.14)).abs() < 1e-12);
        // Capped by the roads.
        assert_eq!(incense_bonus(100.0, 1), 0.6);
        assert_eq!(incense_bonus(100.0, 12), 4.5);
    }

    #[test]
    fn rings_of_path_and_their_tranquility() {
        // Stone paths (level 4) for rings 2 to 6 on the altar's level, leaves on every ring block.
        let path = |at: Pos| {
            let r = at[0].abs().max(at[2].abs());
            (at[1] == 0 && (2..=6).contains(&r)).then_some(4)
        };
        let calm = |at: Pos| (at[1] == 1).then_some((Tranquility::Plant, 1.0));
        let c = recheck([0, 0, 0], path, calm);
        // Ring 7 needs level 5: the road is 7 - 2 = 5 long.
        assert_eq!(c.road_distance, 5);
        // Ring d has 8d blocks: 16 + 24 + 32 + 40 + 48 = 160 plant, sqrt 160.
        assert!((c.tranquility - 160f64.sqrt()).abs() < 1e-12);
        assert_eq!(c.incense_addition, incense_bonus(160f64.sqrt(), 5));
    }

    #[test]
    fn no_road() {
        let c = recheck([0, 0, 0], |_| None, |_| Some((Tranquility::Fire, 9.0)));
        assert_eq!((c.road_distance, c.tranquility, c.incense_addition), (0, 0.0, 0.2));
    }

    #[test]
    fn incense_rises_to_the_altars() {
        assert_eq!(increment(0.0, 0.0, 2.0, 0.02), Some((0.02, false)));
        assert_eq!(increment(1.99, 0.0, 2.0, 0.02), Some((2.0, true)));
        assert_eq!(increment(2.0, 0.0, 2.0, 0.02), None);
    }

    #[test]
    fn health_into_lp() {
        // 20 health, max 20, incense 2: 18 given, (int) (1800 * 3) = 5400 LP.
        assert_eq!(health_sacrifice(20.0, 20.0, 2.0), Some((2.0, 5400)));
        // At a tenth already: nothing.
        assert_eq!(health_sacrifice(2.0, 20.0, 1.0), None);
    }
}
