//! The tag and mod export buses' screens: upstream `tag_export_bus.json` and `mod_export_bus.json` over the storage buses' textures.

use super::fields::{Input, wrapped_tail};
use super::{MOD_EXPORT_BUS_MENU, TAG_EXPORT_BUS_MENU, WIDTH, card_slots, inside, logic};
use crate::api::menu::{
    PART_BACK, PART_REDSTONE, PartScreen, ScreenTickFn, client_part_setting, client_screen_data, register_part_screen, register_screen_input,
    send_part_setting, side_panel, state_button, translate,
};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

const TEXT: u32 = 0xFF40_4040;
const HINT: u32 = 0xFF80_8080;
const FOCUSED: u32 = 0xFFFF_FFFF;
const IDLE: u32 = 0xFFA0_A0A0;
const ROW: f32 = 10.0;
const RIGHT_EDGE: f32 = WIDTH - 8.0;

type Words = (&'static str, &'static str);

struct TextBox {
    rect: [f32; 4],
    setting: &'static str,
    hint: Words,
}

struct Label {
    words: Words,
    at: [f32; 2],
    right_aligned: bool,
}

struct Screen {
    texture: &'static str,
    height: f32,
    cards: usize,
    title: Words,
    boxes: &'static [TextBox],
    labels: &'static [Label],
}

const TAG_HINT: Words = ("gui.expatternprovider.tag_storage_bus.tooltip", "Input tag here");

const SCREENS: [Screen; 2] = [
    Screen {
        texture: "extendedae:gui/tag_storage_bus",
        height: 209.0,
        cards: 4,
        title: ("gui.expatternprovider.tag_export_bus", "ME Tag Export Bus"),
        boxes: &[
            TextBox { rect: [8.0, 26.0, 160.0, 26.0], setting: logic::ORE_EXP, hint: TAG_HINT },
            TextBox { rect: [8.0, 66.0, 160.0, 26.0], setting: logic::ORE_EXP_2, hint: TAG_HINT },
        ],
        labels: &[
            Label { words: ("gui.expatternprovider.tag_storage_bus.whitelist", "Whitelist Filter"), at: [8.0, 54.0], right_aligned: false },
            Label { words: ("gui.expatternprovider.tag_storage_bus.blacklist", "Blacklist Filter"), at: [RIGHT_EDGE, 56.0], right_aligned: true },
            Label { words: ("gui.expatternprovider.tag_storage_bus.desc.01", "& = AND    | = OR"), at: [8.0, 94.0], right_aligned: false },
            Label { words: ("gui.expatternprovider.tag_storage_bus.desc.02", "^ = XOR"), at: [RIGHT_EDGE, 94.0], right_aligned: true },
            Label { words: ("gui.expatternprovider.tag_storage_bus.desc.03", "() for priority    * for wildcard"), at: [8.0, 104.0], right_aligned: false },
        ],
    },
    Screen {
        texture: "extendedae:gui/mod_storage_bus",
        height: 144.0,
        cards: 4,
        title: ("gui.expatternprovider.mod_export_bus", "ME Mod Export Bus"),
        boxes: &[TextBox {
            rect: [8.0, 27.0, 120.0, 12.0],
            setting: logic::MOD_ID,
            hint: ("gui.expatternprovider.mod_storage_bus.tooltip", "Input mod name/id here"),
        }],
        labels: &[],
    },
];

const TAG: usize = 0;
const MOD: usize = 1;

static INPUT: LazyLock<Mutex<Input>> = LazyLock::new(Default::default);
static OPEN: AtomicUsize = AtomicUsize::new(TAG);

fn input() -> MutexGuard<'static, Input> {
    INPUT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn client_forget() {
    *input() = Input::default();
    OPEN.store(TAG, Ordering::Relaxed);
}

const REDSTONE_PLACE: [f32; 2] = [-18.0, 8.0];
const REDSTONE_RECT: [f32; 4] = [REDSTONE_PLACE[0], REDSTONE_PLACE[1], 16.0, 16.0];
const REDSTONE_MODES: [&str; 3] = ["Active with signal", "Active without signal", "Active once per pulse"];

