//! The stellar reactor's screen (13-screens "Stellar reactor screen", 248 x 222; Q19, Q26): the four gauges, the
//! live core view, the player inventory and fuel slots in Cold, the status panel otherwise, the button column and
//! the comparator mode panel. Every button and fuel click is a menu button the server checks (`reactor.rs`).

use super::reactor::*;
use super::util::*;
use crate::logic::reactor::{self as rx, ComparatorMode, FuelItem, State};
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const W: f32 = 248.0;
const H: f32 = 222.0;
const INV_X: f32 = 12.0;
const INV_Y: f32 = 138.0;
const PLAYER_SLOTS: usize = 36;

// The right-hand button column.
const COL_X: f32 = 178.0;
const B_W: f32 = 64.0;
const CHARGE_R: [f32; 4] = [COL_X, 200.0, B_W, 14.0];
const ACTIVATE_R: [f32; 4] = [COL_X, 184.0, B_W, 14.0];
const SAS_R: [f32; 4] = [COL_X, 168.0, B_W, 14.0];
const MODE_R: [f32; 4] = [COL_X, 140.0, B_W, 24.0];
/// The comparator mode panel (80 wide, 8 rows of 12 px buttons with 2 px gaps), over the bottom-right of the panel.
const PANEL_R: [f32; 4] = [96.0, 96.0, 80.0, 118.0];
const THEME_R: [f32; 4] = [166.0, 128.0, 8.0, 8.0];
// Fuel slots (Cold): "Fuel (in)" then, 13 px below that row, "Eclipse (out)".
const FUEL_X: f32 = COL_X + 5.0;
const FUEL_IN_Y: f32 = 150.0;
const FUEL_OUT_Y: f32 = 180.0;
// Gauges: 18 x 114, 6 px down.
const GAUGE_Y: f32 = 6.0;
const GAUGE_H: f32 = 114.0;
const GAUGES: [(f32, &str); 4] = [(8.0, "temp_gauge"), (32.0, "shield_gauge"), (198.0, "sat_gauge"), (222.0, "fuel_gauge")];
const CORE_VIEW: [f32; 4] = [60.0, 10.0, 128.0, 128.0];

const LABEL: u32 = 0xFF00_C0FF;
const VALUE: u32 = 0xFFB0_B0B0;
const GOLD: u32 = 0xFFFF_AA00;
const DARK_RED: u32 = 0xFFAA_0000;
const RED: u32 = 0xFFFF_5555;

/// The comparator panel's open/closed state, kept for the session (13).
static PANEL_OPEN: AtomicBool = AtomicBool::new(false);
/// What the pointer has rested on, and since when (tooltips wait 5 ticks).
static HOVER: Mutex<Option<(u8, Instant)>> = Mutex::new(None);

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    // The server tells where the screen was opened from: a component (the comparator panel works) or the core.
    let from = (open.extra.len() >= 13 && open.extra[0] == 1).then(|| {
        let v = |k: usize| i32::from_le_bytes([open.extra[k], open.extra[k + 1], open.extra[k + 2], open.extra[k + 3]]);
        [v(1), v(5), v(9)]
    });
    let core = open.pos;
    let layout = MenuScreenLayout {
        width: W,
        height: H,
        slots: Vec::new(),
        inventory_x: INV_X,
        inventory_y: INV_Y,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(
        MenuScreen::new(layout)
            .with_draw(move |host, frame, draw| draw_screen(host, core, from, frame.data, draw, frame.origin, frame.at))
            .with_click(move |host, frame, right| click(host, from, frame.data, frame.at, right))
            .with_tooltip(move |host, frame, _slot, lines| tooltip(host, from, frame.data, frame.at, lines)),
    )
}

struct View {
    state: State,
    fail_safe: bool,
    charge_ok: bool,
    activate_ok: bool,
    temp: f64,
    field: f64,
    max_field: f64,
    sat: i64,
    max_sat: i64,
    fuel: f64,
    conv: f64,
    generation: i64,
    input: i64,
    fuel_use: f64,
    countdown: i64,
}

