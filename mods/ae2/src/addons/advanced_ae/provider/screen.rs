//! Upstream's `SmallAdvPatternProviderScreen` and `AdvPatternProviderScreen`: AE2's provider screen with Filtered Import.

use crate::addons::advanced_ae::wire::{D_FILTERED, PART_MENU, PROVIDER_MENU, SMALL_PROVIDER_MENU};
use crate::api::menu::{
    PROVIDER_BLOCKING, PROVIDER_FILTERED_IMPORT, PROVIDER_LOCK, PROVIDER_SHOW_IN_ACCESS_TERMINAL, PartScreen,
    client_screen_data, open_priority, translate,
};
use mod_api::{ClientHost, DrawContext, MenuScreen, MenuScreenLayout, MenuScreenOpen, ScreenSlot, Text};

struct Panel {
    background: &'static str,
    height: f32,
    patterns: usize,
    patterns_top: f32,
    returns_top: f32,
}

const SMALL: Panel = Panel { background: "ae2:gui/pattern_provider", height: 213.0, patterns: 9, patterns_top: 45.0, returns_top: 97.0 };
const EXTENDED: Panel = Panel { background: "advanced_ae:gui/adv_pattern_provider", height: 243.0, patterns: 36, patterns_top: 42.0, returns_top: 127.0 };

const WIDTH: f32 = 176.0;
const COLUMNS: usize = 9;
const RETURN_SLOTS: usize = 9;
const TEXT: u32 = 0xFF40_4040;
const CLIENT_ONLY: i32 = -1;
const AE2_ICONS: &str = "ae2:gui/states";
const AAE_ICONS: &str = "advanced_ae:gui/states";
const TOOLBAR: [[f32; 2]; 4] = [[-18.0, 8.0], [-18.0, 28.0], [-18.0, 48.0], [-18.0, 68.0]];
const BUTTONS: [i32; 4] = [PROVIDER_BLOCKING, PROVIDER_LOCK, PROVIDER_SHOW_IN_ACCESS_TERMINAL, PROVIDER_FILTERED_IMPORT];
const PRIORITY_TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];
const LOCK_ICONS: [[f32; 2]; 5] = [[160.0, 0.0], [16.0, 0.0], [0.0, 0.0], [32.0, 0.0], [112.0, 0.0]];

fn panel(menu: &str) -> Option<&'static Panel> {
    match menu {
        SMALL_PROVIDER_MENU | PART_MENU => Some(&SMALL),
        PROVIDER_MENU => Some(&EXTENDED),
        _ => None,
    }
}

fn slot_position(p: &Panel, i: usize) -> [f32; 2] {
    if i < p.patterns {
        [8.0 + 18.0 * (i % COLUMNS) as f32, p.patterns_top + 18.0 * (i / COLUMNS) as f32]
    } else {
        [8.0 + 18.0 * (i - p.patterns) as f32, p.returns_top]
    }
}

fn layout(p: &Panel) -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: p.height,
        slots: (0..p.patterns + RETURN_SLOTS)
            .map(|i| Some(ScreenSlot { position: slot_position(p, i), ..ScreenSlot::default() }))
            .collect(),
        inventory_x: 8.0,
        inventory_y: p.height - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn value(data: &[i32], i: usize) -> i32 {
    data.get(i).copied().unwrap_or(0)
}

