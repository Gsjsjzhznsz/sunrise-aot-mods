//! Jade's OptionsList and OptionsNav (`gui/config`), as `SmoothScrollableList`s: the scrolling list of a config screen's
//! rows, laid out as a list or (Plugin Settings) as cards with the secondary options in a popup, and the navigation
//! column of its section titles. Both are one mounted widget each that owns its rows and moves their controls every
//! frame, as Java's entries place their widgets in `extractContent`.
//!
//! The two talk through `SHARED`: the search box's text, the title the column asks the list to show on top, the
//! title the list is in (which the column marks), the key mapping being bound, and the first invalid input (which
//! Save & Quit refuses to save past).
use crate::config_widgets::{Control, alpha, click_sound, text_at, text_left};
use mod_api::client::widgets::{ScreenWidget, WidgetNarration, WidgetTooltip};
use mod_api::*;
use std::cell::RefCell;

/// BaseOptionsScreen: the list's rows are 26 high, the column's 18; the column is 120 wide.
pub(crate) const ITEM_H: f32 = 26.0;
pub(crate) const NAV_ITEM_H: f32 = 18.0;
pub(crate) const NAV_W: f32 = 120.0;
/// OptionsList's card constants.
const CARD_GAP: f32 = 8.0;
const CARD_HEIGHT: f32 = 42.0;
const CARD_HEIGHT_TALL: f32 = 46.0;
const CARD_BLEED: f32 = 3.0;
const CARD_SHADOW: f32 = 4.0;
const CARD_ICON: f32 = 16.0;
const CARD_ARROW: f32 = 15.0;
const MIN_CARD_WIDTH: f32 = 168.0;
const MAX_CARDS_PER_ROW: f32 = 3.0;
/// AbstractSelectionList's padding above the first row.
const HEADER: f32 = 2.0;
/// SecondaryPopup.
const FADE_MS: f32 = 100.0;
const SLIDE: f32 = 8.0;
const WHITE: u32 = 0xFFFF_FFFF;
/// ChatFormatting.GRAY.
pub(crate) const GRAY: u32 = 0xFFAA_AAAA;

/// What the list, the column and the screen share.
#[derive(Default)]
pub(crate) struct Shared {
    /// The search box's text, and a count bumped when it changes.
    pub search: String,
    pub search_gen: u32,
    /// The list's scroll, kept for a rebuilt list (BaseOptionsScreen.init keeps it).
    pub scroll: f32,
    /// OptionsNav's press: the title to show on top.
    pub show_title: Option<usize>,
    /// OptionsList.currentTitle.
    pub current_title: Option<usize>,
    /// The column's titles: the row, its text and width.
    pub nav: Vec<(usize, Text, f32)>,
    /// OptionsList.selectedKey: the index in `client::KEYS` being bound.
    pub selecting: Option<usize>,
    /// OptionsList.invalidEntry, and Save & Quit's ask to focus it.
    pub invalid: Option<usize>,
    pub focus_invalid: bool,
}

thread_local! {
    pub(crate) static SHARED: RefCell<Shared> = RefCell::new(Shared::default());
}

pub(crate) fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.with_borrow_mut(f)
}

/// SmoothChasingValue.
#[derive(Clone, Copy, Default)]
struct Chase {
    value: f32,
    target: f32,
}

impl Chase {
    fn start(&mut self, v: f32) {
        self.value = v;
        self.target = v;
    }
    fn moving(&self) -> bool {
        (self.target - self.value).abs() > 0.007_812_5
    }
    fn tick(&mut self, speed: f32, ticks: f32) {
        let diff = self.target - self.value;
        if diff.abs() < 2.441_406_2e-4 {
            self.value = self.target;
        } else {
            self.value += diff * speed * ticks.min(20.0);
        }
    }
}

/// A row's widget and where it sits (OptionsList.EntryWidget).
pub(crate) struct Slot {
    pub ctl: Box<dyn Control>,
    pub off_x: f32,
    /// `floatRight`: placed from the widget zone at the right.
    pub right: bool,
}

/// How a row places its title.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Look {
    /// OptionsList.Title: centred, a section.
    Title,
    /// OptionValue: indented under its parent.
    Value,
    /// OptionButton, KeybindOptionButton, ProfileEntry.
    Plain,
}

/// OptionsList.Entry.
pub(crate) struct Entry {
    pub look: Look,
    pub title: Text,
    pub title_color: u32,
    title_w: Option<f32>,
    /// The description, shown over the title (getDescription).
    pub desc: Vec<Text>,
    /// getMessages: what the search looks in, lower case.
    pub words: Vec<String>,
    /// The card's icon, an item id.
    pub icon: Option<&'static str>,
    /// OptionValue.indent.
    pub indent: f32,
    /// A boolean (BooleanOptionValue): its widget sits inline on a card.
    pub inline: bool,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// A secondary option: on a card it shows in its primary's popup.
    pub secondary: bool,
    pub slots: Vec<Slot>,
    /// `mainWidget`: the first slot.
    pub disabled: bool,
    /// What the row stands for (a profile's number), for `refresh`.
    pub tag: usize,
    /// The title's widest (StringWidget.setMaxWidth).
    pub title_max: Option<f32>,
    /// Brings the row up to date when a setting changed (ProfileConfigScreen.refresh, the style's button).
    pub refresh: Option<fn(&mut Entry, &dyn ClientHost)>,
    seen_epoch: u32,
    /// The description wrapped at 255, with its widest line, measured once.
    tip: Option<(Vec<Text>, f32)>,
    rect: [f32; 4],
    card: bool,
    popup: bool,
    popup_sized: bool,
}

impl Entry {
    pub fn new(look: Look, title: Text) -> Self {
        Self {
            look,
            title,
            title_color: WHITE,
            title_w: None,
            desc: Vec::new(),
            words: Vec::new(),
            icon: None,
            indent: 0.0,
            inline: false,
            parent: None,
            children: Vec::new(),
            secondary: false,
            slots: Vec::new(),
            disabled: false,
            tag: 0,
            title_max: None,
            refresh: None,
            seen_epoch: 0,
            tip: None,
            rect: [0.0; 4],
            card: false,
            popup: false,
            popup_sized: false,
        }
    }

    pub fn slot(mut self, ctl: impl Control + 'static, off_x: f32, right: bool) -> Self {
        self.slots.push(Slot {
            ctl: Box::new(ctl),
            off_x,
            right,
        });
        self
    }

    /// Sets a title's text again (its width measured anew).
    pub fn set_title(&mut self, title: Text) {
        self.title = title;
        self.title_w = None;
    }