fn view(d: &[i32]) -> Option<View> {
    if d.len() < DATA {
        return None;
    }
    let flags = d[D_FLAGS];
    Some(View {
        state: State::ALL.get(d[D_STATE].clamp(0, 6) as usize).copied().unwrap_or(State::Invalid),
        fail_safe: flags & 1 != 0,
        charge_ok: flags & 2 != 0,
        activate_ok: flags & 4 != 0,
        temp: read_i64(d, D_TEMP) as f64 / 10.0,
        field: read_i64(d, D_FIELD) as f64,
        max_field: read_i64(d, D_MAX_FIELD) as f64,
        sat: read_i64(d, D_SAT),
        max_sat: read_i64(d, D_MAX_SAT),
        fuel: read_i64(d, D_FUEL) as f64 / 1000.0,
        conv: read_i64(d, D_CONV) as f64 / 1000.0,
        generation: read_i64(d, D_GEN),
        input: read_i64(d, D_INPUT),
        fuel_use: read_i64(d, D_FUEL_USE) as f64 / 1e9,
        countdown: read_i64(d, D_COUNTDOWN),
    })
}

impl View {
    fn total(&self) -> f64 {
        self.fuel + self.conv
    }
    fn cold(&self) -> bool {
        self.state == State::Cold
    }
    fn meltdown(&self) -> bool {
        self.state == State::BeyondHope
    }
    fn field_frac(&self) -> f64 {
        if self.max_field > 0.0 { self.field / self.max_field } else { 0.0 }
    }
    fn sat_frac(&self) -> f64 {
        if self.max_sat > 0 { self.sat as f64 / self.max_sat as f64 } else { 0.0 }
    }
    fn conv_frac(&self) -> f64 {
        if self.total() > 0.0 { self.conv / self.total() } else { 0.0 }
    }
    /// Gauge fill 0..1 (bottom to top): temperature on 0..10,000, the others as fractions.
    fn gauge(&self, k: usize) -> f64 {
        match k {
            0 => self.temp / 10000.0,
            1 => self.field_frac(),
            2 => self.sat_frac(),
            _ => self.conv_frac(),
        }
        .clamp(0.0, 1.0)
    }
    fn mode_enabled(&self, from: Option<[i32; 3]>) -> bool {
        !self.cold() && !self.meltdown() && rx::mode_button_enabled(match from {
            Some(p) => rx::ScreenOrigin::Component(pos(p)),
            None => rx::ScreenOrigin::Core,
        })
    }
}

fn t(host: &dyn ClientHost, key: &str, english: &str) -> String {
    lang(host, &format!("gui.sunnyevolution.reactor.{key}"), english)
}

fn t1(host: &dyn ClientHost, key: &str, english: &str, a: &str) -> String {
    t(host, key, english).replace("%1$s", a).replace("%%", "%")
}

fn t2(host: &dyn ClientHost, key: &str, english: &str, a: &str, b: &str) -> String {
    t(host, key, english).replace("%1$s", a).replace("%2$s", b).replace("%%", "%")
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn abs(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn grouped(v: i64) -> String {
    crate::logic::energy::grouped(&v.to_string())
}

fn state_name(host: &dyn ClientHost, s: State) -> String {
    let english = match s {
        State::Invalid => "Invalid structure",
        State::Cold => "Cold",
        State::WarmingUp => "Warming up",
        State::Running => "Running",
        State::Stopping => "Shutting down",
        State::Cooling => "Cooling down",
        State::BeyondHope => "Meltdown",
    };
    t(host, &format!("state.{}", s.name()), english)
}

fn mode_key(m: ComparatorMode) -> &'static str {
    ["temperature", "temperature_inverted", "field", "field_inverted", "saturation", "saturation_inverted", "conversion",
        "conversion_inverted"][m.index()]
}

fn mode_english(m: ComparatorMode) -> &'static str {
    ["Temp", "-Temp", "Field", "-Field", "Saturation", "-Saturation", "Conversion", "-Conversion"][m.index()]
}

fn mode_rect(i: usize) -> [f32; 4] {
    [PANEL_R[0] + 4.0, PANEL_R[1] + 4.0 + i as f32 * 14.0, PANEL_R[2] - 8.0, 12.0]
}

