//! GuiAssemblerMatrix: every pattern core's slots in rows of nine, a search over their outputs, the running jobs and the
//! cancel and show buttons.

use crate::addons::extendedae::matrix_screen::MATRIX_MENU;
use crate::addons::extendedae::matrix_screen::search::{COLUMNS, Row, fill, matches, rows};
use crate::api::menu::{
    MATRIX_CANCEL, MATRIX_SHOW, MatrixView, PatternClick, client_matrix_view, draw_key, fit_text, key_name,
    matrix_slot_button, pattern_io, pattern_tooltip, state_button, translate,
};
use mod_api::{ClientHost, DrawContext, MenuScreen, MenuScreenLayout, MenuScreenOpen, ScreenView, Text};
use std::sync::Mutex;

const TEXTURE: &str = "extendedae:gui/assembler_matrix";
const WIDTH: f32 = 195.0;
const HEIGHT: f32 = 199.0;
const TEXT: u32 = 0xFF40_4040;
const ROW: f32 = 18.0;
const VISIBLE: usize = 4;
const SLOT_X: f32 = 8.0;
const SLOT_Y: f32 = 31.0;
const SEARCH: [f32; 4] = [7.0, 17.0, 65.0, 10.0];
const SCROLL_X: f32 = 175.0;
const SCROLL_Y: f32 = SLOT_Y;
const SCROLL_HEIGHT: f32 = ROW * VISIBLE as f32 - 2.0;
const THUMB: f32 = 15.0;
/// The scrollbar's wheel and page step.
const WHEEL_STEP: usize = 2;
const TOOLBAR: [[f32; 2]; 2] = [[-18.0, 8.0], [-18.0, 28.0]];
const MAX_SEARCH_CHARS: usize = 64;
const CLIENT_ONLY: i32 = -1;

/// What a press does.
#[derive(Debug, PartialEq, Eq)]
enum Press {
    Pass,
    Keep,
    Send(i32),
}

#[derive(Default)]
struct Client {
    search: String,
    focus: bool,
    scroll: usize,
    drag: bool,
    view: Option<MatrixView>,
    rows: Vec<Row>,
    /// By core, then slot: what the search matched.
    hits: Vec<Vec<bool>>,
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

/// The top left of the slot at screen line `line` and column `col`.
fn slot_origin(line: usize, col: usize) -> [f32; 2] {
    [SLOT_X + ROW * col as f32, SLOT_Y + ROW * line as f32]
}

fn grid_rect() -> [f32; 4] {
    [SLOT_X, SLOT_Y, ROW * COLUMNS as f32, ROW * VISIBLE as f32]
}

/// The background's empty-row sprite (its top, in the texture) for screen line `line`: the first, a middle or the last.
fn empty_row_v(line: usize) -> f32 {
    match line {
        0 => 199.0,
        l if l + 1 == VISIBLE => 235.0,
        _ => 217.0,
    }
}

impl Client {
    fn opened() -> Self {
        Self { focus: true, stale: true, ..Self::default() }
    }

    fn max_scroll(&self) -> usize {
        self.rows.len().saturating_sub(VISIBLE)
    }

    /// Takes the server's matrix, listing its rows and matching the search again when it or the search changed.
    fn update(&mut self, view: Option<MatrixView>, find: impl FnOnce(&MatrixView, &str) -> Vec<Vec<bool>>) {
        if self.stale || view != self.view {
            self.rows = view.as_ref().map(rows).unwrap_or_default();
            self.hits = view.as_ref().map(|v| find(v, &self.search)).unwrap_or_default();
            self.view = view;
            self.stale = false;
        }
        self.scroll = self.scroll.min(self.max_scroll());
    }

    fn edited(&mut self) {
        self.scroll = 0;
        self.stale = true;
    }

    /// The core and slot under `at`.
    fn slot_at(&self, at: [f32; 2]) -> Option<(usize, usize)> {
        if !inside(at, grid_rect()) {
            return None;
        }
        let line = ((at[1] - SLOT_Y) / ROW) as usize;
        let col = ((at[0] - SLOT_X) / ROW) as usize;
        let (core, offset) = *self.rows.get(self.scroll + line)?;
        let slot = offset + col;
        (slot < self.view.as_ref()?.cores.get(core)?.slots.len()).then_some((core, slot))
    }

    fn scroll_to(&mut self, y: f32) {
        let travel = (SCROLL_HEIGHT - THUMB).max(1.0);
        let at = ((y - SCROLL_Y - THUMB / 2.0) / travel).clamp(0.0, 1.0);
        self.scroll = (at * self.max_scroll() as f32).round() as usize;
    }

