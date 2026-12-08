//! The controls of Jade's config screens, as Jade's Java screens build them from vanilla's: `Button`, `CycleButton`
//! (shown as Jade's `ToggleButton` on a card), `AbstractSliderButton` (SliderOptionValue.Slider), `NotUglyEditBox`
//! and the key binding button (KeybindOptionButton). They are Jade's own widgets so the scrolling list
//! (`config_list.rs`) can move them with its rows every frame; each also mounts on the screen by itself.
use crate::gfx;
use mod_api::client::widgets::{
    EditKey, ScreenWidget, TextEdit, WidgetNarration, WidgetTooltip, is_allowed_chat_character,
};
use mod_api::*;

const WHITE: u32 = 0xFFFF_FFFF;
/// AbstractWidget's inactive message colour.
const INACTIVE: u32 = 0xFFA0_A0A0;
/// EditBox's default text colours (`textColor`, `textColorUneditable`).
pub(crate) const EDIT_TEXT: u32 = 0xFFE0_E0E0;
const EDIT_TEXT_OFF: u32 = 0xFF70_7070;
/// EditBox's hint colour.
const HINT: u32 = 0xFF80_8080;

/// `SimpleSoundInstance.forUI(SoundEvents.UI_BUTTON_CLICK, 1)`.
pub(crate) fn click_sound(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

/// A colour with its alpha multiplied.
pub(crate) fn alpha(argb: u32, a: f32) -> u32 {
    gfx::fade(argb, a)
}

fn inside([x, y, w, h]: [f32; 4], [mx, my]: [f32; 2]) -> bool {
    w > 0.0 && h > 0.0 && mx >= x && my >= y && mx < x + w && my < y + h
}

fn press_key(key: &str) -> bool {
    matches!(
        key,
        "key.keyboard.space" | "key.keyboard.enter" | "key.keyboard.keypad.enter"
    )
}

/// Styled text with its top left at `at`, with the font's shadow (`GuiGraphics.drawString`).
pub(crate) fn text_at(draw: &mut dyn DrawContext, text: &Text, at: [f32; 2], argb: u32) {
    if argb >> 24 == 0 {
        return;
    }
    let _ = draw.draw_gui(&mut |canvas| canvas.text(text, at, argb, true));
}

/// A text left-aligned in `rect` when it fits, else sliding inside it (`StringWidget`'s `TextOverflow.SCROLLING`).
pub(crate) fn text_left(draw: &mut dyn DrawContext, text: &Text, width: f32, rect: [f32; 4], argb: u32) {
    if width <= rect[2] {
        text_at(draw, text, [rect[0], rect[1]], argb);
    } else {
        let _ = draw.scrolling_text(text, [rect[0], rect[1], rect[2], 9.0], argb);
    }
}

/// What the list asks of the controls it moves with its rows.
pub(crate) trait Control: ScreenWidget {
    fn set_pos(&mut self, x: f32, y: f32);
    fn set_width(&mut self, w: f32);
    fn set_active(&mut self, active: bool);
    /// The widget alpha (`AbstractWidget.setAlpha`): the secondary options' popup fades in.
    fn set_alpha(&mut self, _alpha: f32) {}
    /// A card shows a boolean as Jade's ToggleButton.
    fn set_card(&mut self, _card: bool) {}
    /// A button's message (`setMessage`).
    fn set_label(&mut self, _label: Text) {}
    /// An edit box's text colour (`setTextColor`).
    fn set_color(&mut self, _argb: u32) {}
    /// InputOptionValue.isValidValue.
    fn valid(&self) -> bool {
        true
    }
}

type Press = Box<dyn FnMut(&mut Btn, &mut dyn ClientHost) + Send>;

/// Vanilla's `Button`.
pub(crate) struct Btn {
    pub rect: [f32; 4],
    pub label: Text,
    pub active: bool,
    pub tip: Option<WidgetTooltip>,
    pub alpha: f32,
    press: Option<Press>,
}

impl Btn {
    pub fn new(
        rect: [f32; 4],
        label: Text,
        press: impl FnMut(&mut Btn, &mut dyn ClientHost) + Send + 'static,
    ) -> Self {
        Self {
            rect,
            label,
            active: true,
            tip: None,
            alpha: 1.0,
            press: Some(Box::new(press)),
        }
    }

    pub fn tooltip(mut self, tip: Option<WidgetTooltip>) -> Self {
        self.tip = tip;
        self
    }

    fn fire(&mut self, host: &mut dyn ClientHost) -> bool {
        click_sound(&*host);
        if let Some(mut press) = self.press.take() {
            press(self, host);
            self.press = Some(press);
        }
        true
    }
}

/// `AbstractButton`'s sprite for its state.
pub(crate) fn button_sprite(active: bool, lit: bool) -> &'static str {
    match (active, lit) {
        (false, _) => "widget/button_disabled",
        (true, true) => "widget/button_highlighted",
        (true, false) => "widget/button",
    }
}

