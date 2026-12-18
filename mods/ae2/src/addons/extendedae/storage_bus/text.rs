//! The tag and mod bus screens (upstream `GuiTagStorageBus`, `GuiModStorageBus`): text boxes written on Enter and close.

use super::screen::{CLIENT_ONLY, TEXT, Window, button_tooltip, button_under, data_buttons, inside, layout};
use super::{BLACKLIST, MOD_IDS, MOD_STORAGE_BUS_MENU, TAG_STORAGE_BUS_MENU, TEXT_BUS_CARD_SLOTS, WHITELIST};
use crate::api::menu::{
    PartScreen, client_part_setting, fit_text, register_part_screen, register_screen_input, send_part_setting, translate,
};
use mod_api::*;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The server's cap on a setting's bytes.
const MAX_BYTES: usize = 256;

struct Field {
    setting: &'static str,
    rect: [f32; 4],
    allowed: fn(char) -> bool,
    placeholder: (&'static str, &'static str),
}

struct Form {
    window: Window,
    fields: &'static [Field],
}

/// Upstream's `ORE_DICTIONARY_FILTER`.
fn tag_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "* &|^!():/_".contains(c)
}

fn mod_char(c: char) -> bool {
    !c.is_control()
}

const TAG_HINT: (&str, &str) = ("gui.expatternprovider.tag_storage_bus.tooltip", "Input tag here");

static TAG_FORM: Form = Form {
    window: Window {
        texture: "extendedae:gui/tag_storage_bus",
        height: 207.0,
        title: ("gui.expatternprovider.tag_storage_bus", "Tag Storage bus"),
        title_y: 4.0,
        cards: TEXT_BUS_CARD_SLOTS,
    },
    fields: &[
        Field { setting: WHITELIST, rect: [8.0, 26.0, 160.0, 26.0], allowed: tag_char, placeholder: TAG_HINT },
        Field { setting: BLACKLIST, rect: [8.0, 66.0, 160.0, 26.0], allowed: tag_char, placeholder: TAG_HINT },
    ],
};

static MOD_FORM: Form = Form {
    window: Window {
        texture: "extendedae:gui/mod_storage_bus",
        height: 142.0,
        title: ("gui.expatternprovider.mod_storage_bus", "ME Mod Storage Bus"),
        title_y: 6.0,
        cards: TEXT_BUS_CARD_SLOTS,
    },
    fields: &[Field {
        setting: MOD_IDS,
        rect: [8.0, 27.0, 120.0, 12.0],
        allowed: mod_char,
        placeholder: ("gui.expatternprovider.mod_storage_bus.tooltip", "Input mod name/id here"),
    }],
};

