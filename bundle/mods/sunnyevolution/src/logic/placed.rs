//! The placed item (11 "Placed item"): up to four stacks set down on a face of a block, their layout, click boxes,
//! turns and tool mode. The game side (`game/placed.rs`) keeps the real stacks in the same order as `Entry`s.

use super::Dir;

/// Stacks a placed item holds.
pub const MAX_STACKS: usize = 4;
/// A stack centre's offset from the middle for 2..4 stacks, in blocks.
pub const OFFSET: f64 = 3.75 / 16.0;
/// Turn steps (22.5 degrees each).
pub const TURNS: u8 = 16;

/// One stack as the rules see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Item and components (stacks only merge with the same key).
    pub key: String,
    pub count: u32,
    /// The stack's limit.
    pub max: u32,
    /// A block item: shown as a small block.
    pub block: bool,
    /// A tool-like item (a tiered tool or anything with durability).
    pub tool: bool,
    /// 0..15, 22.5 degrees each.
    pub turn: u8,
}

/// The whole block's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// From the placed item toward the block it lies on (Down = on a floor).
    pub support: Dir,
    pub stacks: Vec<Entry>,
    /// Shown 14/16 large (single stack only).
    pub tool_mode: bool,
}

/// Centres (u, v) in blocks from the face's middle for `n` stacks: 1 centred; 2 side by side; 3 = two in the back
/// row and one centred in front; 4 = 2 x 2. Back is -v.
pub fn layout(n: usize) -> Vec<[f64; 2]> {
    let o = OFFSET;
    match n {
        0 => Vec::new(),
        1 => vec![[0.0, 0.0]],
        2 => vec![[-o, 0.0], [o, 0.0]],
        3 => vec![[-o, -o], [o, -o], [0.0, o]],
        _ => vec![[-o, -o], [o, -o], [-o, o], [o, o]],
    }
}

/// A point on the face's plane (u, v) at height h above the face, in block coordinates.
pub fn to_block(support: Dir, u: f64, v: f64, h: f64) -> [f64; 3] {
    match support {
        Dir::Down => [0.5 + u, h, 0.5 + v],
        Dir::Up => [0.5 + u, 1.0 - h, 0.5 - v],
        Dir::North => [0.5 - u, 0.5 - v, h],
        Dir::South => [0.5 + u, 0.5 - v, 1.0 - h],
        Dir::West => [h, 0.5 - v, 0.5 + u],
        Dir::East => [1.0 - h, 0.5 - v, 0.5 - u],
    }
}

/// The inverse of `to_block`: (u, v, h) of a block-space point.
pub fn to_face(support: Dir, p: [f64; 3]) -> [f64; 3] {
    match support {
        Dir::Down => [p[0] - 0.5, p[2] - 0.5, p[1]],
        Dir::Up => [p[0] - 0.5, 0.5 - p[2], 1.0 - p[1]],
        Dir::North => [0.5 - p[0], 0.5 - p[1], p[2]],
        Dir::South => [p[0] - 0.5, 0.5 - p[1], 1.0 - p[2]],
        Dir::West => [p[2] - 0.5, 0.5 - p[1], p[0]],
        Dir::East => [0.5 - p[2], 0.5 - p[1], 1.0 - p[0]],
    }
}

/// A face-space box (u0, v0, h0, u1, v1, h1) as a block-space box.
fn face_box(support: Dir, b: [f64; 6]) -> [f64; 6] {
    let a = to_block(support, b[0], b[1], b[2]);
    let c = to_block(support, b[3], b[4], b[5]);
    [a[0].min(c[0]), a[1].min(c[1]), a[2].min(c[2]), a[0].max(c[0]), a[1].max(c[1]), a[2].max(c[2])]
}

impl Placed {
    pub fn new(support: Dir, first: Entry) -> Placed {
        let tool_mode = first.tool && !first.block;
        Placed { support, stacks: vec![first], tool_mode }
    }

    /// Whether the whole stack fits: it merges into stacks of the same item first, the rest becomes a new stack
    /// while there are fewer than 4.
    pub fn fits(&self, e: &Entry) -> bool {
        let room: u32 = self.stacks.iter().filter(|s| s.key == e.key).map(|s| s.max.saturating_sub(s.count)).sum();
        room >= e.count || self.stacks.len() < MAX_STACKS
    }

