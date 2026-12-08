//! The M3 device screens (11-misc-items.md "Screen" paragraphs, 13-screens "Second pass screens"): the entity sensors
//! (308 x 260, the grinder's filter editor in another place), the flow gates (176 x 166), the sky controller
//! (200 x 132) and the charging station (218 x 215). Buttons go as menu button ids, checked on the server (Q26); the
//! gates' typed numbers go by the `sunnyevolution:device_value` payload.

use super::devices::{self as dev, CHARGER_MENU, ENERGY_GATE_MENU, FLUID_GATE_MENU, SENSOR_MENU, ADVANCED_SENSOR_MENU};
use super::sky;
use super::util::*;
use crate::logic::devices::{self as dv, HolderMode, SkyAction};
use crate::logic::Pos;
use mod_api::*;
use std::sync::{Arc, Mutex};

const VALUE_CHANNEL: &str = "sunnyevolution:device_value";

pub(crate) struct Menus;

pub(crate) fn register(r: &mut dyn Registrar) {
    for menu in [SENSOR_MENU, ADVANCED_SENSOR_MENU, ENERGY_GATE_MENU, FLUID_GATE_MENU, sky::MENU, CHARGER_MENU] {
        r.menu_part(menu, Menus);
        let _ = r.register_menu_screen(menu, Arc::new(create));
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(VALUE_CHANNEL.into()), Arc::new(ValueIn));
}

#[mod_api::sunrise_part]
impl MenuPart for Menus {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.block.is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let Some(p) = event.context.pos else { return };
        let uuid = event.context.player;
        let id = event.context.id;
        let menu = event.menu;
        let block = event.block.unwrap_or("").to_owned();
        // An Item node's sample is the stack on the cursor (read here, on the server).
        let sample = if (menu == SENSOR_MENU || menu == ADVANCED_SENSOR_MENU) && id & super::machines::B_FILTER != 0 && (id >> 20) & 0xFF == 8 {
            dev::sample_of(&*event.subject.host(), &*event.carried)
        } else {
            None
        };
        if menu == CHARGER_MENU && id & super::config_ui::SLOT_OP != 0 {
            let host = event.subject.host();
            super::config_ui::slot_op(host, uuid, id, event.carried);
            return;
        }
        let changed = tick_on_fields(&mut event.subject, |host, _, entity| {
            let Some(level) = host.player(uuid).and_then(|pl| pl.level(&*host)) else { return };
            match menu {
                SENSOR_MENU | ADVANCED_SENSOR_MENU => dev::sensor_button(&mut entity.nbt, &block, id, sample),
                CHARGER_MENU => dev::charger_button(&mut entity.nbt, id),
                sky::MENU => sky::button(host, uuid, level, &mut entity.nbt, id),
                _ => {}
            }
        });
        if changed && let Some(handle) = event.subject.with_view(|view| view.handle()) {
            let _ = handle.sync(event.subject.host());
        }
        if changed && let Some((level, at)) = event.subject.with_view(|view| (view.level(), view.position())) {
            // A sleeping block's tick shows the new settings (`sleep`).
            super::sleep::wake(event.subject.host(), level, at);
        }
        let _ = p;
    }

    /// The holders take one energy item each (a non-energy item the server does not know yet is put back out by the
    /// station's tick).
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != CHARGER_MENU || event.container != MenuContainer::Main || event.slot >= 4 {
            return;
        }
        event.max_stack = 1;
        event.may_place = dev::known_energy_item(event.stack.item()).unwrap_or(true);
    }
}

// ---- The value payload (flow gates) ------------------------------------------------------------------------------

struct ValueIn;

impl IPayloadHandler for ValueIn {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let b = &payload.0;
        if b.len() != 29 {
            return Ok(());
        }
        let rd = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let at = [rd(0), rd(4), rd(8)];
        let which = b[12] as i32;
        let mut v = [0u8; 16];
        v.copy_from_slice(&b[13..29]);
        let value = i128::from_le_bytes(v);
        if which > 1 {
            return Ok(());
        }
        let _ = apply_value(host, uuid, at, which, value);
        Ok(())
    }
}

/// The server's half: the sender has a gate screen open, stands within 8 blocks of the gate, and the value is clamped.
fn apply_value(host: &mut dyn ServerHost, uuid: u128, at: [i32; 3], which: i32, value: i128) -> Option<()> {
    let pl = host.player(uuid)?;
    let open = pl.container_menu(&*host).and_then(|m| m.kind(&*host).flatten())?;
    if open != ENERGY_GATE_MENU && open != FLUID_GATE_MENU {
        return None;
    }
    let level = pl.level(&*host)?;
    let pp = pl.entity().position(&*host)?;
    let c = centre(pos(at));
    if (c[0] - pp[0]).powi(2) + (c[1] - pp[1]).powi(2) + (c[2] - pp[2]).powi(2) > 64.0 {
        return None;
    }
    let block = level.block(&*host, at).and_then(|b| b.id(&*host).map(str::to_owned))?;
    if block != dev::ENERGY_GATE && block != dev::FLUID_GATE {
        return None;
    }
    let e = host.block_entity(level, at)?;
    let mut nbt = e.data(&*host)?;
    dev::gate_set(&mut nbt, &block, which, value);
    let _ = e.replace_data(host, nbt);
    let _ = e.sync(host);
    super::sleep::wake(host, level, at);
    Some(())
}

// ---- Drawing helpers ---------------------------------------------------------------------------------------------------

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn abs(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], label: &str, active: bool, mouse: [f32; 2]) {
    widget_button(draw, abs(o, r), label, active, active && inside(r, mouse));
}

