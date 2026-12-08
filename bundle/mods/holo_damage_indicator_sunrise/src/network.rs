//! Unnegotiated damage channel used by the optional server assist.
//!
//! A client-only installation still works: it observes the local player's
//! health deltas. When the same mod is also installed on the server, actual
//! final health damage for nearby living entities is sent on a raw play
//! channel. The client listens with `client_packet`, so vanilla clients do not
//! need the mod and joining is never refused for a missing payload channel.

use mod_api::{ClientPacketEvent, PayloadCodec, PayloadId, decode_payload, encode_payload};

/// Channel for server-observed damage. Kept outside the reserved namespaces so
/// a raw (unnegotiated) declaration is accepted.
pub const DAMAGE_CHANNEL: &str = "holo_damage_indicator_sunrise:damage";
const MAX_BODY_BYTES: usize = 32;

/// One observed damage event, as sent by the server.
#[derive(Clone, Copy, Debug, PartialEq, PayloadCodec)]
pub struct DamagePayload {
    /// Target entity id, as seen by both sides.
    pub entity: i32,
    /// Final health damage from `DamageContainer::health_damage`.
    pub amount: f32,
    /// [`crate::config::SourceKind`] index relative to the receiving player.
    pub source: u8,
    /// Whether a melee critical was observed for this hit.
    pub critical: bool,
}

/// The channel id used for both the raw declaration and sends.
pub fn payload_id() -> PayloadId {
    PayloadId(DAMAGE_CHANNEL.to_owned())
}

/// Encodes one event for `PlayerRef::send_payload`.
pub fn encode(payload: &DamagePayload) -> Result<Vec<u8>, mod_api::PayloadEncodeError> {
    encode_payload(payload, MAX_BODY_BYTES)
}

/// Handles a decoded event from the client packet hook.
pub fn on_client_packet(host: &mut dyn mod_api::ClientHost, event: &mut ClientPacketEvent<'_>) {
    let Some(custom) = event.packet.custom_payload.as_ref() else {
        return;
    };
    if custom.channel != DAMAGE_CHANNEL {
        return;
    }
    let Ok(payload) = decode_payload::<DamagePayload>(&custom.data) else {
        return;
    };
    crate::client::receive_damage(host, payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_payload_round_trips() {
        let payload = DamagePayload {
            entity: 42,
            amount: 3.25,
            source: 2,
            critical: true,
        };
        let bytes = encode(&payload).unwrap();
        assert_eq!(decode_payload::<DamagePayload>(&bytes), Ok(payload));
    }

    #[test]
    fn unrelated_channel_is_ignored_by_the_decoder() {
        // The channel check lives in the hook; decoding is deliberately strict so
        // a truncated or padded body from another sender never makes an indicator.
        let bytes = encode(&DamagePayload {
            entity: 1,
            amount: 1.0,
            source: 0,
            critical: false,
        })
        .unwrap();
        assert!(decode_payload::<DamagePayload>(&bytes[..bytes.len() - 1]).is_err());
    }
}
