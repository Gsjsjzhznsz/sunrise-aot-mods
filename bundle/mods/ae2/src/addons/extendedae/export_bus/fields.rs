//! The text boxes of the tag and mod buses: what is typed, which box has focus, and when an edit goes to the server.

/// `send_part_setting` refuses a value over 256 bytes.
pub(super) const MAX_BYTES: usize = 256;

#[derive(Default)]
struct Field {
    text: String,
    loaded: bool,
    dirty_since: Option<u64>,
}

/// The open screen's boxes; one message a tick leaves the client, so `tick` hands out one edit a call.
#[derive(Default)]
pub(super) struct Input {
    fields: Vec<Field>,
    focus: Option<usize>,
    tick: u64,
    drawn: u64,
}

impl Input {
    pub(super) fn open(&mut self, boxes: usize) {
        *self = Input { fields: (0..boxes).map(|_| Field::default()).collect(), ..Input::default() };
    }

    /// Called as the screen draws: the server's value until the player has typed.
    pub(super) fn show(&mut self, streamed: impl Fn(usize) -> Option<String>) {
        self.drawn = self.tick;
        for (i, field) in self.fields.iter_mut().enumerate().filter(|(_, f)| !f.loaded) {
            if let Some(text) = streamed(i) {
                field.text = text;
                field.loaded = true;
            }
        }
    }

    pub(super) fn text(&self, i: usize) -> &str {
        self.fields.get(i).map_or("", |f| f.text.as_str())
    }

    pub(super) fn focus(&self) -> Option<usize> {
        self.focus
    }

    /// Focus moves to `to`; the box it leaves sends its edit.
    pub(super) fn focus_on(&mut self, to: Option<usize>) {
        if self.focus != to {
            self.release();
        }
        self.focus = to.filter(|&i| i < self.fields.len());
    }

    /// Right click: the box empties.
    pub(super) fn clear(&mut self, i: usize) {
        if let Some(field) = self.fields.get_mut(i).filter(|f| !f.text.is_empty()) {
            field.text.clear();
            field.loaded = true;
            field.dirty_since = Some(self.tick);
        }
    }

    pub(super) fn typed(&mut self, ch: char) -> bool {
        let Some(i) = self.focus else { return false };
        if ch.is_control() {
            return false;
        }
        let field = &mut self.fields[i];
        if field.text.len() + ch.len_utf8() <= MAX_BYTES {
            field.text.push(ch);
            field.loaded = true;
            field.dirty_since = Some(self.tick);
        }
        true
    }