    fn wheel(&mut self, dy: f64) -> bool {
        if dy == 0.0 {
            return false;
        }
        self.scroll =
            if dy > 0.0 { self.scroll.saturating_sub(WHEEL_STEP) } else { (self.scroll + WHEEL_STEP).min(self.max_scroll()) };
        true
    }

    fn press(&mut self, at: [f32; 2], right: bool, shift: bool) -> Press {
        self.focus = inside(at, SEARCH);
        if self.focus {
            if right && !self.search.is_empty() {
                self.search.clear();
                self.edited();
            }
            return Press::Keep;
        }
        if inside(at, toolbar_rect(0)) {
            return Press::Send(MATRIX_CANCEL);
        }
        if inside(at, toolbar_rect(1)) {
            return Press::Send(MATRIX_SHOW);
        }
        if inside(at, [SCROLL_X, SCROLL_Y, 12.0, SCROLL_HEIGHT]) {
            self.drag = true;
            self.scroll_to(at[1]);
            return Press::Keep;
        }
        if !inside(at, grid_rect()) {
            return Press::Pass;
        }
        let click = match (shift, right) {
            (true, false) => PatternClick::Shift,
            (true, true) => return Press::Keep,
            (false, true) => PatternClick::Split,
            (false, false) => PatternClick::Pickup,
        };
        self.slot_at(at).map_or(Press::Keep, |(core, slot)| Press::Send(matrix_slot_button(core, slot, click)))
    }

    /// The middle button: the creative copy, which the server refuses outside creative.
    fn middle(&self, at: [f32; 2]) -> Option<i32> {
        self.slot_at(at).map(|(core, slot)| matrix_slot_button(core, slot, PatternClick::Duplicate))
    }

