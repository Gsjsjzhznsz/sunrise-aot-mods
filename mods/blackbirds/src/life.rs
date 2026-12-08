//! What a blackbird does (SPECS §2, §3), by hand (the library's `body`), from the server tick. Its perching, flits,
//! hops and fleeing are the library's (`creature::perch`), its following flight too (`creature::flight`); what a
//! behaviour can't do itself (eat an item, befriend, a note's particle, teach a fact) it queues as an `Action`, which
//! the mod's tick applies (`crate::act`).
//!
//! In priority order: `Upkeep` (no fall damage, its rest, its calls, the end of a rain), `Stay` (sat, still, until told
//! otherwise), the library's `Flee` from a monster, following its friend (the library's `Follow`, as `FOLLOWING` says),
//! the library's `Eat` (sweet berries on the ground), its `Flee` from a player, `Hunt` (a wild earthworm, when Worms is
//! installed), `Roost` (in the leaves at night), `Sing` (at dawn, at dusk and after rain), `Listen` (still, its head
//! cocked), the library's `Flit` (a short flight to a bush or a tree) and `Hop`.

use creature::body::{Behaviour, Body, World};
use creature::flight::Following;
use creature::perch::{Perching, Threat, Trip};
use creature::state::EntityMap;

use crate::{CALL, SONG, WINGS};

/// What the mod's tick does for a behaviour.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Eats the item (entity id) on the ground, thrown by `thrower` (an entity id), who may befriend it.
    Eat { bird: u32, item: u32, thrower: Option<u32> },
    /// A note of its song: a note particle over it, and the players near learn that it sings.
    Note { bird: u32 },
    /// It caught a worm: the players near learn it.
    Caught { bird: u32 },
}

static ACTIONS: creature::queue::Queue<Action> = creature::queue::Queue::new();

fn queue(action: Action) {
    ACTIONS.push(action);
}

/// What the behaviours queued since the last call.
pub(crate) fn actions() -> Vec<Action> {
    ACTIONS.take()
}

/// What the mod's tick finds around each blackbird (every 10 ticks): the nearest sweet berries on the ground, the
/// nearest monster.
#[derive(Clone, Debug, Default)]
pub(crate) struct Around {
    pub food: Option<creature::food::Found>,
    pub monster: Option<[f64; 3]>,
}

static AROUND: EntityMap<Around> = EntityMap::new();

pub(crate) fn set_around(id: u32, around: Around) {
    AROUND.set(id, around);
}

fn around(id: u32) -> Around {
    AROUND.get_or_default(id)
}

/// For its drawing (single player: the renderer reads them): singing (its beak opening with each note), listening
/// (its head cocked).
static SINGING: EntityMap<()> = EntityMap::new();
static LISTENING: EntityMap<()> = EntityMap::new();
/// The ticks left of each one's "after rain", counted from the end of a rain.
static AFTER_RAIN: EntityMap<(bool, i32)> = EntityMap::new();

pub(crate) fn singing(id: u32) -> bool {
    SINGING.locked().contains_key(&id)
}

pub(crate) fn listening(id: u32) -> bool {
    LISTENING.locked().contains_key(&id)
}

fn set(map: &'static EntityMap<()>, id: u32, on: bool) {
    let mut all = map.locked();
    if on {
        all.insert(id, ());
    } else {
        all.remove(&id);
    }
}

/// The food it takes from the ground, which befriends it (SPECS §3).
pub(crate) const FOOD: &str = "minecraft:sweet_berries";

/// How it perches (SPECS §2, the library's `creature::perch`): a short rest after a flight, flits of 4 to 12 blocks to
/// the leaves, logs and fences of the bushes and trees around, flees 8 to 14 blocks from a player within 5 (2.5
/// sneaking, 10 sprinting), hops briskly.
pub(crate) static PERCHING: Perching = Perching {
    wings: &WINGS,
    rest: (80, 200),
    flit_one_in: 60,
    flit_to: (4.0, 12.0),
    flee_to: (8.0, 14.0),
    near: 5.0,
    sneaking_near: 2.5,
    sprinting_near: 10.0,
    hop_every: (15, 60),
    hop_across: 0.16,
    hop_up: 0.3,
    look_one_in: 30,
    look_about: 60.0,
    over: 1.2,
    middle: 0.3,
    likes: |name| name.ends_with("leaves") || name.ends_with("_log") || name.ends_with("_fence"),
    ..Perching::DEFAULT
};