fn t(host: &dyn ClientHost, key: &str, english: &str) -> String {
    lang(host, key, english)
}

fn t1(host: &dyn ClientHost, key: &str, english: &str, a: &str) -> String {
    t(host, key, english).replace("%1$s", a).replace("%%", "%")
}

fn shift(host: &dyn ClientHost) -> bool {
    host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift")
}

fn text_colour() -> u32 {
    if super::config_ui::light() { 0xFF40_4040 } else { 0xFFE0_E0E0 }
}

fn theme_button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4]) {
    let light = super::config_ui::light();
    draw.fill(abs(o, r), if light { 0xFF30_3030 } else { 0xFFD0_D0D0 });
    draw.fill([o[0] + r[0] + 2.0, o[1] + r[1] + 2.0, r[2] - 4.0, r[3] - 4.0], if light { 0xFFD0_D0D0 } else { 0xFF30_3030 });
}

/// A vertical energy bar (13 "Energy bar"): red fill from the bottom.
fn energy_bar(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], f: f64, grey: bool) {
    draw.fill(abs(o, r), 0xFF10_1010);
    draw.fill([o[0] + r[0] + 1.0, o[1] + r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF30_3030);
    if grey {
        return;
    }
    let h = ((r[3] - 2.0) as f64 * f.clamp(0.0, 1.0)) as f32;
    draw.fill([o[0] + r[0] + 1.0, o[1] + r[1] + r[3] - 1.0 - h, r[2] - 2.0, h], 0xFFD0_2020);
    if h > 1.0 {
        draw.fill([o[0] + r[0] + 1.0, o[1] + r[1] + r[3] - 1.0 - h, r[2] - 2.0, 1.0], 0xFFFF_6060);
    }
}

/// The energy bar's tooltip: scientific, exact with Shift.
fn energy_tip(host: &dyn ClientHost, stored: i64, cap: i64, lines: &mut Vec<(Text, u32)>) {
    let (a, b) = if shift(host) {
        (crate::logic::energy::grouped(&stored.to_string()), crate::logic::energy::grouped(&cap.to_string()))
    } else {
        (crate::logic::energy::short(stored as f64), crate::logic::energy::short(cap as f64))
    };
    lines.push((Text::literal(t(host, "gui.sunnyevolution.energy.stored", "%1$s / %2$s E").replace("%1$s", &a).replace("%2$s", &b)), u32::MAX));
    if !shift(host) {
        lines.push((Text::literal(t(host, "gui.sunnyevolution.energy.shift", "Hold Shift for the exact numbers")), 0xFF80_8080));
    }
}

fn slot_frame(draw: &mut dyn DrawContext, o: [f32; 2], at: [f32; 2]) {
    draw.fill([o[0] + at[0] - 1.0, o[1] + at[1] - 1.0, 18.0, 18.0], 0xFF37_3737);
    draw.fill([o[0] + at[0], o[1] + at[1], 17.0, 17.0], 0xFFFF_FFFF);
    draw.fill([o[0] + at[0], o[1] + at[1], 16.0, 16.0], 0xFF8B_8B8B);
}

fn inventory_frames(draw: &mut dyn DrawContext, o: [f32; 2], x: f32, y: f32) {
    for row in 0..3 {
        for col in 0..9 {
            slot_frame(draw, o, [x + col as f32 * 18.0, y + row as f32 * 18.0]);
        }
    }
    for col in 0..9 {
        slot_frame(draw, o, [x + col as f32 * 18.0, y + 58.0]);
    }
}

fn click_sound(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.3), 0);
}

// ---- Screens -----------------------------------------------------------------------------------------------------------

const SENSOR_W: f32 = 308.0;
const SENSOR_H: f32 = 260.0;
const SENSOR_INV: [f32; 2] = [73.0, 179.0];
const SENSOR_BAR: [f32; 4] = [6.0, 18.0, 14.0, 122.0];
const SENSOR_THEME: [f32; 4] = [294.0, 4.0, 8.0, 8.0];
const CTRL_Y: f32 = 144.0;

const GATE_THEME: [f32; 4] = [164.0, 4.0, 8.0, 8.0];
const GATE_FIELDS: [[f32; 4]; 2] = [[8.0, 28.0, 100.0, 14.0], [8.0, 56.0, 100.0, 14.0]];
const GATE_APPLY: [[f32; 4]; 2] = [[110.0, 28.0, 59.0, 14.0], [110.0, 56.0, 59.0, 14.0]];

const SKY_W: f32 = 200.0;
const SKY_H: f32 = 132.0;
const SKY_BAR: [f32; 4] = [6.0, 6.0, 14.0, 120.0];
const SKY_TABS: [[f32; 4]; 2] = [[26.0, 6.0, 56.0, 14.0], [84.0, 6.0, 56.0, 14.0]];
const SKY_RS: [f32; 4] = [158.0, 6.0, 14.0, 14.0];
const SKY_THEME: [f32; 4] = [186.0, 4.0, 8.0, 8.0];
const SKY_PANEL: [f32; 4] = [24.0, 24.0, 172.0, 102.0];

const CHG_W: f32 = 218.0;
const CHG_H: f32 = 215.0;
const CHG_INV: [f32; 2] = [48.0, 132.0];
const CHG_SLOTS: [[f32; 2]; 4] = [[43.0, 34.0], [83.0, 34.0], [123.0, 34.0], [163.0, 34.0]];
const CHG_BALANCE: [f32; 4] = [190.0, 32.0, 20.0, 20.0];
const CHG_REDSTONE: [f32; 4] = [186.0, 3.0, 14.0, 14.0];
const CHG_THEME: [f32; 4] = [204.0, 6.0, 8.0, 8.0];
/// Armour (feet..head) and offhand, screen slots 36..40 (`config_ui::slot_op`).
const CHG_ARMOUR: [[f32; 2]; 5] = [[26.0, 190.0], [26.0, 168.0], [26.0, 150.0], [26.0, 132.0], [8.0, 190.0]];

