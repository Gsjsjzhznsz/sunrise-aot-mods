//! Upstream `GuiThresholdLevelEmitter` over `threshold_level_emitter.json`: upper and lower number boxes and one config cell.

use super::emitter::{LOWER, UPPER};
use super::toolbar::{self, Button, TEXT, inside, square};
use crate::api::menu::{
    CONFIG_CELL, PART_EMIT_MODE, PartScreen, client_config, client_part_setting, client_screen_data, draw_key, key_name,
    send_part_setting, side_panel, translate,
};
use mod_api::*;
use std::sync::{Mutex, MutexGuard, PoisonError};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 184.0;
const CONFIG: [f32; 2] = [137.0, 47.0];
const BOX_WIDTH: f32 = 83.0;

struct NumberBox {
    setting: &'static str,
    label: &'static str,
    fallback: &'static str,
    label_at: [f32; 2],
    field: [f32; 4],
}

const BOXES: [NumberBox; 2] = [
    NumberBox {
        setting: UPPER,
        label: "gui.expatternprovider.threshold_level_emitter.upper",
        fallback: "Upper Threshold",
        label_at: [20.0, 23.0],
        field: [20.0, 34.0, BOX_WIDTH, 12.0],
    },
    NumberBox {
        setting: LOWER,
        label: "gui.expatternprovider.threshold_level_emitter.lower",
        fallback: "Lower Threshold",
        label_at: [20.0, 58.0],
        field: [20.0, 69.0, BOX_WIDTH, 12.0],
    },
];

pub(super) const SCREEN: PartScreen = PartScreen { layout, draw, click, tooltip };

/// The box being typed into and the menu it was focused on; an unfocused box shows the server's value.
struct Entry {
    focus: Option<(usize, Option<MenuRef>)>,
    text: String,
}

/// A setting to write, with its new value.
type Change = Option<(&'static str, String)>;

impl Entry {
    fn focused(&self) -> Option<usize> {
        self.focus.map(|(i, _)| i)
    }

    /// Takes `text` when it is empty or fits an i64; only a number is sent, so clearing a box keeps the saved value.
    fn set(&mut self, i: usize, text: &str) -> Change {
        let digits = match text.trim_start_matches('0') {
            "" if !text.is_empty() => "0",
            rest => rest,
        };
        if digits.is_empty() {
            self.text.clear();
            return None;
        }
        digits.parse::<i64>().ok()?;
        self.text = digits.to_owned();
        Some((BOXES[i].setting, self.text.clone()))
    }

    /// None when no box has the keys; Escape stays with the screen.
    fn key(&mut self, key: &str) -> Option<Change> {
        let i = self.focused()?;
        match key {
            "key.keyboard.escape" => None,
            "key.keyboard.backspace" => {
                let mut text = self.text.clone();
                text.pop();
                Some(self.set(i, &text))
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                self.focus = None;
                Some(None)
            }
            _ => Some(None),
        }
    }

    fn typed(&mut self, ch: char) -> Option<Change> {
        let i = self.focused()?;
        if !ch.is_ascii_digit() {
            return Some(None);
        }
        let text = format!("{}{ch}", self.text);
        Some(self.set(i, &text))
    }
}

static ENTRY: Mutex<Entry> = Mutex::new(Entry { focus: None, text: String::new() });

fn entry() -> MutexGuard<'static, Entry> {
    ENTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn client_forget() {
    *entry() = Entry { focus: None, text: String::new() };
}

fn saved(setting: &str) -> String {
    client_part_setting(setting).unwrap_or_else(|| "0".to_owned())
}

fn open_menu(host: &dyn ClientHost) -> Option<MenuRef> {
    host.local_player()?.container_menu(host)
}

/// The level emitter's menu data: slot 1 the redstone mode, slot 4 the fuzzy mode.
fn buttons(data: &[i32]) -> Vec<Button> {
    let below = data.get(1).is_some_and(|&v| v != 0);
    let mut out = vec![Button {
        id: PART_EMIT_MODE,
        icon: if below { [16.0, 0.0] } else { [0.0, 0.0] },
        title: "Redstone Mode",
        value: if below { "Emit when levels are below limit." } else { "Emit when levels are above or equal to limit." },
    }];
    out.extend(data.get(4).and_then(|&mode| toolbar::fuzzy(mode)));
    out
}

fn box_under(at: [f32; 2]) -> Option<usize> {
    BOXES.iter().position(|b| inside(at, b.field))
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: vec![None, toolbar::card_slot(0)],
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/threshold_level_emitter", [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    let title = translate(host, "gui.expatternprovider.threshold_level_emitter", "ME Threshold Level Emitter");
    d.text(&title, point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, 1);
    let (focus, typed) = {
        let e = entry();
        (e.focused(), e.text.clone())
    };
    for (i, b) in BOXES.iter().enumerate() {
        d.text(&translate(host, b.label, b.fallback), point(b.label_at), TEXT, false);
        let [x, y, w, h] = b.field;
        let focused = focus == Some(i);
        let [x, y] = point([x, y]);
        d.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], if focused { 0xFFFF_FFFF } else { 0xFFA0_A0A0 });
        d.fill([x, y, w, h], 0xFF00_0000);
        let mut shown = if focused { format!("{typed}_") } else { saved(b.setting) };
        while d.text_width(&shown) > w - 4.0 && !shown.is_empty() {
            shown.remove(0);
        }
        d.text(&shown, [x + 3.0, y + 2.0], 0xFFFF_FFFF, false);
    }
    if let Some((key, _)) = client_config(0) {
        draw_key(host, d, &key, point(CONFIG), None);
    }
    toolbar::draw(d, o, &buttons(&client_screen_data()));
}

