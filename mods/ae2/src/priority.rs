//! AE2's priority (IPriorityHost, PriorityMenu, PriorityScreen) for the ME drive, the ME chest, the storage bus, the
//! formation plane, the interface and the pattern provider: a tab at the screen's top right has the server open
//! PriorityMenu for that host (`submenu`), whose screen is drawn here: the NumberEntryWidget (+1 +10 +100 +1000 and
//! back, the field) and the hints. Each value the field reads goes to the server (PriorityMenu.setPriority), Enter or
//! the back tab returns to the host's own menu.
//!
//! The value lives in the block's (or hosted part's) saved `priority`, which storage already reads
//! (`storage::holder_priority`, the storage buses' and planes' ticks). The older menu buttons (`PRIO + i`, worked out
//! on the server from what is saved) are still taken from a host's menu.

use crate::screens::{spr, tr};
use crate::util::*;
use mod_api::*;
use std::sync::Mutex;

pub(crate) const NET_PRIORITY: &str = "ae2:priority";
/// Menu buttons: `PRIO + i` steps up by 1, 10, 100, 1000 (i 0..3) or down (i 4..7); `PRIO_QUERY` asks for the value.
pub(crate) const PRIO: i32 = 1 << 29;
pub(crate) const PRIO_QUERY: i32 = PRIO | 15;
const STEP_SIZES: [i64; 4] = [1, 10, 100, 1000];
const STEPS: [(f32, f32); 4] = [(20.0, 22.0), (48.0, 28.0), (82.0, 32.0), (120.0, 38.0)];
const TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];
const TEXT: u32 = 0xFF40_4040;

/// The blocks (and hosted parts) with a priority (IPriorityHost).
pub(crate) fn has_priority(block: &str) -> bool {
    matches!(crate::api::hosts::base_of(block), "ae2:drive" | "ae2:chest" | "ae2:storage_bus" | "ae2:formation_plane" | "ae2:interface" | "ae2:cable_interface")
}

/// Whether a menu button id is one of the dialog's (any id in its range, valid or not, is the dialog's to refuse).
pub(crate) fn is_priority_button(id: i32) -> bool {
    id & !0xF == PRIO
}

/// The value after button `id` from `current` (None for no change): steps saturate at the ends of `i32`, as
/// PriorityScreen's number field holds an int.
pub(crate) fn step(current: i64, id: i32) -> Option<i64> {
    if !is_priority_button(id) {
        return None;
    }
    let i = (id & 0xF) as usize;
    let delta = match i {
        0..=3 => STEP_SIZES[i],
        4..=7 => -STEP_SIZES[i - 4],
        _ => return None,
    };
    let cur = current.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    Some((cur + delta).clamp(i64::from(i32::MIN), i64::from(i32::MAX)))
}

// ---- Server

/// A dialog button on `block`'s menu, on its fields (`fields` is the block's, or the hosted part's side): true when the
/// id was the dialog's (taken, whether it changed anything or not).
pub(crate) fn menu_button(host: &mut dyn ServerHost, player: u128, block: &str, id: i32, fields: &mut Fields) -> bool {
    if !is_priority_button(id) {
        return false;
    }
    if !has_priority(block) {
        return true;
    }
    let current = nbt_i64(&fields.nbt, "priority").clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    let value = match step(current, id) {
        Some(v) if v != current => {
            set_nbt_i64(&mut fields.nbt, "priority", v);
            // The grid's cells were mounted with the old one: mount them again (a storage bus or plane reads its
            // priority each tick).
            if matches!(crate::api::hosts::base_of(block), "ae2:drive" | "ae2:chest") {
                crate::storage::remount(host.dimension());
            }
            v
        }
        _ => current,
    };
    let _ = send_to_player(host, player, NET_PRIORITY, value.to_string().as_bytes());
    true
}

// ---- Client

/// PriorityScreen (priority.json): its window; the NumberEntryWidget's steps (rows at 30 and 72) and field.
pub(crate) const SIZE: [f32; 2] = [176.0, 125.0];
const FIELD: [f32; 4] = [60.0, 55.0, 61.0, 12.0];
/// The field's longest expression.
const FIELD_CHARS: usize = 32;

