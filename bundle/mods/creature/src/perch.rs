//! Perching birds (SPECS §3.5): small birds that hop about where they perch and flit between trees on short flights,
//! resting after each, and fly off from what frightens them. Users: the toucan, the blackbird.
//!
//! A mod gives its bird's numbers (`Perching`: its wings, rests, flights, hops, how near a player frightens it, which
//! blocks it likes to perch on) and puts the behaviours here among its own: `Flee` (from players, or from what its
//! mod finds: monsters), `Eat` (food on the ground, which its mod handles once reached), `Flit` (a short flight now and
//! then, or down when it finds itself falling or in water), `Hop`. A trip to a spot of its own is a `Trip` (the
//! blackbird's worm hunt). Its mod's passive behaviour calls `upkeep` every tick (no fall damage, its rest counting
//! down).
use crate::body::{Behaviour, Body, World};
use crate::flight::{Flight, Wings, heading_of};
use crate::food::Found;
use crate::state::EntityMap;

/// How a perching bird moves, as its mod gives it.
#[derive(Clone, Copy)]
pub struct Perching {
    /// Its flight (the library's `creature::flight`): its take-off sound plays at each trip.
    pub wings: &'static Wings,
    /// How long it rests on its perch after a flight (ticks): it hops about meanwhile, and neither flits off nor flees
    /// a player.
    pub rest: (i32, i32),
    /// Once rested, one chance in this many ticks on a perch it flits off, and how far (blocks across).
    pub flit_one_in: i32,
    pub flit_to: (f64, f64),
    /// How far it flies off from what frightens it (blocks across).
    pub flee_to: (f64, f64),
    /// How near a player frightens a wild one (blocks): walking, sneaking, sprinting.
    pub near: f64,
    pub sneaking_near: f64,
    pub sprinting_near: f64,
    /// Its hops: how long between them (ticks), how far across and how high (blocks a tick).
    pub hop_every: (i32, i32),
    pub hop_across: f64,
    pub hop_up: f64,
    /// Between hops, one tick in this many it turns its head, at most this far (degrees).
    pub look_one_in: i32,
    pub look_about: f32,
    /// How high over its spot a trip goes before it comes down onto it, and how high its body's middle is (blocks).
    pub over: f64,
    pub middle: f64,
    /// The blocks it would rather perch on (given the block's id): a perch on one of them is taken first.
    pub likes: fn(&str) -> bool,
}

impl Perching {
    /// Its neutral values, for a mod's literal to end with (`..Perching::DEFAULT`): the toucan's.
    pub const DEFAULT: Perching = Perching {
        wings: &Wings::DEFAULT,
        rest: (100, 200),
        flit_one_in: 40,
        flit_to: (5.0, 14.0),
        flee_to: (8.0, 16.0),
        near: 6.0,
        sneaking_near: 3.0,
        sprinting_near: 6.0,
        hop_every: (30, 100),
        hop_across: 0.18,
        hop_up: 0.36,
        look_one_in: 25,
        look_about: 70.0,
        over: 1.5,
        middle: 0.6,
        likes: |name| name.ends_with("leaves"),
    };
}

impl std::fmt::Debug for Perching {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Perching").finish_non_exhaustive()
    }
}

/// Each bird resting on its perch after a flight: the ticks it has left.
static RESTING: EntityMap<i32> = EntityMap::new();

/// Whether bird `id` rests after a flight.
pub fn resting(id: u32) -> bool {
    RESTING.locked().get(&id).is_some_and(|&left| left > 0)
}

/// From its mod's passive behaviour, every tick: no fall damage (it flies), its rest counting down on its perch.
pub fn upkeep(m: &mut Body) {
    m.fall_distance = 0.0;
    if m.on_ground
        && let Some(left) = RESTING.locked().get_mut(&m.id)
    {
        *left -= 1;
    }
}

fn wild(m: &Body) -> bool {
    crate::friend::of(m.id).is_none()
}

/// How high over the column a perch is looked for, and how far down (blocks).
const SCAN_UP: i32 = 8;
const SCAN_DOWN: i32 = 20;

/// Whether nothing is in block `name` (a perch has air over it).
pub fn open(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "")
}

/// Where it may perch in the column at `x`, `z` near height `y`: on the first block down from `SCAN_UP` over it, with
/// air over it, and that block's id; none over water or lava, or where the column is full from its top.
pub fn column_top(cx: &World<'_>, x: i32, y: i32, z: i32) -> Option<([f64; 3], String)> {
    let top = y + SCAN_UP;
    if !open(&cx.block([x, top, z])) {
        return None;
    }
    let (at, name) = (y - SCAN_DOWN..top)
        .rev()
        .map(|y| (y, cx.block([x, y, z])))
        .find(|(_, name)| !open(name))?;
    if name.contains("water") || name.contains("lava") {
        return None;
    }
    Some(([f64::from(x) + 0.5, f64::from(at + 1), f64::from(z) + 0.5], name))
}