fn fuel_slot(k: usize) -> [f32; 4] {
    let (row, col) = (k / 3, k % 3);
    [FUEL_X + col as f32 * 18.0, if row == 0 { FUEL_IN_Y } else { FUEL_OUT_Y }, 16.0, 16.0]
}

/// The player inventory's place for each player slot (rows, then the hotbar), shown only in Cold (Q19).
fn sync_slots(host: &dyn ClientHost, show: bool) {
    for s in 0..PLAYER_SLOTS {
        let at = if s < 27 {
            [INV_X + (s % 9) as f32 * 18.0, INV_Y + (s / 9) as f32 * 18.0]
        } else {
            [INV_X + (s - 27) as f32 * 18.0, INV_Y + 58.0]
        };
        let now = host.screen_slot(MENU, s);
        let want = show.then_some(at);
        if now != want {
            let _ = host.set_screen_slot(MENU, s, want);
        }
    }
}

fn slot_frame(draw: &mut dyn DrawContext, o: [f32; 2], at: [f32; 2]) {
    draw.fill([o[0] + at[0] - 1.0, o[1] + at[1] - 1.0, 18.0, 18.0], 0xFF15_1515);
    draw.fill([o[0] + at[0], o[1] + at[1], 16.0, 16.0], 0xFF55_5560);
}

fn button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], label: &str, active: bool, mouse: [f32; 2]) {
    widget_button(draw, abs(o, r), label, active, active && inside(r, mouse));
}

