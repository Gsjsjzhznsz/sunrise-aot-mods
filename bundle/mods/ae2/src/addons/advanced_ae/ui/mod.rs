//! Reaction Chamber client UI: the screen, its directional-output panel and the `NET_RC` handler.

mod screen;
mod sides;

use crate::addons::advanced_ae::wire::{NET_RC, REACTION_CHAMBER_MENU, TANK_IN, TANK_OUT, decode_tanks};
use crate::api::menu::PROTOCOL;
use mod_api::*;
use std::sync::{Arc, Mutex};

/// The open screen's fluid ids, indexed by `TANK_OUT` and `TANK_IN`.
type Fluids = [Option<String>; 2];

// Outlives the screen's factory: the payload for an opening may arrive before its screen is built.
static FLUIDS: Mutex<Fluids> = Mutex::new([None, None]);

fn fluids() -> Fluids {
    FLUIDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn receive_tanks(bytes: &[u8]) -> Result<(), PayloadHandleError> {
    let (input, output) = std::str::from_utf8(bytes)
        .ok()
        .and_then(decode_tanks)
        .ok_or_else(|| PayloadHandleError::Failed(format!("{NET_RC}: malformed tank payload")))?;
    let mut fluids = FLUIDS.lock().unwrap_or_else(|e| e.into_inner());
    fluids[TANK_IN] = input;
    fluids[TANK_OUT] = output;
    Ok(())
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        receive_tanks(&payload.0)
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = r.register_menu_screen(REACTION_CHAMBER_MENU, Arc::new(screen::menu_screen)) {
        panic!("advanced_ae: register_menu_screen {REACTION_CHAMBER_MENU}: {e}");
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_to_client(PayloadId(NET_RC.into()), Some(Arc::new(FromServer)));
}

pub(crate) fn client_forget() {
    *FLUIDS.lock().unwrap_or_else(|e| e.into_inner()) = [None, None];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::wire::encode_tanks;

    #[test]
    fn the_tank_payload_feeds_the_screen_state() {
        receive_tanks(encode_tanks(Some("minecraft:water"), None).as_bytes()).expect("decodes");
        assert_eq!(fluids()[TANK_IN].as_deref(), Some("minecraft:water"));
        assert_eq!(fluids()[TANK_OUT], None);
        receive_tanks(encode_tanks(None, Some("minecraft:lava")).as_bytes()).expect("decodes");
        assert_eq!(fluids()[TANK_IN], None);
        assert_eq!(fluids()[TANK_OUT].as_deref(), Some("minecraft:lava"));
        assert!(receive_tanks(b"no newline").is_err());
        assert!(receive_tanks(&[0xFF, b'\n']).is_err());
        assert_eq!(fluids()[TANK_OUT].as_deref(), Some("minecraft:lava"));
        client_forget();
        assert_eq!(fluids(), [None, None]);
    }
}