    /// Entry.setDisabled: its widgets inactive.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        for s in &mut self.slots {
            s.ctl.set_active(!disabled);
        }
    }

    fn content(&self) -> [f32; 4] {
        let [x, y, w, h] = self.rect;
        [x + 2.0, y + 2.0, w - 4.0, h - 4.0]
    }

    fn title_width(&mut self, host: &dyn ClientHost) -> f32 {
        *self
            .title_w
            .get_or_insert_with(|| host.text_width(&self.title) as f32)
    }

    /// getTextX.
    fn text_x(&mut self, host: &dyn ClientHost) -> f32 {
        if self.card {
            return if self.icon.is_some() { 26.0 } else { 6.0 };
        }
        match self.look {
            Look::Title => {
                let cw = self.content()[2];
                ((cw - self.title_width(host)) / 2.0).floor() - 10.0
            }
            Look::Value => self.indent + 10.0,
            Look::Plain => 10.0,
        }
    }

    fn text_y(&self) -> f32 {
        if self.look == Look::Title { 0.0 } else { -3.0 }
    }

    /// getWidgetZone.
    fn widget_zone(&self) -> f32 {
        if !self.card {
            match (self.popup, self.slots.first()) {
                (true, Some(s)) => s.ctl.bounds()[2] + 10.0,
                _ => 110.0,
            }
        } else if self.inline {
            37.0
        } else {
            8.0
        }
    }

    fn card_height(&self) -> f32 {
        if self.inline { CARD_HEIGHT } else { CARD_HEIGHT_TALL }
    }

    fn expandable(&self) -> bool {
        !self.secondary && self.look != Look::Title && !self.children.is_empty()
    }

    fn over(&self, [mx, my]: [f32; 2]) -> bool {
        let [x, y, w, h] = self.rect;
        if self.card {
            mx >= x - CARD_BLEED && mx < x + w + CARD_BLEED && my >= y - CARD_BLEED && my < y + h + CARD_BLEED
        } else {
            mx >= x && mx < x + w && my >= y && my < y + h
        }
    }

    fn over_widget(&self, mouse: [f32; 2]) -> bool {
        self.slots.iter().any(|s| {
            let [x, y, w, h] = s.ctl.bounds();
            s.ctl.visible() && mouse[0] >= x && mouse[0] < x + w && mouse[1] >= y && mouse[1] < y + h
        })
    }

    fn set_card(&mut self, card: bool) {
        self.card = card;
        for s in &mut self.slots {
            s.ctl.set_card(card);
        }
    }

    /// applyPopupWidgets: in the popup the widgets are ten narrower, once.
    fn size_for_popup(&mut self) {
        if !self.popup_sized {
            self.popup_sized = true;
            for s in &mut self.slots {
                let w = s.ctl.bounds()[2];
                s.ctl.set_width((w - 10.0).max(20.0));
            }
        }
    }

    /// Places the widgets for the list (`extractContent`) or the card (`extractCardContent`).
    fn place(&mut self) {
        let [cx, cy, cw, ch] = self.content();
        if !self.card {
            let zone = self.widget_zone();
            let mid = cy + (ch / 2.0).floor();
            for s in &mut self.slots {
                let h = s.ctl.bounds()[3];
                let x = if s.right { cw - zone + s.off_x } else { s.off_x };
                s.ctl.set_pos(cx + x, mid - (h / 2.0).floor());
            }
            return;
        }
        if self.inline {
            let mid = cy + (ch / 2.0).floor();
            for s in &mut self.slots {
                let [_, _, w, h] = s.ctl.bounds();
                let x = if s.right { cx + cw - w - 4.0 } else { cx + s.off_x };
                s.ctl.set_pos(x, mid - (h / 2.0).floor());
            }
        } else {
            let bottom = cy + ch - 2.0;
            for s in &mut self.slots {
                s.ctl.set_width(cw - 8.0);
                let h = s.ctl.bounds()[3];
                s.ctl.set_pos(cx + 4.0, bottom - h);
            }
        }
    }

    fn draw(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        hovered: bool,
        hot: Option<usize>,
        focus: Option<usize>,
        a: f32,
    ) {
        self.place();
        let [x, y, w, h] = self.rect;
        let [cx, cy, cw, ch] = self.content();
        let text_x = self.text_x(host);
        if self.card {
            let expandable = self.expandable();
            let bg = match (expandable, hovered) {
                (true, true) => "jade:card_background_expandable_hover",
                (true, false) => "jade:card_background_expandable",
                (false, true) => "jade:card_background_hover",
                (false, false) => "jade:card_background",
            };
            let edge = CARD_BLEED + CARD_SHADOW;
            draw.gui_nine_slice(bg, [x - edge, y - edge, w + 2.0 * edge, h + 2.0 * edge], WHITE);
            let (icon_y, title_y) = if self.inline {
                let mid = cy + (ch / 2.0).floor();
                (mid - 8.0, mid - 4.0)
            } else {
                (cy + 1.0, cy + 4.0)
            };
            let max_w = cw - text_x - self.widget_zone();
            let tw = self.title_width(host);
            text_left(draw, &self.title, tw, [cx + text_x, title_y, max_w, 9.0], alpha(self.title_color, a));
            for (i, s) in self.slots.iter_mut().enumerate() {
                if s.ctl.visible() {
                    s.ctl.render(host, draw, mouse, hot == Some(i), focus == Some(i), 0.0);
                }
            }
            if let Some(icon) = self.icon
                && let Some(key) = crate::gfx::item_key(host, icon)
            {
                draw.item(key, [cx + 4.0, icon_y], CARD_ICON);
            }
            if expandable {
                draw.sprite_whole(
                    "jade:card_arrow",
                    [
                        x + ((w - CARD_ARROW) / 2.0).floor(),
                        y + h + CARD_BLEED - CARD_ARROW - 2.0,
                        CARD_ARROW,
                        CARD_ARROW,
                    ],
                    None,
                );
            }
            return;
        }
        let mid = cy + (ch / 2.0).floor();
        let ty = mid + self.text_y();
        let tw = self.title_width(host);
        if self.look == Look::Title {
            text_at(draw, &self.title, [cx + text_x, ty], alpha(self.title_color, a));
        } else {
            let mut max_w = (cw - text_x - self.widget_zone()).max(0.0);
            if let Some(m) = self.title_max {
                max_w = max_w.min(m);
            }
            text_left(draw, &self.title, tw, [cx + text_x, ty, max_w, 9.0], alpha(self.title_color, a));
        }
        for (i, s) in self.slots.iter_mut().enumerate() {
            if s.ctl.visible() {
                s.ctl.set_alpha(a);
                s.ctl.render(host, draw, mouse, hot == Some(i), focus == Some(i), 0.0);
            }
        }
    }

    /// The description, wrapped at 255 (BaseOptionsScreen.setTooltipForNextFrame), measured once.
    fn tooltip(&mut self, draw: &dyn DrawContext) -> Option<&(Vec<Text>, f32)> {
        if self.desc.is_empty() {
            return None;
        }
        if self.tip.is_none() {
            let mut lines = Vec::new();
            for d in &self.desc {
                match draw.wrap_text(d, 255.0) {
                    Ok(wrapped) if !wrapped.is_empty() => lines.extend(wrapped),
                    _ => lines.push(d.clone()),
                }
            }
            let w = lines
                .iter()
                .map(|l| draw.text_width_styled(l))
                .fold(0.0f32, f32::max);
            self.tip = Some((lines, w));
        }
        self.tip.as_ref()
    }
}

/// SecondaryPopup.
#[derive(Default)]
struct Popup {
    expanded: Option<usize>,
    fading: Option<usize>,
    sticky: bool,
    pending: Option<(usize, [f32; 2], u64)>,
    rect: [f32; 4],
    alpha: f32,
    slide: f32,
    fade_at: u64,
}