/// The behaviours, in priority order.
pub(crate) fn behaviours() -> Vec<Box<dyn Behaviour>> {
    vec![
        Box::new(Upkeep),
        Box::new(Stay),
        Box::new(creature::perch::Flee::new(
            &PERCHING,
            Threat::Found(|id| around(id).monster),
        )),
        Box::new(creature::flight::Follow::new(&FOLLOWING, &WINGS)),
        Box::new(creature::perch::Eat::new(&PERCHING, |id| around(id).food, bite)),
        Box::new(creature::perch::Flee::new(&PERCHING, Threat::Players)),
        Box::new(Hunt::new()),
        Box::new(Roost::new()),
        Box::new(Sing::default()),
        Box::new(Listen::default()),
        Box::new(creature::perch::Flit::new(&PERCHING)),
        Box::new(creature::perch::Hop::new(&PERCHING)),
    ]
}

/// The time of day (ticks, 0 to 24000) where it is.
fn time(cx: &World<'_>) -> i64 {
    cx.ground.level.day_time(cx.host()).unwrap_or(6000).rem_euclid(24_000)
}

/// Its own night, when it roosts: from a little after the library's (`creature::body::NIGHT_FROM`) to an hour before
/// sunrise, when it wakes to sing.
fn night(cx: &World<'_>) -> bool {
    (13_000..23_000).contains(&time(cx))
}

/// How long "after rain" lasts (ticks).
const AFTER_RAIN_FOR: i32 = 1200;

/// Every tick: no fall damage and its rest (the library's), a chirp now and then by day, the end of a rain noted.
#[derive(Debug)]
struct Upkeep;

impl Behaviour for Upkeep {
    fn claims(&self) -> bool {
        false
    }
    fn tick(&mut self, m: &mut Body, cx: &World<'_>) {
        creature::perch::upkeep(m);
        {
            let mut all = AFTER_RAIN.locked();
            let (was_raining, left) = all.entry(m.id).or_insert((cx.raining, 0));
            if *was_raining && !cx.raining {
                *left = AFTER_RAIN_FOR;
            }
            *was_raining = cx.raining;
            *left = (*left - 1).max(0);
        }
        if cx.daylight && !singing(m.id) && m.chance(700) {
            let pitch = 0.9 + m.random.next_float() * 0.2;
            creature::sounds::queue(m.id, CALL, 0.8, pitch);
        }
    }
}

/// Told to sit: it sits where it is and keeps still, whatever comes near, until told otherwise. Told to wander, it
/// lives as a wild one, unafraid of players.
#[derive(Debug)]
struct Stay;

impl Behaviour for Stay {
    fn can_use(&mut self, m: &mut Body, _: &World<'_>) -> bool {
        creature::friend::of(m.id).is_some_and(|f| f.sitting())
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        m.stop_walking = true;
        m.no_gravity = false;
        m.velocity.x = 0.0;
        m.velocity.z = 0.0;
    }
}

/// Following its friend (SPECS §3), the library's `creature::flight::Follow`: past 6 blocks it flies to them, 2 blocks
/// over their head, lands within 3, comes to them past 24; not when told to stay.
pub(crate) static FOLLOWING: Following = Following {
    follow: 6.0,
    land: 3.0,
    teleport: 24.0,
    above: 2.0,
    may: |m, _| creature::friend::of(m.id).is_some_and(|f| f.following()),
    lands_on_water: false,
    ..Following::DEFAULT
};

/// At sweet berries (SPECS §2, §3, the library's `Eat`): it eats them; thrown by a player, they may befriend it
/// (`crate::act`).
fn bite(m: &mut Body, food: &creature::food::Found) {
    queue(Action::Eat {
        bird: m.id,
        item: food.item,
        thrower: food.thrower,
    });
    AROUND.locked().entry(m.id).or_default().food = None;
}

