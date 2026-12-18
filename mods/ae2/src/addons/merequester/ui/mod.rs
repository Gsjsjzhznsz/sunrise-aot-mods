#[cfg(test)]
#[path = "../../../mp_tests/merequester.rs"]
mod mp_tests;
pub(crate) mod terminal;

use crate::addons::merequester::block::{self, REQUESTER_MENU};
use crate::addons::merequester::logic::{RequestSlot, RequestStatus, RequesterState};
use crate::api::menu::{PROTOCOL, draw_key, fit_text, key_name, rate_ok, register_screen_input, translate};
use crate::api::storage::{key_from_string, key_of_stack, key_to_string};
use crate::api::{AeKey, Pos};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const NET_UI: &str = "merequester:ui";
const CLIENT_ONLY: i32 = -1;

const SCREEN_W: f32 = 195.0;
const SCREEN_H: f32 = 212.0;
const INV_X: f32 = 8.0;
const INV_Y: f32 = 130.0;
const LIST_BOX_RECT: [f32; 4] = [8.0, 18.0, 160.0, 96.0];
const VISIBLE_ROWS: usize = 5;
const ROW_START_Y: f32 = 19.0;
const ROW_HEIGHT: f32 = 19.0;

pub(crate) const TOGGLE_RECT: [f32; 4] = [10.0, 3.0, 12.0, 12.0];
pub(crate) const SLOT_RECT: [f32; 4] = [25.0, 1.0, 16.0, 16.0];
pub(crate) const AMOUNT_RECT: [f32; 4] = [45.0, 2.0, 44.0, 14.0];
pub(crate) const BATCH_RECT: [f32; 4] = [92.0, 2.0, 36.0, 14.0];
pub(crate) const SUBMIT_RECT: [f32; 4] = [131.0, 2.0, 14.0, 14.0];
pub(crate) const STATUS_RECT: [f32; 4] = [148.0, 2.0, 14.0, 14.0];
const LOCK_RECT: [f32; 4] = [8.0, 0.0, 138.0, ROW_HEIGHT];
const SCROLL_RECT: [f32; 4] = [175.0, 18.0, 12.0, 96.0];
pub(crate) const MAX_INPUT_DIGITS: usize = 12;

pub(crate) const TEXT_COLOR: u32 = 0xFF40_4040;
pub(crate) const TEXT_WHITE: u32 = 0xFFFF_FFFF;
pub(crate) const TEXT_MUTED: u32 = 0xFFA0_A0A0;

// Minecraft's ServerboundContainerButtonClickPacket encodes buttonId as a signed byte (i8),
// so menu_button ids MUST stay in 0..=127. We use 0..=63 for SetKey (which needs event.carried)
// and 64..=127 for ClearKey; Toggle and Submit travel over the NET_UI custom payload.
const BTN_SLOT_LIMIT: usize = 64;
const BTN_KEY_SET_BASE: i32 = 0;
const BTN_KEY_CLEAR_BASE: i32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonAction {
    SetKey(usize),
    ClearKey(usize),
}

pub(crate) fn encode_button(action: ButtonAction) -> Option<i32> {
    match action {
        ButtonAction::SetKey(s) if s < BTN_SLOT_LIMIT => Some(BTN_KEY_SET_BASE + s as i32),
        ButtonAction::ClearKey(s) if s < BTN_SLOT_LIMIT => Some(BTN_KEY_CLEAR_BASE + s as i32),
        _ => None,
    }
}

pub(crate) fn decode_button(id: i32) -> Option<ButtonAction> {
    if !(0..128).contains(&id) {
        return None;
    }
    if id < BTN_KEY_CLEAR_BASE {
        Some(ButtonAction::SetKey(id as usize))
    } else {
        Some(ButtonAction::ClearKey((id - BTN_KEY_CLEAR_BASE) as usize))
    }
}

pub(crate) fn can_edit_slot(state: &RequesterState, index: usize) -> bool {
    state.slots.get(index).is_some_and(|slot| !slot.status.locks_request())
}

pub(crate) fn encode_toggle(slot: usize) -> String {
    format!("toggle {slot}")
}

pub(crate) fn decode_toggle(msg: &str) -> Option<usize> {
    let mut parts = msg.split_whitespace();
    if parts.next()? != "toggle" {
        return None;
    }
    let slot = parts.next()?.parse::<usize>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(slot)
}

pub(crate) fn encode_submit(slot: usize, amount: i64, batch: i64) -> String {
    format!("submit {slot} {amount} {batch}")
}