impl Popup {
    fn slide_offset(&self) -> f32 {
        ((self.slide - 1.0) * SLIDE).round()
    }
    fn inside(&self, [mx, my]: [f32; 2]) -> bool {
        let [x, y, w, h] = self.rect;
        mx >= x && mx < x + w && my >= y && my < y + h
    }
    fn expand(&mut self, e: usize, sticky: bool) {
        self.expanded = Some(e);
        self.fading = None;
        self.alpha = 0.0;
        self.slide = 0.0;
        self.sticky = sticky;
    }
    fn collapse(&mut self) {
        if self.expanded.is_some() {
            self.fading = self.expanded.take();
            self.sticky = false;
            self.slide = 1.0;
        }
    }
    fn reset(&mut self) {
        *self = Self {
            fade_at: self.fade_at,
            ..Self::default()
        };
    }
    fn tick(&mut self, now: u64) {
        let step = now.saturating_sub(self.fade_at) as f32 / FADE_MS;
        self.fade_at = now;
        if self.expanded.is_some() {
            self.alpha = (self.alpha + step).clamp(0.0, 1.0);
            self.slide = (self.slide + step).clamp(0.0, 1.0);
            self.fading = None;
        } else if self.fading.is_some() {
            self.alpha = (self.alpha - step).clamp(0.0, 1.0);
            if self.alpha <= 0.0 {
                self.fading = None;
            }
        }
    }
    fn effective(&self) -> Option<usize> {
        self.expanded.or(self.fading)
    }
}

/// OptionsList.
pub(crate) struct OptionsList {
    rect: [f32; 4],
    screen: [f32; 2],
    card: bool,
    entries: Vec<Entry>,
    no_results: Entry,
    /// `children()`: the rows shown (the search's result), by index; `usize::MAX` is the no-results row.
    shown: Vec<usize>,
    smooth: Chase,
    scroll: f32,
    last_ms: Option<u64>,
    content_h: f32,
    hovered: Option<usize>,
    hot: Option<(usize, usize)>,
    focus: Option<(usize, usize)>,
    drag: Option<(usize, usize, i32)>,
    bar_drag: bool,
    popup: Popup,
    search_gen: u32,
    in_world: bool,
}

const NO_RESULTS: usize = usize::MAX;

impl OptionsList {
    /// The list at `rect`, as cards when `cards` and there is room for two a row (setDisplayMode).
    pub fn new(rect: [f32; 4], screen: [f32; 2], cards: bool, entries: Vec<Entry>, no_results: Text, in_world: bool) -> Self {
        let mut no_results = Entry::new(Look::Title, no_results);
        no_results.title_color = GRAY;
        let mut list = Self {
            rect,
            screen,
            card: false,
            entries,
            no_results,
            shown: Vec::new(),
            smooth: Chase::default(),
            scroll: 0.0,
            last_ms: None,
            content_h: 0.0,
            hovered: None,
            hot: None,
            focus: None,
            drag: None,
            bar_drag: false,
            popup: Popup::default(),
            search_gen: u32::MAX,
            in_world,
        };
        list.card = cards && list.cards_per_row() > 1.0;
        let (search, gen_, scroll) = shared(|s| (s.search.clone(), s.search_gen, s.scroll));
        list.search_gen = gen_;
        list.update_search(&search);
        list.layout();
        let max = list.max_scroll();
        list.smooth.start(scroll.clamp(0.0, max));
        list.scroll = list.smooth.value.round();
        list.layout();
        list
    }

    fn card_row_width(&self) -> f32 {
        (self.rect[2] - 16.0).min(900.0)
    }

    fn cards_per_row(&self) -> f32 {
        (self.card_row_width() / MIN_CARD_WIDTH).floor().clamp(1.0, MAX_CARDS_PER_ROW)
    }

    fn row_width(&self) -> f32 {
        if self.card {
            self.card_row_width()
        } else {
            self.rect[2].min(300.0)
        }
    }

    fn row_left(&self) -> f32 {
        self.rect[0] + (self.rect[2] / 2.0).floor() - (self.row_width() / 2.0).floor()
    }

    fn max_scroll(&self) -> f32 {
        (self.content_h - self.rect[3]).max(0.0)
    }

    fn entry(&self, i: usize) -> &Entry {
        if i == NO_RESULTS { &self.no_results } else { &self.entries[i] }
    }

    fn entry_mut(&mut self, i: usize) -> &mut Entry {
        if i == NO_RESULTS {
            &mut self.no_results
        } else {
            &mut self.entries[i]
        }
    }

    fn root(&self, mut i: usize) -> usize {
        while let Some(p) = self.entries[i].parent {
            i = p;
        }
        i
    }

    fn matches(&self, i: usize, words: &[&str]) -> bool {
        let e = &self.entries[i];
        words.iter().all(|w| e.words.iter().any(|m| m.contains(w)))
    }

    fn walk(&self, i: usize, out: &mut Vec<bool>) {
        out[i] = true;
        for &c in &self.entries[i].children {
            self.walk(c, out);
        }
    }

    /// OptionsList.updateSearch / collectSearch: the rows shown, and a popup to open when one card is found.
    fn update_search(&mut self, search: &str) {
        let mut result = Vec::new();
        let mut expand = None;
        let lower = search.to_lowercase();
        let words: Vec<&str> = lower.split_whitespace().collect();
        let n = self.entries.len();
        if search.trim().is_empty() {
            for i in 0..n {
                let e = &self.entries[i];
                if !self.card || !e.secondary {
                    result.push(i);
                    if self.card && e.look != Look::Title {
                        result.extend(e.children.iter().copied());
                    }
                }
            }
        } else if self.card {
            let hits: Vec<usize> = (0..n)
                .filter(|&i| {
                    let e = &self.entries[i];
                    !e.secondary
                        && e.look != Look::Title
                        && (self.matches(i, &words) || e.children.iter().any(|&c| self.matches(c, &words)))
                })
                .collect();
            if hits.is_empty() {
                result.push(NO_RESULTS);
            } else {
                let mut last_title = None;
                for &i in &hits {
                    if let Some(p) = self.entries[i].parent
                        && self.entries[p].look == Look::Title
                        && last_title != Some(p)
                    {
                        result.push(p);
                        last_title = Some(p);
                    }
                    result.push(i);
                    result.extend(self.entries[i].children.iter().copied());
                }
                if hits.len() == 1 && !self.entries[hits[0]].children.is_empty() {
                    expand = Some(hits[0]);
                }
            }
        } else {
            let mut matched = vec![false; n];
            for i in 0..n {
                if self.matches(i, &words) {
                    self.walk(i, &mut matched);
                    let mut cur = i;
                    while let Some(p) = self.entries[cur].parent {
                        matched[p] = true;
                        cur = p;
                    }
                }
            }
            result.extend((0..n).filter(|&i| matched[i]));
            if result.is_empty() {
                result.push(NO_RESULTS);
            }
        }
        if result != self.shown {
            self.shown = result;
            self.popup.reset();
            if let Some(e) = expand {
                self.popup.expand(e, true);
            }
            self.focus = None;
            self.drag = None;
            self.content_h = 0.0;
            self.layout();
            self.smooth.start(0.0);
            self.scroll = 0.0;
            self.refresh_nav();
        }
    }