/// Hunting a wild earthworm (SPECS §2), its prey from the library (`creature::prey::quarry`, when Worms is installed):
/// it flies down to it; the library's prey eats it once it reaches it, and the players near learn that it catches
/// worms.
#[derive(Debug)]
struct Hunt {
    trip: Trip,
    /// The worm it goes for and where it was last.
    worm: Option<(u32, [f64; 3])>,
}

impl Hunt {
    fn new() -> Hunt {
        Hunt {
            trip: Trip::new(&PERCHING),
            worm: None,
        }
    }
}

/// How near its worm it is when the worm is gone for it to have caught it (blocks).
const CAUGHT: f64 = 2.5;

impl Behaviour for Hunt {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        let quarry = creature::prey::quarry(m.id).and_then(|q| Some((q, cx.host().entity(q)?.position(cx.host())?)));
        if quarry.is_none()
            && let Some((worm, at)) = self.worm.take()
            && cx.host().entity(worm).is_none()
            && creature::body::distance(at, m.position.array()) < CAUGHT
        {
            queue(Action::Caught { bird: m.id });
        }
        if let Some(q) = quarry {
            self.worm = Some(q);
        }
        quarry.is_some()
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.end(m);
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        let Some((_, at)) = self.worm else {
            return;
        };
        // On the ground near it, it hops at it; else it flies down to it.
        if m.on_ground && creature::body::flat_distance(at, m.position.array()) < 2.0 {
            self.trip.end(m);
            m.walk_to = Some((at, 1.2));
            return;
        }
        if !self.trip.tick(m) {
            self.trip.start_direct(m, at);
        }
    }
}

/// At night it roosts quietly in the leaves (SPECS §2): off to a perch it likes nearby, then still till morning.
#[derive(Debug)]
struct Roost {
    trip: Trip,
    /// It looked for a roost tonight.
    looked: bool,
}

impl Roost {
    fn new() -> Roost {
        Roost {
            trip: Trip::new(&PERCHING),
            looked: false,
        }
    }
}

impl Behaviour for Roost {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        let free = creature::friend::of(m.id).is_none_or(|f| f.wandering());
        let on = free && night(cx) && (m.on_ground || self.trip.on());
        if !night(cx) {
            self.looked = false;
        }
        on
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.end(m);
    }
    fn tick(&mut self, m: &mut Body, cx: &World<'_>) {
        if self.trip.on() {
            self.trip.tick(m);
            return;
        }
        let feet = [
            m.position.x.floor() as i32,
            m.position.y.floor() as i32 - 1,
            m.position.z.floor() as i32,
        ];
        if !self.looked && !(PERCHING.likes)(&cx.block(feet)) {
            self.looked = true;
            if let Some(to) = creature::perch::perch(&PERCHING, m, cx, 2.0, 10.0, None) {
                self.trip.start(m, to);
                return;
            }
        }
        self.looked = true;
        m.stop_walking = true;
        m.velocity.x = 0.0;
        m.velocity.z = 0.0;
    }
}

/// Its song (SPECS §2): when, how long a song lasts and the rest between two (ticks), and how often a wild one starts
/// one when it may (one tick in so many; near its friend, a befriended one more readily).
const SONG_FOR: (i32, i32) = (180, 420);
const SONG_REST: (i32, i32) = (200, 600);
const SING_ONE_IN: i32 = 120;
const SING_NEAR_FRIEND_ONE_IN: i32 = 40;
/// From one phrase to the next (ticks: a phrase lasts 1.6 to 3 seconds, then a short pause), and how long its beak
/// moves with one.
const PHRASE_EVERY: (i32, i32) = (55, 85);
const PHRASE_FOR: i32 = 40;
/// How far each bird's voice is from the recording's (its own pitch, a fraction either way).
const VOICE: f32 = 0.05;

/// Whether it is singing time: around sunrise and sunset, and for a while after rain.
fn song_time(m: &Body, cx: &World<'_>) -> bool {
    let t = time(cx);
    let dawn = !(1_500..22_500).contains(&t);
    let dusk = (11_000..13_500).contains(&t);
    let after_rain = AFTER_RAIN.locked().get(&m.id).is_some_and(|(_, left)| *left > 0);
    (dawn || dusk || after_rain) && !cx.raining
}

