//! Demon will crystals (milestone 3): the crystal clusters (BlockDemonCrystal and TileDemonCrystal, one block per will
//! type), the crystal items (ItemDemonCrystal, 50 will each), the Demon Crystallizer (TileDemonCrystallizer: a raw
//! cluster of the chunk's strongest will above it) and the Demon Pylon (TileDemonPylon: pulls will from the chunks
//! 16 blocks away).
//!
//! A cluster has `age` 0..6 (1..7 crystals) and `attached` (the face it grows from). Each second it drains its type
//! from the chunk's aura (45 will a full crystal, 1/200 * sqrt(will/200) a second; a cluster of another type uses raw
//! will at 90 and 0.6 of the speed) and grows a crystal every 5 seconds once a whole one is stored. A player holding
//! more than 512 will of their main type knocks a crystal off by hand; breaking it drops `age + 1` crystals.
//!
//! Not ported: catalysts (`applyCatalyst`, which come with the Alchemy Table's catalyst items) and the will gauge.

use crate::util::*;
use crate::will::WillType;
use mod_api::*;
use std::sync::OnceLock;

/// The clusters, their will and their crystal item.
pub const CLUSTERS: [(&str, WillType, &str); 5] = [
    ("bloodmagic:rawdemoncrystal", WillType::Default, "bloodmagic:defaultcrystal"),
    ("bloodmagic:corrosivedemoncrystal", WillType::Corrosive, "bloodmagic:corrosivecrystal"),
    ("bloodmagic:destructivedemoncrystal", WillType::Destructive, "bloodmagic:destructivecrystal"),
    ("bloodmagic:vengefuldemoncrystal", WillType::Vengeful, "bloodmagic:vengefulcrystal"),
    ("bloodmagic:steadfastdemoncrystal", WillType::Steadfast, "bloodmagic:steadfastcrystal"),
];

const SAME_RATE: f64 = 45.0;
const DEFAULT_RATE: f64 = 90.0;
const WRONG_WILL_DELAY: f64 = 0.6;
/// ItemDemonCrystal.getDiscretization.
pub const DISCRETE: f64 = 50.0;

const DIR_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const DIR_STEP: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

fn dir_of(name: &str) -> Option<usize> {
    DIR_NAMES.iter().position(|&n| n == name)
}

pub fn cluster_of_id(id: &str) -> Option<WillType> {
    CLUSTERS.iter().find(|c| c.0 == id).map(|c| c.1)
}

fn cluster_id(t: WillType) -> &'static str {
    CLUSTERS.iter().find(|c| c.1 == t).map_or(CLUSTERS[0].0, |c| c.0)
}

fn crystal_item(t: WillType) -> &'static str {
    CLUSTERS.iter().find(|c| c.1 == t).map_or(CLUSTERS[0].2, |c| c.2)
}

/// The crystal items' keys, looked up once (can_place_item has no host).
static CRYSTAL_ITEMS: OnceLock<Vec<(ItemKey, WillType)>> = OnceLock::new();

pub fn remember_items(host: &dyn Host) {
    let _ = CRYSTAL_ITEMS.set(CLUSTERS.iter().filter_map(|c| Some((item_key(host, c.2)?, c.1))).collect());
}

/// IDiscreteDemonWill: a crystal item's will type.
pub fn crystal_type(stack: &ItemStack) -> Option<WillType> {
    CRYSTAL_ITEMS.get()?.iter().find(|(k, _)| *k == stack.item()).map(|(_, t)| *t)
}

// ---- Support (canSurvive).

const FACES: [BlockFace; 6] =
    [BlockFace::Down, BlockFace::Up, BlockFace::North, BlockFace::South, BlockFace::West, BlockFace::East];

/// BlockDemonCrystal.canSurvive: the block behind (opposite `attached`) is sturdy (isFaceSturdy, FULL) on the face
/// toward the cluster.
fn can_survive(host: &dyn Host, level: LevelRef, pos: Pos, attached: usize) -> bool {
    let behind = offset(pos, DIR_STEP[attached ^ 1]);
    level.block_face_sturdy(host, behind, FACES[attached], SupportType::Full).unwrap_or(false)
}

