//! Riders (SPECS §6.1): who rides one of the series' creatures and which keys they hold. Users: the Vulture (its
//! ridden flight), the Elephant (walking ridden).
//!
//! The server hears each player's movement keys (`player_input`, vanilla's `ServerboundPlayerInputPacket` flags:
//! forward, backward, left, right, jump, sneak, sprint) and the library keeps those of the players riding one of our
//! creatures (`heard`), forgotten when they log out, or by the mod when they get off (`left`). Each tick, before its
//! behaviours run, a mod reads its creature's rider (`read`: its first passenger, since vanilla names a controlling one
//! only on its own saddled mounts; the player's look and keys), which its behaviours take (`of`).
//!
//! **The special ability** (SPECS §3.20): one key (R, rebindable in Controls: `crate::keys::ABILITY`) for what the
//! creature a player rides does on demand (the Vulture's talons, the Elephant's charge). The library hears it on the
//! client (`client_tick`), sends it to the server (the `creature:ability` payload), and keeps each player's last press
//! for half a second; the ridden creature's behaviour takes it (`ability`), so a press only moves the sender's own
//! mount.
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::state::EntityMap;
use crate::sync::Locked;
use mod_api::{ClientHost, PayloadCodec, PayloadId, Registrar, ServerHost, ToServer};

/// The rider of a creature this tick: where they look and what they press.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rider {
    /// The player riding it.
    pub player: u128,
    pub yaw: f32,
    /// 1 forward (W), -1 backward (S).
    pub forward: f32,
    /// 1 left (A), -1 right (D).
    pub strafe: f32,
    /// Space.
    pub jumping: bool,
    /// Sneak or sprint: down.
    pub descend: bool,
}

/// Vanilla's `Input` flags.
const FORWARD: i32 = 1;
const BACKWARD: i32 = 2;
const LEFT: i32 = 4;
const RIGHT: i32 = 8;
const JUMP: i32 = 16;
const SNEAK: i32 = 32;
const SPRINT: i32 = 64;

/// The keys of each player riding one of our creatures, as last heard.
static KEYS: Mutex<BTreeMap<u128, i32>> = Mutex::new(BTreeMap::new());
/// Each ridden creature's rider this tick.
static RIDERS: EntityMap<Rider> = EntityMap::new();

/// From the library's `player_input` hook: `riding` whether the player rides one of our creatures (only their keys are
/// kept).
pub fn heard(player: u128, flags: i32, riding: bool) {
    let mut keys = KEYS.locked();
    if riding {
        keys.insert(player, flags);
    } else {
        keys.remove(&player);
    }
}

/// From the mod's `entity_mount` (getting off) and the library's `player_logged_out`: player `player`'s keys are
/// forgotten.
pub fn left(player: u128) {
    KEYS.locked().remove(&player);
    PRESSED.locked().remove(&player);
}

/// The special ability key, sent from the client to the server.
#[derive(PayloadCodec)]
struct AbilityPress {
    key: String,
}

static PRESSES: OnceLock<ToServer<AbilityPress>> = OnceLock::new();
/// When each player last pressed the key, in milliseconds since the epoch.
static PRESSED: Mutex<BTreeMap<u128, u64>> = Mutex::new(BTreeMap::new());
/// How long a press waits for the ridden creature to take it (milliseconds).
const PRESS_FOR: u64 = 500;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// From the library's `register`: the special ability's payload (the key is `crate::keys`').
pub fn declare(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<AbilityPress>(PayloadId("creature:ability".into()), |_, cx| {
        if let Ok(player) = cx.player() {
            PRESSED.locked().insert(player.uuid(), now());
        }
        Ok(())
    });
    let _ = PRESSES.set(token);
}

/// From the library's `client_tick_post`: each press of the special ability key, sent to the server. A mod's own
/// mapping is read from its clicks (`consume_click`): `key_mapping_pre` tells only vanilla's.
pub fn client_tick(host: &mut dyn ClientHost) {
    while host.consume_click(crate::keys::MOD_ID, crate::keys::ABILITY) {
        if let Some(token) = PRESSES.get() {
            let _ = token.send(
                host,
                &AbilityPress {
                    key: crate::keys::ABILITY.into(),
                },
            );
        }
    }
}

/// From the ridden creature's behaviour: whether its rider `player` pressed the special ability key in the last half
/// second; the press is taken once.
pub fn ability(player: u128) -> bool {
    taken(player, now())
}

fn taken(player: u128, at: u64) -> bool {
    PRESSED
        .locked()
        .remove(&player)
        .is_some_and(|pressed| at.saturating_sub(pressed) < PRESS_FOR)
}

/// From the creature's tick, before its behaviours: its rider now, if a player rides it.
pub fn read(host: &dyn ServerHost, id: u32) {
    let rider = host
        .entity(id)
        .and_then(|e| e.passengers(host))
        .and_then(|passengers| passengers.into_iter().next())
        .and_then(|first| {
            let player = host
                .players()
                .server_players()
                .into_iter()
                .find(|p| p.entity().id() == first.id())?;
            let flags = KEYS.locked().get(&player.uuid()).copied().unwrap_or(0);
            let yaw = player.entity().rotation(host)?[0];
            let axis = |plus: i32, minus: i32| {
                f32::from(i8::from(flags & plus != 0)) - f32::from(i8::from(flags & minus != 0))
            };
            Some(Rider {
                player: player.uuid(),
                yaw,
                forward: axis(FORWARD, BACKWARD),
                strafe: axis(LEFT, RIGHT),
                jumping: flags & JUMP != 0,
                descend: flags & (SNEAK | SPRINT) != 0,
            })
        });
    let mut riders = RIDERS.locked();
    match rider {
        Some(r) => riders.insert(id, r),
        None => riders.remove(&id),
    };
}

/// Its rider this tick, if any.
pub fn of(id: u32) -> Option<Rider> {
    RIDERS.locked().get(&id).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_make_the_rider_s_axes() {
        heard(7, FORWARD | LEFT | SNEAK, true);
        let flags = KEYS.locked()[&7];
        assert_eq!(flags & FORWARD, FORWARD);
        assert_eq!(flags & (SNEAK | SPRINT), SNEAK);
        heard(8, FORWARD, false);
        assert!(!KEYS.locked().contains_key(&8));
        left(7);
        assert!(!KEYS.locked().contains_key(&7));
    }

    #[test]
    fn a_press_is_taken_once_and_only_while_fresh() {
        PRESSED.locked().insert(9, 1_000);
        assert!(taken(9, 1_200));
        assert!(!taken(9, 1_200), "taken once");
        PRESSED.locked().insert(9, 1_000);
        assert!(!taken(9, 1_000 + PRESS_FOR), "too old");
    }
}