/// Plain word wrap to `width` GUI pixels.
fn wrap(draw: &dyn DrawContext, text: &str, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if draw.text_width(&next) > width && !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line = word.to_owned();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn draw_screen(host: &dyn ClientHost, core: Option<[i32; 3]>, from: Option<[i32; 3]>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    draw.sprite(&format!("sunnyevolution:gui/{}/reactor", super::config_ui::theme_dir()), [0.0, 0.0, W, H], [o[0], o[1], W, H], None);
    let Some(v) = view(data) else {
        sync_slots(host, false);
        return;
    };
    sync_slots(host, v.cold());
    let light = super::config_ui::light();
    let text_main = if light { 0xFF40_4040 } else { 0xFFE0_E0E0 };
    let title = t(host, "title", "Stellar Reactor");
    let tw = draw.text_width(&title);
    draw.text(&title, [o[0] + (W - tw) / 2.0, o[1] + 1.0], text_main, false);

    // Gauges with their pointers.
    for (k, (x, sprite)) in GAUGES.iter().enumerate() {
        draw.sprite(&format!("sunnyevolution:gui/reactor/{sprite}"), [0.0, 0.0, 18.0, GAUGE_H], [o[0] + x, o[1] + GAUGE_Y, 18.0, GAUGE_H], None);
        let y = GAUGE_Y + GAUGE_H - (v.gauge(k) as f32) * GAUGE_H - 4.0;
        draw.sprite("sunnyevolution:gui/reactor/pointer", [0.0, 0.0, 16.0, 8.0], [o[0] + x + 1.0, o[1] + y, 16.0, 8.0], None);
    }

    // The live core view: the core and its shell, 100 GUI pixels across, centred.
    let cv = abs(o, CORE_VIEW);
    super::reactor_fx::gui_core(host, draw, [cv[0] + 14.0, cv[1] + 14.0, 100.0, 100.0], v.temp, v.field_frac(), v.max_field > 0.0, v.meltdown());

    // Status line.
    let status = t(host, "status", "Status:");
    draw.text(&status, [o[0] + INV_X, o[1] + 127.0], GOLD, false);
    let sx = o[0] + INV_X + draw.text_width(&status) + 4.0;
    let name = state_name(host, v.state);
    if v.meltdown() {
        let half = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) / 500) % 2 == 0;
        let shown = if half { format!("**{name}**") } else { format!("--{name}--") };
        draw.text(&shown, [sx, o[1] + 127.0], DARK_RED, false);
    } else {
        draw.text(&name, [sx, o[1] + 127.0], text_main, false);
    }

    // Theme toggle.
    draw.fill(abs(o, THEME_R), if light { 0xFF30_3030 } else { 0xFFD0_D0D0 });
    draw.fill([o[0] + THEME_R[0] + 2.0, o[1] + THEME_R[1] + 2.0, 4.0, 4.0], if light { 0xFFD0_D0D0 } else { 0xFF30_3030 });

    if v.cold() {
        // The player inventory (slots drawn by the game) and the fuel slots.
        for row in 0..3 {
            for col in 0..9 {
                slot_frame(draw, o, [INV_X + col as f32 * 18.0, INV_Y + row as f32 * 18.0]);
            }
        }
        for col in 0..9 {
            slot_frame(draw, o, [INV_X + col as f32 * 18.0, INV_Y + 58.0]);
        }
        draw.text(&t(host, "fuel_in", "Fuel (in)"), [o[0] + FUEL_X, o[1] + FUEL_IN_Y - 10.0], text_main, false);
        draw.text(&t(host, "fuel_out", "Eclipse (out)"), [o[0] + FUEL_X, o[1] + FUEL_OUT_Y - 11.0], text_main, false);
        for k in 0..6 {
            let r = fuel_slot(k);
            slot_frame(draw, o, [r[0], r[1]]);
            let converted = k >= 3;
            let n = rx::floor_amounts(if converted { v.conv } else { v.fuel })[k % 3];
            if n > 0
                && let Some(stack) = stack_of(host, &format!("sunnyevolution:{}", FuelItem::of(converted, k % 3).id()), n)
            {
                draw.gui_draw_item_with(&stack, [o[0] + r[0], o[1] + r[1]], None);
            }
            if inside(r, mouse) {
                draw.fill(abs(o, r), 0x80FF_FFFF);
            }
        }
        button(draw, o, CHARGE_R, &t(host, "charge", "Charge"), v.charge_ok, mouse);
        return;
    }

    // Status panel, or the meltdown warning.
    let px = o[0] + INV_X;
    let mut y = o[1] + INV_Y + 2.0;
    if v.meltdown() {
        let warn = t(host, "meltdown_warning", "The containment field is gone and its reserve will not hold. Get as far away as you can!");
        for line in wrap(draw, &warn, 80.0) {
            draw.text(&line, [px, y], VALUE, false);
            y += 9.0;
        }
        let mut y2 = o[1] + INV_Y + 2.0;
        for line in wrap(draw, &t(host, "detonation", "Time until detonation (estimate)"), 76.0) {
            draw.text(&line, [px + 86.0, y2], RED, false);
            y2 += 9.0;
        }
        let left = if v.countdown >= 0 {
            t1(host, "seconds", "%1$s s", &format!("{:.1}", v.countdown as f64 / 20.0))
        } else {
            t(host, "calculating", "Calculating...")
        };
        draw.text(&left, [px + 86.0, y2 + 2.0], RED, false);
    } else {
        let rows = [
            (t(host, "core_volume", "Core volume"), t1(host, "core_volume_value", "%1$s m³", &format!("{:.2}", v.total() / 1296.0))),
            (t(host, "generation", "Generation rate"), t1(host, "per_tick", "%1$s E/t", &grouped(v.generation))),
            (t(host, "field_input", "Field input rate"), t1(host, "per_tick", "%1$s E/t", &grouped(v.input))),
            (t(host, "conversion_rate", "Fuel conversion rate"), t1(host, "nano_per_tick", "%1$s nb/t", &grouped((v.fuel_use * 1e6).round() as i64))),
        ];
        for (label, value) in rows {
            draw.text(&label, [px, y], LABEL, false);
            draw.text(&value, [px + 4.0, y + 9.0], VALUE, false);
            y += 19.0;
        }
    }

    // The button column.
    let melt = v.meltdown();
    let charge_place = matches!(v.state, State::Cold | State::Cooling | State::Invalid);
    if charge_place {
        button(draw, o, CHARGE_R, &t(host, "charge", "Charge"), v.charge_ok, mouse);
    } else {
        let can_stop = matches!(v.state, State::Running | State::WarmingUp);
        button(draw, o, CHARGE_R, &t(host, "shutdown", "Shut down"), can_stop, mouse);
    }
    button(draw, o, ACTIVATE_R, &t(host, "activate", "Activate"), v.activate_ok && !melt, mouse);
    let sas = if v.fail_safe { t(host, "fail_safe_on", "Fail-safe: on") } else { t(host, "fail_safe", "Fail-safe") };
    button(draw, o, SAS_R, &sas, !melt, mouse);
    let mode_ok = v.mode_enabled(from);
    let rect = abs(o, MODE_R);
    let sprite = if !mode_ok { "widget/button_disabled" } else if inside(MODE_R, mouse) { "widget/button_highlighted" } else { "widget/button" };
    draw.gui_nine_slice(sprite, rect, 0xFFFF_FFFF);
    let colour = if mode_ok { 0xFFFF_FFFF } else { 0xFFA0_A0A0 };
    for (k, line) in [t(host, "comparator", "Comparator"), t(host, "comparator_2", "mode")].iter().enumerate() {
        let w = draw.text_width(line);
        draw.text(line, [rect[0] + (rect[2] - w) / 2.0, rect[1] + 3.0 + k as f32 * 10.0], colour, true);
    }

    // The comparator mode panel.
    if PANEL_OPEN.load(Ordering::Relaxed) && mode_ok {
        let current = from.and_then(|p| {
            let level = host.level(host.dimension())?;
            let d = host.block_entity(level, p)?.data(host)?;
            ComparatorMode::from_index(get_i(&d, "mode", 0) as i64)
        });
        draw.fill(abs(o, PANEL_R), 0xFF8B_8B8B);
        draw.fill([o[0] + PANEL_R[0] + 1.0, o[1] + PANEL_R[1] + 1.0, PANEL_R[2] - 2.0, PANEL_R[3] - 2.0], 0xFFC6_C6C6);
        for (i, m) in ComparatorMode::ALL.into_iter().enumerate() {
            let r = mode_rect(i);
            let pressed = current == Some(m);
            let sprite = if pressed { "widget/button_disabled" } else if inside(r, mouse) { "widget/button_highlighted" } else { "widget/button" };
            draw.gui_nine_slice(sprite, abs(o, r), 0xFFFF_FFFF);
            let label = t(host, &format!("mode.{}", mode_key(m)), mode_english(m));
            let w = draw.text_width(&label);
            draw.text(&label, [o[0] + r[0] + (r[2] - w) / 2.0, o[1] + r[1] + 2.0], if pressed { 0xFFFF_FF80 } else { 0xFFFF_FFFF }, true);
        }
    }
    let _ = core;
}