fn mode_rect(k: usize) -> [f32; 4] {
    [CHG_SLOTS[k][0], 14.0, 16.0, 16.0]
}

fn holder_bar(k: usize) -> [f32; 4] {
    [CHG_SLOTS[k][0] + 3.0, 56.0, 10.0, 44.0]
}

fn slot(at: [f32; 2]) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: at, no_item_icon: None })
}

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let menu: &'static str = match open.menu {
        SENSOR_MENU => SENSOR_MENU,
        ADVANCED_SENSOR_MENU => ADVANCED_SENSOR_MENU,
        ENERGY_GATE_MENU => ENERGY_GATE_MENU,
        FLUID_GATE_MENU => FLUID_GATE_MENU,
        sky::MENU => sky::MENU,
        CHARGER_MENU => CHARGER_MENU,
        _ => return None,
    };
    let p = open.pos.map(pos);
    let layout = match menu {
        SENSOR_MENU | ADVANCED_SENSOR_MENU => MenuScreenLayout { width: SENSOR_W, height: SENSOR_H, slots: Vec::new(), inventory_x: SENSOR_INV[0], inventory_y: SENSOR_INV[1], own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        ENERGY_GATE_MENU | FLUID_GATE_MENU => MenuScreenLayout { width: 176.0, height: 166.0, slots: Vec::new(), inventory_x: 8.0, inventory_y: 84.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        sky::MENU => MenuScreenLayout { width: SKY_W, height: SKY_H, slots: Vec::new(), inventory_x: 20.0, inventory_y: 40.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        _ => MenuScreenLayout { width: CHG_W, height: CHG_H, slots: CHG_SLOTS.iter().map(|s| slot(*s)).collect(), inventory_x: CHG_INV[0], inventory_y: CHG_INV[1], own_labels: true, own_background: true, ..MenuScreenLayout::default() },
    };
    {
        let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
        *g = GateUi { pos: p.map(arr), ..GateUi::default() };
    }
    Some(MenuScreen::new(layout)
        .with_draw(move |host, frame, draw| draw_screen(host, menu, p, frame.data, draw, frame.origin, frame.at))
        .with_click(move |host, frame, right| click_screen(host, menu, p, frame.data, frame.at, right))
        .with_tooltip(move |host, frame, _slot, lines| tooltip_screen(host, menu, frame.data, frame.at, lines)))
}

fn draw_screen(host: &dyn ClientHost, menu: &'static str, p: Option<Pos>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    match menu {
        SENSOR_MENU | ADVANCED_SENSOR_MENU => draw_sensor(host, menu, p, data, draw, o, mouse),
        ENERGY_GATE_MENU | FLUID_GATE_MENU => draw_gate(host, menu, data, draw, o, mouse),
        sky::MENU => draw_sky(host, data, draw, o, mouse),
        _ => draw_charger(host, data, draw, o, mouse),
    }
}

fn click_screen(host: &dyn ClientHost, menu: &'static str, p: Option<Pos>, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    let b = match menu {
        SENSOR_MENU | ADVANCED_SENSOR_MENU => click_sensor(host, menu, p, at, right),
        ENERGY_GATE_MENU | FLUID_GATE_MENU => click_gate(host, data, at),
        sky::MENU => click_sky(host, data, at),
        _ => click_charger(host, at, right),
    };
    if b.is_some() {
        click_sound(host);
    }
    b
}

fn tooltip_screen(host: &dyn ClientHost, menu: &'static str, data: &[i32], at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    match menu {
        SENSOR_MENU | ADVANCED_SENSOR_MENU => {
            if super::grinder_ui::covers_for(menu, at) {
                return;
            }
            if inside(SENSOR_BAR, at) && data.len() > dev::DS_SIGNAL {
                energy_tip(host, read_i64(data, dev::DS_E), dv::SENSOR_STORE, lines);
            }
            if !super::grinder_ui::large_view() {
                for (k, (key, english)) in SENSOR_TIPS.iter().enumerate() {
                    if inside(ctrl_rect(k), at) {
                        lines.push((Text::literal(t(host, key, english)), u32::MAX));
                    }
                }
            }
        }
        ENERGY_GATE_MENU | FLUID_GATE_MENU => {
            let w = gate_flow_width(host, menu, data);
            if inside([168.0 - w, 72.0, w, 10.0], at) {
                lines.push((Text::literal(t(host, "gui.sunnyevolution.flow_gate.flow_tip", "The flow moves between the low and high values as the redstone signal goes from 0 to 15")), u32::MAX));
            }
        }
        sky::MENU => {
            if inside(SKY_BAR, at) && data.len() > sky::D_PHASE {
                energy_tip(host, read_i64(data, sky::D_E), dv::SKY_STORE, lines);
            }
            if inside(SKY_RS, at) {
                lines.push((Text::literal(t(host, "gui.sunnyevolution.sky.redstone_tip", "Configure redstone: the action a redstone signal starts")), u32::MAX));
            }
        }
        _ => {
            if data.len() < dev::DC_DATA {
                return;
            }
            for k in 0..4 {
                if inside(mode_rect(k), at) {
                    let m = HolderMode::from_index(data[dev::DC_MODES + k]);
                    lines.push((Text::literal(t(host, &format!("gui.sunnyevolution.charger.mode.{}", m.key()), MODE_NAMES[m as usize])), u32::MAX));
                    lines.push((Text::literal(t(host, &format!("gui.sunnyevolution.charger.mode_tip.{}", m.key()), MODE_TIPS[m as usize])), 0xFFA0_A0A0));
                }
                if inside(holder_bar(k), at) && data[dev::DC_ENERGY_ITEMS] & (1 << k) != 0 {
                    energy_tip(host, read_i64(data, k * 8), read_i64(data, k * 8 + 4), lines);
                }
            }
            if inside(CHG_BALANCE, at) {
                let balanced = data[dev::DC_BALANCED] != 0;
                let (key, english) = if balanced { ("gui.sunnyevolution.charger.balanced", "Balanced") } else { ("gui.sunnyevolution.charger.sequential", "Sequential") };
                lines.push((Text::literal(t(host, key, english)), u32::MAX));
                lines.push((Text::literal(t(host, "gui.sunnyevolution.charger.balance_tip", "Sequential: energy coming in fills the holders in turn (N, E, S, W). Balanced: each holder takes at most a quarter of it.")), 0xFFA0_A0A0));
            }
            if inside(CHG_REDSTONE, at) {
                let r = ["always", "with_signal", "without_signal"][data[dev::DC_REDSTONE].clamp(0, 2) as usize];
                let english = ["Always active", "Active with a redstone signal", "Active without a redstone signal"][data[dev::DC_REDSTONE].clamp(0, 2) as usize];
                lines.push((Text::literal(t(host, &format!("gui.sunnyevolution.redstone.{r}"), english)), u32::MAX));
            }
        }
    }
}