fn click(host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let field = box_under(at);
    {
        let mut e = entry();
        match field {
            Some(i) => {
                if e.focused() != Some(i) {
                    e.text = saved(BOXES[i].setting);
                    e.focus = Some((i, open_menu(host)));
                }
                if right {
                    e.text.clear();
                }
            }
            None => e.focus = None,
        }
    }
    if field.is_some() {
        return Some(Some(-1));
    }
    if let Some(id) = toolbar::click(&buttons(&client_screen_data()), at, right) {
        return Some(Some(id));
    }
    if inside(at, square(CONFIG)) {
        return Some(Some(CONFIG_CELL | i32::from(right)));
    }
    Some(None)
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    if !toolbar::tooltip(&buttons(&client_screen_data()), at, lines)
        && inside(at, square(CONFIG))
        && let Some((key, _)) = client_config(0)
    {
        lines.push(key_name(host, &key));
    }
    true
}

fn send(change: Change) {
    if let Some((setting, value)) = change {
        send_part_setting(setting, &value);
    }
}

pub(super) fn on_key(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    let taken = entry().key(key);
    taken.map(send).is_some()
}

pub(super) fn on_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    let taken = entry().typed(ch);
    taken.map(send).is_some()
}

/// Drops the focus once its menu is gone, so a reopened screen starts unfocused.
pub(super) fn on_tick(host: &mut dyn ClientHost) {
    let mut e = entry();
    if let Some((_, menu)) = e.focus
        && menu != open_menu(host)
    {
        e.focus = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::menu::{PART_BACK, PART_FUZZY};

    fn focused(i: usize, text: &str) -> Entry {
        Entry { focus: Some((i, None)), text: text.to_owned() }
    }

    #[test]
    fn client_forget_drops_the_focus_and_the_typed_number() {
        *entry() = focused(1, "42");
        client_forget();
        let e = entry();
        assert_eq!((e.focused(), e.text.as_str()), (None, ""));
    }

    #[test]
    fn typing_sends_each_number_to_its_setting() {
        let mut e = focused(0, "0");
        assert_eq!(e.typed('4'), Some(Some(("upperValue", "4".into()))));
        assert_eq!(e.typed('0'), Some(Some(("upperValue", "40".into()))));
        assert_eq!(e.typed('x'), Some(None));
        assert_eq!(e.text, "40");
        let mut e = focused(1, "2");
        assert_eq!(e.typed('0'), Some(Some(("lowerValue", "20".into()))));
    }

    #[test]
    fn an_emptied_box_sends_nothing_and_an_overflow_is_refused() {
        let mut e = focused(0, "7");
        assert_eq!(e.key("key.keyboard.backspace"), Some(None));
        assert_eq!(e.text, "");
        let most = i64::MAX.to_string();
        let mut e = focused(0, &most);
        assert_eq!(e.typed('1'), Some(None));
        assert_eq!(e.text, most);
    }

    #[test]
    fn keys_belong_to_the_screen_unless_a_box_is_focused() {
        let mut e = focused(0, "1");
        assert_eq!(e.key("key.keyboard.e"), Some(None));
        assert_eq!(e.key("key.keyboard.escape"), None);
        assert_eq!(e.key("key.keyboard.enter"), Some(None));
        assert_eq!(e.key("key.keyboard.e"), None);
        assert_eq!(e.typed('1'), None);
    }

    #[test]
    fn toolbar_follows_the_emitters_menu_data() {
        let plain = buttons(&[1, 0, 0, 0, -1]);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].id, PART_EMIT_MODE);
        let carded = buttons(&[1, 1, 0, 0, 2]);
        assert_eq!(carded[0].icon, [16.0, 0.0]);
        assert_eq!(carded[1].id, PART_FUZZY);
        assert_eq!(toolbar::click(&carded, [-12.0, 36.0], true), Some(PART_FUZZY | PART_BACK));
        assert_eq!(toolbar::click(&plain, [-12.0, 36.0], false), None);
    }

    #[test]
    fn boxes_and_slots_sit_where_upstream_puts_them() {
        assert_eq!(box_under([21.0, 35.0]), Some(0));
        assert_eq!(box_under([102.0, 80.0]), Some(1));
        assert_eq!(box_under([21.0, 55.0]), None);
        assert_eq!(box_under(CONFIG), None);
        let slots = layout().slots;
        assert!(slots.len() == 2 && slots[0].is_none() && slots[1].is_some());
    }
}
