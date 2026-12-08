//! Energy vault colour picker: an icon button opening three small dialogs (frame, inner, effect), each with a
//! swatch, R/G/B sliders, a hex readout and a reset to the tier default. Client state is only "open".
//! Each dialog is dragged by its title strip through the global screen mouse hooks (`mouse_pressed` ...), because the
//! menu screen API has no drag callback. Positions are kept (panel-relative) while the game runs.

use super::util::*;
use super::vault;
use crate::logic::Pos;
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

static OPEN: AtomicBool = AtomicBool::new(false);

const ICON: [f32; 4] = [138.0, 8.0, 10.0, 10.0];
const NAMES: [(&str, &str); 3] = [("gui.sunnyevolution.vault.colour_frame", "Frame"), ("gui.sunnyevolution.vault.colour_inner", "Inner"), ("gui.sunnyevolution.vault.colour_effect", "Effect")];
const DIALOG_Y: f32 = 60.0;
const DIALOG_W: f32 = 57.0;
const DIALOG_H: f32 = 58.0;
const TRACK_W: f32 = 51.0;

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

const PANEL: [f32; 2] = [180.0, 200.0];
const VAULT_MENU: &str = "sunnyevolution:energy_vault";
const TITLE_H: f32 = 11.0;

struct Pos3 {
    at: [[f32; 2]; 3],
    /// (dialog, grab offset inside it) while one is being dragged.
    drag: Option<(usize, [f32; 2])>,
}

static DIALOGS: Mutex<Pos3> = Mutex::new(Pos3 { at: [[4.0, DIALOG_Y], [63.0, DIALOG_Y], [122.0, DIALOG_Y]], drag: None });

fn state() -> MutexGuard<'static, Pos3> {
    DIALOGS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Keeps a panel-relative dialog position fully on the screen. The GUI is centred on the panel, so its size is
/// twice the panel origin plus the panel size.
fn clamp(at: [f32; 2], origin: [f32; 2]) -> [f32; 2] {
    let gui = [2.0 * origin[0] + PANEL[0], 2.0 * origin[1] + PANEL[1]];
    let x = at[0].min(gui[0] - origin[0] - DIALOG_W).max(-origin[0]);
    let y = at[1].min(gui[1] - origin[1] - DIALOG_H).max(-origin[1]);
    [x, y]
}

fn dialog(i: usize) -> [f32; 4] {
    let at = state().at[i];
    [at[0], at[1], DIALOG_W, DIALOG_H]
}

fn is_vault(screen: &ScreenView<'_>) -> bool {
    screen.menu == Some(VAULT_MENU)
}

/// A left press on a dialog's title strip (while the dialogs are open) starts dragging it. True when taken.
pub(crate) fn mouse_pressed(_host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32, _mods: u32) -> bool {
    if !is_vault(screen) || button != 0 || !OPEN.load(Ordering::Relaxed) {
        return false;
    }
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    let mut s = state();
    // The last dialog is drawn on top, so test it first.
    for i in (0..3).rev() {
        let d = [s.at[i][0], s.at[i][1], DIALOG_W, DIALOG_H];
        if inside(d, at) {
            if at[1] < d[1] + TITLE_H {
                s.drag = Some((i, [at[0] - d[0], at[1] - d[1]]));
                return true;
            }
            return false;
        }
    }
    false
}

/// Moves the dragged dialog with the mouse, kept on the screen. True while a drag runs.
pub(crate) fn mouse_dragged(_host: &dyn ClientHost, screen: &ScreenView<'_>, _button: i32, _delta: [f32; 2]) -> bool {
    if !is_vault(screen) {
        return false;
    }
    let mut s = state();
    let Some((i, grab)) = s.drag else { return false };
    let origin = [screen.rect[0], screen.rect[1]];
    let at = [screen.mouse[0] - origin[0] - grab[0], screen.mouse[1] - origin[1] - grab[1]];
    s.at[i] = clamp(at, origin);
    true
}

/// Ends a drag. True when one was running (or the press that started it is being released).
pub(crate) fn mouse_released(_host: &dyn ClientHost, screen: &ScreenView<'_>, _button: i32, _mods: u32) -> bool {
    if !is_vault(screen) {
        return false;
    }
    state().drag.take().is_some()
}

fn track(i: usize, c: usize) -> [f32; 4] {
    let d = dialog(i);
    [d[0] + 3.0, d[1] + 22.0 + c as f32 * 8.0, TRACK_W, 6.0]
}

fn reset_rect(i: usize) -> [f32; 4] {
    let d = dialog(i);
    [d[0] + 3.0, d[1] + 46.0, TRACK_W, 11.0]
}

/// The vault's (custom on, frame, inner, effect) as the server holds them; tier default while off or unset.
fn current(host: &dyn ClientHost, p: Option<Pos>) -> (bool, [u32; 3]) {
    let nbt = vault_data_pub(host, p);
    let tier = get_i(&nbt, "tier", 1).clamp(1, 8) as u8;
    let (f, i, e) = crate::logic::vault::default_colours(tier);
    let custom = get_b(&nbt, "custom");
    let cols = get_ints(&nbt, "colours");
    if custom && cols.len() == 3 {
        (true, [cols[0] as u32 & 0xFF_FFFF, cols[1] as u32 & 0xFF_FFFF, cols[2] as u32 & 0xFF_FFFF])
    } else {
        (custom, [f, i, e])
    }
}