    /// OptionsNav.refresh: the titles shown, when there is more than one row.
    fn refresh_nav(&mut self) {
        let mut nav = Vec::new();
        if self.shown.len() > 1 {
            for &i in &self.shown {
                if i != NO_RESULTS && self.entries[i].look == Look::Title {
                    let e = &self.entries[i];
                    nav.push((i, e.title.clone(), e.title_w.unwrap_or(-1.0)));
                }
            }
        }
        shared(|s| {
            s.nav = nav;
            if s.current_title.is_some_and(|t| !self.shown.contains(&t)) {
                s.current_title = None;
            }
        });
    }

    /// OptionsList.layoutCards, or the plain rows.
    fn layout(&mut self) {
        let row_left = self.row_left();
        let row_w = self.row_width();
        if !self.card {
            let top = self.rect[1] + HEADER - self.scroll;
            for k in 0..self.shown.len() {
                let i = self.shown[k];
                let e = self.entry_mut(i);
                e.set_card(false);
                e.popup = false;
                e.rect = [row_left, top + k as f32 * ITEM_H, row_w, ITEM_H];
            }
            self.content_h = self.shown.len() as f32 * ITEM_H + 4.0;
            return;
        }
        let per = self.cards_per_row();
        let card_w = ((row_w - CARD_GAP * (per - 1.0)) / per).floor();
        let top = self.rect[1] + HEADER + 3.0 - self.scroll;
        let mut y = top;
        let mut row: Vec<usize> = Vec::with_capacity(3);
        let place_row = |entries: &mut Vec<Entry>, row: &[usize], y: f32| -> f32 {
            let h = row
                .iter()
                .map(|&i| entries[i].card_height())
                .fold(0.0f32, f32::max);
            for (k, &i) in row.iter().enumerate() {
                entries[i].rect = [row_left + k as f32 * (card_w + CARD_GAP), y, card_w, h];
            }
            y + h + CARD_GAP
        };
        for k in 0..self.shown.len() {
            let i = self.shown[k];
            if i != NO_RESULTS && self.entries[i].secondary {
                continue;
            }
            let is_title = i == NO_RESULTS || self.entries[i].look == Look::Title;
            if is_title {
                if !row.is_empty() {
                    y = place_row(&mut self.entries, &row, y);
                    row.clear();
                }
                let e = self.entry_mut(i);
                e.set_card(false);
                e.rect = [row_left, y, row_w, ITEM_H];
                y += ITEM_H + CARD_GAP;
            } else {
                self.entries[i].set_card(true);
                row.push(i);
                if row.len() as f32 >= per {
                    y = place_row(&mut self.entries, &row, y);
                    row.clear();
                }
            }
        }
        if !row.is_empty() {
            y = place_row(&mut self.entries, &row, y);
        }
        self.layout_popup(row_left, row_w);
        self.content_h = y - top + 4.0;
    }

    /// OptionsList.layoutSecondaryPopup.
    fn layout_popup(&mut self, row_left: f32, row_w: f32) {
        let open = self.popup.effective();
        for &i in &self.shown {
            if i != NO_RESULTS
                && self.entries[i].secondary
                && open.is_none_or(|p| !self.entries[p].children.contains(&i))
            {
                self.entries[i].rect = [0.0, -100_000.0, 0.0, 0.0];
                self.entries[i].popup = false;
            }
        }
        self.popup.rect = [0.0; 4];
        let Some(p) = open else { return };
        let options = self.entries[p].children.clone();
        if options.is_empty() {
            return;
        }
        let [ex, ey, ew, eh] = self.entries[p].rect;
        let pad_y = 3.0;
        let panel_w = row_w.min(ew.max(220.0));
        let panel_x = ex.min(row_left + row_w - panel_w).max(row_left);
        let mut panel_y = ey + eh + 6.0;
        let panel_h = pad_y * 2.0 + options.len() as f32 * ITEM_H;
        let bottom = self.rect[1] + self.rect[3];
        if panel_y + panel_h > bottom {
            panel_y = self.rect[1].max(bottom - panel_h);
        }
        self.popup.rect = [panel_x, panel_y, panel_w, panel_h];
        let mut item_y = panel_y + pad_y + self.popup.slide_offset();
        for i in options {
            let e = &mut self.entries[i];
            e.set_card(false);
            e.popup = true;
            e.size_for_popup();
            e.indent = 0.0;
            e.rect = [panel_x, item_y, panel_w, ITEM_H];
            item_y += ITEM_H;
        }
    }

    fn set_target(&mut self, v: f32) {
        self.smooth.target = v.clamp(0.0, self.max_scroll());
    }

    /// OptionsList.showOnTop.
    fn show_on_top(&mut self, i: usize) {
        if self.card {
            let y = self.entry(i).rect[1];
            self.set_target(self.scroll + y - (self.rect[1] + HEADER));
        } else if let Some(k) = self.shown.iter().position(|&s| s == i) {
            self.set_target(ITEM_H * k as f32 + 1.0);
        }
        if self.entry(i).look == Look::Title {
            shared(|s| s.current_title = Some(i));
        }
    }

    /// AbstractSelectionList.scrollToEntry.
    fn scroll_to(&mut self, i: usize) {
        let [_, y, _, h] = self.entry(i).rect;
        let top = self.rect[1];
        let bottom = top + self.rect[3];
        if y < top {
            self.set_target(self.scroll - (top - y) - HEADER);
        } else if y + h > bottom {
            self.set_target(self.scroll + (y + h - bottom) + HEADER);
        }
    }