/// A perch between `near` and `far` blocks across from it, with a clear way there (`clear`): on a block it likes
/// (`Perching::likes`), else the ground, tried at random ways (within a quarter turn of `away`, a heading in degrees,
/// when it flees).
pub fn perch(how: &Perching, m: &mut Body, cx: &World<'_>, near: f64, far: f64, away: Option<f32>) -> Option<[f64; 3]> {
    let mut ground = None;
    for _ in 0..24 {
        let angle = match away {
            Some(yaw) => f64::from(yaw) + (f64::from(m.random.next_float()) - 0.5) * 90.0,
            None => f64::from(m.random.next_float()) * 360.0,
        };
        let r = near + f64::from(m.random.next_float()) * (far - near);
        let (s, c) = angle.to_radians().sin_cos();
        let (x, z) = (m.position.x - s * r, m.position.z + c * r);
        let Some((spot, name)) = column_top(cx, x.floor() as i32, m.position.y.floor() as i32, z.floor() as i32) else {
            continue;
        };
        if !clear(how, cx, m.position.array(), spot) {
            continue;
        }
        if (how.likes)(&name) {
            return Some(spot);
        }
        ground.get_or_insert(spot);
    }
    ground
}

/// Where a trip to `to` passes first: over it.
fn over(how: &Perching, to: [f64; 3]) -> [f64; 3] {
    [to[0], to[1] + how.over, to[2]]
}

/// Whether nothing is in the way of a trip from `from` to `to` (its feet's places): along the straight line to the
/// point over it, then straight down, at its body's middle, a sample every half block.
fn clear(how: &Perching, cx: &World<'_>, from: [f64; 3], to: [f64; 3]) -> bool {
    let up = |p: [f64; 3]| [p[0], p[1] + how.middle, p[2]];
    let open_line = |a: [f64; 3], b: [f64; 3]| {
        let steps = (crate::body::distance(a, b) * 2.0).ceil().max(1.0) as i32;
        (1..=steps).all(|i| {
            let t = f64::from(i) / f64::from(steps);
            let p = [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ];
            open(&cx.block([p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]))
        })
    };
    open_line(up(from), up(over(how, to))) && open_line(up(over(how, to)), up(to))
}

/// How near counts as there (blocks), how near across to its spot it starts down onto it, the longest a trip lasts,
/// and how long it may go without getting nearer before it gives up (ticks; blocks nearer that count).
const THERE: f64 = 0.6;
const DOWN_FROM: f64 = 0.8;
const TRIP_FOR: i32 = 300;
const STUCK_FOR: i32 = 30;
const NEARER: f64 = 0.3;

/// Whether a creature going somewhere still gets nearer: given its distance each tick, false once it hasn't for
/// `STUCK_FOR` ticks (something in its way).
#[derive(Debug, Default)]
struct Progress {
    best: f64,
    since: i32,
}

impl Progress {
    fn reset(&mut self) {
        self.best = f64::MAX;
        self.since = 0;
    }

    fn going(&mut self, distance: f64) -> bool {
        if distance < self.best - NEARER {
            self.best = distance;
            self.since = 0;
        } else {
            self.since += 1;
        }
        self.since < STUCK_FOR
    }
}

/// A short flight to a spot (`perch`), on beating wings: straight to the point over it, then down onto it. Stuck (a
/// branch in its way), it gives up, and lands wherever it is or looks for another perch.
#[derive(Debug)]
pub struct Trip {
    how: &'static Perching,
    flight: Flight,
    to: Option<[f64; 3]>,
    down: bool,
    ticks: i32,
    progress: Progress,
}

impl Trip {
    pub fn new(how: &'static Perching) -> Trip {
        Trip {
            how,
            flight: Flight::default(),
            to: None,
            down: false,
            ticks: 0,
            progress: Progress::default(),
        }
    }

    pub fn start(&mut self, m: &Body, to: [f64; 3]) {
        self.begin(m, to, false);
    }

    /// Straight onto `to`, not over it first (food on the ground).
    pub fn start_direct(&mut self, m: &Body, to: [f64; 3]) {
        self.begin(m, to, true);
    }

