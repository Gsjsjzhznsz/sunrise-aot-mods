//! Sunrise Zoom replaces the vanilla spyglass magnification and animates the FOV transition.
use mod_api::KeyRegistration;
use mod_api::client::camera::UseItem;
use mod_api::{
    self, ClientHost, ComputeFovEvent, ComputeFovModifierEvent, Flow, Hooks, MouseScrollingEvent,
    Registrar, RegistrationContext, SettingSpec, Zoom,
};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

mod animation;

const SPYGLASS_MAGNIFICATION: &str = "spyglass_magnification";
const KEY_MAGNIFICATION: &str = "key_magnification";
const TRANSITION_SECONDS: &str = "transition_seconds";
const SCROLL_ZOOM: &str = "scroll_zoom";
const MODE: &str = "mode";
const ZOOM_KEY: &str = "zoom";
const MODE_SPYGLASS: u32 = 0;
const MODE_KEY: u32 = 1;
const MIN_MAGNIFICATION: f64 = 2.0;
const MAX_MAGNIFICATION: f64 = 20.0;
/// Vanilla spyglass magnification. In key mode the native spyglass zoom stays in charge, so
/// wheel adjustments scale that FOV instead of replacing it.
const VANILLA_SPYGLASS_MAGNIFICATION: f64 = 10.0;
/// Scrolling can extend magnification beyond the configured maximum, but stay above the
/// one-degree FOV floor that `compute_fov` enforces for typical player FOVs.
const MAX_SCROLL_MAGNIFICATION: f64 = 40.0;
/// Multiplicative change per whole wheel step. Positive steps zoom in.
const SCROLL_STEP: f64 = 1.2;
/// Cap a single wheel event so a fast or imprecise wheel cannot jump straight to the limit.
const MAX_STEPS_PER_EVENT: f64 = 4.0;
const MAX_SCROLL_STEPS: f64 = 40.0;
const DEFAULT_MAGNIFICATION: f64 = 4.0;
const DEFAULT_TRANSITION_SECONDS: f64 = 0.18;
/// Sunrise only applies a Zoom when its FOV factor is greater than one. Cancel this tiny
/// placeholder factor in `compute_fov`, where the animated FOV is applied separately.
const TURN_ONLY_ZOOM_FACTOR: f32 = 1.001;

#[derive(Default)]
struct ZoomState {
    transition: animation::Transition,
    using_spyglass: bool,
    replacing_spyglass: bool,
    last_unscoped_fov: Option<f32>,
    spyglass_baseline_fov: Option<f32>,
    /// Whole wheel steps applied to the current zoom. Reset when zoom ends.
    scroll_steps: f64,
    /// Key-mode spyglass easing must not borrow the key zoom's turn slowdown.
    spyglass_scroll_active: bool,
}

static ZOOM_STATE: OnceLock<Mutex<ZoomState>> = OnceLock::new();

fn zoom_state() -> &'static Mutex<ZoomState> {
    ZOOM_STATE.get_or_init(|| Mutex::new(ZoomState::default()))
}

fn scroll_enabled(host: &dyn ClientHost) -> bool {
    host.setting_bool(SCROLL_ZOOM).unwrap_or(false)
}

fn mode_magnification(host: &dyn ClientHost, mode: u32) -> f64 {
    let key = if mode == MODE_KEY {
        KEY_MAGNIFICATION
    } else {
        SPYGLASS_MAGNIFICATION
    };
    host.setting_f64(key)
        .unwrap_or(DEFAULT_MAGNIFICATION)
        .clamp(MIN_MAGNIFICATION, MAX_MAGNIFICATION)
}

fn transition_duration(host: &dyn ClientHost) -> Duration {
    let seconds = host
        .setting_f64(TRANSITION_SECONDS)
        .unwrap_or(DEFAULT_TRANSITION_SECONDS)
        .clamp(0.0, 0.6);
    Duration::from_secs_f64(seconds)
}

struct ActiveZoom {
    base: f64,
    /// The vanilla spyglass zoom is already applied; the wheel only scales that result.
    adjust_only: bool,
}