// Entity sensors --------------------------------------------------------------------------------------------------

const SENSOR_TIPS: [(&str, &str); 5] = [
    ("gui.sunnyevolution.sensor.range_tip", "How far it looks, in blocks. A larger range costs more energy per scan."),
    ("gui.sunnyevolution.sensor.min_tip", "Entities needed for a signal of 1"),
    ("gui.sunnyevolution.sensor.max_tip", "Entities needed for a signal of 15"),
    ("gui.sunnyevolution.sensor.rate_tip", "Ticks between scans"),
    ("gui.sunnyevolution.sensor.mode_tip", "Pulse: a 2-tick pulse after each scan. Constant: the signal stays until the next scan."),
];

/// Control k's whole area (label and value row).
fn ctrl_rect(k: usize) -> [f32; 4] {
    [24.0 + k as f32 * 56.0, CTRL_Y, 54.0, 24.0]
}

fn draw_sensor(host: &dyn ClientHost, menu: &'static str, p: Option<Pos>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let theme = super::config_ui::theme_dir();
    // The inventory plate under the panel, then the panel.
    draw.sprite(&format!("sunnyevolution:gui/{theme}/flow_gate"), [0.0, 80.0, 176.0, 86.0], [o[0] + 66.0, o[1] + 174.0, 176.0, 86.0], None);
    draw.sprite(&format!("sunnyevolution:gui/{theme}/entity_sensor"), [0.0, 0.0, SENSOR_W, 180.0], [o[0], o[1], SENSOR_W, 180.0], None);
    inventory_frames(draw, o, SENSOR_INV[0], SENSOR_INV[1]);
    let tc = text_colour();
    let title = if menu == ADVANCED_SENSOR_MENU { t(host, "block.sunnyevolution.advanced_entity_sensor", "Advanced Entity Sensor") } else { t(host, "block.sunnyevolution.entity_sensor", "Entity Sensor") };
    draw.text(&title, [o[0] + 24.0, o[1] + 5.0], tc, false);
    draw.text(&t(host, "container.inventory", "Inventory"), [o[0] + SENSOR_INV[0], o[1] + 169.0], tc, false);
    theme_button(draw, o, SENSOR_THEME);
    if data.len() > dev::DS_SIGNAL {
        let e = read_i64(data, dev::DS_E);
        energy_bar(draw, o, SENSOR_BAR, e as f64 / dv::SENSOR_STORE as f64, false);
        if !super::grinder_ui::large_view() {
            let values = [data[dev::DS_RANGE], data[dev::DS_MIN], data[dev::DS_MAX], data[dev::DS_RATE]];
            let labels = [("gui.sunnyevolution.sensor.range", "Range"), ("gui.sunnyevolution.sensor.min", "Min"), ("gui.sunnyevolution.sensor.max", "Max"),
                          ("gui.sunnyevolution.sensor.rate", "Rate")];
            for k in 0..5 {
                let r = ctrl_rect(k);
                let label = if k < 4 { t(host, labels[k].0, labels[k].1) } else { t(host, "gui.sunnyevolution.sensor.mode", "Mode") };
                let w = draw.text_width(&label);
                draw.text(&label, [o[0] + r[0] + (r[2] - w) / 2.0, o[1] + r[1]], tc, false);
                if k < 4 {
                    button(draw, o, [r[0], r[1] + 10.0, 12.0, 12.0], "-", true, mouse);
                    button(draw, o, [r[0] + 42.0, r[1] + 10.0, 12.0, 12.0], "+", true, mouse);
                    let v = values[k].to_string();
                    let vw = draw.text_width(&v);
                    draw.text(&v, [o[0] + r[0] + 27.0 - vw / 2.0, o[1] + r[1] + 12.0], tc, false);
                } else {
                    let mode = if data[dev::DS_PULSE] != 0 { t(host, "gui.sunnyevolution.sensor.pulse", "Pulse") } else { t(host, "gui.sunnyevolution.sensor.constant", "Constant") };
                    button(draw, o, [r[0], r[1] + 10.0, 54.0, 12.0], &mode, true, mouse);
                }
            }
            let sig = t1(host, "gui.sunnyevolution.sensor.signal", "Signal: %1$s", &data[dev::DS_SIGNAL].to_string());
            draw.text(&sig, [o[0] + 300.0 - draw.text_width(&sig), o[1] + 169.0], tc, false);
        }
    }
    super::grinder_ui::draw_for(menu, host, p, draw, o, mouse);
}