    /// The rows drawn this frame, in order (the popup's after the rest).
    fn drawn(&self) -> impl Iterator<Item = usize> + '_ {
        let popup = self.popup.effective();
        let top = self.rect[1];
        let bottom = top + self.rect[3];
        let in_popup = move |i: usize| {
            i != NO_RESULTS && popup.is_some_and(|p| self.entries[p].children.contains(&i))
        };
        let visible = move |i: usize| {
            let [_, y, _, h] = self.entry(i).rect;
            y + h >= top && y <= bottom
        };
        self.shown
            .iter()
            .copied()
            .filter(move |&i| !(self.card && in_popup(i)) && visible(i))
            .chain(
                self.shown
                    .iter()
                    .copied()
                    .filter(move |&i| self.card && in_popup(i) && visible(i)),
            )
    }

    /// The row and widget under `mouse`, the popup's first.
    fn hit(&self, mouse: [f32; 2]) -> Option<(usize, Option<usize>)> {
        if !self.in_list(mouse) {
            return None;
        }
        if let Some(p) = self.popup.expanded
            && self.card
            && self.popup.rect[2] > 0.0
            && self.popup.inside(mouse)
        {
            for &c in &self.entries[p].children {
                if self.entries[c].over(mouse) {
                    return Some((c, self.slot_at(c, mouse)));
                }
            }
            return None;
        }
        for &i in &self.shown {
            let e = self.entry(i);
            if (self.card && e.secondary) || !e.over(mouse) {
                continue;
            }
            return Some((i, self.slot_at(i, mouse)));
        }
        None
    }

    fn slot_at(&self, i: usize, [mx, my]: [f32; 2]) -> Option<usize> {
        self.entry(i).slots.iter().position(|s| {
            let [x, y, w, h] = s.ctl.bounds();
            s.ctl.visible() && s.ctl.active() && mx >= x && mx < x + w && my >= y && my < y + h
        })
    }

    fn in_list(&self, [mx, my]: [f32; 2]) -> bool {
        let [x, y, w, h] = self.rect;
        mx >= x && mx < x + w && my >= y && my < y + h
    }

    fn bar(&self) -> Option<([f32; 4], [f32; 4])> {
        let max = self.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let [_, y, _, h] = self.rect;
        let x = self.screen[0] - 6.0;
        let total = self.content_h.max(1.0);
        let thumb_h = (h * h / total).clamp(32.0, (h - 8.0).max(32.0)).floor();
        let thumb_y = y + (self.scroll * (h - thumb_h) / max).floor();
        Some(([x, y, 6.0, h], [x, thumb_y.max(y), 6.0, thumb_h]))
    }

    fn set_focus(&mut self, next: Option<(usize, usize)>) {
        if self.focus == next {
            return;
        }
        if let Some((e, s)) = self.focus
            && let Some(slot) = self.entry_mut(e).slots.get_mut(s)
        {
            slot.ctl.set_focused(false);
        }
        self.focus = next;
        if let Some((e, s)) = next {
            if let Some(slot) = self.entry_mut(e).slots.get_mut(s) {
                slot.ctl.set_focused(true);
            }
            self.scroll_to(e);
        }
    }

    fn focusable(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for &i in &self.shown {
            let e = self.entry(i);
            if self.card && e.secondary && self.popup.expanded.is_none_or(|p| e.parent != Some(p)) {
                continue;
            }
            for (k, s) in e.slots.iter().enumerate() {
                if s.ctl.visible() && s.ctl.active() {
                    out.push((i, k));
                }
            }
        }
        out
    }

    /// OptionsList.updateSaveState: the first input that doesn't pass its check.
    fn invalid(&self) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.slots.iter().any(|s| !s.ctl.valid()))
    }

    fn tick_scroll(&mut self, host: &dyn ClientHost) {
        let now = host.millis();
        let ticks = self.last_ms.map_or(0.0, |t| now.saturating_sub(t) as f32 / 50.0);
        self.last_ms = Some(now);
        self.smooth.target = self.smooth.target.clamp(0.0, self.max_scroll());
        self.smooth.tick(0.6, ticks);
        if self.smooth.moving() {
            self.scroll = self.smooth.value.round();
        } else {
            self.scroll = self.smooth.target.round();
        }
        self.popup.tick(now);
        if let Some((e, _, at)) = self.popup.pending
            && now.saturating_sub(at) >= 120
        {
            self.popup.pending = None;
            click_sound(host);
            if self.popup.expanded == Some(e) {
                self.popup.collapse();
            } else {
                self.popup.expand(e, false);
            }
        }
    }

    /// The description of the row under the pointer, below or above its row
    /// (BelowOrAboveListEntryTooltipPositioner).
    fn draw_tooltip(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let Some(i) = self.hovered else { return };
        let row_right = self.row_left() + self.row_width();
        let screen = self.screen;
        let e = self.entry_mut(i);
        let text_x = e.content()[0] + e.text_x(host);
        let tw = e.title_width(host);
        if mouse[0] < text_x || mouse[0] >= text_x + tw {
            return;
        }
        let [_, ry, _, rh] = e.rect;
        let Some((lines, w)) = e.tooltip(&*draw) else { return };
        let h = lines.len() as f32 * 10.0 - 2.0;
        let mut x = text_x;
        let mut y = ry + rh + 1.0;
        if y + h + 6.0 > screen[1] {
            y = ry - h - 1.0 - 6.0;
        }
        if x + w + 6.0 > screen[0] {
            x = (row_right - w).max(4.0);
        }
        // The game's tooltip goes 12 right of and 12 above the point it is given.
        let _ = draw.gui_tooltip(lines, [x - 12.0 + 4.0, y + 12.0 + 4.0]);
    }
}

