//! The solarium chest's screen (11 "Screen", 478 x 268) and its look in the world (14 "Solarium chest"): our own
//! chest model in the chest's colour with the lid opening as a vanilla chest's does.

use super::chest::{B_COLOUR, B_FEED, B_REDSTONE, D_BLOCKED, D_COLOUR, D_ENERGY, D_FEED, D_POWER, D_PROGRESS, D_REDSTONE, MENU};
use super::util::*;
use crate::logic::chest::{self as rules, Feed, Redstone};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const W: f32 = 478.0;
const H: f32 = 268.0;
/// The storage's first slot (26 x 18 = 468 wide, centred, 5 px from the top).
const STORE: [f32; 2] = [6.0, 6.0];
const INV_X: f32 = 159.0;
const INV_Y: f32 = 188.0;
/// The furnace panel: 10 px in from the left, to 7 px left of the inventory; 7 px under the storage to 10 px above
/// the bottom.
const PANEL: [f32; 4] = [10.0, 192.0, 141.0, 66.0];
const FURNACE_AT: [f32; 2] = [37.0, 196.0];
const FLAME: [f32; 4] = [36.0, 218.0, 88.0, 15.0];
const SMELT_ARROW: [f32; 4] = [132.0, 196.0, 16.0, 32.0];
const ENERGY_BAR: [f32; 4] = [36.0, 238.0, 90.0, 14.0];
const FEED_BTN: [f32; 4] = [15.0, 195.0, 18.0, 18.0];
const ENERGY_AT: [f32; 2] = [16.0, 217.0];
const FEED_POP: [f32; 4] = [12.0, 113.0, 24.0, 81.0];
const GRID_AT: [f32; 2] = [333.0, 188.0];
const CRAFT_ARROW: [f32; 4] = [393.0, 207.0, 22.0, 15.0];
const RESULT_FRAME: [f32; 4] = [422.0, 201.0, 26.0, 26.0];
const RESULT_AT: [f32; 2] = [427.0, 206.0];
/// The button column under the storage, right-aligned 10 px from the right edge, 1 px apart.
const BTN: f32 = 12.0;
const BTN_X: f32 = W - 10.0 - BTN;
const BTN_Y: f32 = 188.0;
const THEME_R: [f32; 4] = [BTN_X, BTN_Y, BTN, BTN];
const COLOUR_R: [f32; 4] = [BTN_X, BTN_Y + BTN + 1.0, BTN, BTN];
const REDSTONE_R: [f32; 4] = [BTN_X, BTN_Y + 2.0 * (BTN + 1.0), BTN, BTN];
/// The colour dialog, bottom right.
const DIALOG: [f32; 4] = [W - 112.0, H - 62.0, 108.0, 58.0];
const TRACK_W: f32 = 64.0;

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

#[derive(Default)]
struct Ui {
    feed_open: bool,
    colour_open: bool,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);

fn ui<T>(f: impl FnOnce(&mut Ui) -> T) -> T {
    let mut g = UI.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Ui::default))
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn abs(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn slot(at: [f32; 2], icon: Option<&str>) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: at, no_item_icon: icon.map(str::to_owned) })
}

/// Every slot's place, in menu order (storage, furnace, energy slot, grid, result).
fn positions() -> Vec<[f32; 2]> {
    let mut v = Vec::with_capacity(rules::SLOTS);
    for k in 0..rules::MAIN {
        v.push([STORE[0] + (k % rules::COLUMNS) as f32 * 18.0, STORE[1] + (k / rules::COLUMNS) as f32 * 18.0]);
    }
    for k in 0..rules::FURNACE {
        v.push([FURNACE_AT[0] + k as f32 * 18.0, FURNACE_AT[1]]);
    }
    v.push(ENERGY_AT);
    for k in 0..rules::GRID {
        v.push([GRID_AT[0] + (k % 3) as f32 * 18.0, GRID_AT[1] + (k / 3) as f32 * 18.0]);
    }
    v.push(RESULT_AT);
    v
}

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    ui(|u| *u = Ui::default());
    let slots = positions().into_iter().enumerate()
        .map(|(i, at)| slot(at, (i == rules::ENERGY_SLOT).then_some("sunnyevolution:container/slot/energy"))).collect();
    let layout = MenuScreenLayout { width: W, height: H, slots, inventory_x: INV_X, inventory_y: INV_Y, own_labels: true, own_background: true,
        ..MenuScreenLayout::default() };
    Some(MenuScreen::new(layout)
        .with_draw(|host, frame, draw| draw_screen(host, frame.data, draw, frame.origin, frame.at))
        .with_click(|host, frame, _right| click(host, frame.data, frame.at))
        .with_tooltip(|host, frame, _slot, lines| tooltip(host, frame.data, frame.at, lines)))
}

