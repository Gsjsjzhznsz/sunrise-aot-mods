//! Floating seabirds (SPECS §3.10): air-breathing birds that sit on the water, the seagull and the auk.
//!
//! A floating bird is held at the surface (no gravity, no sinking), bobbing with the waves; its mod's behaviours
//! paddle it across (`paddle`) or let it drift (`Float`). Nothing else: it breathes air as any bird, needs no bucket and
//! never dries out, and out of the water its mod walks it on land. Its look on the water is its mod's drawing.
use crate::body::{Behaviour, Body, Vec3, World};
use crate::flight::heading_of;

/// How a bird floats, as its mod gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floating {
    /// How deep it sits (blocks of its feet under the surface).
    pub depth: f64,
    /// How high it bobs (blocks over and under its rest) and how fast (radians a tick).
    pub bob: f64,
    pub pace: f64,
    /// Its drift on the water (blocks a tick), and how long it keeps a heading before it turns (ticks).
    pub drift: f64,
    pub turn: (i32, i32),
    /// How fast it paddles where it means to go (blocks a tick).
    pub paddle: f64,
}

impl Floating {
    /// Its neutral values, for a mod's literal to end with (`..Floating::DEFAULT`): the seagull's.
    pub const DEFAULT: Floating = Floating {
        depth: 0.15,
        bob: 0.03,
        pace: 0.1,
        drift: 0.01,
        turn: (60, 180),
        paddle: 0.05,
    };
}

/// The top of the water over `m` (blocks): its last tenth left out, as vanilla's water is drawn.
pub fn surface(m: &Body, cx: &World<'_>) -> f64 {
    m.position.y + crate::aquatic::water_over(cx, m.position.array(), 4) - 0.1
}

/// Holds `m` at the surface this tick, bobbing (no gravity, its height eased to the waves): what moves it across is
/// its behaviour's.
pub fn hold(m: &mut Body, cx: &World<'_>, how: &Floating) {
    m.no_gravity = true;
    let bob = (f64::from(m.age) * how.pace).sin() * how.bob;
    m.velocity.y = ((surface(m, cx) - how.depth + bob - m.position.y) * 0.3).clamp(-0.1, 0.1);
}

/// Paddles `m` at the surface towards `to` (across), at `how.paddle` times `speed`, facing it.
pub fn paddle(m: &mut Body, cx: &World<'_>, how: &Floating, to: [f64; 3], speed: f64) {
    hold(m, cx, how);
    let (dx, dz) = (to[0] - m.position.x, to[2] - m.position.z);
    let n = dx.hypot(dz);
    if n < 0.05 {
        m.velocity.x = 0.0;
        m.velocity.z = 0.0;
        return;
    }
    let v = (how.paddle * speed).min(n);
    m.velocity.x = dx / n * v;
    m.velocity.z = dz / n * v;
    m.yaw = heading_of(dx, dz);
    m.body_yaw = m.yaw;
}

/// Bobbing on the waves: in the water it floats at the surface, drifting slowly, turning now and then.
#[derive(Debug)]
pub struct Float {
    how: &'static Floating,
    drift: [f64; 2],
    wait: i32,
}

impl Float {
    pub fn new(how: &'static Floating) -> Float {
        Float {
            how,
            drift: [0.0; 2],
            wait: 0,
        }
    }
}

impl Behaviour for Float {
    fn can_use(&mut self, m: &mut Body, _: &World<'_>) -> bool {
        m.in_water
    }
    fn tick(&mut self, m: &mut Body, cx: &World<'_>) {
        self.wait -= 1;
        if self.wait <= 0 {
            self.wait = m.random.between(self.how.turn);
            let angle = f64::from(m.random.next_float()) * std::f64::consts::TAU;
            self.drift = [angle.cos() * self.how.drift, angle.sin() * self.how.drift];
            m.yaw = heading_of(self.drift[0], self.drift[1]);
            m.body_yaw = m.yaw;
        }
        hold(m, cx, self.how);
        m.velocity = Vec3 {
            x: self.drift[0],
            y: m.velocity.y,
            z: self.drift[1],
        };
    }
}