/// `AbstractButton.extractContents`: the art and the label sliding inside it, two pixels in.
pub(crate) fn draw_button(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    label: &Text,
    active: bool,
    lit: bool,
    a: f32,
) {
    draw.gui_nine_slice(button_sprite(active, lit), rect, alpha(WHITE, a));
    let [x, y, w, h] = rect;
    let color = if active { WHITE } else { INACTIVE };
    let _ = draw.scrolling_text(label, [x + 2.0, y, (w - 4.0).max(0.0), h], alpha(color, a));
}

impl ScreenWidget for Btn {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }
    fn active(&self) -> bool {
        self.active
    }
    fn render(
        &mut self,
        _host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        _mouse: [f32; 2],
        hovered: bool,
        focused: bool,
        _partial_tick: f32,
    ) {
        draw_button(draw, self.rect, &self.label, self.active, hovered || focused, self.alpha);
    }
    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _modifiers: u32,
        _double_click: bool,
    ) -> bool {
        button == 0 && self.active && inside(self.rect, mouse) && self.fire(host)
    }
    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, _repeat: bool, _m: u32) -> bool {
        self.active && press_key(key) && self.fire(host)
    }
    fn tooltip(&self) -> Option<WidgetTooltip> {
        self.tip.clone()
    }
    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        Some(WidgetNarration::Button {
            message: self.label.clone(),
            active: self.active,
        })
    }
}

impl Control for Btn {
    fn set_pos(&mut self, x: f32, y: f32) {
        self.rect[0] = x;
        self.rect[1] = y;
    }
    fn set_width(&mut self, w: f32) {
        self.rect[2] = w;
    }
    fn set_active(&mut self, active: bool) {
        self.active = active;
    }
    fn set_alpha(&mut self, a: f32) {
        self.alpha = a;
    }
    fn set_label(&mut self, label: Text) {
        self.label = label;
    }
}

type Change = Box<dyn FnMut(usize, &mut dyn ClientHost) + Send>;

/// `CycleButton` with `displayOnlyValue` (OptionsList.choices), and on a card a boolean's `ToggleButton`.
pub(crate) struct Choice {
    pub rect: [f32; 4],
    pub labels: Vec<Text>,
    /// The tooltip of each value (`<option>_<value>_desc`).
    pub tips: Vec<Option<WidgetTooltip>>,
    pub index: usize,
    pub active: bool,
    /// A boolean: On and Off, a ToggleButton on a card.
    pub toggle: bool,
    card: bool,
    pressed: bool,
    alpha: f32,
    change: Option<Change>,
}

impl Choice {
    pub fn new(
        rect: [f32; 4],
        labels: Vec<Text>,
        index: usize,
        change: impl FnMut(usize, &mut dyn ClientHost) + Send + 'static,
    ) -> Self {
        Self {
            rect,
            labels,
            tips: Vec::new(),
            index,
            active: true,
            toggle: false,
            card: false,
            pressed: false,
            alpha: 1.0,
            change: Some(Box::new(change)),
        }
    }

    fn step(&mut self, back: bool, host: &mut dyn ClientHost) -> bool {
        let n = self.labels.len();
        if n == 0 {
            return false;
        }
        click_sound(&*host);
        self.index = if back {
            (self.index + n - 1) % n
        } else {
            (self.index + 1) % n
        };
        if let Some(mut change) = self.change.take() {
            change(self.index, host);
            self.change = Some(change);
        }
        true
    }

