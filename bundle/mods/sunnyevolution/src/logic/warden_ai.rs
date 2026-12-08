//! The Eclipse Warden's flight and attack phases (09 "The fight": flight model, phase loop, Start's aggression
//! clock, Approach, Cover fire, Bombard, Charge, the charged attacks Laser beam, Ground effect and Aerial bombard,
//! Dying), its body part layout, the warden projectile and the contact and charged-attack pushes. Pure rules over
//! a small world view (`AiWorld`); the game turns the `Act`s into projectiles, sounds, damage and withers.

use super::warden::{PhaseReaction, WardenHit};
use super::{Pos, Rng};

// ---------------------------------------------------------------------------------------------------------------
// Vectors and boxes
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl V3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        V3 { x, y, z }
    }
    pub fn arr(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
    pub fn of(a: [f64; 3]) -> Self {
        V3::new(a[0], a[1], a[2])
    }
    pub fn centre(p: Pos) -> Self {
        V3::new(p.x as f64 + 0.5, p.y as f64 + 0.5, p.z as f64 + 0.5)
    }
    /// The centre of the bottom face of a block.
    pub fn bottom_centre(p: Pos) -> Self {
        V3::new(p.x as f64 + 0.5, p.y as f64, p.z as f64 + 0.5)
    }
    pub fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    pub fn scale(self, k: f64) -> V3 {
        V3::new(self.x * k, self.y * k, self.z * k)
    }
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn dist(self, o: V3) -> f64 {
        self.sub(o).len()
    }
    pub fn horizontal(self) -> f64 {
        (self.x * self.x + self.z * self.z).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l < 1e-9 { V3::default() } else { self.scale(1.0 / l) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aabb {
    pub min: V3,
    pub max: V3,
}

impl Aabb {
    /// A box `w` wide and `h` tall standing on `bottom` (its bottom centre).
    pub fn standing(bottom: V3, w: f64, h: f64) -> Aabb {
        Aabb { min: V3::new(bottom.x - w / 2.0, bottom.y, bottom.z - w / 2.0), max: V3::new(bottom.x + w / 2.0, bottom.y + h, bottom.z + w / 2.0) }
    }
    pub fn grow(self, h: f64, v: f64) -> Aabb {
        Aabb { min: self.min.sub(V3::new(h, v, h)), max: self.max.add(V3::new(h, v, h)) }
    }
    pub fn shift(self, d: V3) -> Aabb {
        Aabb { min: self.min.add(d), max: self.max.add(d) }
    }
    pub fn centre(self) -> V3 {
        self.min.add(self.max).scale(0.5)
    }
    pub fn contains(self, p: V3) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y && p.z >= self.min.z && p.z <= self.max.z
    }
    pub fn intersects(self, o: Aabb) -> bool {
        self.min.x < o.max.x && self.max.x > o.min.x && self.min.y < o.max.y && self.max.y > o.min.y && self.min.z < o.max.z && self.max.z > o.min.z
    }
    /// The distance along the ray `from + t dir` (t in 0..=max_t) where it enters the box.
    pub fn ray(self, from: V3, dir: V3, max_t: f64) -> Option<f64> {
        let (mut lo, mut hi) = (0.0f64, max_t);
        for (o, d, a, b) in [(from.x, dir.x, self.min.x, self.max.x), (from.y, dir.y, self.min.y, self.max.y), (from.z, dir.z, self.min.z, self.max.z)] {
            if d.abs() < 1e-12 {
                if o < a || o > b {
                    return None;
                }
            } else {
                let (t1, t2) = ((a - o) / d, (b - o) / d);
                lo = lo.max(t1.min(t2));
                hi = hi.min(t1.max(t2));
                if lo > hi {
                    return None;
                }
            }
        }
        Some(lo)
    }
}

fn wrap_degrees(a: f64) -> f64 {
    let mut a = a % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// A random decimal in lo..hi.
fn rf(rng: &mut Rng, lo: f64, hi: f64) -> f64 {
    lo + rng.f64() * (hi - lo)
}

/// A whole number in lo..=hi.
fn ri(rng: &mut Rng, lo: i64, hi: i64) -> i64 {
    rng.range(lo, hi)
}

/// A standard normal draw (Box-Muller).
pub fn gaussian(rng: &mut Rng) -> f64 {
    let u1 = rng.f64().max(1e-12);
    let u2 = rng.f64();
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

/// The vanilla dragon shoot sound's pitch: 1 + (r1 - r2) x 0.2.
pub fn shoot_pitch(rng: &mut Rng) -> f32 {
    (1.0 + (rng.f64() - rng.f64()) * 0.2) as f32
}

// ---------------------------------------------------------------------------------------------------------------
// The body and the flight model (09 "Flight model")
// ---------------------------------------------------------------------------------------------------------------

/// How a phase flies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightParams {
    pub speed: f64,
    pub climb: f64,
    pub agile: bool,
    /// Multiplies the default yaw factor (2 while bombarding or charging).
    pub yaw_mult: f64,
}

impl Default for FlightParams {
    fn default() -> Self {
        FlightParams { speed: 1.5, climb: 0.6, agile: false, yaw_mult: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// W: bottom centre of the 16 x 8 box.
    pub pos: V3,
    pub vel: V3,
    /// Heading h in degrees (facing = (sin h, -cos h)).
    pub yaw: f64,
    /// Turn rate t (kept between ticks).
    pub turn: f64,
    /// Speed multiplier m.
    pub speed_mult: f64,
}

impl Body {
    pub fn new(pos: V3, yaw: f64) -> Self {
        Body { pos, vel: V3::default(), yaw, turn: 0.0, speed_mult: 1.0 }
    }

    /// The horizontal facing direction.
    pub fn facing(&self) -> V3 {
        let h = self.yaw.to_radians();
        V3::new(h.sin(), 0.0, -h.cos())
    }

    /// Bearing b of a point from W, in degrees.
    pub fn bearing(&self, p: V3) -> f64 {
        (p.x - self.pos.x).atan2(p.z - self.pos.z).to_degrees()
    }

    /// The relative angle to a point, -180..180.
    pub fn relative_angle(&self, p: V3) -> f64 {
        wrap_degrees(180.0 - self.bearing(p) - self.yaw)
    }

    /// Face a point exactly (h = -b - 180).
    pub fn face(&mut self, p: V3) {
        self.yaw = wrap_degrees(-self.bearing(p) - 180.0);
    }

    /// The muzzle: 7 blocks ahead horizontally, at W's height.
    pub fn muzzle(&self) -> V3 {
        self.pos.add(self.facing().scale(7.0))
    }

    /// The point `dist` from W horizontally at the facing angle + `offset` degrees (angles from +X towards +Z;
    /// the facing angle is h - 90), at height `y`.
    pub fn at_angle(&self, offset: f64, dist: f64, y: f64) -> V3 {
        let a = (self.yaw - 90.0 + offset).to_radians();
        V3::new(self.pos.x + dist * a.cos(), y, self.pos.z + dist * a.sin())
    }

    /// One tick of flight towards `dest` (none: hang in place).
    pub fn fly(&mut self, dest: Option<V3>, p: FlightParams, slowed: bool) {
        self.speed_mult += (p.speed - self.speed_mult).clamp(-0.1, 0.1);
        let Some(dest) = dest else {
            self.vel = V3::default();
            return;
        };
        let m = self.speed_mult;
        let d = dest.sub(self.pos);
        let dxz = d.horizontal();
        // 1. Vertical.
        if p.agile {
            self.vel.y += 0.01 * d.y.clamp(-p.climb, p.climb);
        } else if dxz > 0.0 {
            self.vel.y += 0.01 * (d.y / dxz).clamp(-p.climb, p.climb);
        }
        // 2. Turning.
        let mut r = self.relative_angle(dest).clamp(-50.0, 50.0);
        if r.abs() < 5.0 {
            r *= 5.0 * m;
        }
        let s = self.vel.horizontal();
        let y = p.yaw_mult * 0.7 / ((s + 1.0).min(40.0) * (s + 1.0));
        self.turn = 0.8 * self.turn + r * y;
        self.yaw = wrap_degrees(self.yaw + 0.1 * self.turn);
        // 3. Thrust.
        let face = self.facing();
        let f = V3::new(face.x, self.vel.y, face.z).norm();
        let dn = d.norm();
        let a = ((f.dot(dn) + 0.5) / 1.5).max(0.0);
        let dist = d.len();
        let c = 2.0 / (dist * dist + 1.0);
        self.vel = self.vel.add(face.scale(0.06 * (a * c + (1.0 - c))));
        // 4. Move.
        let k = if slowed { m * 0.8 } else { m };
        self.pos = self.pos.add(self.vel.scale(k));
        // 5. Drag.
        let vn = self.vel.norm();
        let drag = 0.8 + 0.075 * (1.0 + vn.dot(f));
        self.vel = V3::new(self.vel.x * drag, self.vel.y * 0.91, self.vel.z * drag);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Body parts (09 "Terms": the vanilla dragon layout)
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Head,
    Neck,
    Body,
    Tail(u8),
    LeftWing,
    RightWing,
}

/// The part boxes around W: head 1 x 1 about 6.5 ahead, neck 3 x 3 at 5.5, body 5 x 3 at 0.5, wings 4 x 2 at 4.5 to
/// each side and 2 up, three 2 x 2 tail parts behind. While stationary the head and neck droop 1 block.
pub fn parts(b: &Body, stationary: bool) -> Vec<(Part, Aabb)> {
    let f = b.facing();
    let side = V3::new(-f.z, 0.0, f.x);
    let at = |fwd: f64, s: f64, up: f64| b.pos.add(f.scale(fwd)).add(side.scale(s)).add(V3::new(0.0, up, 0.0));
    let droop = if stationary { 1.0 } else { 0.0 };
    let mut v = vec![
        (Part::Head, Aabb::standing(at(6.5, 0.0, 2.0 - droop), 1.0, 1.0)),
        (Part::Neck, Aabb::standing(at(5.5, 0.0, 1.0 - droop), 3.0, 3.0)),
        (Part::Body, Aabb::standing(at(0.5, 0.0, 0.0), 5.0, 3.0)),
        (Part::LeftWing, Aabb::standing(at(0.0, 4.5, 2.0), 4.0, 2.0)),
        (Part::RightWing, Aabb::standing(at(0.0, -4.5, 2.0), 4.0, 2.0)),
    ];
    for i in 0..3u8 {
        v.push((Part::Tail(i), Aabb::standing(at(-3.5 - 2.0 * i as f64, 0.0, 1.0), 2.0, 2.0)));
    }
    v
}

/// The head point: 1 block beyond the head part's centre along the facing, at its mid-height + 0.5.
pub fn head_point(b: &Body, stationary: bool) -> V3 {
    let head = parts(b, stationary)[0].1;
    head.centre().add(b.facing()).add(V3::new(0.0, 0.5, 0.0))
}

/// The part a ray (a player's look) hits first, if any.
pub fn part_hit(b: &Body, stationary: bool, from: V3, dir: V3, reach: f64) -> Option<Part> {
    parts(b, stationary)
        .into_iter()
        .filter_map(|(p, bx)| bx.ray(from, dir, reach).map(|t| (p, t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

/// The part nearest a point (projectile and explosion hits).
pub fn part_near(b: &Body, stationary: bool, p: V3) -> Part {
    parts(b, stationary)
        .into_iter()
        .min_by(|x, y| x.1.centre().dist(p).total_cmp(&y.1.centre().dist(p)))
        .map(|x| x.0)
        .unwrap_or(Part::Body)
}

// ---------------------------------------------------------------------------------------------------------------
// Contact effects (09 "Contact effects")
// ---------------------------------------------------------------------------------------------------------------

pub const WING_DAMAGE: f64 = 15.0;
pub const HEAD_DAMAGE: f64 = 20.0;

/// The wing boxes the push checks: grown by 4 horizontally and 2 vertically, moved 2 down.
pub fn wing_zones(b: &Body, stationary: bool) -> [Aabb; 2] {
    let p = parts(b, stationary);
    let z = |bx: Aabb| bx.grow(4.0, 2.0).shift(V3::new(0.0, -2.0, 0.0));
    [z(p[3].1), z(p[4].1)]
}

/// The head and neck boxes grown by 1.
pub fn bite_zones(b: &Body, stationary: bool) -> [Aabb; 2] {
    let p = parts(b, stationary);
    [p[0].1.grow(1.0, 1.0), p[1].1.grow(1.0, 1.0)]
}

/// The boxes that eat blocks: head, neck and body.
pub fn eating_zones(b: &Body, stationary: bool) -> [Aabb; 3] {
    let p = parts(b, stationary);
    [p[0].1, p[1].1, p[2].1]
}

/// A wing's push on an entity: 4 / horizontal distance squared (floored at 0.1) away from the body centre, + 0.2 up.
pub fn wing_push(entity: V3, body_centre: V3) -> V3 {
    let (dx, dz) = (entity.x - body_centre.x, entity.z - body_centre.z);
    let d2 = (dx * dx + dz * dz).max(0.1);
    V3::new(dx / d2 * 4.0, 0.2, dz / d2 * 4.0)
}

// ---------------------------------------------------------------------------------------------------------------
// The warden projectile (09 "Warden projectile")
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projectile {
    pub pos: V3,
    pub vel: V3,
    pub dir: V3,
    /// Fired at a point (cover fire, bombard): it bursts there.
    pub fuse: Option<V3>,
    pub age: u32,
    pub last_dist: f64,
}

impl Projectile {
    pub fn new(from: V3, dir: V3, fuse: Option<V3>) -> Self {
        let dir = dir.norm();
        Projectile { pos: from, vel: dir.scale(0.1), dir, fuse, age: 0, last_dist: f64::INFINITY }
    }

    /// One tick of flight; true when the fuse sets it off (within 1 block of its point, or after its 5th tick as
    /// soon as it stops getting closer).
    pub fn tick(&mut self, in_water: bool) -> bool {
        self.pos = self.pos.add(self.vel);
        self.vel = self.vel.add(self.dir.scale(0.1)).scale(if in_water { 0.8 } else { 0.95 });
        self.age += 1;
        if let Some(f) = self.fuse {
            let d = self.pos.dist(f);
            let burst = d <= 1.0 || (self.age > 5 && d >= self.last_dist);
            self.last_dist = d;
            return burst;
        }
        false
    }
}

/// The burst damage at distance `d` with explosion exposure `exposure` (0..1): f = (1 - d / 15) x exposure,
/// floor(45 (f^2 + f) + 1); none beyond 15 blocks.
pub fn burst_damage(d: f64, exposure: f64) -> Option<f64> {
    let p = super::warden::PROJECTILE_POWER;
    let f = (1.0 - d / p) * exposure;
    (f > 0.0).then(|| ((f * f + f) / 2.0 * 6.0 * p + 1.0).floor())
}

/// The vanilla explosion entity damage for power `power` at distance `d` (exposure 1): f = 1 - d / (2 power),
/// floor((f^2 + f) / 2 x 7 x 2 power + 1). Used for warden-made explosions near its crystals (general entities the
/// engine's explosions do not hurt).
pub fn explosion_damage(power: f64, d: f64) -> Option<f64> {
    let r = 2.0 * power;
    let f = 1.0 - d / r;
    (f > 0.0).then(|| ((f * f + f) / 2.0 * 7.0 * r + 1.0).floor())
}

// ---------------------------------------------------------------------------------------------------------------
// Charged attacks' player effects (09 "Charged attacks: shared rules")
// ---------------------------------------------------------------------------------------------------------------

/// The pull towards the point 32 below W, scaled by the charge progress g.
pub fn pull(player: V3, warden: V3, origin_y: f64, g: f64) -> V3 {
    let to = warden.sub(V3::new(0.0, 32.0, 0.0));
    let d = player.dist(to);
    let mut v = V3::default();
    if d > 85.0 {
        v = to.sub(player).norm().scale((d - 85.0) / 10.0 * g);
    }
    if player.y < origin_y {
        v.y += (origin_y - player.y) / 5.0 * g;
    }
    v
}

/// Flight denial's extra downward speed after `ticks` off the ground (above O.y + 8).
pub fn denial_fall(ticks: u32) -> f64 {
    if ticks <= 40 { 0.0 } else { (ticks - 40).min(200) as f64 / 100.0 }
}

/// The trap's checks, measured from the centre of O + 16.
pub const TRAP_RADIUS: f64 = 100.0;
pub const TRAP_ESCAPE: f64 = 1000.0;

// ---------------------------------------------------------------------------------------------------------------
// Phases
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhaseId {
    Hover,
    Start,
    Approach,
    CoverFire,
    Bombard,
    Charge,
    LaserBeam,
    GroundEffect,
    AerialBombard,
    Dying,
}

impl PhaseId {
    pub fn id(self) -> u8 {
        self as u8
    }
    /// A saved phase id (unknown or shockwave: Start, Q36).
    pub fn from_id(i: u8) -> PhaseId {
        use PhaseId::*;
        [Hover, Start, Approach, CoverFire, Bombard, Charge, LaserBeam, GroundEffect, AerialBombard, Dying].get(i as usize).copied().unwrap_or(Start)
    }
    pub fn stationary(self) -> bool {
        matches!(self, PhaseId::Hover | PhaseId::LaserBeam | PhaseId::GroundEffect | PhaseId::AerialBombard)
    }
}

/// A player the AI may aim at (only valid targets are handed out: alive, same dimension, within 300 of W).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: u64,
    pub feet: V3,
    pub centre: V3,
    pub vel: V3,
    /// Creative-invulnerable (the crystal-destroyed reaction skips them).
    pub invulnerable: bool,
}

/// What the AI reads from the world.
pub trait AiWorld {
    /// Tracked players (within 250 of O): the aggression clock's rate.
    fn tracked_players(&self) -> usize;
    /// A survival or adventure player within 30 blocks of W.
    fn close_player(&self) -> bool;
    /// Players that may become new targets (09 "Attackable players"; none on peaceful).
    fn attackable(&self) -> Vec<u64>;
    /// A valid target by id.
    fn target(&self, id: u64) -> Option<Target>;
    /// The top of the motion-blocking, non-leaf terrain in a column.
    fn terrain_top(&self, x: i32, z: i32) -> i32;
    /// The first block (collision shapes, fluids ignored) on the line, if any.
    fn ray_block(&self, from: V3, to: V3) -> Option<V3>;
    /// Living warden withers of this fight.
    fn withers_alive(&self) -> usize;
}

/// What the game does for the AI this tick.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A warden projectile (`fuse` = burst at that point).
    Shoot { from: V3, dir: V3, fuse: Option<V3> },
    /// The vanilla dragon shoot sound at the warden, volume 32.
    ShootSound { pitch: f32 },
    /// The vanilla dragon shoot level event (cover fire).
    ShootEvent,
    /// A vanilla explosion particle (muzzle).
    Puff(V3),
    /// The vanilla dragon growl at the warden, volume 20.
    Growl { pitch: f32 },
    /// The charge bite: 150 contact damage, two eat sounds, the impact burst at the target.
    Bite { target: u64 },
    /// Laser line and power for the clients' beam particles.
    Laser { from: V3, to: V3, w: f64 },
    /// Obstructed beam: a power-8 explosion here (laser damage type, mob griefing for blocks).
    LaserBlast(V3),
    /// Laser damage; `bypass` = health set directly (the full secondary).
    LaserHit { target: u64, amount: f64, bypass: bool },
    /// A charge-up pulse: the crystal-beam sound (volume 64, pitch 1 + g) and its beam and spiral; `life` = L.
    ChargePulse { g: f64, life: u32 },
    /// The charge restarted (clients restart their effects).
    ChargeRestart,
    /// Summon a warden wither here.
    SpawnWither(V3),
    /// Remove every warden wither within 500 blocks of the warden.
    RemoveWithers,
    /// The Dying phase arrived: start the death animation.
    StartDeath,
    /// The phase changed.
    Phase(PhaseId),
}

/// The charge counter of the charged attacks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    pub c: u32,
    pub q: u32,
    pub charged: u32,
    pulse_left: u32,
}

impl Charge {
    pub fn new(q: u32) -> Self {
        Charge { c: 0, q: q.max(1), charged: 0, pulse_left: 0 }
    }
    pub fn g(&self) -> f64 {
        (self.c as f64 / self.q as f64).min(1.0)
    }
    pub fn full(&self) -> bool {
        self.c >= self.q
    }
    pub fn restart(&mut self, q: u32) {
        *self = Charge::new(q);
    }
    /// Advance one tick; a pulse when one starts (L = 20 - 10 g while charging, 10 once charged).
    fn advance(&mut self) -> Option<Act> {
        if self.c < self.q {
            self.c += 1;
        } else {
            self.charged += 1;
        }
        if self.pulse_left == 0 {
            let g = self.g();
            let life = if self.full() { 10 } else { (20.0 - 10.0 * g).round() as u32 };
            self.pulse_left = life.max(1);
            return Some(Act::ChargePulse { g, life });
        }
        self.pulse_left -= 1;
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartState {
    dest: Option<V3>,
    dir: i32,
    /// T and A of the aggression clock.
    pub target_level: f64,
    pub level: f64,
    immediate: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunState {
    pub target: u64,
    pub ticks: u32,
    pub active: bool,
    pub active_ticks: u32,
    pub damage: f64,
    abort: bool,
    closest: f64,
}

impl RunState {
    fn new(target: u64) -> Self {
        RunState { target, ticks: 0, active: false, active_ticks: 0, damage: 0.0, abort: false, closest: 256.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LaserState {
    pub charge: Charge,
    pub run: u32,
    pub full_time: u32,
    pub target: Option<u64>,
    /// The last beam (from, to, w) for the clients.
    pub beam: Option<(V3, V3, f64)>,
}

impl LaserState {
    pub fn beam_charge(&self) -> f64 {
        (self.charge.charged as f64 / 120.0).min(1.0)
    }
    pub fn secondary(&self) -> Option<f64> {
        (self.charge.charged > 130).then(|| ((self.charge.charged - 130) as f64 / 20.0).min(1.0))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroundState {
    pub charge: Charge,
    pub wave: u32,
    pub stage: u32,
    pub stage_ticks: u32,
    pub stage_len: u32,
    pub charged_total: u32,
    scheduled: u32,
    spawned: u32,
    delay: Option<u32>,
    first: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AerialState {
    pub charge: Charge,
    pub volleys: u32,
    pub fired: u32,
    pub target: Option<u64>,
    shots: u32,
    dir: Option<V3>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Hover { at: Option<V3> },
    Start(StartState),
    Approach { goal: V3, queued: PhaseId, start_dist: Option<f64> },
    CoverFire { dest: Option<V3>, dir: i32, ticks: u32 },
    Bombard(RunState),
    Charge(RunState),
    Laser(LaserState),
    Ground(GroundState),
    Aerial(AerialState),
    Dying,
}

impl Phase {
    pub fn id(&self) -> PhaseId {
        match self {
            Phase::Hover { .. } => PhaseId::Hover,
            Phase::Start(_) => PhaseId::Start,
            Phase::Approach { .. } => PhaseId::Approach,
            Phase::CoverFire { .. } => PhaseId::CoverFire,
            Phase::Bombard(_) => PhaseId::Bombard,
            Phase::Charge(_) => PhaseId::Charge,
            Phase::Laser(_) => PhaseId::LaserBeam,
            Phase::Ground(_) => PhaseId::GroundEffect,
            Phase::Aerial(_) => PhaseId::AerialBombard,
            Phase::Dying => PhaseId::Dying,
        }
    }
}

/// Weighted attack choice (09 "Choosing the attack"): normal and aggressive weights.
const WEIGHTS: [(PhaseId, u32, u32); 5] = [
    (PhaseId::Charge, 100, 0),
    (PhaseId::Bombard, 200, 50),
    (PhaseId::LaserBeam, 60, 150),
    (PhaseId::GroundEffect, 50, 50),
    (PhaseId::AerialBombard, 70, 150),
];

pub fn pick_weighted(aggressive: bool, roll: f64) -> PhaseId {
    let total: u32 = WEIGHTS.iter().map(|w| if aggressive { w.2 } else { w.1 }).sum();
    let mut x = roll * total as f64;
    for (p, n, a) in WEIGHTS {
        let w = if aggressive { a } else { n } as f64;
        if x < w {
            return p;
        }
        x -= w;
    }
    PhaseId::AerialBombard
}

pub const WAYPOINTS: usize = 24;
pub const WAYPOINT_RADIUS: f64 = 70.0;
pub const AGGRESSION_CAP: f64 = 2400.0;
pub const APPROACH_HEIGHT: i32 = 48;
pub const COVER_FIRE_SHOTS: u32 = 62;
pub const BOMBARD_TIMEOUT: u32 = 101;
pub const LASER_CHARGE: u32 = 60;
pub const GROUND_CHARGE: u32 = 100;
pub const AERIAL_CHARGE: u32 = 100;
pub const WAVE_TIMEOUT: u32 = 3600;

/// Circling waypoint i around O: angle i x 15 degrees, radius 70 (floored), at max(O.y + 40, the terrain top).
pub fn waypoint(o: Pos, i: usize, top: &dyn Fn(i32, i32) -> i32) -> V3 {
    let a = (i as f64 * 15.0).to_radians();
    let x = o.x + (WAYPOINT_RADIUS * a.cos()).floor() as i32;
    let z = o.z + (WAYPOINT_RADIUS * a.sin()).floor() as i32;
    V3::new(x as f64, (o.y + 40).max(top(x, z)) as f64, z as f64)
}

/// The fight's brain: the current phase, the aggression clock and the flight state.
#[derive(Clone, Debug)]
pub struct Brain {
    pub body: Body,
    pub origin: Pos,
    pub phase: Phase,
    /// The aggression modifier M (kept between runs).
    pub aggression: f64,
    /// The failed-attack count F.
    pub failures: u32,
    /// `wardenChargeAttack`.
    pub charge_attack: bool,
    /// The flight of the current phase this tick and its destination.
    pub dest: Option<V3>,
    pub params: FlightParams,
    pub rng: Rng,
    /// The warden's shield and the config maxima (read by the attack choice and aborts).
    pub shield: f64,
    pub max_shield: f64,
    pub max_health: f64,
    pub crystals_alive: usize,
}

impl Brain {
    /// A new warden at `pos` with heading `yaw`, in the Start phase.
    pub fn new(origin: Pos, pos: V3, yaw: f64, charge_attack: bool, seed: u64) -> Self {
        let mut b = Brain {
            body: Body::new(pos, yaw),
            origin,
            phase: Phase::Hover { at: None },
            aggression: 0.0,
            failures: 0,
            charge_attack,
            dest: None,
            params: FlightParams::default(),
            rng: Rng(seed | 1),
            shield: 0.0,
            max_shield: 16_000.0,
            max_health: 1000.0,
            crystals_alive: 0,
        };
        b.phase = b.enter(PhaseId::Start, None);
        b
    }

    /// Back from a saved phase id: the phase re-entered fresh; phases needing a target or a goal start at Start.
    pub fn restore(&mut self, id: PhaseId) {
        let id = match id {
            PhaseId::Bombard | PhaseId::Charge | PhaseId::Approach => PhaseId::Start,
            other => other,
        };
        self.phase = self.enter(id, None);
    }

    pub fn phase_id(&self) -> PhaseId {
        self.phase.id()
    }

    pub fn is_stationary(&self) -> bool {
        self.phase_id().stationary()
    }

    pub fn is_immune(&self) -> bool {
        match &self.phase {
            Phase::Ground(_) | Phase::Aerial(_) => true,
            Phase::Laser(l) => l.beam_charge() < 0.5,
            _ => false,
        }
    }

    /// The charge progress g of a charged attack (0 otherwise).
    pub fn charge_progress(&self) -> f64 {
        match &self.phase {
            Phase::Laser(l) => l.charge.g(),
            Phase::Ground(g) => g.charge.g(),
            Phase::Aerial(a) => a.charge.g(),
            _ => 0.0,
        }
    }

    /// Ground effect / aerial bombard: (trap active, pull and haze on, flight denial on).
    pub fn player_effects(&self) -> (bool, bool, bool) {
        let ch = match &self.phase {
            Phase::Ground(g) => Some(g.charge),
            Phase::Aerial(a) => Some(a.charge),
            _ => None,
        };
        match ch {
            Some(c) => (c.full(), true, c.g() > 0.5),
            None => (false, false, false),
        }
    }

    fn arena_point(&self, up: i32) -> V3 {
        V3::centre(self.origin + Pos::new(0, up, 0))
    }

    fn enter(&mut self, id: PhaseId, target: Option<u64>) -> Phase {
        match id {
            PhaseId::Hover => Phase::Hover { at: None },
            PhaseId::Start => {
                self.aggression = self.aggression.min(AGGRESSION_CAP);
                let k = 1.0 - 0.75 * self.aggression / AGGRESSION_CAP;
                let t = rf(&mut self.rng, 200.0 * k, 600.0 * k);
                Phase::Start(StartState { dest: None, dir: 1, target_level: t, level: 0.0, immediate: false })
            }
            PhaseId::Approach => Phase::Approach { goal: self.arena_point(APPROACH_HEIGHT), queued: PhaseId::Start, start_dist: None },
            PhaseId::CoverFire => Phase::CoverFire { dest: None, dir: 1, ticks: 0 },
            PhaseId::Bombard => Phase::Bombard(RunState::new(target.unwrap_or(u64::MAX))),
            PhaseId::Charge => Phase::Charge(RunState::new(target.unwrap_or(u64::MAX))),
            PhaseId::LaserBeam => Phase::Laser(LaserState {
                charge: Charge::new(LASER_CHARGE),
                run: ri(&mut self.rng, 120, 239) as u32,
                full_time: 0,
                target: None,
                beam: None,
            }),
            PhaseId::GroundEffect => Phase::Ground(GroundState {
                charge: Charge::new(GROUND_CHARGE),
                wave: ri(&mut self.rng, 8, 13) as u32,
                stage: 0,
                stage_ticks: 0,
                stage_len: 0,
                charged_total: 0,
                scheduled: 0,
                spawned: 0,
                delay: None,
                first: true,
            }),
            PhaseId::AerialBombard => Phase::Aerial(AerialState {
                charge: Charge::new(AERIAL_CHARGE),
                volleys: ri(&mut self.rng, 5, 9) as u32,
                fired: 0,
                target: None,
                shots: 0,
                dir: None,
            }),
            PhaseId::Dying => Phase::Dying,
        }
    }

    /// Go to Start (optionally counting failed attacks).
    fn to_start(&mut self, failures: u32) -> Option<Phase> {
        self.failures += failures;
        Some(self.enter(PhaseId::Start, None))
    }

    /// Lethal damage outside a stationary phase.
    pub fn enter_dying(&mut self) {
        self.phase = Phase::Dying;
    }

    /// One server tick of the phase loop (09 "Phase loop" steps 1-3). `shield` and the maxima are the warden's.
    pub fn tick(&mut self, w: &dyn AiWorld, shield: f64, max_shield: f64, max_health: f64, crystals_alive: usize, slowed: bool) -> Vec<Act> {
        self.shield = shield;
        self.max_shield = max_shield;
        self.max_health = max_health;
        self.crystals_alive = crystals_alive;
        let mut acts = Vec::new();
        self.dest = None;
        self.params = FlightParams::default();
        for _ in 0..4 {
            let mut phase = std::mem::replace(&mut self.phase, Phase::Dying);
            let next = self.act(&mut phase, w, &mut acts);
            match next {
                Some(n) => {
                    acts.push(Act::Phase(n.id()));
                    self.phase = n;
                }
                None => {
                    self.phase = phase;
                    break;
                }
            }
        }
        if self.aggression > 0.0 {
            self.aggression = (self.aggression - 1.0).max(0.0);
        }
        self.body.fly(self.dest, self.params, slowed);
        acts
    }

    fn nearest_waypoint(&self, w: &dyn AiWorld) -> usize {
        let top = |x, z| w.terrain_top(x, z);
        let range = if self.crystals_alive > 0 { 0..WAYPOINTS } else { 12..WAYPOINTS };
        range
            .min_by(|&a, &b| {
                let da = waypoint(self.origin, a, &top).dist(self.body.pos);
                let db = waypoint(self.origin, b, &top).dist(self.body.pos);
                da.total_cmp(&db)
            })
            .unwrap_or(0)
    }

    /// A circling destination `steps` round from the nearest waypoint (the direction flips 1 in 8), 0..20 up.
    fn circle_dest(&mut self, w: &dyn AiWorld, dir: &mut i32, steps: i64) -> V3 {
        let n = self.nearest_waypoint(w) as i64;
        if self.rng.f64() < 0.125 {
            *dir = -*dir;
        }
        let i = (n + *dir as i64 * steps).rem_euclid(WAYPOINTS as i64) as usize;
        let top = |x, z| w.terrain_top(x, z);
        let p = waypoint(self.origin, i, &top);
        p.add(V3::new(0.0, rf(&mut self.rng, 0.0, 20.0), 0.0))
    }

    fn choose_attack(&mut self, w: &dyn AiWorld) -> Option<Phase> {
        if w.close_player() && (self.shield < self.max_shield || self.rng.f64() < 0.25) {
            return Some(self.enter(PhaseId::CoverFire, None));
        }
        let list = w.attackable();
        if list.is_empty() {
            return None;
        }
        let aggressive = self.aggression > 1800.0 || self.failures > 3;
        let roll = self.rng.f64();
        let id = pick_weighted(aggressive, roll);
        match id {
            PhaseId::Charge | PhaseId::Bombard => {
                let t = list[self.rng.range(0, list.len() as i64 - 1) as usize];
                Some(self.enter(id, Some(t)))
            }
            queued => {
                self.failures = 0;
                let mut p = self.enter(PhaseId::Approach, None);
                if let Phase::Approach { queued: q, .. } = &mut p {
                    *q = queued;
                }
                Some(p)
            }
        }
    }

    fn act(&mut self, phase: &mut Phase, w: &dyn AiWorld, acts: &mut Vec<Act>) -> Option<Phase> {
        match phase {
            Phase::Hover { at } => {
                // It hangs where the phase began.
                at.get_or_insert(self.body.pos);
                self.dest = None;
                self.params = FlightParams { climb: 1.0, ..FlightParams::default() };
                None
            }
            Phase::Start(s) => {
                self.params = FlightParams::default();
                let far = s.dest.is_none_or(|d| {
                    let dd = d.dist(self.body.pos);
                    dd < 10.0 || dd > 150.0
                });
                if far {
                    let mut dir = s.dir;
                    let steps = self.rng.range(5, 11);
                    s.dest = Some(self.circle_dest(w, &mut dir, steps));
                    s.dir = dir;
                }
                self.dest = s.dest;
                s.level += w.tracked_players() as f64;
                if s.immediate || s.level >= s.target_level / (self.failures.max(1) as f64) {
                    s.immediate = false;
                    return self.choose_attack(w);
                }
                None
            }
            Phase::Approach { goal, queued, start_dist } => {
                let d = self.body.pos.dist(*goal);
                let r = *start_dist.get_or_insert(d.max(32.0));
                self.dest = Some(*goal);
                self.params = FlightParams { speed: 0.2 + 2.0 * (d / 32.0).min(1.0), climb: 0.6, agile: true, yaw_mult: 1.0 };
                if *queued == PhaseId::Start {
                    return self.to_start(0);
                }
                if d > r + 64.0 {
                    return self.to_start(0);
                }
                if d <= 5.0 {
                    let q = *queued;
                    return Some(self.enter(q, None));
                }
                None
            }
            Phase::CoverFire { dest, dir, ticks } => {
                self.params = FlightParams { speed: 3.0, ..FlightParams::default() };
                if dest.is_none() {
                    let mut d = *dir;
                    *dest = Some(self.circle_dest(w, &mut d, 12));
                    *dir = d;
                }
                self.dest = *dest;
                let from = head_point(&self.body, false);
                let r = |rng: &mut Rng| rf(rng, -25.0, 25.0);
                let aim = self.body.pos.add(V3::new(r(&mut self.rng), r(&mut self.rng), r(&mut self.rng)));
                acts.push(Act::Shoot { from, dir: aim.sub(from), fuse: Some(aim) });
                acts.push(Act::ShootEvent);
                *ticks += 1;
                let arrived = dest.is_some_and(|d| d.dist(self.body.pos) < 10.0);
                if *ticks >= COVER_FIRE_SHOTS || arrived {
                    let mut p = self.enter(PhaseId::Start, None);
                    if let Phase::Start(s) = &mut p {
                        s.immediate = true;
                    }
                    return Some(p);
                }
                None
            }
            Phase::Bombard(run) => {
                run.ticks += 1;
                let Some(t) = w.target(run.target) else { return self.to_start(1) };
                let dist = t.feet.dist(self.body.pos);
                self.dest = Some(t.feet);
                if !run.active && self.body.relative_angle(t.feet).abs() < 1.0 {
                    run.active = true;
                }
                self.params = FlightParams {
                    speed: if run.active { ((dist - 55.0) / 10.0).clamp(0.5, 3.0) } else { 0.5 },
                    climb: 3.0,
                    agile: false,
                    yaw_mult: if run.active { 2.0 } else { 1.0 },
                };
                if dist < 20.0 {
                    return self.to_start(1);
                }
                if run.active {
                    if run.active_ticks % 2 == 0 && dist <= 90.0 {
                        let from = head_point(&self.body, false);
                        let g = |rng: &mut Rng| gaussian(rng) * 10.0;
                        let aim = t.feet.add(t.vel.scale(5.0)).add(V3::new(g(&mut self.rng), g(&mut self.rng), g(&mut self.rng)));
                        acts.push(Act::Shoot { from, dir: aim.sub(from), fuse: Some(aim) });
                        acts.push(Act::ShootSound { pitch: shoot_pitch(&mut self.rng) });
                    }
                    if matches!(run.active_ticks, 0 | 5 | 10 | 15) {
                        acts.push(Act::Growl { pitch: rf(&mut self.rng, 0.95, 1.15) as f32 });
                    }
                    run.active_ticks += 1;
                }
                if run.abort && !run.active && run.ticks > 80 {
                    return self.to_start(1);
                }
                if run.ticks >= BOMBARD_TIMEOUT + 1 {
                    return self.to_start(1);
                }
                None
            }
            Phase::Charge(run) => {
                run.ticks += 1;
                let Some(t) = w.target(run.target) else { return self.to_start(1) };
                if !self.charge_attack {
                    // The original's inverted check: it gives up at once (Q29 "false").
                    return self.to_start(1);
                }
                let dist = t.feet.dist(self.body.pos);
                self.dest = Some(t.feet);
                if !run.active && self.body.relative_angle(t.feet).abs() < 1.0 {
                    run.active = true;
                }
                self.params = FlightParams {
                    speed: if run.active { 3.0 } else { 0.5 },
                    climb: 3.0,
                    agile: true,
                    yaw_mult: if run.active { 2.0 } else { 1.0 },
                };
                if run.abort {
                    return self.to_start(0);
                }
                if run.active {
                    if matches!(run.active_ticks, 0 | 5 | 10 | 15) {
                        acts.push(Act::Growl { pitch: rf(&mut self.rng, 0.95, 1.15) as f32 });
                    }
                    run.active_ticks += 1;
                }
                if dist <= 5.0 {
                    acts.push(Act::Bite { target: t.id });
                    return self.to_start(0);
                }
                if run.active {
                    if run.active_ticks >= 100 || (run.active_ticks > 10 && dist > run.closest + 16.0) {
                        return self.to_start(2);
                    }
                    run.closest = run.closest.min(dist);
                }
                if run.ticks >= 200 {
                    return self.to_start(2);
                }
                None
            }
            Phase::Laser(l) => self.laser(l, w, acts),
            Phase::Ground(g) => self.ground(g, w, acts),
            Phase::Aerial(a) => self.aerial(a, w, acts),
            Phase::Dying => {
                let rest = V3::bottom_centre(self.origin + Pos::new(0, 15, 0));
                self.dest = Some(rest);
                self.params = FlightParams { speed: 1.5, climb: 3.0, agile: true, yaw_mult: 1.0 };
                let d = rest.dist(self.body.pos);
                if d <= 10.0 || d > 150.0 {
                    acts.push(Act::StartDeath);
                }
                None
            }
        }
    }

    fn pick_target(&mut self, w: &dyn AiWorld) -> Option<u64> {
        let list = w.attackable();
        if list.is_empty() { None } else { Some(list[self.rng.range(0, list.len() as i64 - 1) as usize]) }
    }

    fn laser(&mut self, l: &mut LaserState, w: &dyn AiWorld, acts: &mut Vec<Act>) -> Option<Phase> {
        if let Some(p) = l.charge.advance() {
            acts.push(p);
        }
        l.beam = None;
        if l.full_time >= l.run {
            return self.to_start(0);
        }
        let t = match l.target.and_then(|id| w.target(id)) {
            Some(t) => t,
            None => match self.pick_target(w).and_then(|id| w.target(id)) {
                Some(t) => t,
                None => return self.to_start(0),
            },
        };
        l.target = Some(t.id);
        self.body.face(t.centre);
        let from = self.body.muzzle();
        let hit = w.ray_block(from, t.centre);
        let to = hit.unwrap_or(t.centre);
        let b = l.beam_charge();
        if b >= 1.0 {
            l.full_time += 1;
        }
        if b < 0.5 {
            return None;
        }
        let pw = (b - 0.5) / 0.5;
        let x = l.secondary();
        let shown = pw + x.unwrap_or(0.0);
        acts.push(Act::Laser { from, to, w: shown });
        l.beam = Some((from, to, shown));
        if let Some(h) = hit {
            if l.charge.charged % 2 == 0 {
                acts.push(Act::LaserBlast(h));
            }
            return None;
        }
        let act = match x {
            None => Act::LaserHit { target: t.id, amount: pw * 20.0, bypass: false },
            Some(x) if x < 1.0 => Act::LaserHit { target: t.id, amount: 1.0 + x + x * 3.4e36, bypass: false },
            Some(x) => Act::LaserHit { target: t.id, amount: 1.0 + x + x * 3.4e36, bypass: true },
        };
        acts.push(act);
        None
    }

    fn summon_point(&mut self) -> V3 {
        let mut p = self.body.pos;
        for i in 0..10 {
            let off = V3::new(ri(&mut self.rng, -40, 39) as f64, ri(&mut self.rng, -10, 9) as f64, ri(&mut self.rng, -40, 39) as f64);
            p = self.body.pos.add(off);
            if off.len() <= 40.0 || i == 9 {
                break;
            }
        }
        p.sub(V3::new(0.0, 10.0, 0.0))
    }

    fn ground(&mut self, g: &mut GroundState, w: &dyn AiWorld, acts: &mut Vec<Act>) -> Option<Phase> {
        if g.first {
            g.first = false;
            acts.push(Act::RemoveWithers);
        }
        if let Some(p) = g.charge.advance() {
            acts.push(p);
        }
        if !g.charge.full() {
            return None;
        }
        g.charged_total += 1;
        // The wither spawner, every charged tick.
        let alive = w.withers_alive() as u32;
        let died = g.spawned.saturating_sub(alive);
        if let Some(d) = g.delay {
            if d <= 1 {
                g.delay = None;
                g.spawned += 1;
                let at = self.summon_point();
                acts.push(Act::SpawnWither(at));
            } else {
                g.delay = Some(d - 1);
            }
        } else if g.scheduled < g.wave && g.charge.charged % 5 == 0 {
            g.delay = Some(ri(&mut self.rng, 3, 7) as u32);
            g.scheduled += 1;
        } else if g.scheduled >= g.wave && died >= g.wave && alive < 2 {
            g.delay = Some(ri(&mut self.rng, 80, 219) as u32);
        }
        let origin_y = self.origin.y as f64 + 15.0;
        let next_stage = |g: &mut GroundState, rng: &mut Rng, acts: &mut Vec<Act>| {
            g.charge.restart(GROUND_CHARGE);
            g.stage_len = ri(rng, 120, 239) as u32;
            g.stage += 1;
            g.stage_ticks = 0;
            acts.push(Act::ChargeRestart);
        };
        match g.stage {
            0 => {
                if died >= g.wave || g.charged_total >= WAVE_TIMEOUT {
                    next_stage(g, &mut self.rng, acts);
                }
            }
            1 | 2 => {
                g.stage_ticks += 1;
                let from = self.body.at_angle(-55.0, 7.0, self.body.pos.y);
                let r = if g.stage == 1 { ri(&mut self.rng, 30, 69) } else { ri(&mut self.rng, 0, 59) } as f64;
                let aim = self.body.at_angle(35.0, r, origin_y);
                acts.push(Act::Shoot { from, dir: aim.sub(from), fuse: None });
                acts.push(Act::ShootSound { pitch: shoot_pitch(&mut self.rng) });
                acts.push(Act::Puff(from));
                self.body.yaw = wrap_degrees(self.body.yaw + 1.0 + 10.0 * (g.stage_ticks as f64 / g.stage_len.max(1) as f64));
                if g.stage_ticks >= g.stage_len {
                    next_stage(g, &mut self.rng, acts);
                }
            }
            _ => {
                g.stage_ticks += 1;
                let from = self.body.muzzle();
                for _ in 0..2 {
                    let aim = V3::new(self.body.pos.x + ri(&mut self.rng, -80, 79) as f64, origin_y, self.body.pos.z + ri(&mut self.rng, -80, 79) as f64);
                    acts.push(Act::Shoot { from, dir: aim.sub(from), fuse: None });
                }
                acts.push(Act::Puff(from));
                acts.push(Act::ShootSound { pitch: shoot_pitch(&mut self.rng) });
                self.body.yaw = wrap_degrees(self.body.yaw + 1.0);
                if g.stage_ticks >= g.stage_len {
                    acts.push(Act::RemoveWithers);
                    return self.to_start(0);
                }
            }
        }
        None
    }

    fn aerial(&mut self, a: &mut AerialState, w: &dyn AiWorld, acts: &mut Vec<Act>) -> Option<Phase> {
        if let Some(p) = a.charge.advance() {
            acts.push(p);
        }
        let g = a.charge.g();
        let mut t = a.target.and_then(|id| w.target(id));
        if t.is_none() && g > 0.75 {
            let list = w.attackable();
            let pick = match list.len() {
                0 => None,
                1 => Some(list[0]),
                n => {
                    let mut found = None;
                    for _ in 0..2 * n {
                        let id = list[self.rng.range(0, n as i64 - 1) as usize];
                        if let Some(tt) = w.target(id)
                            && w.ray_block(self.body.pos, tt.centre).is_none()
                        {
                            found = Some(id);
                            break;
                        }
                    }
                    found.or_else(|| Some(list[self.rng.range(0, n as i64 - 1) as usize]))
                }
            };
            let Some(id) = pick else { return None };
            a.target = Some(id);
            a.shots = ri(&mut self.rng, 15, 19) as u32;
            a.dir = None;
            t = w.target(id);
        } else if t.is_none() {
            self.body.yaw = wrap_degrees(self.body.yaw + 5.0);
            return None;
        }
        let Some(t) = t else { return None };
        // Q30 (1:1): the target heading is added, not set.
        let b = self.body.bearing(t.centre);
        self.body.yaw = wrap_degrees(self.body.yaw + (-b - 180.0));
        if a.charge.charged < 10 {
            return None;
        }
        let from = self.body.muzzle();
        let dir = *a.dir.get_or_insert_with(|| t.feet.sub(from).norm());
        let j = |rng: &mut Rng| rf(rng, -0.05, 0.05);
        let d = dir.add(V3::new(j(&mut self.rng), j(&mut self.rng), j(&mut self.rng)));
        acts.push(Act::Shoot { from, dir: d, fuse: None });
        acts.push(Act::ShootSound { pitch: shoot_pitch(&mut self.rng) });
        if a.shots > 0 {
            a.shots -= 1;
        } else {
            a.fired += 1;
            a.target = None;
            a.dir = None;
            let q = 20 + ((1.0 - a.fired as f64 / a.volleys as f64) * 80.0).floor().max(0.0) as u32;
            a.charge.restart(q);
            acts.push(Act::ChargeRestart);
            if a.fired >= a.volleys {
                return self.to_start(0);
            }
        }
        None
    }

    /// A crystal took damage but survived (`dealt` after its 10 % / 100 % rule).
    pub fn on_crystal_damaged(&mut self, dealt: f64) {
        if let Phase::Start(s) = &mut self.phase {
            s.level += 0.25 * s.target_level * dealt / 10.0;
            self.aggression += 120.0 * dealt / 10.0;
        }
    }

    /// A crystal was destroyed; `blame` = the blamed player (id, distance from W) unless creative-invulnerable.
    pub fn on_crystal_destroyed(&mut self, blame: Option<(u64, f64)>) {
        if !matches!(self.phase, Phase::Start(_)) {
            return;
        }
        match blame {
            Some((id, d)) => {
                let bombard = d >= 40f64.sqrt() && self.rng.f64() < 0.5;
                self.phase = self.enter(if bombard { PhaseId::Bombard } else { PhaseId::Charge }, Some(id));
            }
            None => {
                if let Phase::Start(s) = &mut self.phase {
                    s.level = s.target_level;
                }
            }
        }
    }
}

impl PhaseReaction for Brain {
    fn on_hit(&mut self, hit: &WardenHit, blocked: bool, shield: f64) {
        let d = hit.amount;
        match &mut self.phase {
            Phase::Start(s) => {
                if blocked {
                    s.level += 0.5 * s.target_level * d / 50.0;
                }
                s.level += if shield > d { 0.5 * s.target_level * d / 1600.0 } else { 0.5 * s.target_level * d / 100.0 };
                self.aggression += 240.0;
            }
            Phase::Bombard(run) => {
                run.damage += d;
                let limit = if shield > d { 512.0 } else { 128.0 };
                if run.damage > limit {
                    run.abort = true;
                }
            }
            Phase::Charge(run) => {
                run.damage += d;
                let limit = if shield > 0.0 { 0.05 * self.max_shield } else { 0.05 * self.max_health };
                if run.damage > limit {
                    run.abort = true;
                }
            }
            _ => {}
        }
    }

    fn immune(&self) -> bool {
        self.is_immune()
    }

    fn stationary(&self) -> bool {
        self.is_stationary()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::warden::{Warden, WardenConfig, WardenHitResult};

    struct World {
        tracked: usize,
        close: bool,
        players: Vec<Target>,
        withers: usize,
        wall: bool,
    }

    impl World {
        fn one(at: V3) -> World {
            World { tracked: 1, close: false, players: vec![Target { id: 7, feet: at, centre: at.add(V3::new(0.0, 0.9, 0.0)), vel: V3::default(), invulnerable: false }], withers: 0, wall: false }
        }
    }

    impl AiWorld for World {
        fn tracked_players(&self) -> usize {
            self.tracked
        }
        fn close_player(&self) -> bool {
            self.close
        }
        fn attackable(&self) -> Vec<u64> {
            self.players.iter().map(|p| p.id).collect()
        }
        fn target(&self, id: u64) -> Option<Target> {
            self.players.iter().find(|p| p.id == id).copied()
        }
        fn terrain_top(&self, _: i32, _: i32) -> i32 {
            0
        }
        fn ray_block(&self, from: V3, to: V3) -> Option<V3> {
            self.wall.then(|| from.add(to).scale(0.5))
        }
        fn withers_alive(&self) -> usize {
            self.withers
        }
    }

    const O: Pos = Pos::new(0, 80, 0);

    fn brain() -> Brain {
        let mut b = Brain::new(O, V3::new(0.5, 160.0, 0.5), 0.0, true, 42);
        b.max_shield = 16_000.0;
        b
    }

    #[test]
    fn facing_and_bearing() {
        let mut b = Body::new(V3::new(0.0, 100.0, 0.0), 0.0);
        // Heading 0: facing -Z.
        let f = b.facing();
        assert!(f.x.abs() < 1e-9 && (f.z + 1.0).abs() < 1e-9);
        let p = V3::new(30.0, 100.0, 40.0);
        b.face(p);
        assert!(b.relative_angle(p).abs() < 1e-6 || (b.relative_angle(p).abs() - 360.0).abs() < 1e-6);
        let dir = p.sub(b.pos).norm();
        assert!(b.facing().dist(V3::new(dir.x, 0.0, dir.z).norm()) < 1e-9);
        // The facing angle (from +X towards +Z) is h - 90: offset 0 is the muzzle direction.
        assert!(b.at_angle(0.0, 7.0, 100.0).dist(b.muzzle()) < 1e-9);
    }

    /// The check value: flying straight at a far destination with m = 1.5 settles at about 1.7 blocks per tick.
    #[test]
    fn flight_settles_at_check_speed() {
        let mut b = Body::new(V3::new(0.0, 100.0, 0.0), 0.0);
        let dest = V3::new(0.0, 100.0, -100_000.0);
        b.face(dest);
        let mut last = b.pos;
        let mut speed = 0.0;
        for _ in 0..400 {
            b.fly(Some(dest), FlightParams::default(), false);
            speed = b.pos.dist(last);
            last = b.pos;
        }
        // "About 1.7": the model as written settles at 1.8.
        assert!((speed - 1.75).abs() < 0.1, "{speed}");
        // No destination: it hangs.
        let at = b.pos;
        b.fly(None, FlightParams::default(), false);
        assert_eq!(b.pos, at);
    }

    #[test]
    fn flight_turns_towards_the_destination() {
        let mut b = Body::new(V3::new(0.0, 100.0, 0.0), 0.0);
        let dest = V3::new(200.0, 120.0, 0.0);
        for _ in 0..300 {
            b.fly(Some(dest), FlightParams::default(), false);
        }
        assert!(b.pos.dist(dest) < 60.0, "{:?}", b.pos);
    }

    #[test]
    fn projectile_flight_and_fuse() {
        let mut p = Projectile::new(V3::default(), V3::new(1.0, 0.0, 0.0), None);
        for _ in 0..200 {
            p.tick(false);
        }
        assert!((p.vel.len() - 1.9).abs() < 1e-3);
        let mut p = Projectile::new(V3::default(), V3::new(1.0, 0.0, 0.0), Some(V3::new(20.0, 0.0, 0.0)));
        let mut t = 0;
        while !p.tick(false) {
            t += 1;
            assert!(t < 100);
        }
        assert!(p.pos.dist(V3::new(20.0, 0.0, 0.0)) <= 2.0);
        // Fired past a point it never reaches within 1: bursts once it stops closing in (after tick 5).
        let mut p = Projectile::new(V3::default(), V3::new(1.0, 0.0, 0.0), Some(V3::new(0.0, 5.0, 0.0)));
        let mut n = 0;
        while !p.tick(false) {
            n += 1;
        }
        assert!(p.age > 5 && n < 20);
    }

    #[test]
    fn burst_numbers() {
        assert_eq!(burst_damage(0.0, 1.0), Some(91.0));
        assert_eq!(burst_damage(15.0, 1.0), None);
        assert_eq!(burst_damage(7.5, 1.0), Some((45.0f64 * 0.75 + 1.0).floor()));
        assert_eq!(burst_damage(0.0, 0.0), None);
        assert_eq!(explosion_damage(8.0, 0.0), Some(113.0));
        assert_eq!(explosion_damage(8.0, 16.0), None);
    }

    #[test]
    fn weights() {
        assert_eq!(pick_weighted(false, 0.0), PhaseId::Charge);
        assert_eq!(pick_weighted(false, 0.21), PhaseId::Bombard);
        assert_eq!(pick_weighted(false, 0.99), PhaseId::AerialBombard);
        assert_eq!(pick_weighted(true, 0.0), PhaseId::Bombard);
        assert_eq!(pick_weighted(true, 0.2), PhaseId::LaserBeam);
        let mut count = [0u32; 10];
        for i in 0..4800 {
            count[pick_weighted(false, i as f64 / 4800.0) as usize] += 1;
        }
        assert_eq!(count[PhaseId::Charge as usize], 1000);
        assert_eq!(count[PhaseId::Bombard as usize], 2000);
        assert_eq!(count[PhaseId::LaserBeam as usize], 600);
    }

    #[test]
    fn waypoints() {
        let p = waypoint(O, 0, &|_, _| 0);
        assert_eq!(p, V3::new(70.0, 120.0, 0.0));
        let p = waypoint(O, 6, &|_, _| 200);
        assert_eq!((p.x, p.y, p.z), (0.0, 200.0, 70.0));
    }

    /// One player, no hits: the first attack comes within 200..600 ticks (10-30 s).
    #[test]
    fn aggression_clock_first_attack() {
        let w = World::one(V3::new(0.5, 100.0, 60.0));
        for seed in 1..20 {
            let mut b = Brain::new(O, V3::new(0.5, 160.0, 0.5), 0.0, true, seed);
            b.max_shield = 16_000.0;
            let mut t = 0;
            while b.phase_id() == PhaseId::Start {
                b.tick(&w, 16_000.0, 16_000.0, 1000.0, 14, false);
                t += 1;
                assert!(t < 700);
            }
            assert!((200..=601).contains(&t), "{t}");
        }
    }

    #[test]
    fn close_player_triggers_cover_fire() {
        let mut w = World::one(V3::new(0.5, 150.0, 10.0));
        w.close = true;
        let mut b = brain();
        if let Phase::Start(s) = &mut b.phase {
            s.level = s.target_level;
        }
        // Shield below max: always cover fire.
        let acts = b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
        assert_eq!(b.phase_id(), PhaseId::CoverFire);
        assert!(acts.contains(&Act::Phase(PhaseId::CoverFire)));
        // Cover fire shoots every tick (the first in the same tick) and ends after 62 into an immediate attack.
        let mut shots = acts.iter().filter(|a| matches!(a, Act::Shoot { .. })).count();
        for _ in 0..80 {
            if b.phase_id() != PhaseId::CoverFire {
                break;
            }
            shots += b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false).iter().filter(|a| matches!(a, Act::Shoot { fuse: Some(_), .. })).count();
        }
        assert!(shots <= 62 + 62);
        assert_ne!(b.phase_id(), PhaseId::Start, "an immediate attack follows (cover fire again for a close player)");
    }

    #[test]
    fn approach_then_laser() {
        let w = World::one(V3::new(0.5, 81.0, 30.0));
        let mut b = brain();
        let mut p = b.enter(PhaseId::Approach, None);
        if let Phase::Approach { queued, .. } = &mut p {
            *queued = PhaseId::LaserBeam;
        }
        b.phase = p;
        b.body.pos = V3::new(0.5, 128.0, 2.0);
        b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
        assert_eq!(b.phase_id(), PhaseId::LaserBeam);
        assert!(b.is_stationary() && b.is_immune());
        let mut first_hit = None;
        let mut lethal = None;
        let mut end = None;
        for t in 1..600 {
            let acts = b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
            if b.phase_id() != PhaseId::LaserBeam {
                end = Some(t);
                break;
            }
            for a in acts {
                if let Act::LaserHit { amount, bypass, .. } = a {
                    first_hit.get_or_insert(t);
                    if bypass {
                        lethal.get_or_insert(t);
                    }
                    assert!(amount >= 0.0);
                }
            }
            if t == 110 {
                assert!(b.is_immune());
            }
            if t == 125 {
                assert!(!b.is_immune());
            }
        }
        // Beam visible (B >= 0.5) from charged tick 60 = tick 120; full secondary at charged 150 = tick 210.
        assert_eq!(first_hit, Some(119));
        assert_eq!(lethal, Some(209));
        let e = end.unwrap();
        assert!((295..=420).contains(&e), "{e}");
    }

    #[test]
    fn obstructed_laser_blasts_every_other_tick() {
        let mut w = World::one(V3::new(0.5, 81.0, 30.0));
        w.wall = true;
        let mut b = brain();
        b.phase = b.enter(PhaseId::LaserBeam, None);
        let mut blasts = 0;
        let mut hits = 0;
        for _ in 0..160 {
            for a in b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false) {
                match a {
                    Act::LaserBlast(_) => blasts += 1,
                    Act::LaserHit { .. } => hits += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(hits, 0);
        assert!((19..=21).contains(&blasts), "{blasts}");
    }

    #[test]
    fn bombard_fails_by_timeout() {
        let w = World::one(V3::new(0.5, 100.0, 120.0));
        let mut b = brain();
        b.phase = b.enter(PhaseId::Bombard, Some(7));
        let mut shots = 0;
        let mut t = 0;
        while b.phase_id() == PhaseId::Bombard {
            shots += b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false).iter().filter(|a| matches!(a, Act::Shoot { .. })).count();
            t += 1;
        }
        assert_eq!(t, 102);
        assert_eq!(b.failures, 1);
        assert!(shots <= 51);
        // An invalid target: Start with a failure at once.
        let w = World { players: vec![], ..World::one(V3::default()) };
        b.phase = b.enter(PhaseId::Bombard, Some(7));
        b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
        assert_eq!((b.phase_id(), b.failures), (PhaseId::Start, 2));
    }

    #[test]
    fn charge_bites_or_gives_up() {
        // Q29: the bite (true).
        let w = World::one(V3::new(0.5, 160.0, -40.0));
        let mut b = brain();
        b.phase = b.enter(PhaseId::Charge, Some(7));
        let mut bit = false;
        for _ in 0..200 {
            if b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false).iter().any(|a| matches!(a, Act::Bite { target: 7 })) {
                bit = true;
                break;
            }
        }
        assert!(bit);
        assert_eq!((b.phase_id(), b.failures), (PhaseId::Start, 0));
        // The original (false): gives up at once with a failure.
        let mut b = Brain::new(O, V3::new(0.5, 160.0, 0.5), 0.0, false, 3);
        b.phase = b.enter(PhaseId::Charge, Some(7));
        b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
        assert_eq!((b.phase_id(), b.failures), (PhaseId::Start, 1));
    }

    #[test]
    fn charge_damage_abort() {
        let w = World::one(V3::new(0.5, 160.0, -200.0));
        let mut b = brain();
        b.phase = b.enter(PhaseId::Charge, Some(7));
        b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
        // Shield down: 5 % of health (50).
        let hit = WardenHit { amount: 60.0, player: true, head: true, ..Default::default() };
        let mut warden = Warden::new(&WardenConfig::default());
        assert!(matches!(warden.hurt(hit, 0, &mut b), WardenHitResult::Damaged { .. }));
        b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false);
        assert_eq!((b.phase_id(), b.failures), (PhaseId::Start, 0));
    }

    #[test]
    fn ground_effect_waves_and_stages() {
        let mut w = World::one(V3::new(0.5, 90.0, 20.0));
        let mut b = brain();
        b.phase = b.enter(PhaseId::GroundEffect, None);
        let mut spawned = 0;
        let mut removed = 0;
        let mut restarts = 0;
        let mut t = 0;
        while b.phase_id() == PhaseId::GroundEffect && t < 6000 {
            for a in b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false) {
                match a {
                    Act::SpawnWither(_) => spawned += 1,
                    Act::RemoveWithers => removed += 1,
                    Act::ChargeRestart => restarts += 1,
                    _ => {}
                }
            }
            // Withers die as soon as they appear (the wave ends early).
            w.withers = 0;
            t += 1;
            if t == 40 {
                assert!(b.is_immune() && b.is_stationary());
                assert_eq!(b.player_effects(), (false, true, false));
            }
        }
        assert_eq!(b.phase_id(), PhaseId::Start);
        assert!(spawned >= 8);
        assert_eq!(removed, 2);
        assert_eq!(restarts, 3);
    }

    #[test]
    fn aerial_bombard_volleys() {
        let w = World::one(V3::new(0.5, 90.0, 40.0));
        let mut b = brain();
        b.phase = b.enter(PhaseId::AerialBombard, None);
        let volleys = if let Phase::Aerial(a) = &b.phase { a.volleys } else { 0 };
        let mut shots = 0;
        let mut t = 0;
        while b.phase_id() == PhaseId::AerialBombard && t < 3000 {
            shots += b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false).iter().filter(|a| matches!(a, Act::Shoot { .. })).count();
            t += 1;
        }
        assert_eq!(b.phase_id(), PhaseId::Start);
        assert!(shots as u32 >= 16 * volleys && shots as u32 <= 20 * volleys, "{shots} {volleys}");
    }

    #[test]
    fn start_reactions() {
        let mut b = brain();
        let (t0, a0) = if let Phase::Start(s) = &b.phase { (s.target_level, s.level) } else { panic!() };
        let hit = WardenHit { amount: 50.0, player: true, head: true, ..Default::default() };
        b.on_hit(&hit, true, 1000.0);
        let a1 = if let Phase::Start(s) = &b.phase { s.level } else { panic!() };
        assert!((a1 - a0 - (0.5 * t0 + 0.5 * t0 * 50.0 / 1600.0)).abs() < 1e-9);
        assert_eq!(b.aggression, 240.0);
        b.on_crystal_damaged(10.0);
        assert_eq!(b.aggression, 360.0);
        // A destroyed crystal with a blamed player far away: bombard or charge at once.
        b.on_crystal_destroyed(Some((7, 50.0)));
        assert!(matches!(b.phase_id(), PhaseId::Bombard | PhaseId::Charge));
        let mut b = brain();
        b.on_crystal_destroyed(None);
        if let Phase::Start(s) = &b.phase {
            assert_eq!(s.level, s.target_level);
        }
        // Entering Start caps M at 2400 and sets T by it.
        b.aggression = 5000.0;
        b.phase = b.enter(PhaseId::Start, None);
        if let Phase::Start(s) = &b.phase {
            assert!(s.target_level >= 50.0 && s.target_level <= 150.0);
        }
        assert_eq!(b.aggression, 2400.0);
    }

    #[test]
    fn dying_flies_home_then_dies() {
        let w = World::one(V3::new(0.5, 100.0, 60.0));
        let mut b = brain();
        b.body.pos = V3::new(60.0, 140.0, 0.0);
        b.enter_dying();
        let mut died = false;
        for _ in 0..600 {
            if b.tick(&w, 0.0, 16_000.0, 1000.0, 0, false).contains(&Act::StartDeath) {
                died = true;
                break;
            }
        }
        assert!(died);
        assert!(b.body.pos.dist(V3::new(0.5, 95.0, 0.5)) <= 12.0);
    }

    #[test]
    fn parts_and_hits() {
        let b = Body::new(V3::new(0.0, 100.0, 0.0), 0.0);
        let p = parts(&b, false);
        // Head ahead (-Z for heading 0).
        assert!(p[0].1.centre().z < -6.0);
        let from = V3::new(0.0, 102.5, -20.0);
        assert_eq!(part_hit(&b, false, from, V3::new(0.0, 0.0, 1.0), 30.0), Some(Part::Head));
        assert_eq!(part_hit(&b, false, V3::new(0.0, 101.5, 20.0), V3::new(0.0, 0.0, -1.0), 30.0), Some(Part::Tail(2)));
        assert_eq!(part_hit(&b, false, from, V3::new(1.0, 0.0, 0.0), 30.0), None);
        let push = wing_push(V3::new(3.0, 100.0, 0.0), V3::new(0.0, 100.0, 0.0));
        assert!((push.x - 4.0 / 3.0).abs() < 1e-9 && push.y == 0.2);
        let hp = head_point(&b, false);
        assert!(hp.z < -7.0);
    }

    #[test]
    fn pulls_and_denial() {
        let v = pull(V3::new(200.0, 50.0, 0.0), V3::new(0.0, 128.0, 0.0), 80.0, 1.0);
        assert!(v.x < 0.0 && v.y > 0.0);
        assert_eq!(pull(V3::new(10.0, 96.0, 0.0), V3::new(0.0, 128.0, 0.0), 80.0, 1.0), V3::default());
        assert_eq!(denial_fall(40), 0.0);
        assert_eq!(denial_fall(140), 1.0);
        assert_eq!(denial_fall(1000), 2.0);
    }

    #[test]
    fn saved_phases_restore() {
        let mut b = brain();
        b.restore(PhaseId::Bombard);
        assert_eq!(b.phase_id(), PhaseId::Start);
        b.restore(PhaseId::GroundEffect);
        assert_eq!(b.phase_id(), PhaseId::GroundEffect);
        assert_eq!(PhaseId::from_id(200), PhaseId::Start);
        assert_eq!(PhaseId::from_id(PhaseId::Dying.id()), PhaseId::Dying);
    }
}
