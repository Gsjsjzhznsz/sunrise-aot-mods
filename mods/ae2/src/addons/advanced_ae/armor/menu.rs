//! Quantum Armor's config, number, filter and magnet menus on the server (`QuantumArmorConfigMenu`, `QuantumArmorMenuHost`).

use super::wire::{
    CARDS, CONFIG_MENU, FILTER_MENU, INSTALL_TICKS, Installed, MAGNET_MENU, NUM_MENU, PENDING_CARD, PIECES, Piece, Setting,
    UPGRADE_BASE, installed, set_installed,
};
use crate::api::AeKey;
use crate::api::menu::{rate_ok, register_server_tick};
use crate::api::storage::{key_from_string, key_of_stack, key_to_string, stack_of_key};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const TITLE_CONFIG: &str = "gui.advanced_ae.QuantumArmorConfig";
const TITLE_SETTING: &str = "gui.advanced_ae.QuantumArmorSetting";
const CUSTOM_DATA: &str = "minecraft:custom_data";

/// Server to client: the open filter screen's keys, one `amount<TAB>key` line each.
pub(crate) const NET_FILTER: &str = "advanced_ae:quantum_armor_filter";

// ---- The menus' data slots (`data/advanced_ae/sunrise/menu/quantum_armor_*.json`)

/// The config menu's: selected piece (-1 for none), install progress (-1 when idle), worn pieces as a mask, then the cards.
pub(crate) const D_SELECTED: usize = 0;
pub(crate) const D_PROGRESS: usize = 1;
pub(crate) const D_WORN: usize = 2;
pub(crate) const D_CARDS: usize = 3;
pub(crate) const CONFIG_DATA: usize = D_CARDS + CARDS.len();
/// The sub-menus': the card, its value and its blacklist switch.
pub(crate) const D_CARD: usize = 0;
pub(crate) const D_VALUE: usize = 1;
pub(crate) const D_EXTRA: usize = 2;
pub(crate) const SUB_DATA: usize = 3;
/// A filter screen's config cells.
pub(crate) const FILTER_CELLS: usize = 9;

/// A card's state in the config menu's data: 0 when absent, else 1, the toggle as 2 and the value from bit 4.
pub(crate) fn pack_card(card: Option<&Installed>) -> i32 {
    card.map_or(0, |c| 1 | (i32::from(c.toggle) << 1) | (c.value << 4))
}

/// (toggle, value) of a packed card; None when absent.
pub(crate) fn unpack_card(packed: i32) -> Option<(bool, i32)> {
    (packed & 1 != 0).then_some((packed & 2 != 0, packed >> 4))
}

pub(crate) fn config_data(selected: Option<usize>, progress: i32, worn: [bool; 4], cards: &[(usize, Installed)]) -> Vec<i32> {
    let mut data = vec![0; CONFIG_DATA];
    data[D_SELECTED] = selected.map_or(-1, |i| i as i32);
    data[D_PROGRESS] = progress;
    data[D_WORN] = worn.iter().enumerate().fold(0, |mask, (i, w)| mask | (i32::from(*w) << i));
    for (i, card) in cards {
        data[D_CARDS + i] = pack_card(Some(card));
    }
    data
}

pub(crate) fn sub_data(card: usize, installed: &Installed) -> Vec<i32> {
    let mut data = vec![0; SUB_DATA];
    data[D_CARD] = card as i32;
    data[D_VALUE] = installed.value;
    data[D_EXTRA] = i32::from(installed.extra);
    data
}

// ---- Buttons: `kind << 12 | argument`

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    /// A worn piece (an index into `PIECES`).
    Select(usize),
    Toggle(usize),
    Configure(usize),
    Uninstall(usize),
    Back,
    SetValue(i32),
    SetExtra(bool),
    /// A filter cell pressed with the left button: the carried item goes in, or an empty hand clears it.
    FilterLeft(usize),
    /// With the right button: the carried item goes in, or an empty hand steps the amount.
    FilterRight(usize),
}

const KIND_SHIFT: i32 = 12;
const ARG_MASK: i32 = (1 << KIND_SHIFT) - 1;

pub(crate) fn encode(button: Button) -> i32 {
    let (kind, arg) = match button {
        Button::Select(i) => (1, i as i32),
        Button::Toggle(i) => (2, i as i32),
        Button::Configure(i) => (3, i as i32),
        Button::Uninstall(i) => (4, i as i32),
        Button::Back => (5, 0),
        Button::SetValue(v) => (6, v.clamp(0, ARG_MASK)),
        Button::SetExtra(on) => (7, i32::from(on)),
        Button::FilterLeft(i) => (8, i as i32),
        Button::FilterRight(i) => (9, i as i32),
    };
    kind << KIND_SHIFT | arg
}

