//! The ME Requester Terminal's menu: server sessions, the `merequester:terminal` wire format and the screen.

use crate::addons::merequester::logic::MAX_REQUEST_LIMIT;
use crate::addons::merequester::terminal::{self, Line, Listed, RemoteEdit, TERMINAL_MENU};
use crate::addons::merequester::ui::{
    CLIENT_ONLY, FocusField, RowTarget, SyncSlot, TEXT_COLOR, TEXT_WHITE, accepts_payload,
    decode_slot_line, draw_request_row, encode_slot_line, in_reach, in_row, inside, push_digit, removes_session,
    request_row_tooltip, row_target, submit_values, sync_viewers,
};
use crate::api::menu::{
    PROTOCOL, fit_text, key_name, register_screen_input, register_screen_scroll, register_server_tick, translate,
};
use crate::api::storage::key_of_stack;
use crate::api::{AeKey, Pos};
use mod_api::*;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

const NET_TERMINAL: &str = "merequester:terminal";
const REFRESH_TICKS: u32 = 10;
const MAX_CHUNKS: usize = 64;
const MAX_CHUNK_BYTES: usize = 28_000;
const MAX_BODY_BYTES: usize = MAX_CHUNK_BYTES - "#mrt 4294967295 63 64\n".len();
const MAX_PAYLOAD_BYTES: usize = 32_768;
const MAX_SEARCH_CHARS: usize = 64;

const SCREEN_W: f32 = 195.0;
const SCREEN_H: f32 = 231.0;
const HEADER_H: f32 = 19.0;
const ROWS: usize = 6;
const ROW_HEIGHT: f32 = 19.0;
const FOOTER_Y: f32 = HEADER_H + ROWS as f32 * ROW_HEIGHT;
const FOOTER_H: f32 = SCREEN_H - FOOTER_Y;
const INV_X: f32 = 8.0;
const INV_Y: f32 = 150.0;
const SEARCH_RECT: [f32; 4] = [104.0, 4.0, 65.0, 12.0];
const SCROLL_RECT: [f32; 4] = [175.0, 18.0, 12.0, 114.0];
const THUMB_H: f32 = 15.0;
const BACKGROUND: &str = "merequester:gui/requester_terminal";

struct TermSession {
    dimension: String,
    node: Pos,
    anchor: Pos,
    window: Option<i32>,
    /// The terminal window this open replaces: its removal is not this session's.
    prev_window: Option<i32>,
    /// The requesters of the last sent view, by index R.
    sent: Vec<Pos>,
    last_hash: u64,
    seq: u32,
    dirty: bool,
    ticks: u32,
}

impl TermSession {
    fn new(dimension: String, node: Pos, anchor: Pos, prev_window: Option<i32>) -> Self {
        Self { dimension, node, anchor, window: None, prev_window, sent: Vec::new(), last_hash: 0, seq: 0, dirty: true, ticks: 0 }
    }

    /// Whether a use of `node` repeats an open the game has not given a window yet.
    fn repeats(&self, dimension: &str, node: Pos) -> bool {
        self.window.is_none() && self.dimension == dimension && self.node == node
    }

    /// Counts a tick; true when the view is due to be rebuilt.
    fn tick(&mut self) -> bool {
        self.ticks = self.ticks.wrapping_add(1);
        self.dirty || self.ticks % REFRESH_TICKS == 0
    }

    /// The sequence number to send a rebuilt view under, or None when the client already has it.
    fn accept_view(&mut self, bodies: &[String], sent: Vec<Pos>) -> Option<u32> {
        let mut hasher = DefaultHasher::new();
        (bodies, &sent).hash(&mut hasher);
        let hash = hasher.finish();
        if !std::mem::take(&mut self.dirty) && hash == self.last_hash {
            return None;
        }
        self.last_hash = hash;
        self.sent = sent;
        self.seq += 1;
        Some(self.seq)
    }
}