fn active_zoom(host: &dyn ClientHost, using_spyglass: bool, key_down: bool) -> Option<ActiveZoom> {
    let mode = host.setting_choice(MODE).unwrap_or(MODE_SPYGLASS);
    if using_spyglass {
        return Some(if mode == MODE_SPYGLASS {
            ActiveZoom {
                base: mode_magnification(host, MODE_SPYGLASS),
                adjust_only: false,
            }
        } else {
            ActiveZoom {
                base: VANILLA_SPYGLASS_MAGNIFICATION,
                adjust_only: true,
            }
        });
    }
    if mode == MODE_KEY && key_down {
        return Some(ActiveZoom {
            base: mode_magnification(host, MODE_KEY),
            adjust_only: false,
        });
    }
    None
}

/// Magnification after wheel adjustment, bounded so the FOV stays above Sunrise's floor.
fn effective_magnification(base: f64, steps: f64) -> f64 {
    (base * SCROLL_STEP.powf(steps)).clamp(MIN_MAGNIFICATION, MAX_SCROLL_MAGNIFICATION)
}

/// Apply a wheel delta and fold any clamping back into the stored step count so further
/// scrolling in the opposite direction responds immediately.
fn adjusted_steps(base: f64, steps: f64, delta: f64) -> f64 {
    if !base.is_finite() || base <= 0.0 {
        return steps;
    }
    let next = (steps + delta).clamp(-MAX_SCROLL_STEPS, MAX_SCROLL_STEPS);
    let magnification = effective_magnification(base, next);
    (magnification / base).ln() / SCROLL_STEP.ln()
}

/// Prefer whole wheel steps; some wheels report only the scaled fractional delta.
fn wheel_steps(event: &MouseScrollingEvent) -> f64 {
    let whole = event.accumulated[1] as f64;
    let steps = if whole != 0.0 { whole } else { event.scroll[1] };
    if steps.is_finite() {
        steps.clamp(-MAX_STEPS_PER_EVENT, MAX_STEPS_PER_EVENT)
    } else {
        0.0
    }
}

fn zoom_factor(base: f64, steps: f64, adjust_only: bool) -> f32 {
    let magnification = effective_magnification(base, steps);
    if adjust_only {
        // Vanilla already zoomed by `base`; only apply the wheel's extra magnification.
        (base / magnification) as f32
    } else {
        (1.0 / magnification) as f32
    }
}

#[derive(Default)]
struct SunriseZoom;

#[mod_api::sunrise_mod]
impl Hooks for SunriseZoom {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let _ = registrar.register_key_mapping(
            KeyRegistration::new(ZOOM_KEY, "key.keyboard.c")
                .label("sunrise_zoom.key.zoom")
                .category("sunrise_zoom.key.category")
                .context(mod_api::KeyConflictContext::InGame),
        );
        let _ = registrar.register_setting(SettingSpec::choice(
            MODE,
            "sunrise_zoom.settings.mode",
            [
                "sunrise_zoom.settings.mode.spyglass",
                "sunrise_zoom.settings.mode.key",
            ],
            MODE_SPYGLASS as usize,
        ));
        let _ = registrar.register_setting(
            SettingSpec::range(
                SPYGLASS_MAGNIFICATION,
                "sunrise_zoom.settings.spyglass_magnification",
                2.0,
                20.0,
                0.25,
                DEFAULT_MAGNIFICATION,
            )
            .tooltip("sunrise_zoom.settings.spyglass_magnification.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::range(
                KEY_MAGNIFICATION,
                "sunrise_zoom.settings.key_magnification",
                2.0,
                20.0,
                0.25,
                DEFAULT_MAGNIFICATION,
            )
            .tooltip("sunrise_zoom.settings.key_magnification.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::toggle(SCROLL_ZOOM, "sunrise_zoom.settings.scroll_zoom", false)
                .tooltip("sunrise_zoom.settings.scroll_zoom.tooltip"),
        );
        let _ = registrar.register_setting(
            SettingSpec::range(
                TRANSITION_SECONDS,
                "sunrise_zoom.settings.transition_seconds",
                0.0,
                0.6,
                0.02,
                DEFAULT_TRANSITION_SECONDS,
            )
            .tooltip("sunrise_zoom.settings.transition_seconds.tooltip"),
        );
    }

