//! Health-delta tracking ported from the original `DamageTracker.java`.
//!
//! The original mod observed health in a client `baseTick` mixin and emitted
//! indicators when an entity's health changed between observations. This module
//! keeps that behavior independent from Sunrise hooks. Callers are responsible for
//! supplying only valid, nearby living entities.

use crate::config::SourceKind;
use std::collections::{HashMap, HashSet};

/// Transient state kept for one observed entity.
#[derive(Clone, Debug)]
struct EntityState {
    last_health: f32,
    last_max_health: f32,
    show_ticks: u32,
    last_seen_tick: u64,
    was_alive: bool,
}

/// A health change that should become an indicator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HealthChange {
    Damage {
        amount: f32,
        source: SourceKind,
        critical: bool,
    },
    Heal {
        amount: f32,
    },
}

/// Tracks health changes and critical-hit markers by entity id.
#[derive(Default, Debug)]
pub struct DamageTracker {
    entities: HashMap<u64, EntityState>,
    critical_hits: HashSet<u64>,
}

impl DamageTracker {
    /// Marks an entity's next damage event as critical.
    pub fn mark_critical(&mut self, entity_id: u64) {
        self.critical_hits.insert(entity_id);
    }

    /// Clears every critical marker, matching the original's global clear.
    #[allow(dead_code)]
    pub fn clear_critical_hits(&mut self) {
        self.critical_hits.clear();
    }

    /// Records one health observation and returns a change, if any.
    ///
    /// The first observation only seeds state. A maximum-health increase is also
    /// treated as a new baseline so buffs do not masquerade as healing.
    pub fn update(
        &mut self,
        entity_id: u64,
        health: f32,
        max_health: f32,
        alive: bool,
        source: SourceKind,
        tick: u64,
    ) -> Option<HealthChange> {
        let Some(state) = self.entities.get_mut(&entity_id) else {
            self.entities.insert(
                entity_id,
                EntityState {
                    last_health: health,
                    last_max_health: max_health,
                    show_ticks: 0,
                    last_seen_tick: tick,
                    was_alive: alive,
                },
            );
            return None;
        };

        state.last_seen_tick = tick;

        if max_health > state.last_max_health {
            state.last_health = health;
            state.last_max_health = max_health;
        }

        let change = if health < state.last_health {
            let amount = state.last_health - health;
            let critical = self.critical_hits.contains(&entity_id);
            // The original clears all critical markers on any health decrease, even
            // when the configured source filter will hide this indicator.
            self.critical_hits.clear();
            state.show_ticks = 40;
            (amount > 0.0).then_some(HealthChange::Damage {
                amount,
                source,
                critical,
            })
        } else if health > state.last_health {
            let amount = health - state.last_health;
            state.show_ticks = 40;
            (amount > 0.0).then_some(HealthChange::Heal { amount })
        } else {
            None
        };

        state.last_health = health;
        state.was_alive = alive;
        if state.show_ticks > 0 {
            state.show_ticks -= 1;
        }
        change
    }

    /// Removes entities that have not been seen for 100 ticks.
    pub fn prune(&mut self, tick: u64) {
        self.entities.retain(|_, state| {
            tick.saturating_sub(state.last_seen_tick) <= 100 || state.show_ticks > 0
        });
        self.critical_hits
            .retain(|id| self.entities.contains_key(id));
    }

    /// Drops all transient state, used on world change or disconnect.
    pub fn clear(&mut self) {
        self.entities.clear();
        self.critical_hits.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_observation_does_not_emit() {
        let mut tracker = DamageTracker::default();
        assert_eq!(
            tracker.update(1, 20.0, 20.0, true, SourceKind::None, 0),
            None
        );
    }

    #[test]
    fn damage_is_reported_with_the_observed_delta() {
        let mut tracker = DamageTracker::default();
        tracker.update(1, 20.0, 20.0, true, SourceKind::None, 0);
        assert_eq!(
            tracker.update(1, 16.5, 20.0, true, SourceKind::Player, 1),
            Some(HealthChange::Damage {
                amount: 3.5,
                source: SourceKind::Player,
                critical: false,
            })
        );
    }

    #[test]
    fn healing_is_reported_without_a_source() {
        let mut tracker = DamageTracker::default();
        tracker.update(1, 10.0, 20.0, true, SourceKind::None, 0);
        assert_eq!(
            tracker.update(1, 12.25, 20.0, true, SourceKind::None, 1),
            Some(HealthChange::Heal { amount: 2.25 })
        );
    }

    #[test]
    fn max_health_increase_is_a_new_baseline() {
        let mut tracker = DamageTracker::default();
        tracker.update(1, 20.0, 20.0, true, SourceKind::None, 0);
        assert_eq!(
            tracker.update(1, 40.0, 40.0, true, SourceKind::None, 1),
            None
        );
    }

    #[test]
    fn critical_flag_applies_once_and_clears_globally() {
        let mut tracker = DamageTracker::default();
        tracker.update(1, 20.0, 20.0, true, SourceKind::None, 0);
        tracker.update(2, 20.0, 20.0, true, SourceKind::None, 0);
        tracker.mark_critical(1);
        tracker.mark_critical(2);

        assert_eq!(
            tracker.update(1, 18.0, 20.0, true, SourceKind::None, 1),
            Some(HealthChange::Damage {
                amount: 2.0,
                source: SourceKind::None,
                critical: true,
            })
        );
        assert_eq!(
            tracker.update(2, 18.0, 20.0, true, SourceKind::None, 2),
            Some(HealthChange::Damage {
                amount: 2.0,
                source: SourceKind::None,
                critical: false,
            })
        );
    }

    #[test]
    fn stale_entities_are_pruned() {
        let mut tracker = DamageTracker::default();
        tracker.update(1, 20.0, 20.0, true, SourceKind::None, 0);
        tracker.prune(200);
        tracker.update(2, 20.0, 20.0, true, SourceKind::None, 201);
        assert_eq!(
            tracker.update(1, 18.0, 20.0, true, SourceKind::None, 202),
            None
        );
    }
}