pub(crate) fn decode_submit(msg: &str) -> Option<(usize, i64, i64)> {
    let mut parts = msg.split_whitespace();
    if parts.next()? != "submit" {
        return None;
    }
    let slot = parts.next()?.parse::<usize>().ok()?;
    let amount = parts.next()?.parse::<i64>().ok()?;
    let batch = parts.next()?.parse::<i64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((slot, amount, batch))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyncSlot {
    pub enabled: bool,
    pub key: Option<AeKey>,
    pub amount: i64,
    pub batch: i64,
    pub status: RequestStatus,
}

pub(crate) fn encode_slot_line(slot: &RequestSlot) -> String {
    let enabled = u8::from(slot.enabled);
    let status = slot.status.to_client() as u8;
    let key_str = slot.key.as_ref().map(key_to_string).unwrap_or_default();
    format!("{enabled}|{}|{}|{status}|{key_str}", slot.amount, slot.batch)
}

pub(crate) fn decode_slot_line(line: &str) -> Option<SyncSlot> {
    let mut parts = line.splitn(5, '|');
    let enabled = parts.next()? != "0";
    let amount = parts.next()?.parse::<i64>().ok()?;
    let batch = parts.next()?.parse::<i64>().ok()?;
    let status = RequestStatus::from_u8(parts.next()?.parse::<u8>().ok()?);
    let key_raw = parts.next().unwrap_or("");
    let key = if key_raw.is_empty() { None } else { key_from_string(key_raw) };
    Some(SyncSlot { enabled, key, amount, batch, status })
}

fn encode_sync(state: &RequesterState) -> String {
    state.slots.iter().map(encode_slot_line).collect::<Vec<_>>().join("\n")
}

fn decode_sync(data: &str) -> Vec<SyncSlot> {
    data.lines().filter_map(decode_slot_line).collect()
}

#[derive(Clone)]
struct Session {
    dimension: String,
    pos: Pos,
    window: Option<i32>,
    /// The requester window this open replaces: its removal is not this session's.
    prev_window: Option<i32>,
}

static SESSIONS: Mutex<Option<HashMap<u128, Session>>> = Mutex::new(None);

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, Session>) -> R) -> R {
    let mut g = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn send_to_player(host: &mut dyn ServerHost, player: u128, bytes: &[u8]) {
    if let Some(target) = host.player(player) {
        let _ = target.send_payload(host, &PayloadId(NET_UI.to_owned()), PayloadBytes(bytes.to_vec()));
    }
}

fn sync_player(host: &mut dyn ServerHost, player: u128, dimension: &str, pos: Pos) {
    if let Some(state) = block::snapshot(dimension, pos) {
        let payload = encode_sync(&state);
        send_to_player(host, player, payload.as_bytes());
    }
}

pub(crate) fn sync_viewers(host: &mut dyn ServerHost, dimension: &str, pos: Pos) {
    let Some(state) = block::snapshot(dimension, pos) else {
        return;
    };
    let payload = encode_sync(&state);
    let viewers: Vec<u128> = with_sessions(|s| {
        s.iter()
            .filter(|(_, sess)| sess.dimension == dimension && sess.pos == pos)
            .map(|(&player, _)| player)
            .collect()
    });
    for player in viewers {
        send_to_player(host, player, payload.as_bytes());
    }
    terminal::mark_dirty(dimension);
}

pub(crate) fn forget_all() {
    *SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    terminal::forget_all();
}

// Second guard: the engine already closes a leaving player's menu before logout.
pub(crate) fn player_logout(player: u128) {
    with_sessions(|s| s.remove(&player));
    terminal::player_logout(player);
}

pub(crate) fn client_forget() {
    *CLIENT_UI.lock().unwrap_or_else(|e| e.into_inner()) = None;
    terminal::client_forget();
}

/// Whether closing `closed` ends a menu session: not when it is the window that session's open replaced.
fn removes_session(window: Option<i32>, prev_window: Option<i32>, closed: i32) -> bool {
    match window {
        Some(window) => window == closed,
        None => prev_window.is_none(),
    }
}

fn close_window(player: u128, window: i32) {
    with_sessions(|s| {
        if s.get(&player).is_some_and(|sess| removes_session(sess.window, sess.prev_window, window)) {
            s.remove(&player);
        }
    });
}

/// AE2's menus close beyond 8 blocks of the block's centre.
fn in_reach(eye: [f64; 3], pos: Pos) -> bool {
    (0..3).map(|i| (eye[i] - f64::from(pos[i]) - 0.5).powi(2)).sum::<f64>() <= 64.0
}

fn accepts_payload(player: u128, data: &[u8]) -> bool {
    data.len() <= 64 && rate_ok(player)
}

pub(crate) fn evict_viewers(dimension: &str, pos: Pos) {
    with_sessions(|s| {
        s.retain(|_, sess| !(sess.dimension == dimension && sess.pos == pos));
    });
}

pub(crate) fn apply_slot_key(state: &mut RequesterState, idx: usize, carried_key: Option<AeKey>) {
    if !can_edit_slot(state, idx) {
        return;
    }
    if let Some(key) = carried_key {
        let default_amount = key.key_type().amount_per_unit();
        state.set_slot_key(idx, Some(key), default_amount);
    } else {
        state.reset_slot(idx);
    }
}

pub(crate) fn open_menu(host: &mut dyn ServerHost, player: u128, pos: Pos) -> bool {
    let dimension = host.dimension().to_owned();
    let Some(state) = block::snapshot(&dimension, pos) else {
        return false;
    };
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.as_str() == REQUESTER_MENU)) else {
        return false;
    };
    let mut request = ModMenuOpen::new(key, Text::translate("block.merequester.requester", Vec::new()));
    request.extra = encode_sync(&state).into_bytes();
    request.pos = Some(pos);
    with_sessions(|s| {
        let prev_window = s.get(&player).and_then(|sess| sess.window.or(sess.prev_window));
        s.insert(player, Session { dimension: dimension.clone(), pos, window: None, prev_window });
    });
    let Some(p) = host.player(player) else {
        with_sessions(|s| s.remove(&player));
        return false;
    };
    match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            let window = menu.container_id(&*host).filter(|w| *w >= 0);
            with_sessions(|s| {
                if let Some(sess) = s.get_mut(&player) {
                    sess.window = window;
                }
            });
            sync_player(host, player, &dimension, pos);
            true
        }
        _ => {
            with_sessions(|s| s.remove(&player));
            false
        }
    }
}