fn click_sensor(host: &dyn ClientHost, menu: &'static str, p: Option<Pos>, at: [f32; 2], right: bool) -> Option<i32> {
    if let Some(b) = super::grinder_ui::click_for(menu, host, p, at, right) {
        return Some(b);
    }
    if super::grinder_ui::covers_for(menu, at) {
        return None;
    }
    if inside(SENSOR_THEME, at) {
        click_sound(host);
        super::config_ui::toggle_theme();
        return None;
    }
    let sh = if shift(host) { dev::B_SHIFT } else { 0 };
    for k in 0..5 {
        let r = ctrl_rect(k);
        if k < 4 {
            if inside([r[0], r[1] + 10.0, 12.0, 12.0], at) {
                return Some(k as i32 | sh);
            }
            if inside([r[0] + 42.0, r[1] + 10.0, 12.0, 12.0], at) {
                return Some(4 + k as i32 | sh);
            }
        } else if inside([r[0], r[1] + 10.0, 54.0, 12.0], at) {
            return Some(dev::B_MODE);
        }
    }
    None
}

// Flow gates ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct GateUi {
    pos: Option<[i32; 3]>,
    text: [String; 2],
    shown: [i64; 2],
    synced: bool,
    focus: Option<usize>,
    pending: Vec<([i32; 3], u8, i128)>,
}

static GATE: Mutex<GateUi> = Mutex::new(GateUi { pos: None, text: [String::new(), String::new()], shown: [0; 2], synced: false, focus: None, pending: Vec::new() });

fn gate_unit(host: &dyn ClientHost, menu: &str) -> String {
    if menu == FLUID_GATE_MENU { t(host, "gui.sunnyevolution.flow_gate.mb", "mB/t") } else { t(host, "gui.sunnyevolution.flow_gate.e", "E/t") }
}

fn gate_flow_text(host: &dyn ClientHost, menu: &str, data: &[i32]) -> String {
    let flow = if data.len() > dev::DG_FLOW + 3 { read_i64(data, dev::DG_FLOW) } else { 0 };
    t(host, "gui.sunnyevolution.flow_gate.flow", "Flow: %1$s %2$s").replace("%1$s", &dv::flow_text(flow)).replace("%2$s", &gate_unit(host, menu))
}

fn gate_flow_width(host: &dyn ClientHost, menu: &str, data: &[i32]) -> f32 {
    // A rough width (no draw context in the tooltip): 6 GUI pixels a character.
    gate_flow_text(host, menu, data).chars().count() as f32 * 6.0
}

fn draw_gate(host: &dyn ClientHost, menu: &'static str, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let theme = super::config_ui::theme_dir();
    draw.sprite(&format!("sunnyevolution:gui/{theme}/flow_gate"), [0.0, 0.0, 176.0, 166.0], [o[0], o[1], 176.0, 166.0], None);
    inventory_frames(draw, o, 8.0, 84.0);
    let tc = text_colour();
    let title = if menu == FLUID_GATE_MENU { t(host, "block.sunnyevolution.fluid_flow_gate", "Fluid Flow Gate") } else { t(host, "block.sunnyevolution.energy_flow_gate", "Energy Flow Gate") };
    let w = draw.text_width(&title);
    draw.text(&title, [o[0] + (176.0 - w) / 2.0, o[1] + 5.0], tc, false);
    theme_button(draw, o, GATE_THEME);
    let values = if data.len() > dev::DG_FLOW + 3 { [read_i64(data, dev::DG_HIGH), read_i64(data, dev::DG_LOW)] } else { [0, 0] };
    let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    // The fields follow the stored values whenever they change.
    for k in 0..2 {
        if !g.synced || g.shown[k] != values[k] {
            g.shown[k] = values[k];
            g.text[k] = values[k].to_string();
        }
    }
    g.synced = data.len() > dev::DG_FLOW;
    let labels = [(t(host, "gui.sunnyevolution.flow_gate.high", "Signal high"), 0xFFFF_5555u32), (t(host, "gui.sunnyevolution.flow_gate.low", "Signal low"), 0xFFAA_0000u32)];
    let tick = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) / 500) % 2 == 0;
    for k in 0..2 {
        draw.text(&labels[k].0, [o[0] + 8.0, o[1] + GATE_FIELDS[k][1] - 10.0], labels[k].1, false);
        let r = abs(o, GATE_FIELDS[k]);
        let focused = g.focus == Some(k);
        draw.fill(r, if focused { 0xFFFF_FFFF } else { 0xFFA0_A0A0 });
        draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], 0xFF00_0000);
        let mut shown = if g.text[k].is_empty() && !focused { "0".to_owned() } else { g.text[k].clone() };
        if focused && tick {
            shown.push('_');
        }
        while shown.chars().count() > 1 && draw.text_width(&shown) > r[2] - 6.0 {
            shown.remove(0);
        }
        draw.text(&shown, [r[0] + 4.0, r[1] + 3.0], 0xFFE0_E0E0, true);
        button(draw, o, GATE_APPLY[k], &t(host, "gui.sunnyevolution.flow_gate.apply", "Apply"), true, mouse);
    }
    drop(g);
    let flow = gate_flow_text(host, menu, data);
    draw.text(&flow, [o[0] + 168.0 - draw.text_width(&flow), o[1] + 73.0], tc, false);
    draw.text(&t(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 73.0], tc, false);
}