type Writes = Vec<(&'static str, String)>;

struct Editor {
    form: &'static Form,
    focus: Option<usize>,
    /// None: untouched, so the box shows what the server streams.
    text: [Option<String>; 2],
    dirty: [bool; 2],
    window: Option<i32>,
    /// A write waits for the next client tick to be sent.
    queued: bool,
    closing: bool,
}

impl Editor {
    fn open(form: &'static Form) -> Self {
        Self { form, focus: Some(0), text: [None, None], dirty: [false; 2], window: None, queued: false, closing: false }
    }

    fn value(&self, i: usize, streamed: &dyn Fn(&str) -> Option<String>) -> String {
        self.text[i].clone().or_else(|| streamed(self.form.fields[i].setting)).unwrap_or_default()
    }

    fn set(&mut self, i: usize, value: String) {
        self.text[i] = Some(value);
        self.dirty[i] = true;
    }

    fn commit(&mut self) -> Writes {
        let mut writes = Writes::new();
        for (i, field) in self.form.fields.iter().enumerate() {
            if std::mem::take(&mut self.dirty[i]) {
                writes.push((field.setting, self.text[i].clone().unwrap_or_default()));
            }
        }
        self.queued |= !writes.is_empty();
        writes
    }

    // Leaving a box writes it too: the inventory key can only close the screen once no box has focus.
    fn click(&mut self, at: [f32; 2], right: bool) -> (bool, Writes) {
        let hit = self.form.fields.iter().position(|f| inside(at, f.rect));
        let writes = if hit == self.focus { Writes::new() } else { self.commit() };
        self.focus = hit;
        if let Some(i) = hit.filter(|_| right) {
            self.set(i, String::new());
        }
        (hit.is_some(), writes)
    }

    // Escape is held for a tick while a write is queued: the server refuses settings once the menu has closed.
    fn key(&mut self, key: &str, streamed: &dyn Fn(&str) -> Option<String>) -> (bool, Writes) {
        if key == "key.keyboard.escape" {
            let writes = self.commit();
            self.closing = self.queued;
            return (self.closing, writes);
        }
        let Some(i) = self.focus else { return (false, Writes::new()) };
        match key {
            "key.keyboard.backspace" => {
                let mut value = self.value(i, streamed);
                if value.pop().is_some() {
                    self.set(i, value);
                }
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => return (true, self.commit()),
            _ => {}
        }
        (true, Writes::new())
    }

    fn typed(&mut self, c: char, streamed: &dyn Fn(&str) -> Option<String>) -> bool {
        let Some(i) = self.focus else { return false };
        let mut value = self.value(i, streamed);
        if (self.form.fields[i].allowed)(c) && value.len() + c.len_utf8() <= MAX_BYTES {
            value.push(c);
            self.set(i, value);
        }
        true
    }

    /// One client tick, after AE2 has sent what was queued: what to write now, and whether to close the screen.
    fn tick(&mut self, open_window: Option<i32>) -> (Writes, bool) {
        self.queued = false;
        let close = std::mem::take(&mut self.closing);
        let left = self.window.is_some() && self.window != open_window;
        // The priority tab swaps menus without passing through this screen; AE2 keeps the host for its sub-menu.
        let writes = if left {
            self.window = None;
            self.commit()
        } else {
            Writes::new()
        };
        (writes, close)
    }
}

static EDITOR: Mutex<Option<Editor>> = Mutex::new(None);

fn editor() -> MutexGuard<'static, Option<Editor>> {
    EDITOR.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with<R>(f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
    editor().as_mut().map(f)
}

pub(super) fn client_forget() {
    *editor() = None;
}

fn send(writes: Writes) {
    for (setting, value) in writes {
        send_part_setting(setting, &value);
    }
}

fn open(form: &'static Form) -> MenuScreenLayout {
    *editor() = Some(Editor::open(form));
    layout(form.window.height, form.window.cards)
}

fn window_of(host: &dyn ClientHost) -> Option<i32> {
    host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.container_id(host))
}

/// The lines of `text` a box of `rows` shows, ending where the typing is.
fn visible_lines(text: &str, width: f32, rows: usize, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    if rows == 1 {
        let start = text.char_indices().map(|(i, _)| i).find(|&i| measure(&text[i..]) <= width);
        return vec![start.map_or_else(String::new, |i| text[i..].to_owned())];
    }
    let mut lines = vec![String::new()];
    for c in text.chars() {
        let last = lines.len() - 1;
        lines[last].push(c);
        if lines[last].chars().count() > 1 && measure(&lines[last]) > width {
            lines[last].pop();
            lines.push(c.to_string());
        }
    }
    lines.split_off(lines.len().saturating_sub(rows))
}

fn draw_field(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], field: &Field, value: &str, focused: bool) {
    let [x, y, w, h] = field.rect;
    let sprite = if focused { "widget/text_field_highlighted" } else { "widget/text_field" };
    d.gui_nine_slice(sprite, [o[0] + x, o[1] + y, w, h], 0xFFFF_FFFF);
    let at = [o[0] + x + 4.0, o[1] + y + if h > 12.0 { 4.0 } else { 2.0 }];
    if value.is_empty() && !focused {
        let hint = translate(host, field.placeholder.0, field.placeholder.1);
        d.text(&fit_text(d, &hint, w - 8.0), at, 0xFF80_8080, false);
        return;
    }
    let shown = if focused { format!("{value}_") } else { value.to_owned() };
    let rows = if h > 12.0 { 2 } else { 1 };
    let lines = visible_lines(&shown, w - 8.0, rows, &|s| d.text_width(s));
    for (i, line) in lines.iter().enumerate() {
        d.text(line, [at[0], at[1] + 10.0 * i as f32], 0xFFE0_E0E0, false);
    }
}