struct Colours {
    text: u32,
    slot_edge: u32,
    slot_fill: u32,
    panel_edge: u32,
    panel: u32,
    arrow: u32,
    arrow_fill: u32,
}

fn colours() -> Colours {
    if super::config_ui::theme_dir() == "light" {
        Colours { text: 0xFF40_4040, slot_edge: 0xFF37_373F, slot_fill: 0xFF8B_8B95, panel_edge: 0xFF55_555F, panel: 0xFFA8_A8B4,
            arrow: 0xFF60_6068, arrow_fill: 0xFFF0_F0F0 }
    } else {
        Colours { text: 0xFFE0_E0E0, slot_edge: 0xFF0C_0C10, slot_fill: 0xFF1E_1E26, panel_edge: 0xFF0A_0A0C, panel: 0xFF24_242C,
            arrow: 0xFF50_5060, arrow_fill: 0xFFE8_E8F0 }
    }
}

fn frame(draw: &mut dyn DrawContext, c: &Colours, o: [f32; 2], at: [f32; 2], size: f32) {
    draw.fill([o[0] + at[0] - 1.0, o[1] + at[1] - 1.0, size + 2.0, size + 2.0], c.slot_edge);
    draw.fill([o[0] + at[0], o[1] + at[1], size, size], c.slot_fill);
}

/// A right-pointing arrow in `r` (shaft and head), filled from the left by `f`.
fn arrow_right(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], f: f32, back: u32, fill: u32) {
    let (x, y, w, h) = (o[0] + r[0], o[1] + r[1], r[2], r[3]);
    let head = (h * 0.7).min(w * 0.5);
    let shaft = h * 0.4;
    let cut = x + w * f.clamp(0.0, 1.0);
    let mut part = |x0: f32, y0: f32, w0: f32, h0: f32| {
        draw.fill([x0, y0, w0, h0], back);
        let fw = (cut - x0).clamp(0.0, w0);
        if fw > 0.0 {
            draw.fill([x0, y0, fw, h0], fill);
        }
    };
    part(x, y + (h - shaft) / 2.0, w - head, shaft);
    let steps = head.max(1.0) as i32;
    for k in 0..steps {
        let hh = h * (1.0 - k as f32 / steps as f32);
        part(x + w - head + k as f32, y + (h - hh) / 2.0, 1.0, hh);
    }
}

/// An upward arrow in `r` filled from the bottom by `f` (the batch progress).
fn arrow_up(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], f: f32, back: u32, fill: u32) {
    let (x, y, w, h) = (o[0] + r[0], o[1] + r[1], r[2], r[3]);
    let head = (w * 0.75).min(h * 0.4);
    let shaft = w * 0.4;
    let cut = y + h - h * f.clamp(0.0, 1.0);
    let mut part = |x0: f32, y0: f32, w0: f32, h0: f32| {
        draw.fill([x0, y0, w0, h0], back);
        let top = cut.max(y0);
        if top < y0 + h0 {
            draw.fill([x0, top, w0, y0 + h0 - top], fill);
        }
    };
    part(x + (w - shaft) / 2.0, y + head, shaft, h - head);
    let steps = head.max(1.0) as i32;
    for k in 0..steps {
        let ww = w * (k as f32 + 1.0) / steps as f32;
        part(x + (w - ww) / 2.0, y + k as f32, ww, 1.0);
    }
}

fn feed_icon(mode: Feed) -> &'static str {
    match mode {
        Feed::Off => "feed_off",
        Feed::All => "feed_all",
        Feed::Filtered => "feed_filter",
        Feed::Sticky => "feed_filter_sticky",
    }
}

fn feed_rect(k: usize) -> [f32; 4] {
    [FEED_POP[0] + 4.0, FEED_POP[1] + 4.0 + k as f32 * 19.0, 16.0, 16.0]
}

fn track(c: usize) -> [f32; 4] {
    [DIALOG[0] + 30.0, DIALOG[1] + 14.0 + c as f32 * 13.0, TRACK_W, 8.0]
}

fn d(data: &[i32], k: usize, default: i32) -> i32 {
    data.get(k).copied().unwrap_or(default)
}