fn click_gate(host: &dyn ClientHost, _data: &[i32], at: [f32; 2]) -> Option<i32> {
    let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    if inside(GATE_THEME, at) {
        drop(g);
        click_sound(host);
        super::config_ui::toggle_theme();
        return None;
    }
    for k in 0..2 {
        if inside(GATE_FIELDS[k], at) {
            g.focus = Some(k);
            return None;
        }
        if inside(GATE_APPLY[k], at) {
            let v: i128 = if g.text[k].is_empty() { 0 } else { g.text[k].parse().unwrap_or(i128::MAX) };
            if let Some(p) = g.pos {
                g.pending.push((p, k as u8, v));
            }
            g.focus = None;
            drop(g);
            click_sound(host);
            return None;
        }
    }
    g.focus = None;
    None
}

/// Digits typed into the focused gate field (others ignored). True when it took the character.
pub(crate) fn char_typed(c: char) -> bool {
    let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(k) = g.focus else { return false };
    if c.is_ascii_digit() && g.text[k].len() < 19 {
        g.text[k].push(c);
    }
    true
}

/// Backspace / Enter / Escape in the focused gate field. True when consumed.
pub(crate) fn key_pressed(key: &str) -> bool {
    let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(k) = g.focus else { return false };
    match key {
        "key.keyboard.backspace" => {
            g.text[k].pop();
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
            let v: i128 = if g.text[k].is_empty() { 0 } else { g.text[k].parse().unwrap_or(i128::MAX) };
            if let Some(p) = g.pos {
                g.pending.push((p, k as u8, v));
            }
            g.focus = None;
        }
        "key.keyboard.escape" => g.focus = None,
        _ => {}
    }
    true
}

// Sky controller ------------------------------------------------------------------------------------------------------

static SKY_PANEL_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const WEATHER_BUTTONS: [(SkyAction, &str); 3] = [(SkyAction::Clear, "Clear skies"), (SkyAction::Rain, "Rain"), (SkyAction::Storm, "Storm")];
const TIME_BUTTONS: [(SkyAction, &str); 8] = [
    (SkyAction::Sunrise, "Sunrise"), (SkyAction::Noon, "Noon"), (SkyAction::Sunset, "Sunset"), (SkyAction::Moonrise, "Moonrise"),
    (SkyAction::Midnight, "Midnight"), (SkyAction::Moonset, "Moonset"), (SkyAction::Skip24, "Skip 24 hours"), (SkyAction::Stop, "Stop"),
];

fn action_label(host: &dyn ClientHost, a: SkyAction, english: &str) -> String {
    t(host, &format!("gui.sunnyevolution.sky.{}", a.key()), english)
}

fn weather_rect(i: usize) -> [f32; 4] {
    [26.0, 38.0 + i as f32 * 16.0, 110.0, 14.0]
}

fn time_rect(i: usize) -> [f32; 4] {
    [26.0 + (i % 2) as f32 * 86.0, 38.0 + (i / 2) as f32 * 16.0, 84.0, 14.0]
}

fn rs_rect(i: usize) -> [f32; 4] {
    [SKY_PANEL[0] + 4.0 + (i % 2) as f32 * 84.0, SKY_PANEL[1] + 16.0 + (i / 2) as f32 * 16.0, 80.0, 14.0]
}

fn english_of(a: SkyAction) -> &'static str {
    WEATHER_BUTTONS.iter().chain(TIME_BUTTONS.iter()).find(|(x, _)| *x == a).map_or("", |(_, e)| e)
}

fn hide_player_slots(host: &dyn ClientHost) {
    for s in 0..36 {
        if host.screen_slot(sky::MENU, s).is_some() {
            let _ = host.set_screen_slot(sky::MENU, s, None);
        }
    }
}