    fn toggle_shown(&self) -> bool {
        self.toggle && self.card
    }
}

impl ScreenWidget for Choice {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }
    fn active(&self) -> bool {
        self.active
    }
    fn render(
        &mut self,
        _host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        _mouse: [f32; 2],
        hovered: bool,
        focused: bool,
        _partial_tick: f32,
    ) {
        if self.toggle_shown() {
            // ToggleButton.currentSprite.
            let state = if !self.active {
                "disabled"
            } else if self.pressed {
                "pressed"
            } else if hovered {
                "hovered"
            } else if focused {
                "focused"
            } else {
                "normal"
            };
            let on = if self.index == 0 { "on" } else { "off" };
            let sprite = match (on, state) {
                ("on", "disabled") => "jade:toggle/on_disabled",
                ("on", "pressed") => "jade:toggle/on_pressed",
                ("on", "hovered") => "jade:toggle/on_hovered",
                ("on", "focused") => "jade:toggle/on_focused",
                ("on", _) => "jade:toggle/on_normal",
                (_, "disabled") => "jade:toggle/off_disabled",
                (_, "pressed") => "jade:toggle/off_pressed",
                (_, "hovered") => "jade:toggle/off_hovered",
                (_, "focused") => "jade:toggle/off_focused",
                _ => "jade:toggle/off_normal",
            };
            let [x, y, _, _] = self.rect;
            draw.sprite_whole(sprite, [x, y, 29.0, 17.0], Some(alpha(WHITE, self.alpha)));
            return;
        }
        if let Some(label) = self.labels.get(self.index) {
            draw_button(draw, self.rect, label, self.active, hovered || focused, self.alpha);
        }
    }
    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if button != 0 || !self.active || !inside(self.rect, mouse) {
            return false;
        }
        self.pressed = true;
        self.step(modifiers & 1 != 0, host)
    }
    fn mouse_released(&mut self, _h: &mut dyn ClientHost, _m: [f32; 2], _b: i32, _mods: u32) -> bool {
        std::mem::take(&mut self.pressed)
    }
    fn mouse_dragged(
        &mut self,
        _host: &mut dyn ClientHost,
        mouse: [f32; 2],
        _button: i32,
        _delta: [f32; 2],
        _modifiers: u32,
    ) -> bool {
        if !inside(self.rect, mouse) {
            self.pressed = false;
        }
        false
    }
    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, _r: bool, modifiers: u32) -> bool {
        self.active && press_key(key) && self.step(modifiers & 1 != 0, host)
    }
    fn tooltip(&self) -> Option<WidgetTooltip> {
        self.tips.get(self.index).cloned().flatten()
    }
    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        let n = self.labels.len().max(1);
        Some(WidgetNarration::Cycle {
            message: self.labels.get(self.index).cloned().unwrap_or_default(),
            next: self
                .labels
                .get((self.index + 1) % n)
                .cloned()
                .unwrap_or_default(),
            active: self.active,
        })
    }
}

impl Control for Choice {
    fn set_pos(&mut self, x: f32, y: f32) {
        self.rect[0] = x;
        self.rect[1] = y;
    }
    fn set_width(&mut self, w: f32) {
        if !self.toggle_shown() {
            self.rect[2] = w;
        }
    }
    fn set_active(&mut self, active: bool) {
        self.active = active;
    }
    fn set_alpha(&mut self, a: f32) {
        self.alpha = a;
    }
    fn set_card(&mut self, card: bool) {
        if self.card == card {
            return;
        }
        self.card = card;
        if self.toggle {
            if card {
                self.rect[2] = 29.0;
                self.rect[3] = 17.0;
            } else {
                self.rect[2] = 100.0;
                self.rect[3] = 20.0;
            }
        }
    }
}

type Slid = Box<dyn FnMut(f64, &mut dyn ClientHost) + Send>;