    /// Track spyglass use once per client tick. The render-time hook samples the transition on
    /// every FOV calculation, so animation remains smooth above the game tick rate.
    fn compute_fov_modifier(&self, host: &dyn ClientHost, event: &mut ComputeFovModifierEvent<'_>) {
        let using_spyglass = matches!(event.player.using, Some((UseItem::Spyglass, _)));
        let mode = host.setting_choice(MODE).unwrap_or(MODE_SPYGLASS);
        let zoom_key_down = host.is_down("sunrise_zoom", ZOOM_KEY);
        let active = active_zoom(host, using_spyglass, zoom_key_down);
        let scroll_allowed = scroll_enabled(host);

        if let Ok(mut state) = zoom_state().lock() {
            if mode == MODE_KEY && using_spyglass {
                state.spyglass_scroll_active = true;
            }
            let replacing_spyglass = mode == MODE_SPYGLASS && using_spyglass;
            if replacing_spyglass && !state.replacing_spyglass {
                // Sunrise's camera FOV eases toward the vanilla spyglass modifier over several
                // ticks. Keep the ordinary rendered FOV as an anchor instead of dividing the
                // first scoped frames by 0.1 before that easing has reached its target.
                state.spyglass_baseline_fov = state.last_unscoped_fov;
            }
            if active.is_none() || !scroll_allowed {
                state.scroll_steps = 0.0;
            }
            let target_fov_factor = active
                .map(|zoom| zoom_factor(zoom.base, state.scroll_steps, zoom.adjust_only))
                .unwrap_or(1.0);
            state.replacing_spyglass = replacing_spyglass;
            state.using_spyglass = using_spyglass;
            state
                .transition
                .retarget(target_fov_factor, transition_duration(host), Instant::now());
        }
    }

