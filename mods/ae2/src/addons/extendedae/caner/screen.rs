//! Upstream `GuiCaner` over `caner.json`: the tank, the container slot and the fill/empty mode button.

use super::logic::Tank;
use super::wire::{BTN_MODE, BTN_TANK, NET_CANER, decode_tank};
use crate::api::AmountFormat;
use crate::api::menu::{draw_key, key_name, translate};
use mod_api::*;
use std::sync::Mutex;

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 170.0;
const TEXT: u32 = 0xFF40_4040;
const TANK_AT: [f32; 2] = [46.0, 37.0];
const CONTAINER_AT: [f32; 2] = [109.0, 37.0];
const MODE_AT: [f32; 2] = [-18.0, 8.0];
const FILLED_ICON: [f32; 4] = [32.0, 16.0, 16.0, 16.0];
const BUCKET_ICON: [f32; 4] = [48.0, 16.0, 16.0, 16.0];

// Outlives the screen's factory: the payload for an opening may arrive before its screen is built.
static TANK: Mutex<Tank> = Mutex::new(None);

fn tank() -> Tank {
    TANK.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_tank(tank: Tank) {
    *TANK.lock().unwrap_or_else(|e| e.into_inner()) = tank;
}

fn receive(bytes: &[u8]) -> Result<(), PayloadHandleError> {
    let tank = std::str::from_utf8(bytes)
        .ok()
        .and_then(decode_tank)
        .ok_or_else(|| PayloadHandleError::Failed(format!("{NET_CANER}: malformed tank payload")))?;
    set_tank(tank);
    Ok(())
}

pub(super) struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        receive(&payload.0)
    }
}

pub(super) fn forget() {
    set_tank(None);
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: vec![Some(ScreenSlot { position: CONTAINER_AT, no_item_icon: None })],
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// Data slot 0 is the mode's ordinal.
fn emptying(data: &[i32]) -> bool {
    data.first() == Some(&1)
}

fn button_at(at: [f32; 2]) -> Option<i32> {
    if inside(at, square(MODE_AT)) {
        Some(BTN_MODE)
    } else if inside(at, square(TANK_AT)) {
        Some(BTN_TANK)
    } else {
        None
    }
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/caner", [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.expatternprovider.caner", "ME Caner"), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    if let Some((key, amount)) = tank() {
        draw_key(host, d, &key, point(TANK_AT), Some(&key.format_amount(amount, AmountFormat::SlotLargeFont)));
    }
    d.sprite("ae2:gui/states", [240.0, 240.0, 16.0, 16.0], place(square(MODE_AT)), None);
    d.sprite("extendedae:gui/nicons", if emptying(data) { BUCKET_ICON } else { FILLED_ICON }, place(square(MODE_AT)), None);
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Vec<String> {
    match button_at(at) {
        Some(BTN_MODE) => vec![if emptying(data) {
            translate(host, "gui.expatternprovider.caner.empty", "Empty Mode")
        } else {
            translate(host, "gui.expatternprovider.caner.fill", "Fill Mode")
        }],
        Some(BTN_TANK) => tank()
            .map(|(key, amount)| vec![key_name(host, &key), format!("§7{}", key.format_amount(amount, AmountFormat::Full))])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub(super) fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.data, frame.origin))
            .with_click(|_, frame, _right| button_at(frame.at))
            .with_tooltip(|host, frame, _slot, lines| {
                // A filled slot arrives with its item's lines, which stay as they are.
                if lines.is_empty() {
                    lines.extend(tooltip(host, frame.data, frame.at).into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::extendedae::caner::wire::encode_tank;
    use crate::api::AeKey;

    #[test]
    fn the_container_slot_and_buttons_sit_where_upstream_puts_them() {
        let l = layout();
        assert_eq!(l.slots.len(), 1);
        assert_eq!(l.slots[0].as_ref().map(|s| s.position), Some([109.0, 37.0]));
        assert_eq!((l.width, l.height, l.inventory_y), (176.0, 170.0, 88.0));
        assert_eq!(button_at([54.0, 45.0]), Some(BTN_TANK));
        assert_eq!(button_at([-10.0, 16.0]), Some(BTN_MODE));
        assert_eq!(button_at([117.0, 45.0]), None);
    }

    #[test]
    fn the_payload_feeds_the_screen_and_forget_drops_it() {
        let water = Some((AeKey::fluid("minecraft:water", ""), 1000));
        receive(encode_tank(&water).as_bytes()).expect("decodes");
        assert_eq!(tank(), water);
        assert!(receive(&[0xFF]).is_err());
        assert_eq!(tank(), water);
        forget();
        assert_eq!(tank(), None);
    }
}