/// SliderOptionValue.Slider (`AbstractSliderButton`): `value` is 0 to 1 along the track, the setting is
/// `min + (max - min) * value` through the aligner, shown with `##.##`.
pub(crate) struct Slide {
    pub rect: [f32; 4],
    pub min: f64,
    pub max: f64,
    /// The aligner (WailaConfigScreen's reach rounds down to halves, IntConfigEntry's rounds), applied to the scaled
    /// value.
    pub align: fn(f64) -> f64,
    /// A plugin slider's step: the scaled value rounded to it (0 for none).
    pub step: f64,
    value: f64,
    message: Text,
    pub active: bool,
    dragging: bool,
    can_change: bool,
    alpha: f32,
    change: Option<Slid>,
}

/// DecimalFormat("##.##").
pub(crate) fn dec2(v: f64) -> String {
    let s = format!("{:.2}", (v * 100.0).round() / 100.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_owned() } else { s.to_owned() }
}

impl Slide {
    /// A slider over `min..=max` (in shown numbers) at `current` (shown).
    pub fn new(
        rect: [f32; 4],
        min: f64,
        max: f64,
        current: f64,
        align: fn(f64) -> f64,
        change: impl FnMut(f64, &mut dyn ClientHost) + Send + 'static,
    ) -> Self {
        let mut s = Self {
            rect,
            min,
            max,
            align,
            step: 0.0,
            value: 0.0,
            message: Text::literal(""),
            active: true,
            dragging: false,
            can_change: false,
            alpha: 1.0,
            change: Some(Box::new(change)),
        };
        s.value = s.from_scaled(current);
        s.message = Text::literal(dec2(s.to_scaled()));
        s
    }

    /// `fromScaled`.
    fn from_scaled(&self, f: f64) -> f64 {
        if self.max <= self.min {
            return 0.0;
        }
        ((f - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }

    /// `toScaled`: through the aligner, rounded as `##.##` reads back.
    pub fn to_scaled(&self) -> f64 {
        let mut f = (self.align)(self.min + (self.max - self.min) * self.value);
        if self.step > 0.0 {
            f = ((f / self.step).round() * self.step).clamp(self.min, self.max);
        }
        (f * 100.0).round() / 100.0
    }

    fn set_value(&mut self, value: f64, host: &mut dyn ClientHost) {
        let before = self.to_scaled();
        self.value = value.clamp(0.0, 1.0);
        let after = self.to_scaled();
        self.message = Text::literal(dec2(after));
        if after != before
            && let Some(mut change) = self.change.take()
        {
            change(after, host);
            self.change = Some(change);
        }
    }

    fn from_mouse(&mut self, x: f32, host: &mut dyn ClientHost) {
        let [rx, _, w, _] = self.rect;
        let v = f64::from((x - (rx + 4.0)) / (w - 8.0));
        self.set_value(v, host);
    }
}

impl ScreenWidget for Slide {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }
    fn active(&self) -> bool {
        self.active
    }
    fn render(
        &mut self,
        _host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        _mouse: [f32; 2],
        hovered: bool,
        focused: bool,
        _partial_tick: f32,
    ) {
        let [x, y, w, h] = self.rect;
        // AbstractSliderButton: the track lit while focused and not taking keys; the handle lit while hovered or
        // taking keys.
        let track = if focused && !self.can_change {
            "widget/slider_highlighted"
        } else {
            "widget/slider"
        };
        let handle = if hovered || (focused && self.can_change) {
            "widget/slider_handle_highlighted"
        } else {
            "widget/slider_handle"
        };
        let tint = alpha(WHITE, self.alpha);
        draw.gui_nine_slice(track, self.rect, tint);
        let hx = x + (self.value as f32 * (w - 8.0)).floor();
        draw.gui_nine_slice(handle, [hx, y, 8.0, h], tint);
        let color = if self.active { WHITE } else { INACTIVE };
        let _ = draw.scrolling_text(&self.message, [x + 2.0, y, (w - 4.0).max(0.0), h], alpha(color, self.alpha));
    }
    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if button != 0 || !self.active || !inside(self.rect, mouse) {
            return false;
        }
        self.dragging = true;
        self.can_change = true;
        self.from_mouse(mouse[0], host);
        true
    }
    fn mouse_dragged(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _delta: [f32; 2],
        _modifiers: u32,
    ) -> bool {
        if button != 0 || !self.dragging {
            return false;
        }
        self.from_mouse(mouse[0], host);
        true
    }
    fn mouse_released(&mut self, host: &mut dyn ClientHost, _m: [f32; 2], button: i32, _mods: u32) -> bool {
        if button != 0 || !self.dragging {
            return false;
        }
        self.dragging = false;
        // AbstractSliderButton.onRelease plays the click.
        click_sound(&*host);
        true
    }
    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, _r: bool, _m: u32) -> bool {
        if !self.active {
            return false;
        }
        if press_key(key) {
            self.can_change = !self.can_change;
            return true;
        }
        if !self.can_change {
            return false;
        }
        // AbstractSliderButton.keyPressed: one pixel of the track.
        let step = 1.0 / f64::from((self.rect[2] - 8.0).max(1.0));
        match key {
            "key.keyboard.left" => self.set_value(self.value - step, host),
            "key.keyboard.right" => self.set_value(self.value + step, host),
            _ => return false,
        }
        true
    }
    fn set_focused(&mut self, focused: bool) {
        if !focused {
            self.can_change = false;
        }
    }
    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        Some(WidgetNarration::Button {
            message: self.message.clone(),
            active: self.active,
        })
    }
}