fn draw_sky(host: &dyn ClientHost, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    hide_player_slots(host);
    let theme = super::config_ui::theme_dir();
    draw.sprite(&format!("sunnyevolution:gui/{theme}/sky_controller"), [0.0, 0.0, SKY_W, SKY_H], [o[0], o[1], SKY_W, SKY_H], None);
    if data.len() <= sky::D_PHASE {
        return;
    }
    let tc = text_colour();
    energy_bar(draw, o, SKY_BAR, read_i64(data, sky::D_E) as f64 / dv::SKY_STORE as f64, false);
    let page = data[sky::D_PAGE].clamp(0, 1) as usize;
    let tabs = [t(host, "gui.sunnyevolution.sky.weather", "Weather"), t(host, "gui.sunnyevolution.sky.time", "Time")];
    for (k, label) in tabs.iter().enumerate() {
        let r = abs(o, SKY_TABS[k]);
        // Toggle style: the selected tab is pressed (highlighted, with a gold underline).
        widget_button(draw, r, label, true, k == page || inside(SKY_TABS[k], mouse));
        if k == page {
            draw.fill([r[0] + 2.0, r[1] + r[3] - 2.0, r[2] - 4.0, 1.0], 0xFFFF_AA00);
        }
    }
    let open = SKY_PANEL_OPEN.load(std::sync::atomic::Ordering::Relaxed);
    widget_button(draw, abs(o, SKY_RS), "", true, open || inside(SKY_RS, mouse));
    if let Some(dust) = stack_of(host, "minecraft:redstone", 1) {
        draw.item_stack(&dust, [o[0] + SKY_RS[0] + 1.0, o[1] + SKY_RS[1] + 1.0], 12.0);
    }
    theme_button(draw, o, SKY_THEME);
    if page == 0 {
        draw.text(&t(host, "gui.sunnyevolution.sky.set_weather", "Set weather"), [o[0] + 26.0, o[1] + 26.0], tc, false);
        for (i, (a, e)) in WEATHER_BUTTONS.iter().enumerate() {
            button(draw, o, weather_rect(i), &action_label(host, *a, e), !open, mouse);
        }
    } else {
        draw.text(&t(host, "gui.sunnyevolution.sky.skip_to", "Skip to"), [o[0] + 26.0, o[1] + 26.0], tc, false);
        for (i, (a, e)) in TIME_BUTTONS.iter().enumerate() {
            button(draw, o, time_rect(i), &action_label(host, *a, e), !open, mouse);
        }
    }
    let (key, english) = match data[sky::D_PHASE] {
        1 => ("gui.sunnyevolution.sky.status.weather", "Changing the weather..."),
        2 => ("gui.sunnyevolution.sky.status.skipping", "Skipping time..."),
        3 => ("gui.sunnyevolution.sky.status.winding_down", "Winding down..."),
        _ => ("gui.sunnyevolution.sky.status.ready", "Ready"),
    };
    draw.text(&t(host, key, english), [o[0] + 26.0, o[1] + 114.0], if data[sky::D_PHASE] == 0 { tc } else { 0xFFFF_AA00 }, false);
    if open {
        draw.fill([o[0] + SKY_PANEL[0] - 1.0, o[1] + SKY_PANEL[1] - 1.0, SKY_PANEL[2] + 2.0, SKY_PANEL[3] + 2.0], 0xFF60_6060);
        draw.fill(abs(o, SKY_PANEL), 0xF015_1518);
        draw.text(&t(host, "gui.sunnyevolution.sky.redstone_action", "Redstone starts:"), [o[0] + SKY_PANEL[0] + 4.0, o[1] + SKY_PANEL[1] + 4.0], 0xFFE0_E0E0, false);
        let lit = data[sky::D_RS];
        for (i, a) in SkyAction::REDSTONE.iter().enumerate() {
            let r = abs(o, rs_rect(i));
            widget_button(draw, r, &action_label(host, *a, english_of(*a)), true, i as i32 == lit || inside(rs_rect(i), mouse));
            if i as i32 == lit {
                draw.fill([r[0] + 2.0, r[1] + r[3] - 2.0, r[2] - 4.0, 1.0], 0xFFFF_3030);
            }
        }
    }
}

fn click_sky(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Option<i32> {
    if data.len() <= sky::D_PHASE {
        return None;
    }
    if inside(SKY_THEME, at) {
        click_sound(host);
        super::config_ui::toggle_theme();
        return None;
    }
    if inside(SKY_RS, at) {
        click_sound(host);
        SKY_PANEL_OPEN.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        return None;
    }
    if SKY_PANEL_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        for i in 0..10 {
            if inside(rs_rect(i), at) {
                return Some(sky::B_RS + i as i32);
            }
        }
        if inside(SKY_PANEL, at) {
            return None;
        }
    }
    for k in 0..2 {
        if inside(SKY_TABS[k], at) {
            return Some(sky::B_PAGE + k as i32);
        }
    }
    let page = data[sky::D_PAGE].clamp(0, 1);
    if page == 0 {
        for (i, (a, _)) in WEATHER_BUTTONS.iter().enumerate() {
            if inside(weather_rect(i), at) {
                return Some(a.index());
            }
        }
    } else {
        for (i, (a, _)) in TIME_BUTTONS.iter().enumerate() {
            if inside(time_rect(i), at) {
                return Some(a.index());
            }
        }
    }
    None
}

// Charging station -------------------------------------------------------------------------------------------------------

const MODE_NAMES: [&str; 4] = ["Charge", "Discharge", "Buffer", "Disabled"];
const MODE_TIPS: [&str; 4] = [
    "Fills the item with energy from the blocks above and below, and from discharging and buffer holders. Automation can take it out once full.",
    "Empties the item into the blocks below and above, then into charging and buffer holders. Automation can take it out once empty.",
    "Takes energy in and gives it out: from above and below and discharging holders, to below and above and charging holders.",
    "Nothing moves in or out of this holder, and automation cannot reach it.",
];

/// A mode icon: an arrow into the slot (charge, green), out of it (discharge, red), both (buffer, gold), a cross.
fn mode_icon(draw: &mut dyn DrawContext, r: [f32; 4], m: HolderMode) {
    let (x, y) = (r[0] + 3.0, r[1] + 3.0);
    let up = |draw: &mut dyn DrawContext, c: u32, x: f32| {
        draw.fill([x + 2.0, y + 2.0, 2.0, 8.0], c);
        draw.fill([x, y + 3.0, 6.0, 1.0], c);
        draw.fill([x + 1.0, y + 2.0, 4.0, 1.0], c);
    };
    let down = |draw: &mut dyn DrawContext, c: u32, x: f32| {
        draw.fill([x + 2.0, y, 2.0, 8.0], c);
        draw.fill([x, y + 6.0, 6.0, 1.0], c);
        draw.fill([x + 1.0, y + 7.0, 4.0, 1.0], c);
    };
    match m {
        HolderMode::Charge => down(draw, 0xFF40_E040, x + 2.0),
        HolderMode::Discharge => up(draw, 0xFFE0_4040, x + 2.0),
        HolderMode::Buffer => {
            down(draw, 0xFFFF_C030, x - 1.0);
            up(draw, 0xFFFF_C030, x + 5.0);
        }
        HolderMode::Disabled => {
            for i in 0..8 {
                draw.fill([x + 1.0 + i as f32, y + 1.0 + i as f32, 1.0, 1.0], 0xFF90_9090);
                draw.fill([x + 8.0 - i as f32, y + 1.0 + i as f32, 1.0, 1.0], 0xFF90_9090);
            }
        }
    }
}

