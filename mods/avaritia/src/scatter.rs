//! The break-block scatter shared by `BlockNeutronCollector.breakBlock`, `BlockCompressor.breakBlock` and
//! `BlockDireCrafting.breakBlock` (the same loop in each, BlockNeutronCollector.java:100-130,
//! BlockCompressor.java:99-135, BlockDireCrafting.java:70-105).
//!
//! Per non-empty slot: a spot in the block (three `nextFloat() * 0.8F + 0.1F`), then entities of `nextInt(21) + 10`
//! items (the last one smaller), each thrown with `nextGaussian() * 0.05F` on x and z and `+ 0.2F` on y. 26.3's
//! `Containers.dropItemStack` splits into 10-30 too, but with triangular motion and a different spot, so these are
//! spawned as positioned items with explicit motion instead. A 10-tick pickup delay, as the 1.7.10 `EntityItem`'s.

use mod_api::*;

/// One entity of a scatter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    pub count: u32,
    pub motion: [f64; 3],
}

/// One slot's scatter: where, and the entities.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Scatter {
    pub pos: [f64; 3],
    pub pieces: Vec<Piece>,
}

/// The draws of the loop for `count` items in the block at `origin`, in Java's order.
pub(crate) fn plan(rng: &mut dyn RandomSource, origin: [i32; 3], count: u32) -> Scatter {
    let spot = |rng: &mut dyn RandomSource| rng.next_float() * 0.8_f32 + 0.1_f32;
    let (f, f1, f2) = (spot(rng), spot(rng), spot(rng));
    // `(float) x + f`: a float sum.
    let pos = [origin[0] as f32 + f, origin[1] as f32 + f1, origin[2] as f32 + f2].map(f64::from);
    let f3 = 0.05_f32;
    let mut left = count;
    let mut pieces = Vec::new();
    while left > 0 {
        let size = ((rng.next_int_bound(21) + 10) as u32).min(left);
        left -= size;
        // `(float) world.rand.nextGaussian() * f3`, drawn x, y, z.
        let x = rng.next_gaussian() as f32 * f3;
        let y = rng.next_gaussian() as f32 * f3 + 0.2_f32;
        let z = rng.next_gaussian() as f32 * f3;
        pieces.push(Piece { count: size, motion: [x, y, z].map(f64::from) });
    }
    Scatter { pos, pieces }
}

/// Scatters `stacks` (empty slots skipped, drawing nothing, as Java's `if (itemstack != null)`) at `pos`. A piece
/// the game refuses is dropped the plain way rather than lost.
pub(crate) fn scatter(
    level: &mut dyn LevelRandomHost,
    effects: &mut dyn BlockRemovalEffects,
    pos: BlockPos,
    stacks: impl IntoIterator<Item = Option<ItemStack>>,
) {
    effects.set_keep_contents(true);
    for stack in stacks.into_iter().flatten() {
        let Some(scatter) = level.with_random(|rng| plan(rng, [pos.x, pos.y, pos.z], stack.count())) else { continue };
        for piece in scatter.pieces {
            let mut part = stack.clone();
            if part.set_count(piece.count).is_err() {
                continue;
            }
            if effects.spawn_item(part.clone(), scatter.pos, Some(piece.motion)).is_err() {
                let _ = effects.drop_slot(Some(part));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_10_to_30_with_the_remainder_last() {
        let mut rng = LegacyRandomSource::new(42);
        for count in [1_u32, 9, 37, 64, 1000] {
            let s = plan(&mut rng, [3, 70, -5], count);
            assert_eq!(s.pieces.iter().map(|p| p.count).sum::<u32>(), count);
            let (last, rest) = s.pieces.split_last().expect("a piece");
            assert!(rest.iter().all(|p| (10..=30).contains(&p.count)), "{rest:?}");
            assert!((1..=30).contains(&last.count));
        }
    }

    #[test]
    fn the_spot_is_inside_the_block_and_the_throw_is_java_s() {
        let mut rng = LegacyRandomSource::new(7);
        for _ in 0..200 {
            let s = plan(&mut rng, [10, 64, 20], 64);
            for (p, o) in s.pos.iter().zip([10.0, 64.0, 20.0]) {
                assert!((o + 0.1 - 1e-6..o + 0.9 + 1e-6).contains(p), "{p}");
            }
            assert!(s.pieces.iter().all(|p| p.motion.iter().all(|m| m.abs() < 0.05 * 6.0 + 0.21)));
        }
    }

    #[test]
    fn the_draws_come_in_java_s_order() {
        // Spot (3 floats), then per piece: the size, then x, y, z gaussians.
        let mut a = LegacyRandomSource::new(99);
        let mut b = LegacyRandomSource::new(99);
        let s = plan(&mut a, [0, 0, 0], 12);
        let f = b.next_float() * 0.8_f32 + 0.1_f32;
        let f1 = b.next_float() * 0.8_f32 + 0.1_f32;
        let f2 = b.next_float() * 0.8_f32 + 0.1_f32;
        assert_eq!(s.pos, [f, f1, f2].map(f64::from));
        let size = ((b.next_int_bound(21) + 10) as u32).min(12);
        let gx = b.next_gaussian() as f32 * 0.05_f32;
        let gy = b.next_gaussian() as f32 * 0.05_f32 + 0.2_f32;
        let gz = b.next_gaussian() as f32 * 0.05_f32;
        assert_eq!(s.pieces[0], Piece { count: size, motion: [gx, gy, gz].map(f64::from) });
    }

    #[test]
    fn an_empty_count_draws_the_spot_and_makes_no_piece() {
        let mut rng = LegacyRandomSource::new(1);
        assert!(plan(&mut rng, [0, 0, 0], 0).pieces.is_empty());
    }
}