impl Control for Slide {
    fn set_pos(&mut self, x: f32, y: f32) {
        self.rect[0] = x;
        self.rect[1] = y;
    }
    fn set_width(&mut self, w: f32) {
        self.rect[2] = w;
    }
    fn set_active(&mut self, active: bool) {
        self.active = active;
    }
    fn set_alpha(&mut self, a: f32) {
        self.alpha = a;
    }
}

/// NotUglyEditBox's background.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Backdrop {
    /// `widget/text_field`, or one sprite for both states.
    Visible(Option<&'static str>),
    /// Only while focused, faintly while hovered (ProfileEntry).
    Hovering,
}

type Typed = Box<dyn FnMut(&str, &mut dyn ClientHost) + Send>;

/// NotUglyEditBox (`EditBox` without a border, its text at a fixed place, with a clear cross).
pub(crate) struct Edit {
    pub rect: [f32; 4],
    pub edit: TextEdit,
    pub hint: Option<Text>,
    pub backdrop: Backdrop,
    /// `fixedTextX`, `fixedTextY`, `fixedInnerWidth`.
    pub text_x: f32,
    pub text_y: f32,
    pub inner_w: f32,
    pub cross: bool,
    pub editable: bool,
    pub active: bool,
    pub text_color: u32,
    /// The validator of InputOptionValue: the text turns red when it fails.
    pub valid: Option<Box<dyn Fn(&str) -> bool + Send>>,
    focused: bool,
    hovered: bool,
    focused_at: u64,
    /// `displayPos`: the first character shown.
    shown_from: usize,
    /// The visible part and the cursor's and selection's x, measured when the text or cursor moved.
    layout: Option<(String, f32, f32, f32)>,
    alpha: f32,
    change: Option<Typed>,
}

impl Edit {
    pub fn new(rect: [f32; 4], max_length: usize, value: &str) -> Self {
        let mut edit = TextEdit::new(max_length);
        edit.set_value(value);
        edit.move_cursor_to_end(false);
        Self {
            rect,
            edit,
            hint: None,
            backdrop: Backdrop::Visible(None),
            text_x: 4.0,
            text_y: (rect[3] - 8.0) / 2.0,
            inner_w: rect[2] - 8.0,
            cross: false,
            editable: true,
            active: true,
            text_color: EDIT_TEXT,
            valid: None,
            focused: false,
            hovered: false,
            focused_at: 0,
            shown_from: 0,
            layout: None,
            alpha: 1.0,
            change: None,
        }
    }

    pub fn on_change(mut self, f: impl FnMut(&str, &mut dyn ClientHost) + Send + 'static) -> Self {
        self.change = Some(Box::new(f));
        self
    }

    fn changed(&mut self, host: &mut dyn ClientHost) {
        self.layout = None;
        if let Some(mut f) = self.change.take() {
            let value = self.edit.value.clone();
            f(&value, host);
            self.change = Some(f);
        }
    }