/// Each toolbar button's icon sheet and corner for the menu's data.
fn icons(data: &[i32]) -> [(&'static str, [f32; 2]); 4] {
    [
        (AE2_ICONS, if value(data, 0) != 0 { [80.0, 16.0] } else { [64.0, 16.0] }),
        (AE2_ICONS, LOCK_ICONS[value(data, 1).clamp(0, 4) as usize]),
        (AE2_ICONS, if value(data, 3) != 0 { [80.0, 80.0] } else { [64.0, 80.0] }),
        (AAE_ICONS, if value(data, D_FILTERED) != 0 { [144.0, 0.0] } else { [160.0, 0.0] }),
    ]
}

fn draw(p: &Panel, host: &dyn ClientHost, data: &[i32], d: &mut dyn DrawContext, o: [f32; 2]) {
    d.sprite(p.background, [0.0, 0.0, WIDTH, p.height], [o[0], o[1], WIDTH, p.height], None);
    let label = |d: &mut dyn DrawContext, key: &str, fallback: &str, y: f32| {
        d.text(&translate(host, key, fallback), [o[0] + 8.0, o[1] + y], TEXT, false);
    };
    label(d, "gui.advanced_ae.AdvPatternProvider", "ME Adv. Pattern Provider", 6.0);
    label(d, "gui.ae2.Patterns", "Patterns", p.patterns_top - 11.0);
    label(d, "gui.ae2.ReturnInventory", "Return Inventory", p.returns_top - 11.0);
    label(d, "container.inventory", "Inventory", p.height - 93.0);
    // RestrictedInputSlot ENCODED_PATTERN's background icon (an item in the slot covers it).
    for i in 0..p.patterns {
        let at = slot_position(p, i);
        d.sprite(AE2_ICONS, [240.0, 112.0, 16.0, 16.0], [o[0] + at[0], o[1] + at[1], 16.0, 16.0], Some(0x60FF_FFFF));
    }
    for (at, (sheet, icon)) in TOOLBAR.into_iter().zip(icons(data)) {
        let to = [o[0] + at[0], o[1] + at[1], 16.0, 16.0];
        d.sprite(AE2_ICONS, [240.0, 240.0, 16.0, 16.0], to, None);
        d.sprite(sheet, [icon[0], icon[1], 16.0, 16.0], to, None);
    }
    d.gui_nine_slice("widget/button", [o[0] + PRIORITY_TAB[0], o[1] + PRIORITY_TAB[1], PRIORITY_TAB[2], PRIORITY_TAB[3]], 0xFFFF_FFFF);
    d.sprite(AE2_ICONS, [32.0, 64.0, 16.0, 16.0], [o[0] + PRIORITY_TAB[0] + 3.0, o[1] + PRIORITY_TAB[1] + 3.0, 16.0, 16.0], None);
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn toolbar_at(at: [f32; 2]) -> Option<usize> {
    TOOLBAR.iter().position(|b| inside(at, [b[0], b[1], 16.0, 16.0]))
}

fn click(at: [f32; 2]) -> Option<i32> {
    if let Some(i) = toolbar_at(at) {
        return Some(BUTTONS[i]);
    }
    if inside(at, PRIORITY_TAB) {
        open_priority();
        return Some(CLIENT_ONLY);
    }
    None
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2]) -> Vec<String> {
    let tr = |key: &str, fallback: &str| translate(host, key, fallback);
    match toolbar_at(at) {
        Some(0) => vec![
            tr("gui.tooltips.ae2.InterfaceBlockingMode", "Blocking Mode"),
            "§7Do not push new inputs while a machine still holds a pattern's input".to_owned(),
        ],
        Some(1) => vec![tr("gui.tooltips.ae2.LockCraftingMode", "Lock Crafting")],
        Some(2) => vec![
            tr("gui.ae2.PatternAccessTerminal", "Pattern Access Terminal"),
            format!("§7{}", tr("gui.ae2.PatternAccessTerminalHint", "Show Or Hide on Pattern Access Terminal.")),
        ],
        Some(_) => {
            let title = tr("gui.tooltips.advanced_ae.FilteredImport", "Filtered Import");
            if value(data, D_FILTERED) == 0 {
                return vec![title, format!("§7{}", tr("gui.tooltips.advanced_ae.FilteredImportOff", "Input is unrestricted"))];
            }
            let on = tr("gui.tooltips.advanced_ae.FilteredImportOn", "Input must match crafting outputs while crafting jobs are active");
            // The engine has no tank admission hook, so fluid returns stay unfiltered.
            vec![title, format!("§7{on}"), "§7Items only".to_owned()]
        }
        None if inside(at, PRIORITY_TAB) => vec![tr("gui.ae2.Priority", "Priority")],
        None => Vec::new(),
    }
}

pub(super) fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let p = panel(open.menu)?;
    Some(
        MenuScreen::new(layout(p))
            .with_draw(move |host, frame, d| draw(p, host, frame.data, d, frame.origin))
            .with_click(|_, frame, _right| click(frame.at))
            .with_tooltip(|host, frame, slot, lines| {
                if slot.is_none() && lines.is_empty() {
                    lines.extend(tooltip(host, frame.data, frame.at).into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

/// The cable bus part's screen: the 9-slot one, reading the open side's data from the last draw or click.
pub(super) fn part_screen() -> PartScreen {
    PartScreen {
        layout: || layout(&SMALL),
        draw: |host, d, o| draw(&SMALL, host, &client_screen_data(), d, o),
        click: |_, at, _right| click(at).map(Some),
        tooltip: |host, at, lines| {
            let own = tooltip(host, &client_screen_data(), at);
            let handled = !own.is_empty();
            lines.extend(own);
            handled
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(l: &MenuScreenLayout) -> Vec<[f32; 2]> {
        l.slots.iter().map(|s| s.as_ref().expect("slot shown").position).collect()
    }

    #[test]
    fn small_screens_have_18_slots_where_upstream_puts_them() {
        for l in [layout(panel(SMALL_PROVIDER_MENU).expect("small")), (part_screen().layout)()] {
            let at = positions(&l);
            assert_eq!(at.len(), 18);
            assert_eq!([at[0], at[8], at[9], at[17]], [[8.0, 45.0], [152.0, 45.0], [8.0, 97.0], [152.0, 97.0]]);
            assert_eq!((l.width, l.height, l.inventory_x, l.inventory_y), (176.0, 213.0, 8.0, 131.0));
            assert!(l.own_labels && l.own_background);
        }
    }

    #[test]
    fn extended_screen_has_45_slots_where_upstream_puts_them() {
        let l = layout(panel(PROVIDER_MENU).expect("extended"));
        let at = positions(&l);
        assert_eq!(at.len(), 45);
        assert_eq!([at[0], at[35], at[36], at[44]], [[8.0, 42.0], [152.0, 96.0], [8.0, 127.0], [152.0, 127.0]]);
        assert_eq!((l.width, l.height, l.inventory_x, l.inventory_y), (176.0, 243.0, 8.0, 161.0));
        assert!(l.own_labels && l.own_background);
    }

    #[test]
    fn slots_are_disjoint_and_inside_the_panel_above_the_inventory() {
        for p in [&SMALL, &EXTENDED] {
            let l = layout(p);
            let at = positions(&l);
            for (i, a) in at.iter().enumerate() {
                assert!(a[0] >= 0.0 && a[0] + 16.0 <= l.width, "slot {i} leaves the panel sideways");
                assert!(a[1] >= 0.0 && a[1] + 16.0 < l.inventory_y, "slot {i} reaches the inventory");
                for (j, b) in at.iter().enumerate().skip(i + 1) {
                    assert!(a[0] + 16.0 <= b[0] || b[0] + 16.0 <= a[0] || a[1] + 16.0 <= b[1] || b[1] + 16.0 <= a[1], "slots {i} and {j} overlap");
                }
            }
        }
    }

    #[test]
    fn only_the_three_provider_menus_have_a_screen_here() {
        assert!(panel(PART_MENU).is_some());
        assert!(panel("ae2:pattern_provider").is_none());
    }

    #[test]
    fn toolbar_clicks_send_the_four_provider_ids() {
        assert_eq!(click([-10.0, 15.0]), Some(PROVIDER_BLOCKING));
        assert_eq!(click([-10.0, 35.0]), Some(PROVIDER_LOCK));
        assert_eq!(click([-10.0, 55.0]), Some(PROVIDER_SHOW_IN_ACCESS_TERMINAL));
        assert_eq!(click([-10.0, 75.0]), Some(PROVIDER_FILTERED_IMPORT));
        assert_eq!(click([-10.0, 90.0]), None);
        assert_eq!(click([100.0, 100.0]), None);
    }

    #[test]
    fn filtered_import_icon_follows_data_slot_4() {
        assert_eq!(icons(&[0, 0, 0, 0, 1])[3], (AAE_ICONS, [144.0, 0.0]));
        assert_eq!(icons(&[1, 1, 0, 1, 0])[3], (AAE_ICONS, [160.0, 0.0]));
        assert_eq!(icons(&[])[3], (AAE_ICONS, [160.0, 0.0]));
    }
}