fn small_button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], hot: bool) {
    let rect = abs(o, r);
    draw.fill(rect, if hot { 0xFFA0_A0B0 } else { 0xFF20_2028 });
    draw.fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0], if hot { 0xFF70_7080 } else { 0xFF50_5060 });
}

fn draw_screen(host: &dyn ClientHost, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let theme = super::config_ui::theme_dir();
    let c = colours();
    draw.sprite(&format!("sunnyevolution:gui/{theme}/solarium_chest"), [0.0, 0.0, W, H], [o[0], o[1], W, H], None);
    let pos = positions();
    for (i, at) in pos.iter().enumerate() {
        if i == rules::RESULT {
            continue;
        }
        frame(draw, &c, o, *at, 16.0);
    }
    // The furnace panel (sunken), drawn under its slots.
    draw.fill(abs(o, PANEL), c.panel_edge);
    draw.fill([o[0] + PANEL[0] + 1.0, o[1] + PANEL[1] + 1.0, PANEL[2] - 2.0, PANEL[3] - 2.0], c.panel);
    for k in 0..rules::FURNACE {
        frame(draw, &c, o, pos[rules::FURNACE_AT + k], 16.0);
    }
    frame(draw, &c, o, ENERGY_AT, 16.0);
    // The flame bar fills upward with the power.
    let p = (d(data, D_POWER, 0) as f32 / 1000.0).clamp(0.0, 1.0);
    let base = "sunnyevolution:gui/chest/fire_base";
    let over = "sunnyevolution:gui/chest/fire_over";
    draw.sprite(base, [0.0, 0.0, FLAME[2], FLAME[3]], abs(o, FLAME), None);
    let fh = (FLAME[3] * p).round();
    if fh > 0.0 {
        draw.sprite(over, [0.0, FLAME[3] - fh, FLAME[2], fh], [o[0] + FLAME[0], o[1] + FLAME[1] + FLAME[3] - fh, FLAME[2], fh], None);
    }
    // The batch progress (tall arrow, top right of the panel).
    let progress = (d(data, D_PROGRESS, 0) as f32 / 1000.0).clamp(0.0, 1.0);
    let blocked = d(data, D_BLOCKED, 0) != 0;
    arrow_up(draw, o, SMELT_ARROW, progress, c.arrow, if blocked { 0xFFFF_5555 } else { c.arrow_fill });
    // The energy bar and the small arrow from the energy slot into it.
    let e = d(data, D_ENERGY, 0) as f32 / rules::CAPACITY as f32;
    draw.fill(abs(o, ENERGY_BAR), c.slot_edge);
    let ew = ((ENERGY_BAR[2] - 2.0) * e.clamp(0.0, 1.0)).round();
    draw.fill_gradient([o[0] + ENERGY_BAR[0] + 1.0, o[1] + ENERGY_BAR[1] + 1.0, ew, ENERGY_BAR[3] - 2.0], 0xFFFF_4040, 0xFF90_0000);
    arrow_right(draw, o, [ENERGY_AT[0] + 2.0, ENERGY_BAR[1] + 3.0, ENERGY_BAR[0] - ENERGY_AT[0] - 4.0, 8.0], 1.0, c.arrow, c.arrow);
    // The feed mode button.
    let mode = Feed::from_index(d(data, D_FEED, 0));
    small_button(draw, o, FEED_BTN, inside(FEED_BTN, mouse));
    draw.sprite(&format!("sunnyevolution:gui/chest/{}", feed_icon(mode)), [0.0, 0.0, 16.0, 16.0], [o[0] + FEED_BTN[0] + 1.0, o[1] + FEED_BTN[1] + 1.0, 16.0, 16.0], None);
    // The crafting grid, arrow and the large result slot.
    arrow_right(draw, o, CRAFT_ARROW, 0.0, c.arrow, c.arrow_fill);
    draw.fill(abs(o, RESULT_FRAME), c.slot_edge);
    draw.fill([o[0] + RESULT_FRAME[0] + 1.0, o[1] + RESULT_FRAME[1] + 1.0, RESULT_FRAME[2] - 2.0, RESULT_FRAME[3] - 2.0], c.slot_fill);
    let heading = lang(host, "gui.sunnyevolution.chest.crafting", "Crafting");
    let hw = draw.text_width(&heading);
    draw.text(&heading, [o[0] + RESULT_FRAME[0] + RESULT_FRAME[2] / 2.0 - hw / 2.0, o[1] + RESULT_FRAME[1] - 10.0], c.text, theme == "dark");
    super::extractor::draw_inventory(draw, o, INV_X, INV_Y);
    // The button column: theme, colour, redstone.
    small_button(draw, o, THEME_R, inside(THEME_R, mouse));
    draw.fill([o[0] + THEME_R[0] + 3.0, o[1] + THEME_R[1] + 3.0, 6.0, 6.0], if theme == "light" { 0xFF30_3030 } else { 0xFFD0_D0D0 });
    small_button(draw, o, COLOUR_R, inside(COLOUR_R, mouse));
    let colour = d(data, D_COLOUR, rules::DEFAULT_COLOUR as i32) as u32 & 0xFF_FFFF;
    draw.fill([o[0] + COLOUR_R[0] + 2.0, o[1] + COLOUR_R[1] + 2.0, 8.0, 8.0], 0xFF00_0000 | colour);
    small_button(draw, o, REDSTONE_R, inside(REDSTONE_R, mouse));
    let red = Redstone::from_index(d(data, D_REDSTONE, 0));
    let icon = match red {
        Redstone::Always => "minecraft:gunpowder",
        Redstone::WithSignal => "minecraft:redstone",
        Redstone::WithoutSignal => "minecraft:redstone_torch",
    };
    if let Some(k) = item_key(host, icon) {
        draw.item(k, [o[0] + REDSTONE_R[0] + 1.0, o[1] + REDSTONE_R[1] + 1.0], 10.0);
    }
    let (feed_open, colour_open) = ui(|u| (u.feed_open, u.colour_open));
    if feed_open {
        draw.fill(abs(o, FEED_POP), 0xFF10_1014);
        draw.fill([o[0] + FEED_POP[0] + 1.0, o[1] + FEED_POP[1] + 1.0, FEED_POP[2] - 2.0, FEED_POP[3] - 2.0], 0xFF38_3844);
        for (k, m) in Feed::ALL.iter().enumerate() {
            let r = feed_rect(k);
            if *m == mode || inside(r, mouse) {
                draw.fill([o[0] + r[0] - 1.0, o[1] + r[1] - 1.0, 18.0, 18.0], if *m == mode { 0xFFFF_AA00 } else { 0xFFA0_A0B0 });
            }
            draw.sprite(&format!("sunnyevolution:gui/chest/{}", feed_icon(*m)), [0.0, 0.0, 16.0, 16.0], abs(o, r), None);
        }
    }
    if colour_open {
        draw.fill(abs(o, DIALOG), 0xFF10_1014);
        draw.fill([o[0] + DIALOG[0] + 1.0, o[1] + DIALOG[1] + 1.0, DIALOG[2] - 2.0, DIALOG[3] - 2.0], 0xFF38_3844);
        draw.text(&lang(host, "gui.sunnyevolution.chest.colour", "Colour"), [o[0] + DIALOG[0] + 4.0, o[1] + DIALOG[1] + 3.0], 0xFFE0_E0E0, true);
        draw.fill([o[0] + DIALOG[0] + 4.0, o[1] + DIALOG[1] + 14.0, 22.0, 34.0], 0xFF00_0000 | colour);
        for (ch, (name, shift)) in [("R", 16), ("G", 8), ("B", 0)].iter().enumerate() {
            let t = track(ch);
            let v = (colour >> shift) & 0xFF;
            draw.fill(abs(o, t), 0xFF10_1010);
            let mask = 0xFFu32 << shift;
            draw.fill_gradient([o[0] + t[0] + 1.0, o[1] + t[1] + 1.0, t[2] - 2.0, 3.0], 0xFF00_0000 | (colour & !mask), 0xFF00_0000 | (colour & !mask) | mask);
            draw.fill([o[0] + t[0] + 1.0, o[1] + t[1] + 4.0, (t[2] - 2.0) * v as f32 / 255.0, 3.0], 0xFF00_0000 | mask);
            let x = t[0] + (t[2] - 1.0) * v as f32 / 255.0;
            draw.fill([o[0] + x, o[1] + t[1] - 1.0, 1.0, t[3] + 2.0], 0xFFFF_FFFF);
            draw.text(name, [o[0] + t[0] + t[2] + 3.0, o[1] + t[1]], 0xFFE0_E0E0, true);
        }
    }
}

