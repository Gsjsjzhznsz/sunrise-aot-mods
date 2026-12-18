//! Chunk borders on the ground around the player. No game calls.
use mod_api::{WorldDepth, WorldLine};

/// The lines of every chunk edge within `far` chunks of `pos`.
pub fn lines(pos: [i32; 3], far: i32) -> Vec<WorldLine> {
    let r = i64::from(far.clamp(1, 8));
    let (cx, cz) = (i64::from(pos[0].div_euclid(16)), i64::from(pos[2].div_euclid(16)));
    let y = f64::from(pos[1]) + 0.02;
    let (x0, x1) = ((cx - r) * 16, (cx + r + 1) * 16);
    let (z0, z1) = ((cz - r) * 16, (cz + r + 1) * 16);
    let mut out = Vec::with_capacity((2 * (2 * r + 2)) as usize);
    for k in (cx - r)..=(cx + r + 1) {
        let x = (k * 16) as f64;
        out.push(WorldLine::new([x, y, z0 as f64], [x, y, z1 as f64], 0xCCFF_B445, 1.5, WorldDepth::Tested));
    }
    for k in (cz - r)..=(cz + r + 1) {
        let z = (k * 16) as f64;
        out.push(WorldLine::new([x0 as f64, y, z], [x1 as f64, y, z], 0xCCFF_B445, 1.5, WorldDepth::Tested));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn coord(v: f64) -> i64 {
        v.round() as i64
    }
    #[test]
    fn borders_draw_every_chunk_edge_around_the_player() {
        let ls = lines([5, 64, 7], 2);
        assert_eq!(ls.len(), 12);
        for l in &ls {
            assert!(l.from.iter().chain(&l.to).all(|v| v.is_finite()));
            assert!((l.from[1] - 64.02).abs() < 1e-9 && l.to[1] == l.from[1]);
            assert_eq!(l.color, 0xCCFF_B445);
            assert_eq!(l.width, 1.5);
            assert_eq!(l.depth, WorldDepth::Tested);
        }
        // Player at chunk 0,0: edges from -32 to 48 along both axes.
        for l in &ls[..6] {
            assert_eq!(coord(l.from[0]), coord(l.to[0]));
            assert_eq!(coord(l.from[0]) % 16, 0);
            assert!((coord(l.from[2]), coord(l.to[2])) == (-32, 48));
        }
        for l in &ls[6..] {
            assert_eq!(coord(l.from[2]), coord(l.to[2]));
            assert_eq!(coord(l.from[2]) % 16, 0);
            assert!((coord(l.from[0]), coord(l.to[0])) == (-32, 48));
        }
    }
    #[test]
    fn negative_positions_and_far_are_handled() {
        let ls = lines([-1, 70, -17], 1);
        // Chunk -1,-2: edges at -32,-16,0 on x and -48,-32,-16 on z.
        let xs: Vec<i64> = ls[..4].iter().map(|l| coord(l.from[0])).collect();
        assert_eq!(xs, [-32, -16, 0, 16]);
        let zs: Vec<i64> = ls[4..].iter().map(|l| coord(l.from[2])).collect();
        assert_eq!(zs, [-48, -32, -16, 0]);
        assert_eq!(lines([0, 0, 0], 0).len(), lines([0, 0, 0], 1).len());
        assert_eq!(lines([0, 0, 0], 99).len(), lines([0, 0, 0], 8).len());
        assert_eq!(lines([0, 0, 0], 8).len(), 36);
    }
}