    fn begin(&mut self, m: &Body, to: [f64; 3], direct: bool) {
        self.flight = Flight::default();
        self.to = Some(to);
        self.down = direct;
        self.ticks = 0;
        self.progress.reset();
        crate::sounds::queue(m.id, self.how.wings.takeoff, 0.8, 1.0);
    }

    pub fn on(&self) -> bool {
        self.to.is_some()
    }

    /// Its trip over (or given up): it rests before the next.
    pub fn end(&mut self, m: &mut Body) {
        if self.to.take().is_some() {
            let rest = m.random.between(self.how.rest);
            RESTING.locked().insert(m.id, rest);
        }
        self.flight.land(m);
    }

    /// One tick of it: whether it is still on its way.
    pub fn tick(&mut self, m: &mut Body) -> bool {
        let Some(to) = self.to else {
            return false;
        };
        self.ticks += 1;
        let at = m.position.array();
        let there = crate::body::distance(at, to) < THERE
            || (m.on_ground && crate::body::flat_distance(at, to) < 1.0 && self.ticks > 5);
        if !self.down && crate::body::flat_distance(at, to) < DOWN_FROM {
            self.down = true;
            self.progress.reset();
        }
        let aim = if self.down { to } else { over(self.how, to) };
        let going = self.progress.going(crate::body::distance(at, aim));
        if there || !going || self.ticks > TRIP_FOR {
            self.end(m);
            return false;
        }
        let yaw = if crate::body::flat_distance(at, to) < DOWN_FROM {
            m.yaw
        } else {
            heading_of(to[0] - m.position.x, to[2] - m.position.z)
        };
        self.flight.hover(m, aim, yaw, self.how.wings);
        true
    }
}

/// What frightens a bird: players (a wild one, rested), or what its mod finds (`fn(id) -> where`: a monster).
#[derive(Clone, Copy, Debug)]
pub enum Threat {
    Players,
    Found(fn(u32) -> Option<[f64; 3]>),
}

/// Fleeing: what frightens it near it (`Threat`), and it flies off to a perch away from it.
#[derive(Debug)]
pub struct Flee {
    threat: Threat,
    trip: Trip,
}

impl Flee {
    pub fn new(how: &'static Perching, threat: Threat) -> Flee {
        Flee {
            threat,
            trip: Trip::new(how),
        }
    }

    /// What frightens it now: where it is.
    fn threat(&self, m: &Body, cx: &World<'_>) -> Option<[f64; 3]> {
        let how = self.trip.how;
        match self.threat {
            Threat::Found(found) => found(m.id),
            Threat::Players => {
                let p = cx
                    .player
                    .as_ref()
                    .filter(|p| p.alive && !p.spectator && wild(m) && !resting(m.id))?;
                let near = if p.sneaking {
                    how.sneaking_near
                } else if p.sprinting {
                    how.sprinting_near
                } else {
                    how.near
                };
                let at = p.position.array();
                (crate::body::distance(at, m.position.array()) < near).then_some(at)
            }
        }
    }
}

impl Behaviour for Flee {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        if self.trip.on() {
            return true;
        }
        let Some(from) = self.threat(m, cx) else {
            return false;
        };
        let how = self.trip.how;
        let away = heading_of(m.position.x - from[0], m.position.z - from[2]);
        let to = perch(how, m, cx, how.flee_to.0, how.flee_to.1, Some(away)).unwrap_or_else(|| {
            // Nowhere to perch: up and away, then down wherever it is.
            let (s, c) = f64::from(away).to_radians().sin_cos();
            [
                m.position.x - s * how.flee_to.0,
                m.position.y + 4.0,
                m.position.z + c * how.flee_to.0,
            ]
        });
        self.trip.start(m, to);
        true
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.end(m);
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.tick(m);
    }
}

/// How near it takes food (blocks), and how long it tries for one (ticks).
const BITE: f64 = 1.2;
const EAT_FOR: i32 = 300;

/// Food on the ground its mod found (`food`, by the bird's id): it flies down to it (a `Trip`), and once there its mod
/// takes it (`bite`: queues the eating, forgets the food). One it can't reach (stuck on the way), it leaves.
#[derive(Debug)]
pub struct Eat {
    trip: Trip,
    food: fn(u32) -> Option<Found>,
    bite: fn(&mut Body, &Found),
    /// The item it flew to last, and whether it gave it up.
    item: Option<(u32, bool)>,
    ticks: i32,
}

impl Eat {
    pub fn new(how: &'static Perching, food: fn(u32) -> Option<Found>, bite: fn(&mut Body, &Found)) -> Eat {
        Eat {
            trip: Trip::new(how),
            food,
            bite,
            item: None,
            ticks: 0,
        }
    }
}