fn apply_button(host: &mut dyn ServerHost, player: u128, id: i32, carried: Option<&ItemStack>) {
    let Some(action) = decode_button(id) else {
        return;
    };
    let Some(sess) = with_sessions(|s| s.get(&player).cloned()) else {
        return;
    };
    let carried_key = carried.filter(|s| s.count() > 0).map(|s| key_of_stack(&*host, s));
    let changed = block::mutate_state(&sess.dimension, sess.pos, |state| match action {
        ButtonAction::SetKey(idx) => {
            apply_slot_key(state, idx, carried_key.clone());
        }
        ButtonAction::ClearKey(idx) => {
            if can_edit_slot(state, idx) {
                state.reset_slot(idx);
            }
        }
    });
    if changed {
        sync_viewers(host, &sess.dimension, sess.pos);
    }
}

pub(crate) fn apply_submit(state: &mut RequesterState, slot: usize, amount: i64, batch: i64) {
    if !can_edit_slot(state, slot) {
        return;
    }
    if amount <= 0 {
        state.reset_slot(slot);
    } else {
        state.set_slot_amount(slot, amount);
        state.set_slot_batch(slot, batch);
    }
}

fn handle_client_payload(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if !accepts_payload(player, data) {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Some(sess) = with_sessions(|s| s.get(&player).cloned()) else {
        return;
    };
    let changed = if let Some((slot, amount, batch)) = decode_submit(text) {
        block::mutate_state(&sess.dimension, sess.pos, |state| {
            apply_submit(state, slot, amount, batch);
        })
    } else if let Some(slot) = decode_toggle(text) {
        block::mutate_state(&sess.dimension, sess.pos, |state| {
            if can_edit_slot(state, slot) {
                let next = !state.slots[slot].enabled;
                state.set_slot_enabled(slot, next);
            }
        })
    } else {
        false
    };
    if changed {
        sync_viewers(host, &sess.dimension, sess.pos);
    }
}

struct RequesterMenu;

#[mod_api::sunrise_part]
impl MenuPart for RequesterMenu {
    fn menu_button_valid(&self, _host: &dyn Host, _event: &mut MenuButtonValidEvent<'_>) -> Flow {
        Flow::Cancel
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        let carried = event.carried.clone();
        apply_button(event.subject.host(), player, id, carried.as_ref());
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        close_window(event.uuid, event.window);
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = with_sessions(|s| {
            s.get(&event.player)
                .is_some_and(|sess| in_reach(event.eye, sess.pos) && block::snapshot(&sess.dimension, sess.pos).is_some())
        });
    }
}

struct FromClient;

impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let Ok(host) = cx.server_host() else { return Ok(()) };
        handle_client_payload(host, player.uuid(), &payload.0);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FocusField {
    Amount,
    Batch,
}

fn push_digit(buf: &mut String, ch: char) {
    if buf == "0" {
        buf.clear();
    }
    if buf.len() < MAX_INPUT_DIGITS {
        buf.push(ch);
    }
}

/// The amount and batch a submit sends: each draft if typed, else the slot's value.
fn submit_values(slot: &SyncSlot, amount: Option<String>, batch: Option<String>) -> (i64, i64) {
    let amount = amount.map_or(slot.amount, |s| s.parse().unwrap_or(0)).max(0);
    let batch = batch.map_or(slot.batch, |s| s.parse().unwrap_or(1)).max(1);
    (amount, batch)
}

#[derive(Default)]
struct ClientUi {
    slots: Vec<SyncSlot>,
    scroll: usize,
    focus: Option<(usize, FocusField)>,
    draft_amount: HashMap<usize, String>,
    draft_batch: HashMap<usize, String>,
    pending_submits: Vec<String>,
}

impl ClientUi {
    fn focus_field(&mut self, idx: usize, field: FocusField, clear: bool) {
        let Some(slot) = self.slots.get(idx) else {
            return;
        };
        if slot.status.locks_request() {
            return;
        }
        self.focus = Some((idx, field));
        match field {
            FocusField::Amount => {
                if clear {
                    self.draft_amount.insert(idx, String::new());
                } else {
                    self.draft_amount.entry(idx).or_insert_with(|| slot.amount.to_string());
                }
            }
            FocusField::Batch => {
                if clear {
                    self.draft_batch.insert(idx, String::new());
                } else {
                    self.draft_batch.entry(idx).or_insert_with(|| slot.batch.to_string());
                }
            }
        }
    }

    fn type_char(&mut self, ch: char) -> bool {
        let Some((idx, field)) = self.focus else {
            return false;
        };
        if !ch.is_ascii_digit() {
            return true;
        }
        let buf = match field {
            FocusField::Amount => self.draft_amount.entry(idx).or_default(),
            FocusField::Batch => self.draft_batch.entry(idx).or_default(),
        };
        push_digit(buf, ch);
        true
    }

    fn take_submit_payload(&mut self, idx: usize) -> Option<String> {
        let slot = self.slots.get(idx)?;
        if slot.status.locks_request() {
            return None;
        }
        let (amount, batch) = submit_values(slot, self.draft_amount.remove(&idx), self.draft_batch.remove(&idx));
        if self.focus.is_some_and(|(f_idx, _)| f_idx == idx) {
            self.focus = None;
        }
        Some(encode_submit(idx, amount, batch))
    }

    fn handle_key(&mut self, key: &str) -> (bool, Option<String>) {
        let Some((idx, field)) = self.focus else {
            return (false, None);
        };
        match key {
            "key.keyboard.escape" => {
                self.focus = None;
                (false, None)
            }
            "key.keyboard.backspace" | "key.keyboard.delete" | "backspace" | "Backspace" | "delete" | "Delete" => {
                let buf = match field {
                    FocusField::Amount => self.draft_amount.entry(idx).or_default(),
                    FocusField::Batch => self.draft_batch.entry(idx).or_default(),
                };
                buf.pop();
                (true, None)
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                let payload = self.take_submit_payload(idx);
                (true, payload)
            }
            "key.keyboard.tab" => {
                let next = match field {
                    FocusField::Amount => FocusField::Batch,
                    FocusField::Batch => FocusField::Amount,
                };
                self.focus_field(idx, next, false);
                (true, None)
            }
            _ => (true, None),
        }
    }
}

fn on_screen_key(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    let (consumed, payload) = with_client(|ui| ui.handle_key(key));
    if let Some(msg) = payload {
        let _ = host.send_payload_to_server(&PayloadId(NET_UI.to_owned()), PayloadBytes(msg.into_bytes()));
    }
    consumed
}

fn on_screen_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    with_client(|ui| ui.type_char(ch))
}

