//! Where monsters can appear, and how the marks on those spots come and go. No game calls.
use crate::motion::out_cubic;
use crate::paint::EMBER;
use std::collections::HashMap;

/// How far above and below the player to look.
pub const DOWN: i32 = 10;
pub const UP: i32 = 6;
/// Columns looked at in one tick. A whole circle of 16 blocks takes less than half a second.
const PACE: usize = 100;
const NIGHT_ONLY: u32 = 0x86BDF5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dark {
    Always,
    /// The sky lights it by day.
    Night,
}
/// Whether a spot with this much light from blocks and from the sky is dark enough for monsters.
pub fn dark(block: i32, sky: i32, dimension: &str) -> Option<Dark> {
    let limit = if dimension == "minecraft:the_nether" { 7 } else { 0 };
    (block <= limit).then_some(if sky > 7 { Dark::Night } else { Dark::Always })
}

struct Mark {
    kind: Dark,
    /// How far it has grown.
    v: f32,
    stays: bool,
}
/// One flat shape on the ground.
#[derive(Debug, PartialEq)]
pub struct Patch {
    pub corners: [[f64; 3]; 4],
    pub color: u32,
    pub alpha: f32,
}
#[derive(Default)]
pub struct Marks {
    all: HashMap<[i32; 3], Mark>,
    /// Columns around the player, nearest first.
    ring: Vec<[i32; 2]>,
    radius: i32,
    next: usize,
}
impl Marks {
    /// The columns to look at in this tick.
    pub fn columns(&mut self, [x, _, z]: [i32; 3], radius: i32) -> Vec<[i32; 2]> {
        if self.radius != radius {
            let r = radius;
            self.ring = (-r..=r).flat_map(|a| (-r..=r).map(move |b| [a, b])).filter(|[a, b]| a * a + b * b <= r * r).collect();
            self.ring.sort_by_key(|[a, b]| a * a + b * b);
            (self.radius, self.next) = (r, 0);
        }
        let out = self.ring.iter().skip(self.next).take(PACE).map(|[a, b]| [x + a, z + b]).collect();
        self.next = if self.next + PACE >= self.ring.len() { 0 } else { self.next + PACE };
        out
    }
    /// What is dark in one column between two heights.
    pub fn column(&mut self, [x, z]: [i32; 2], heights: [i32; 2], found: &[(i32, Dark)]) {
        for y in heights[0]..=heights[1] {
            let here = found.iter().find(|f| f.0 == y);
            match (self.all.get_mut(&[x, y, z]), here) {
                (Some(m), Some((_, kind))) => (m.kind, m.stays) = (*kind, true),
                (Some(m), None) => m.stays = false,
                (None, Some((_, kind))) => _ = self.all.insert([x, y, z], Mark { kind: *kind, v: 0., stays: true }),
                (None, None) => {}
            }
        }
    }
    /// Grows and shrinks the marks. With `on` false they all go.
    pub fn step(&mut self, dt: f32, pos: [i32; 3], on: bool, reduced: bool) {
        let far = (self.radius + 2).pow(2);
        self.all.retain(|at, m| {
            let [a, b] = [at[0] - pos[0], at[2] - pos[2]];
            let near = a * a + b * b <= far && (-DOWN - 2..=UP + 2).contains(&(at[1] - pos[1]));
            let stays = on && m.stays && near;
            m.v = if reduced { f32::from(u8::from(stays)) } else { (m.v + if stays { dt / 0.28 } else { -dt / 0.2 }).clamp(0., 1.) };
            stays || m.v > 0.
        });
    }
    pub fn clear(&mut self) {
        self.all.clear();
        self.next = 0;
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    /// A diamond on every mark, with a lighter heart close by.
    pub fn patches(&self, eye: [f64; 3], night: bool) -> Vec<Patch> {
        let mut out = Vec::with_capacity(self.all.len());
        for (at, m) in &self.all {
            if m.kind == Dark::Night && !night {
                continue;
            }
            let [x, y, z] = [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5];
            let d = (x - eye[0]).hypot(z - eye[2]);
            // Fades out toward the edge, so the circle has no hard rim.
            let a = ((f64::from(self.radius) + 0.5 - d) / 3.).clamp(0., 1.) as f32;
            if a <= 0. {
                continue;
            }
            // Grows a little too far and settles.
            let t = out_cubic(m.v);
            let size = f64::from(t * (1. + 0.35 * (1. - t) * m.v * 4.)) * 0.26;
            let mut diamond = |s: f64, up: f64, color: u32, alpha: f32| {
                let y = y + up;
                out.push(Patch { corners: [[x, y, z - s], [x - s, y, z], [x, y, z + s], [x + s, y, z]], color, alpha: alpha * a });
            };
            let color = if m.kind == Dark::Always { EMBER } else { NIGHT_ONLY };
            diamond(size, 0.015, color, 0.78);
            if d < 10. {
                diamond(size * 0.45, 0.02, 0xFF_FFFF, 0.35);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HERE: [i32; 3] = [0, 64, 0];
    #[test]
    fn light_decides_where_monsters_appear() {
        let over = "minecraft:overworld";
        assert_eq!(dark(0, 0, over), Some(Dark::Always));
        assert_eq!(dark(0, 7, over), Some(Dark::Always));
        assert_eq!(dark(0, 15, over), Some(Dark::Night));
        assert_eq!(dark(1, 0, over), None, "one torch is enough");
        assert_eq!(dark(7, 0, "minecraft:the_nether"), Some(Dark::Always));
        assert_eq!(dark(8, 0, "minecraft:the_nether"), None);
    }
    #[test]
    fn every_column_gets_its_turn() {
        let mut m = Marks::default();
        let mut seen = std::collections::HashSet::new();
        assert_eq!(m.columns(HERE, 16)[0], [0, 0], "nearest first");
        (0..9).for_each(|_| seen.extend(m.columns(HERE, 16)));
        assert!(seen.contains(&[16, 0]) && seen.contains(&[0, 0]) && !seen.contains(&[16, 16]));
    }
    #[test]
    fn a_torch_makes_marks_shrink_away() {
        let mut m = Marks::default();
        m.columns(HERE, 16);
        m.column([3, 0], [54, 70], &[(64, Dark::Always)]);
        m.step(0.1, HERE, true, false);
        let young = m.patches([0.5, 65.6, 0.5], true)[0].corners[3][0];
        m.step(0.5, HERE, true, false);
        let grown = m.patches([0.5, 65.6, 0.5], true)[0].corners[3][0];
        assert!(grown > young && grown < 4.);
        m.column([3, 0], [54, 70], &[]);
        m.step(0.1, HERE, true, false);
        assert!(!m.is_empty(), "not at once");
        m.step(0.2, HERE, true, false);
        assert!(m.is_empty());
    }
    #[test]
    fn walking_away_or_switching_off_removes_them() {
        for (pos, on) in [([40, 64, 0], true), ([0, 90, 0], true), (HERE, false)] {
            let mut m = Marks::default();
            m.columns(HERE, 16);
            m.column([0, 0], [54, 70], &[(64, Dark::Night)]);
            m.step(1., HERE, true, false);
            assert_eq!(m.patches([0.5, 65.6, 0.5], false).len(), 0, "night spots can be left out");
            m.step(1., pos, on, false);
            assert!(m.is_empty());
        }
    }
}