fn click(host: &dyn ClientHost, from: Option<[i32; 3]>, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    let v = view(data)?;
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    let sound = |b: Option<i32>| {
        if b.is_some() {
            let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.3), 0);
        }
        b
    };
    if inside(THEME_R, at) {
        super::config_ui::toggle_theme();
        let _ = sound(Some(0));
        return None;
    }
    if v.cold() {
        for k in 0..6 {
            if inside(fuel_slot(k), at) {
                // Shift-clicks and the other click types never act on fuel slots (08 "When fuel may move").
                if shift {
                    return None;
                }
                return Some(B_FUEL + k as i32 * 2 + right as i32);
            }
        }
        return sound(inside(CHARGE_R, at).then_some(B_CHARGE).filter(|_| v.charge_ok));
    }
    let mode_ok = v.mode_enabled(from);
    if PANEL_OPEN.load(Ordering::Relaxed) && mode_ok && inside(PANEL_R, at) {
        return sound((0..8).find(|&i| inside(mode_rect(i), at)).map(|i| B_MODE + i as i32));
    }
    if inside(MODE_R, at) && mode_ok {
        PANEL_OPEN.fetch_xor(true, Ordering::Relaxed);
        let _ = sound(Some(0));
        return None;
    }
    let melt = v.meltdown();
    let b = if inside(CHARGE_R, at) {
        if matches!(v.state, State::Cold | State::Cooling | State::Invalid) {
            v.charge_ok.then_some(B_CHARGE)
        } else {
            matches!(v.state, State::Running | State::WarmingUp).then_some(B_SHUTDOWN)
        }
    } else if inside(ACTIVATE_R, at) {
        (v.activate_ok && !melt).then_some(B_ACTIVATE)
    } else if inside(SAS_R, at) {
        (!melt).then_some(B_FAIL_SAFE)
    } else {
        None
    };
    sound(b)
}