pub(crate) fn decode(id: i32) -> Option<Button> {
    if id < 0 {
        return None;
    }
    let (kind, arg) = (id >> KIND_SHIFT, (id & ARG_MASK) as usize);
    let button = match kind {
        1 if arg < PIECES.len() => Button::Select(arg),
        2 if arg < CARDS.len() => Button::Toggle(arg),
        3 if arg < CARDS.len() => Button::Configure(arg),
        4 if arg < CARDS.len() => Button::Uninstall(arg),
        5 if arg == 0 => Button::Back,
        6 => Button::SetValue(arg as i32),
        7 if arg < 2 => Button::SetExtra(arg == 1),
        8 if arg < FILTER_CELLS => Button::FilterLeft(arg),
        9 if arg < FILTER_CELLS => Button::FilterRight(arg),
        _ => return None,
    };
    Some(button)
}

// ---- Rules (QuantumArmorMenuHost, the filter menus)

/// The card an item is: any upgrade card, never the base (UpgradeSlot.mayPlace).
pub(crate) fn card_of(item: &str) -> Option<usize> {
    CARDS.iter().position(|c| c.id == item && item != UPGRADE_BASE)
}

/// Whether `card` can go into `piece` now: that piece takes it and lacks it.
pub(crate) fn can_install(piece: Piece, held: &[(usize, Installed)], card: usize) -> bool {
    CARDS[card].pieces.contains(&piece) && held.iter().all(|(i, _)| *i != card)
}

/// One tick of the install bar: the progress after it and whether the card goes in now.
pub(crate) fn step_install(progress: i32, can: bool) -> (i32, bool) {
    if !can {
        return (-1, false);
    }
    let next = progress.max(-1) + 1;
    if next >= INSTALL_TICKS { (-1, true) } else { (next, false) }
}

pub(crate) fn clamp_value(card: usize, value: i32) -> i32 {
    value.clamp(CARDS[card].min, CARDS[card].max)
}

/// The filter with cell `cell` set (a cell past the end goes to the first empty one).
pub(crate) fn filter_set(mut filter: Vec<(AeKey, i64)>, cell: usize, key: AeKey, amount: i64) -> Vec<(AeKey, i64)> {
    if let Some(entry) = filter.get_mut(cell) {
        *entry = (key, amount);
    } else if filter.len() < FILTER_CELLS {
        filter.push((key, amount));
    }
    filter
}

/// The filter with cell `cell` cleared; the ones after it move up (QuantumArmorFilterConfigMenu.makeFilterList).
pub(crate) fn filter_clear(mut filter: Vec<(AeKey, i64)>, cell: usize) -> Vec<(AeKey, i64)> {
    if cell < filter.len() {
        filter.remove(cell);
    }
    filter
}

/// The amount a right click on a stock cell steps to: the next of 1, 8, 16, 32, 64 within `max`, round again to 1.
pub(crate) fn next_amount(current: i64, max: i64) -> i64 {
    [1, 8, 16, 32, 64].into_iter().filter(|a| *a <= max.max(1)).find(|a| *a > current).unwrap_or(1)
}

fn filter_text(filter: &[(AeKey, i64)]) -> String {
    filter.iter().map(|(key, amount)| format!("{amount}\t{}\n", key_to_string(key))).collect()
}

pub(crate) fn decode_filter(text: &str) -> Option<Vec<(AeKey, i64)>> {
    text.lines()
        .map(|line| {
            let (amount, key) = line.split_once('\t')?;
            Some((key_from_string(key)?, amount.parse().ok()?))
        })
        .collect()
}

// ---- Sessions

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Config,
    Num,
    Filter,
    Magnet,
}

impl Screen {
    fn id(self) -> &'static str {
        match self {
            Screen::Config => CONFIG_MENU,
            Screen::Num => NUM_MENU,
            Screen::Filter => FILTER_MENU,
            Screen::Magnet => MAGNET_MENU,
        }
    }

    fn title(self) -> &'static str {
        if self == Screen::Config { TITLE_CONFIG } else { TITLE_SETTING }
    }

    fn of_setting(setting: Setting) -> Option<Screen> {
        match setting {
            Setting::None => None,
            Setting::NumInput => Some(Screen::Num),
            Setting::Filter => Some(Screen::Filter),
            Setting::NumAndFilter => Some(Screen::Magnet),
        }
    }
}

#[derive(Clone, Debug)]
struct Session {
    /// The worn piece that hosts the menu (100..=103).
    host_slot: i32,
    screen: Screen,
    /// None until the opened menu is seen.
    window: Option<i32>,
    /// Ticks since the open that the menu was not seen.
    waited: u32,
    /// The config menu's card slot holds what the armor saved.
    seeded: bool,
    /// The menu is writing its own card slot, which the slot's rule lets through.
    writing: bool,
    /// The selected piece (an index into `PIECES`).
    selected: usize,
    /// The sub-menu's card.
    card: usize,
    progress: i32,
    sent: Vec<i32>,
    sent_filter: Option<String>,
}