fn armour_stack(host: &dyn ClientHost, i: i32) -> Option<ItemStack> {
    let p = host.local_player()?;
    let inv = match i {
        36..=39 => i as u32,
        _ => 40,
    };
    p.with_inventory(host, |v| v.get(inv).and_then(|s| s.project())).flatten()
}

fn draw_charger(host: &dyn ClientHost, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let theme = super::config_ui::theme_dir();
    draw.sprite(&format!("sunnyevolution:gui/{theme}/transfuser"), [0.0, 0.0, CHG_W, CHG_H], [o[0], o[1], CHG_W, CHG_H], None);
    let tc = text_colour();
    draw.text(&t(host, "block.sunnyevolution.charging_station", "Charging Station"), [o[0] + 8.0, o[1] + 5.0], tc, false);
    draw.text(&t(host, "container.inventory", "Inventory"), [o[0] + CHG_INV[0], o[1] + CHG_INV[1] - 10.0], tc, false);
    inventory_frames(draw, o, CHG_INV[0], CHG_INV[1]);
    theme_button(draw, o, CHG_THEME);
    // Armour and offhand: drawn here, clicks are server-checked menu buttons (config_ui::slot_op).
    for (k, at) in CHG_ARMOUR.iter().enumerate() {
        slot_frame(draw, o, *at);
        let i = 36 + k as i32;
        match armour_stack(host, i) {
            Some(s) => {
                draw.item_stack(&s, [o[0] + at[0], o[1] + at[1]], 16.0);
            }
            None => {
                let icon = ["container/slot/boots", "container/slot/leggings", "container/slot/chestplate", "container/slot/helmet", "container/slot/shield"][k];
                draw.sprite(icon, [0.0, 0.0, 16.0, 16.0], [o[0] + at[0], o[1] + at[1], 16.0, 16.0], None);
            }
        }
        if inside([at[0], at[1], 16.0, 16.0], mouse) {
            draw.fill([o[0] + at[0], o[1] + at[1], 16.0, 16.0], 0x80FF_FFFF);
        }
    }
    if data.len() < dev::DC_DATA {
        return;
    }
    let letters = ["N", "E", "S", "W"];
    for k in 0..4 {
        let s = CHG_SLOTS[k];
        slot_frame(draw, o, s);
        let has_item = data[dev::DC_ENERGY_ITEMS] & (1 << k) != 0;
        if !has_item {
            let w = draw.text_width(letters[k]);
            draw.text(letters[k], [o[0] + s[0] + 8.0 - w / 2.0, o[1] + s[1] + 4.0], 0xFF50_5050, false);
        }
        let r = mode_rect(k);
        widget_button(draw, abs(o, r), "", true, inside(r, mouse));
        mode_icon(draw, abs(o, r), HolderMode::from_index(data[dev::DC_MODES + k]));
        let (e, c) = (read_i64(data, k * 8), read_i64(data, k * 8 + 4));
        energy_bar(draw, o, holder_bar(k), if c > 0 { e as f64 / c as f64 } else { 0.0 }, !has_item);
    }
    let balanced = data[dev::DC_BALANCED] != 0;
    widget_button(draw, abs(o, CHG_BALANCE), if balanced { "=" } else { ">" }, true, inside(CHG_BALANCE, mouse));
    // The redstone switch: dust, lit or dark, crossed out for "without signal".
    let red = data[dev::DC_REDSTONE].clamp(0, 2);
    widget_button(draw, abs(o, CHG_REDSTONE), "", true, inside(CHG_REDSTONE, mouse));
    let icon = if red == 2 { "minecraft:redstone_torch" } else if red == 1 { "minecraft:redstone" } else { "minecraft:gunpowder" };
    if let Some(s) = stack_of(host, icon, 1) {
        draw.item_stack(&s, [o[0] + CHG_REDSTONE[0] + 1.0, o[1] + CHG_REDSTONE[1] + 1.0], 12.0);
    }
}

fn click_charger(host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<i32> {
    if inside(CHG_THEME, at) {
        click_sound(host);
        super::config_ui::toggle_theme();
        return None;
    }
    for k in 0..4 {
        if inside(mode_rect(k), at) {
            return Some(if right || shift(host) { 4 + k as i32 } else { k as i32 });
        }
    }
    if inside(CHG_BALANCE, at) {
        return Some(dev::BC_BALANCE);
    }
    if inside(CHG_REDSTONE, at) {
        return Some(dev::BC_REDSTONE);
    }
    for (k, a) in CHG_ARMOUR.iter().enumerate() {
        if inside([a[0], a[1], 16.0, 16.0], at) {
            let action = if shift(host) { 2 } else if right { 1 } else { 0 };
            return Some(super::config_ui::SLOT_OP | action << 8 | (36 + k as i32));
        }
    }
    None
}

/// `Hooks::client_tick_post`: sends the gate values typed and applied.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    let sends = std::mem::take(&mut GATE.lock().unwrap_or_else(|e| e.into_inner()).pending);
    for (p, which, v) in sends {
        let mut b = Vec::with_capacity(29);
        for x in p {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.push(which);
        b.extend_from_slice(&v.to_le_bytes());
        let _ = host.send_payload_to_server(&PayloadId(VALUE_CHANNEL.into()), PayloadBytes(b));
    }
}
