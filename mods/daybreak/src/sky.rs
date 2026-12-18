//! The menu's header: a small sky showing the world's real time of day.
use crate::motion::lerp;
use crate::paint::{NIGHT, Painter, SLATE, SNOW, luma, mix};

const KEYS: [(f32, u32, u32); 8] = [
    (0., 0x7B94D6, 0xFFC187),
    (1800., 0x78A8F2, 0xC3DCFF),
    (10500., 0x78A8F2, 0xC3DCFF),
    (12600., 0x4C4F8F, 0xFF8C50),
    (14000., 0x0E0F20, 0x232749),
    (21800., 0x0E0F20, 0x232749),
    (23000., 0x3A4684, 0xF59048),
    (24000., 0x7B94D6, 0xFFC187),
];
/// The sky's colour at the top and at the horizon.
pub fn colours(time: f32) -> (u32, u32) {
    let time = time.rem_euclid(24000.);
    let i = KEYS.iter().rposition(|k| k.0 <= time).unwrap_or(0).min(KEYS.len() - 2);
    let (a, b) = (KEYS[i], KEYS[i + 1]);
    let t = (time - a.0) / (b.0 - a.0);
    (mix(a.1, b.1, t), mix(a.2, b.2, t))
}
/// A text colour that reads on the sky, and whether it wants a shadow.
pub fn ink(time: f32) -> (u32, bool) {
    let (a, b) = colours(time);
    if luma(mix(a, b, 0.3)) > 0.66 { (0x2B2338, false) } else { (SNOW, true) }
}
pub fn greeting(time: f32) -> &'static str {
    match (time / 1000. + 6.).rem_euclid(24.) {
        h if !(4. ..18.).contains(&h) => "Good evening",
        h if h < 12. => "Good morning",
        _ => "Good afternoon",
    }
}
fn hill(i: usize, step: f32, at: f32) -> f32 {
    let i = i as f32;
    ((i * step + at).sin() * 1.8 + (i * step * 2.3 + at * 3.).sin() * 1.1).round()
}

pub struct Sky {
    pub w: f32,
    pub h: f32,
    /// Where the ground changes colour below.
    pub split: f32,
    /// 1 while the sun is still down, 0 once it is in its place.
    pub rise: f32,
    /// The stretch of the header the sun crosses in a day.
    pub path: [f32; 2],
    pub time: f32,
}
impl Sky {
    pub fn draw(&self, p: &mut Painter) {
        let &Sky { w, h, split, rise, path, time } = self;
        let (top, low) = colours(time);
        for i in 0..9 {
            let c = mix(top, low, (i as f32 / 8.).powf(1.5));
            let (a, b) = (h * i as f32 / 9., h * (i + 1) as f32 / 9.);
            if i == 0 {
                p.fill(1., 0., w - 2., 1., c, 1.);
                p.fill(0., 1., w, b - 1., c, 1.);
            } else {
                p.fill(0., a, w, b - a, c, 1.);
            }
        }
        let night = (1. - luma(low) * 2.4).clamp(0., 1.);
        for i in (0..46).filter(|_| night > 0.) {
            let f = i as f32;
            p.fill(3. + (f * 73.7 + f * f * 3.1) % (w - 6.), 2. + (f * 31.3) % (h - 14.), 1., 1., 0xDDE3FF, night * (0.35 + (i % 4) as f32 * 0.18));
        }
        p.clip(0., 0., w, h, |p| {
            let at = |v: f32| (path[0] + (path[1] - path[0]) * v, h - 13. - (v * std::f32::consts::PI).sin() * (h - 22.) + rise * 22.);
            let (sun, moon) = ((time + 1000.).rem_euclid(24000.) / 14000., (time + 11000.).rem_euclid(24000.) / 10000.);
            if sun <= 1. {
                let (x, y) = at(sun);
                p.fill(x - 5., y - 5., 10., 10., 0xFFE3A0, 1.);
                p.fill(x - 4., y - 4., 8., 8., 0xFFF8E2, 1.);
            }
            if moon <= 1. {
                let (x, y) = at(moon);
                p.fill(x - 4., y - 4., 8., 8., 0xC6CFE6, 1.);
                p.fill(x - 2., y - 2., 2., 2., 0xA3AECC, 1.);
                p.fill(x + 1., y + 1., 2., 1., 0xA3AECC, 1.);
            }
            let far = mix(low, NIGHT, 0.62);
            for i in 0..(w / 5.).ceil() as usize {
                let (x, q) = (i as f32 * 5., 7. + hill(i, 0.42, 1.3));
                p.fill(x, h - q, 5_f32.min(w - x), q, far, 1.);
            }
            for i in 0..(w / 7.).ceil() as usize {
                let (x, q) = (i as f32 * 7., (3. + hill(i, 0.36, 4.2)).max(1.));
                let end = (x + 7.).min(w);
                p.fill(x, h - q, end.min(split) - x, q, NIGHT, 1.);
                let from = x.max(split);
                p.fill(from, h - q, end - from, q, SLATE, 1.);
            }
        });
    }
}

/// The switch is a small window on a horizon: when it is on, the sun is up.
/// `t` is how far the sun has risen and may overshoot, `hover` and `press` are 0 to 1.
pub fn switch(p: &mut Painter, x: f32, y: f32, on: bool, t: f32, hover: f32, press: f32) {
    use crate::paint::{DUSK, LINE};
    let (w, h, k) = (20., 11., t.clamp(0., 1.));
    p.shift(x, y + press);
    p.plate(0., 0., w, h, mix(mix(DUSK, LINE, hover), mix(0x6A5568, 0x8C7384, hover), k), 1.);
    p.clip(1., 1., w - 2., h - 2., |p| {
        p.fill(0., 0., w, 4., mix(0x17161D, 0x655F94, k), 1.);
        p.fill(0., 4., w, 2., mix(0x1B1A22, 0xC98066, k), 1.);
        p.fill(0., 6., w, 5., mix(0x201E28, 0xF5AE62, k), 1.);
        // Off, it peeks over the horizon when you point at it.
        let peek = hover * if on { -0.8 } else { 1.6 };
        p.fill(w / 2. - 2.5 + (t - 0.5) * 5., lerp(h - 4., 2.6, t) - peek, 5., 5., mix(0x7B7588, 0xFFF6DC, k), 1.);
        p.fill(0., h - 3., w, 3., mix(0x413D4E, 0x3B2A33, k), 1.);
    });
    p.pop();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_sky_never_jumps() {
        let mut last = colours(0.);
        for t in 0..2400 {
            let now = colours(t as f32 * 10.);
            assert!((luma(now.0) - luma(last.0)).abs() < 0.03 && (luma(now.1) - luma(last.1)).abs() < 0.03, "at {t}");
            last = now;
        }
        assert_eq!(colours(24000. * 9. + 500.), colours(500.));
    }
    #[test]
    fn greetings_follow_the_world() {
        assert_eq!(greeting(0.), "Good morning");
        assert_eq!(greeting(7000.), "Good afternoon");
        assert_eq!(greeting(15000.), "Good evening");
        assert_eq!(greeting(20000.), "Good evening");
        assert_eq!(greeting(23150.), "Good morning");
    }
}