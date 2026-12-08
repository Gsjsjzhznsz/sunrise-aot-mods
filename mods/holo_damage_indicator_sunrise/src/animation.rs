//! Animation presets ported from the original `DamageAnimations.java`.
//!
//! The formulas are kept as close as practical to the Java version, including the
//! `+0.42` ARC fade offset and the ZOOM_OUT phase behavior. The only deliberate
//! deviation is a guard for a configured lifetime of `0`: the Java code divides by
//! zero, while this implementation treats that case as a one-tick indicator.

use crate::config::AnimationKind;
use crate::rng::Rng;

/// The mutable visual state of one indicator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visual {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub scale: f32,
    pub alpha: f32,
}

/// A tick-driven animation controller.
#[derive(Clone, Debug)]
pub struct IndicatorAnimation {
    kind: AnimationKind,
    age: u32,
    lifetime: u32,
    base_scale: f32,
    original: [f64; 3],
    rise_speed: f32,
    velocity: [f32; 3],
    zoom_offset: [f32; 3],
    removed: bool,
    visual: Visual,
}

impl IndicatorAnimation {
    /// Builds an animation in its initial state.
    ///
    /// Random draws happen in the same order as the original: spawn jitter is drawn
    /// first by the caller, then the preset draws its own values from the same `Rng`.
    /// The formulas are first sampled by [`Self::advance`].
    pub fn new(
        kind: AnimationKind,
        lifetime: u32,
        base_scale: f32,
        position: [f64; 3],
        rng: &mut Rng,
    ) -> Self {
        let mut lifetime = lifetime;
        let mut position = position;
        let mut rise_speed = 0.0;
        let mut velocity = [0.0; 3];
        let mut zoom_offset = [0.0; 3];

        match kind {
            AnimationKind::Stationary => {}
            AnimationKind::Rise => {
                position[1] -= 0.3;
                rise_speed = (0.08 + rng.next_f32() * 0.02) * 0.5;
            }
            AnimationKind::Arc => {
                velocity = [
                    (rng.next_f32() - 0.5) * 0.05,
                    0.15 + rng.next_f32() * 0.1,
                    (rng.next_f32() - 0.5) * 0.05,
                ];
                lifetime = (lifetime as f32 * 1.67) as u32;
            }
            AnimationKind::ZoomOut => {
                zoom_offset = [
                    (rng.next_f32() - 0.5) * 0.08,
                    (rng.next_f32() - 0.5) * 0.05,
                    (rng.next_f32() - 0.5) * 0.08,
                ];
            }
        }

        Self {
            kind,
            age: 0,
            lifetime,
            base_scale,
            original: position,
            rise_speed,
            velocity,
            zoom_offset,
            removed: false,
            visual: Visual {
                x: position[0],
                y: position[1],
                z: position[2],
                scale: base_scale,
                alpha: 1.0,
            },
        }
    }

    /// Advances one tick and resamples the visual state.
    pub fn advance(&mut self) {
        if self.removed {
            return;
        }
        self.age += 1;
        self.recompute();
    }

    /// Returns the current visual state.
    pub const fn visual(&self) -> Visual {
        self.visual
    }

    /// Returns whether the animation has requested removal.
    pub const fn is_removed(&self) -> bool {
        self.removed
    }

