//! The vault build guide's overlays (14-visuals "Build guide"): the white tint over each ghost block (5/15, pulsing to
//! 10/15 and back over 10 ticks every 80 ticks) and the red breathing outline around each wrong block, drawn through
//! walls after the ghosts. The ghost blocks themselves are drawn by the vault's block entity render
//! (`screens::render_vault`), which notes here what to overlay.

use mod_api::*;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_millis(150);
/// Ghosts are 80 % of a block, centred (0.1 margin).
pub(crate) const GHOST_MARGIN: f64 = 0.1;

#[derive(Default)]
struct Guide {
    /// Cells drawn as ghosts (world block positions).
    ghosts: Vec<[i32; 3]>,
    /// Cells holding a wrong block.
    wrong: Vec<[i32; 3]>,
}

#[derive(Default)]
struct Scene {
    guides: HashMap<[i32; 3], (Instant, Guide)>,
    batches: Vec<(RenderLevelStage, PreparedWorldDraw)>,
}

static SCENE: LazyLock<Mutex<Scene>> = LazyLock::new(|| Mutex::new(Scene::default()));

/// Batches waiting for their stage; `draw` skips the scene lock when there are none (perf budget).
static BATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn lock() -> MutexGuard<'static, Scene> {
    SCENE.lock().unwrap_or_else(|e| e.into_inner())
}

/// From the vault render: this frame's ghost and wrong cells of the guide at `vault`.
pub(crate) fn note(vault: [i32; 3], ghosts: Vec<[i32; 3]>, wrong: Vec<[i32; 3]>) {
    lock().guides.insert(vault, (Instant::now(), Guide { ghosts, wrong }));
}

/// The tint strength at animation time `t`: 5/15, rising to 10/15 and back over the first 10 ticks of every 80.
pub(crate) fn tint_strength(t: f64) -> f64 {
    let phase = t.rem_euclid(80.0);
    let pulse = if phase < 10.0 { (PI * phase / 10.0).sin() } else { 0.0 };
    (5.0 + 5.0 * pulse) / 15.0
}

/// The outline's size in blocks at animation time `t`: max(0.1, |sin(t pi / 25)|).
pub(crate) fn outline_size(t: f64) -> f64 {
    (t * PI / 25.0).sin().abs().max(0.1)
}

/// The six faces of a box as quads.
fn box_quads(lo: [f64; 3], hi: [f64; 3], colour: u32, depth: WorldDepth, out: &mut Vec<WorldQuad>) {
    let c = |x: usize, y: usize, z: usize| [if x == 0 { lo[0] } else { hi[0] }, if y == 0 { lo[1] } else { hi[1] }, if z == 0 { lo[2] } else { hi[2] }];
    let faces = [
        [c(0, 1, 0), c(0, 0, 0), c(1, 0, 0), c(1, 1, 0)],
        [c(1, 1, 1), c(1, 0, 1), c(0, 0, 1), c(0, 1, 1)],
        [c(0, 1, 1), c(0, 0, 1), c(0, 0, 0), c(0, 1, 0)],
        [c(1, 1, 0), c(1, 0, 0), c(1, 0, 1), c(1, 1, 1)],
        [c(0, 1, 1), c(0, 1, 0), c(1, 1, 0), c(1, 1, 1)],
        [c(0, 0, 0), c(0, 0, 1), c(1, 0, 1), c(1, 0, 0)],
    ];
    for f in faces {
        out.push(WorldQuad::new(f, colour, depth));
    }
}

