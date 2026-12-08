//! Upstream `ReactionChamberScreen` over `reaction_chamber.json`.

use super::{Fluids, fluids, sides};
use crate::addons::advanced_ae::wire::{
    BTN_AUTO_EXPORT, BTN_FLUSH_IN, BTN_FLUSH_OUT, BTN_TANK_IN, BTN_TANK_OUT, CARDS, D_FLAGS, D_IN_MB, D_MAX, D_OUT_MB,
    D_PROGRESS, INPUTS, OUTPUT, REACTION_CHAMBER_MENU, SLOTS, TANK_IN, TANK_MB, TANK_OUT,
};
use crate::api::menu::{side_panel, state_button, translate};
use mod_api::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 180.0;
const INVENTORY: [f32; 2] = [8.0, 98.0];
const BACKGROUND: &str = "advanced_ae:gui/reaction_chamber";
pub(super) const ICONS: &str = "advanced_ae:gui/states";
pub(super) const AE2_ICONS: &str = "ae2:gui/states";
pub(super) const BUTTON_FRAME: [f32; 4] = [240.0, 240.0, 16.0, 16.0];
pub(super) const CLEAR_SMALL: [f32; 4] = [0.0, 16.0, 16.0, 16.0];
const DIRECTION_OUTPUT: [f32; 4] = [32.0, 0.0, 16.0, 16.0];
const UPGRADE_ICON: [f32; 4] = [240.0, 208.0, 16.0, 16.0];
const TEXT: u32 = 0xFF40_4040;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const PROGRESS: [f32; 4] = [140.0, 42.0, 6.0, 18.0];
const POWER_ALERT: [f32; 4] = [117.0, 68.0, 18.0, 18.0];
const AUTO_EXPORT_BUTTON: [f32; 4] = [-20.0, 8.0, 16.0, 16.0];
const SIDES_BUTTON: [f32; 4] = [-20.0, 28.0, 16.0, 16.0];
const FLAG_AUTO_EXPORT: i32 = 1 << 0;
const FLAG_NO_POWER: i32 = 1 << 1;
const PLAYER_SLOTS: usize = 36;

struct Gauge {
    tank: usize,
    data: usize,
    rect: [f32; 4],
    flush: [f32; 4],
    click: i32,
    flush_click: i32,
}

const GAUGES: [Gauge; 2] = [
    Gauge { tank: TANK_IN, data: D_IN_MB, rect: [9.0, 21.0, 16.0, 58.0], flush: [28.0, 72.0, 8.0, 8.0], click: BTN_TANK_IN, flush_click: BTN_FLUSH_IN },
    Gauge { tank: TANK_OUT, data: D_OUT_MB, rect: [151.0, 21.0, 16.0, 58.0], flush: [140.0, 72.0, 8.0, 8.0], click: BTN_TANK_OUT, flush_click: BTN_FLUSH_OUT },
];

pub(super) fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

pub(super) fn offset(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

pub(super) fn value(data: &[i32], slot: usize) -> i32 {
    data.get(slot).copied().unwrap_or(0)
}

fn auto_export(data: &[i32]) -> bool {
    value(data, D_FLAGS) & FLAG_AUTO_EXPORT != 0
}

fn no_power(data: &[i32]) -> bool {
    value(data, D_FLAGS) & FLAG_NO_POWER != 0
}

/// Menu order: the container's slots, then the player's three rows and the hotbar.
fn slot_position(slot: usize) -> [f32; 2] {
    let grid = |i: usize, columns: usize, [x, y]: [f32; 2]| [x + 18.0 * (i % columns) as f32, y + 18.0 * (i / columns) as f32];
    if INPUTS.contains(&slot) {
        grid(slot - INPUTS.start, 3, [42.0, 24.0])
    } else if slot == OUTPUT {
        [118.0, 43.0]
    } else if CARDS.contains(&slot) {
        grid(slot - CARDS.start, 1, [WIDTH + 10.0, 8.0])
    } else {
        let i = slot - SLOTS;
        let [x, y] = grid(i, 9, INVENTORY);
        if i < 27 { [x, y] } else { [x, y + 4.0] }
    }
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..SLOTS).map(|i| Some(ScreenSlot { position: slot_position(i), no_item_icon: None })).collect(),
        inventory_x: INVENTORY[0],
        inventory_y: INVENTORY[1],
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// The side panel exists only while auto-export is on, and stays closed once it was turned off.
fn panel_open(open: &AtomicBool, data: &[i32]) -> bool {
    if !auto_export(data) {
        open.store(false, Ordering::Relaxed);
    }
    open.load(Ordering::Relaxed)
}

// Items draw over the screen and a slot takes its own presses, so the slots under the panel are hidden.
fn show_slots(host: &dyn ClientHost, panel: bool) {
    for slot in 0..SLOTS + PLAYER_SLOTS {
        let at = slot_position(slot);
        if !sides::covers(at) {
            continue;
        }
        if host.set_screen_slot(REACTION_CHAMBER_MENU, slot, (!panel).then_some(at)).is_err() {
            return;
        }
    }
}

fn fill_height(mb: i32) -> i32 {
    58 * mb.clamp(0, TANK_MB) / TANK_MB
}

/// A gauge's fluid and its amount; None while the tank is empty.
fn content<'a>(gauge: &Gauge, data: &[i32], fluids: &'a Fluids) -> Option<(&'a str, i32)> {
    let mb = value(data, gauge.data);
    fluids[gauge.tank].as_deref().filter(|_| mb > 0).map(|id| (id, mb))
}