static SESSIONS: LazyLock<Mutex<HashMap<u128, Session>>> = LazyLock::new(Default::default);
/// The piece each player last selected, kept for the process (derived, not saved).
static LAST_SELECTED: LazyLock<Mutex<HashMap<u128, usize>>> = LazyLock::new(Default::default);

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, Session>) -> R) -> R {
    f(&mut SESSIONS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn session(player: u128) -> Option<Session> {
    with_sessions(|s| s.get(&player).cloned())
}

fn update(player: u128, f: impl FnOnce(&mut Session)) {
    with_sessions(|s| {
        if let Some(session) = s.get_mut(&player) {
            f(session);
        }
    });
}

fn end(player: u128) {
    with_sessions(|s| s.remove(&player));
}

pub(crate) fn forget_all() {
    with_sessions(HashMap::clear);
    LAST_SELECTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn player_logout(player: u128) {
    LAST_SELECTED.lock().unwrap_or_else(|e| e.into_inner()).remove(&player);
}

/// Whether the player has one of these menus open (or opening).
pub(crate) fn is_open(player: u128) -> bool {
    session(player).is_some()
}

fn name(key: &str) -> JavaString {
    JavaString::from(key)
}

// ---- The armor in its slot

fn id_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

fn stack_in(host: &mut dyn ServerHost, player: u128, slot: i32) -> Option<ItemStack> {
    ItemPlace::PlayerSlot { player, slot }.with_stack(host, |s| s.project()).flatten()
}

/// The piece in `slot` if it is the Quantum piece for it.
fn piece_in(host: &mut dyn ServerHost, player: u128, index: usize) -> Option<ItemStack> {
    let (item, piece, _) = PIECES[index];
    let stack = stack_in(host, player, piece.slot())?;
    (id_of(&*host, &stack).as_deref() == Some(item)).then_some(stack)
}

fn worn(host: &mut dyn ServerHost, player: u128) -> [bool; 4] {
    [0, 1, 2, 3].map(|i| piece_in(host, player, i).is_some())
}

/// The first worn Quantum piece, head first (the config menu's `indexOfFirstQuantum`).
fn first_worn(worn: [bool; 4]) -> Option<usize> {
    worn.iter().position(|w| *w)
}

/// A component by its full id, its value its raw tag.
struct RawComponent(String);

impl Component for RawComponent {
    type Value = Tag;
    fn id(&self) -> &str {
        &self.0
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// `f` on an owned copy of the stack in `slot`, staged on it: its components may change, its item and count not.
fn stage_stack_edit(ed: &mut ItemComponentEditor<'_>, f: impl FnOnce(&mut ItemStack)) -> bool {
    let Some(before) = ed.original().project() else { return false };
    let mut after = before.clone();
    f(&mut after);
    if after.item() != before.item() || after.count() != before.count() {
        return false;
    }
    let old = before.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let new = after.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if old == new {
        return true;
    }
    for k in old.keys() {
        if !new.contains_key(k) {
            ed.remove(&RawComponent(k.to_string_lossy().trim_start_matches('!').to_owned()));
        }
    }
    let mut changed = Compound::new();
    for (k, v) in new.iter() {
        if old.get(k) != Some(v) {
            changed.insert(k.clone(), v.clone());
        }
    }
    ed.apply_components(&changed).is_ok()
}

pub(super) fn edit_piece(host: &mut dyn ServerHost, player: u128, slot: i32, f: impl FnOnce(&mut ItemStack)) -> bool {
    let place = ItemPlace::PlayerSlot { player, slot };
    host.transaction(|host, tx| {
        let mut ok = false;
        place.edit(host, tx, |ed| ok = stage_stack_edit(ed, f)).map_err(|_| ())?;
        if ok { Ok(()) } else { Err(()) }
    })
    .is_ok()
}

fn custom_data(stack: &ItemStack) -> Option<&Compound> {
    match stack.components()?.as_nbt().get(&name(CUSTOM_DATA))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

/// The card the config menu's input slot held, as the armor saved it.
fn pending_card(host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    match custom_data(stack)?.get(&name(PENDING_CARD))? {
        Tag::Compound(tag) => ItemStack::from_nbt(host, tag),
        _ => None,
    }
}

fn set_pending(stack: &mut ItemStack, card: Option<Compound>) {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut data = custom_data(stack).cloned().unwrap_or_default();
    match card {
        Some(tag) => data.insert(name(PENDING_CARD), Tag::Compound(tag)),
        None => data.remove(&name(PENDING_CARD)),
    };
    patch.insert(name(CUSTOM_DATA), Tag::Compound(data));
    let _ = stack.set_components(patch);
}

/// Saves the input slot's card on the hosting armor (`QuantumArmorMenuHost.onChangeInventory`).
fn save_pending(host: &mut dyn ServerHost, player: u128, slot: i32, card: Option<&ItemStack>) -> bool {
    let tag = match card {
        Some(card) => match card.to_nbt(&*host) {
            Some(tag) => Some(tag),
            None => return false,
        },
        None => None,
    };
    edit_piece(host, player, slot, |stack| set_pending(stack, tag))
}

/// Card `card` on the worn piece `piece` (an index into `PIECES`): its state, None when either is absent.
pub(crate) fn card_on(host: &mut dyn ServerHost, player: u128, piece: usize, card: usize) -> Option<Installed> {
    installed(&piece_in(host, player, piece)?).into_iter().find(|(i, _)| *i == card).map(|(_, c)| c)
}

/// Flips card `card` on worn piece `piece` (`IUpgradeableItem.toggleUpgrade`): the new switch, None when absent.
pub(crate) fn toggle_card(host: &mut dyn ServerHost, player: u128, piece: usize, card: usize) -> Option<bool> {
    let now = !card_on(host, player, piece, card)?.toggle;
    let done = edit_piece(host, player, PIECES[piece].1.slot(), |stack| {
        if let Some((_, mut c)) = installed(stack).into_iter().find(|(i, _)| *i == card) {
            c.toggle = now;
            set_installed(stack, card, Some(c));
        }
    });
    done.then_some(now)
}

fn give_back(host: &mut dyn ServerHost, player: u128, stack: ItemStack) {
    let Some(p) = host.player(player) else { return };
    if p.give_stack(host, stack.clone()).is_err() {
        let _ = p.drop_stack(host, stack, false);
    }
}

fn say(host: &mut dyn ServerHost, player: u128, text: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, text);
    }
}

// ---- Opening

fn menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|n| n.as_str() == id))
}

/// The menu's data now, from the armor.
fn data_for(host: &mut dyn ServerHost, player: u128, s: &Session) -> Vec<i32> {
    let cards = piece_in(host, player, s.selected).map(|p| installed(&p)).unwrap_or_default();
    match s.screen {
        Screen::Config => config_data(Some(s.selected), s.progress, worn(host, player), &cards),
        _ => cards.iter().find(|(i, _)| *i == s.card).map_or_else(|| vec![0; SUB_DATA], |(i, c)| sub_data(*i, c)),
    }
}

fn open_screen(host: &mut dyn ServerHost, player: u128, screen: Screen, replace: MenuReplace) -> bool {
    let Some(s) = session(player) else { return false };
    let Some(key) = menu_key(&*host, screen.id()) else { return false };
    update(player, |s| {
        s.screen = screen;
        s.window = None;
        s.waited = 0;
        s.seeded = false;
        s.progress = -1;
        s.sent.clear();
        s.sent_filter = None;
    });
    let Some(s) = session(player).or(Some(s)) else { return false };
    let mut request = ModMenuOpen::new(key, Text::translate(screen.title(), Vec::new()));
    request.replace = replace;
    request.data = data_for(host, player, &s);
    let Some(p) = host.player(player) else {
        end(player);
        return false;
    };
    match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            learn(host, player, menu);
            true
        }
        _ => {
            end(player);
            false
        }
    }
}