    fn key(&mut self, key: &str) -> bool {
        if !self.focus {
            return false;
        }
        match key {
            "key.keyboard.escape" => return false,
            "key.keyboard.backspace" => {
                if self.search.pop().is_some() {
                    self.edited();
                }
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.focus = false,
            _ => {}
        }
        true
    }

    fn typed(&mut self, ch: char) -> bool {
        if !self.focus || ch.is_control() {
            return false;
        }
        if !(ch == ' ' && self.search.is_empty()) && self.search.chars().count() < MAX_SEARCH_CHARS {
            self.search.push(ch);
            self.edited();
        }
        true
    }
}

fn refresh(host: &dyn ClientHost, c: &mut Client) {
    c.update(client_matrix_view(), |view, search| {
        matches(view, search, &|pattern| {
            pattern_io(host, pattern).map(|(_, outputs)| outputs.iter().map(|k| key_name(host, k)).collect())
        })
    });
}

/// The screen as it opens: an empty search, focused, at the top. The menu's own slots are the player's inventory.
fn layout() -> MenuScreenLayout {
    with(|c| *c = Client::opened());
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: Vec::new(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// AE2's text field cut to the 10 pixel boxes: its top and bottom five rows.
fn text_field(host: &dyn ClientHost, d: &mut dyn DrawContext, at: [f32; 2], text: &str, focused: bool) {
    let [x, y] = at;
    let w = SEARCH[2];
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

fn draw_screen(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], c: &Client) {
    d.sprite(TEXTURE, [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    for line in c.rows.len()..VISIBLE {
        d.sprite(TEXTURE, [0.0, empty_row_v(line), 162.0, ROW], [o[0] + 7.0, o[1] + 18.0 * line as f32 + 30.0, 162.0, ROW], None);
    }
    let title = translate(host, "gui.expatternprovider.assembler_matrix", "Assembler Matrix");
    d.text(&title, [o[0] + 7.0, o[1] + 6.0], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 7.0, o[1] + HEIGHT - 93.0], TEXT, false);
    let (running, shown) = c.view.as_ref().map_or((0, true), |v| (v.running, v.shown));
    let threads = translate(host, "gui.expatternprovider.assembler_matrix.threads", "Running Jobs: %s");
    d.text(&threads.replace("%s", &running.to_string()), [o[0] + 80.0, o[1] + 19.0], TEXT, false);
    text_field(host, d, [o[0] + SEARCH[0], o[1] + SEARCH[1]], &c.search, c.focus);
    if let Some(view) = &c.view {
        for line in 0..VISIBLE {
            let Some(&(core, offset)) = c.rows.get(c.scroll + line) else { break };
            let slots = &view.cores[core].slots;
            for (col, key) in slots[offset..slots.len().min(offset + COLUMNS)].iter().enumerate() {
                let [x, y] = slot_origin(line, col);
                let at = [o[0] + x, o[1] + y];
                if let Some(color) = fill(&c.hits, core, offset + col) {
                    d.fill([at[0], at[1], 16.0, 16.0], color);
                }
                if let Some(key) = key {
                    draw_key(host, d, key, at, None);
                }
            }
        }
    }
    // Icon.CLEAR, then Icon.PATTERN_ACCESS_SHOW / HIDE as the pattern provider's toggle.
    state_button(d, o, TOOLBAR[0], [96.0, 0.0]);
    state_button(d, o, TOOLBAR[1], if shown { [64.0, 80.0] } else { [80.0, 80.0] });
    let most = c.max_scroll();
    let (sprite, dy) = if most == 0 {
        ("container/creative_inventory/scroller_disabled", 0.0)
    } else {
        ("container/creative_inventory/scroller", ((SCROLL_HEIGHT - THUMB) * c.scroll as f32 / most as f32).floor())
    };
    d.sprite(sprite, [0.0, 0.0, 12.0, THUMB], [o[0] + SCROLL_X, o[1] + SCROLL_Y + dy, 12.0, THUMB], None);
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    with(|c| {
        refresh(host, c);
        draw_screen(host, d, o, c);
    });
}

fn click(host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    let press = with(|c| {
        refresh(host, c);
        c.press(at, right, shift)
    });
    match press {
        Press::Pass => None,
        Press::Keep => Some(None),
        Press::Send(button) => Some(Some(button)),
    }
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let tr = |key: &str, fallback: &str| translate(host, key, fallback);
    if inside(at, SEARCH) {
        lines.push(tr("gui.expatternprovider.assembler_matrix.tooltip", "Search pattern"));
        return true;
    }
    if inside(at, toolbar_rect(0)) {
        lines.push(tr("gui.expatternprovider.assembler_matrix.cancel", "Stop all crafting jobs and return ingredients"));
        return true;
    }
    if inside(at, toolbar_rect(1)) {
        lines.push(tr("gui.ae2.PatternAccessTerminal", "Pattern Access Terminal"));
        lines.push(format!("§7{}", tr("gui.ae2.PatternAccessTerminalHint", "Show Or Hide on Pattern Access Terminal.")));
        return true;
    }
    with(|c| {
        refresh(host, c);
        if let Some((core, slot)) = c.slot_at(at) {
            match c.view.as_ref().and_then(|v| v.cores[core].slots[slot].as_ref()) {
                Some(key) => {
                    lines.push(key_name(host, key));
                    lines.extend(pattern_tooltip(host, key).into_iter().map(|l| format!("§7{l}")));
                }
                None => lines.push(tr("gui.expatternprovider.assembler_matrix.pattern", "Only accepts crafting pattern")),
            }
            return true;
        }
        inside(at, grid_rect())
    })
}

pub(super) fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MATRIX_MENU {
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
    use crate::addons::extendedae::matrix_screen::search::tests::{core, view};
    use crate::addons::extendedae::matrix_screen::search::{DIM_FILL, MATCH_FILL};

    fn listed(cores: usize) -> Client {
        let mut c = Client::opened();
        c.update(Some(view(vec![core(vec![None; 36]); cores])), |_, _| Vec::new());
        c
    }

    fn centre(line: usize, col: usize) -> [f32; 2] {
        let [x, y] = slot_origin(line, col);
        [x + 8.0, y + 8.0]
    }

    #[test]
    fn row_zero_column_eight_is_at_152_31() {
        assert_eq!(slot_origin(0, 8), [152.0, 31.0]);
        assert_eq!(slot_origin(0, 0), [8.0, 31.0]);
        assert_eq!(slot_origin(3, 0), [8.0, 85.0]);
    }

    #[test]
    fn the_scroll_range_is_the_rows_beyond_four() {
        for (cores, most) in [(0, 0), (1, 0), (2, 4), (3, 8)] {
            assert_eq!(listed(cores).max_scroll(), most, "{cores} cores");
        }
    }

    #[test]
    fn the_empty_row_sprites_fill_what_the_cores_leave_of_four_rows() {
        let sprites = |rows: usize| (rows..VISIBLE).map(empty_row_v).collect::<Vec<_>>();
        assert_eq!(sprites(0), [199.0, 217.0, 217.0, 235.0]);
        assert_eq!(sprites(1), [217.0, 217.0, 235.0]);
        assert_eq!(sprites(2), [217.0, 235.0]);
        assert_eq!(sprites(3), [235.0]);
        assert!(sprites(4).is_empty());
    }

    #[test]
    fn a_slot_click_sends_the_slot_button_of_its_core() {
        let mut c = listed(2);
        c.scroll = 3;
        assert_eq!(c.slot_at(centre(0, 0)), Some((0, 27)));
        assert_eq!(c.slot_at(centre(1, 8)), Some((1, 8)));
        let at = centre(1, 8);
        assert_eq!(c.press(at, false, false), Press::Send(matrix_slot_button(1, 8, PatternClick::Pickup)));
        assert_eq!(c.press(at, true, false), Press::Send(matrix_slot_button(1, 8, PatternClick::Split)));
        assert_eq!(c.press(at, false, true), Press::Send(matrix_slot_button(1, 8, PatternClick::Shift)));
        assert_eq!(c.press(at, true, true), Press::Keep);
        assert_eq!(c.middle(at), Some(matrix_slot_button(1, 8, PatternClick::Duplicate)));
        assert_eq!(c.press([100.0, 160.0], false, false), Press::Pass);
    }

    #[test]
    fn a_row_past_the_last_has_no_slot() {
        let mut c = Client::opened();
        c.update(Some(view(vec![core(vec![None; 12])])), |_, _| Vec::new());
        assert_eq!(c.slot_at(centre(1, 2)), Some((0, 11)));
        assert_eq!(c.slot_at(centre(1, 3)), None);
        assert_eq!(c.slot_at(centre(2, 0)), None);
        assert_eq!(c.press(centre(2, 0), false, false), Press::Keep);
        assert_eq!(c.middle(centre(2, 0)), None);
    }

    #[test]
    fn the_buttons_send_cancel_and_show() {
        let mut c = listed(1);
        let at = |i: usize| [TOOLBAR[i][0] + 8.0, TOOLBAR[i][1] + 8.0];
        assert_eq!(c.press(at(0), false, false), Press::Send(MATRIX_CANCEL));
        assert_eq!(c.press(at(1), true, false), Press::Send(MATRIX_SHOW));
        assert_ne!(MATRIX_CANCEL, MATRIX_SHOW);
    }

    #[test]
    fn the_scroll_bar_drags_and_the_wheel_steps_by_two() {
        let mut c = listed(3);
        assert_eq!(c.max_scroll(), 8);
        assert_eq!(c.press([SCROLL_X + 6.0, SCROLL_Y + 1.0], false, false), Press::Keep);
        assert!(c.drag && c.scroll == 0);
        c.scroll_to(1_000.0);
        assert_eq!(c.scroll, 8);
        c.scroll = 0;
        assert!(c.wheel(-1.0) && c.scroll == 2);
        for _ in 0..9 {
            c.wheel(-1.0);
        }
        assert_eq!(c.scroll, 8);
        assert!(c.wheel(1.0) && c.scroll == 6);
        assert!(!c.wheel(0.0));
        c.update(Some(view(vec![core(vec![None; 36])])), |_, _| Vec::new());
        assert_eq!(c.scroll, 0);
    }

    #[test]
    fn the_search_takes_text_matches_and_right_click_clears() {
        let mut c = Client::opened();
        assert!(c.focus);
        assert!(c.typed(' ') && c.search.is_empty());
        for ch in "oak x".chars() {
            assert!(c.typed(ch));
        }
        assert!(c.key("key.keyboard.backspace") && c.key("key.keyboard.e"));
        assert!(!c.key("key.keyboard.escape"));
        assert_eq!(c.search, "oak ");
        let inside_box = [SEARCH[0] + 1.0, SEARCH[1] + 1.0];
        assert_eq!(c.press(inside_box, true, false), Press::Keep);
        assert!(c.search.is_empty() && c.stale);
        assert_eq!(c.press([150.0, 15.0], false, false), Press::Pass);
        assert!(!c.focus && !c.typed('z') && !c.key("key.keyboard.e"));
        c.press(inside_box, false, false);
        for _ in 0..100 {
            c.typed('x');
        }
        assert_eq!(c.search.len(), MAX_SEARCH_CHARS);
    }

    #[test]
    fn a_search_dims_every_slot_it_does_not_match() {
        let mut c = Client::opened();
        c.search = "oak".to_owned();
        let v = view(vec![core(vec![None; 36])]);
        c.update(Some(v), |view, _| view.cores.iter().map(|k| (0..k.slots.len()).map(|s| s == 2).collect()).collect());
        assert_eq!([1, 2].map(|s| fill(&c.hits, 0, s)), [Some(DIM_FILL), Some(MATCH_FILL)]);
        c.search.clear();
        c.edited();
        c.update(c.view.clone(), |_, _| Vec::new());
        assert_eq!(fill(&c.hits, 0, 2), None);
    }

    #[test]
    fn the_layout_is_195_by_199_over_the_players_inventory_only() {
        let l = layout();
        assert_eq!((l.width, l.height), (195.0, 199.0));
        assert_eq!((l.inventory_x, l.inventory_y), (8.0, 117.0));
        assert!(l.slots.is_empty() && l.own_labels && l.own_background);
    }
}
