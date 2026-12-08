//! GuiExPatternTerminal, for the flat block's menu and the cable bus part alike.

use crate::addons::extendedae::pattern_access::search::{COLUMNS, Listing, Row, listing};
use crate::addons::extendedae::pattern_access::{EX_PATTERN_ACCESS_MENU, highlight};
use crate::api::AeKey;
use crate::api::menu::{
    PATTERN_SHOW, PATTERN_SHOW_BACK, PatternClick, PatternProviderView, client_pattern_providers,
    client_pattern_terminal, cycle_terminal_style, draw_key, fit_text, key_name, pattern_io, pattern_slot_button,
    pattern_tooltip, state_button, terminal_rows, terminal_style, translate,
};
use crate::api::storage::stack_of_key;
use mod_api::{ClientHost, DrawContext, MenuScreen, MenuScreenLayout, MenuScreenOpen, ScreenSlot, ScreenView, Text};
use std::sync::Mutex;

const TEXTURE: &str = "extendedae:gui/ex_pattern_access_terminal";
const ICONS: &str = "extendedae:gui/nicons";
const WIDTH: f32 = 209.0;
const HEADER: f32 = 51.0;
const FOOTER: f32 = 97.0;
const ROW: f32 = 18.0;
const TEXT: u32 = 0xFF40_4040;
const SEARCH: [[f32; 4]; 2] = [[32.0, 25.0, 65.0, 10.0], [32.0, 38.0, 65.0, 10.0]];
const SCROLL_X: f32 = 189.0;
const SCROLL_Y: f32 = HEADER + 1.0;
const THUMB: f32 = 15.0;
const SLOT_X: f32 = 22.0;
const SLOT_Y: f32 = HEADER + 1.0;
const HIGHLIGHT_X: f32 = 4.0;
const TOOLBAR: [[f32; 2]; 2] = [[-20.0, 8.0], [-20.0, 28.0]];
const MAX_SEARCH_CHARS: usize = 64;
/// The menu's one container slot is not part of the screen.
const HIDDEN: [f32; 2] = [-10_000.0, -10_000.0];
const CLIENT_ONLY: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Output,
    Input,
}

/// What a press does.
#[derive(Debug, PartialEq, Eq)]
enum Press {
    Pass,
    Keep,
    Send(i32),
    Style(bool),
    Highlight(usize),
}

#[derive(Default)]
struct Client {
    visible: usize,
    /// Indexed by `Field`.
    search: [String; 2],
    focus: Option<Field>,
    scroll: usize,
    drag: bool,
    records: Vec<PatternProviderView>,
    listing: Listing,
    stale: bool,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Client) -> R) -> R {
    let mut g = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Client::default))
}