fn tooltip(host: &dyn ClientHost, from: Option<[i32; 3]>, data: &[i32], at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let Some(v) = view(data) else { return };
    let mut push = |s: String| lines.push((Text::literal(s), u32::MAX));
    // What the pointer rests on: tooltips show after 5 ticks of hover (13).
    let target: Option<u8> = GAUGES
        .iter()
        .position(|(x, _)| inside([*x, GAUGE_Y, 18.0, GAUGE_H], at))
        .map(|k| k as u8)
        .or_else(|| (!v.cold() && !v.meltdown()).then(|| (0..4).find(|&k| inside([INV_X, INV_Y + k as f32 * 19.0, 162.0, 18.0], at)).map(|k| 10 + k as u8)).flatten())
        .or_else(|| inside(SAS_R, at).then_some(20))
        .or_else(|| inside(MODE_R, at).then_some(21))
        .or_else(|| (PANEL_OPEN.load(Ordering::Relaxed) && v.mode_enabled(from)).then(|| (0..8).find(|&i| inside(mode_rect(i), at)).map(|i| 30 + i as u8)).flatten())
        .or_else(|| inside(THEME_R, at).then_some(40));
    let ready = {
        let mut h = HOVER.lock().unwrap_or_else(|e| e.into_inner());
        match (target, *h) {
            (None, _) => {
                *h = None;
                false
            }
            (Some(k), Some((old, since))) if old == k => since.elapsed().as_millis() >= 250,
            (Some(k), _) => {
                *h = Some((k, Instant::now()));
                false
            }
        }
    };
    let Some(k) = target.filter(|_| ready) else { return };
    let pct = |f: f64| t1(host, "percent", "%1$s%%", &format!("{:.2}", f * 100.0));
    let of = |a: String, b: String| t2(host, "of", "%1$s / %2$s", &a, &b);
    match k {
        0 => {
            push(t(host, "temp", "Core temperature"));
            push(t1(host, "temp_value", "%1$s °C", &format!("{:.1}", v.temp)));
        }
        1 => {
            push(t(host, "field", "Containment field strength"));
            if !v.cold() {
                push(pct(v.field_frac()));
            }
            push(of(grouped(v.field as i64), grouped(v.max_field as i64)));
        }
        2 => {
            push(t(host, "saturation", "Energy saturation"));
            if !v.cold() {
                push(pct(v.sat_frac()));
            }
            push(of(grouped(v.sat), grouped(v.max_sat)));
        }
        3 => {
            push(t(host, "conversion", "Fuel conversion level"));
            if !v.cold() {
                push(pct(v.conv_frac()));
            }
            push(of(format!("{:.2}", v.conv), format!("{:.2}", v.total())));
        }
        10 => push(t(host, "core_volume_tip", "How much fuel and eclipse matter the core holds: one block of fuel is one cubic metre.")),
        11 => push(t(host, "generation_tip", "Energy the core adds to its saturation each tick. Lower saturation means more energy, and more heat.")),
        12 => push(t(host, "field_input_tip", "Energy the field injectors must deliver each tick to hold the containment field where it is now.")),
        13 => push(t(host, "conversion_rate_tip", "How fast radiant solarium turns into eclipse matter, in nano-units per tick.")),
        20 => push(t(host, "fail_safe_tip", "When on, a running reactor shuts itself down once it is below 2500 °C with its saturation at 99 %% or more.").replace("%%", "%")),
        21 => push(t(host, "comparator_tip", "Choose what the component you opened this screen from tells a comparator.")),
        30..=37 => {
            let m = ComparatorMode::ALL[(k - 30) as usize];
            let english = ["Stronger signal the hotter the core (full at 10,000 °C).", "Weaker signal the hotter the core.",
                "Stronger signal the stronger the containment field.", "Weaker signal the stronger the containment field.",
                "Stronger signal the more energy the core is holding.", "Weaker signal the more energy the core is holding.",
                "Stronger signal the more of the fuel has turned into eclipse matter.",
                "Weaker signal the more of the fuel has turned into eclipse matter."][m.index()];
            push(t(host, &format!("mode.{}.tip", mode_key(m)), english));
        }
        40 => push(t(host, "theme", "Switch between the dark and light look")),
        _ => {}
    }
}