/// Direction.orderedByNearest: the six directions by how close they are to where the entity looks.
fn ordered_by_nearest(yaw: f32, pitch: f32) -> Vec<usize> {
    let (yr, pr) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let look = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    let mut dirs: Vec<usize> = (0..6).collect();
    let dot = |d: usize| {
        let s = DIR_STEP[d];
        f64::from(s[0]) * look[0] + f64::from(s[1]) * look[1] + f64::from(s[2]) * look[2]
    };
    dirs.sort_by(|&a, &b| dot(b).total_cmp(&dot(a)));
    dirs
}

fn cluster_state(host: &dyn Host, t: WillType, age: i32, attached: usize) -> Option<BlockState> {
    host.block_state_id(&format!("{}[age={age},attached={}]", cluster_id(t), DIR_NAMES[attached]))
}

/// A cluster's block item: BlockDemonCrystal.getStateForPlacement (BlockPlaceContext.getNearestLookingDirections: the
/// clicked face first, then the player's nearest directions; the first `attached` that can survive).
pub fn place(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos, face: Pos, t: WillType) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let states = host.block_states();
    let clicked = level.block_state(&*host, pos)?;
    let replace_clicked = states.replaceable(clicked).unwrap_or(false);
    let at = if replace_clicked { pos } else { offset(pos, face) };
    let here = level.block_state(&*host, at)?;
    if !host.block_states().replaceable(here).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let rot = p.entity().rotation(&*host).unwrap_or([0.0, 0.0]);
    let mut looking = ordered_by_nearest(rot[0], rot[1]);
    if !replace_clicked && let Some(clicked_face) = DIR_STEP.iter().position(|&s| s == face) {
        let toward = clicked_face ^ 1;
        looking.retain(|&d| d != toward);
        looking.insert(0, toward);
    }
    let Some(attached) = looking.into_iter().map(|d| d ^ 1).find(|&a| can_survive(&*host, level, at, a)) else {
        return Some(InteractionResult::Fail);
    };
    let state = cluster_state(&*host, t, 0, attached)?;
    if !matches!(level.set_block(host, at, state, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
        return Some(InteractionResult::Fail);
    }
    let middle = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
    let _ = level.play_sound(host, "minecraft:block.stone.place", middle, SoundSource::Blocks, 1.0, 0.8, None);
    if !p.has_infinite_materials(&*host).unwrap_or(false)
        && let Some(held) = crate::orbs::held(host, player, hand)
    {
        let place = ItemPlace::PlayerHand { player, hand };
        let resource = ItemResource::of(&held);
        let _ = host.transaction(|host, tx| if place.extract(host, tx, &resource, 1) == Ok(1) { Ok(()) } else { Err(()) });
    }
    Some(InteractionResult::Success)
}

/// The cluster's `age` and `attached`.
fn cluster_props(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<(i32, usize)> {
    let age = level.block_property(host, pos, "age")?.parse().ok()?;
    let attached = dir_of(level.block_property(host, pos, "attached")?)?;
    Some((age, attached))
}

/// setCrystalCount.
fn set_count(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, t: WillType, count: i32) -> bool {
    let Some((_, attached)) = cluster_props(&*host, level, pos) else { return false };
    let Some(state) = cluster_state(&*host, t, count - 1, attached) else { return false };
    matches!(level.set_block(host, pos, state, BlockUpdateFlags::from_bits_retain(3)), Ok(true))
}

// ---- TileDemonCrystal.

/// The cluster's saved fields (a new cluster's: rate 45, speed 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    pub progress: f64,
    pub injected: f64,
    pub speed: f64,
    pub applied_rate: f64,
}

impl Cluster {
    pub fn read(tag: &Compound) -> Cluster {
        // A cluster never saved has none of the keys: TileDemonCrystal's defaults.
        if !tag.contains_key(&java("progress")) {
            return Cluster { progress: 0.0, injected: 0.0, speed: 1.0, applied_rate: SAME_RATE };
        }
        Cluster {
            progress: get_d(tag, "progress"),
            injected: get_d(tag, "injectedWill"),
            speed: get_d(tag, "speedModifier"),
            applied_rate: get_d(tag, "appliedConversionRate"),
        }
    }