fn click(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Option<i32> {
    let sound = || {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.3), 0);
    };
    let mode = Feed::from_index(d(data, D_FEED, 0));
    let colour = d(data, D_COLOUR, rules::DEFAULT_COLOUR as i32) & 0xFF_FFFF;
    let (feed_open, colour_open) = ui(|u| (u.feed_open, u.colour_open));
    if feed_open {
        ui(|u| u.feed_open = false);
        if inside(FEED_POP, at) {
            let pick = (0..4).find(|k| inside(feed_rect(*k), at)).map_or(mode.index(), |k| k as i32);
            sound();
            return Some(B_FEED + pick);
        }
    }
    if colour_open {
        if inside(DIALOG, at) {
            for ch in 0..3 {
                let t = track(ch);
                if inside([t[0] - 2.0, t[1] - 2.0, t[2] + 4.0, t[3] + 4.0], at) {
                    let v = (((at[0] - t[0]) / (t[2] - 1.0)).clamp(0.0, 1.0) * 255.0).round() as i32;
                    let shift = [16, 8, 0][ch];
                    let next = (colour & !(0xFF << shift)) | (v << shift);
                    return Some(B_COLOUR | next);
                }
            }
            // A click on the dialog itself: nothing changes (and nothing under it is clicked).
            return Some(B_COLOUR | colour);
        }
        // Clicking outside closes it.
        ui(|u| u.colour_open = false);
    }
    if inside(THEME_R, at) {
        super::config_ui::toggle_theme();
        sound();
        return None;
    }
    if inside(COLOUR_R, at) {
        ui(|u| u.colour_open = !colour_open);
        sound();
        return None;
    }
    if inside(REDSTONE_R, at) {
        sound();
        return Some(B_REDSTONE);
    }
    if inside(FEED_BTN, at) {
        ui(|u| u.feed_open = !feed_open);
        sound();
        return None;
    }
    None
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let line = |lines: &mut Vec<(Text, u32)>, s: String, c: u32| lines.push((Text::literal(s), c));
    if ui(|u| u.feed_open) && inside(FEED_POP, at) {
        if let Some(k) = (0..4).find(|k| inside(feed_rect(*k), at)) {
            let m = Feed::ALL[k];
            line(lines, lang(host, &format!("gui.sunnyevolution.chest.feed.{}", m.key()), m.key()), 0xFFFF_FFFF);
            line(lines, lang(host, &format!("gui.sunnyevolution.chest.feed.{}.tip", m.key()), ""), 0xFFAA_AAAA);
        }
        return;
    }
    if inside(ENERGY_BAR, at) {
        let e = d(data, D_ENERGY, 0).max(0);
        let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
        let text = if shift {
            format!("{} / {} E", crate::logic::energy::grouped(&e.to_string()), crate::logic::energy::grouped(&rules::CAPACITY.to_string()))
        } else {
            format!("{:.2e} / {:.2e} E", e as f64, rules::CAPACITY as f64)
        };
        line(lines, lang(host, "gui.sunnyevolution.chest.energy", "Energy"), 0xFFFF_FFFF);
        line(lines, text, 0xFFAA_AAAA);
    } else if inside(FEED_BTN, at) {
        let m = Feed::from_index(d(data, D_FEED, 0));
        line(lines, lang(host, &format!("gui.sunnyevolution.chest.feed.{}", m.key()), m.key()), 0xFFFF_FFFF);
        line(lines, lang(host, &format!("gui.sunnyevolution.chest.feed.{}.tip", m.key()), ""), 0xFFAA_AAAA);
    } else if inside(REDSTONE_R, at) {
        let r = Redstone::from_index(d(data, D_REDSTONE, 0));
        line(lines, lang(host, &format!("gui.sunnyevolution.chest.redstone.{}", r.key()), r.key()), 0xFFFF_FFFF);
    } else if inside(THEME_R, at) {
        line(lines, lang(host, "gui.sunnyevolution.theme", "Dark / light theme"), 0xFFFF_FFFF);
    } else if inside(COLOUR_R, at) {
        line(lines, lang(host, "gui.sunnyevolution.chest.colour", "Colour"), 0xFFFF_FFFF);
    } else if inside(FLAME, at) {
        let p = d(data, D_POWER, 0) as f32 / 10.0;
        line(lines, lang(host, "gui.sunnyevolution.chest.power", "Furnace power: %1$s%%").replace("%1$s", &format!("{p:.0}")).replace("%%", "%"), 0xFFFF_FFFF);
    } else if inside(SMELT_ARROW, at) {
        let p = d(data, D_PROGRESS, 0) as f32 / 10.0;
        line(lines, lang(host, "gui.sunnyevolution.chest.progress", "Smelting: %1$s%%").replace("%1$s", &format!("{p:.0}")).replace("%%", "%"), 0xFFFF_FFFF);
        if d(data, D_BLOCKED, 0) != 0 {
            line(lines, lang(host, "gui.sunnyevolution.chest.blocked", "The storage is full"), 0xFFFF_5555);
        }
    }
}