impl ScreenWidget for OptionsList {
    fn bounds(&self) -> [f32; 4] {
        let [x, y, w, h] = self.rect;
        // The scroll bar sits at the screen's right edge.
        [x, y, (self.screen[0] - x).max(w), h]
    }

    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        hovered: bool,
        _focused: bool,
        _partial_tick: f32,
    ) {
        // The search box, the column's press and Save & Quit's refusal.
        let (gen_, search, show, focus_invalid) = shared(|s| {
            let changed = s.search_gen != self.search_gen;
            (
                s.search_gen,
                changed.then(|| s.search.clone()),
                s.show_title.take(),
                std::mem::take(&mut s.focus_invalid),
            )
        });
        if let Some(search) = search {
            self.search_gen = gen_;
            self.update_search(&search);
        }
        let epoch = crate::opts::settings_epoch();
        for e in &mut self.entries {
            if let Some(refresh) = e.refresh
                && e.seen_epoch != epoch
            {
                e.seen_epoch = epoch;
                refresh(e, host);
            }
        }
        self.tick_scroll(host);
        self.layout();
        if let Some(t) = show {
            self.show_on_top(t);
        }
        let invalid = self.invalid();
        if focus_invalid && let Some(e) = invalid {
            self.set_focus(Some((e, 0)));
        }
        // The pointer's row (OptionsList.extractWidgetRenderState), and the section it is in.
        let in_list = hovered && self.in_list(mouse);
        if let Some(e) = self.popup.expanded
            && !self.popup.sticky
        {
            let over_card = self.entries[e].over(mouse);
            let over_popup = self.popup.rect[2] > 0.0 && {
                let [px, py, pw, ph] = self.popup.rect;
                let [ex, ey, ew, eh] = self.entries[e].rect;
                let (cl, cr, ct, cb) = (ex - CARD_BLEED, ex + ew + CARD_BLEED, ey - CARD_BLEED, ey + eh + CARD_BLEED);
                self.popup.inside(mouse)
                    || (mouse[0] >= cl.min(px)
                        && mouse[0] < cr.max(px + pw)
                        && ((mouse[1] >= cb && mouse[1] < py) || (mouse[1] >= py + ph && mouse[1] < ct)))
            };
            let keyboard_inside = self
                .focus
                .is_some_and(|(f, _)| f == e || self.entries.get(f).is_some_and(|x| x.parent == Some(e)));
            if !over_card && !over_popup && !keyboard_inside {
                self.popup.collapse();
                self.layout();
            }
        }
        let hit = if in_list { self.hit(mouse) } else { None };
        self.hovered = hit.map(|(i, _)| i);
        self.hot = hit.and_then(|(i, s)| s.map(|s| (i, s)));
        if let Some(i) = self.hovered
            && i != NO_RESULTS
        {
            let title = if self.entries[i].look == Look::Title {
                i
            } else {
                self.root(i)
            };
            if self.entries[title].look == Look::Title {
                shared(|s| s.current_title = Some(title));
            }
        }
        shared(|s| {
            s.scroll = self.smooth.target;
            s.invalid = invalid;
        });
        // AbstractSelectionList: the background, the rows clipped to the list, the separator and the scroll bar.
        draw.draw_menu_background(self.rect, self.in_world);
        let rows: Vec<usize> = self.drawn().collect();
        let card = self.card;
        let list_x = self.rect[0];
        let list_w = self.rect[2];
        let popup_open = self.popup.effective();
        let popup_rect = self.popup.rect;
        let popup_alpha = self.popup.alpha;
        let slide = self.popup.slide_offset();
        let hovered_row = self.hovered;
        let hot = self.hot;
        let focus = self.focus;
        let entries = &mut self.entries;
        let no_results = &mut self.no_results;
        let mut popup_drawn = false;
        let _ = draw.with_scissor(self.rect, &mut |draw| {
            for &i in &rows {
                let e = if i == NO_RESULTS { &mut *no_results } else { &mut entries[i] };
                let in_popup = card && e.popup;
                if in_popup && !popup_drawn {
                    popup_drawn = true;
                    if popup_open.is_some() && popup_rect[2] > 0.0 {
                        let [px, py, pw, ph] = popup_rect;
                        draw.sprite_whole(
                            "jade:popup_background",
                            [px - 3.0, py - 3.0 + slide, pw + 6.0, ph + 6.0],
                            Some(alpha(WHITE, popup_alpha)),
                        );
                    }
                }
                let is_hovered = hovered_row == Some(i);
                // extractSelection: the list's rows light up across the list.
                if !card && is_hovered && e.look != Look::Title {
                    let [_, y, _, h] = e.rect;
                    draw.fill([list_x, y, list_w, h], 0x33FF_FFFF);
                }
                let a = if in_popup { popup_alpha } else { 1.0 };
                let hot_slot = hot.filter(|(r, _)| *r == i).map(|(_, s)| s);
                let focus_slot = focus.filter(|(r, _)| *r == i).map(|(_, s)| s);
                e.draw(host, draw, mouse, is_hovered, hot_slot, focus_slot, a);
            }
        });
        // OptionsList.extractListSeparators: the footer separator under the list, across the screen.
        let sep = if self.in_world {
            "minecraft:textures/gui/inworld_footer_separator.png"
        } else {
            "minecraft:textures/gui/footer_separator.png"
        };
        let y = self.rect[1] + self.rect[3];
        let mut x = 0.0;
        let mut drawn = true;
        while x < self.screen[0] && drawn {
            let w = (self.screen[0] - x).min(32.0);
            drawn = draw.sprite(sep, [0.0, 0.0, w, 2.0], [x, y, w, 2.0], None);
            x += 32.0;
        }
        if !drawn {
            draw.fill([0.0, y, self.screen[0], 1.0], 0x40FF_FFFF);
            draw.fill([0.0, y + 1.0, self.screen[0], 1.0], 0xBF00_0000);
        }
        if let Some((track, thumb)) = self.bar() {
            draw.gui_nine_slice("widget/scroller_background", track, WHITE);
            draw.gui_nine_slice("widget/scroller", thumb, WHITE);
        }
        if in_list && self.hot.is_none() {
            self.draw_tooltip(host, draw, mouse);
        }
    }

    fn mouse_moved(&mut self, host: &mut dyn ClientHost, mouse: [f32; 2]) {
        for i in self.drawn().collect::<Vec<_>>() {
            for s in &mut self.entry_mut(i).slots {
                s.ctl.mouse_moved(host, mouse);
            }
        }
    }

    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        modifiers: u32,
        double_click: bool,
    ) -> bool {
        // OptionsList.mouseClicked: while a key waits, the button is the key.
        if let Some(k) = shared(|s| s.selecting.take()) {
            let name = match button {
                0 => "key.mouse.left".to_owned(),
                1 => "key.mouse.right".to_owned(),
                2 => "key.mouse.middle".to_owned(),
                n => format!("key.mouse.{}", n + 1),
            };
            crate::keys::set_key(&crate::client::KEYS[k][0].replace('.', "_"), &name, 0);
            return true;
        }
        if let Some((track, _)) = self.bar()
            && button == 0
            && mouse[0] >= track[0]
            && mouse[0] < track[0] + track[2]
            && mouse[1] >= track[1]
            && mouse[1] < track[1] + track[3]
        {
            self.bar_drag = true;
            return true;
        }
        if !self.in_list(mouse) {
            self.set_focus(None);
            return false;
        }
        if let Some(p) = self.popup.expanded
            && self.card
            && self.popup.rect[2] > 0.0
            && self.popup.inside(mouse)
            && self.hit(mouse).is_none_or(|(i, _)| self.entries.get(i).is_none_or(|e| e.parent != Some(p)))
        {
            return true;
        }
        match self.hit(mouse) {
            Some((i, Some(s))) => {
                let handled = self
                    .entry_mut(i)
                    .slots
                    .get_mut(s)
                    .is_some_and(|slot| slot.ctl.mouse_clicked(host, mouse, button, modifiers, double_click));
                if handled {
                    self.drag = Some((i, s, button));
                    self.set_focus(Some((i, s)));
                } else {
                    self.set_focus(None);
                }
            }
            Some((i, None)) => {
                self.set_focus(None);
                // Entry.mouseClicked: a card with secondary options opens them a moment later (a drag cancels it).
                if self.card
                    && i != NO_RESULTS
                    && self.entries[i].expandable()
                    && !self.entries[i].over_widget(mouse)
                {
                    self.popup.pending = Some((i, mouse, host.millis()));
                }
            }
            None => self.set_focus(None),
        }
        true
    }

    fn mouse_dragged(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        delta: [f32; 2],
        modifiers: u32,
    ) -> bool {
        if let Some((_, at, _)) = self.popup.pending
            && ((mouse[0] - at[0]).abs() > 2.0 || (mouse[1] - at[1]).abs() > 2.0)
        {
            self.popup.pending = None;
        }
        if self.bar_drag {
            if let Some((track, thumb)) = self.bar() {
                let room = (track[3] - thumb[3]).max(1.0);
                let k = (self.max_scroll() / room).max(1.0);
                let v = self.scroll + delta[1] * k;
                self.set_target(v);
                self.smooth.value = self.smooth.target;
            }
            return true;
        }
        if let Some((i, s, b)) = self.drag
            && b == button
        {
            let dragging = self
                .entry_mut(i)
                .slots
                .get_mut(s)
                .is_some_and(|slot| slot.ctl.mouse_dragged(host, mouse, button, delta, modifiers));
            if dragging {
                return true;
            }
        }
        // SmoothScrollableList.mouseDragged: dragging the rows scrolls them.
        if button == 0 && self.in_list(mouse) {
            let v = self.scroll - delta[1];
            self.set_target(v);
            self.smooth.value = self.smooth.target;
            self.scroll = self.smooth.value;
            return true;
        }
        false
    }

    fn mouse_released(&mut self, host: &mut dyn ClientHost, mouse: [f32; 2], button: i32, modifiers: u32) -> bool {
        if std::mem::take(&mut self.bar_drag) {
            return true;
        }
        if let Some((i, s, b)) = self.drag.take()
            && b == button
        {
            return self
                .entry_mut(i)
                .slots
                .get_mut(s)
                .is_some_and(|slot| slot.ctl.mouse_released(host, mouse, button, modifiers));
        }
        false
    }

    fn mouse_scrolled(&mut self, _host: &mut dyn ClientHost, mouse: [f32; 2], scroll: [f64; 2], modifiers: u32) -> bool {
        if !self.in_list(mouse) && self.bar().is_none_or(|(t, _)| mouse[0] < t[0]) {
            return false;
        }
        // SmoothScrollableList.scrollRate: three rows a notch, nine with Ctrl.
        let rate = ITEM_H * if modifiers & 2 != 0 { 9.0 } else { 3.0 };
        let v = self.smooth.target - scroll[1] as f32 * rate;
        self.set_target(v);
        true
    }

    fn key_pressed(&mut self, host: &mut dyn ClientHost, key: &str, repeat: bool, modifiers: u32) -> bool {
        if let Some((i, s)) = self.focus
            && self
                .entry_mut(i)
                .slots
                .get_mut(s)
                .is_some_and(|slot| slot.ctl.key_pressed(host, key, repeat, modifiers))
        {
            return true;
        }
        let list = self.focusable();
        let at = self.focus.and_then(|f| list.iter().position(|x| *x == f));
        let next = match key {
            "key.keyboard.tab" => {
                if modifiers & 1 != 0 {
                    match at {
                        Some(0) => None,
                        Some(k) => Some(k - 1),
                        None => list.len().checked_sub(1),
                    }
                } else {
                    match at {
                        Some(k) if k + 1 < list.len() => Some(k + 1),
                        Some(_) => None,
                        None => (!list.is_empty()).then_some(0),
                    }
                }
            }
            "key.keyboard.down" | "key.keyboard.up" => {
                let down = key == "key.keyboard.down";
                let row = self.focus.map(|(r, _)| r);
                let rows: Vec<usize> = list.iter().map(|(r, _)| *r).collect();
                let k = match (row, at) {
                    (Some(r), Some(k)) => {
                        if down {
                            (k..list.len()).find(|&j| rows[j] != r)
                        } else {
                            (0..k).rev().find(|&j| rows[j] != r).map(|j| {
                                let target = rows[j];
                                (0..=j).find(|&x| rows[x] == target).unwrap_or(j)
                            })
                        }
                    }
                    _ => (!list.is_empty()).then_some(if down { 0 } else { list.len() - 1 }),
                };
                if k.is_none() {
                    return false;
                }
                k
            }
            _ => return false,
        };
        match next {
            Some(k) => {
                self.set_focus(Some(list[k]));
                true
            }
            None => {
                self.set_focus(None);
                false
            }
        }
    }

    fn key_released(&mut self, host: &mut dyn ClientHost, key: &str, modifiers: u32) -> bool {
        let Some((i, s)) = self.focus else { return false };
        self.entry_mut(i)
            .slots
            .get_mut(s)
            .is_some_and(|slot| slot.ctl.key_released(host, key, modifiers))
    }

    fn char_typed(&mut self, host: &mut dyn ClientHost, c: char, modifiers: u32) -> bool {
        let Some((i, s)) = self.focus else { return false };
        self.entry_mut(i)
            .slots
            .get_mut(s)
            .is_some_and(|slot| slot.ctl.char_typed(host, c, modifiers))
    }

    fn captures_input(&self) -> bool {
        self.focus.is_some_and(|(i, s)| {
            self.entry(i)
                .slots
                .get(s)
                .is_some_and(|slot| slot.ctl.captures_input())
        })
    }

    fn set_focused(&mut self, focused: bool) {
        if !focused {
            self.set_focus(None);
        } else if self.focus.is_none() {
            let first = self.focusable().first().copied();
            self.set_focus(first);
        }
    }

    fn tooltip(&self) -> Option<WidgetTooltip> {
        let (i, s) = self.hot.or(self.focus)?;
        self.entry(i).slots.get(s)?.ctl.tooltip()
    }

    fn narration(&self, mouse: [f32; 2]) -> Option<WidgetNarration> {
        let (i, s) = self.hot.or(self.focus)?;
        self.entry(i).slots.get(s)?.ctl.narration(mouse)
    }
}