#[derive(Default)]
struct PrioClient {
    /// PriorityScreen's field, and the value last sent (PriorityMenu.setPriority sends each change).
    text: String,
    sent: Option<i64>,
}

static CLIENT: Mutex<Option<PrioClient>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut PrioClient) -> R) -> R {
    let mut g = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(PrioClient::default))
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// Whether `block`'s open screen shows the tab (the ME chest's own terminal doesn't).
fn shows_tab(block: &str) -> bool {
    has_priority(block) && !(block == "ae2:chest" && crate::screens::chest_term_open())
}

/// `screen_draw`, after the screen: the tab (Icon.WRENCH over a button).
pub(crate) fn draw_tab(block: &str, d: &mut dyn DrawContext, o: [f32; 2]) {
    if !shows_tab(block) {
        return;
    }
    d.gui_nine_slice("widget/button", [o[0] + TAB[0], o[1] + TAB[1], TAB[2], TAB[3]], 0xFFFF_FFFF);
    d.sprite("ae2:gui/states", [32.0, 64.0, 16.0, 16.0], [o[0] + 157.0, o[1] + 3.0, 16.0, 16.0], None);
}

/// `screen_click` on the tab: the server opens PriorityMenu for the block or part (WidgetContainer's priority tab,
/// SwitchGuisPacket.openSubMenu).
pub(crate) fn click_tab(block: &str, at: [f32; 2]) -> Option<Option<i32>> {
    if !shows_tab(block) || !inside(at, TAB) {
        return None;
    }
    crate::craft_screens::send("subopen priority".to_owned());
    Some(Some(crate::screens::CLIENT_ONLY))
}

pub(crate) fn tooltip(host: &dyn ClientHost, block: &str, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    if !shows_tab(block) || !inside(at, TAB) {
        return false;
    }
    lines.push(tr(host, "gui.ae2.Priority", "Priority"));
    true
}

/// The field's value: a whole number (an expression's) within an int, as PriorityScreen's widget takes it.
pub(crate) fn value_of(text: &str) -> Option<i64> {
    crate::mathexpr::whole(text, i64::from(i32::MIN), i64::from(i32::MAX))
}

/// PriorityScreen opened with the host's priority (PriorityMenu's initial data).
pub(crate) fn open_sub(value: i64) {
    with(|c| {
        c.text = value.to_string();
        c.sent = Some(value);
    });
}

/// NumberEntryWidget.setOnChange: each value the field reads goes to the server (PriorityMenu.setPriority).
fn changed(c: &mut PrioClient) {
    if let Some(v) = value_of(&c.text)
        && c.sent != Some(v)
    {
        c.sent = Some(v);
        crate::submenu::send(&format!("prio {v}"));
    }
}

/// PriorityScreen: the title, the steps and field, the insertion and extraction hints.
pub(crate) fn draw_sub(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    spr(d, "ae2:gui/priority", o, [0.0, 0.0], [0.0, 0.0, SIZE[0], SIZE[1]]);
    d.text(&tr(host, "gui.ae2.Priority", "Priority"), [o[0] + 8.0, o[1] + 6.0], TEXT, false);
    for (i, (x, w)) in STEPS.iter().enumerate() {
        button(d, [o[0] + x, o[1] + 30.0, *w, 20.0], &format!("+{}", STEP_SIZES[i]));
        button(d, [o[0] + x, o[1] + 72.0, *w, 20.0], &format!("-{}", STEP_SIZES[i]));
    }
    let [fx, fy, fw, fh] = FIELD;
    d.fill([o[0] + fx - 1.0, o[1] + fy - 1.0, fw + 2.0, fh + 2.0], 0xFFFF_FFFF);
    d.fill([o[0] + fx, o[1] + fy, fw, fh], 0xFF00_0000);
    let text = with(|c| c.text.clone());
    let color = if value_of(&text).is_some() { 0xFFFF_FFFF } else { 0xFFFF_6060 };
    d.text(&format!("{text}_"), [o[0] + fx + 2.0, o[1] + fy + 2.0], color, false);
    d.text(&tr(host, "gui.ae2.PriorityInsertionHint", "Insertion: Higher priority first"), [o[0] + 8.0, o[1] + 98.0], TEXT, false);
    d.text(&tr(host, "gui.ae2.PriorityExtractionHint", "Extraction: Lower priority first"), [o[0] + 8.0, o[1] + 110.0], TEXT, false);
}