fn buckets(mb: i32) -> String {
    let text = format!("{:.3}", f64::from(mb) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn amount_text(template: &str, mb: i32) -> String {
    template.replacen("%s", &buckets(mb), 1).replacen("%s", &buckets(TANK_MB), 1)
}

/// The progress bar's steps done and in all.
fn progress(data: &[i32]) -> (i32, i32) {
    let total = value(data, D_MAX).max(1);
    (value(data, D_PROGRESS).clamp(0, total), total)
}

fn draw_gauge(d: &mut dyn DrawContext, o: [f32; 2], gauge: &Gauge, data: &[i32], fluids: &Fluids) {
    let Some((id, mb)) = content(gauge, data, fluids) else { return };
    let height = fill_height(mb) as f32;
    let [x, y, w, h] = offset(o, gauge.rect);
    let bottom = y + h;
    let _ = d.with_scissor([x, bottom - height, w, height], &mut |d| {
        for tile in 0..(height / 16.0).ceil() as usize {
            d.fluid(id, [x, bottom - 16.0 * (tile + 1) as f32], 16.0);
        }
    });
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2], panel: bool) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite(BACKGROUND, [0.0, 0.0, WIDTH, HEIGHT], offset(o, [0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.advanced_ae.ReactionChamber", "Reaction Chamber"), point([10.0, 5.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, 87.0]), TEXT, false);
    side_panel(d, o, WIDTH, CARDS.len());
    for slot in CARDS {
        let [x, y] = slot_position(slot);
        d.sprite(AE2_ICONS, UPGRADE_ICON, offset(o, [x, y, 16.0, 16.0]), Some(0x66FF_FFFF));
    }
    let fluids = fluids();
    for gauge in &GAUGES {
        draw_gauge(d, o, gauge, data, &fluids);
        d.sprite(ICONS, CLEAR_SMALL, offset(o, gauge.flush), None);
    }
    let (done, total) = progress(data);
    let height = (18 * done / total) as f32;
    if height > 0.0 {
        let [x, y, w, h] = PROGRESS;
        d.sprite(BACKGROUND, [176.0, h - height, w, height], offset(o, [x, y + h - height, w, height]), None);
    }
    if no_power(data) {
        d.sprite(BACKGROUND, [182.0, 0.0, 18.0, 18.0], offset(o, POWER_ALERT), None);
    }
    let exporting = auto_export(data);
    let icon = if exporting { [128.0, 96.0] } else { [112.0, 96.0] };
    state_button(d, o, [AUTO_EXPORT_BUTTON[0], AUTO_EXPORT_BUTTON[1]], icon);
    if exporting {
        d.sprite(AE2_ICONS, BUTTON_FRAME, offset(o, SIDES_BUTTON), None);
        d.sprite(ICONS, DIRECTION_OUTPUT, offset(o, SIDES_BUTTON), None);
    }
    if panel {
        sides::draw(host, d, data, o);
    }
}

fn click(data: &[i32], at: [f32; 2], open: &AtomicBool) -> Option<i32> {
    let panel = panel_open(open, data);
    if inside(at, AUTO_EXPORT_BUTTON) {
        return Some(BTN_AUTO_EXPORT);
    }
    if auto_export(data) && inside(at, SIDES_BUTTON) {
        open.store(!panel, Ordering::Relaxed);
        return Some(CLIENT_ONLY);
    }
    if let Some(press) = sides::press(at).filter(|_| panel) {
        return Some(match press {
            sides::Press::Send(id) => id,
            sides::Press::Back => {
                open.store(false, Ordering::Relaxed);
                CLIENT_ONLY
            }
            sides::Press::Blank => CLIENT_ONLY,
        });
    }
    GAUGES.iter().find_map(|g| {
        if inside(at, g.rect) {
            Some(g.click)
        } else {
            inside(at, g.flush).then_some(g.flush_click)
        }
    })
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2], panel: bool) -> Vec<String> {
    let t = |key: &str, fallback: &str| translate(host, key, fallback);
    if panel && sides::press(at).is_some() {
        return sides::tooltip(host, at);
    }
    if inside(at, AUTO_EXPORT_BUTTON) {
        let state = if auto_export(data) {
            t("gui.tooltips.ae2.AutoExportOn", "Produced items will be auto-exported through any extraction side.")
        } else {
            t("gui.tooltips.ae2.AutoExportOff", "Produced items will be not be auto-exported.")
        };
        return vec![t("gui.tooltips.ae2.AutoExport", "Auto-Export"), format!("§7{state}")];
    }
    if auto_export(data) && inside(at, SIDES_BUTTON) {
        let hint = t("gui.tooltips.ae2addonlib.DirectionalOutputHint", "Configure which directions are allowed for output auto-export");
        return vec![t("gui.tooltips.ae2addonlib.DirectionalOutput", "Directional Output"), format!("§7{hint}")];
    }
    if no_power(data) && inside(at, POWER_ALERT) {
        let details = t(
            "gui.tooltips.advanced_ae.InsufficientPowerDetails",
            "Unable to extract enough power for full speed progress. Check guide for possible solutions.",
        );
        return vec![format!("§c{}", t("gui.tooltips.advanced_ae.InsufficientPower", "Insufficient Power")), format!("§7{details}")];
    }
    if inside(at, PROGRESS) {
        let (done, total) = progress(data);
        return vec![format!("{}%", done * 100 / total)];
    }
    for gauge in &GAUGES {
        if inside(at, gauge.rect) {
            return match content(gauge, data, &fluids()) {
                Some((id, mb)) => {
                    let amount = amount_text(&t("gui.tooltips.ae2addonlib.TankAmount", "%s / %s B"), mb);
                    vec![host.fluid_name(id), format!("§7{amount}")]
                }
                None => vec![t("gui.tooltips.ae2addonlib.TankEmpty", "Empty")],
            };
        }
        if inside(at, gauge.flush) {
            let hint = t("gui.tooltips.ae2addonlib.ClearFluidButtonHint", "Flush the remaining fluid from the machine.");
            return vec![t("gui.tooltips.ae2addonlib.ClearButton", "Clear"), format!("§7{hint}")];
        }
    }
    Vec::new()
}

pub(super) fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let open = Arc::new(AtomicBool::new(false));
    let (on_draw, on_click, on_tooltip) = (open.clone(), open.clone(), open);
    Some(
        MenuScreen::new(layout())
            .with_draw(move |host, frame, d| {
                let panel = panel_open(&on_draw, frame.data);
                show_slots(host, panel);
                draw(host, d, frame.data, frame.origin, panel);
            })
            .with_click(move |_host, frame, _right| click(frame.data, frame.at, &on_click))
            .with_tooltip(move |host, frame, _slot, lines| {
                // A filled slot arrives with its item's lines, which stay as they are.
                if lines.is_empty() {
                    let own = tooltip(host, frame.data, frame.at, panel_open(&on_tooltip, frame.data));
                    lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::wire::{BTN_SIDE, DATA_SLOTS};

    fn data(flags: i32) -> [i32; DATA_SLOTS] {
        let mut data = [0; DATA_SLOTS];
        data[D_FLAGS] = flags;
        data
    }

    fn centre(r: [f32; 4]) -> [f32; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn the_layout_has_upstreams_slots() {
        let layout = layout();
        assert_eq!((layout.width, layout.height), (176.0, 180.0));
        assert_eq!((layout.inventory_x, layout.inventory_y), (8.0, 98.0));
        assert_eq!(layout.slots.len(), 14);
        let at = |i: usize| layout.slots[i].as_ref().unwrap().position;
        assert_eq!(at(0), [42.0, 24.0]);
        assert_eq!(at(8), [78.0, 60.0]);
        assert_eq!(at(OUTPUT), [118.0, 43.0]);
        assert_eq!(at(CARDS.start), [186.0, 8.0]);
        assert_eq!(at(CARDS.start + 3), [186.0, 62.0]);
        assert_eq!(slot_position(SLOTS), [8.0, 98.0]);
        assert_eq!(slot_position(SLOTS + 27), [8.0, 156.0]);
    }

    #[test]
    fn no_two_slots_overlap() {
        let all: Vec<[f32; 2]> = (0..SLOTS + PLAYER_SLOTS).map(slot_position).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!((a[0] - b[0]).abs() >= 18.0 || (a[1] - b[1]).abs() >= 18.0, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn tanks_fill_from_empty_to_58_pixels() {
        assert_eq!([0, 8000, 16000].map(fill_height), [0, 29, 58]);
        assert_eq!([-1, 20_000].map(fill_height), [0, 58]);
    }

    #[test]
    fn tank_amounts_are_buckets_with_up_to_3_decimals() {
        assert_eq!(amount_text("%s / %s B", 100), "0.1 / 16 B");
        assert_eq!(amount_text("%s / %s B", 1), "0.001 / 16 B");
        assert_eq!(amount_text("%s / %s B", 10_000), "10 / 16 B");
        assert_eq!(amount_text("%s / %s B", 16_000), "16 / 16 B");
    }

    #[test]
    fn each_gauge_shows_its_own_tank() {
        let mut fluids: Fluids = [None, None];
        fluids[TANK_IN] = Some("minecraft:water".to_owned());
        fluids[TANK_OUT] = Some("minecraft:lava".to_owned());
        let mut data = data(0);
        data[D_IN_MB] = 500;
        let [input, output] = &GAUGES;
        assert_eq!(content(input, &data, &fluids), Some(("minecraft:water", 500)));
        assert_eq!(content(output, &data, &fluids), None);
        data[D_OUT_MB] = 250;
        assert_eq!(content(output, &data, &fluids), Some(("minecraft:lava", 250)));
        assert_eq!(content(input, &data, &[None, None]), None);
    }

    #[test]
    fn tanks_and_flush_buttons_send_their_ids() {
        let open = AtomicBool::new(false);
        let press = |at| click(&data(0), at, &open);
        assert_eq!(press(centre([9.0, 21.0, 16.0, 58.0])), Some(BTN_TANK_IN));
        assert_eq!(press(centre([151.0, 21.0, 16.0, 58.0])), Some(BTN_TANK_OUT));
        assert_eq!(press(centre([28.0, 72.0, 8.0, 8.0])), Some(BTN_FLUSH_IN));
        assert_eq!(press(centre([140.0, 72.0, 8.0, 8.0])), Some(BTN_FLUSH_OUT));
        assert_eq!(press(centre(AUTO_EXPORT_BUTTON)), Some(BTN_AUTO_EXPORT));
        assert_eq!(press(centre(PROGRESS)), None);
    }

    #[test]
    fn the_side_panel_follows_auto_export() {
        let open = AtomicBool::new(false);
        let front = centre(sides::button(0));
        assert_eq!(click(&data(0), centre(SIDES_BUTTON), &open), None);
        assert_eq!(click(&data(FLAG_AUTO_EXPORT), front, &open), None);
        assert_eq!(click(&data(FLAG_AUTO_EXPORT), centre(SIDES_BUTTON), &open), Some(CLIENT_ONLY));
        assert!(panel_open(&open, &data(FLAG_AUTO_EXPORT)));
        assert_eq!(click(&data(FLAG_AUTO_EXPORT), front, &open), Some(BTN_SIDE));
        assert!(!panel_open(&open, &data(0)));
        assert!(!panel_open(&open, &data(FLAG_AUTO_EXPORT)));
        click(&data(FLAG_AUTO_EXPORT), centre(SIDES_BUTTON), &open);
        click(&data(FLAG_AUTO_EXPORT), centre(SIDES_BUTTON), &open);
        assert!(!panel_open(&open, &data(FLAG_AUTO_EXPORT)));
    }

    #[test]
    fn the_open_panel_takes_the_presses_under_it() {
        let open = AtomicBool::new(true);
        let on = data(FLAG_AUTO_EXPORT);
        let alert_below_back = [POWER_ALERT[0] + 1.0, POWER_ALERT[1] + 5.0];
        assert_eq!(sides::press(alert_below_back), Some(sides::Press::Blank));
        assert_eq!(click(&on, alert_below_back, &open), Some(CLIENT_ONLY));
        assert!(open.load(Ordering::Relaxed));
        assert_eq!(click(&on, centre([9.0, 21.0, 16.0, 58.0]), &open), Some(BTN_TANK_IN));
        assert_eq!(click(&on, centre(sides::BACK_BUTTON), &open), Some(CLIENT_ONLY));
        assert!(!open.load(Ordering::Relaxed));
    }
}