static TERM_SESSIONS: Mutex<Option<HashMap<u128, TermSession>>> = Mutex::new(None);

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, TermSession>) -> R) -> R {
    let mut g = TERM_SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

pub(crate) fn mark_dirty(dimension: &str) {
    with_sessions(|s| s.values_mut().filter(|sess| sess.dimension == dimension).for_each(|sess| sess.dirty = true));
}

pub(crate) fn forget_all() {
    *TERM_SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn player_logout(player: u128) {
    with_sessions(|s| s.remove(&player));
}

pub(crate) fn client_forget() {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn requester_block(index: usize, listed: &Listed) -> String {
    let name = listed.name.as_deref().unwrap_or("");
    let mut out = format!("#r {index} {} {} {name}\n", listed.sort, listed.slots.len());
    for slot in &listed.slots {
        out.push_str(&encode_slot_line(slot));
        out.push('\n');
    }
    out
}

/// The view's chunk bodies and the requesters they list; None is the offline terminal.
fn encode_view(list: Option<&[Listed]>) -> (Vec<String>, Vec<Pos>) {
    let Some(list) = list else {
        return (vec!["#off\n".to_owned()], Vec::new());
    };
    let mut bodies = vec![String::new()];
    let mut sent = Vec::new();
    for listed in list {
        let block = requester_block(sent.len(), listed);
        // A requester is never split, so one larger than a chunk cannot be listed.
        if block.len() > MAX_BODY_BYTES {
            continue;
        }
        if bodies.last().is_some_and(|body| body.len() + block.len() > MAX_BODY_BYTES) {
            if bodies.len() == MAX_CHUNKS {
                break;
            }
            bodies.push(String::new());
        }
        if let Some(body) = bodies.last_mut() {
            body.push_str(&block);
        }
        sent.push(listed.pos);
    }
    (bodies, sent)
}

fn encode_chunk(seq: u32, index: usize, count: usize, body: &str) -> String {
    format!("#mrt {seq} {index} {count}\n{body}")
}

fn send_view(host: &mut dyn ServerHost, player: u128) {
    let Some(node) = with_sessions(|s| s.get(&player).map(|sess| sess.node)) else {
        return;
    };
    let (bodies, sent) = encode_view(terminal::list(&*host, node).as_deref());
    let Some(seq) = with_sessions(|s| s.get_mut(&player).and_then(|sess| sess.accept_view(&bodies, sent))) else {
        return;
    };
    let Some(target) = host.player(player) else {
        return;
    };
    let id = PayloadId(NET_TERMINAL.to_owned());
    for (i, body) in bodies.iter().enumerate() {
        let chunk = encode_chunk(seq, i, bodies.len(), body);
        let _ = target.send_payload(host, &id, PayloadBytes(chunk.into_bytes()));
    }
}

fn close_window(player: u128, window: i32) {
    with_sessions(|s| {
        if s.get(&player).is_some_and(|sess| removes_session(sess.window, sess.prev_window, window)) {
            s.remove(&player);
        }
    });
}

/// The player's open terminal menu and its window.
fn terminal_menu(host: &dyn Host, player: u128) -> Option<(MenuRef, i32)> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(TERMINAL_MENU) {
        return None;
    }
    Some((menu, menu.container_id(host)?))
}

pub(crate) fn open(host: &mut dyn ServerHost, player: u128, node: Pos, anchor: Pos) -> bool {
    let dimension = host.dimension().to_owned();
    if with_sessions(|s| s.get(&player).is_some_and(|sess| sess.repeats(&dimension, node))) {
        return true;
    }
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.as_str() == TERMINAL_MENU)) else {
        return false;
    };
    let Some(p) = host.player(player) else {
        return false;
    };
    let request = ModMenuOpen::new(key, Text::translate("gui.merequester.requester_terminal", Vec::new()));
    let replaced = with_sessions(|s| {
        let prev_window = s.get(&player).and_then(|sess| sess.window.or(sess.prev_window));
        s.insert(player, TermSession::new(dimension, node, anchor, prev_window))
    });
    match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            // A deferred open has no window yet: `server_tick` learns it.
            let window = menu.container_id(&*host).filter(|w| *w >= 0);
            with_sessions(|s| {
                if let Some(sess) = s.get_mut(&player) {
                    sess.window = window;
                }
            });
            send_view(host, player);
            true
        }
        _ => {
            // A refused open leaves the old menu, and so its session, in place.
            with_sessions(|s| match replaced {
                Some(old) => s.insert(player, old),
                None => s.remove(&player),
            });
            false
        }
    }
}

