//! Vault pylons (03 "Pylons"): the glass search, the vault search region, output to neighbours across the
//! 32-bit edge, the beam colour.

use super::energy::{EDGE_MAX, EDGE_REPEATS};
use super::{Dir, Pos};

/// The glass search order: down, up, north, south, west, east.
pub const GLASS_ORDER: [Dir; 6] = Dir::ALL;

/// The region scanned for active vaults: a cube of radius 18 centred 18 blocks in front of the glass direction.
pub fn search_region(pylon: Pos, glass_dir: Dir) -> (Pos, Pos) {
    let c = pylon + glass_dir.offset() * 18;
    (c - Pos::new(18, 18, 18), c + Pos::new(18, 18, 18))
}

pub fn in_region(p: Pos, region: (Pos, Pos)) -> bool {
    let (a, b) = region;
    (a.x..=b.x).contains(&p.x) && (a.y..=b.y).contains(&p.y) && (a.z..=b.z).contains(&p.z)
}

/// The beam colour for the glass's dye colour (None = uncoloured glass: cyan (0, 200, 255)).
pub fn beam_colour(dye: Option<&str>) -> u32 {
    let Some(d) = dye else { return 0x00C8FF };
    match d {
        "white" => 0xF9FFFE,
        "orange" => 0xF9801D,
        "magenta" => 0xC74EBD,
        "light_blue" => 0x3AB3DA,
        "yellow" => 0xFED83D,
        "lime" => 0x80C71F,
        "pink" => 0xF38BAA,
        "gray" => 0x474F52,
        "light_gray" => 0x9D9D97,
        "cyan" => 0x169C9C,
        "purple" => 0x8932B8,
        "blue" => 0x3C44AA,
        "brown" => 0x835432,
        "green" => 0x5E7C16,
        "red" => 0xB02E26,
        "black" => 0x1D1D21,
        _ => 0x00C8FF,
    }
}

/// Push energy into one neighbour across the 32-bit edge: offer up to `available`, at most 2^31-1 per call,
/// repeating while the neighbour keeps taking full calls (at most 64 calls). `offer(n)` returns what it took.
/// Returns the total taken.
pub fn push_edge(available: i64, mut offer: impl FnMut(i32) -> i32) -> i64 {
    let mut left = available.max(0);
    let mut total = 0i64;
    for _ in 0..EDGE_REPEATS {
        if left <= 0 {
            break;
        }
        let call = left.min(EDGE_MAX) as i32;
        let took = offer(call).clamp(0, call) as i64;
        total += took;
        left -= took;
        if took < call as i64 {
            break;
        }
    }
    total
}

/// The transfer particle rate value r (0..20, 14-visuals "Vault pylon"): energy moved this tick / 500, at least 1
/// while anything moves; it decays by 2 per tick when nothing moves.
pub fn transfer_rate(prev: i32, moved: i64) -> i32 {
    if moved > 0 {
        (moved / 500).clamp(1, 20) as i32
    } else {
        (prev - 2).max(0)
    }
}

/// Transfer particles to spawn this tick for rate `r`, `u` uniform in [0, 1): above 10, 1 + r / 10; otherwise one
/// with chance 1 / (10 - r) (none at 0).
pub fn transfer_particles(r: i32, u: f64) -> u32 {
    if r > 10 {
        1 + r as u32 / 10
    } else if r <= 0 {
        0
    } else if r == 10 || u < 1.0 / (10 - r) as f64 {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-VLT-7: a battery accepting 1,000 E/t takes exactly 1,000.
    #[test]
    fn t_vlt_7_output_limited_by_acceptor() {
        let taken = push_edge(45_500_000, |n| n.min(1000));
        assert_eq!(taken, 1000);
    }

    /// T-VLT-19: a 32-bit acceptor never sees a call above 2^31 - 1; the total stays exact.
    #[test]
    fn t_vlt_19_calls_clamped() {
        let mut biggest = 0;
        let taken = push_edge(2_140_000_000_000, |n| {
            biggest = biggest.max(n);
            n
        });
        assert_eq!(biggest, i32::MAX);
        assert_eq!(taken, i32::MAX as i64 * 64);
    }

    #[test]
    fn transfer_rate_and_count() {
        assert_eq!(transfer_rate(0, 1), 1);
        assert_eq!(transfer_rate(0, 5_000), 10);
        assert_eq!(transfer_rate(3, 1_000_000), 20);
        assert_eq!(transfer_rate(5, 0), 3);
        assert_eq!(transfer_rate(1, 0), 0);
        assert_eq!(transfer_particles(0, 0.0), 0);
        assert_eq!(transfer_particles(20, 0.99), 3);
        assert_eq!(transfer_particles(11, 0.99), 2);
        assert_eq!(transfer_particles(9, 0.5), 1);
        assert_eq!(transfer_particles(1, 0.5), 0);
        assert_eq!(transfer_particles(1, 0.05), 1);
    }

    #[test]
    fn region_and_colour() {
        let r = search_region(Pos::new(0, 64, 0), Dir::East);
        assert!(in_region(Pos::new(36, 64, 18), r));
        assert!(!in_region(Pos::new(37, 64, 0), r));
        assert!(in_region(Pos::new(0, 82, 0), r));
        assert_eq!(beam_colour(None), 0x00C8FF);
        assert_eq!(beam_colour(Some("red")), 0xB02E26);
    }
}