/// Singing on its perch (SPECS §2): fluting phrases one after another (`SONG`, a phrase at random each time, in its
/// own voice), its beak moving with each (`crate::pose`), a note particle over it; then a rest.
#[derive(Debug, Default)]
struct Sing {
    left: i32,
    rest: i32,
    next_phrase: i32,
    /// The ticks left of its beak moving with the phrase it sings.
    beak: i32,
}

/// Bird `id`'s own pitch.
fn voice(id: u32) -> f32 {
    1.0 + ((id % 11) as f32 / 10.0 - 0.5) * 2.0 * VOICE
}

impl Behaviour for Sing {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        self.rest = (self.rest - 1).max(0);
        if self.left > 0 {
            let on = m.on_ground && !cx.raining;
            if !on {
                self.end(m);
            }
            return on;
        }
        if self.rest > 0 || !m.on_ground || !song_time(m, cx) {
            return false;
        }
        let near_friend = creature::friend::friend_near(m, cx)
            .is_some_and(|at| creature::body::distance(at, m.position.array()) < 12.0);
        let one_in = if near_friend {
            SING_NEAR_FRIEND_ONE_IN
        } else {
            SING_ONE_IN
        };
        if !m.chance(one_in) {
            return false;
        }
        self.left = m.random.between(SONG_FOR);
        self.next_phrase = 0;
        true
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.end(m);
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        m.stop_walking = true;
        m.velocity.x = 0.0;
        m.velocity.z = 0.0;
        self.left -= 1;
        if self.left <= 0 {
            self.end(m);
            return;
        }
        self.beak -= 1;
        set(&SINGING, m.id, self.beak > 0);
        self.next_phrase -= 1;
        if self.next_phrase > 0 {
            return;
        }
        self.next_phrase = m.random.between(PHRASE_EVERY);
        self.beak = PHRASE_FOR;
        set(&SINGING, m.id, true);
        creature::sounds::queue(m.id, SONG, 1.0, voice(m.id));
        queue(Action::Note { bird: m.id });
    }
}

impl Sing {
    fn end(&mut self, m: &mut Body) {
        self.beak = 0;
        if self.left > 0 || singing(m.id) {
            self.rest = m.random.between(SONG_REST);
        }
        self.left = 0;
        set(&SINGING, m.id, false);
    }
}

/// Where it listens for worms (SPECS §2): the ground it stands on.
fn soil(name: &str) -> bool {
    matches!(
        name,
        "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:moss_block"
            | "minecraft:podzol"
            | "minecraft:farmland"
    )
}

/// How often it stops to listen on the ground (one tick in so many), and for how long (ticks).
const LISTEN_ONE_IN: i32 = 250;
const LISTEN_FOR: (i32, i32) = (30, 60);

/// Pausing on the ground with its head cocked to one side (SPECS §2), listening for worms.
#[derive(Debug, Default)]
struct Listen {
    left: i32,
}

impl Behaviour for Listen {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        if self.left > 0 {
            return m.on_ground;
        }
        let feet = [
            m.position.x.floor() as i32,
            m.position.y.floor() as i32 - 1,
            m.position.z.floor() as i32,
        ];
        if !m.on_ground || !soil(&cx.block(feet)) || !m.chance(LISTEN_ONE_IN) {
            return false;
        }
        self.left = m.random.between(LISTEN_FOR);
        set(&LISTENING, m.id, true);
        true
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.left = 0;
        set(&LISTENING, m.id, false);
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        m.stop_walking = true;
        m.velocity.x = 0.0;
        m.velocity.z = 0.0;
        m.head_yaw = m.yaw;
        self.left -= 1;
        if self.left <= 0 {
            set(&LISTENING, m.id, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_taken_once() {
        queue(Action::Note { bird: 3 });
        assert_eq!(actions(), vec![Action::Note { bird: 3 }]);
        assert!(actions().is_empty());
    }

    #[test]
    fn it_perches_on_leaves_logs_and_fences_and_listens_on_soil() {
        assert!((PERCHING.likes)("minecraft:oak_leaves") && (PERCHING.likes)("minecraft:birch_log"));
        assert!((PERCHING.likes)("minecraft:spruce_fence") && !(PERCHING.likes)("minecraft:stone"));
        assert!(soil("minecraft:grass_block") && !soil("minecraft:sand"));
    }
}