impl Behaviour for Eat {
    fn can_use(&mut self, m: &mut Body, _: &World<'_>) -> bool {
        let Some(food) = (self.food)(m.id) else {
            self.ticks = 0;
            return false;
        };
        let given_up = self.item == Some((food.item, true));
        let on = !given_up && self.ticks < EAT_FOR;
        if !on {
            self.ticks = 0;
        }
        on
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.end(m);
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        self.ticks += 1;
        let Some(food) = (self.food)(m.id) else {
            return;
        };
        if crate::body::distance(m.position.array(), food.at) < BITE {
            (self.bite)(m, &food);
            self.trip.end(m);
            self.item = None;
            self.ticks = 0;
            return;
        }
        match self.item {
            // On its way, or its trip over short of it: given up.
            Some((item, _)) if item == food.item => {
                if !self.trip.tick(m) {
                    self.item = Some((item, true));
                }
            }
            _ => {
                self.trip.start_direct(m, food.at);
                self.item = Some((food.item, false));
            }
        }
    }
}

/// How fast it falls before it opens its wings (blocks a tick).
const FALLING: f64 = -0.3;

/// A short flight to a perch it likes nearby, now and then once rested; and, finding itself falling or in water, a
/// flight to the nearest perch.
#[derive(Debug)]
pub struct Flit {
    trip: Trip,
}

impl Flit {
    pub fn new(how: &'static Perching) -> Flit {
        Flit { trip: Trip::new(how) }
    }
}

impl Behaviour for Flit {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        if self.trip.on() {
            return true;
        }
        let how = self.trip.how;
        let lost = m.in_water || (!m.on_ground && m.velocity.y < FALLING);
        let restless = m.on_ground && !resting(m.id) && m.chance(how.flit_one_in);
        if !lost && !restless {
            return false;
        }
        let (near, far) = if lost { (1.0, 8.0) } else { how.flit_to };
        let Some(to) = perch(how, m, cx, near, far, None) else {
            return false;
        };
        self.trip.start(m, to);
        true
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.end(m);
    }
    fn tick(&mut self, m: &mut Body, _: &World<'_>) {
        self.trip.tick(m);
    }
}

/// Hopping about where it perches: a small hop now and then, only where there is something to land on a step up or
/// down (it doesn't hop off a canopy), turning its head about in between.
#[derive(Debug)]
pub struct Hop {
    how: &'static Perching,
    wait: i32,
}

impl Hop {
    pub fn new(how: &'static Perching) -> Hop {
        Hop { how, wait: 0 }
    }
}

impl Behaviour for Hop {
    fn can_use(&mut self, m: &mut Body, _: &World<'_>) -> bool {
        m.on_ground
    }
    fn tick(&mut self, m: &mut Body, cx: &World<'_>) {
        let how = self.how;
        m.no_gravity = false;
        m.stop_walking = true;
        self.wait -= 1;
        if self.wait > 0 {
            // Its head turned about now and then, one way or the other.
            if m.chance(how.look_one_in) {
                m.head_yaw = m.yaw + (m.random.next_float() - 0.5) * 2.0 * how.look_about;
            }
            return;
        }
        self.wait = m.random.between(how.hop_every);
        let yaw = m.yaw + (m.random.next_float() - 0.5) * 180.0;
        let (s, c) = f64::from(yaw).to_radians().sin_cos();
        let (x, z) = (m.position.x - s * 1.0, m.position.z + c * 1.0);
        let feet = m.position.y.floor() as i32;
        let lands = column_top(cx, x.floor() as i32, feet, z.floor() as i32)
            .is_some_and(|(spot, _)| (spot[1] - m.position.y).abs() <= 1.0);
        m.yaw = yaw;
        m.body_yaw = yaw;
        m.head_yaw = yaw;
        if lands {
            m.velocity.x = -s * how.hop_across;
            m.velocity.z = c * how.hop_across;
            m.velocity.y = how.hop_up;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trip_that_stops_getting_nearer_is_given_up() {
        let mut progress = Progress::default();
        progress.reset();
        assert!((0..20).all(|i| progress.going(10.0 - f64::from(i))));
        assert!((0..STUCK_FOR - 1).all(|_| progress.going(5.0)));
        assert!(!progress.going(5.0), "stuck");
    }

    #[test]
    fn a_perch_has_nothing_in_it() {
        assert!(open("minecraft:air") && open(""));
        assert!(!open("minecraft:jungle_leaves"));
        assert!((Perching::DEFAULT.likes)("minecraft:jungle_leaves"));
    }
}