// ---- The look in the world ----------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Lid {
    f: f32,
    old: f32,
}

static LIDS: Mutex<Option<HashMap<[i32; 3], Lid>>> = Mutex::new(None);

/// One client tick: the lid moves 0.1 of the way toward open while someone has the chest open, else toward closed.
pub(crate) fn lid_step(at: [i32; 3], open: bool) {
    let mut g = LIDS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() > 4096 {
        map.clear();
    }
    let l = map.entry(at).or_default();
    l.old = l.f;
    l.f = if open { (l.f + 0.1).min(1.0) } else { (l.f - 0.1).max(0.0) };
}

const TEX: &str = "sunnyevolution:block/solarium_chest";

/// A vanilla-chest box: texture origin (u, v) in pixels of the 64 x 64 sheet, size (w, h, d) in pixels; faces in
/// Direction order (down, up, north, south, west, east), UVs in sixteenths of the sheet.
pub(crate) fn box_uvs(u: f32, v: f32, w: f32, h: f32, dd: f32) -> [[f32; 4]; 6] {
    let s = |a: f32, b: f32, c: f32, e: f32| [a / 4.0, b / 4.0, c / 4.0, e / 4.0];
    [
        s(u + dd + w, v, u + dd + 2.0 * w, v + dd),
        s(u + dd, v, u + dd + w, v + dd),
        s(u + dd, v + dd, u + dd + w, v + dd + h),
        s(u + 2.0 * dd + w, v + dd, u + 2.0 * dd + 2.0 * w, v + dd + h),
        s(u, v + dd, u + dd, v + dd + h),
        s(u + dd + w, v + dd, u + 2.0 * dd + w, v + dd + h),
    ]
}