    /// Adjust magnification with the wheel while a zoom is active. Cancelling gameplay scrolling
    /// keeps the hotbar from moving at the same time. Disabled unless the setting is enabled.
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if !scroll_enabled(host) {
            return Flow::Continue;
        }
        let delta = wheel_steps(event);
        if delta == 0.0 {
            return Flow::Continue;
        }
        let key_down = host.is_down("sunrise_zoom", ZOOM_KEY);
        let Ok(mut state) = zoom_state().lock() else {
            return Flow::Continue;
        };
        let Some(zoom) = active_zoom(host, state.using_spyglass, key_down) else {
            return Flow::Continue;
        };
        state.scroll_steps = adjusted_steps(zoom.base, state.scroll_steps, delta);
        let target = zoom_factor(zoom.base, state.scroll_steps, zoom.adjust_only);
        state
            .transition
            .retarget(target, transition_duration(host), Instant::now());
        event.cancelled = true;
        Flow::Cancel
    }

    /// Apply spyglass replacement from the last ordinary rendered FOV. Sunrise eases its own
    /// vanilla spyglass modifier over several ticks, so the incoming degrees cannot safely be
    /// divided by 0.1 on the first scoped frame.
    fn compute_fov(&self, host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        let Ok(mut state) = zoom_state().lock() else {
            return;
        };
        let incoming_degrees = event.degrees;
        let factor = state.transition.sample(Instant::now());
        if !state.using_spyglass
            && state.spyglass_scroll_active
            && (factor - 1.0).abs() <= f32::EPSILON
        {
            state.spyglass_scroll_active = false;
        }
        let mode = host.setting_choice(MODE).unwrap_or(MODE_SPYGLASS);
        if mode == MODE_KEY && !state.using_spyglass && state.spyglass_baseline_fov.is_none() {
            if factor < 1.0 {
                let degrees = incoming_degrees * TURN_ONLY_ZOOM_FACTOR * factor;
                if degrees.is_finite() {
                    event.degrees = degrees.clamp(1.0, 179.0);
                }
            }
            return;
        }
        // Key mode leaves the native spyglass zoom to Sunrise. Only the wheel adjustment is
        // layered on top of the FOV it already computed, so the key zoom never stacks here.
        if state.using_spyglass && !state.replacing_spyglass {
            if mode == MODE_KEY && (factor - 1.0).abs() > f32::EPSILON {
                let degrees = event.degrees * factor;
                if degrees.is_finite() {
                    event.degrees = degrees.clamp(1.0, 179.0);
                }
            }
            return;
        }
        if state.replacing_spyglass && state.spyglass_baseline_fov.is_none() {
            // This only occurs if the player starts using a spyglass before the first ordinary
            // world FOV callback (for example, immediately after loading into a world).
            state.spyglass_baseline_fov = Some(event.degrees);
        }
        let vanilla_fov_restored = state
            .spyglass_baseline_fov
            .is_some_and(|baseline| (incoming_degrees - baseline).abs() <= 0.5);
        let replacing_or_releasing = state.spyglass_baseline_fov.is_some()
            && (state.replacing_spyglass
                || (factor - 1.0).abs() > f32::EPSILON
                || !vanilla_fov_restored);
        let degrees = if replacing_or_releasing {
            state.spyglass_baseline_fov.unwrap_or(event.degrees) * factor
        } else {
            event.degrees * factor
        };
        if degrees.is_finite() {
            // Sunrise ignores out-of-range values. Clamp rather than falling back abruptly to
            // vanilla when a high magnification would cross the 1-degree floor.
            event.degrees = degrees.clamp(1.0, 179.0);
        }

        if replacing_or_releasing {
            if !state.replacing_spyglass
                && (factor - 1.0).abs() <= f32::EPSILON
                && vanilla_fov_restored
            {
                state.spyglass_baseline_fov = None;
                state.last_unscoped_fov = Some(event.degrees);
            }
        } else {
            state.last_unscoped_fov = Some(incoming_degrees);
        }
    }

    /// Scale both camera axes with the same animated factor as the key zoom. Sunrise applies
    /// this turn scale to player look input without changing the user's mouse sensitivity.
    fn zoom(&self, host: &dyn ClientHost, _event: &mut mod_api::ZoomEvent) -> Option<Zoom> {
        if host.setting_choice(MODE).unwrap_or(MODE_SPYGLASS) != MODE_KEY {
            return None;
        }
        let Ok(state) = zoom_state().lock() else {
            return None;
        };
        if state.using_spyglass || state.spyglass_scroll_active {
            return None;
        }
        let factor = state.transition.sample(Instant::now());
        if factor >= 1.0 {
            return None;
        }

        Some(Zoom {
            // Sunrise ignores factor=1. Use a near-neutral factor so its turn scale is active;
            // compute_fov cancels this small factor before applying our animated FOV.
            factor: TURN_ONLY_ZOOM_FACTOR,
            smooth: false,
            turn: factor,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(accumulated: i32, scroll: f64) -> MouseScrollingEvent {
        MouseScrollingEvent {
            scroll: [0.0, scroll],
            accumulated: [0, accumulated],
            buttons: [false; 3],
            cursor: [0.0, 0.0],
            modifiers: 0,
            cancelled: false,
        }
    }

    #[test]
    fn wheel_steps_uses_whole_steps_and_caps_large_events() {
        assert_eq!(wheel_steps(&event(2, 99.0)), 2.0);
        assert_eq!(wheel_steps(&event(0, -0.5)), -0.5);
        assert_eq!(wheel_steps(&event(0, 100.0)), MAX_STEPS_PER_EVENT);
        assert_eq!(wheel_steps(&event(0, f64::NAN)), 0.0);
    }

    #[test]
    fn scrolling_changes_magnification_and_reverses_at_the_limit() {
        let base = 4.0;
        let steps = adjusted_steps(base, 0.0, 1.0);
        assert!((effective_magnification(base, steps) - 4.8).abs() < 1e-9);

        let mut steps = 0.0;
        for _ in 0..100 {
            steps = adjusted_steps(base, steps, MAX_STEPS_PER_EVENT);
        }
        assert_eq!(
            effective_magnification(base, steps),
            MAX_SCROLL_MAGNIFICATION
        );
        steps = adjusted_steps(base, steps, -1.0);
        assert!(effective_magnification(base, steps) < MAX_SCROLL_MAGNIFICATION);
    }

    #[test]
    fn zoom_factor_replaces_or_adjusts_the_active_zoom() {
        assert_eq!(zoom_factor(4.0, 0.0, false), 0.25);
        assert!(zoom_factor(4.0, 1.0, false) < 0.25);
        // Key mode scales the native spyglass FOV without replacing it.
        assert_eq!(zoom_factor(VANILLA_SPYGLASS_MAGNIFICATION, 0.0, true), 1.0);
        let steps = adjusted_steps(VANILLA_SPYGLASS_MAGNIFICATION, 0.0, 1.0);
        let factor = zoom_factor(VANILLA_SPYGLASS_MAGNIFICATION, steps, true);
        assert!(factor < 1.0);
        assert!(factor > 0.5);
    }
}
