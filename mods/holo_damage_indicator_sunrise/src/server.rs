//! Optional server-side observation for full damage parity.
//!
//! The original mod watched health on every nearby client entity. Sunrise only
//! replicates the local player's health to clients, so the server observes the
//! final health damage instead and sends it on [`crate::network`]'s raw channel.
//! The package remains client-side: a server install is optional and joining
//! clients are never required to have it.

use crate::config::SourceKind;
use crate::network::{self, DamagePayload};
use crate::runtime;
use mod_api::{
    CriticalHitEvent, HitHost, LivingDamagePostEvent, PayloadBytes, ServerHost, ServerTickEvent,
    ServerTickPhase,
};

/// One hit captured between `living_damage_post` and the next server tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingDamage {
    pub target: i32,
    pub amount: f32,
    pub source: i32,
    pub critical: bool,
}

/// Records a finished hit. Called from the server-only `living_damage_post`.
pub fn on_living_damage_post(_level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    let amount = event.container.health_damage();
    if !amount.is_finite() || amount <= 0.0 || event.entity < 0 {
        return;
    }
    runtime::with(|runtime| {
        let critical = runtime.take_server_critical(event.source.causing);
        runtime.queue_server_damage(PendingDamage {
            target: event.entity,
            amount,
            source: event.source.causing,
            critical,
        });
    });
}

/// Marks the next melee hit from the acting player as critical.
///
/// `critical_hit` has no target id, so the actor id is kept and matched against
/// the damage event's causing entity. This mirrors the original's approximate,
/// particle-driven critical marker without inventing a target.
pub fn on_critical_hit(host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>) {
    if !event.critical {
        return;
    }
    let actor = host
        .players()
        .acting_player()
        .map(|player| player.entity().id() as i32);
    runtime::with(|runtime| runtime.mark_server_critical(actor));
}

/// Sends queued hits to the players that can see the target.
pub fn on_server_tick(host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
    if !matches!(
        event.phase,
        ServerTickPhase::ServerTickEnd { world_running: true }
    ) {
        return;
    }

    let queued = runtime::with(|runtime| {
        runtime.advance_server_tick();
        runtime.take_server_damage()
    })
    .unwrap_or_default();
    if queued.is_empty() {
        return;
    }

    let players = host.players().server_players();
    let player_ids: Vec<i32> = players
        .iter()
        .map(|player| player.entity().id() as i32)
        .collect();

    let channel = network::payload_id();
    for hit in queued {
        let Some(target) = (hit.target >= 0)
            .then(|| host.entity(hit.target as u32))
            .flatten()
        else {
            continue;
        };
        let Some(mut receivers) = target.trackers(host) else {
            continue;
        };
        // A player target does not track itself in vanilla's tracker list, but
        // the original mod still shows its incoming damage (unless disabled).
        if let Some(own) = players
            .iter()
            .find(|player| player.entity().id() as i32 == hit.target)
            .copied()
            && !receivers.contains(&own)
        {
            receivers.push(own);
        }

        let target_position = target.position(host);
        for player in receivers {
            let receiver_id = player.entity().id() as i32;
            if let (Some(at), Some(eye)) = (target_position, player.entity().position(host)) {
                let [dx, dy, dz] = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
                // The original tracker only considered entities within 64 blocks.
                if dx * dx + dy * dy + dz * dz > 64.0 * 64.0 {
                    continue;
                }
            }

            let source = classify_source(hit.source, receiver_id, &player_ids);
            let payload = DamagePayload {
                entity: hit.target,
                amount: hit.amount,
                source: source.to_payload(),
                critical: hit.critical,
            };
            let Ok(bytes) = network::encode(&payload) else {
                continue;
            };
            let _ = player.send_payload(host, &channel, PayloadBytes(bytes));
        }
    }
}

/// Applies the original `lastDamageSource().getEntity()` filter rules.
fn classify_source(causing: i32, receiver_id: i32, players: &[i32]) -> SourceKind {
    if causing <= 0 {
        SourceKind::None
    } else if causing == receiver_id {
        SourceKind::LocalPlayer
    } else if players.contains(&causing) {
        SourceKind::Player
    } else {
        SourceKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_kinds_match_the_original_filters() {
        let none: Vec<i32> = Vec::new();
        assert_eq!(classify_source(0, 1, &none), SourceKind::None);
        assert_eq!(classify_source(1, 1, &none), SourceKind::LocalPlayer);
        assert_eq!(classify_source(-3, 1, &none), SourceKind::None);

        let players = vec![7];
        assert_eq!(classify_source(7, 1, &players), SourceKind::Player);
        assert_eq!(classify_source(7, 7, &players), SourceKind::LocalPlayer);
        assert_eq!(classify_source(99, 1, &players), SourceKind::Other);
    }
}
