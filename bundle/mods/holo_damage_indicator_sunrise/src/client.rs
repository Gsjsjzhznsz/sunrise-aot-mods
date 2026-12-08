//! Client-side handling of optional server damage events.
//!
//! The packet hook has a host, so the target can be resolved to the same
//! position and bounding box used by the original health-poll renderer.

use crate::config::SourceKind;
use crate::network::DamagePayload;
use crate::{runtime, settings, tracker};
use mod_api::{ClientHost, EntityRef};

/// Applies one decoded server damage event.
pub fn receive_damage(host: &mut dyn ClientHost, payload: DamagePayload) {
    if payload.entity < 0 || !payload.amount.is_finite() || payload.amount <= 0.0 {
        return;
    }
    let local_id = host
        .local_player()
        .map(|player| player.entity().id() as i32);
    let Some(entity) = host.entity(payload.entity as u32) else {
        return;
    };
    let Some(position) = entity.position(host) else {
        return;
    };
    let config = settings::read(host);

    runtime::with(|runtime| {
        runtime.mark_server_damage();
        runtime.observe(
            tracker::HealthChange::Damage {
                amount: payload.amount,
                source: SourceKind::from_payload(payload.source),
                critical: payload.critical,
            },
            &config,
            payload.entity as u64,
            position,
            bounding_box_height(host, entity),
            local_id == Some(payload.entity),
        );
    });
}

fn bounding_box_height(host: &dyn ClientHost, entity: EntityRef) -> f64 {
    entity
        .bounding_box(host)
        .map(|[min, max]| (max[1] - min[1]).max(0.0))
        .unwrap_or(1.8)
}