    /// Resets all transient state, used on world change or disconnect.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        *self = Self::new(
            self.kind,
            self.lifetime,
            self.base_scale,
            self.original,
            &mut Rng::new(0),
        );
        self.removed = true;
    }

    fn progress(&self) -> f32 {
        if self.lifetime == 0 {
            1.0
        } else {
            (self.age as f32 / self.lifetime as f32).min(1.0)
        }
    }

    fn recompute(&mut self) {
        if self.removed {
            return;
        }
        match self.kind {
            AnimationKind::Stationary => self.recompute_stationary(),
            AnimationKind::Rise => self.recompute_rise(),
            AnimationKind::Arc => self.recompute_arc(),
            AnimationKind::ZoomOut => self.recompute_zoom_out(),
        }
    }

    fn recompute_stationary(&mut self) {
        let progress = self.progress();
        self.visual.alpha = 1.0 - progress.powi(6);
        self.visual.scale = self.base_scale;
        if self.visual.alpha <= 0.01 {
            self.removed = true;
        }
    }

    fn recompute_rise(&mut self) {
        self.visual.y += self.rise_speed as f64;
        self.rise_speed *= 0.96;

        let progress = self.progress();
        self.visual.alpha = 1.0 - progress.powi(6);
        self.visual.scale = self.base_scale;
        if self.visual.alpha <= 0.01 {
            self.removed = true;
        }
    }

    fn recompute_arc(&mut self) {
        self.velocity[0] *= 0.99;
        self.velocity[1] *= 0.99;
        self.velocity[2] *= 0.99;
        self.velocity[1] -= 0.04 * 0.60;

        self.visual.x += self.velocity[0] as f64;
        self.visual.y += self.velocity[1] as f64;
        self.visual.z += self.velocity[2] as f64;

        let progress = self.progress();
        self.visual.alpha = 1.0 - (progress + 0.42).powi(6);
        self.visual.scale = self.base_scale * (1.0 - progress * 0.5);

        if progress > 0.67 || self.visual.alpha < 0.05 {
            self.removed = true;
        }
    }

    fn recompute_zoom_out(&mut self) {
        const START_SCALE: f32 = 3.0;
        const END_SCALE: f32 = 1.0;
        const TOTAL_FLOAT: f32 = 0.05;

        let progress = self.progress();
        self.visual.x = self.original[0] + self.zoom_offset[0] as f64;
        self.visual.z = self.original[2] + self.zoom_offset[2] as f64;

        if progress < 0.2 {
            let phase_progress = progress / 0.2;
            let ease = phase_progress.max(0.0).sqrt();
            self.visual.scale = self.base_scale * (START_SCALE - (START_SCALE - END_SCALE) * ease);
            self.visual.alpha = ease;
            self.visual.y = self.original[1]
                + self.zoom_offset[1] as f64
                + (TOTAL_FLOAT * 0.2 * phase_progress) as f64;
        } else if progress < 0.7 {
            let phase_progress = (progress - 0.2) / 0.5;
            let float_ease = 1.0 - (1.0 - phase_progress).powf(1.8);
            self.visual.scale =
                self.base_scale * END_SCALE * (1.0 + 0.02 * (self.age as f32 * 0.1).sin());
            self.visual.alpha = 1.0;
            self.visual.y = self.original[1]
                + self.zoom_offset[1] as f64
                + (TOTAL_FLOAT * (0.2 + 0.6 * float_ease)) as f64;
        } else {
            let phase_progress = ((progress - 0.7) / 0.3).min(1.0);
            let fade_ease = phase_progress.powf(1.5);
            self.visual.alpha = 1.0 - fade_ease;
            self.visual.y = self.original[1]
                + self.zoom_offset[1] as f64
                + (TOTAL_FLOAT * (0.8 + phase_progress * 0.2)) as f64;
            // The Java version intentionally does not assign scale in this phase.
            if self.visual.alpha < 0.05 {
                self.removed = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(kind: AnimationKind, lifetime: u32) -> IndicatorAnimation {
        IndicatorAnimation::new(kind, lifetime, 1.0, [0.0, 10.0, 0.0], &mut Rng::new(42))
    }

    #[test]
    fn stationary_fades_near_the_end_of_life() {
        let mut animation = animation(AnimationKind::Stationary, 30);
        assert!((animation.visual().alpha - 1.0).abs() < f32::EPSILON);
        for _ in 0..29 {
            animation.advance();
        }
        assert!(!animation.is_removed());
        animation.advance();
        assert!(animation.is_removed());
    }

    #[test]
    fn rise_starts_below_spawn_then_moves_up() {
        let mut animation = animation(AnimationKind::Rise, 30);
        assert!((animation.visual().y - 9.7).abs() < 0.000_001);
        let before = animation.visual().y;
        animation.advance();
        assert!(animation.visual().y > before);
    }

    #[test]
    fn arc_extends_lifetime_and_applies_gravity() {
        let mut animation = animation(AnimationKind::Arc, 30);
        let y0 = animation.visual().y;
        animation.advance();
        let y1 = animation.visual().y;
        animation.advance();
        let y2 = animation.visual().y;
        assert!(y1 > y0);
        assert!(y2 - y1 < y1 - y0);
        assert!(!animation.is_removed());
    }

    #[test]
    fn zoom_out_pops_in_then_fades() {
        let mut animation = animation(AnimationKind::ZoomOut, 30);
        animation.advance();
        assert!(animation.visual().alpha > 0.0 && animation.visual().alpha < 1.0);
        assert!(animation.visual().scale > 1.0);
        for _ in 0..6 {
            animation.advance();
        }
        assert!((animation.visual().alpha - 1.0).abs() < 0.000_001);
        assert!((animation.visual().scale - 1.0).abs() < 0.05);
        for _ in 0..24 {
            animation.advance();
        }
        assert!(animation.is_removed());
    }

    #[test]
    fn zero_lifetime_is_treated_as_one_tick() {
        let mut animation = animation(AnimationKind::Stationary, 0);
        assert!(!animation.is_removed());
        animation.advance();
        assert!(animation.is_removed());
    }
}