fn on_screen_tick(host: &mut dyn ClientHost) {
    let pending = with_client(|ui| std::mem::take(&mut ui.pending_submits));
    for msg in pending {
        let _ = host.send_payload_to_server(&PayloadId(NET_UI.to_owned()), PayloadBytes(msg.into_bytes()));
    }
}

static CLIENT_UI: Mutex<Option<ClientUi>> = Mutex::new(None);

fn with_client<R>(f: impl FnOnce(&mut ClientUi) -> R) -> R {
    let mut g = CLIENT_UI.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(ClientUi::default))
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Ok(text) = std::str::from_utf8(&payload.0) {
            let slots = decode_sync(text);
            with_client(|ui| {
                let max_scroll = slots.len().saturating_sub(VISIBLE_ROWS);
                ui.slots = slots;
                ui.scroll = ui.scroll.min(max_scroll);
                ui.draft_amount.retain(|&idx, _| idx < ui.slots.len());
                ui.draft_batch.retain(|&idx, _| idx < ui.slots.len());
                if let Some((f_idx, _)) = ui.focus {
                    if ui.slots.get(f_idx).is_none_or(|s| s.status.locks_request()) {
                        ui.focus = None;
                    }
                }
            });
        }
        Ok(())
    }
}

fn inside(at: [f32; 2], rect: [f32; 4]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

/// `at` relative to the top left of visible list row `row`.
fn in_row(at: [f32; 2], row: usize) -> [f32; 2] {
    [at[0], at[1] - ROW_START_Y - row as f32 * ROW_HEIGHT]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowTarget {
    Toggle,
    Key,
    Amount,
    Batch,
    Submit,
    Status,
}

fn row_target(at: [f32; 2]) -> Option<RowTarget> {
    [
        (TOGGLE_RECT, RowTarget::Toggle),
        (SLOT_RECT, RowTarget::Key),
        (AMOUNT_RECT, RowTarget::Amount),
        (BATCH_RECT, RowTarget::Batch),
        (SUBMIT_RECT, RowTarget::Submit),
        (STATUS_RECT, RowTarget::Status),
    ]
    .into_iter()
    .find_map(|(rect, target)| inside(at, rect).then_some(target))
}

pub(crate) fn status_color(status: RequestStatus) -> u32 {
    match status.to_client() {
        RequestStatus::Idle => 0xFF4CAF50,
        RequestStatus::Missing => 0xFFE53935,
        RequestStatus::Link => 0xFF1E88E5,
        RequestStatus::Export => 0xFFFFB300,
        RequestStatus::Request | RequestStatus::Plan => 0xFF4CAF50,
    }
}

pub(crate) fn status_keys(status: RequestStatus) -> (&'static str, &'static str, &'static str, &'static str) {
    match status.to_client() {
        RequestStatus::Idle | RequestStatus::Request | RequestStatus::Plan => (
            "tooltip.merequester.idle",
            "Idle",
            "tooltip.merequester.idle_desc",
            "The requester is idle.",
        ),
        RequestStatus::Missing => (
            "tooltip.merequester.missing",
            "Missing Ingredients",
            "tooltip.merequester.missing_desc",
            "Missing ingredients to craft.",
        ),
        RequestStatus::Link => (
            "tooltip.merequester.link",
            "Crafting",
            "tooltip.merequester.link_desc",
            "Crafting job in progress.",
        ),
        RequestStatus::Export => (
            "tooltip.merequester.export",
            "Exporting",
            "tooltip.merequester.export_desc",
            "Exporting crafted items.",
        ),
    }
}

/// One request row with its top left at `o`; `amount` and `batch` are the typed drafts.
fn draw_request_row(
    host: &dyn ClientHost,
    d: &mut dyn DrawContext,
    o: [f32; 2],
    slot: &SyncSlot,
    focus: Option<FocusField>,
    amount: Option<&str>,
    batch: Option<&str>,
) {
    let locked = slot.status.locks_request();
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];

    let tog_v = if slot.enabled { 12.0 } else { 0.0 };
    d.sprite("merequester:gui/state_box", [0.0, tog_v, 12.0, 12.0], place(TOGGLE_RECT), None);

    let [kx, ky, ..] = place(SLOT_RECT);
    d.fill([kx - 1.0, ky - 1.0, 18.0, 18.0], 0xFF37_3737);
    d.fill([kx, ky, 16.0, 16.0], 0xFF8B_8B8B);
    if let Some(ref key) = slot.key {
        draw_key(host, d, key, [kx, ky], None);
    }

    let fields = [(AMOUNT_RECT, FocusField::Amount, amount, slot.amount), (BATCH_RECT, FocusField::Batch, batch, slot.batch)];
    for (rect, field, draft, value) in fields {
        let [x, y, w, h] = place(rect);
        let focused = focus == Some(field);
        d.fill([x, y, w, h], if focused { 0xFF28_2828 } else { 0xFF10_1010 });
        let raw = draft.map_or_else(|| value.to_string(), str::to_owned);
        let shown = if focused { format!("{raw}|") } else { raw };
        let text = fit_text(d, &shown, w - 4.0);
        d.text(&text, [x + 2.0, y + 3.0], if locked { TEXT_MUTED } else { TEXT_WHITE }, false);
    }

    d.sprite("merequester:gui/submit_button", [0.0, 0.0, 14.0, 14.0], place(SUBMIT_RECT), None);

    let [x, y, w, h] = place(STATUS_RECT);
    d.fill([x, y, w, h], 0xFF20_2020);
    d.fill([x + 2.0, y + 2.0, w - 4.0, h - 4.0], status_color(slot.status));

    if locked {
        d.fill(place(LOCK_RECT), 0x5500_0000);
    }
}

/// The tooltip of a request row at `at` (row-local); false when nothing there has one.
fn request_row_tooltip(host: &dyn ClientHost, at: [f32; 2], slot: &SyncSlot, out: &mut Vec<String>) -> bool {
    let target = row_target(at);
    if target == Some(RowTarget::Status) {
        let (tk, tf, dk, df) = status_keys(slot.status);
        out.push(translate(host, tk, tf));
        out.push(translate(host, dk, df));
        return true;
    }
    if slot.status.locks_request() && inside(at, LOCK_RECT) {
        out.push(translate(host, "tooltip.merequester.locked", "Request is locked while active"));
        return true;
    }
    match target {
        Some(RowTarget::Toggle) => out.push(translate(host, "tooltip.merequester.toggle", "Toggle Request")),
        Some(RowTarget::Key) => out.extend(slot.key.as_ref().map(|key| key_name(host, key))),
        Some(RowTarget::Amount) => out.push(translate(host, "tooltip.merequester.amount", "Amount to keep in stock")),
        Some(RowTarget::Batch) => out.push(translate(host, "tooltip.merequester.batch", "Batch size per craft")),
        Some(RowTarget::Submit) => out.push(translate(host, "tooltip.merequester.submit", "Submit changes")),
        Some(RowTarget::Status) | None => return false,
    }
    true
}

fn draw_screen(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    d.sprite("merequester:gui/requester", [0.0, 0.0, SCREEN_W, SCREEN_H], [o[0], o[1], SCREEN_W, SCREEN_H], None);
    d.fill([o[0] + LIST_BOX_RECT[0], o[1] + LIST_BOX_RECT[1], LIST_BOX_RECT[2], LIST_BOX_RECT[3]], 0xFFE0_E0E0);
    let title = translate(host, "block.merequester.requester", "ME Requester");
    d.text(&title, [o[0] + 8.0, o[1] + 6.0], TEXT_COLOR, false);
    let inv_title = translate(host, "container.inventory", "Inventory");
    d.text(&inv_title, [o[0] + 8.0, o[1] + INV_Y - 12.0], TEXT_COLOR, false);

    let (slots, scroll, focus, draft_amount, draft_batch) = with_client(|ui| {
        (ui.slots.clone(), ui.scroll, ui.focus, ui.draft_amount.clone(), ui.draft_batch.clone())
    });

    for row in 0..VISIBLE_ROWS {
        let idx = scroll + row;
        let Some(slot) = slots.get(idx) else {
            break;
        };
        draw_request_row(
            host,
            d,
            [o[0], o[1] + ROW_START_Y + row as f32 * ROW_HEIGHT],
            slot,
            focus.filter(|(f_idx, _)| *f_idx == idx).map(|(_, field)| field),
            draft_amount.get(&idx).map(String::as_str),
            draft_batch.get(&idx).map(String::as_str),
        );
    }

    if slots.len() > VISIBLE_ROWS {
        let max_scroll = slots.len() - VISIBLE_ROWS;
        d.fill([o[0] + SCROLL_RECT[0], o[1] + SCROLL_RECT[1], SCROLL_RECT[2], SCROLL_RECT[3]], 0xFF37_3737);
        let thumb_h = (SCROLL_RECT[3] * (VISIBLE_ROWS as f32 / slots.len() as f32)).max(12.0);
        let travel = SCROLL_RECT[3] - thumb_h;
        let thumb_y = SCROLL_RECT[1] + travel * (scroll as f32 / max_scroll as f32);
        d.fill([o[0] + SCROLL_RECT[0] + 1.0, o[1] + thumb_y, SCROLL_RECT[2] - 2.0, thumb_h], 0xFFC6_C6C6);
    }
}

fn click_screen(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<i32> {
    let (slots, scroll) = with_client(|ui| (ui.slots.clone(), ui.scroll));

    if slots.len() > VISIBLE_ROWS && inside(at, SCROLL_RECT) {
        let max_scroll = slots.len() - VISIBLE_ROWS;
        let rel = ((at[1] - SCROLL_RECT[1]) / SCROLL_RECT[3]).clamp(0.0, 1.0);
        let next = (rel * max_scroll as f32).round() as usize;
        with_client(|ui| ui.scroll = next.min(max_scroll));
        return Some(CLIENT_ONLY);
    }

    for row in 0..VISIBLE_ROWS {
        let idx = scroll + row;
        let Some(slot) = slots.get(idx) else {
            break;
        };
        let Some(target) = row_target(in_row(at, row)).filter(|t| *t != RowTarget::Status) else {
            continue;
        };
        if slot.status.locks_request() {
            return Some(CLIENT_ONLY);
        }
        match target {
            RowTarget::Toggle => with_client(|ui| ui.pending_submits.push(encode_toggle(idx))),
            RowTarget::Key => {
                return encode_button(if right { ButtonAction::ClearKey(idx) } else { ButtonAction::SetKey(idx) });
            }
            RowTarget::Amount => with_client(|ui| ui.focus_field(idx, FocusField::Amount, right)),
            RowTarget::Batch => with_client(|ui| ui.focus_field(idx, FocusField::Batch, right)),
            RowTarget::Submit => with_client(|ui| {
                if let Some(msg) = ui.take_submit_payload(idx) {
                    ui.pending_submits.push(msg);
                }
            }),
            RowTarget::Status => {}
        }
        return Some(CLIENT_ONLY);
    }

    with_client(|ui| ui.focus = None);
    None
}

fn tooltip_lines(host: &dyn ClientHost, at: [f32; 2], out: &mut Vec<String>) {
    let (slots, scroll) = with_client(|ui| (ui.slots.clone(), ui.scroll));
    for row in 0..VISIBLE_ROWS {
        let idx = scroll + row;
        let Some(slot) = slots.get(idx) else {
            break;
        };
        if request_row_tooltip(host, in_row(at, row), slot, out) {
            return;
        }
    }
}

fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != REQUESTER_MENU {
        return None;
    }
    let initial = std::str::from_utf8(open.extra).ok().map(decode_sync).unwrap_or_else(|| {
        let count = block::config().requests;
        (0..count)
            .map(|_| SyncSlot { enabled: true, key: None, amount: 0, batch: 1, status: RequestStatus::Idle })
            .collect()
    });
    with_client(|ui| {
        *ui = ClientUi { slots: initial, ..ClientUi::default() };
    });
    let layout = MenuScreenLayout {
        width: SCREEN_W,
        height: SCREEN_H,
        slots: Vec::new(),
        inventory_x: INV_X,
        inventory_y: INV_Y,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(
        MenuScreen::new(layout)
            .with_draw(|host, frame, d| draw_screen(host, d, frame.origin))
            .with_click(|host, frame, right| click_screen(host, frame.at, right))
            .with_tooltip(|host, frame, _slot, lines| {
                if !lines.is_empty() {
                    return;
                }
                let mut own = Vec::new();
                tooltip_lines(host, frame.at, &mut own);
                lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
            }),
    )
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    r.menu_part(REQUESTER_MENU, RequesterMenu);
    let _ = r.register_menu_screen(REQUESTER_MENU, Arc::new(menu_screen));
    register_screen_input(REQUESTER_MENU, on_screen_key, on_screen_char, Some(on_screen_tick));
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_bidirectional(PayloadId(NET_UI.into()), Arc::new(FromClient), Some(Arc::new(FromServer)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::merequester::logic::RequestSlot;

    /// Held by every test that touches the global session tables, since `forget_all` empties them.
    pub(super) static SESSION_TABLES: Mutex<()> = Mutex::new(());

    #[test]
    fn logout_ends_only_that_players_requester_session() {
        let _tables = SESSION_TABLES.lock().unwrap_or_else(|e| e.into_inner());
        let (p1, p2) = (0x5605, 0x5606);
        let open = |player| {
            let session = Session { dimension: "minecraft:overworld".into(), pos: [0, 0, 0], window: Some(1), prev_window: None };
            with_sessions(|s| s.insert(player, session));
        };
        let holds = |player| with_sessions(|s| s.contains_key(&player));
        open(p1);
        open(p2);

        close_window(p1, 1);
        assert!(!holds(p1));
        assert!(holds(p2));

        open(p1);
        crate::addons::merequester::player_logout(p1);
        assert!(!holds(p1));
        assert!(holds(p2));
        crate::addons::merequester::player_logout(p2);
        assert!(!holds(p2));
    }

    #[test]
    fn submit_zero_amount_resets_slot_without_overwriting_batch() {
        let mut state = RequesterState::new(1);
        let key = AeKey::item("minecraft:oak_planks", "", 0, 0);
        state.set_slot_key(0, Some(key), 1);
        state.set_slot_amount(0, 16);
        state.set_slot_batch(0, 4);
        apply_submit(&mut state, 0, 0, 8);
        assert_eq!(state.slots[0].key, None);
        assert_eq!(state.slots[0].amount, 0);
        assert_eq!(state.slots[0].batch, 1);
    }

    #[test]
    fn reach_is_eight_blocks_from_the_centre() {
        assert!(in_reach([8.5, 0.5, 0.5], [0, 0, 0]));
        assert!(!in_reach([8.6, 0.5, 0.5], [0, 0, 0]));
        assert!(!in_reach([20.0, 0.5, 0.5], [0, 0, 0]));
    }

    #[test]
    fn payloads_are_size_capped_and_rate_limited() {
        let player = 0x5603;
        assert!(!accepts_payload(player, &[b'x'; 65]));
        let accepted = (0..200).filter(|_| accepts_payload(player, b"toggle 0")).count();
        assert!((1..200).contains(&accepted), "{accepted}");
    }

    #[test]
    fn replaced_window_keeps_the_new_session_and_stop_forgets() {
        let _tables = SESSION_TABLES.lock().unwrap_or_else(|e| e.into_inner());
        let session = |window, prev_window| Session { dimension: "minecraft:overworld".into(), pos: [0, 0, 0], window, prev_window };
        assert!(!removes_session(None, Some(3), 3));
        assert!(removes_session(None, None, 3));
        assert!(removes_session(Some(4), Some(3), 4));
        assert!(!removes_session(Some(4), Some(3), 3));
        with_sessions(|s| s.insert(0x5604, session(Some(1), None)));
        with_client(|ui| ui.scroll = 2);
        forget_all();
        client_forget();
        assert!(with_sessions(|s| s.is_empty()));
        assert_eq!(with_client(|ui| ui.scroll), 0);
    }

    #[test]
    fn button_encoding_round_trip() {
        let cases = [
            ButtonAction::SetKey(0),
            ButtonAction::SetKey(4),
            ButtonAction::SetKey(63),
            ButtonAction::ClearKey(0),
            ButtonAction::ClearKey(12),
            ButtonAction::ClearKey(63),
        ];
        for action in cases {
            let encoded = encode_button(action).expect("valid action");
            assert!((0..=127).contains(&encoded), "button id must fit in signed i8: {encoded}");
            assert_eq!(decode_button(encoded), Some(action));
        }
        assert_eq!(encode_button(ButtonAction::SetKey(64)), None);
        assert_eq!(encode_button(ButtonAction::ClearKey(64)), None);
        assert_eq!(decode_button(-1), None);
        assert_eq!(decode_button(128), None);
        assert_eq!(decode_toggle(&encode_toggle(7)), Some(7));
        assert_eq!(decode_toggle("toggle bad"), None);
    }

    #[test]
    fn submit_encoding_round_trip() {
        let msg = encode_submit(2, 64, 16);
        assert_eq!(decode_submit(&msg), Some((2, 64, 16)));
        assert_eq!(decode_submit("invalid 1 2 3"), None);
        assert_eq!(decode_submit("submit 1 2"), None);
        assert_eq!(decode_submit("submit 1 2 3 extra"), None);
    }

    #[test]
    fn lock_guard_and_row_bounds() {
        let mut state = RequesterState::new(3);
        state.slots[0].status = RequestStatus::Idle;
        state.slots[1].status = RequestStatus::Link;
        state.slots[2].status = RequestStatus::Export;
        assert!(can_edit_slot(&state, 0));
        assert!(!can_edit_slot(&state, 1));
        assert!(!can_edit_slot(&state, 2));
        assert!(!can_edit_slot(&state, 3));
    }

    #[test]
    fn sync_encoding_round_trip() {
        let mut state = RequesterState::new(2);
        state.slots[0] = RequestSlot {
            enabled: true,
            key: Some(AeKey::item("minecraft:oak_planks", "", 0, 0)),
            amount: 16,
            batch: 4,
            status: RequestStatus::Plan,
            link: None,
        };
        state.slots[1] = RequestSlot {
            enabled: false,
            key: None,
            amount: 0,
            batch: 1,
            status: RequestStatus::Missing,
            link: None,
        };
        let encoded = encode_sync(&state);
        let decoded = decode_sync(&encoded);
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].enabled, true);
        assert_eq!(decoded[0].key, Some(AeKey::item("minecraft:oak_planks", "", 0, 0)));
        assert_eq!(decoded[0].amount, 16);
        assert_eq!(decoded[0].batch, 4);
        assert_eq!(decoded[0].status, RequestStatus::Idle);
        assert_eq!(decoded[1].enabled, false);
        assert_eq!(decoded[1].key, None);
        assert_eq!(decoded[1].status, RequestStatus::Missing);
    }

    #[test]
    fn ghost_slot_set_and_clear() {
        let mut state = RequesterState::new(2);
        let planks = AeKey::item("minecraft:oak_planks", "", 0, 0);
        apply_slot_key(&mut state, 0, Some(planks.clone()));
        assert_eq!(state.slots[0].key, Some(planks.clone()));
        assert_eq!(state.slots[0].batch, 1);

        apply_slot_key(&mut state, 0, None);
        assert_eq!(state.slots[0].key, None);

        state.slots[1].status = RequestStatus::Link;
        apply_slot_key(&mut state, 1, Some(planks));
        assert_eq!(state.slots[1].key, None);
    }

    #[test]
    fn numeric_typing_and_submit_payload() {
        let mut ui = ClientUi {
            slots: vec![SyncSlot {
                enabled: true,
                key: Some(AeKey::item("minecraft:oak_planks", "", 0, 0)),
                amount: 0,
                batch: 1,
                status: RequestStatus::Idle,
            }],
            ..ClientUi::default()
        };

        ui.focus_field(0, FocusField::Amount, false);
        assert!(ui.type_char('1'));
        assert!(ui.type_char('6'));
        assert_eq!(ui.draft_amount.get(&0).map(String::as_str), Some("16"));

        let (consumed, payload) = ui.handle_key("key.keyboard.tab");
        assert!(consumed);
        assert!(payload.is_none());
        assert_eq!(ui.focus, Some((0, FocusField::Batch)));

        let (consumed, _) = ui.handle_key("key.keyboard.backspace");
        assert!(consumed);
        assert!(ui.type_char('4'));
        assert_eq!(ui.draft_batch.get(&0).map(String::as_str), Some("4"));

        let (consumed, payload) = ui.handle_key("key.keyboard.enter");
        assert!(consumed);
        assert_eq!(payload.as_deref(), Some("submit 0 16 4"));
        assert_eq!(ui.focus, None);
        assert!(ui.draft_amount.is_empty());
        assert!(ui.draft_batch.is_empty());
    }

    // A blockless menu type without `owned_slots` ignores every click, so no item can reach the cursor.
    #[test]
    fn menu_type_takes_inventory_clicks() {
        let menu = include_str!("../../../../data/merequester/sunrise/menu/requester.json");
        assert!(menu.contains("\"owned_slots\": []"));
    }

    #[test]
    fn layout_rows_fit_above_inventory_label() {
        let last_row_bottom = ROW_START_Y + VISIBLE_ROWS as f32 * ROW_HEIGHT;
        let inv_label_y = INV_Y - 12.0;
        assert!(last_row_bottom <= LIST_BOX_RECT[1] + LIST_BOX_RECT[3]);
        assert!(last_row_bottom < inv_label_y);
    }
}