fn redstone_mode(data: &[i32]) -> Option<usize> {
    let v = data.get(1).copied().unwrap_or(-1);
    (v >= 0).then(|| v.clamp(0, 2) as usize)
}

pub(super) fn register() {
    for (menu, k) in [(TAG_EXPORT_BUS_MENU, TAG), (MOD_EXPORT_BUS_MENU, MOD)] {
        let screen = match k {
            TAG => PartScreen { layout: layout::<TAG>, draw: draw::<TAG>, click: click::<TAG>, tooltip },
            _ => PartScreen { layout: layout::<MOD>, draw: draw::<MOD>, click: click::<MOD>, tooltip },
        };
        register_part_screen(menu, screen);
        // The tick is the same for both screens, so only one of them asks for it.
        register_screen_input(menu, on_key, on_char, (k == TAG).then_some(on_tick as ScreenTickFn));
    }
}

fn layout<const K: usize>() -> MenuScreenLayout {
    let screen = &SCREENS[K];
    OPEN.store(K, Ordering::Relaxed);
    input().open(screen.boxes.len());
    MenuScreenLayout {
        width: WIDTH,
        height: screen.height,
        slots: card_slots(screen.cards),
        inventory_x: 8.0,
        inventory_y: screen.height - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn rows_of(rect: [f32; 4]) -> usize {
    (((rect[3] - 4.0) / ROW) as usize).max(1)
}

fn draw_box(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], b: &TextBox, text: &str, focused: bool) {
    let [x, y, w, h] = b.rect;
    d.fill([o[0] + x, o[1] + y, w, h], if focused { FOCUSED } else { IDLE });
    d.fill([o[0] + x + 1.0, o[1] + y + 1.0, w - 2.0, h - 2.0], 0xFF00_0000);
    if text.is_empty() && !focused {
        d.text(&translate(host, b.hint.0, b.hint.1), [o[0] + x + 3.0, o[1] + y + 2.0], HINT, false);
        return;
    }
    let shown = if focused { format!("{text}_") } else { text.to_owned() };
    let lines = wrapped_tail(&shown, w - 6.0, rows_of(b.rect), |s| d.text_width(s));
    for (i, line) in lines.iter().enumerate() {
        d.text(line, [o[0] + x + 3.0, o[1] + y + 2.0 + ROW * i as f32], 0xFFFF_FFFF, true);
    }
}

fn draw<const K: usize>(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let screen = &SCREENS[K];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite(screen.texture, [0.0, 0.0, WIDTH, screen.height], [o[0], o[1], WIDTH, screen.height], None);
    side_panel(d, o, WIDTH, screen.cards);
    d.text(&translate(host, screen.title.0, screen.title.1), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, screen.height - 93.0]), TEXT, false);
    for label in screen.labels {
        let text = translate(host, label.words.0, label.words.1);
        let x = if label.right_aligned { label.at[0] - d.text_width(&text) } else { label.at[0] };
        d.text(&text, point([x, label.at[1]]), TEXT, false);
    }
    let mut input = input();
    input.show(|i| client_part_setting(screen.boxes[i].setting));
    for (i, b) in screen.boxes.iter().enumerate() {
        draw_box(host, d, o, b, input.text(i), input.focus() == Some(i));
    }
    if let Some(v) = redstone_mode(&client_screen_data()) {
        state_button(d, o, REDSTONE_PLACE, [[16.0, 0.0], [0.0, 0.0], [32.0, 0.0]][v]);
    }
}

fn click<const K: usize>(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    if redstone_mode(&client_screen_data()).is_some() && inside(at, REDSTONE_RECT) {
        return Some(Some(if right { PART_REDSTONE | PART_BACK } else { PART_REDSTONE }));
    }
    press::<K>(at, right)
}

fn press<const K: usize>(at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let hit = SCREENS[K].boxes.iter().position(|b| inside(at, b.rect));
    let mut input = input();
    input.focus_on(hit);
    if let Some(i) = hit.filter(|_| right) {
        input.clear(i);
    }
    hit.map(|_| None)
}

fn tooltip(_host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let Some(v) = redstone_mode(&client_screen_data()) else { return false };
    if inside(at, REDSTONE_RECT) {
        lines.push("Redstone Mode".to_owned());
        lines.push(format!("§7{}", REDSTONE_MODES[v]));
        return true;
    }
    false
}