fn draw_form(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], form: &'static Form) {
    form.window.draw(host, d, o, &data_buttons());
    let open_window = window_of(host);
    let boxes = with(|e| {
        e.window = open_window;
        (0..e.form.fields.len()).map(|i| (e.value(i, &client_part_setting), e.focus == Some(i))).collect::<Vec<_>>()
    });
    for (field, (value, focused)) in form.fields.iter().zip(boxes.unwrap_or_default()) {
        draw_field(host, d, o, field, &value, focused);
    }
}

fn draw_tag(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    draw_form(host, d, o, &TAG_FORM);
    let mut label = |key: &str, fallback: &str, y: f32, right: bool| {
        let text = translate(host, key, fallback);
        let x = if right { super::screen::WIDTH - 8.0 - d.text_width(&text) } else { 8.0 };
        d.text(&text, [o[0] + x, o[1] + y], TEXT, false);
    };
    label("gui.expatternprovider.tag_storage_bus.whitelist", "Whitelist Filter", 54.0, false);
    label("gui.expatternprovider.tag_storage_bus.blacklist", "Blacklist Filter", 56.0, true);
    label("gui.expatternprovider.tag_storage_bus.desc.01", "& = AND    | = OR", 94.0, false);
    label("gui.expatternprovider.tag_storage_bus.desc.02", "^ = XOR", 94.0, true);
    label("gui.expatternprovider.tag_storage_bus.desc.03", "() for priority    * for wildcard", 104.0, false);
}

fn draw_mod(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    draw_form(host, d, o, &MOD_FORM);
}

// Every press is taken, so AE2's storage bus screen under this one never sees it.
fn click(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let (hit, writes) = with(|e| e.click(at, right)).unwrap_or_default();
    send(writes);
    if hit {
        return Some(Some(CLIENT_ONLY));
    }
    Some(button_under(&data_buttons(), at, right))
}

fn tooltip(_host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    button_tooltip(&data_buttons(), at, lines);
    true
}

fn on_key(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    let (taken, writes) = with(|e| e.key(key, &client_part_setting)).unwrap_or_default();
    send(writes);
    taken
}

fn on_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, c: char) -> bool {
    with(|e| e.typed(c, &client_part_setting)).unwrap_or(false)
}

fn on_tick(host: &mut dyn ClientHost) {
    let open_window = window_of(host);
    let (writes, close) = with(|e| e.tick(open_window)).unwrap_or_default();
    send(writes);
    if close {
        host.close_screen();
    }
}