    pub fn write(&self, tag: &mut Compound, t: WillType) {
        set_d(tag, "progress", self.progress);
        set_d(tag, "injectedWill", self.injected);
        set_d(tag, "speedModifier", self.speed);
        set_d(tag, "appliedConversionRate", self.applied_rate);
        if t == WillType::Default {
            tag.remove(&java("demonWillType"));
        } else {
            set_s(tag, "demonWillType", &t.name().to_ascii_uppercase());
        }
        if !tag.contains_key(&java("placement")) {
            set_i(tag, "placement", 1);
        }
    }

    /// getCrystalGrowthPerSecond.
    pub fn growth(&self, will: f64) -> f64 {
        let speed = 1.0 / 200.0 * (will / 200.0).sqrt();
        if self.speed > 0.0 { speed * self.speed } else { speed }
    }

    /// One second of growth (onUpdate's every-20-ticks body without checkAndGrowCrystal). `aura(type, None)` reads the
    /// chunk's will and `aura(type, Some(amount))` drains it.
    pub fn grow_second(&mut self, t: WillType, mut aura: impl FnMut(WillType, Option<f64>) -> f64) {
        let value = aura(t, None);
        if value >= 0.5 {
            let mut next = self.growth(value);
            let buffer_rate = SAME_RATE - self.applied_rate;
            let rate = self.applied_rate.min(SAME_RATE);
            if self.injected > 0.0 && buffer_rate > 0.0 {
                next = (self.injected / buffer_rate).min(next);
            }
            next = (aura(t, Some(next * rate)) / rate).min(next);
            self.progress += next;
            if self.injected > 0.0 && buffer_rate > 0.0 {
                self.injected = (self.injected - next * buffer_rate).max(0.0);
                if self.injected <= 0.0 {
                    self.applied_rate = SAME_RATE;
                    self.speed = 1.0;
                }
            }
        } else if t != WillType::Default {
            let value = aura(WillType::Default, None);
            if value > 0.5 {
                let next = self.growth(value) * WRONG_WILL_DELAY;
                self.progress += aura(WillType::Default, Some(next * DEFAULT_RATE)) / DEFAULT_RATE;
            }
        }
        if self.speed <= 0.0 {
            self.speed = 1.0;
        }
    }
}

/// TileDemonCrystal.onUpdate on the server. Java's tick counter isn't saved; the level's time stands in for it.
pub fn cluster_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let time = level.game_time(&*host).unwrap_or(0);
    if time % 20 != 0 {
        return;
    }
    let Some(t) = block_id(&*host, level, pos).as_deref().and_then(cluster_of_id) else { return };
    let Some((age, _)) = cluster_props(&*host, level, pos) else { return };
    let count = age + 1;
    if count >= 7 {
        return;
    }
    let mut c = Cluster::read(&fields.nbt);
    c.grow_second(t, |k, drain| match drain {
        None => crate::aura::current(host, pos, k),
        Some(amount) => crate::aura::drain(host, pos, k, amount, true),
    });
    // checkAndGrowCrystal.
    if c.progress >= 1.0 && time % 100 == 0 {
        c.progress -= 1.0;
        set_count(host, level, pos, t, count + 1);
    }
    c.write(&mut fields.nbt, t);
}

/// The clusters' states (by `attached`) and air, looked up once with a full Host: `update_shape` gets only a level.
struct States {
    attached: std::collections::HashMap<BlockState, usize>,
    air: BlockState,
}

static STATES: OnceLock<States> = OnceLock::new();

pub fn cache_states(host: &dyn Host) {
    if STATES.get().is_some() {
        return;
    }
    let mut attached = std::collections::HashMap::new();
    for (_, t, _) in CLUSTERS {
        for age in 0..7 {
            for dir in 0..6 {
                if let Some(state) = cluster_state(host, t, age, dir) {
                    attached.insert(state, dir);
                }
            }
        }
    }
    if let Some(air) = host.block_state_id("minecraft:air") {
        let _ = STATES.set(States { attached, air });
    }
}