fn on_key(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    input().key(key)
}

fn on_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    input().typed(ch)
}

fn on_tick(_host: &mut dyn ClientHost) {
    let edit = input().tick();
    if let Some((i, text)) = edit {
        send_part_setting(SCREENS[OPEN.load(Ordering::Relaxed)].boxes[i].setting, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SCREEN: Mutex<()> = Mutex::new(());

    fn serial() -> MutexGuard<'static, ()> {
        SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn the_layouts_are_176_wide_with_the_inventory_below_the_texture() {
        let _serial = serial();
        let tag = layout::<TAG>();
        assert_eq!((tag.width, tag.height, tag.inventory_y), (176.0, 209.0, 127.0));
        let modid = layout::<MOD>();
        assert_eq!((modid.width, modid.height, modid.inventory_y), (176.0, 144.0, 62.0));
        for layout in [&tag, &modid] {
            assert_eq!(layout.slots.len(), 4);
            assert_eq!(layout.slots[0].as_ref().unwrap().position, [186.0, 8.0]);
            assert_eq!(layout.slots[3].as_ref().unwrap().position, [186.0, 62.0]);
            assert!(layout.own_labels && layout.own_background);
        }
    }

    #[test]
    fn the_boxes_write_the_settings_their_logic_declares() {
        use crate::api::hosts::BusLogic;
        let declared = |logic: &dyn BusLogic| logic.settings().to_vec();
        let written = |k: usize| SCREENS[k].boxes.iter().map(|b| b.setting).collect::<Vec<_>>();
        assert_eq!(written(TAG), declared(&logic::TagBus));
        assert_eq!(written(MOD), declared(&logic::ModBus));
    }

    #[test]
    fn the_tag_screen_has_two_160_by_26_boxes_and_the_mod_screen_one() {
        let rects = |k: usize| SCREENS[k].boxes.iter().map(|b| b.rect).collect::<Vec<_>>();
        assert_eq!(rects(TAG), [[8.0, 26.0, 160.0, 26.0], [8.0, 66.0, 160.0, 26.0]]);
        assert_eq!(rects(MOD), [[8.0, 27.0, 120.0, 12.0]]);
        assert_eq!(SCREENS[TAG].labels.len(), 5);
        assert!(SCREENS[MOD].labels.is_empty());
        assert_eq!((rows_of(SCREENS[TAG].boxes[0].rect), rows_of(SCREENS[MOD].boxes[0].rect)), (2, 1));
    }

    #[test]
    fn clicks_focus_the_box_under_them_and_keep_the_press() {
        let _serial = serial();
        layout::<TAG>();
        assert_eq!(press::<TAG>([20.0, 30.0], false), Some(None));
        assert_eq!(input().focus(), Some(0));
        assert_eq!(press::<TAG>([167.0, 91.0], false), Some(None));
        assert_eq!(input().focus(), Some(1));
        assert_eq!(press::<TAG>([100.0, 60.0], false), None);
        assert_eq!(input().focus(), None);
        assert_eq!(press::<TAG>([168.0, 30.0], false), None);
        assert_eq!(press::<TAG>([8.0, 25.0], false), None);
    }

    #[test]
    fn client_forget_drops_the_text_the_focus_and_the_open_screen() {
        let _serial = serial();
        layout::<MOD>();
        press::<MOD>([10.0, 30.0], false);
        assert!(input().typed('a'));
        client_forget();
        assert_eq!(OPEN.load(Ordering::Relaxed), TAG);
        let mut input = input();
        assert_eq!((input.focus(), input.text(0)), (None, ""));
        assert_eq!(input.tick(), None);
    }

    #[test]
    fn typing_goes_into_the_focused_box_only() {
        let _serial = serial();
        layout::<MOD>();
        assert!(!input().typed('a'));
        assert_eq!(press::<MOD>([10.0, 30.0], false), Some(None));
        assert!(input().typed('a'));
        assert!(input().key("key.keyboard.backspace"));
        assert_eq!(input().text(0), "");
        assert!(!input().key("key.keyboard.escape"));
    }
}