fn tier_default(host: &dyn ClientHost, p: Option<Pos>) -> [u32; 3] {
    let tier = get_i(&vault_data_pub(host, p), "tier", 1).clamp(1, 8) as u8;
    let (f, i, e) = crate::logic::vault::default_colours(tier);
    [f, i, e]
}

fn vault_data_pub(host: &dyn ClientHost, p: Option<Pos>) -> Compound {
    let Some(p) = p else { return Compound::new() };
    host.level(host.dimension()).and_then(|l| host.block_entity(l, arr(p))).and_then(|e| e.data(host)).unwrap_or_default()
}

/// True while a dialog is open and `at` (window-relative) is on one: the caller should not pass that click on.
pub(crate) fn covers(at: [f32; 2]) -> bool {
    OPEN.load(Ordering::Relaxed) && (0..3).any(|i| inside(dialog(i), at))
}

pub(crate) fn draw(host: &dyn ClientHost, p: Option<Pos>, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let open = OPEN.load(Ordering::Relaxed);
    let (custom, cols) = current(host, p);
    let hot = inside(ICON, mouse);
    draw.fill([o[0] + ICON[0], o[1] + ICON[1], ICON[2], ICON[3]], if open { 0xFFFF_FFFF } else if hot { 0xFF88_8888 } else { 0xFF44_4444 });
    // A tiny three-colour swatch as the icon.
    for k in 0..3 {
        draw.fill([o[0] + ICON[0] + 1.0 + k as f32 * 3.0, o[1] + ICON[1] + 1.0, 2.0, 8.0], 0xFF00_0000 | cols[k]);
    }
    if !open {
        return;
    }
    {
        let mut s = state();
        for i in 0..3 {
            s.at[i] = clamp(s.at[i], o);
        }
    }
    for i in 0..3 {
        let d = dialog(i);
        let (x, y) = (o[0] + d[0], o[1] + d[1]);
        draw.fill([x, y, d[2], d[3]], 0xFF1E_1E24);
        draw.fill([x + 1.0, y + 1.0, d[2] - 2.0, d[3] - 2.0], 0xFF2C_2C36);
        draw.text(&lang(host, NAMES[i].0, NAMES[i].1), [x + 3.0, y + 3.0], 0xFFE0_E0E0, false);
        draw.fill([x + 3.0, y + 12.0, 8.0, 8.0], 0xFF00_0000);
        draw.fill([x + 4.0, y + 13.0, 6.0, 6.0], 0xFF00_0000 | cols[i]);
        draw.text(&format!("#{:06X}", cols[i]), [x + 13.0, y + 12.0], if custom { 0xFFE0_E0E0 } else { 0xFF88_8888 }, false);
        for c in 0..3 {
            let r = track(i, c);
            let v = (cols[i] >> (16 - 8 * c)) & 0xFF;
            let tint = [0xFFFF_5555u32, 0xFF55_FF55, 0xFF55_55FF][c];
            draw.fill([o[0] + r[0], o[1] + r[1], r[2], r[3]], 0xFF15_1515);
            let w = ((r[2] - 2.0) * v as f32 / 255.0).round();
            draw.fill([o[0] + r[0] + 1.0, o[1] + r[1] + 1.0, w, r[3] - 2.0], tint);
            draw.fill([o[0] + r[0] + 1.0 + w - 1.0, o[1] + r[1], 2.0, r[3]], 0xFFFF_FFFF);
        }
        let rr = reset_rect(i);
        widget_button(draw, [o[0] + rr[0], o[1] + rr[1], rr[2], rr[3]], &lang(host, "gui.sunnyevolution.vault.colour_reset", "Reset"), true, inside(rr, mouse));
    }
}

/// A click at window-relative `at`: toggles the dialogs or returns the menu button for a colour change.
/// A right click on a dialog resets that colour. Turns custom colours on first (`B_CUSTOM`) when they are off.
pub(crate) fn click(host: &dyn ClientHost, p: Option<Pos>, at: [f32; 2], right: bool) -> Option<i32> {
    if inside(ICON, at) {
        OPEN.fetch_xor(true, Ordering::Relaxed);
        return None;
    }
    if !OPEN.load(Ordering::Relaxed) {
        return None;
    }
    let (custom, cols) = current(host, p);
    let defaults = tier_default(host, p);
    for i in (0..3).rev() {
        if !inside(dialog(i), at) {
            continue;
        }
        let new = if right || inside(reset_rect(i), at) {
            Some(defaults[i])
        } else {
            (0..3).find(|&c| inside([track(i, c)[0], track(i, c)[1] - 1.0, TRACK_W, 8.0], at)).map(|c| {
                let r = track(i, c);
                let v = (((at[0] - r[0] - 1.0) / (r[2] - 2.0)) * 255.0).round().clamp(0.0, 255.0) as u32;
                let shift = 16 - 8 * c as u32;
                (cols[i] & !(0xFF << shift)) | (v << shift)
            })
        };
        let rgb = new?;
        if !custom {
            return Some(vault::B_CUSTOM);
        }
        return Some(vault::B_COLOUR | ((i as i32) << 24) | (rgb & 0xFF_FFFF) as i32);
    }
    None
}
