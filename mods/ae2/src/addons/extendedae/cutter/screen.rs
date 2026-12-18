//! Upstream `GuiCircuitCutter` over `circuit_cutter.json`, and the payload that tells it the tank's fluid.

use super::menu::decode_tank;
use super::{
    BTN_AUTO_EXPORT, CARDS, CUTTER_MENU, D_FLAGS, D_PROGRESS, D_TANK_MB, FLAG_AUTO_EXPORT, INPUT, MAX_STEPS, NET_TANK, OUTPUT, SLOTS, TANK_MB,
};
use crate::api::menu::{PROTOCOL, side_panel, state_button, translate};
use mod_api::*;
use std::sync::{Arc, Mutex};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 170.0;
const BACKGROUND: &str = "extendedae:gui/circuit_cutter";
const AE2_ICONS: &str = "ae2:gui/states";
const TEXT: u32 = 0xFF40_4040;
const INPUT_AT: [f32; 2] = [28.0, 37.0];
const OUTPUT_AT: [f32; 2] = [109.0, 37.0];
const TANK: [f32; 4] = [46.0, 37.0, 16.0, 16.0];
const PROGRESS_BAR: [f32; 4] = [131.0, 36.0, 6.0, 18.0];
const PROGRESS_SOURCE: [f32; 2] = [178.0, 36.0];
const AUTO_EXPORT_BUTTON: [f32; 4] = [-18.0, 8.0, 16.0, 16.0];
const UPGRADE_ICON: [f32; 4] = [240.0, 208.0, 16.0, 16.0];

// Outlives the screen's factory: the payload for an opening may arrive before its screen is built.
static FLUID: Mutex<Option<String>> = Mutex::new(None);

fn fluid() -> Option<String> {
    FLUID.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn receive_tank(bytes: &[u8]) -> Result<(), PayloadHandleError> {
    let text = std::str::from_utf8(bytes).map_err(|_| PayloadHandleError::Failed(format!("{NET_TANK}: malformed tank payload")))?;
    *FLUID.lock().unwrap_or_else(|e| e.into_inner()) = decode_tank(text);
    Ok(())
}

pub(super) fn client_forget() {
    *FLUID.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        receive_tank(&payload.0)
    }
}

pub(super) fn register(r: &mut dyn Registrar) {
    if let Err(e) = r.register_menu_screen(CUTTER_MENU, Arc::new(menu_screen)) {
        panic!("extendedae: register_menu_screen {CUTTER_MENU}: {e}");
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_to_client(PayloadId(NET_TANK.into()), Some(Arc::new(FromServer)));
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn offset(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn value(data: &[i32], slot: usize) -> i32 {
    data.get(slot).copied().unwrap_or(0)
}

fn auto_export(data: &[i32]) -> bool {
    value(data, D_FLAGS) & FLAG_AUTO_EXPORT != 0
}

/// Menu order: the container's slots, then the player's three rows and the hotbar.
fn slot_position(slot: usize) -> [f32; 2] {
    if slot == INPUT {
        INPUT_AT
    } else if slot == OUTPUT {
        OUTPUT_AT
    } else if CARDS.contains(&slot) {
        [WIDTH + 10.0, 8.0 + 18.0 * (slot - CARDS.start) as f32]
    } else {
        let i = slot - SLOTS;
        let at = [8.0 + 18.0 * (i % 9) as f32, HEIGHT - 82.0 + 18.0 * (i / 9) as f32];
        if i < 27 { at } else { [at[0], at[1] + 4.0] }
    }
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..SLOTS).map(|i| Some(ScreenSlot { position: slot_position(i), no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// The tank's fluid in whole pixels of its 16, from the bottom.
fn fill_height(mb: i32) -> i32 {
    TANK[3] as i32 * mb.clamp(0, TANK_MB) / TANK_MB
}

/// The progress bar's height in whole pixels of its 18.
fn bar_height(progress: i32) -> i32 {
    PROGRESS_BAR[3] as i32 * progress.clamp(0, MAX_STEPS) / MAX_STEPS
}

fn amount_text(template: &str, mb: i32) -> String {
    template.replacen("%s", &mb.to_string(), 1).replacen("%s", &TANK_MB.to_string(), 1)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite(BACKGROUND, [0.0, 0.0, WIDTH, HEIGHT], offset(o, [0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.expatternprovider.circuit_cutter", "Circuit Slicer"), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, CARDS.len());
    for slot in CARDS {
        let [x, y] = slot_position(slot);
        d.sprite(AE2_ICONS, UPGRADE_ICON, offset(o, [x, y, 16.0, 16.0]), Some(0x66FF_FFFF));
    }
    let height = fill_height(value(data, D_TANK_MB)) as f32;
    if let (Some(id), true) = (fluid(), height > 0.0) {
        let [x, y, w, h] = offset(o, TANK);
        let _ = d.with_scissor([x, y + h - height, w, height], &mut |d| d.fluid(&id, [x, y], 16.0));
    }
    let height = bar_height(value(data, D_PROGRESS)) as f32;
    if height > 0.0 {
        let [x, y, w, h] = PROGRESS_BAR;
        let skipped = h - height;
        d.sprite(BACKGROUND, [PROGRESS_SOURCE[0], PROGRESS_SOURCE[1] + skipped, w, height], offset(o, [x, y + skipped, w, height]), None);
    }
    let icon = if auto_export(data) { [128.0, 96.0] } else { [112.0, 96.0] };
    state_button(d, o, [AUTO_EXPORT_BUTTON[0], AUTO_EXPORT_BUTTON[1]], icon);
}

fn click(at: [f32; 2]) -> Option<i32> {
    inside(at, AUTO_EXPORT_BUTTON).then_some(BTN_AUTO_EXPORT)
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let t = |key: &str, fallback: &str| translate(host, key, fallback);
    if inside(at, AUTO_EXPORT_BUTTON) {
        let state = if auto_export(data) {
            t("gui.tooltips.ae2.AutoExportOn", "Produced items will be auto-exported through any extraction side.")
        } else {
            t("gui.tooltips.ae2.AutoExportOff", "Produced items will be not be auto-exported.")
        };
        return vec![t("gui.tooltips.ae2.AutoExport", "Auto-Export"), format!("§7{state}")];
    }
    if inside(at, TANK) {
        let mb = value(data, D_TANK_MB);
        let amount = amount_text(&t("gui.expatternprovider.tank_amount", "%s mb / %s mb"), mb);
        return match fluid().filter(|_| mb > 0) {
            Some(id) => vec![host.fluid_name(&id), format!("§7{amount}")],
            None => vec![amount],
        };
    }
    if inside(at, PROGRESS_BAR) {
        return vec![format!("{}%", value(data, D_PROGRESS).clamp(0, MAX_STEPS) * 100 / MAX_STEPS)];
    }
    Vec::new()
}

fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.data, frame.origin))
            .with_click(|_host, frame, _right| click(frame.at))
            .with_tooltip(|host, frame, _slot, lines| {
                // A filled slot arrives with its item's lines, which stay as they are.
                if lines.is_empty() {
                    let own = tooltip(host, frame.data, frame.at);
                    lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

#[cfg(test)]
mod tests;
