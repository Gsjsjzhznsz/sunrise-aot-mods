//! Transient runtime state shared by Sunrise hooks.
//!
//! The tracker and live indicators are intentionally separate from settings so
//! world changes and disconnect can reset them without touching user preferences.

use crate::config::{Config, SourceKind};
use crate::indicator::{self, Indicator};
use crate::server::PendingDamage;
use crate::tracker::{DamageTracker, HealthChange};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Everything that lives only while the client is in a world.
#[derive(Default)]
pub struct Runtime {
    tracker: DamageTracker,
    indicators: Vec<Indicator>,
    pending_heals: Vec<(u64, f32)>,
    tick: u64,
    seed_counter: u64,
    server_tick: u64,
    pending_server_damage: Vec<PendingDamage>,
    pending_critical: Option<(i32, u64)>,
    last_server_damage_tick: Option<u64>,
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

fn state() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
}

/// Runs `f` with the shared runtime, skipping the call if the lock is poisoned.
pub fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
    state().lock().ok().map(|mut runtime| f(&mut runtime))
}

impl Runtime {
    /// Feeds one health observation into the tracker and creates an indicator if needed.
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        change: HealthChange,
        config: &Config,
        entity_id: u64,
        entity_position: [f64; 3],
        bounding_box_height: f64,
        is_self: bool,
    ) {
        let seed = self.next_seed();
        if let Some(indicator) = indicator::create_indicator(
            change,
            config,
            entity_id,
            entity_position,
            bounding_box_height,
            is_self,
            seed,
        ) {
            self.indicators.push(indicator);
        }
    }

    /// Feeds a health reading into the tracker and creates an indicator if needed.
    #[allow(clippy::too_many_arguments)]
    pub fn observe_health(
        &mut self,
        entity_id: u64,
        health: f32,
        max_health: f32,
        source: SourceKind,
        config: &Config,
        position: [f64; 3],
        bounding_box_height: f64,
        is_self: bool,
    ) {
        let tick = self.tick;
        if let Some(change) = self
            .tracker
            .update(entity_id, health, max_health, true, source, tick)
        {
            // With server assist installed the authoritative event already
            // produced this damage indicator. The health reading still updates
            // the tracker baseline, but must not spawn a duplicate.
            if matches!(change, HealthChange::Damage { .. }) && self.server_assist_active() {
                return;
            }
            self.observe(
                change,
                config,
                entity_id,
                position,
                bounding_box_height,
                is_self,
            );
        }
    }

    /// Marks a critical hit for the next observed damage event.
    #[allow(dead_code)]
    pub fn mark_critical(&mut self, entity_id: u64) {
        self.tracker.mark_critical(entity_id);
    }

    /// Remembers a damage event observed by the optional server assist.
    pub fn queue_server_damage(&mut self, damage: PendingDamage) {
        self.pending_server_damage.push(damage);
    }

    /// Takes all queued server damage events for delivery.
    pub fn take_server_damage(&mut self) -> Vec<PendingDamage> {
        std::mem::take(&mut self.pending_server_damage)
    }

    /// Marks the next hit from `actor` as critical, as the original's crit particles did.
    pub fn mark_server_critical(&mut self, actor: Option<i32>) {
        self.pending_critical = actor.map(|id| (id, self.server_tick));
    }

    /// Consumes a pending critical marker when this causing entity's hit arrives.
    pub fn take_server_critical(&mut self, causing: i32) -> bool {
        let Some((actor, tick)) = self.pending_critical else {
            return false;
        };
        self.pending_critical = None;
        actor == causing && self.server_tick.saturating_sub(tick) <= 5
    }

    /// Advances the server-side clock used to expire critical markers.
    pub fn advance_server_tick(&mut self) {
        self.server_tick = self.server_tick.saturating_add(1);
    }

    /// Marks that server damage is active so local health deltas are deduplicated.
    pub fn mark_server_damage(&mut self) {
        self.last_server_damage_tick = Some(self.tick);
    }

    /// Whether a recent server event means local damage is already covered.
    fn server_assist_active(&self) -> bool {
        self.last_server_damage_tick
            .is_some_and(|tick| self.tick.saturating_sub(tick) <= 20)
    }

    /// Drops server-assist state when the server stops.
    pub fn clear_server(&mut self) {
        self.server_tick = 0;
        self.pending_server_damage.clear();
        self.pending_critical = None;
    }

    /// Queues a client-side heal event until a host can resolve its position.
    pub fn queue_heal(&mut self, entity_id: u64, amount: f32) {
        if amount.is_finite() && amount > 0.0 {
            self.pending_heals.push((entity_id, amount));
        }
    }

    /// Takes all queued heal events.
    pub fn take_heals(&mut self) -> Vec<(u64, f32)> {
        std::mem::take(&mut self.pending_heals)
    }

    /// Current tick, used by callers that feed the tracker directly.
    #[allow(dead_code)]
    pub const fn tick(&self) -> u64 {
        self.tick
    }

    /// Advances one game tick and removes expired indicators.
    pub fn advance_tick(&mut self) {
        self.tick += 1;
        for indicator in &mut self.indicators {
            indicator.animation.advance();
        }
        self.indicators
            .retain(|indicator| !indicator.animation.is_removed());
        self.tracker.prune(self.tick);
    }

    /// Returns a clone of the live indicators for rendering.
    pub fn indicators(&self) -> Vec<Indicator> {
        self.indicators.clone()
    }

    /// Drops all transient state, used on world change or disconnect.
    pub fn clear(&mut self) {
        self.tracker.clear();
        self.indicators.clear();
        self.pending_heals.clear();
        self.last_server_damage_tick = None;
        self.clear_server();
    }

    fn next_seed(&mut self) -> u64 {
        self.seed_counter += 1;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0);
        now ^ self.seed_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, SourceKind};
    use crate::tracker::HealthChange;

    #[test]
    fn indicators_expire_after_their_lifetime() {
        let mut runtime = Runtime::default();
        runtime.observe(
            HealthChange::Damage {
                amount: 1.0,
                source: SourceKind::None,
                critical: false,
            },
            &Config::default(),
            1,
            [0.0; 3],
            1.0,
            false,
        );
        assert_eq!(runtime.indicators().len(), 1);
        for _ in 0..30 {
            runtime.advance_tick();
        }
        assert!(runtime.indicators().is_empty());
    }

    #[test]
    fn clearing_drops_all_transient_state() {
        let mut runtime = Runtime::default();
        runtime.mark_critical(1);
        runtime.advance_tick();
        runtime.clear();
        assert_eq!(runtime.tick, 1);
        assert!(runtime.indicators().is_empty());
    }

    #[test]
    fn health_readings_create_and_skip_indicators() {
        let mut runtime = Runtime::default();
        let config = Config::default();
        runtime.observe_health(
            1,
            20.0,
            20.0,
            SourceKind::None,
            &config,
            [0.0; 3],
            1.0,
            false,
        );
        assert!(runtime.indicators().is_empty());

        runtime.observe_health(
            1,
            18.0,
            20.0,
            SourceKind::None,
            &config,
            [0.0; 3],
            1.0,
            false,
        );
        assert_eq!(runtime.indicators().len(), 1);
    }

    #[test]
    fn server_damage_suppresses_a_duplicate_health_delta() {
        let mut runtime = Runtime::default();
        let config = Config::default();
        runtime.observe_health(
            1,
            20.0,
            20.0,
            SourceKind::None,
            &config,
            [0.0; 3],
            1.0,
            false,
        );
        runtime.mark_server_damage();
        runtime.observe_health(
            1,
            18.0,
            20.0,
            SourceKind::None,
            &config,
            [0.0; 3],
            1.0,
            true,
        );
        assert!(runtime.indicators().is_empty());
    }

    #[test]
    fn health_deltas_work_again_after_server_assist_expires() {
        let mut runtime = Runtime::default();
        let config = Config::default();
        runtime.observe_health(
            1,
            20.0,
            20.0,
            SourceKind::None,
            &config,
            [0.0; 3],
            1.0,
            false,
        );
        runtime.mark_server_damage();
        for _ in 0..21 {
            runtime.advance_tick();
        }
        runtime.observe_health(
            1,
            18.0,
            20.0,
            SourceKind::None,
            &config,
            [0.0; 3],
            1.0,
            false,
        );
        assert_eq!(runtime.indicators().len(), 1);
    }

    #[test]
    fn server_critical_markers_expire() {
        let mut runtime = Runtime::default();
        runtime.mark_server_critical(Some(4));
        runtime.advance_server_tick();
        runtime.advance_server_tick();
        assert!(runtime.take_server_critical(4));
        assert!(!runtime.take_server_critical(4));

        runtime.mark_server_critical(Some(4));
        for _ in 0..6 {
            runtime.advance_server_tick();
        }
        assert!(!runtime.take_server_critical(4));
    }

    #[test]
    fn queued_heals_are_drained_once() {
        let mut runtime = Runtime::default();
        runtime.queue_heal(1, 2.0);
        runtime.queue_heal(2, -1.0);
        assert_eq!(runtime.take_heals(), vec![(1, 2.0)]);
        assert!(runtime.take_heals().is_empty());
    }
}