pub(super) fn forget() {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn toolbar_rect(i: usize) -> [f32; 4] {
    [TOOLBAR[i][0], TOOLBAR[i][1], 16.0, 16.0]
}

fn height(visible: usize) -> f32 {
    HEADER + ROW * visible as f32 + FOOTER
}

impl Client {
    fn opened(visible: usize) -> Self {
        Self { visible, focus: Some(Field::Output), stale: true, ..Self::default() }
    }

    fn max_scroll(&self) -> usize {
        self.listing.rows.len().saturating_sub(self.visible)
    }

    /// Takes the server's providers, listing them again when they or a search changed.
    fn update(&mut self, records: Vec<PatternProviderView>, list: impl FnOnce(&[PatternProviderView], &[String; 2]) -> Listing) {
        if self.stale || records != self.records {
            self.listing = list(&records, &self.search);
            self.records = records;
            self.stale = false;
        }
        self.scroll = self.scroll.min(self.max_scroll());
    }

    fn edited(&mut self) {
        self.scroll = 0;
        self.stale = true;
    }

    /// The row shown at line `i`.
    fn row(&self, i: usize) -> Option<Row> {
        (i < self.visible).then(|| self.listing.rows.get(self.scroll + i).copied()).flatten()
    }

    /// The line under `y`.
    fn line_at(&self, y: f32) -> Option<usize> {
        let i = ((y - HEADER) / ROW).floor();
        (i >= 0.0 && (i as usize) < self.visible).then_some(i as usize)
    }

    fn in_slot_columns(&self, at: [f32; 2]) -> bool {
        inside(at, [SLOT_X - 1.0, HEADER, ROW * COLUMNS as f32, ROW * self.visible as f32])
    }

    /// The provider and slot under `at`.
    fn slot_at(&self, at: [f32; 2]) -> Option<(usize, usize)> {
        if !self.in_slot_columns(at) {
            return None;
        }
        let Row::Slots(provider, offset) = self.row(self.line_at(at[1])?)? else { return None };
        let slot = offset + ((at[0] - (SLOT_X - 1.0)) / ROW) as usize;
        (slot < self.records.get(provider)?.slots.len()).then_some((provider, slot))
    }

    /// The provider whose highlight button is under `at`: one on each provider's first slot row.
    fn highlight_at(&self, at: [f32; 2]) -> Option<usize> {
        let i = self.line_at(at[1])?;
        match self.row(i)? {
            Row::Slots(provider, 0) if inside(at, [HIGHLIGHT_X, SLOT_Y + ROW * i as f32, 16.0, 16.0]) => Some(provider),
            _ => None,
        }
    }

    fn scroll_to(&mut self, y: f32) {
        let travel = (ROW * self.visible as f32 - 2.0 - THUMB).max(1.0);
        let at = ((y - SCROLL_Y - THUMB / 2.0) / travel).clamp(0.0, 1.0);
        self.scroll = (at * self.max_scroll() as f32).round() as usize;
    }

    fn wheel(&mut self, dy: f64) -> bool {
        if dy == 0.0 {
            return false;
        }
        self.scroll = if dy > 0.0 { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(self.max_scroll()) };
        true
    }

    fn press(&mut self, at: [f32; 2], right: bool, shift: bool) -> Press {
        self.focus = [Field::Output, Field::Input].into_iter().find(|&f| inside(at, SEARCH[f as usize]));
        if let Some(field) = self.focus {
            if right && !self.search[field as usize].is_empty() {
                self.search[field as usize].clear();
                self.edited();
            }
            return Press::Keep;
        }
        if inside(at, toolbar_rect(0)) {
            return Press::Style(right);
        }
        if inside(at, toolbar_rect(1)) {
            return Press::Send(if right { PATTERN_SHOW_BACK } else { PATTERN_SHOW });
        }
        if inside(at, [SCROLL_X, SCROLL_Y, 12.0, ROW * self.visible as f32 - 2.0]) {
            self.drag = true;
            self.scroll_to(at[1]);
            return Press::Keep;
        }
        if !right && let Some(provider) = self.highlight_at(at) {
            return Press::Highlight(provider);
        }
        if !self.in_slot_columns(at) {
            return Press::Pass;
        }
        let click = match (shift, right) {
            (true, false) => PatternClick::Shift,
            (true, true) => return Press::Keep,
            (false, true) => PatternClick::Split,
            (false, false) => PatternClick::Pickup,
        };
        self.slot_at(at).map_or(Press::Keep, |(provider, slot)| Press::Send(pattern_slot_button(provider, slot, click)))
    }

    /// The middle button: the creative copy, which the server refuses outside creative.
    fn middle(&self, at: [f32; 2]) -> Option<i32> {
        self.slot_at(at).map(|(provider, slot)| pattern_slot_button(provider, slot, PatternClick::Duplicate))
    }

    fn key(&mut self, key: &str) -> bool {
        let Some(field) = self.focus else { return false };
        match key {
            "key.keyboard.escape" => return false,
            "key.keyboard.backspace" => {
                if self.search[field as usize].pop().is_some() {
                    self.edited();
                }
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.focus = None,
            _ => {}
        }
        true
    }

    fn typed(&mut self, ch: char) -> bool {
        let Some(field) = self.focus.filter(|_| !ch.is_control()) else { return false };
        let text = &mut self.search[field as usize];
        // A space into an empty box is swallowed (GuiExPatternTerminal.charTyped).
        if !(ch == ' ' && text.is_empty()) && text.chars().count() < MAX_SEARCH_CHARS {
            text.push(ch);
            self.edited();
        }
        true
    }
}

fn item_name(host: &dyn ClientHost, id: &str) -> String {
    key_name(host, &AeKey::item(id, "", 0, 0))
}

fn refresh(host: &dyn ClientHost, c: &mut Client) {
    c.update(client_pattern_providers(), |records, search| {
        let names = |keys: Vec<AeKey>| keys.iter().map(|k| key_name(host, k)).collect::<Vec<_>>();
        listing(records, &search[0], &search[1], &|id| item_name(host, id), &|pattern| {
            pattern_io(host, pattern).map(|(inputs, outputs)| (names(inputs), names(outputs)))
        })
    });
}

/// The screen as it opens: the terminal style's rows, empty searches and no highlight.
pub(super) fn layout() -> MenuScreenLayout {
    let visible = terminal_rows(FOOTER + HEADER).max(2);
    with(|c| *c = Client::opened(visible));
    highlight::forget();
    layout_for(visible)
}

fn layout_for(visible: usize) -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: height(visible),
        slots: vec![Some(ScreenSlot { position: HIDDEN, no_item_icon: None })],
        inventory_x: SLOT_X,
        inventory_y: height(visible) - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// AE2's text field cut to the 10 pixel boxes: its top and bottom five rows.
fn text_field(host: &dyn ClientHost, d: &mut dyn DrawContext, at: [f32; 2], text: &str, focused: bool) {
    let [x, y] = at;
    let w = SEARCH[0][2];
    let v = if focused { 24.0 } else { 0.0 };
    for (dy, v) in [(0.0, v), (5.0, v + 7.0)] {
        d.sprite("ae2:gui/text_field", [0.0, v, 1.0, 5.0], [x, y + dy, 1.0, 5.0], None);
        d.sprite("ae2:gui/text_field", [1.0, v, w - 2.0, 5.0], [x + 1.0, y + dy, w - 2.0, 5.0], None);
        d.sprite("ae2:gui/text_field", [127.0, v, 1.0, 5.0], [x + w - 1.0, y + dy, 1.0, 5.0], None);
    }
    if text.is_empty() && !focused {
        d.text(&translate(host, "gui.ae2.SearchPlaceholder", "Search..."), [x + 2.0, y + 1.0], 0xFFAE_AEAE, false);
    } else {
        let shown = if focused { format!("{text}_") } else { text.to_owned() };
        let shown = fit_text(d, &shown, w - 4.0);
        d.text(&shown, [x + 2.0, y + 1.0], 0xFFFF_FFFF, true);
    }
}

fn draw_row(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], c: &Client, i: usize) {
    let y = HEADER + ROW * i as f32;
    let (first, last) = (i == 0, i + 1 == c.visible);
    let band = if first { 0.0 } else if last { 72.0 } else { 36.0 };
    let strip = |d: &mut dyn DrawContext, v: f32, w: f32| {
        d.sprite(TEXTURE, [0.0, v + band, w, ROW], [o[0], o[1] + y, w, ROW], None);
    };
    strip(d, 51.0, WIDTH);
    match c.row(i) {
        Some(Row::Slots(provider, offset)) => {
            let Some(record) = c.records.get(provider) else { return };
            let slots = &record.slots[offset.min(record.slots.len())..];
            let slots = &slots[..slots.len().min(COLUMNS)];
            strip(d, 69.0, SLOT_X + ROW * slots.len() as f32 - 1.0);
            for (col, key) in slots.iter().enumerate() {
                let at = [o[0] + SLOT_X + ROW * col as f32, o[1] + y + 1.0];
                if let Some(fill) = c.listing.fill(provider, offset + col) {
                    d.fill([at[0], at[1], 16.0, 16.0], fill);
                }
                if let Some(key) = key {
                    draw_key(host, d, key, at, None);
                }
            }
            if offset == 0 {
                d.sprite(ICONS, [16.0, 0.0, 16.0, 16.0], [o[0] + HIGHLIGHT_X, o[1] + y + 1.0, 16.0, 16.0], None);
            }
        }
        Some(Row::Header(provider, count)) => {
            let Some(record) = c.records.get(provider) else { return };
            if let Some(icon) = stack_of_key(host, &AeKey::item(&record.group, "", 0, 0), 1) {
                d.item_stack(&icon, [o[0] + 24.0, o[1] + y + 6.0], 8.0);
            }
            let mut name = item_name(host, &record.group);
            if count > 1 {
                name.push_str(&format!(" ({count})"));
            }
            let name = fit_text(d, &name, 145.0);
            d.text(&name, [o[0] + 34.0, o[1] + y + 6.0], TEXT, false);
        }
        None => {}
    }
}

fn draw_screen(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], c: &Client) {
    let foot = HEADER + ROW * c.visible as f32;
    d.sprite(TEXTURE, [0.0, 0.0, WIDTH, HEADER], [o[0], o[1], WIDTH, HEADER], None);
    d.sprite(TEXTURE, [0.0, 159.0, WIDTH, FOOTER], [o[0], o[1] + foot, WIDTH, FOOTER], None);
    let title = translate(host, "gui.expatternprovider.ex_pattern_access_terminal", "ME Extended Pattern A. Terminal");
    d.text(&title, [o[0] + 21.0, o[1] + 11.0], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 21.0, o[1] + height(c.visible) - 93.0], TEXT, false);
    for i in 0..c.visible {
        draw_row(host, d, o, c, i);
    }
    for (field, rect) in [Field::Output, Field::Input].into_iter().zip(SEARCH) {
        text_field(host, d, [o[0] + rect[0], o[1] + rect[1]], &c.search[field as usize], c.focus == Some(field));
    }
    // Icon.TERMINAL_STYLE_* and Icon.PATTERN_TERMINAL_VISIBLE / NOT_FULL / ALL, as AE2's access terminal.
    let style = [[0.0, 208.0], [16.0, 208.0], [32.0, 208.0], [48.0, 208.0]][usize::from(terminal_style().min(3))];
    state_button(d, o, TOOLBAR[0], style);
    let mode = client_pattern_terminal().0.clamp(0, 2) as usize;
    state_button(d, o, TOOLBAR[1], [[96.0, 80.0], [128.0, 80.0], [112.0, 80.0]][mode]);
    let most = c.max_scroll();
    let track = ROW * c.visible as f32 - 2.0;
    let (sprite, dy) = if most == 0 {
        ("container/creative_inventory/scroller_disabled", 0.0)
    } else {
        ("container/creative_inventory/scroller", ((track - THUMB) * c.scroll as f32 / most as f32).floor())
    };
    d.sprite(sprite, [0.0, 0.0, 12.0, THUMB], [o[0] + SCROLL_X, o[1] + SCROLL_Y + dy, 12.0, THUMB], None);
}