/// Opens the config menu from the first worn Quantum piece, on the piece the player last had selected.
pub(crate) fn open_config(host: &mut dyn ServerHost, player: u128) -> bool {
    let worn = worn(host, player);
    let last = LAST_SELECTED.lock().unwrap_or_else(|e| e.into_inner()).get(&player).copied().filter(|i| worn[*i]);
    let Some(selected) = last.or_else(|| first_worn(worn)) else { return false };
    let host_slot = PIECES[first_worn(worn).unwrap_or(selected)].1.slot();
    let s = Session {
        host_slot,
        screen: Screen::Config,
        window: None,
        waited: 0,
        seeded: false,
        writing: false,
        selected,
        card: 0,
        progress: -1,
        sent: Vec::new(),
        sent_filter: None,
    };
    with_sessions(|all| all.insert(player, s));
    open_screen(host, player, Screen::Config, MenuReplace::CloseFirst)
}

/// Closes the player's config menus; false when none was open.
pub(crate) fn close(host: &mut dyn ServerHost, player: u128) -> bool {
    let Some(s) = session(player) else { return false };
    match current_menu(&*host, player, s.screen) {
        Some((menu, _)) if menu.close_container(host) => true,
        _ => {
            end(player);
            true
        }
    }
}

/// The player's open menu if it is the session's screen: it and its window.
fn current_menu(host: &dyn Host, player: u128, screen: Screen) -> Option<(MenuRef, i32)> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(screen.id()) {
        return None;
    }
    Some((menu, menu.container_id(host).filter(|w| *w >= 0)?))
}