/// BlockDemonCrystal.updateShape: air when the block behind the cluster changed and can no longer hold it
/// (canSurvive). Where the level view can't answer isFaceSturdy, only a support turned to air breaks it.
pub fn update_shape(
    level: &dyn LevelHost,
    state: BlockState,
    direction: Direction,
    neighbour_pos: Pos,
    neighbour: BlockState,
) -> Option<BlockState> {
    let states = STATES.get()?;
    let &attached = states.attached.get(&state)?;
    if crate::table::dir_index(direction) != attached ^ 1 {
        return None;
    }
    let sturdy = level.block_face_sturdy(neighbour_pos, FACES[attached], SupportType::Full).unwrap_or(neighbour != states.air);
    (!sturdy).then_some(states.air)
}

/// PlayerDemonWillHandler.getTotalDemonWill: the player's souls of `t` and every gem's will of `t`.
pub(crate) fn player_will(host: &mut dyn ServerHost, player: u128, t: WillType) -> f64 {
    host.player(player).and_then(|p| crate::will::carried(&*host, p, t)).unwrap_or(0.0)
}

/// PlayerDemonWillHandler.getLargestWillType, as Java has it: it never raises its maximum, so the last type with more
/// than the raw will wins.
pub(crate) fn largest_type(host: &mut dyn ServerHost, player: u128) -> WillType {
    let max = player_will(host, player, WillType::Default);
    let mut kind = WillType::Default;
    for t in crate::will::TYPES {
        if player_will(host, player, t) > max {
            kind = t;
        }
    }
    kind
}

/// BlockDemonCrystal.use on the server: with more than 512 will of their main type (and not a creative player holding
/// a crystal) the player knocks one crystal off; a creative player holding a crystal grows the cluster by one.
pub fn cluster_use(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let p = host.player(click.player)?;
    let level = p.level(&*host)?;
    let t = block_id(&*host, level, click.pos).as_deref().and_then(cluster_of_id)?;
    let (age, _) = cluster_props(&*host, level, click.pos)?;
    let count = age + 1;
    let creative = p.has_infinite_materials(&*host).unwrap_or(false);
    let holds_crystal = crate::orbs::held(host, click.player, click.hand).is_some_and(|s| crystal_type(&s).is_some());
    let main = largest_type(host, click.player);
    if player_will(host, click.player, main) > 512.0 && !(holds_crystal && creative) && count > 1 {
        // dropSingleCrystal: Containers.dropItemStack at the block's corner.
        let stack = item_key(&*host, crystal_item(t)).and_then(|k| ItemStack::new(k, 1));
        if let Some(stack) = stack
            && set_count(host, level, click.pos, t, count - 1)
        {
            let [x, y, z] = click.pos;
            let _ = level.spawn_item(host, f64::from(x), f64::from(y), f64::from(z), stack, 0);
            return Some(InteractionResult::Success);
        }
    }
    if creative && holds_crystal && count < 7 {
        set_count(host, level, click.pos, t, count + 1);
    }
    None
}

// ---- TileDemonCrystallizer.

const WILL_TO_FORM: f64 = 99.0;
const FORMATION_TIME: f64 = 1000.0;

/// WorldDemonWillHandler.getHighestDemonWillType: the first type with the most will (raw when there is none).
pub fn highest(h: &crate::aura::Holder) -> WillType {
    let mut max = 0.0;
    let mut kind = WillType::Default;
    for t in crate::will::TYPES {
        if h.get(t) > max {
            max = h.get(t);
            kind = t;
        }
    }
    kind
}