pub(super) fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    with(|c| {
        refresh(host, c);
        draw_screen(host, d, o, c);
    });
}

pub(super) fn click(host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    let press = with(|c| {
        refresh(host, c);
        c.press(at, right, shift)
    });
    match press {
        Press::Pass => None,
        Press::Keep => Some(None),
        Press::Send(button) => Some(Some(button)),
        Press::Style(back) => {
            cycle_terminal_style(back);
            Some(None)
        }
        Press::Highlight(provider) => {
            if let Some((pos, side)) = with(|c| c.records.get(provider).map(|r| (r.pos, r.side))) {
                highlight::show(host, pos, side);
            }
            Some(None)
        }
    }
}

pub(super) fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let tr = |key: &str, fallback: &str| translate(host, key, fallback);
    if inside(at, SEARCH[0]) {
        lines.push(tr("gui.expatternprovider.ex_pattern_access_terminal.tooltip.01", "Search by output or pattern provider name."));
        return true;
    }
    if inside(at, SEARCH[1]) {
        lines.push(tr("gui.expatternprovider.ex_pattern_access_terminal.tooltip.02", "Search by input or pattern provider name."));
        return true;
    }
    if inside(at, toolbar_rect(0)) {
        lines.push(tr("gui.tooltips.ae2.TerminalStyle", "Terminal Style"));
        let (key, fallback) = [
            ("gui.tooltips.ae2.TerminalStyle_Small", "Small Centered Terminal"),
            ("gui.tooltips.ae2.TerminalStyle_Medium", "Medium Centered Terminal"),
            ("gui.tooltips.ae2.TerminalStyle_Tall", "Tall Centered Terminal"),
            ("gui.tooltips.ae2.TerminalStyle_Full", "Full-Height Terminal"),
        ][usize::from(terminal_style().min(3))];
        lines.push(format!("§7{}", tr(key, fallback)));
        return true;
    }
    if inside(at, toolbar_rect(1)) {
        lines.push(tr("gui.tooltips.ae2.InterfaceTerminalDisplayMode", "Display Mode"));
        let (key, fallback) = [
            ("gui.tooltips.ae2.ShowVisibleProviders", "Show visible Pattern Providers"),
            ("gui.tooltips.ae2.ShowNonFullProviders", "Show visible Pattern Providers with empty slots"),
            ("gui.tooltips.ae2.ShowAllProviders", "Show all Pattern Providers"),
        ][client_pattern_terminal().0.clamp(0, 2) as usize];
        lines.push(format!("§7{}", tr(key, fallback)));
        return true;
    }
    with(|c| {
        refresh(host, c);
        if c.highlight_at(at).is_some() {
            lines.push(tr("gui.expatternprovider.ex_pattern_access_terminal.tooltip.03", "Highlight the pattern provider in world."));
            return true;
        }
        if c.in_slot_columns(at) {
            if let Some((provider, slot)) = c.slot_at(at) {
                if let Some(key) = &c.records[provider].slots[slot] {
                    lines.push(key_name(host, key));
                    lines.extend(pattern_tooltip(host, key).into_iter().map(|l| format!("§7{l}")));
                }
            } else if let Some(Row::Header(provider, _)) = c.line_at(at[1]).and_then(|i| c.row(i))
                && let Some(record) = c.records.get(provider)
                && !record.machines.is_empty()
            {
                lines.push(tr("gui.ae2.AdjacentToDifferentMachines", "Adjacent to Different Machines"));
                lines.extend(record.machines.iter().map(|m| format!("§7{}", item_name(host, m))));
            }
            return true;
        }
        inside(at, [0.0, 0.0, WIDTH, HEADER + ROW * c.visible as f32])
    })
}