fn learn(host: &mut dyn ServerHost, player: u128, menu: MenuRef) {
    let Some(window) = menu.container_id(&*host).filter(|w| *w >= 0) else { return };
    update(player, |s| s.window = Some(window));
    restore(host, player, menu);
}

/// The input slot filled from the armor, once.
fn restore(host: &mut dyn ServerHost, player: u128, menu: MenuRef) {
    let Some(s) = session(player).filter(|s| s.screen == Screen::Config && !s.seeded) else { return };
    let Some(armor) = stack_in(host, player, s.host_slot) else { return };
    let card = pending_card(&*host, &armor);
    if put(host, player, menu, card) {
        update(player, |s| s.seeded = true);
    }
}

/// The card slot set to `card`, through its rules.
fn put(host: &mut dyn ServerHost, player: u128, menu: MenuRef, card: Option<ItemStack>) -> bool {
    update(player, |s| s.writing = true);
    let now = menu.slot(&*host, 0).flatten();
    let done = now == card
        || host
            .transaction(|host, tx| {
                let place = ItemPlace::MenuSlot { menu, slot: 0 };
                if let Some(old) = &now
                    && place.extract(host, tx, &ItemResource::of(old), old.count()).unwrap_or(0) != old.count()
                {
                    return Err(());
                }
                if let Some(new) = &card
                    && place.insert(host, tx, &ItemResource::of(new), new.count()).unwrap_or(0) != new.count()
                {
                    return Err(());
                }
                Ok(())
            })
            .is_ok();
    update(player, |s| s.writing = false);
    done
}

// ---- Ticks

fn server_tick(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    let Some((menu, window)) = current_menu(&*host, player, s.screen) else {
        // A deferred open is not there yet.
        if s.window.is_some() || s.waited >= 40 {
            end(player);
        } else {
            update(player, |s| s.waited += 1);
        }
        return;
    };
    if s.window != Some(window) {
        update(player, |s| s.window = Some(window));
        restore(host, player, menu);
    }
    let Some(armor) = piece_in(host, player, s.selected).or_else(|| stack_in(host, player, s.host_slot).filter(|_| false)) else {
        return reselect(host, player, menu, &s);
    };
    if stack_in(host, player, s.host_slot).is_none_or(|h| id_of(&*host, &h).is_none_or(|id| !PIECES.iter().any(|p| p.0 == id))) {
        menu.close_container(host);
        return;
    }
    let held = installed(&armor);
    match s.screen {
        Screen::Config => install_tick(host, player, menu, &s, &held),
        _ if !held.iter().any(|(i, _)| *i == s.card) => {
            open_screen(host, player, Screen::Config, MenuReplace::InPlace);
            return;
        }
        _ => send_filter(host, player, &s, &held),
    }
    let s = session(player).unwrap_or(s);
    let data = data_for(host, player, &s);
    for (i, v) in data.iter().enumerate() {
        if s.sent.get(i) != Some(v) {
            let _ = menu.set_data_slot(host, i, *v);
        }
    }
    update(player, |s| s.sent = data);
}

/// The selected piece is gone: the first worn one, else the menu closes.
fn reselect(host: &mut dyn ServerHost, player: u128, menu: MenuRef, s: &Session) {
    match first_worn(worn(host, player)) {
        Some(i) if s.screen == Screen::Config => update(player, |s| {
            s.selected = i;
            s.progress = -1;
        }),
        Some(_) => {
            open_screen(host, player, Screen::Config, MenuReplace::InPlace);
        }
        None => {
            menu.close_container(host);
        }
    }
}

/// QuantumArmorMenuHost.tick: the input card goes into the selected piece after `INSTALL_TICKS` of progress.
fn install_tick(host: &mut dyn ServerHost, player: u128, menu: MenuRef, s: &Session, held: &[(usize, Installed)]) {
    if !s.seeded {
        return;
    }
    let card = menu.slot(&*host, 0).flatten().and_then(|c| id_of(&*host, &c)).as_deref().and_then(card_of);
    let can = card.is_some_and(|c| can_install(PIECES[s.selected].1, held, c));
    let (progress, done) = step_install(s.progress, can);
    update(player, |s| s.progress = progress);
    let Some(card) = card.filter(|_| done) else { return };
    let slot = PIECES[s.selected].1.slot();
    if edit_piece(host, player, slot, |stack| set_installed(stack, card, Some(Installed::fresh(card)))) {
        if put(host, player, menu, None) {
            save_pending(host, player, s.host_slot, None);
        }
    }
}

/// The filter screens' keys, sent when they change.
fn send_filter(host: &mut dyn ServerHost, player: u128, s: &Session, held: &[(usize, Installed)]) {
    if s.screen == Screen::Num {
        return;
    }
    let Some((_, card)) = held.iter().find(|(i, _)| *i == s.card) else { return };
    let text = filter_text(&card.filter);
    if s.sent_filter.as_deref() == Some(text.as_str()) {
        return;
    }
    let Some(p) = host.player(player) else { return };
    if p.send_payload(host, &PayloadId(NET_FILTER.to_owned()), PayloadBytes(text.clone().into_bytes())).is_ok() {
        update(player, |s| s.sent_filter = Some(text));
    }
}