/// TileDemonCrystallizer.onUpdate: with air above and at least 99 of the chunk's strongest will, a counter rises by 1
/// a tick; at 1000 that will forms a new cluster of its type above (99 drained).
pub fn crystallizer_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let above = offset(pos, [0, 1, 0]);
    let empty = level.block_state(&*host, above).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false));
    if !empty {
        return;
    }
    let aura = crate::aura::chunk_will(host, pos);
    let t = highest(&aura);
    if aura.get(t) < WILL_TO_FORM {
        return;
    }
    let mut counter = get_d(&fields.nbt, "internalCounter") + 1.0;
    if counter >= FORMATION_TIME
        && crate::aura::drain(host, pos, t, WILL_TO_FORM, false) >= WILL_TO_FORM
        && let Some(state) = cluster_state(&*host, t, 0, 1)
        && matches!(level.set_block(host, above, state, BlockUpdateFlags::from_bits_retain(3)), Ok(true))
        && host.block_entity(level, above).is_some()
    {
        crate::aura::drain(host, pos, t, WILL_TO_FORM, true);
        counter = 0.0;
    }
    set_d(&mut fields.nbt, "internalCounter", counter);
}

// ---- TileDemonPylon.

/// TileDemonPylon.onUpdate: for each type, from each chunk 16 blocks away (south, west, north, east) holding more
/// than this one had at the start, half the difference (at most 1) moves here.
pub fn pylon_tick(host: &mut dyn ServerHost, _level: LevelRef, pos: Pos, _fields: &mut item::containers::ModBlockEntityFields) {
    // The five chunks are read once and written only when will moved (the same sums as reading each per type).
    let sides = [[0, 0, 16], [-16, 0, 0], [0, 0, -16], [16, 0, 0]].map(|side| offset(pos, side));
    let mut here = crate::aura::chunk_will(host, pos);
    let mut there = sides.map(|at| crate::aura::chunk_will(host, at));
    let mut moved = [false; 4];
    for t in crate::will::TYPES {
        let start = here.get(t);
        for (i, holder) in there.iter_mut().enumerate() {
            let amount = holder.get(t);
            if amount > start {
                let want = ((amount - start) / 2.0).min(1.0);
                let drained = holder.drain(t, holder.get(t).min(want));
                here.will[crate::will::TYPES.iter().position(|&k| k == t).unwrap_or(0)] += drained;
                moved[i] = true;
            }
        }
    }
    if moved.iter().any(|&m| m) {
        for (i, at) in sides.into_iter().enumerate() {
            if moved[i] {
                crate::aura::store(host, at, &there[i]);
            }
        }
        crate::aura::store(host, pos, &here);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_directions_follow_the_look() {
        // Looking straight down: down first, up last.
        let d = ordered_by_nearest(0.0, 90.0);
        assert_eq!((d[0], d[5]), (0, 1));
        // Yaw 0 looks south (+z).
        assert_eq!(ordered_by_nearest(0.0, 0.0)[0], 3);
    }

    #[test]
    fn a_second_of_growth() {
        let mut c = Cluster::read(&Compound::new());
        assert_eq!((c.speed, c.applied_rate), (1.0, 45.0));
        let mut drained = 0.0;
        c.grow_second(WillType::Default, |_, d| match d {
            None => 200.0,
            Some(a) => {
                drained += a;
                a
            }
        });
        // 1/200 * sqrt(1) of a crystal, at 45 will a crystal.
        assert_eq!(c.progress, 0.005);
        assert!((drained - 0.225).abs() < 1e-12);
        // A corrosive cluster in raw will: 0.6 of the speed at 90 a crystal.
        let mut c = Cluster::read(&Compound::new());
        c.grow_second(WillType::Corrosive, |k, d| match d {
            None if k == WillType::Default => 200.0,
            None => 0.0,
            Some(a) => a,
        });
        assert!((c.progress - 0.003).abs() < 1e-12);
    }

    #[test]
    fn cluster_tags_under_javas_keys() {
        let c = Cluster { progress: 0.5, injected: 0.0, speed: 1.0, applied_rate: 45.0 };
        let mut tag = Compound::new();
        c.write(&mut tag, WillType::Vengeful);
        assert_eq!(get_s(&tag, "demonWillType"), "VENGEFUL");
        assert_eq!(Cluster::read(&tag), c);
    }

    #[test]
    fn highest_will_takes_the_first_maximum() {
        let mut h = crate::aura::Holder::default();
        assert_eq!(highest(&h), WillType::Default);
        h.will[1] = 5.0;
        h.will[3] = 5.0;
        assert_eq!(highest(&h), WillType::Corrosive);
    }
}