/// OptionsNav: the section titles; a press scrolls the list to one, and the one the list is in is marked.
pub(crate) struct OptionsNav {
    rect: [f32; 4],
    smooth: Chase,
    scroll: f32,
    last_ms: Option<u64>,
    in_world: bool,
    hovered_row: Option<usize>,
    bar_drag: bool,
    /// OptionsNav.current.
    current: usize,
}

impl OptionsNav {
    pub fn new(rect: [f32; 4], in_world: bool) -> Self {
        Self {
            rect,
            smooth: Chase::default(),
            scroll: 0.0,
            last_ms: None,
            in_world,
            hovered_row: None,
            bar_drag: false,
            current: 0,
        }
    }

    fn count(&self) -> usize {
        shared(|s| s.nav.len())
    }

    fn max_scroll(&self) -> f32 {
        let content = self.count() as f32 * NAV_ITEM_H + 4.0;
        (content - self.rect[3]).max(0.0)
    }

    fn row_at(&self, [mx, my]: [f32; 2]) -> Option<usize> {
        let [x, y, w, h] = self.rect;
        if mx < x || mx >= x + w || my < y || my >= y + h {
            return None;
        }
        let k = ((my - (y + HEADER) + self.scroll) / NAV_ITEM_H).floor();
        (k >= 0.0 && (k as usize) < self.count()).then_some(k as usize)
    }

    fn bar(&self) -> Option<([f32; 4], [f32; 4])> {
        let max = self.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let [x, y, w, h] = self.rect;
        let total = self.count() as f32 * NAV_ITEM_H + 4.0;
        let thumb_h = (h * h / total).clamp(32.0, (h - 8.0).max(32.0)).floor();
        let thumb_y = y + (self.scroll * (h - thumb_h) / max).floor();
        let bx = x + w - 8.0;
        Some(([bx, y, 6.0, h], [bx, thumb_y.max(y), 6.0, thumb_h]))
    }
}