    fn color(&self) -> u32 {
        if let Some(valid) = &self.valid
            && !valid(&self.edit.value)
        {
            // InputOptionValue: TextColor.RED.
            return 0xFFFF_5555;
        }
        if self.editable { self.text_color } else { EDIT_TEXT_OFF }
    }

    fn over_cross(&self, mouse: [f32; 2]) -> bool {
        self.editable
            && !self.edit.value.is_empty()
            && inside(self.rect, mouse)
            && mouse[0] > self.rect[0] + self.rect[2] - 12.0
    }

    /// `EditBox.scrollTo` and what shows from it, measured with `width`.
    fn lay_out(&mut self, width: &dyn Fn(&str) -> f32) {
        let value = &self.edit.value;
        let chars: Vec<char> = value.chars().collect();
        let cursor = self.edit.cursor.min(chars.len());
        if self.shown_from > chars.len() {
            self.shown_from = chars.len();
        }
        if cursor < self.shown_from {
            self.shown_from = cursor;
        }
        loop {
            let part: String = chars[self.shown_from..cursor].iter().collect();
            if width(&part) <= self.inner_w || self.shown_from >= cursor {
                break;
            }
            self.shown_from += 1;
        }
        let mut end = self.shown_from;
        while end < chars.len() {
            let part: String = chars[self.shown_from..=end].iter().collect();
            if width(&part) > self.inner_w {
                break;
            }
            end += 1;
        }
        let shown: String = chars[self.shown_from..end].iter().collect();
        let at = |i: usize| {
            let i = i.clamp(self.shown_from, end);
            width(&chars[self.shown_from..i].iter().collect::<String>())
        };
        let (a, b) = (self.edit.cursor.min(self.edit.highlight), self.edit.cursor.max(self.edit.highlight));
        self.layout = Some((shown, at(cursor), at(a), at(b)));
    }

    fn click_at(&mut self, host: &dyn ClientHost, x: f32, select: bool) {
        let chars: Vec<char> = self.edit.value.chars().collect();
        let rel = x - (self.rect[0] + self.text_x);
        let mut pos = self.shown_from;
        while pos < chars.len() {
            let part: String = chars[self.shown_from..=pos].iter().collect();
            if gfx::width(host, &part) > rel {
                break;
            }
            pos += 1;
        }
        self.edit.set_cursor(pos, select);
        self.layout = None;
    }
}