fn chest_box(draw: &mut dyn BlockEntityDrawContext, from: [f32; 3], to: [f32; 3], uvs: [[f32; 4]; 6], tint: u32) {
    let faces: [Option<CubeFace<'_>>; 6] = std::array::from_fn(|k| Some(CubeFace::new(TEX).with_uv(uvs[k])));
    let _ = draw.cube(from, to, faces, tint);
}

pub(crate) fn render(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let colour = get_i(event.entity.nbt(), "colour", rules::DEFAULT_COLOUR as i32) as u32 & 0xFF_FFFF;
    let text = state_text(host, event.state);
    let turn = match text.as_deref().and_then(|st| st.split("facing=").nth(1)).map(|f| f.split([',', ']']).next().unwrap_or("")) {
        Some("east") => -90.0,
        Some("south") => 180.0,
        Some("west") => 90.0,
        _ => 0.0,
    };
    let lid = {
        let g = LIDS.lock().unwrap_or_else(|e| e.into_inner());
        g.as_ref().and_then(|m| m.get(&event.pos).copied()).unwrap_or_default()
    };
    // Shut and not opening (perf budget): the closed chest reads neither the time nor the partial tick, so the draw is
    // kept and the engine stops calling here until its data (`open`, `colour`), state or light changes.
    let shut = lid.f == 0.0 && lid.old == 0.0 && get_i(event.entity.nbt(), "open", 0) == 0;
    let draw = &mut *event.draw;
    let f = lid.old + (lid.f - lid.old) * draw.partial();
    let angle = 90.0 * (1.0 - (1.0 - f).powi(3));
    draw.push();
    draw.level_light();
    draw.rotate_about([0.0, 1.0, 0.0], turn, [0.5, 0.0, 0.5]);
    chest_box(draw, [1.0, 0.0, 1.0], [15.0, 10.0, 15.0], box_uvs(0.0, 19.0, 14.0, 10.0, 14.0), colour);
    draw.push();
    draw.rotate_about([1.0, 0.0, 0.0], angle, [0.5, 9.0 / 16.0, 15.0 / 16.0]);
    chest_box(draw, [1.0, 9.0, 1.0], [15.0, 14.0, 15.0], box_uvs(0.0, 0.0, 14.0, 5.0, 14.0), colour);
    chest_box(draw, [7.0, 7.0, 0.0], [9.0, 11.0, 1.0], box_uvs(0.0, 0.0, 2.0, 4.0, 1.0), colour);
    draw.pop();
    draw.pop();
    if shut {
        keep_world(event);
    }
}
