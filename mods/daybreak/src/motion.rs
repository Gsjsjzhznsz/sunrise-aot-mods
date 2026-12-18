//! Springs for things that move, eases for things that tint. No game calls.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub type Id = u64;

pub const fn id(name: &str) -> Id {
    let bytes = name.as_bytes();
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut i = 0;
    while i < bytes.len() {
        hash = (hash ^ bytes[i] as u64).wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}
/// The `n`th thing of the kind `of`.
pub const fn nth(of: Id, n: usize) -> Id {
    (of ^ (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0x0100_0000_01b3)
}

/// Ids are hashes already.
#[derive(Default)]
pub struct Same(u64);
impl Hasher for Same {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*b);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

#[derive(Clone, Copy)]
struct Value {
    x: f32,
    v: f32,
    seen: u32,
}

#[derive(Default)]
pub struct Motion {
    values: HashMap<Id, Value, BuildHasherDefault<Same>>,
    pub dt: f32,
    pub now: f32,
    pub reduced: bool,
    frame: u32,
}

impl Motion {
    pub fn begin(&mut self, dt: f32) {
        self.dt = dt.clamp(0., 0.05);
        // Wraps after an hour, long before f32 gets coarse; only blinking reads it.
        self.now = (self.now + self.dt) % 3600.;
        self.frame = self.frame.wrapping_add(1);
        if self.values.len() > 1024 {
            let frame = self.frame;
            self.values.retain(|_, v| frame.wrapping_sub(v.seen) < 120);
        }
    }
    fn value(&mut self, id: Id, start: f32) -> &mut Value {
        let frame = self.frame;
        let v = self.values.entry(id).or_insert(Value { x: start, v: 0., seen: frame });
        // Something that was off screen starts over instead of finishing an old movement.
        if frame.wrapping_sub(v.seen) > 2 {
            *v = Value { x: start, v: 0., seen: frame };
        }
        v.seen = frame;
        v
    }
    /// Moves towards `to` at `hz`, overshooting more the lower `damping` is below 1.
    pub fn spring(&mut self, id: Id, to: f32, hz: f32, damping: f32) -> f32 {
        self.spring_from(id, to, hz, damping, to)
    }
    pub fn spring_from(&mut self, id: Id, to: f32, hz: f32, damping: f32, start: f32) -> f32 {
        let (dt, reduced) = (self.dt, self.reduced);
        let s = self.value(id, start);
        if reduced {
            (s.x, s.v) = (to, 0.);
            return to;
        }
        let w = std::f32::consts::TAU * hz;
        let steps = (dt / 0.004).ceil().max(1.);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            s.v += (w * w * (to - s.x) - 2. * damping * w * s.v) * h;
            s.x += s.v * h;
        }
        if (to - s.x).abs() < 0.0008 && s.v.abs() < 0.01 {
            (s.x, s.v) = (to, 0.);
        }
        s.x
    }
    pub fn ease(&mut self, id: Id, to: f32, rate: f32) -> f32 {
        let dt = self.dt;
        let s = self.value(id, to);
        s.x += (to - s.x) * (1. - (-rate * dt).exp());
        if (to - s.x).abs() < 0.004 {
            s.x = to;
        }
        s.x
    }
    /// Puts a value at `x` at once, still, as if it had always been there.
    pub fn jump(&mut self, id: Id, x: f32) {
        let frame = self.frame;
        let v = self.value(id, x);
        (v.x, v.v, v.seen) = (x, 0., frame);
    }
    pub fn kick(&mut self, id: Id, speed: f32) {
        if !self.reduced && let Some(s) = self.values.get_mut(&id) {
            s.v += speed;
        }
    }
    pub fn peek(&self, id: Id) -> Option<f32> {
        self.values.get(&id).map(|v| v.x)
    }
}

pub fn out_cubic(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Motion, secs: f32, mut f: impl FnMut(&mut Motion) -> f32) -> f32 {
        let mut x = 0.;
        for _ in 0..(secs / 0.008) as u32 {
            m.begin(0.008);
            x = f(m);
        }
        x
    }
    #[test]
    fn a_spring_overshoots_then_settles() {
        let mut m = Motion::default();
        let mut top = 0_f32;
        let end = run(&mut m, 2., |m| {
            let x = m.spring_from(id("a"), 1., 5., 0.5, 0.);
            top = top.max(x);
            x
        });
        assert!(top > 1.05 && top < 1.4, "overshoot {top}");
        assert_eq!(end, 1.);
    }
    #[test]
    fn slow_frames_stay_stable() {
        let mut m = Motion::default();
        for _ in 0..200 {
            m.begin(0.5);
            let x = m.spring_from(id("a"), 1., 15., 0.4, 0.);
            assert!(x.is_finite() && x.abs() < 3.);
        }
    }
    #[test]
    fn reduced_motion_jumps() {
        let mut m = Motion { reduced: true, ..Motion::default() };
        m.begin(0.01);
        assert_eq!(m.spring_from(id("a"), 1., 5., 0.5, 0.), 1.);
    }
    #[test]
    fn ids_differ() {
        assert_ne!(nth(id("row"), 0), nth(id("row"), 1));
        assert_ne!(nth(id("row"), 0), nth(id("tab"), 0));
    }
}