impl ScreenWidget for Edit {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }
    fn active(&self) -> bool {
        self.active
    }
    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        hovered: bool,
        focused: bool,
        _partial_tick: f32,
    ) {
        self.hovered = hovered;
        if focused != self.focused {
            self.focused = focused;
            self.focused_at = host.millis();
        }
        let [x, y, w, _] = self.rect;
        let bg = match self.backdrop {
            Backdrop::Hovering if focused => 1.0,
            Backdrop::Hovering if self.active && hovered => 0.25,
            Backdrop::Hovering => 0.0,
            Backdrop::Visible(_) => 1.0,
        };
        let (tx, ty) = (x + self.text_x, y + self.text_y);
        if bg > 0.0 {
            let sprite = match self.backdrop {
                Backdrop::Visible(Some(s)) => s,
                _ if focused => "widget/text_field_highlighted",
                _ => "widget/text_field",
            };
            draw.gui_nine_slice(sprite, self.rect, alpha(WHITE, bg * self.alpha));
            // `alwaysRenderCross`, else while hovered.
            if (self.cross || hovered) && self.editable && !self.edit.value.is_empty() {
                let over = hovered && mouse[0] > x + w - 12.0;
                let c = if over { self.text_color } else { EDIT_TEXT_OFF };
                draw.text("\u{00D7}", [x + w - 10.0, ty + 1.0], alpha(c, self.alpha), true);
            }
        }
        if self.edit.value.is_empty()
            && !focused
            && let Some(hint) = &self.hint
        {
            text_at(draw, hint, [tx, ty], alpha(HINT, self.alpha));
        }
        if self.layout.is_none() {
            let measure = |s: &str| draw.text_width(s);
            self.lay_out(&measure);
        }
        let color = alpha(self.color(), self.alpha);
        if let Some((shown, cursor_x, sel_a, sel_b)) = &self.layout {
            if !shown.is_empty() {
                draw.text(shown, [tx, ty], color, true);
            }
            if focused && self.editable {
                if sel_b > sel_a {
                    draw.fill([tx + sel_a, ty - 1.0, sel_b - sel_a, 10.0], 0x8000_00FF);
                }
                let blink = (host.millis().saturating_sub(self.focused_at) / 300) % 2 == 0;
                if blink {
                    let at_end = self.edit.cursor >= self.edit.value.chars().count();
                    if at_end {
                        draw.text("_", [tx + cursor_x, ty], color, true);
                    } else {
                        draw.fill([tx + cursor_x, ty - 1.0, 1.0, 10.0], 0xFFD0_D0D0);
                    }
                }
            }
        }
    }
    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if button != 0 || !self.active || !inside(self.rect, mouse) {
            return false;
        }
        if self.over_cross(mouse) {
            self.edit.set_value("");
            self.shown_from = 0;
            self.changed(host);
            return true;
        }
        if self.editable {
            self.click_at(&*host, mouse[0], modifiers & 1 != 0);
        }
        true
    }
    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, _r: bool, modifiers: u32) -> bool {
        if !self.focused || !self.active {
            return false;
        }
        let ctrl = modifiers & 2 != 0;
        let shift = modifiers & 1 != 0;
        let edit_key = match key {
            "key.keyboard.backspace" => Some(EditKey::Backspace),
            "key.keyboard.delete" => Some(EditKey::Delete),
            "key.keyboard.left" => Some(EditKey::Left),
            "key.keyboard.right" => Some(EditKey::Right),
            "key.keyboard.home" => Some(EditKey::Home),
            "key.keyboard.end" => Some(EditKey::End),
            "key.keyboard.a" if ctrl => Some(EditKey::SelectAll),
            _ => None,
        };
        if let Some(k) = edit_key {
            let edits = matches!(k, EditKey::Backspace | EditKey::Delete);
            if edits && !self.editable {
                return true;
            }
            let before = self.edit.value.clone();
            self.edit.key(k, ctrl, shift);
            self.focused_at = host.millis();
            self.layout = None;
            if self.edit.value != before {
                self.changed(host);
            }
            return true;
        }
        if ctrl {
            match key {
                "key.keyboard.c" => {
                    let _ = host.set_clipboard_text(&self.edit.selected_text());
                    return true;
                }
                "key.keyboard.x" if self.editable => {
                    let _ = host.set_clipboard_text(&self.edit.selected_text());
                    self.edit.insert_text("");
                    self.changed(host);
                    return true;
                }
                "key.keyboard.v" if self.editable => {
                    if let Some(text) = host.clipboard_text() {
                        self.edit.insert_text(&text);
                        self.changed(host);
                    }
                    return true;
                }
                _ => {}
            }
        }
        false
    }
    fn char_typed(&mut self, host: &mut dyn ClientHost, c: char, _modifiers: u32) -> bool {
        if !self.focused || !self.editable || !self.active || !is_allowed_chat_character(c) {
            return false;
        }
        let mut buf = [0u8; 4];
        self.edit.insert_text(c.encode_utf8(&mut buf));
        self.focused_at = host.millis();
        self.changed(host);
        true
    }
    fn captures_input(&self) -> bool {
        self.focused
    }
    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        self.layout = None;
    }
    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        Some(WidgetNarration::Text {
            message: Text::literal(self.edit.value.clone()),
        })
    }
}

impl Control for Edit {
    fn set_pos(&mut self, x: f32, y: f32) {
        self.rect[0] = x;
        self.rect[1] = y;
    }
    fn set_width(&mut self, w: f32) {
        if (self.rect[2] - w).abs() > f32::EPSILON {
            self.inner_w += w - self.rect[2];
            self.rect[2] = w;
            self.layout = None;
        }
    }
    fn set_active(&mut self, active: bool) {
        self.active = active;
        self.editable = active;
    }
    fn set_alpha(&mut self, a: f32) {
        self.alpha = a;
    }
    fn valid(&self) -> bool {
        self.valid.as_ref().is_none_or(|v| v(&self.edit.value))
    }
    fn set_color(&mut self, argb: u32) {
        self.text_color = argb;
    }
}