/// The 12 edges of a box as lines.
fn box_lines(lo: [f64; 3], hi: [f64; 3], colour: u32, width: f32, out: &mut Vec<WorldLine>) {
    let c = |x: usize, y: usize, z: usize| [if x == 0 { lo[0] } else { hi[0] }, if y == 0 { lo[1] } else { hi[1] }, if z == 0 { lo[2] } else { hi[2] }];
    let edges = [
        ((0, 0, 0), (1, 0, 0)), ((0, 1, 0), (1, 1, 0)), ((0, 0, 1), (1, 0, 1)), ((0, 1, 1), (1, 1, 1)),
        ((0, 0, 0), (0, 1, 0)), ((1, 0, 0), (1, 1, 0)), ((0, 0, 1), (0, 1, 1)), ((1, 0, 1), (1, 1, 1)),
        ((0, 0, 0), (0, 0, 1)), ((1, 0, 0), (1, 0, 1)), ((0, 1, 0), (0, 1, 1)), ((1, 1, 0), (1, 1, 1)),
    ];
    for ((a, b, cc), (d, e, f)) in edges {
        out.push(WorldLine::new(c(a, b, cc), c(d, e, f), colour, width, WorldDepth::ThroughWalls));
    }
}

/// `Hooks::prepare_render_buffers`: the tints and outlines for every guide noted lately.
pub(crate) fn prepare(event: &mut PrepareRenderBuffersEvent<'_>) {
    let t = event.view.animation_time;
    let mut s = lock();
    s.batches.clear();
    BATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
    let now = Instant::now();
    s.guides.retain(|_, (at, _)| now.duration_since(*at) <= FRESH);
    if s.guides.is_empty() {
        return;
    }
    let alpha = (tint_strength(t) * 255.0).round() as u32;
    let white = alpha << 24 | 0xFF_FFFF;
    let half = outline_size(t) / 2.0;
    let mut quads = Vec::new();
    let mut lines = Vec::new();
    for (_, g) in s.guides.values() {
        for p in &g.ghosts {
            // Just outside the ghost (0.8 block) so the tint never fights its faces.
            let m = GHOST_MARGIN - 0.002;
            let lo = [p[0] as f64 + m, p[1] as f64 + m, p[2] as f64 + m];
            let hi = [p[0] as f64 + 1.0 - m, p[1] as f64 + 1.0 - m, p[2] as f64 + 1.0 - m];
            box_quads(lo, hi, white, WorldDepth::Tested, &mut quads);
        }
        for p in &g.wrong {
            let c = [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5];
            box_lines([c[0] - half, c[1] - half, c[2] - half], [c[0] + half, c[1] + half, c[2] + half], 0xFFFF_0000, 4.0, &mut lines);
        }
    }
    let stage = RenderLevelStage::AfterTranslucentBlocks;
    if !quads.is_empty()
        && let Ok(b) = event.context.quads(stage, &quads)
    {
        s.batches.push((stage, b));
    }
    // Pushed after the tints: the outlines draw over the ghosts.
    if !lines.is_empty()
        && let Ok(b) = event.context.lines(stage, &lines)
    {
        s.batches.push((stage, b));
    }
    BATCHED.store(!s.batches.is_empty(), std::sync::atomic::Ordering::Relaxed);
}

/// `Hooks::render_level_stage`: draw what `prepare` made for this stage, in order.
pub(crate) fn draw(event: &mut RenderLevelStageEvent<'_>) {
    if !BATCHED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let stage = event.stage;
    let mine: Vec<PreparedWorldDraw> = {
        let mut s = lock();
        let mut mine = Vec::new();
        s.batches.retain(|(st, b)| {
            if *st == stage {
                mine.push(*b);
                false
            } else {
                true
            }
        });
        if s.batches.is_empty() {
            BATCHED.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        mine
    };
    if mine.is_empty() {
        return;
    }
    if let Some(pass) = event.context.world_pass() {
        for b in mine {
            let _ = pass.draw(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_pulses_every_80_ticks() {
        assert!((tint_strength(0.0) - 5.0 / 15.0).abs() < 1e-9);
        assert!((tint_strength(5.0) - 10.0 / 15.0).abs() < 1e-9);
        assert!((tint_strength(30.0) - 5.0 / 15.0).abs() < 1e-9);
        assert!((tint_strength(85.0) - 10.0 / 15.0).abs() < 1e-9);
    }

    #[test]
    fn outline_breathes() {
        assert!((outline_size(0.0) - 0.1).abs() < 1e-9);
        assert!((outline_size(12.5) - 1.0).abs() < 1e-9);
        assert!((outline_size(25.0) - 0.1).abs() < 1e-9);
    }
}