    /// Add the whole stack (false, unchanged, when it doesn't fit).
    pub fn add(&mut self, mut e: Entry) -> bool {
        if !self.fits(&e) {
            return false;
        }
        for s in self.stacks.iter_mut().filter(|s| s.key == e.key) {
            let n = s.max.saturating_sub(s.count).min(e.count);
            s.count += n;
            e.count -= n;
        }
        if e.count > 0 {
            e.turn = 0;
            self.stacks.push(e);
        }
        if self.stacks.len() > 1 {
            self.tool_mode = false;
        }
        true
    }

    /// Remove stack `i` (the block goes when it was the last).
    pub fn take(&mut self, i: usize) -> Option<Entry> {
        (i < self.stacks.len()).then(|| self.stacks.remove(i))
    }

    /// Turn stack `i` by `steps` of 22.5 degrees.
    pub fn turn(&mut self, i: usize, steps: i32) {
        if let Some(s) = self.stacks.get_mut(i) {
            s.turn = (i32::from(s.turn) + steps).rem_euclid(i32::from(TURNS)) as u8;
        }
    }

    /// Tool mode toggles only with a single stack (`non_block_only`: the sneak + left-click rule).
    pub fn toggle_tool_mode(&mut self, non_block_only: bool) -> bool {
        if self.stacks.len() != 1 || (non_block_only && self.stacks[0].block) {
            return false;
        }
        self.tool_mode = !self.tool_mode;
        true
    }

    /// Each stack's face-space box: item 7/16 square, 7.5/256 thick; block 6/16 cube; tool mode 14/16 square,
    /// 14.5/256 thick.
    fn face_boxes(&self) -> Vec<[f64; 6]> {
        let centres = layout(self.stacks.len());
        self.stacks.iter().zip(centres).map(|(s, [u, v])| {
            let (half, h) = if self.tool_mode && self.stacks.len() == 1 && !s.block {
                (7.0 / 16.0, 14.5 / 256.0)
            } else if s.block {
                (3.0 / 16.0, 6.0 / 16.0)
            } else {
                (3.5 / 16.0, 7.5 / 256.0)
            };
            [u - half, v - half, 0.0, u + half, v + half, h]
        }).collect()
    }