pub(super) fn register() {
    register_part_screen(TAG_STORAGE_BUS_MENU, PartScreen { layout: || open(&TAG_FORM), draw: draw_tag, click, tooltip });
    register_part_screen(MOD_STORAGE_BUS_MENU, PartScreen { layout: || open(&MOD_FORM), draw: draw_mod, click, tooltip });
    // One tick handler serves both forms: AE2 runs every registered tick on every client tick.
    register_screen_input(TAG_STORAGE_BUS_MENU, on_key, on_char, Some(on_tick));
    register_screen_input(MOD_STORAGE_BUS_MENU, on_key, on_char, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE_BOX: [f32; 2] = [20.0, 30.0];
    const BLACK_BOX: [f32; 2] = [20.0, 70.0];

    fn unset(_: &str) -> Option<String> {
        None
    }

    fn type_all(editor: &mut Editor, text: &str) {
        for c in text.chars() {
            assert!(editor.typed(c, &unset));
        }
    }

    #[test]
    fn client_forget_drops_the_editor_and_its_unsent_text() {
        let mut dirty = Editor::open(&TAG_FORM);
        type_all(&mut dirty, "a");
        *editor() = Some(dirty);
        client_forget();
        assert!(editor().is_none());
    }

    #[test]
    fn enter_writes_only_what_changed() {
        let mut e = Editor::open(&TAG_FORM);
        assert_eq!(e.key("key.keyboard.enter", &unset), (true, vec![]));
        type_all(&mut e, "c:ingots.");
        assert_eq!(e.key("key.keyboard.enter", &unset), (true, vec![("oreExp", "c:ingots".to_owned())]));
        assert_eq!(e.key("key.keyboard.enter", &unset), (true, vec![]));
        assert_eq!(e.key("key.keyboard.e", &unset), (true, vec![]));
    }

    #[test]
    fn edits_start_from_the_streamed_value() {
        let streamed = |_: &str| Some("ae2".to_owned());
        let mut e = Editor::open(&MOD_FORM);
        assert_eq!(e.value(0, &streamed), "ae2");
        e.key("key.keyboard.backspace", &streamed);
        assert_eq!(e.key("key.keyboard.enter", &streamed).1, [("modid", "ae".to_owned())]);
    }

    #[test]
    fn leaving_a_box_writes_it_and_right_click_clears() {
        let mut e = Editor::open(&TAG_FORM);
        type_all(&mut e, "a");
        assert_eq!(e.click(WHITE_BOX, false), (true, vec![]));
        assert_eq!(e.click(BLACK_BOX, false), (true, vec![("oreExp", "a".to_owned())]));
        type_all(&mut e, "b");
        assert_eq!(e.click([2.0, 2.0], false), (false, vec![("oreExp2", "b".to_owned())]));
        assert_eq!(e.key("key.keyboard.e", &unset), (false, vec![]));
        assert_eq!(e.click(WHITE_BOX, true), (true, vec![]));
        assert_eq!(e.value(0, &unset), "");
    }

    #[test]
    fn escape_writes_then_closes_a_tick_later() {
        let mut e = Editor::open(&TAG_FORM);
        assert_eq!(e.key("key.keyboard.escape", &unset), (false, vec![]));
        type_all(&mut e, "a");
        assert_eq!(e.key("key.keyboard.escape", &unset), (true, vec![("oreExp", "a".to_owned())]));
        assert_eq!(e.tick(None), (vec![], true));
        assert_eq!(e.tick(None), (vec![], false));
    }

    #[test]
    fn a_menu_swapped_under_the_screen_still_gets_the_edit() {
        let mut e = Editor::open(&TAG_FORM);
        e.window = Some(3);
        type_all(&mut e, "a");
        assert_eq!(e.tick(Some(3)), (vec![], false));
        assert_eq!(e.tick(Some(4)), (vec![("oreExp", "a".to_owned())], false));
    }

    #[test]
    fn a_box_holds_at_most_the_servers_bytes() {
        let mut e = Editor::open(&MOD_FORM);
        type_all(&mut e, &"a".repeat(MAX_BYTES + 5));
        assert_eq!(e.value(0, &unset).len(), MAX_BYTES);
    }

    #[test]
    fn long_text_keeps_its_end_in_view() {
        let measure = |s: &str| s.chars().count() as f32;
        assert_eq!(visible_lines("abcdefg", 3.0, 1, &measure), ["efg"]);
        assert_eq!(visible_lines("abcdefg", 3.0, 2, &measure), ["def", "g"]);
        assert_eq!(visible_lines("ab", 3.0, 2, &measure), ["ab"]);
    }
}