fn server_tick(host: &mut dyn ServerHost, player: u128) {
    let Some((dimension, node, window, prev_window)) = with_sessions(|s| {
        s.get(&player).map(|sess| (sess.dimension.clone(), sess.node, sess.window, sess.prev_window))
    }) else {
        return;
    };
    let menu = terminal_menu(&*host, player);
    let window = match window {
        Some(window) => window,
        None => {
            let Some((_, opened)) = menu.filter(|(_, id)| Some(*id) != prev_window) else {
                with_sessions(|s| s.remove(&player));
                return;
            };
            with_sessions(|s| {
                if let Some(sess) = s.get_mut(&player) {
                    sess.window = Some(opened);
                    sess.dirty = true;
                }
            });
            opened
        }
    };
    if host.dimension() != dimension || !terminal::is_terminal_at(&*host, node) {
        let closed = menu.filter(|(_, id)| *id == window).is_some_and(|(m, _)| m.close_container(host));
        if !closed {
            with_sessions(|s| s.remove(&player));
        }
        return;
    }
    if with_sessions(|s| s.get_mut(&player).is_some_and(TermSession::tick)) {
        send_view(host, player);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Key { requester: usize, slot: usize },
    Clear { requester: usize, slot: usize },
    Toggle { requester: usize, slot: usize },
    Submit { requester: usize, slot: usize, amount: i64, batch: i64 },
}

fn encode_command(command: Command) -> String {
    match command {
        Command::Key { requester, slot } => format!("key {requester} {slot}"),
        Command::Clear { requester, slot } => format!("clear {requester} {slot}"),
        Command::Toggle { requester, slot } => format!("toggle {requester} {slot}"),
        Command::Submit { requester, slot, amount, batch } => format!("submit {requester} {slot} {amount} {batch}"),
    }
}

fn decode_command(text: &str) -> Option<Command> {
    let mut parts = text.split_whitespace();
    let verb = parts.next()?;
    let requester = parts.next()?.parse().ok()?;
    let slot = parts.next()?.parse().ok()?;
    let command = match verb {
        "key" => Command::Key { requester, slot },
        "clear" => Command::Clear { requester, slot },
        "toggle" => Command::Toggle { requester, slot },
        "submit" => {
            let amount = parts.next()?.parse().ok()?;
            let batch = parts.next()?.parse().ok()?;
            Command::Submit { requester, slot, amount, batch }
        }
        _ => return None,
    };
    parts.next().is_none().then_some(command)
}

fn handle_command(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if !accepts_payload(player, data) {
        return;
    }
    let Some(command) = std::str::from_utf8(data).ok().and_then(decode_command) else {
        return;
    };
    let (Command::Key { requester, .. }
    | Command::Clear { requester, .. }
    | Command::Toggle { requester, .. }
    | Command::Submit { requester, .. }) = command;
    let Some((dimension, node, window, target)) = with_sessions(|s| {
        let sess = s.get(&player)?;
        Some((sess.dimension.clone(), sess.node, sess.window?, *sess.sent.get(requester)?))
    }) else {
        return;
    };
    let Some((menu, open)) = terminal_menu(&*host, player) else {
        return;
    };
    if open != window || host.dimension() != dimension {
        return;
    }
    let edit = match command {
        Command::Key { slot, .. } => {
            // An unreadable cursor is not an empty one: it must not clear the slot.
            let Some(carried) = menu.carried(&*host) else {
                return;
            };
            let key = carried.filter(|stack| stack.count() > 0).map(|stack| key_of_stack(&*host, &stack));
            RemoteEdit::SetKey { slot, key }
        }
        Command::Clear { slot, .. } => RemoteEdit::SetKey { slot, key: None },
        Command::Toggle { slot, .. } => RemoteEdit::Toggle { slot },
        Command::Submit { slot, amount, batch, .. } => RemoteEdit::Submit { slot, amount, batch },
    };
    if terminal::apply_edit(host, node, target, edit).is_ok() {
        sync_viewers(host, &dimension, target);
    }
}

struct TerminalMenu;

#[mod_api::sunrise_part]
impl MenuPart for TerminalMenu {
    fn menu_button_valid(&self, _host: &dyn Host, _event: &mut MenuButtonValidEvent<'_>) -> Flow {
        Flow::Cancel
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        close_window(event.uuid, event.window);
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = with_sessions(|s| s.get(&event.player).is_some_and(|sess| in_reach(event.eye, sess.anchor)));
    }
}

struct FromClient;

impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let Ok(host) = cx.server_host() else { return Ok(()) };
        handle_command(host, player.uuid(), &payload.0);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ClientRequester {
    sort: i64,
    name: Option<String>,
    slots: Vec<SyncSlot>,
}

#[derive(Debug, PartialEq, Eq)]
struct View {
    offline: bool,
    requesters: Vec<ClientRequester>,
}

fn decode_view(bodies: &[String]) -> Option<View> {
    if let [only] = bodies
        && only == "#off\n"
    {
        return Some(View { offline: true, requesters: Vec::new() });
    }
    let mut requesters: Vec<ClientRequester> = Vec::new();
    for body in bodies {
        let mut lines = body.lines();
        while let Some(head) = lines.next() {
            let mut parts = head.strip_prefix("#r ")?.splitn(4, ' ');
            let index: usize = parts.next()?.parse().ok()?;
            let sort = parts.next()?.parse().ok()?;
            let count: usize = parts.next()?.parse().ok()?;
            let name = parts.next()?;
            if index != requesters.len() || count > MAX_REQUEST_LIMIT {
                return None;
            }
            let slots = (0..count).map(|_| lines.next().and_then(decode_slot_line)).collect::<Option<Vec<_>>>()?;
            requesters.push(ClientRequester { sort, name: (!name.is_empty()).then(|| name.to_owned()), slots });
        }
    }
    Some(View { offline: false, requesters })
}

fn decode_header(line: &str) -> Option<(u32, usize, usize)> {
    let mut parts = line.strip_prefix("#mrt ")?.split(' ');
    let seq = parts.next()?.parse().ok()?;
    let index = parts.next()?.parse().ok()?;
    let count = parts.next()?.parse().ok()?;
    (parts.next().is_none() && (1..=MAX_CHUNKS).contains(&count) && index < count).then_some((seq, index, count))
}

#[derive(Default)]
struct TermClient {
    requesters: Vec<ClientRequester>,
    offline: bool,
    lines: Vec<Line>,
    search: String,
    search_focus: bool,
    scroll: usize,
    focus: Option<(usize, usize, FocusField)>,
    drafts: HashMap<(usize, usize, FocusField), String>,
    pending: Vec<String>,
    assembling: Option<(u32, Vec<Option<String>>)>,
    applied: u32,
}

impl TermClient {
    fn opened() -> Self {
        Self { search_focus: true, ..Self::default() }
    }

    /// Takes one chunk; the view once every chunk of the newest sequence has arrived.
    fn receive(&mut self, text: &str) -> Option<View> {
        if text.len() > MAX_PAYLOAD_BYTES {
            return None;
        }
        let Some(((seq, index, count), body)) =
            text.split_once('\n').and_then(|(head, body)| Some((decode_header(head)?, body)))
        else {
            self.assembling = None;
            return None;
        };
        if seq <= self.applied || self.assembling.as_ref().is_some_and(|(current, _)| seq < *current) {
            return None;
        }
        if self.assembling.as_ref().is_none_or(|(current, _)| seq > *current) {
            self.assembling = Some((seq, vec![None; count]));
        }
        let (_, chunks) = self.assembling.as_mut()?;
        if chunks.len() != count {
            self.assembling = None;
            return None;
        }
        chunks[index] = Some(body.to_owned());
        if chunks.iter().any(Option::is_none) {
            return None;
        }
        let bodies: Vec<String> = self.assembling.take()?.1.into_iter().flatten().collect();
        let view = decode_view(&bodies)?;
        self.applied = seq;
        Some(view)
    }

    /// Takes a view, dropping drafts and focus of any index that no longer names the same requester.
    fn apply_view(&mut self, view: View) {
        let old = std::mem::replace(&mut self.requesters, view.requesters);
        self.offline = view.offline;
        let new = &self.requesters;
        let kept = |requester: usize, slot: usize| {
            new.get(requester)
                .filter(|now| old.get(requester).is_some_and(|was| was.sort == now.sort))
                .and_then(|now| now.slots.get(slot))
        };
        self.drafts.retain(|&(requester, slot, _), _| kept(requester, slot).is_some());
        if let Some((requester, slot, _)) = self.focus
            && kept(requester, slot).is_none_or(|s| s.status.locks_request())
        {
            self.focus = None;
        }
    }

    fn rebuild_lines(&mut self, default_name: &str, name_of: &dyn Fn(&AeKey) -> String) {
        let query = self.search.to_lowercase();
        let mut display = Vec::with_capacity(self.requesters.len());
        let mut shown = Vec::with_capacity(self.requesters.len());
        for requester in &self.requesters {
            let name = requester.name.as_deref().unwrap_or(default_name);
            let keys: Vec<String> = if query.is_empty() {
                Vec::new()
            } else {
                requester.slots.iter().filter_map(|s| s.key.as_ref()).map(|k| name_of(k).to_lowercase()).collect()
            };
            shown.push(terminal::matches_query(&name.to_lowercase(), &keys, &query));
            display.push((name.to_owned(), requester.sort, requester.slots.len()));
        }
        self.lines = terminal::build_lines(&display, &shown);
        self.scroll = self.scroll.min(self.max_scroll());
    }

    fn max_scroll(&self) -> usize {
        self.lines.len().saturating_sub(ROWS)
    }

    fn slot(&self, requester: usize, slot: usize) -> Option<&SyncSlot> {
        self.requesters.get(requester)?.slots.get(slot)
    }

    fn queue(&mut self, command: Command) {
        self.pending.push(encode_command(command));
    }

    fn focus_field(&mut self, requester: usize, slot: usize, field: FocusField, clear: bool) {
        let Some(value) = self.slot(requester, slot).filter(|s| !s.status.locks_request()).map(|s| match field {
            FocusField::Amount => s.amount,
            FocusField::Batch => s.batch,
        }) else {
            return;
        };
        self.focus = Some((requester, slot, field));
        self.search_focus = false;
        let draft = self.drafts.entry((requester, slot, field)).or_insert_with(|| value.to_string());
        if clear {
            draft.clear();
        }
    }

    fn submit(&mut self, requester: usize, slot: usize) {
        let Some(current) = self.slot(requester, slot).filter(|s| !s.status.locks_request()).cloned() else {
            return;
        };
        let amount = self.drafts.remove(&(requester, slot, FocusField::Amount));
        let batch = self.drafts.remove(&(requester, slot, FocusField::Batch));
        let (amount, batch) = submit_values(&current, amount, batch);
        if self.focus.is_some_and(|(r, s, _)| (r, s) == (requester, slot)) {
            self.focus = None;
        }
        self.queue(Command::Submit { requester, slot, amount, batch });
    }

    /// True when the search text changed.
    fn type_char(&mut self, ch: char) -> bool {
        if let Some(focus) = self.focus {
            if ch.is_ascii_digit() {
                push_digit(self.drafts.entry(focus).or_default(), ch);
            }
            return false;
        }
        if ch.is_control() {
            return false;
        }
        self.search_focus = true;
        if (ch == ' ' && self.search.is_empty()) || self.search.chars().count() >= MAX_SEARCH_CHARS {
            return false;
        }
        self.search.push(ch);
        self.scroll = 0;
        true
    }

    /// (the key was taken, the search text changed)
    fn press_key(&mut self, key: &str) -> (bool, bool) {
        if key == "key.keyboard.escape" {
            return (false, false);
        }
        let deletes = matches!(key, "key.keyboard.backspace" | "key.keyboard.delete");
        if let Some((requester, slot, field)) = self.focus {
            match key {
                _ if deletes => {
                    self.drafts.entry((requester, slot, field)).or_default().pop();
                }
                "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.submit(requester, slot),
                "key.keyboard.tab" => {
                    let next = match field {
                        FocusField::Amount => FocusField::Batch,
                        FocusField::Batch => FocusField::Amount,
                    };
                    self.focus_field(requester, slot, next, false);
                }
                _ => {}
            }
            return (true, false);
        }
        if !self.search_focus {
            return (false, false);
        }
        let changed = deletes && self.search.pop().is_some();
        if changed {
            self.scroll = 0;
        }
        (true, changed)
    }

    /// The request row at screen position `at`: its requester, slot and row-local position.
    fn request_at(&self, at: [f32; 2]) -> Option<(usize, usize, [f32; 2])> {
        (0..ROWS).find_map(|row| {
            let local = in_row(at, row);
            if !(0.0..ROW_HEIGHT).contains(&local[1]) {
                return None;
            }
            match self.lines.get(self.scroll + row)? {
                &Line::Request { requester, slot } => Some((requester, slot, local)),
                Line::Header(_) => None,
            }
        })
    }

    /// (what the click returns to the game, the search text changed)
    fn click(&mut self, at: [f32; 2], right: bool) -> (Option<i32>, bool) {
        if inside(at, SEARCH_RECT) {
            self.focus = None;
            self.search_focus = true;
            let cleared = right && !self.search.is_empty();
            if cleared {
                self.search.clear();
                self.scroll = 0;
            }
            return (Some(CLIENT_ONLY), cleared);
        }
        self.search_focus = false;
        if inside(at, SCROLL_RECT) {
            let rel = ((at[1] - SCROLL_RECT[1] - THUMB_H / 2.0) / (SCROLL_RECT[3] - THUMB_H)).clamp(0.0, 1.0);
            self.scroll = (rel * self.max_scroll() as f32).round() as usize;
            return (Some(CLIENT_ONLY), false);
        }
        let hit = self
            .request_at(at)
            .and_then(|(requester, slot, local)| Some((requester, slot, row_target(local)?)))
            .filter(|(.., target)| *target != RowTarget::Status);
        let Some((requester, slot, target)) = hit else {
            self.focus = None;
            return (None, false);
        };
        if self.slot(requester, slot).is_none_or(|s| s.status.locks_request()) {
            return (Some(CLIENT_ONLY), false);
        }
        match target {
            RowTarget::Toggle => self.queue(Command::Toggle { requester, slot }),
            RowTarget::Key if right => self.queue(Command::Clear { requester, slot }),
            RowTarget::Key => self.queue(Command::Key { requester, slot }),
            RowTarget::Amount => self.focus_field(requester, slot, FocusField::Amount, right),
            RowTarget::Batch => self.focus_field(requester, slot, FocusField::Batch, right),
            RowTarget::Submit => self.submit(requester, slot),
            RowTarget::Status => {}
        }
        (Some(CLIENT_ONLY), false)
    }

    /// One row a wheel notch.
    fn wheel(&mut self, dy: f64) -> bool {
        if dy == 0.0 {
            return false;
        }
        self.scroll = if dy > 0.0 { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(self.max_scroll()) };
        true
    }
}

static CLIENT: Mutex<Option<TermClient>> = Mutex::new(None);

fn with_client<R>(f: impl FnOnce(&mut TermClient) -> R) -> R {
    let mut g = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(TermClient::default))
}