    /// The click boxes in block space: one per stack, then the base plate (0.1/16 thick, covering every stack plus
    /// 0.25/16).
    pub fn boxes(&self) -> (Vec<[f64; 6]>, [f64; 6]) {
        let fb = self.face_boxes();
        let m = 0.25 / 16.0;
        let (mut u0, mut v0, mut u1, mut v1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for b in &fb {
            u0 = u0.min(b[0]);
            v0 = v0.min(b[1]);
            u1 = u1.max(b[3]);
            v1 = v1.max(b[4]);
        }
        if fb.is_empty() {
            (u0, v0, u1, v1) = (-0.1, -0.1, 0.1, 0.1);
        }
        let plate = face_box(self.support, [u0 - m, v0 - m, 0.0, u1 + m, v1 + m, 0.1 / 16.0]);
        (fb.iter().map(|b| face_box(self.support, *b)).collect(), plate)
    }

    /// The collision box: one box around every stack.
    pub fn collision(&self) -> [f64; 6] {
        let (boxes, plate) = self.boxes();
        boxes.iter().fold(plate, |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])])
    }

    /// Which stack a hit point (block space) is on; None = the base plate (or nothing).
    pub fn stack_at(&self, p: [f64; 3]) -> Option<usize> {
        let e = 1e-3;
        self.boxes().0.iter().position(|b| (0..3).all(|k| p[k] >= b[k] - e && p[k] <= b[k + 3] + e))
    }

    /// The stack a ray (block space, from `from` along `dir`) meets first.
    pub fn stack_on_ray(&self, from: [f64; 3], dir: [f64; 3]) -> Option<usize> {
        let mut best: Option<(f64, usize)> = None;
        for (i, b) in self.boxes().0.iter().enumerate() {
            let (mut t0, mut t1) = (0.0f64, f64::MAX);
            let mut hit = true;
            for k in 0..3 {
                if dir[k].abs() < 1e-12 {
                    if from[k] < b[k] || from[k] > b[k + 3] {
                        hit = false;
                        break;
                    }
                    continue;
                }
                let (a, c) = ((b[k] - from[k]) / dir[k], (b[k + 3] - from[k]) / dir[k]);
                t0 = t0.max(a.min(c));
                t1 = t1.min(a.max(c));
            }
            if hit && t0 <= t1 && best.is_none_or(|(t, _)| t0 < t) {
                best = Some((t0, i));
            }
        }
        best.map(|(_, i)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(key: &str, count: u32, max: u32) -> Entry {
        Entry { key: key.into(), count, max, block: false, tool: false, turn: 0 }
    }

    #[test]
    fn layouts() {
        assert_eq!(layout(1), vec![[0.0, 0.0]]);
        assert_eq!(layout(2).len(), 2);
        let three = layout(3);
        assert_eq!(three[2], [0.0, OFFSET]);
        assert!(three[0][1] < 0.0 && three[1][1] < 0.0);
        assert_eq!(layout(4).len(), 4);
    }

    #[test]
    fn whole_stacks_merge_or_fit() {
        let mut p = Placed::new(Dir::Down, e("a", 60, 64));
        assert!(p.add(e("a", 10, 64)));
        assert_eq!(p.stacks.len(), 2);
        assert_eq!((p.stacks[0].count, p.stacks[1].count), (64, 6));
        assert!(p.add(e("b", 64, 64)));
        assert!(p.add(e("c", 1, 64)));
        assert!(!p.add(e("d", 1, 64)));
        assert!(p.add(e("a", 58, 64)));
        assert!(!p.add(e("a", 1, 64)));
        assert_eq!(p.stacks.len(), 4);
    }

    #[test]
    fn tool_mode_rules() {
        let mut p = Placed::new(Dir::Down, Entry { tool: true, ..e("pick", 1, 1) });
        assert!(p.tool_mode);
        assert!(p.toggle_tool_mode(true));
        assert!(!p.tool_mode);
        assert!(p.add(e("x", 1, 64)));
        assert!(!p.toggle_tool_mode(false));
        let mut b = Placed::new(Dir::Down, Entry { block: true, ..e("stone", 1, 64) });
        assert!(!b.toggle_tool_mode(true));
        assert!(b.toggle_tool_mode(false));
    }

    #[test]
    fn turns_wrap() {
        let mut p = Placed::new(Dir::Down, e("a", 1, 64));
        p.turn(0, -1);
        assert_eq!(p.stacks[0].turn, 15);
        p.turn(0, 2);
        assert_eq!(p.stacks[0].turn, 1);
    }

    #[test]
    fn frames_round_trip() {
        for d in Dir::ALL {
            let b = to_block(d, 0.2, -0.1, 0.05);
            let f = to_face(d, b);
            assert!((f[0] - 0.2).abs() < 1e-12 && (f[1] + 0.1).abs() < 1e-12 && (f[2] - 0.05).abs() < 1e-12, "{d:?}");
        }
    }

    #[test]
    fn boxes_and_hits() {
        let mut p = Placed::new(Dir::Down, e("a", 1, 64));
        p.add(e("b", 1, 64));
        let (boxes, plate) = p.boxes();
        assert_eq!(boxes.len(), 2);
        assert!(plate[4] - plate[1] < 0.01 && plate[0] < boxes[0][0]);
        let left = [0.5 - OFFSET, 0.01, 0.5];
        assert_eq!(p.stack_at(left), Some(0));
        assert_eq!(p.stack_at([0.5 + OFFSET, 0.01, 0.5]), Some(1));
        assert_eq!(p.stack_at([0.5, 0.003, 0.05]), None);
        assert_eq!(p.stack_on_ray([0.5 + OFFSET, 1.0, 0.5], [0.0, -1.0, 0.0]), Some(1));
        // On a wall the boxes stand against the wall face.
        let w = Placed::new(Dir::North, e("a", 1, 64));
        let (wb, _) = w.boxes();
        assert!(wb[0][2] == 0.0 && wb[0][5] < 0.05);
    }
}