impl ScreenWidget for OptionsNav {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }

    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        hovered: bool,
        _focused: bool,
        _partial_tick: f32,
    ) {
        let now = host.millis();
        let ticks = self.last_ms.map_or(0.0, |t| now.saturating_sub(t) as f32 / 50.0);
        self.last_ms = Some(now);
        let [x, y, _, h] = self.rect;
        let current_title = shared(|s| s.current_title);
        // OptionsNav.Entry.extractContent: the list's section centred in the column unless the pointer is on it.
        let current = shared(|s| s.nav.iter().position(|(i, _, _)| Some(*i) == current_title));
        if let Some(k) = current {
            self.current = k;
            if !hovered {
                let target = k as f32 * NAV_ITEM_H + NAV_ITEM_H / 2.0 - h / 2.0;
                self.smooth.target = target;
            }
        }
        self.smooth.target = self.smooth.target.clamp(0.0, self.max_scroll());
        self.smooth.tick(0.6, ticks);
        self.scroll = self.smooth.value.round();
        self.hovered_row = if hovered { self.row_at(mouse) } else { None };
        let bg = if self.in_world {
            "jade:inworld_navbar_background"
        } else {
            "jade:navbar_background"
        };
        draw.sprite_whole(bg, self.rect, None);
        let scroll = self.scroll;
        let cur = self.current;
        let _ = draw.with_scissor(self.rect, &mut |draw| {
            SHARED.with_borrow_mut(|s| {
                let n = s.nav.len();
                for (k, (_, text, tw)) in s.nav.iter_mut().enumerate() {
                    let top = y + HEADER - scroll + k as f32 * NAV_ITEM_H;
                    if top + NAV_ITEM_H < y || top > y + h {
                        continue;
                    }
                    if *tw < 0.0 {
                        *tw = host.text_width(text) as f32;
                    }
                    let mid = top + 2.0 + ((NAV_ITEM_H - 4.0) / 2.0).floor();
                    text_at(draw, text, [x + 2.0 + 10.0, mid - 4.0], WHITE);
                }
                if n > 0 {
                    let top = y + 4.0 - scroll + cur as f32 * NAV_ITEM_H;
                    draw.fill([x + 2.0, top, 2.0, NAV_ITEM_H - 4.0], WHITE);
                }
            });
        });
        if let Some((track, thumb)) = self.bar() {
            draw.gui_nine_slice("widget/scroller_background", track, WHITE);
            draw.gui_nine_slice("widget/scroller", thumb, WHITE);
        }
    }

    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if button != 0 {
            return false;
        }
        if let Some((track, _)) = self.bar()
            && mouse[0] >= track[0]
            && mouse[0] < track[0] + track[2]
        {
            self.bar_drag = true;
            return true;
        }
        let Some(k) = self.row_at(mouse) else { return false };
        // OptionsNav.Entry.onPress.
        click_sound(&*host);
        shared(|s| {
            if let Some((i, _, _)) = s.nav.get(k) {
                s.show_title = Some(*i);
            }
        });
        true
    }

    fn mouse_dragged(
        &mut self,
        _host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        delta: [f32; 2],
        _modifiers: u32,
    ) -> bool {
        if self.bar_drag {
            if let Some((track, thumb)) = self.bar() {
                let room = (track[3] - thumb[3]).max(1.0);
                let k = (self.max_scroll() / room).max(1.0);
                self.smooth.start((self.scroll + delta[1] * k).clamp(0.0, self.max_scroll()));
            }
            return true;
        }
        if button == 0 && self.row_at(mouse).is_some() {
            self.smooth.start((self.scroll - delta[1]).clamp(0.0, self.max_scroll()));
            return true;
        }
        false
    }

    fn mouse_released(&mut self, _h: &mut dyn ClientHost, _m: [f32; 2], _b: i32, _mods: u32) -> bool {
        std::mem::take(&mut self.bar_drag)
    }

    fn mouse_scrolled(&mut self, _host: &mut dyn ClientHost, _mouse: [f32; 2], scroll: [f64; 2], modifiers: u32) -> bool {
        let rate = NAV_ITEM_H * if modifiers & 2 != 0 { 9.0 } else { 3.0 };
        self.smooth.target = (self.smooth.target - scroll[1] as f32 * rate).clamp(0.0, self.max_scroll());
        true
    }

    fn should_take_focus_after_interaction(&self) -> bool {
        false
    }

    fn tooltip(&self) -> Option<WidgetTooltip> {
        // OptionsNav.Entry.refreshTooltip: a title too long for the column.
        let k = self.hovered_row?;
        shared(|s| {
            let (_, text, w) = s.nav.get(k)?;
            (10.0 + *w > NAV_W).then(|| WidgetTooltip::new(text.clone()))
        })
    }

    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        let k = self.hovered_row?;
        shared(|s| {
            s.nav.get(k).map(|(_, text, _)| WidgetNarration::Text {
                message: text.clone(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(look: Look, words: &str) -> Entry {
        let mut e = Entry::new(look, Text::literal(words));
        e.words = vec![words.to_lowercase()];
        e
    }

    fn list(card: bool) -> OptionsList {
        let mut entries = vec![
            entry(Look::Title, "General"),
            entry(Look::Value, "Show Blocks"),
            entry(Look::Value, "Show Fluids"),
            entry(Look::Value, "Show Entities"),
            entry(Look::Title, "Overlay"),
            entry(Look::Value, "Overlay Theme"),
        ];
        for (child, parent) in [(1, 0), (2, 1), (3, 0), (5, 4)] {
            entries[child].parent = Some(parent);
            entries[parent].children.push(child);
        }
        if card {
            entries[2].secondary = true;
        }
        OptionsList {
            rect: [120.0, 0.0, 600.0, 400.0],
            screen: [720.0, 432.0],
            card,
            entries,
            no_results: Entry::new(Look::Title, Text::literal("No results")),
            shown: Vec::new(),
            smooth: Chase::default(),
            scroll: 0.0,
            last_ms: None,
            content_h: 0.0,
            hovered: None,
            hot: None,
            focus: None,
            drag: None,
            bar_drag: false,
            popup: Popup::default(),
            search_gen: 0,
            in_world: true,
        }
    }

    #[test]
    fn no_search_keeps_every_row() {
        let mut l = list(false);
        l.update_search("  ");
        assert_eq!(l.shown, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_match_keeps_its_parents_and_its_children() {
        let mut l = list(false);
        l.update_search("fluids");
        assert_eq!(l.shown, vec![0, 1, 2]);
        l.update_search("blocks");
        assert_eq!(l.shown, vec![0, 1, 2]);
        l.update_search("overlay");
        assert_eq!(l.shown, vec![4, 5]);
        l.update_search("nothing here");
        assert_eq!(l.shown, vec![NO_RESULTS]);
    }

    #[test]
    fn every_word_must_match() {
        let mut l = list(false);
        l.update_search("show entities");
        assert_eq!(l.shown, vec![0, 3]);
    }

    #[test]
    fn cards_find_a_primary_by_its_secondary_and_open_it() {
        let mut l = list(true);
        l.update_search("fluids");
        assert_eq!(l.shown, vec![0, 1, 2]);
        assert_eq!(l.popup.expanded, Some(1));
    }

    #[test]
    fn rows_are_26_apart_under_two_pixels() {
        let mut l = list(false);
        l.update_search("");
        l.layout();
        assert_eq!(l.entries[0].rect[1], 2.0);
        assert_eq!(l.entries[1].rect[1], 28.0);
        assert_eq!(l.row_width(), 300.0);
        assert_eq!(l.row_left(), 270.0);
    }

    #[test]
    fn cards_fill_rows_of_three() {
        let mut l = list(true);
        l.update_search("");
        l.layout();
        assert_eq!(l.cards_per_row(), 3.0);
        // The title, then the cards of its section in one row.
        assert_eq!(l.entries[1].rect[1], l.entries[3].rect[1]);
        assert!(l.entries[1].rect[0] < l.entries[3].rect[0]);
        assert_eq!(l.entries[2].rect[1], -100_000.0);
    }

    #[test]
    fn decimal_format_keeps_two_places() {
        assert_eq!(crate::config_widgets::dec2(0.7), "0.7");
        assert_eq!(crate::config_widgets::dec2(12.0), "12");
        assert_eq!(crate::config_widgets::dec2(0.125), "0.13");
    }
}