fn refresh(host: &dyn ClientHost, client: &mut TermClient) {
    let default_name = translate(host, "block.merequester.requester", "ME Requester");
    client.rebuild_lines(&default_name, &|key| key_name(host, key));
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(text) = std::str::from_utf8(&payload.0) else { return Ok(()) };
        let Ok(host) = cx.client_host() else { return Ok(()) };
        with_client(|client| {
            if let Some(view) = client.receive(text) {
                client.apply_view(view);
                refresh(&*host, client);
            }
        });
        Ok(())
    }
}

fn on_key(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    with_client(|client| {
        let (taken, searched) = client.press_key(key);
        if searched {
            refresh(&*host, client);
        }
        taken
    })
}

fn on_char(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    with_client(|client| {
        if client.type_char(ch) {
            refresh(&*host, client);
        }
    });
    true
}

fn on_client_tick(host: &mut dyn ClientHost) {
    let pending = with_client(|client| std::mem::take(&mut client.pending));
    for msg in pending {
        let _ = host.send_payload_to_server(&PayloadId(NET_TERMINAL.to_owned()), PayloadBytes(msg.into_bytes()));
    }
}

fn on_scroll(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, dy: f64) -> bool {
    with_client(|client| client.wheel(dy))
}

fn draw_search(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], client: &TermClient) {
    let [x, y, w, h] = [o[0] + SEARCH_RECT[0], o[1] + SEARCH_RECT[1], SEARCH_RECT[2], SEARCH_RECT[3]];
    let v = if client.search_focus { 24.0 } else { 0.0 };
    d.sprite("ae2:gui/text_field", [0.0, v, 1.0, h], [x, y, 1.0, h], None);
    d.sprite("ae2:gui/text_field", [1.0, v, w - 2.0, h], [x + 1.0, y, w - 2.0, h], None);
    d.sprite("ae2:gui/text_field", [127.0, v, 1.0, h], [x + w - 1.0, y, 1.0, h], None);
    let at = [x + 2.0, y + 2.0];
    if client.search.is_empty() && !client.search_focus {
        d.text(&translate(host, "gui.ae2.SearchPlaceholder", "Search..."), at, 0xFFAE_AEAE, false);
    } else {
        let shown = if client.search_focus { format!("{}_", client.search) } else { client.search.clone() };
        let shown = fit_text(d, &shown, w - 4.0);
        d.text(&shown, at, TEXT_WHITE, true);
    }
}