// ---- Buttons

fn edit_card(host: &mut dyn ServerHost, player: u128, s: &Session, card: usize, f: impl FnOnce(&mut Installed)) -> bool {
    let slot = PIECES[s.selected].1.slot();
    edit_piece(host, player, slot, |stack| {
        if let Some((_, mut now)) = installed(stack).into_iter().find(|(i, _)| *i == card) {
            f(&mut now);
            set_installed(stack, card, Some(now));
        }
    })
}

fn installed_card(host: &mut dyn ServerHost, player: u128, s: &Session, card: usize) -> Option<Installed> {
    installed(&piece_in(host, player, s.selected)?).into_iter().find(|(i, _)| *i == card).map(|(_, c)| c)
}

fn max_amount(host: &dyn Host, key: &AeKey) -> i64 {
    stack_of_key(host, key, 1).and_then(|s| host.max_stack_size(s.item())).map_or(64, i64::from)
}

fn press(host: &mut dyn ServerHost, player: u128, id: i32, carried: Option<&ItemStack>) {
    let (Some(button), Some(s)) = (decode(id), session(player)) else { return };
    if s.window.is_none() || !rate_ok(player) {
        return;
    }
    match (s.screen, button) {
        (Screen::Config, Button::Select(i)) => {
            if piece_in(host, player, i).is_some() {
                update(player, |s| {
                    s.selected = i;
                    s.progress = -1;
                });
                LAST_SELECTED.lock().unwrap_or_else(|e| e.into_inner()).insert(player, i);
            }
        }
        (Screen::Config, Button::Toggle(card)) => {
            edit_card(host, player, &s, card, |c| c.toggle = !c.toggle);
        }
        (Screen::Config, Button::Configure(card)) => {
            if installed_card(host, player, &s, card).is_some()
                && let Some(next) = Screen::of_setting(CARDS[card].setting)
            {
                update(player, |s| s.card = card);
                open_screen(host, player, next, MenuReplace::InPlace);
            }
        }
        (Screen::Config, Button::Uninstall(card)) => {
            let slot = PIECES[s.selected].1.slot();
            let had = installed_card(host, player, &s, card).is_some();
            if had && edit_piece(host, player, slot, |stack| set_installed(stack, card, None))
                && let Some(item) = stack_of_key(&*host, &AeKey::item(CARDS[card].id, "", 0, 0), 1)
            {
                give_back(host, player, item);
            }
        }
        (_, Button::Back) if s.screen != Screen::Config => {
            open_screen(host, player, Screen::Config, MenuReplace::InPlace);
        }
        (Screen::Num | Screen::Magnet, Button::SetValue(v)) => {
            let value = clamp_value(s.card, v);
            edit_card(host, player, &s, s.card, |c| c.value = value);
        }
        (Screen::Magnet, Button::SetExtra(on)) => {
            edit_card(host, player, &s, s.card, |c| c.extra = on);
        }
        (Screen::Filter | Screen::Magnet, Button::FilterLeft(cell) | Button::FilterRight(cell)) => {
            let right = matches!(button, Button::FilterRight(_));
            let Some(card) = installed_card(host, player, &s, s.card) else { return };
            let stock = CARDS[s.card].setting == Setting::Filter && CARDS[s.card].key == "AUTO_STOCK";
            let next = match carried {
                Some(held) => {
                    let key = key_of_stack(&*host, held);
                    Some(filter_set(card.filter, cell, key, 1))
                }
                None if !right => Some(filter_clear(card.filter, cell)),
                None if stock => card.filter.get(cell).map(|(key, amount)| {
                    let step = next_amount(*amount, max_amount(&*host, key));
                    let key = key.clone();
                    filter_set(card.filter.clone(), cell, key, step)
                }),
                None => None,
            };
            if let Some(next) = next {
                edit_card(host, player, &s, s.card, |c| c.filter = next);
            }
        }
        _ => {}
    }
}

// ---- The Part

struct Menus;