fn button(d: &mut dyn DrawContext, r: [f32; 4], label: &str) {
    d.gui_nine_slice("widget/button", r, 0xFFFF_FFFF);
    let w = d.text_width(label);
    d.text(label, [r[0] + (r[2] - w) / 2.0, r[1] + (r[3] - 8.0) / 2.0], 0xFFFF_FFFF, true);
}

/// A press on PriorityScreen: a step changes the field from its value (saturating at the ends of an int). True when
/// it was the screen's.
pub(crate) fn sub_click(at: [f32; 2]) -> bool {
    for (i, (x, w)) in STEPS.iter().enumerate() {
        for (row, sign) in [(30.0, 1), (72.0, -1)] {
            if inside(at, [*x, row, *w, 20.0]) {
                with(|c| {
                    let now = value_of(&c.text).unwrap_or(0);
                    c.text = (now + sign * STEP_SIZES[i]).clamp(i64::from(i32::MIN), i64::from(i32::MAX)).to_string();
                    changed(c);
                });
                return true;
            }
        }
    }
    inside(at, [0.0, 0.0, SIZE[0], SIZE[1]])
}

/// Keys on PriorityScreen (its field has the focus): backspace; Enter saves and goes back (setOnConfirm:
/// savePriority, AESubScreen.goBack). Escape closes the menu as any container screen's does.
pub(crate) fn sub_key(key: &str) -> bool {
    match key {
        "key.keyboard.escape" => return false,
        "key.keyboard.backspace" => with(|c| {
            c.text.pop();
            changed(c);
        }),
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
            with(changed);
            crate::submenu::send("back");
        }
        _ => {}
    }
    true
}

pub(crate) fn sub_typed(ch: char) -> bool {
    with(|c| {
        if crate::mathexpr::allowed(ch) && c.text.len() < FIELD_CHARS {
            if c.text == "0" {
                c.text.clear();
            }
            c.text.push(ch);
            changed(c);
        }
    });
    true
}

pub(crate) fn from_server(channel: &str, data: &[u8]) -> bool {
    if channel != NET_PRIORITY {
        return false;
    }
    let v = std::str::from_utf8(data).ok().and_then(|s| s.trim().parse::<i64>().ok());
    if let Some(v) = v {
        open_sub(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_and_limits() {
        assert_eq!(step(0, PRIO), Some(1));
        assert_eq!(step(0, PRIO + 3), Some(1000));
        assert_eq!(step(5, PRIO + 5), Some(-5));
        assert_eq!(step(i64::from(i32::MAX), PRIO + 3), Some(i64::from(i32::MAX)));
        assert_eq!(step(i64::from(i32::MIN), PRIO + 7), Some(i64::from(i32::MIN)));
        // A saved value past an int (an old world, a hand edit) comes back in range.
        assert_eq!(step(i64::MAX, PRIO), Some(i64::from(i32::MAX)));
        // The query and unknown ids change nothing.
        assert_eq!(step(7, PRIO_QUERY), None);
        assert_eq!(step(7, PRIO + 9), None);
        assert_eq!(step(7, 3), None);
    }

    #[test]
    fn field_values() {
        assert_eq!(value_of("12"), Some(12));
        assert_eq!(value_of("-5"), Some(-5));
        assert_eq!(value_of("2*50"), Some(100));
        // Past an int it stops at the end; not a number yet, nothing is sent.
        assert_eq!(value_of("99999999999"), Some(i64::from(i32::MAX)));
        assert_eq!(value_of("1+"), None);
    }

    #[test]
    fn button_range() {
        assert!(is_priority_button(PRIO));
        assert!(is_priority_button(PRIO_QUERY));
        assert!(!is_priority_button(PRIO | 16));
        assert!(!is_priority_button(crate::autocraft::PP_PRIORITY));
        assert!(!is_priority_button(-1));
    }
}