fn draw_screen(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], client: &TermClient) {
    let band = |d: &mut dyn DrawContext, y: f32, v: f32, h: f32| {
        d.sprite(BACKGROUND, [0.0, v, SCREEN_W, h], [o[0], o[1] + y, SCREEN_W, h], None);
    };
    band(d, 0.0, 0.0, HEADER_H);
    band(d, FOOTER_Y, FOOTER_Y, FOOTER_H);
    let title = translate(host, "gui.merequester.requester_terminal", "ME Requ. Terminal");
    let title = fit_text(d, &title, SEARCH_RECT[0] - 10.0);
    d.text(&title, [o[0] + 8.0, o[1] + 6.0], TEXT_COLOR, false);
    let inventory = translate(host, "container.inventory", "Inventory");
    d.text(&inventory, [o[0] + INV_X, o[1] + INV_Y - 12.0], TEXT_COLOR, false);

    for row in 0..ROWS {
        let y = HEADER_H + row as f32 * ROW_HEIGHT;
        match client.lines.get(client.scroll + row) {
            Some(&Line::Request { requester, slot }) => {
                band(d, y, HEADER_H + ROW_HEIGHT, ROW_HEIGHT);
                let Some(data) = client.slot(requester, slot) else {
                    continue;
                };
                let draft = |field| client.drafts.get(&(requester, slot, field)).map(String::as_str);
                let focus = client.focus.filter(|&(r, s, _)| (r, s) == (requester, slot)).map(|(.., field)| field);
                draw_request_row(host, d, [o[0], o[1] + y], data, focus, draft(FocusField::Amount), draft(FocusField::Batch));
            }
            Some(Line::Header(name)) => {
                band(d, y, HEADER_H, ROW_HEIGHT);
                let name = fit_text(d, name, 156.0);
                d.text(&name, [o[0] + 10.0, o[1] + y + 6.0], TEXT_COLOR, false);
            }
            None => band(d, y, HEADER_H, ROW_HEIGHT),
        }
    }

    if client.offline || client.lines.is_empty() {
        let text = translate(host, "gui.merequester.no_requesters", "No ME Requesters found!");
        let width = d.text_width(&text);
        d.text(&text, [o[0] + SCROLL_RECT[0] / 2.0 - width / 2.0, o[1] + 25.0], TEXT_COLOR, false);
    }

    let most = client.max_scroll();
    let (thumb, dy) = if most == 0 {
        ("container/creative_inventory/scroller_disabled", 0.0)
    } else {
        let travel = SCROLL_RECT[3] - THUMB_H;
        ("container/creative_inventory/scroller", (travel * client.scroll as f32 / most as f32).floor())
    };
    d.sprite(thumb, [0.0, 0.0, 12.0, THUMB_H], [o[0] + SCROLL_RECT[0], o[1] + SCROLL_RECT[1] + dy, 12.0, THUMB_H], None);
    draw_search(host, d, o, client);
}

fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != TERMINAL_MENU {
        return None;
    }
    with_client(|client| *client = TermClient::opened());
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
            .with_draw(|host, frame, d| with_client(|client| draw_screen(host, d, frame.origin, client)))
            .with_click(|host, frame, right| {
                with_client(|client| {
                    let (answer, searched) = client.click(frame.at, right);
                    if searched {
                        refresh(host, client);
                    }
                    answer
                })
            })
            .with_tooltip(|host, frame, _slot, lines| {
                if !lines.is_empty() {
                    return;
                }
                let mut own = Vec::new();
                with_client(|client| {
                    if let Some((requester, slot, local)) = client.request_at(frame.at)
                        && let Some(data) = client.slot(requester, slot)
                    {
                        request_row_tooltip(host, local, data, &mut own);
                    }
                });
                lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
            }),
    )
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    r.menu_part(TERMINAL_MENU, TerminalMenu);
    let _ = r.register_menu_screen(TERMINAL_MENU, Arc::new(menu_screen));
    register_screen_input(TERMINAL_MENU, on_key, on_char, Some(on_client_tick));
    register_screen_scroll(TERMINAL_MENU, on_scroll);
    register_server_tick(server_tick);
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_bidirectional(PayloadId(NET_TERMINAL.into()), Arc::new(FromClient), Some(Arc::new(FromServer)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::merequester::logic::{RequestSlot, RequestStatus};

    fn listed(x: i32, name: Option<&str>, slots: Vec<RequestSlot>) -> Listed {
        Listed { pos: [x, 64, 0], name: name.map(str::to_owned), sort: i64::from(x) << 8, slots }
    }

    fn keyed(components: &str) -> RequestSlot {
        RequestSlot {
            enabled: false,
            key: Some(AeKey::item("minecraft:oak_planks", components, 0, 0)),
            amount: 16,
            batch: 4,
            status: RequestStatus::Plan,
            link: None,
        }
    }

    fn chunks(seq: u32, bodies: &[String]) -> Vec<String> {
        bodies.iter().enumerate().map(|(i, body)| encode_chunk(seq, i, bodies.len(), body)).collect()
    }

    fn slot(status: RequestStatus) -> SyncSlot {
        SyncSlot { enabled: true, key: None, amount: 8, batch: 2, status }
    }

    fn requester(sort: i64) -> ClientRequester {
        ClientRequester { sort, name: None, slots: vec![slot(RequestStatus::Idle), slot(RequestStatus::Link)] }
    }

    fn view(requesters: Vec<ClientRequester>) -> View {
        View { offline: false, requesters }
    }

    fn client_with_rows() -> TermClient {
        let mut client = TermClient::opened();
        client.apply_view(view(vec![requester(1)]));
        client.lines = vec![
            Line::Header("ME Requester".into()),
            Line::Request { requester: 0, slot: 0 },
            Line::Request { requester: 0, slot: 1 },
        ];
        client
    }

    fn centre(row: usize, rect: [f32; 4]) -> [f32; 2] {
        [rect[0] + rect[2] / 2.0, HEADER_H + row as f32 * ROW_HEIGHT + rect[1] + rect[3] / 2.0]
    }

    #[test]
    fn view_round_trips_across_chunks_with_names() {
        let large = "ab".repeat(5_000);
        let list = vec![
            listed(0, Some("Beta  Stock #2"), vec![keyed(&large), RequestSlot::default()]),
            listed(1, None, vec![keyed(&large), keyed(&large)]),
            listed(2, Some("Gamma"), vec![keyed("")]),
        ];
        let (bodies, sent) = encode_view(Some(&list));
        assert_eq!(bodies.len(), 2);
        assert_eq!(sent, [[0, 64, 0], [1, 64, 0], [2, 64, 0]]);

        let mut client = TermClient::opened();
        let payloads = chunks(1, &bodies);
        assert!(payloads.iter().all(|p| p.len() <= MAX_CHUNK_BYTES));
        assert_eq!(client.receive(&payloads[0]), None);
        let got = client.receive(&payloads[1]).expect("every chunk arrived");
        assert!(!got.offline);
        let names: Vec<Option<&str>> = got.requesters.iter().map(|r| r.name.as_deref()).collect();
        assert_eq!(names, [Some("Beta  Stock #2"), None, Some("Gamma")]);
        assert_eq!(got.requesters[1].sort, 256);
        let first = &got.requesters[0].slots[0];
        assert_eq!((first.enabled, first.amount, first.batch, first.status), (false, 16, 4, RequestStatus::Idle));
        assert_eq!(first.key, list[0].slots[0].key);
        assert_eq!(got.requesters[0].slots[1].key, None);
    }

    #[test]
    fn offline_and_empty_views_are_one_chunk() {
        let (off, sent) = encode_view(None);
        assert_eq!(off, ["#off\n"]);
        assert!(sent.is_empty());
        let mut client = TermClient::opened();
        assert!(client.receive(&chunks(1, &off)[0]).expect("offline view").offline);

        let (empty, _) = encode_view(Some(&[]));
        assert_eq!(chunks(2, &empty), ["#mrt 2 0 1\n"]);
        assert_eq!(client.receive("#mrt 2 0 1\n"), Some(view(Vec::new())));
    }

    #[test]
    fn oversized_requesters_are_left_out_and_chunks_are_bounded() {
        let huge = "ab".repeat(MAX_CHUNK_BYTES);
        let half = "ab".repeat(MAX_BODY_BYTES / 4 + 100);
        let mut list = vec![listed(0, None, vec![keyed(&huge)])];
        list.extend((1..=70).map(|x| listed(x, None, vec![keyed(&half)])));
        let (bodies, sent) = encode_view(Some(&list));
        assert_eq!(bodies.len(), MAX_CHUNKS);
        assert_eq!(sent.len(), MAX_CHUNKS);
        assert_eq!(sent[0], [1, 64, 0]);
        assert!(bodies.iter().all(|b| b.len() <= MAX_BODY_BYTES));
        assert!(bodies[0].starts_with("#r 0 256 1 \n"));
    }

    #[test]
    fn assembler_orders_chunks_and_ignores_stale_sequences() {
        let body = |index: usize| requester_block(index, &listed(index as i32, None, Vec::new()));
        let bodies = vec![body(0), body(1), body(2)];
        let sorts = |v: View| v.requesters.iter().map(|r| r.sort).collect::<Vec<_>>();
        let mut client = TermClient::opened();
        let five = chunks(5, &bodies);
        assert_eq!(client.receive(&five[2]), None);
        assert_eq!(client.receive(&five[0]), None);
        assert_eq!(client.receive(&chunks(4, &bodies[..1])[0]), None);
        assert_eq!(client.receive(&five[1]).map(sorts), Some(vec![0, 256, 512]));
        assert_eq!(client.receive(&chunks(5, &bodies[..1])[0]), None);
        assert_eq!(client.receive(&chunks(3, &bodies[..1])[0]), None);

        assert_eq!(client.receive(&chunks(6, &bodies)[0]), None);
        assert_eq!(client.receive(&chunks(7, &bodies[..1])[0]).map(sorts), Some(vec![0]));
        assert_eq!(client.receive(&chunks(6, &bodies)[1]), None);
    }

    #[test]
    fn assembler_drops_malformed_views_and_bounds_the_chunk_count() {
        let mut client = TermClient::opened();
        for bad in ["#mrt 1 0 65\n", "#mrt 1 0 0\n", "#mrt 1 2 2\n", "#mrt 1 0\n", "#mrt 1 0 1 9\n", "#off\n", "x"] {
            assert_eq!(client.receive(bad), None, "{bad}");
            assert!(client.assembling.is_none(), "{bad}");
        }
        assert_eq!(client.receive("#mrt 1 0 64\n"), None);
        assert_eq!(client.assembling.as_ref().map(|(_, c)| c.len()), Some(64));
        assert_eq!(client.receive("#mrt 1 1 2\n"), None);
        assert!(client.assembling.is_none());

        assert_eq!(client.receive("#mrt 2 0 1\n#r 0 0 1 \nnot a slot\n"), None);
        assert_eq!(client.receive("#mrt 3 0 1\n#r 0 0 2 \n1|0|1|0|\n"), None);
        assert_eq!(client.receive("#mrt 4 0 1\n#r 1 0 0 \n"), None);
        assert_eq!(client.receive("#mrt 5 0 1\n#r 0 0 65 \n"), None);
        let oversized = format!("#mrt 6 0 1\n{}", "x".repeat(MAX_PAYLOAD_BYTES));
        assert_eq!(client.receive(&oversized), None);
        assert!(client.receive("#mrt 7 0 1\n#r 0 0 0 \n").is_some());
    }

    #[test]
    fn commands_round_trip_and_refuse_bad_arity_and_size() {
        let cases = [
            Command::Key { requester: 0, slot: 4 },
            Command::Clear { requester: 1022, slot: 63 },
            Command::Toggle { requester: 7, slot: 0 },
            Command::Submit { requester: 1022, slot: 63, amount: i64::MAX, batch: i64::MAX },
        ];
        for command in cases {
            let text = encode_command(command);
            assert!(text.len() <= 64, "{text}");
            assert_eq!(decode_command(&text), Some(command));
        }
        for bad in ["", "key", "key 0", "key 0 1 2", "clear 0", "toggle 0 1 x", "submit 0 1 2", "submit 0 1 2 3 4", "drop 0 1", "key -1 0"] {
            assert_eq!(decode_command(bad), None, "{bad}");
        }
        let long = format!("toggle 0 {}", "0".repeat(60));
        assert!(decode_command(&long).is_some());
        assert!(!accepts_payload(0x6D72_3201, long.as_bytes()));
    }

    #[test]
    fn drafts_are_dropped_when_an_index_names_another_requester() {
        let mut client = TermClient::opened();
        client.apply_view(view(vec![requester(1), requester(2), requester(3)]));
        for r in 0..3 {
            client.focus_field(r, 0, FocusField::Amount, false);
        }
        assert_eq!(client.drafts.len(), 3);
        client.apply_view(view(vec![requester(1), requester(9)]));
        assert_eq!(client.drafts.keys().collect::<Vec<_>>(), [&(0, 0, FocusField::Amount)]);
        assert_eq!(client.focus, None);

        client.focus_field(0, 0, FocusField::Batch, false);
        client.apply_view(view(vec![requester(1)]));
        assert_eq!(client.focus, Some((0, 0, FocusField::Batch)));
        let mut locked = requester(1);
        locked.slots[0].status = RequestStatus::Export;
        client.apply_view(view(vec![locked]));
        assert_eq!(client.focus, None);
    }

    #[test]
    fn search_takes_chars_while_no_field_is_focused() {
        let mut client = TermClient::opened();
        assert!(client.search_focus);
        assert!(!client.type_char(' '));
        assert!(client.type_char('m'));
        assert!(client.type_char('e'));
        assert!(client.type_char(' '));
        assert!(!client.type_char('\n'));
        assert_eq!(client.search, "me ");
        assert_eq!(client.press_key("key.keyboard.e"), (true, false));
        assert_eq!(client.press_key("key.keyboard.backspace"), (true, true));
        assert_eq!(client.search, "me");
        assert_eq!(client.press_key("key.keyboard.escape"), (false, false));
        for _ in 0..100 {
            client.type_char('x');
        }
        assert_eq!(client.search.chars().count(), MAX_SEARCH_CHARS);

        assert_eq!(client.click([136.0, 10.0], true), (Some(CLIENT_ONLY), true));
        assert_eq!(client.search, "");
        assert_eq!(client.click([40.0, 140.0], false), (None, false));
        assert!(!client.search_focus);
        assert_eq!(client.press_key("key.keyboard.e"), (false, false));
        assert!(client.type_char('o'));
        assert!(client.search_focus);
    }

    #[test]
    fn row_clicks_queue_commands_and_edit_the_focused_field() {
        let mut client = client_with_rows();
        use crate::addons::merequester::ui::{AMOUNT_RECT, SLOT_RECT, SUBMIT_RECT, TOGGLE_RECT};
        client.click(centre(1, TOGGLE_RECT), false);
        client.click(centre(1, SLOT_RECT), false);
        client.click(centre(1, SLOT_RECT), true);
        assert_eq!(std::mem::take(&mut client.pending), ["toggle 0 0", "key 0 0", "clear 0 0"]);

        assert_eq!(client.click(centre(1, AMOUNT_RECT), true), (Some(CLIENT_ONLY), false));
        assert!(!client.search_focus);
        assert!(!client.type_char('6'));
        client.type_char('x');
        client.type_char('4');
        assert_eq!(client.press_key("key.keyboard.tab"), (true, false));
        client.press_key("key.keyboard.backspace");
        client.type_char('8');
        assert_eq!(client.press_key("key.keyboard.enter"), (true, false));
        assert_eq!(std::mem::take(&mut client.pending), ["submit 0 0 64 8"]);
        assert_eq!(client.focus, None);
        assert!(client.drafts.is_empty());
        assert_eq!(client.search, "");

        client.click(centre(1, SUBMIT_RECT), false);
        assert_eq!(std::mem::take(&mut client.pending), ["submit 0 0 8 2"]);
    }

    #[test]
    fn locked_and_header_rows_send_nothing() {
        use crate::addons::merequester::ui::{AMOUNT_RECT, SLOT_RECT, STATUS_RECT, TOGGLE_RECT};
        let mut client = client_with_rows();
        for rect in [TOGGLE_RECT, SLOT_RECT, AMOUNT_RECT] {
            assert_eq!(client.click(centre(2, rect), false), (Some(CLIENT_ONLY), false));
            assert_eq!(client.click(centre(0, rect), false), (None, false));
        }
        assert_eq!(client.click(centre(1, STATUS_RECT), false), (None, false));
        assert!(client.pending.is_empty());
        assert_eq!(client.focus, None);
    }

    #[test]
    fn wheel_and_scrollbar_stay_within_the_lines() {
        let mut client = TermClient::opened();
        client.lines = vec![Line::Header(String::new()); ROWS + 2];
        assert!(!client.wheel(0.0));
        for _ in 0..5 {
            assert!(client.wheel(-1.0));
        }
        assert_eq!(client.scroll, 2);
        client.wheel(1.0);
        assert_eq!(client.scroll, 1);
        client.click([180.0, 18.0], false);
        assert_eq!(client.scroll, 0);
        client.click([180.0, 131.0], false);
        assert_eq!(client.scroll, 2);
    }

    #[test]
    fn an_immediate_reopen_keeps_the_new_session() {
        let dim = "minecraft:overworld".to_owned();
        let mut first = TermSession::new(dim.clone(), [0, 0, 0], [0, 0, 0], None);
        assert!(first.repeats(&dim, [0, 0, 0]));
        assert!(!first.repeats(&dim, [1, 0, 0]));
        assert!(!first.repeats("minecraft:the_nether", [0, 0, 0]));
        first.window = Some(3);
        assert!(!first.repeats(&dim, [0, 0, 0]));
        let mut second = TermSession::new(dim, [0, 0, 0], [0, 0, 0], first.window.or(first.prev_window));
        assert!(!removes_session(second.window, second.prev_window, 3));
        second.window = Some(4);
        assert!(!removes_session(second.window, second.prev_window, 3));
        assert!(removes_session(second.window, second.prev_window, 4));
    }

    #[test]
    fn logout_ends_only_that_players_terminal_session() {
        let _tables = crate::addons::merequester::ui::tests::SESSION_TABLES.lock().unwrap_or_else(|e| e.into_inner());
        let (p1, p2) = (0x5607, 0x5608);
        let open = |player| {
            let mut session = TermSession::new("minecraft:overworld".into(), [0, 0, 0], [0, 0, 0], None);
            session.window = Some(1);
            with_sessions(|s| s.insert(player, session));
        };
        let holds = |player| with_sessions(|s| s.contains_key(&player));
        let view = |player| with_sessions(|s| s.get(&player).map(|sess| (sess.sent.clone(), sess.seq, sess.dirty)));
        open(p1);
        open(p2);

        with_sessions(|s| s.get_mut(&p1).and_then(|sess| sess.accept_view(&["a".to_owned()], vec![[1, 0, 0]])));
        assert_eq!(view(p1), Some((vec![[1, 0, 0]], 1, false)));
        assert_eq!(view(p2), Some((Vec::new(), 0, true)));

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
    fn views_are_sent_when_dirty_or_changed() {
        let mut sess = TermSession::new("minecraft:overworld".into(), [0, 0, 0], [0, 0, 0], None);
        let bodies = vec![String::from("a")];
        assert_eq!(sess.accept_view(&bodies, vec![[1, 0, 0]]), Some(1));
        assert_eq!(sess.accept_view(&bodies, vec![[1, 0, 0]]), None);
        assert_eq!(sess.accept_view(&bodies, vec![[2, 0, 0]]), Some(2));
        assert_eq!(sess.sent, [[2, 0, 0]]);
        sess.dirty = true;
        assert!(sess.tick());
        assert_eq!(sess.accept_view(&bodies, vec![[2, 0, 0]]), Some(3));
        let due = (0..30).filter(|_| sess.tick()).count();
        assert_eq!(due, 3);
    }
}