#[mod_api::sunrise_part]
impl MenuPart for Menus {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if decode(event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        let carried = event.carried.clone();
        press(event.subject.host(), player, id, carried.as_ref());
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        let player = event.uuid;
        let Some(s) = session(player) else { return Flow::Cancel };
        if stack_in(host, player, s.host_slot).is_none() {
            close(host, player);
            return Flow::Cancel;
        }
        if s.screen == Screen::Config && !s.seeded { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let player = event.uuid;
        let Some(s) = session(player).filter(|s| s.window == Some(event.window)) else { return };
        end(player);
        if s.screen != Screen::Config || !s.seeded {
            return;
        }
        if let Some(card) = event.owned_slots.first().cloned().flatten() {
            give_back(host, player, card);
        }
        save_pending(host, player, s.host_slot, None);
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else { return };
        let Some(s) = session(player).filter(|s| s.screen == Screen::Config && s.seeded && !s.writing) else { return };
        let card = event.context.slot(MenuContainer::Main, 0);
        save_pending(host, player, s.host_slot, card.as_ref());
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.slot != 0 {
            return;
        }
        event.max_stack = event.max_stack.min(1);
        let writing = event.context.player.and_then(session).is_some_and(|s| s.writing);
        let card = id_of(host, event.stack).as_deref().and_then(card_of).is_some();
        event.may_place &= card || writing;
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = session(event.player).is_some();
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for menu in [CONFIG_MENU, NUM_MENU, FILTER_MENU, MAGNET_MENU] {
        r.menu_part(menu, Menus);
    }
    register_server_tick(server_tick);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae as ids;

    fn key(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn menu_json(file: &str) -> mod_api::serde_json::Value {
        let text = match file {
            "config" => include_str!("../../../../data/advanced_ae/sunrise/menu/quantum_armor_config.json"),
            "num" => include_str!("../../../../data/advanced_ae/sunrise/menu/quantum_armor_num_input_config.json"),
            "filter" => include_str!("../../../../data/advanced_ae/sunrise/menu/quantum_armor_filter_config.json"),
            _ => include_str!("../../../../data/advanced_ae/sunrise/menu/quantum_armor_magnet.json"),
        };
        mod_api::serde_json::from_str(text).unwrap()
    }

    #[test]
    fn the_menu_files_declare_what_the_server_sends() {
        let config = menu_json("config");
        assert_eq!(config["slots"], 1);
        assert_eq!(config["owned_slots"], mod_api::serde_json::json!([1]));
        assert_eq!(config["data_slots"], CONFIG_DATA);
        for file in ["num", "filter", "magnet"] {
            let json = menu_json(file);
            assert_eq!(json["slots"], 0, "{file}");
            assert_eq!(json["data_slots"], SUB_DATA, "{file}");
        }
        assert_eq!(menu_json("num")["player_inventory"], false);
        assert!(menu_json("filter").get("player_inventory").is_none() && menu_json("magnet").get("player_inventory").is_none());
    }

    #[test]
    fn every_button_round_trips_and_nothing_else_decodes() {
        let all = [
            Button::Select(0),
            Button::Select(3),
            Button::Toggle(22),
            Button::Configure(9),
            Button::Uninstall(0),
            Button::Back,
            Button::SetValue(0),
            Button::SetValue(100),
            Button::SetExtra(true),
            Button::SetExtra(false),
            Button::FilterLeft(8),
            Button::FilterRight(0),
        ];
        for b in all {
            assert_eq!(decode(encode(b)), Some(b), "{b:?}");
        }
        let ids: std::collections::HashSet<i32> = all.iter().map(|b| encode(*b)).collect();
        assert_eq!(ids.len(), all.len());
        for bad in [-1, 0, 4 << 12 | 23, 1 << 12 | 4, 5 << 12 | 1, 7 << 12 | 2, 8 << 12 | 9, 10 << 12, i32::MAX] {
            assert_eq!(decode(bad), None, "{bad}");
        }
        assert_eq!(decode(encode(Button::SetValue(1 << 20))), Some(Button::SetValue(ARG_MASK)));
    }

    #[test]
    fn a_cards_packed_state_keeps_toggle_and_value() {
        assert_eq!(unpack_card(pack_card(None)), None);
        for (toggle, value) in [(true, 60), (false, 0), (true, 100), (false, 3)] {
            let card = Installed { toggle, value, filter: Vec::new(), extra: false };
            assert_eq!(unpack_card(pack_card(Some(&card))), Some((toggle, value)));
        }
    }

    #[test]
    fn the_config_data_marks_selection_wear_and_cards() {
        let walk = (0, Installed { value: 7, ..Installed::fresh(0) });
        let data = config_data(Some(2), 4, [true, false, true, false], &[walk]);
        assert_eq!(data.len(), CONFIG_DATA);
        assert_eq!((data[D_SELECTED], data[D_PROGRESS], data[D_WORN]), (2, 4, 0b0101));
        assert_eq!(unpack_card(data[D_CARDS]), Some((true, 7)));
        assert!(data[D_CARDS + 1..].iter().all(|d| *d == 0));
        assert_eq!(config_data(None, -1, [false; 4], &[])[D_SELECTED], -1);
        let magnet = Installed { value: 5, extra: false, ..Installed::fresh(9) };
        assert_eq!(sub_data(9, &magnet), [9, 5, 0]);
    }

    #[test]
    fn the_install_bar_fills_in_ten_ticks_and_resets_on_any_change() {
        let mut progress = -1;
        for tick in 0..INSTALL_TICKS {
            let (next, done) = step_install(progress, true);
            assert!(!done, "tick {tick}");
            assert_eq!(next, tick);
            progress = next;
        }
        assert_eq!(step_install(progress, true), (-1, true));
        assert_eq!(step_install(5, false), (-1, false));
        assert_eq!(step_install(-1, true), (0, false));
    }

    #[test]
    fn only_a_card_the_piece_takes_and_lacks_installs() {
        let helmet_card = ids::MAGNET_CARD;
        assert_eq!(card_of(helmet_card), Some(9));
        assert_eq!(card_of(UPGRADE_BASE), None);
        assert_eq!(card_of("minecraft:paper"), None);
        assert!(can_install(Piece::Head, &[], 9));
        assert!(!can_install(Piece::Chest, &[], 9));
        assert!(!can_install(Piece::Head, &[(9, Installed::fresh(9))], 9));
        assert!(can_install(Piece::Feet, &[(9, Installed::fresh(9))], 3));
        for piece in [Piece::Head, Piece::Chest, Piece::Legs, Piece::Feet] {
            assert!(can_install(piece, &[], 20), "the recharging card fits {piece:?}");
        }
    }

    #[test]
    fn values_stay_inside_the_cards_range() {
        let walk = card_of(ids::WALK_SPEED_CARD).unwrap();
        assert_eq!([0, 1, 30, 60, 61, -5].map(|v| clamp_value(walk, v)), [1, 1, 30, 60, 60, 1]);
        let drift = card_of(ids::FLIGHT_DRIFT_CARD).unwrap();
        assert_eq!([0, 100, 101].map(|v| clamp_value(drift, v)), [0, 100, 100]);
        let magnet = card_of(ids::MAGNET_CARD).unwrap();
        assert_eq!([2, 3, 12, 13].map(|v| clamp_value(magnet, v)), [3, 3, 12, 12]);
    }

    #[test]
    fn filter_cells_set_clear_and_close_gaps() {
        let (a, b, c) = (key("a:a"), key("b:b"), key("c:c"));
        let one = filter_set(Vec::new(), 4, a.clone(), 1);
        assert_eq!(one, [(a.clone(), 1)]);
        let two = filter_set(one, 6, b.clone(), 1);
        assert_eq!(two, [(a.clone(), 1), (b.clone(), 1)]);
        assert_eq!(filter_set(two.clone(), 0, c.clone(), 16), [(c.clone(), 16), (b.clone(), 1)]);
        assert_eq!(filter_clear(two.clone(), 0), [(b.clone(), 1)]);
        assert_eq!(filter_clear(two.clone(), 5), two);
        let full: Vec<_> = (0..FILTER_CELLS).map(|i| (key(&format!("t:{i}")), 1)).collect();
        assert_eq!(filter_set(full.clone(), FILTER_CELLS - 1 + 1, a, 1), full);
    }

    #[test]
    fn the_stock_amount_steps_up_to_the_stack_and_wraps() {
        assert_eq!([1, 8, 16, 32, 64].map(|a| next_amount(a, 64)), [8, 16, 32, 64, 1]);
        assert_eq!([1, 8, 16].map(|a| next_amount(a, 16)), [8, 16, 1]);
        assert_eq!(next_amount(1, 1), 1);
        assert_eq!(next_amount(5, 64), 8);
        assert_eq!(next_amount(100, 64), 1);
    }

    #[test]
    fn the_filter_payload_round_trips() {
        let filter = vec![(key("minecraft:dirt"), 1), (key("minecraft:bread"), 64)];
        assert_eq!(decode_filter(&filter_text(&filter)), Some(filter));
        assert_eq!(decode_filter(""), Some(Vec::new()));
        assert_eq!(decode_filter("no tab\n"), None);
        assert_eq!(decode_filter("x\titem:minecraft:dirt\n"), None);
    }

    #[test]
    fn the_first_worn_piece_is_the_highest() {
        assert_eq!(first_worn([false, true, true, false]), Some(1));
        assert_eq!(first_worn([false; 4]), None);
    }

    #[test]
    fn closing_the_hosting_menus_is_idempotent_without_a_session() {
        assert!(!is_open(7));
        end(7);
        assert!(session(7).is_none());
    }

    #[test]
    fn logout_forgets_only_that_players_selected_piece() {
        let (leaver, stayer) = (0xAAE5_3001, 0xAAE5_3002);
        LAST_SELECTED.lock().unwrap().extend([(leaver, 1), (stayer, 2)]);
        crate::addons::advanced_ae::player_logout(leaver);
        let selected = |p| LAST_SELECTED.lock().unwrap().get(&p).copied();
        assert_eq!((selected(leaver), selected(stayer)), (None, Some(2)));
        player_logout(stayer);
        assert_eq!(selected(stayer), None);
    }
}