pub(super) fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != EX_PATTERN_ACCESS_MENU {
        return None;
    }
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, d| draw(host, d, frame.origin))
            .with_click(|host, frame, right| click(host, frame.at, right).map(|button| button.unwrap_or(CLIENT_ONLY)))
            .with_tooltip(|host, frame, slot, lines| {
                if slot.is_none() && lines.is_empty() {
                    let mut own = Vec::new();
                    tooltip(host, frame.at, &mut own);
                    lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
                }
            }),
    )
}

fn from_corner(screen: &ScreenView<'_>) -> [f32; 2] {
    [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]]
}

pub(super) fn on_key(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    with(|c| c.key(key))
}

pub(super) fn on_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    with(|c| c.typed(ch))
}

pub(super) fn on_scroll(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, dy: f64) -> bool {
    with(|c| {
        refresh(&*host, c);
        c.wheel(dy)
    })
}

pub(super) fn on_drag(host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> bool {
    with(|c| {
        if c.drag {
            refresh(&*host, c);
            c.scroll_to(from_corner(screen)[1]);
        }
        c.drag
    })
}

pub(super) fn on_release() {
    with(|c| c.drag = false);
}

pub(super) fn on_middle(host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> Option<i32> {
    with(|c| {
        refresh(&*host, c);
        c.middle(from_corner(screen))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::extendedae::pattern_access::search::tests::record;

    fn listed(visible: usize, slots: &[usize]) -> Client {
        let records = slots.iter().enumerate().map(|(i, &n)| record("a", i as i64, vec![None; n])).collect();
        let mut c = Client::opened(visible);
        c.update(records, |records, search| listing(records, &search[0], &search[1], &|g| g.to_owned(), &|_| None));
        c
    }

    fn slot(line: usize, col: usize) -> [f32; 2] {
        [SLOT_X + ROW * col as f32 + 8.0, SLOT_Y + ROW * line as f32 + 8.0]
    }

    #[test]
    fn the_row_at_offset_27_ends_at_slot_35() {
        let mut c = listed(6, &[36]);
        assert_eq!(c.row(4), Some(Row::Slots(0, 27)));
        assert_eq!(c.press(slot(4, 8), false, false), Press::Send(pattern_slot_button(0, 35, PatternClick::Pickup)));
        assert_eq!(c.press(slot(4, 8), true, false), Press::Send(pattern_slot_button(0, 35, PatternClick::Split)));
        assert_eq!(c.press(slot(4, 8), false, true), Press::Send(pattern_slot_button(0, 35, PatternClick::Shift)));
        assert_eq!(c.press(slot(4, 8), true, true), Press::Keep);
        assert_eq!(c.middle(slot(4, 8)), Some(pattern_slot_button(0, 35, PatternClick::Duplicate)));
        assert_eq!(c.press(slot(0, 0), false, false), Press::Keep);
        assert_eq!(c.middle(slot(0, 0)), None);
        assert_eq!(c.middle(slot(5, 0)), None);
    }

    #[test]
    fn a_short_row_has_no_slot_past_the_providers_last() {
        let c = listed(3, &[12]);
        assert_eq!(c.slot_at(slot(2, 2)), Some((0, 11)));
        assert_eq!(c.slot_at(slot(2, 3)), None);
    }

    #[test]
    fn each_provider_has_one_highlight_button_that_scrolls_with_it() {
        let mut c = listed(4, &[18, 9]);
        let button = |line: usize| [HIGHLIGHT_X + 8.0, SLOT_Y + ROW * line as f32 + 8.0];
        assert_eq!([0, 1, 2, 3].map(|i| c.highlight_at(button(i))), [None, Some(0), None, Some(1)]);
        assert_eq!(c.press(button(3), false, false), Press::Highlight(1));
        assert_eq!(c.press(button(3), true, false), Press::Pass);
        assert!(!c.wheel(0.0));
        assert!(c.wheel(-1.0) && c.scroll == 0, "four rows fit four lines");
        let mut c = listed(2, &[18, 9]);
        assert!(c.wheel(-1.0));
        assert_eq!(c.highlight_at(button(0)), Some(0));
    }

    #[test]
    fn the_scroll_bar_drags_and_stays_within_the_rows() {
        let mut c = listed(3, &[36, 36]);
        assert_eq!(c.max_scroll(), 6);
        assert_eq!(c.press([SCROLL_X + 6.0, SCROLL_Y + 1.0], false, false), Press::Keep);
        assert!(c.drag && c.scroll == 0);
        c.scroll_to(1_000.0);
        assert_eq!(c.scroll, 6);
        for _ in 0..3 {
            c.wheel(-1.0);
        }
        assert_eq!(c.scroll, 6);
        c.wheel(1.0);
        assert_eq!(c.scroll, 5);
        c.update(c.records[..1].to_vec(), |r, _| listing(r, "", "", &|g| g.to_owned(), &|_| None));
        assert_eq!(c.scroll, 2);
    }

    #[test]
    fn the_two_searches_take_text_and_right_click_clears() {
        let mut c = Client::opened(3);
        assert_eq!(c.focus, Some(Field::Output));
        assert!(c.typed(' '));
        assert!(c.search[0].is_empty());
        for ch in "oak x".chars() {
            assert!(c.typed(ch));
        }
        assert!(c.key("key.keyboard.backspace"));
        assert!(c.key("key.keyboard.e"));
        assert!(!c.key("key.keyboard.escape"));
        let input = [SEARCH[1][0] + 1.0, SEARCH[1][1] + 1.0];
        assert_eq!(c.press(input, false, false), Press::Keep);
        c.typed('l');
        assert_eq!(c.search, ["oak ".to_owned(), "l".to_owned()]);
        assert_eq!(c.press(input, true, false), Press::Keep);
        assert_eq!(c.search, ["oak ".to_owned(), String::new()]);
        assert_eq!(c.press([150.0, 15.0], false, false), Press::Pass);
        assert!(!c.typed('z') && !c.key("key.keyboard.e"));
        for _ in 0..100 {
            c.press(input, false, false);
            c.typed('x');
        }
        assert_eq!(c.search[1].len(), MAX_SEARCH_CHARS);
    }

    #[test]
    fn the_toolbar_sends_ae2s_display_mode_buttons() {
        let mut c = listed(3, &[9]);
        let at = |i: usize| [TOOLBAR[i][0] + 8.0, TOOLBAR[i][1] + 8.0];
        assert_eq!(c.press(at(0), true, false), Press::Style(true));
        assert_eq!(c.press(at(1), false, false), Press::Send(PATTERN_SHOW));
        assert_eq!(c.press(at(1), true, false), Press::Send(PATTERN_SHOW_BACK));
    }

    #[test]
    fn the_layout_is_209_wide_with_the_inventory_in_the_footer() {
        let l = layout_for(6);
        assert_eq!((l.width, l.height), (209.0, 256.0));
        assert_eq!((l.inventory_x, l.inventory_y), (22.0, 174.0));
        assert_eq!(l.slots.len(), 1);
        assert!(l.own_labels && l.own_background);
    }
}