    /// A key while a box has focus is the box's; Escape is left to close the screen.
    pub(super) fn key(&mut self, key: &str) -> bool {
        let Some(i) = self.focus else { return false };
        match key {
            "key.keyboard.escape" => return false,
            "key.keyboard.backspace" => {
                let field = &mut self.fields[i];
                if field.text.pop().is_some() {
                    field.loaded = true;
                    field.dirty_since = Some(self.tick);
                }
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.focus_on(None),
            _ => {}
        }
        true
    }

    /// One client tick: the next edit to send, as (box, text). Edits of a screen no longer drawn are dropped.
    pub(super) fn tick(&mut self) -> Option<(usize, String)> {
        self.tick += 1;
        if self.tick - self.drawn >= 2 {
            self.fields.iter_mut().for_each(|f| f.dirty_since = None);
            return None;
        }
        let tick = self.tick;
        let (i, field) = self.fields.iter_mut().enumerate().find(|(_, f)| f.dirty_since.is_some_and(|since| since < tick))?;
        field.dirty_since = None;
        Some((i, field.text.clone()))
    }

    fn release(&mut self) {
        if let Some(field) = self.focus.and_then(|i| self.fields.get_mut(i)).filter(|f| f.dirty_since.is_some()) {
            field.dirty_since = Some(0);
        }
    }
}

/// `text` broken into lines of at most `width` as `measure` counts, the last `rows` of them.
pub(super) fn wrapped_tail(text: &str, width: f32, rows: usize, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for ch in text.chars() {
        let line = lines.last_mut().expect("a line is always open");
        if !line.is_empty() && measure(&format!("{line}{ch}")) > width {
            lines.push(ch.to_string());
        } else {
            line.push(ch);
        }
    }
    lines.split_off(lines.len().saturating_sub(rows.max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(boxes: usize) -> Input {
        let mut input = Input::default();
        input.open(boxes);
        input
    }

    fn type_text(input: &mut Input, text: &str) {
        text.chars().for_each(|c| assert!(input.typed(c)));
    }

    /// Draws and ticks once, the way a running screen does.
    fn frame(input: &mut Input) -> Option<(usize, String)> {
        input.show(|_| None);
        input.tick()
    }

    #[test]
    fn typing_needs_a_focused_box() {
        let mut input = opened(2);
        assert!(!input.typed('a'));
        assert!(!input.key("key.keyboard.backspace"));
        input.focus_on(Some(1));
        type_text(&mut input, "c:ingots");
        assert_eq!((input.text(0), input.text(1)), ("", "c:ingots"));
        assert!(!input.typed('\n'));
        assert!(input.key("key.keyboard.shift"));
        assert!(!input.key("key.keyboard.escape"));
        input.focus_on(Some(7));
        assert_eq!(input.focus(), None);
    }

    #[test]
    fn the_server_value_shows_until_the_player_types() {
        let mut input = opened(2);
        input.show(|i| (i == 0).then(|| "c:ingots".to_owned()));
        assert_eq!(input.text(0), "c:ingots");
        input.show(|_| Some("replaced".to_owned()));
        assert_eq!((input.text(0), input.text(1)), ("c:ingots", "replaced"));
        let mut input = opened(1);
        input.focus_on(Some(0));
        input.typed('x');
        input.show(|_| Some("server".to_owned()));
        assert_eq!(input.text(0), "x");
    }

    #[test]
    fn an_edit_goes_out_the_tick_after_it_and_only_once() {
        let mut input = opened(2);
        assert_eq!(frame(&mut input), None);
        input.focus_on(Some(0));
        type_text(&mut input, "c:ing");
        assert_eq!(frame(&mut input), Some((0, "c:ing".to_owned())));
        assert_eq!(frame(&mut input), None);
        input.key("key.keyboard.backspace");
        assert_eq!(frame(&mut input), Some((0, "c:in".to_owned())));
    }

    #[test]
    fn two_edited_boxes_send_a_tick_apart() {
        let mut input = opened(2);
        input.show(|_| None);
        input.focus_on(Some(0));
        type_text(&mut input, "a");
        input.focus_on(Some(1));
        type_text(&mut input, "b");
        assert_eq!(frame(&mut input), Some((0, "a".to_owned())));
        assert_eq!(frame(&mut input), Some((1, "b".to_owned())));
        assert_eq!(frame(&mut input), None);
    }

    #[test]
    fn enter_and_leaving_a_box_keep_the_edit_and_drop_focus() {
        let mut input = opened(2);
        input.show(|_| None);
        input.focus_on(Some(0));
        type_text(&mut input, "a");
        assert!(input.key("key.keyboard.enter"));
        assert_eq!(input.focus(), None);
        assert_eq!(frame(&mut input), Some((0, "a".to_owned())));
    }

    #[test]
    fn right_click_empties_a_box_and_sends_the_empty_text() {
        let mut input = opened(1);
        input.show(|_| Some("c:ingots".to_owned()));
        input.clear(0);
        assert_eq!(input.text(0), "");
        assert_eq!(frame(&mut input), Some((0, String::new())));
        input.clear(0);
        assert_eq!(frame(&mut input), None);
    }

    #[test]
    fn a_screen_that_stopped_drawing_sends_nothing() {
        let mut input = opened(1);
        input.show(|_| None);
        input.focus_on(Some(0));
        assert_eq!(input.tick(), None);
        assert_eq!(input.tick(), None);
        type_text(&mut input, "a");
        assert_eq!(input.tick(), None);
        input.show(|_| None);
        assert_eq!(input.tick(), None);
    }

    #[test]
    fn a_value_never_passes_256_bytes() {
        let mut input = opened(1);
        input.focus_on(Some(0));
        type_text(&mut input, &"a".repeat(300));
        assert_eq!(input.text(0).len(), MAX_BYTES);
        input.fields[0].text.truncate(MAX_BYTES - 1);
        assert!(input.typed('é'));
        assert_eq!(input.text(0).len(), MAX_BYTES - 1);
    }

    #[test]
    fn opening_a_screen_forgets_the_last_one() {
        let mut input = opened(2);
        input.focus_on(Some(1));
        type_text(&mut input, "a");
        input.open(1);
        assert_eq!((input.focus(), input.text(1), input.fields.len()), (None, "", 1));
    }

    #[test]
    fn wrapping_keeps_the_tail_that_fits_the_rows() {
        let width = |s: &str| s.chars().count() as f32;
        assert_eq!(wrapped_tail("", 5.0, 2, width), [""]);
        assert_eq!(wrapped_tail("abc", 5.0, 2, width), ["abc"]);
        assert_eq!(wrapped_tail("abcdefghijkl", 5.0, 2, width), ["fghij", "kl"]);
        assert_eq!(wrapped_tail("abcdefghijkl", 5.0, 5, width), ["abcde", "fghij", "kl"]);
        assert_eq!(wrapped_tail("abcdefghij", 5.0, 1, width), ["fghij"]);
    }
}
