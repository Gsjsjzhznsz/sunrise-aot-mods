//! AE2's sub-menus (ISubMenu, ISubMenuHost): CraftAmountMenu, CraftConfirmMenu, PriorityMenu and SetStockAmountMenu,
//! each a server menu of its own that the server opens for the host the player has open (`MenuOpener.open` with the
//! host's locator), and whose Back, Cancel, Start or Set reopens the host's main menu (`returnToMainMenu`,
//! `MenuOpener.returnTo`).
//!
//! The menus are blockless mod menus (`data/ae2/sunrise/menu/<id>.json`, no slots and no inventory, as Java's have
//! none of the player's), opened with `PlayerRef::open_mod_menu` in place of the menu the player has
//! (`MenuReplace::InPlace`: the screen is replaced, the mouse stays). The opening data (`extra`, Java's
//! `NetworkHooks.openScreen` buffer) carries the back tab's icon and the menu's initial data: CraftAmountMenu's key and
//! amount, PriorityMenu's value, SetStockAmountMenu's key, amount and most.
//!
//! The host (Java's MenuLocator) is the player's viewer record (`storage`): a block (a terminal, drive, chest,
//! interface or pattern provider), a cable bus part (its virtual position) or a wireless terminal in a slot
//! (`wireless`). Its record stays while a sub-menu is open (`keeps_host`: the host's menu closing for the sub-menu
//! ends nothing), is checked every tick as Java's sub-menu checks its host (`stillValid`), and ends with the sub-menu
//! when that closes another way (Escape: the whole menu closes, as vanilla's container screens do). The return opens
//! the host's menu again as a use of it does (`devices::open_block_menu`, `bus::queue_part_open`, `wireless::reopen`)
//! and tells the client first (`ae2:submenu` `return`: `fromSubMenu`), so the terminal keeps its search
//! (`screens`, MEStorageScreen.init with isReturnedFromSubScreen).
//!
//! The screens are the four dialogs the port drew over their hosts before: CraftAmountScreen and CraftConfirmScreen
//! (`craft_screens`), PriorityScreen (`priority`) and SetStockAmountScreen (here), each with AESubScreen's back tab.
//! Their actions come on `ae2:craft` as `sub <window> <action>` and are taken only for the open sub-menu's window.

use crate::cells::*;
use crate::core::AeKey;
use crate::crafting::CalculationStrategy;
use crate::craft_screens::{STEPS, button, draw_key, inside};
use crate::screens::{spr, tr};
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// The menu types (Java's `craftamount`, `craftconfirm`, `priority`, `set_stock_amount`).
pub(crate) const CRAFT_AMOUNT: &str = "ae2:craftamount";
pub(crate) const CRAFT_CONFIRM: &str = "ae2:craftconfirm";
pub(crate) const PRIORITY: &str = "ae2:priority";
pub(crate) const SET_STOCK: &str = "ae2:set_stock_amount";
pub(crate) const MENUS: [&str; 4] = [CRAFT_AMOUNT, CRAFT_CONFIRM, PRIORITY, SET_STOCK];
/// Server to client: `return` before the host's menu opens again.
pub(crate) const NET_SUB: &str = "ae2:submenu";
/// AESubScreen.addBackButton's tab (`back` at 154, 0 in craft_amount.json, priority.json, set_stock_amount.json).
const BACK_TAB: [f32; 4] = [154.0, 0.0, 22.0, 22.0];
/// Icon.TAB_BUTTON_BACKGROUND (TabButton's BOX style).
const TAB_SPRITE: [f32; 4] = [160.0, 192.0, 22.0, 22.0];
const TEXT: u32 = 0xFF40_4040;
/// SetStockAmountScreen (set_stock_amount.json): its window, the field, Set.
const STOCK_SIZE: [f32; 2] = [176.0, 107.0];
const STOCK_FIELD: [f32; 4] = [48.0, 55.0, 66.0, 12.0];
const SAVE_BUTTON: [f32; 4] = [120.0, 51.0, 38.0, 20.0];
const FIELD_CHARS: usize = 32;
/// CraftConfirmMenu.openWithCraftingList: a bound on the ingredients one Ctrl + "+" asks for. Java has none, but its
/// list is FillCraftingGridFromRecipePacket's keys of a 3x3 grid's empty cells, so never more than nine; this never cuts.
const LIST_MOST: usize = 9;
/// Ticks a sub-menu may take to install, and a return to reopen the host, before the record is let go.
const SWITCH_TICKS: u32 = 40;

pub(crate) fn is_sub_menu(menu: &str) -> bool {
    MENUS.contains(&menu)
}

// ---- The host and the opening data (pure: unit tested)

/// ISubMenuHost: what a sub-menu returns to.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum MenuHost {
    /// A block's menu, or a cable bus part's (`pos` its virtual position, `util::hosted`); `chest_term`: the ME
    /// chest's own terminal rather than its cell's screen.
    Block { pos: Pos, block: String, chest_term: bool },
    /// A wireless terminal in the player's inventory slot `slot` (ItemPlace::PlayerSlot's numbers).
    Item { slot: i32, item: String },
    /// An item in `slot` crafting on its linked grid (`api::menu::open_craft_amount`): it has no menu to return to.
    Linked { slot: i32, item: String, dim: &'static str, pos: Pos },
}

/// Where returnToMainMenu opens the host's menu again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Block(Pos),
    /// A cable bus cell and the side of its part.
    Part(Pos, usize),
    Item(i32),
    /// No screen.
    Close,
}

impl MenuHost {
    /// ISubMenuHost.getMainMenuIcon: what the back tab shows (the block's or part's item, the terminal item).
    pub(crate) fn icon(&self) -> &str {
        match self {
            MenuHost::Block { chest_term: true, .. } => "ae2:chest",
            MenuHost::Block { block, .. } => block,
            MenuHost::Item { item, .. } | MenuHost::Linked { item, .. } => item,
        }
    }

    pub(crate) fn target(&self) -> Target {
        match self {
            MenuHost::Block { pos, .. } if is_hosted(*pos) => {
                let (cell, side) = host_cell(*pos);
                Target::Part(cell, side)
            }
            MenuHost::Block { pos, .. } => Target::Block(*pos),
            MenuHost::Item { slot, .. } => Target::Item(*slot),
            MenuHost::Linked { .. } => Target::Close,
        }
    }

    /// Whether the host takes the sub-menu: CraftAmountMenu and CraftConfirmMenu need a terminal (MEStorageMenu with
    /// a crafting service: not an ME chest's own), PriorityMenu an IPriorityHost, SetStockAmountMenu an interface or a bus
    /// whose config cells keep amounts.
    pub(crate) fn takes(&self, menu: &str) -> bool {
        match (self, menu) {
            (MenuHost::Item { .. } | MenuHost::Linked { .. }, CRAFT_AMOUNT | CRAFT_CONFIRM) => true,
            (MenuHost::Block { block, chest_term, .. }, CRAFT_AMOUNT | CRAFT_CONFIRM) => !chest_term && crate::storage::is_terminal(block),
            (MenuHost::Block { block, chest_term: false, .. }, PRIORITY) => crate::priority::has_priority(block) || crate::autocraft::is_provider(block),
            (MenuHost::Block { block, .. }, SET_STOCK) => {
                matches!(crate::api::hosts::base_of(block), "ae2:interface" | "ae2:cable_interface")
                    || crate::api::hosts::bus_logic(block).is_some_and(|l| l.config_amounts())
            }
            _ => false,
        }
    }
}

/// A sub-menu's initial data (MenuTypeBuilder's `withInitialData`), with the back tab's icon.
#[derive(Clone, PartialEq)]
pub(crate) enum Body {
    /// CraftAmountMenu.setWhatToCraft.
    Amount { key: AeKey, amount: i64 },
    /// CraftConfirmMenu: its plan comes later (`ae2:plan`).
    Confirm,
    /// PriorityMenu: the host's priority.
    Priority { value: i64 },
    /// SetStockAmountMenu.setWhatToStock: the key, its amount and the most the slot holds.
    Stock { key: AeKey, amount: i64, max: i64 },
}

#[derive(Clone, PartialEq)]
pub(crate) struct Opening {
    pub(crate) icon: String,
    pub(crate) body: Body,
}

impl Opening {
    /// The `extra` bytes: the icon, then the menu's line.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let line = match &self.body {
            Body::Amount { key, amount } => format!("{amount} {}", key_to_string(key)),
            Body::Confirm => String::new(),
            Body::Priority { value } => value.to_string(),
            Body::Stock { key, amount, max } => format!("{amount} {max} {}", key_to_string(key)),
        };
        format!("{}\n{line}", self.icon).into_bytes()
    }

    /// The opening data of `menu`'s screen; None when the bytes aren't its.
    pub(crate) fn decode(menu: &str, extra: &[u8]) -> Option<Opening> {
        let text = std::str::from_utf8(extra).ok()?;
        let (icon, line) = text.split_once('\n')?;
        let body = match menu {
            CRAFT_AMOUNT => {
                let (amount, key) = line.split_once(' ')?;
                Body::Amount { key: key_from_string(key)?, amount: amount.parse().ok()? }
            }
            CRAFT_CONFIRM => Body::Confirm,
            PRIORITY => Body::Priority { value: line.trim().parse().ok()? },
            SET_STOCK => {
                let mut w = line.splitn(3, ' ');
                let amount = w.next()?.parse().ok()?;
                let max = w.next()?.parse().ok()?;
                Body::Stock { key: key_from_string(w.next()?)?, amount, max }
            }
            _ => return None,
        };
        Some(Opening { icon: icon.to_owned(), body })
    }
}

/// SetStockAmountScreen's field for `amount` (NumberEntryType.of: whole items, buckets for a fluid, to the mB).
pub(crate) fn stock_text(key: &AeKey, amount: i64) -> String {
    let unit = key.key_type().amount_per_unit().max(1);
    if unit == 1 {
        return amount.to_string();
    }
    let text = format!("{:.3}", amount as f64 / unit as f64);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The field as an amount, 0 (the slot emptied) to `max`: an expression's value, a fluid's in buckets. None while it
/// isn't one, or below 0 (the widget's minimum).
pub(crate) fn stock_amount(key: &AeKey, text: &str, max: i64) -> Option<i64> {
    let unit = key.key_type().amount_per_unit().max(1);
    let v = crate::mathexpr::value(text.trim())?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    let n = if unit == 1 { v.floor() } else { (v * unit as f64).round() };
    Some((n.min(i64::MAX as f64) as i64).clamp(0, max.max(0)))
}

/// GenericStackInv.getMaxAmount for an interface's config (`useRegisteredCapacities`, no overstacking): an item's
/// stack size, four buckets of a fluid, times the block's stack multiplier.
fn stock_max(host: &dyn Host, block: &str, key: &AeKey) -> i64 {
    crate::parts::stock_limit(host, block, key)
}

/// CraftingCPUCycler (with allowNoSelection, as CraftConfirmMenu sets it): the CPUs the menu may pick, sorted as
/// CraftingCPURecord sorts them (most co-processors, then most storage), each without a name called "#n" by its place,
/// and the one selected (-1: automatic). It lives with the menu on the server, as Java's does.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CpuCycler {
    cpus: Vec<(crate::autocraft::CpuRow, String)>,
    selected: i32,
    sent: bool,
}

impl CpuCycler {
    pub(crate) fn new() -> CpuCycler {
        CpuCycler { cpus: Vec::new(), selected: -1, sent: false }
    }

    /// detectAndSendChanges: whether the matching CPUs differ from the list (or nothing was sent yet), so it has to be
    /// built again.
    pub(crate) fn differs(&self, now: &[crate::autocraft::CpuRow]) -> bool {
        !self.sent || now.len() != self.cpus.len() || now.iter().any(|r| !self.cpus.iter().any(|(c, _)| c.loc == r.loc))
    }

    /// The list built again from the matching CPUs and their own names (the selection keeps its place, as Java's
    /// index does, and falls back to automatic past the end).
    pub(crate) fn rebuild(&mut self, now: Vec<(crate::autocraft::CpuRow, Option<String>)>) {
        self.sent = true;
        let mut cpus = now;
        // Collections.sort with CraftingCPURecord.compareTo (a stable sort).
        cpus.sort_by(|a, b| b.0.co.cmp(&a.0.co).then(b.0.bytes.cmp(&a.0.bytes)));
        self.cpus = cpus.into_iter().enumerate().map(|(i, (row, name))| (row, name.unwrap_or_else(|| format!("#{}", i + 1)))).collect();
        self.settle();
    }

    /// cycleCpu: the next (or previous) CPU, automatic before the first and after the last.
    pub(crate) fn cycle(&mut self, next: bool) {
        self.selected += if next { 1 } else { -1 };
        if self.selected < -1 {
            self.selected = self.cpus.len() as i32 - 1;
        } else if self.selected >= self.cpus.len() as i32 {
            self.selected = -1;
        }
        self.settle();
    }

    /// notifyListener's bound: a selection past the end is automatic.
    fn settle(&mut self) {
        if self.selected >= self.cpus.len() as i32 {
            self.selected = -1;
        }
    }

    /// The selected CPU and its name; None for automatic.
    pub(crate) fn selected(&self) -> Option<&(crate::autocraft::CpuRow, String)> {
        usize::try_from(self.selected).ok().and_then(|i| self.cpus.get(i))
    }

    /// The listener's fields for the screen (`#cpusel`): noCPU, cpuBytesAvail, cpuCoProcessors, cpuName.
    pub(crate) fn sync_line(&self) -> String {
        match self.selected() {
            Some((row, name)) => format!("#cpusel 0 {} {} {name}", row.bytes, row.co),
            None => format!("#cpusel {} 0 0 ", u8::from(self.cpus.is_empty())),
        }
    }
}

// ---- Server

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Asked to open; the menu it replaces closes for it (its host is kept).
    Opening,
    Open,
    /// Returning to the host's menu: this menu's close is the switch.
    Leaving,
}

#[derive(Clone)]
struct Sub {
    menu: &'static str,
    host: MenuHost,
    state: State,
    /// The menu's window, once installed (the screen's messages name it).
    window: Option<i32>,
    /// Ticks in this state.
    ticks: u32,
    /// What to craft and how many (CraftAmountMenu.whatToCraft; CraftConfirmMenu's whatToCraft and amount), or what
    /// SetStockAmountMenu sets.
    key: Option<AeKey>,
    amount: i64,
    /// CraftConfirmMenu.autoCraftingQueue: what Ctrl + "+" asked to craft after this.
    queue: Vec<(AeKey, i64)>,
    /// CraftConfirmMenu.planJob, run once the menu is installed (its plan is sent to its screen).
    plan_due: bool,
    /// CraftConfirmMenu's calculation is in flight (the screen shows Calculating until its plan or error is sent).
    calculating: bool,
    /// SetStockAmountMenu's config slot.
    slot: usize,
    /// CraftConfirmMenu.autoStart (Shift on CraftAmountScreen's Next): start the plan once it is made, if it can run.
    auto_start: bool,
    /// The plan's CalculationStrategy: REPORT_MISSING_ITEMS from CraftAmountMenu, CRAFT_LESS for a Ctrl list and Replan.
    strategy: CalculationStrategy,
    /// CraftConfirmMenu's cpuCycler, and the CPU fields last sent to its screen.
    cpus: CpuCycler,
    cpu_sent: String,
}

impl Sub {
    fn new(menu: &'static str, host: MenuHost) -> Sub {
        Sub {
            menu,
            host,
            state: State::Opening,
            window: None,
            ticks: 0,
            key: None,
            amount: 0,
            queue: Vec::new(),
            plan_due: false,
            calculating: false,
            slot: 0,
            auto_start: false,
            strategy: CalculationStrategy::ReportMissingItems,
            cpus: CpuCycler::new(),
            cpu_sent: String::new(),
        }
    }
}

static SERVER: Mutex<Option<HashMap<u128, Sub>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<u128, Sub>) -> R) -> R {
    let mut g = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn session(player: u128) -> Option<Sub> {
    with(|m| m.get(&player).cloned())
}

fn update(player: u128, f: impl FnOnce(&mut Sub)) {
    with(|m| {
        if let Some(s) = m.get_mut(&player) {
            f(s);
        }
    });
}

fn set_state(player: u128, state: State) {
    update(player, |s| {
        s.state = state;
        s.ticks = 0;
    });
}

pub(crate) fn forget_all() {
    *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn logged_out(player: u128) {
    with(|m| m.remove(&player));
    crate::autocraft::drop_plan(player);
}

/// Whether the player has a sub-menu open (or opening): its host is the one they had open.
pub(crate) fn is_open(player: u128) -> bool {
    session(player).is_some()
}

/// Whether a closing host menu is being replaced by a sub-menu (or one is open): its record stays, as Java's host
/// lives on behind the sub-menu's locator.
pub(crate) fn keeps_host(player: u128) -> bool {
    is_open(player)
}

fn menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|n| n.as_str() == id))
}

/// The host the player has open now (their viewer record): a wireless terminal's item, else the block or part.
fn current_host(host: &dyn Host, player: u128) -> Option<MenuHost> {
    let (dim, pos, block, chest_term, remote) = crate::storage::viewer_host(player)?;
    if dim != host.dimension() {
        return None;
    }
    if remote {
        let (slot, item, _) = crate::wireless::sub_host(host, player)?;
        return Some(MenuHost::Item { slot, item: item.to_owned() });
    }
    Some(MenuHost::Block { pos, block, chest_term })
}

fn title(menu: &str) -> Text {
    match menu {
        CRAFT_CONFIRM => Text::translate("gui.ae2.CraftingPlan", vec![Text::literal("")]),
        PRIORITY => Text::translate("gui.ae2.Priority", Vec::new()),
        _ => Text::translate("gui.ae2.SelectAmount", Vec::new()),
    }
}

/// MenuOpener.open(type, player, locator): `sub`'s menu in place of the one the player has (their host's, or another
/// sub-menu's), with its opening data. A refused open (a click in progress, the player gone) leaves the old menu
/// and its record as they were.
fn open(host: &mut dyn ServerHost, player: u128, mut sub: Sub, body: Body) -> bool {
    let Some(key) = menu_key(&*host, sub.menu) else {
        debug(&format!("submenu: no menu type {}", sub.menu));
        return false;
    };
    let mut request = ModMenuOpen::new(key, title(sub.menu));
    request.extra = Opening { icon: sub.host.icon().to_owned(), body }.encode();
    request.replace = MenuReplace::InPlace;
    if let MenuHost::Item { .. } = sub.host {
        request.opening_hand = crate::wireless::sub_host(&*host, player).and_then(|h| h.2);
    }
    sub.state = State::Opening;
    sub.window = None;
    sub.ticks = 0;
    let menu = sub.menu;
    let before = with(|m| m.insert(player, sub));
    let opened = match host.player(player) {
        Some(p) => p.open_mod_menu(host, request),
        None => Ok(None),
    };
    match opened {
        Ok(Some(_)) => {
            debug(&format!("submenu: {player:x} opening {menu}"));
            true
        }
        other => {
            debug(&format!("submenu: {menu} not opened for {player:x} (refused: {})", other.is_err()));
            with(|m| match before {
                Some(b) => m.insert(player, b),
                None => m.remove(&player),
            });
            false
        }
    }
}

/// `player_container_open`: a sub-menu installed.
pub(crate) fn container_open(player: u128, menu: &str, window: Option<i32>) {
    update(player, |s| {
        if s.state == State::Opening && s.menu == menu {
            s.state = State::Open;
            s.ticks = 0;
            s.window = window.filter(|w| *w > 0);
        }
    });
}

/// ISubMenuHost.returnToMainMenu: the host's menu opens again in place of the sub-menu. The client is told first
/// (`fromSubMenu`); a host that can't open any more closes the sub-menu instead.
fn return_to_main(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    if s.host.target() == Target::Close {
        close(host, player);
        return;
    }
    set_state(player, State::Leaving);
    let _ = send_to_player(host, player, NET_SUB, b"return");
    let opened = match (s.host.target(), &s.host) {
        (Target::Block(pos), MenuHost::Block { block, chest_term, .. }) => {
            let there = here(&*host).map(|l| crate::net::block_id(&*host, l, pos));
            there.as_deref() == Some(block.as_str()) && crate::devices::open_block_menu(host, player, pos, block, *chest_term, true)
        }
        (Target::Part(cell, side), _) => crate::bus::queue_part_open(host, player, cell, side),
        (Target::Item(slot), _) => crate::wireless::reopen(host, player, slot),
        _ => false,
    };
    debug(&format!("submenu: {player:x} back to {} ({opened})", s.host.icon()));
    if !opened {
        set_state(player, State::Open);
        close(host, player);
    }
}

/// Closes the open sub-menu (its host's check failed): its removal ends the host's record.
pub(crate) fn close(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    let menu = host.player(player).and_then(|p| p.container_menu(&*host));
    if let Some(m) = menu
        && m.kind(&*host).flatten().as_deref() == Some(s.menu)
        && m.close_container(host)
    {
        return;
    }
    with(|m| m.remove(&player));
    end_host(host, player, &s);
}

/// The sub-menu closed another way than back to its host (Escape, a failed check): the host's record ends, as its
/// own menu's close would have ended it.
fn end_host(host: &mut dyn ServerHost, player: u128, s: &Sub) {
    crate::autocraft::drop_plan(player);
    match s.host {
        MenuHost::Block { .. } => crate::storage::closed(player),
        MenuHost::Item { .. } => crate::wireless::sub_ended(host, player),
        MenuHost::Linked { .. } => {}
    }
    debug(&format!("submenu: {player:x}'s {} closed, host {} let go", s.menu, s.host.icon()));
}

/// MenuPart::menu_removed for a sub-menu: the next sub-menu's or the host's open replaces it (nothing ends), or it
/// closed (the host's record ends).
fn removed(host: &mut dyn ServerHost, player: u128, menu: &str, window: i32) {
    let Some(s) = session(player) else { return };
    if s.state == State::Opening || (s.state == State::Open && (s.menu != menu || s.window.is_some_and(|w| w != window))) {
        return;
    }
    with(|m| m.remove(&player));
    if s.state == State::Open {
        end_host(host, player, &s);
    }
}

/// Every tick: the install learnt (when no open was heard), the host checked (Java's sub-menus check their host as
/// its own menu does: the block in reach, the wireless terminal's item, power and range in `wireless`), and
/// CraftConfirmMenu's plan made once it is open.
pub(crate) fn player_tick(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    update(player, |x| x.ticks += 1);
    match s.state {
        State::Opening => {
            let menu = host.player(player).and_then(|p| p.container_menu(&*host));
            if let Some(m) = menu
                && m.kind(&*host).flatten().as_deref() == Some(s.menu)
            {
                container_open(player, s.menu, m.container_id(&*host));
            } else if s.ticks > SWITCH_TICKS {
                // Never installed (refused at its commit): the old menu stayed, with its own record.
                debug(&format!("submenu: {player:x}'s {} never opened", s.menu));
                with(|m| m.remove(&player));
            }
            return;
        }
        State::Leaving => {
            if s.ticks > SWITCH_TICKS {
                set_state(player, State::Open);
                close(host, player);
            }
            return;
        }
        State::Open => {}
    }
    let alive = match s.host {
        MenuHost::Block { .. } => crate::storage::viewer_alive(&*host, player),
        MenuHost::Item { .. } => crate::wireless::session_ok(player),
        MenuHost::Linked { slot, ref item, dim, pos } => {
            crate::api::wireless::linked_node(&*host, &(dim.to_owned(), pos)).is_some()
                && ItemPlace::PlayerSlot { player, slot }.stack_owned(host).is_some_and(|st| sid(&st) == item)
        }
    };
    if !alive {
        close(host, player);
        return;
    }
    if s.menu == CRAFT_CONFIRM {
        confirm_tick(host, player, &s);
    }
}

/// CraftConfirmMenu.broadcastChanges: the plan begun once the menu is open (planJob) and sent when its calculation is
/// done (started at once with autoStart when it can run), and the CPU list kept up to date with the selection's fields
/// sent as they change (the cycler's detectAndSendChanges, @GuiSync).
fn confirm_tick(host: &mut dyn ServerHost, player: u128, s: &Sub) {
    let mut calculating = s.calculating;
    let mut reply = None;
    if s.plan_due
        && let Some(key) = s.key.clone()
    {
        update(player, |x| x.plan_due = false);
        // planJob: an earlier job cancelled, its result gone (a failed plan leaves none to start).
        crate::autocraft::drop_plan(player);
        match crate::autocraft::begin_plan(host, player, &key, s.amount, s.strategy) {
            Ok(()) => calculating = true,
            Err(e) => reply = Some(format!("#error other {e}")),
        }
    }
    if calculating
        && let Some(result) = crate::autocraft::poll_plan(player)
    {
        calculating = false;
        reply = Some(result.unwrap_or_else(|e| format!("#error other {e}")));
    }
    update(player, |x| x.calculating = calculating);
    if let Some(reply) = reply {
        debug(&format!("submenu: plan x{}: {}", s.amount, reply.lines().next().unwrap_or("")));
        let refused = if s.auto_start && crate::autocraft::plan_state(player).is_some_and(|(simulation, _)| !simulation) {
            update(player, |x| x.auto_start = false);
            match start_job(host, player, s) {
                Ok(()) => return,
                Err(e) => e,
            }
        } else {
            None
        };
        let _ = send_to_player(host, player, crate::autocraft::NET_PLAN, reply.as_bytes());
        // An autoStart refused: its error over the plan (Java shows the error alone, the plan never sent).
        if let Some(e) = refused {
            send_error(host, player, &e);
        }
    }
    let bytes = crate::autocraft::plan_state(player).map(|(_, b)| b);
    let rows = crate::autocraft::confirm_cpus(&*host, player, bytes);
    if s.cpus.differs(&rows) {
        let named: Vec<_> = rows.into_iter().map(|r| {
            let name = crate::autocraft::cpu_name(&*host, r.loc).map(|n| n.chars().map(|c| if c.is_control() { ' ' } else { c }).take(64).collect());
            (r, name)
        }).collect();
        update(player, |x| x.cpus.rebuild(named));
    }
    send_cpu(host, player);
}

/// The selected CPU's fields to the screen, when they changed since last sent.
fn send_cpu(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    let line = s.cpus.sync_line();
    if line != s.cpu_sent {
        let _ = send_to_player(host, player, crate::autocraft::NET_PLAN, line.as_bytes());
        update(player, |x| x.cpu_sent = line);
    }
}

/// CraftConfirmMenu.startJob: only with a plan that can run (else nothing: Err(None)); on the selected CPU (automatic:
/// none picked). Started, it goes on to the next of a list or back to the host; refused, the submit error for the
/// screen (submitError: CraftErrorScreen).
fn start_job(host: &mut dyn ServerHost, player: u128, s: &Sub) -> Result<(), Option<crate::autocraft::StartError>> {
    if !crate::autocraft::plan_state(player).is_some_and(|(simulation, _)| !simulation) {
        return Err(None);
    }
    let chosen = s.cpus.selected().map_or(0, |(row, _)| row.number);
    match crate::autocraft::start(host, player, chosen) {
        Ok(n) => {
            let _ = send_to_player(host, player, crate::autocraft::NET_PLAN, format!("#started {n}").as_bytes());
            next_or_main(host, player, s);
            Ok(())
        }
        Err(e) => {
            debug(&format!("submenu: start refused: {e:?}"));
            Err(Some(e))
        }
    }
}

fn send_error(host: &mut dyn ServerHost, player: u128, e: &crate::autocraft::StartError) {
    let _ = send_to_player(host, player, crate::autocraft::NET_PLAN, format!("#error {}", e.encode()).as_bytes());
}

/// CraftConfirmMenu for `key` x `amount` (planned with `strategy` once it is open, started then with `auto_start`),
/// the rest of a list after it.
fn open_confirm(host: &mut dyn ServerHost, player: u128, menu_host: MenuHost, (key, amount): (AeKey, i64), queue: Vec<(AeKey, i64)>, strategy: CalculationStrategy, auto_start: bool) -> bool {
    let mut sub = Sub::new(CRAFT_CONFIRM, menu_host);
    sub.key = Some(key);
    sub.amount = amount.clamp(1, i64::from(i32::MAX));
    sub.queue = queue;
    sub.plan_due = true;
    sub.strategy = strategy;
    sub.auto_start = auto_start;
    open(host, player, sub, Body::Confirm)
}

fn open_amount(host: &mut dyn ServerHost, player: u128, menu_host: MenuHost, key: AeKey, amount: i64) -> bool {
    let amount = amount.clamp(1, i64::from(i32::MAX));
    let mut sub = Sub::new(CRAFT_AMOUNT, menu_host);
    sub.key = Some(key.clone());
    sub.amount = amount;
    open(host, player, sub, Body::Amount { key, amount })
}

/// The linked grid the player's open sub-menu crafts on, when an item opened it.
pub(crate) fn linked_grid(player: u128) -> Option<(&'static str, Pos)> {
    match session(player)?.host {
        MenuHost::Linked { dim, pos, .. } => Some((dim, pos)),
        _ => None,
    }
}

/// CraftAmountMenu.open with MenuLocators.forInventorySlot, crafting on the grid of `grid`.
pub(crate) fn open_linked_amount(host: &mut dyn ServerHost, player: u128, slot: i32, grid: (&'static str, Pos), key: AeKey) -> bool {
    ids(&*host);
    if is_open(player) {
        return false;
    }
    let Some(stack) = ItemPlace::PlayerSlot { player, slot }.stack_owned(host) else { return false };
    // Closed first: a menu replaced under an open sub-menu would keep its host's record (`keeps_host`).
    if let Some(menu) = host.player(player).and_then(|p| p.container_menu(&*host))
        && menu.container_id(&*host).is_some_and(|w| w > 0)
    {
        menu.close_container(host);
    }
    let amount = initial_amount(&key);
    open_amount(host, player, MenuHost::Linked { slot, item: sid(&stack).to_owned(), dim: grid.0, pos: grid.1 }, key, amount)
}

/// CraftConfirmMenu.openWithCraftingList (Ctrl with JEI's "+" on a crafting terminal): the first ingredient's plan,
/// the others after it.
pub(crate) fn open_confirm_list(host: &mut dyn ServerHost, player: u128, mut list: Vec<(AeKey, i64)>) {
    if is_open(player) || list.is_empty() {
        return;
    }
    let Some(h) = current_host(&*host, player).filter(|h| h.takes(CRAFT_CONFIRM)) else { return };
    list.truncate(LIST_MOST);
    let (key, amount) = list.remove(0);
    // "Use CRAFT_LESS to still try to partially craft the ingredients."
    open_confirm(host, player, h, (key, amount), list, CalculationStrategy::CraftLess, false);
}

/// `subopen <what> ...` from a host's screen: `amount <entry>` (MEStorageMenu's AUTO_CRAFT on a terminal entry:
/// CraftAmountMenu.open), `priority` (the priority tab), `stock <config slot>` (InterfaceMenu.openSetAmountMenu).
pub(crate) fn open_message<'a>(host: &mut dyn ServerHost, player: u128, words: &mut impl Iterator<Item = &'a str>) {
    if is_open(player) {
        return;
    }
    let Some(h) = current_host(&*host, player) else { return };
    match words.next() {
        Some("amount") if h.takes(CRAFT_AMOUNT) => {
            let Some(key) = words.next().and_then(|w| w.parse().ok()).and_then(|i| crate::storage::viewer_key(player, i)) else { return };
            let amount = initial_amount(&key);
            open_amount(host, player, h, key, amount);
        }
        Some("priority") if h.takes(PRIORITY) => {
            let MenuHost::Block { pos, .. } = &h else { return };
            let Some(nbt) = here(&*host).and_then(|l| crate::bus::nbt_at(&*host, l, *pos)) else { return };
            let value = nbt_i64(&nbt, "priority").clamp(i64::from(i32::MIN), i64::from(i32::MAX));
            open(host, player, Sub::new(PRIORITY, h), Body::Priority { value });
        }
        Some("stock") if h.takes(SET_STOCK) => {
            let MenuHost::Block { pos, block, .. } = &h else { return };
            let n = stock_cells(block);
            let Some(slot) = words.next().and_then(|w| w.parse::<usize>().ok()).filter(|s| *s < n) else { return };
            let Some(nbt) = here(&*host).and_then(|l| crate::bus::nbt_at(&*host, l, *pos)) else { return };
            let Some((key, amount)) = crate::parts::ghosts(&nbt, n).into_iter().nth(slot).flatten() else { return };
            let max = stock_max(&*host, block, &key);
            let mut sub = Sub::new(SET_STOCK, h);
            sub.key = Some(key.clone());
            sub.slot = slot;
            open(host, player, sub, Body::Stock { key, amount: amount.min(max), max });
        }
        _ => {}
    }
}

/// `sub <window> <action> ...` from the open sub-menu's screen.
pub(crate) fn message<'a>(host: &mut dyn ServerHost, player: u128, words: &mut impl Iterator<Item = &'a str>) {
    let Some(window) = words.next().and_then(|w| w.parse::<i32>().ok()) else { return };
    let Some(s) = session(player) else { return };
    if s.state != State::Open || s.window.is_some_and(|w| w != window) {
        debug(&format!("submenu: {player:x}'s message for window {window} dropped ({:?} {:?})", s.state, s.window));
        return;
    }
    let action = words.next();
    let arg = words.next();
    let number = arg.and_then(|w| w.parse::<i64>().ok());
    match (s.menu, action) {
        // AESubScreen.goBack: SwitchGuisPacket.returnToParentMenu.
        (CRAFT_AMOUNT | PRIORITY | SET_STOCK, Some("back")) => return_to_main(host, player),
        // CraftAmountMenu.confirm(amount, craftMissingAmount, autoStart): with "=", only what the network lacks of the
        // amount; CraftConfirmMenu with it, or back to the host for none.
        (CRAFT_AMOUNT, Some("next")) => {
            let Some(key) = s.key.clone() else { return };
            let missing = words.next() == Some("1");
            let auto_start = words.next() == Some("1");
            let mut amount = number.unwrap_or(0).min(i64::from(i32::MAX));
            if missing && let Some(stored) = crate::autocraft::stored_amount(host, player, &key) {
                amount = craft_missing(amount, stored);
            }
            if amount > 0 {
                open_confirm(host, player, s.host.clone(), (key, amount), Vec::new(), CalculationStrategy::ReportMissingItems, auto_start);
            } else {
                return_to_main(host, player);
            }
        }
        // CraftConfirmMenu.startJob (Start, Enter, CraftErrorScreen's Retry).
        (CRAFT_CONFIRM, Some("start")) => {
            if let Err(Some(e)) = start_job(host, player, &s) {
                send_error(host, player, &e);
            }
        }
        // CraftConfirmMenu.cycleSelectedCPU (the CPU button; right click: back).
        (CRAFT_CONFIRM, Some("cpu")) => {
            update(player, |x| x.cpus.cycle(arg != Some("prev")));
            send_cpu(host, player);
        }
        // CraftConfirmMenu.replan (CraftErrorScreen's Replan): the same request with CRAFT_LESS, its plan sent anew.
        (CRAFT_CONFIRM, Some("replan")) => {
            if s.key.is_some() {
                update(player, |x| {
                    x.plan_due = true;
                    x.strategy = CalculationStrategy::CraftLess;
                });
            } else {
                return_to_main(host, player);
            }
        }
        // CraftConfirmMenu.goBack: the next of a list, else CraftAmountMenu with this request, else the host.
        (CRAFT_CONFIRM, Some("cancel")) => {
            crate::autocraft::drop_plan(player);
            if !s.queue.is_empty() {
                next_or_main(host, player, &s);
            } else if let Some(key) = s.key.clone() {
                open_amount(host, player, s.host.clone(), key, s.amount);
            } else {
                return_to_main(host, player);
            }
        }
        // PriorityMenu.setPriority (each value the screen's field reads).
        (PRIORITY, Some("prio")) => {
            let (Some(v), MenuHost::Block { pos, block, .. }) = (number, &s.host) else { return };
            set_priority(host, *pos, block, v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)));
        }
        // SetStockAmountMenu.confirm: the slot's amount (none at 0), then back to the interface.
        (SET_STOCK, Some("set")) => {
            if let (Some(n), Some(key), MenuHost::Block { pos, block, .. }) = (number, s.key.as_ref(), &s.host) {
                set_stock(host, *pos, block, s.slot, key, n);
            }
            return_to_main(host, player);
        }
        _ => {}
    }
}

/// CraftAmountMenu's amount when a terminal opens it (MEStorageMenu: `CraftAmountMenu.open(player, locator,
/// clickedKey, clickedKey.getAmountPerUnit())`): one item, one bucket (1000 mB) of a fluid.
pub(crate) fn initial_amount(key: &AeKey) -> i64 {
    key.key_type().amount_per_unit()
}

/// CraftAmountMenu.confirm's craftMissingAmount: what is stored (at most Integer.MAX_VALUE) counts against the amount;
/// none is left to craft when it already covers it.
pub(crate) fn craft_missing(amount: i64, stored: i64) -> i64 {
    let existing = stored.min(i64::from(i32::MAX));
    if existing > amount { 0 } else { amount - existing }
}

/// After a started job: CraftConfirmMenu for the next ingredient of a list, else back to the host.
fn next_or_main(host: &mut dyn ServerHost, player: u128, s: &Sub) {
    let mut queue = s.queue.clone();
    if queue.is_empty() {
        return_to_main(host, player);
        return;
    }
    let (key, amount) = queue.remove(0);
    if !open_confirm(host, player, s.host.clone(), (key, amount), queue, CalculationStrategy::CraftLess, false) {
        return_to_main(host, player);
    }
}

/// IPriorityHost.setPriority: the block's (or hosted part's) saved priority; a drive's or chest's cells mount again
/// with it.
fn set_priority(host: &mut dyn ServerHost, pos: Pos, block: &str, value: i64) {
    let Some(level) = here(&*host) else { return };
    let Some(mut nbt) = crate::bus::nbt_at(&*host, level, pos) else { return };
    if nbt_i64(&nbt, "priority") == value {
        return;
    }
    set_nbt_i64(&mut nbt, "priority", value);
    if !crate::bus::set_nbt_at(host, level, pos, nbt) {
        debug(&format!("submenu: priority of {block} at {pos:?} not written"));
        return;
    }
    if matches!(crate::api::hosts::base_of(block), "ae2:drive" | "ae2:chest") {
        crate::storage::remount(host.dimension());
    }
}

/// The config cells a SetStockAmountMenu slot may name: an interface's slots, a bus's cells.
fn stock_cells(block: &str) -> usize {
    match crate::parts::kind(block) {
        Some(crate::parts::Kind::Interface) | None => crate::api::hosts::interface_slots(block),
        Some(_) => crate::parts::config_cells(block, &crate::util::Fields::default()).0,
    }
}

/// SetStockAmountMenu.confirm: only while the slot still holds that key (the config may have changed), at most what
/// the slot holds, emptied at 0.
fn set_stock(host: &mut dyn ServerHost, pos: Pos, block: &str, slot: usize, key: &AeKey, amount: i64) {
    let Some(level) = here(&*host) else { return };
    let Some(mut nbt) = crate::bus::nbt_at(&*host, level, pos) else { return };
    let count = stock_cells(block);
    let amount = amount.min(stock_max(&*host, block, key));
    if !apply_stock_edit(&mut nbt, count, slot, key, amount) {
        return;
    }
    if !crate::bus::set_nbt_at(host, level, pos, nbt) {
        debug(&format!("submenu: stock of slot {slot} at {pos:?} not written"));
    }
}

fn apply_stock_edit(nbt: &mut Compound, count: usize, slot: usize, key: &AeKey, amount: i64) -> bool {
    let mut cells = crate::parts::ghosts(nbt, count);
    if cells.get(slot).and_then(|c| c.as_ref()).map(|c| &c.0) != Some(key) {
        return false;
    }
    cells[slot] = (amount > 0).then(|| (key.clone(), amount));
    crate::parts::set_ghosts(nbt, &cells);
    true
}

/// The sub-menus' Part: their removal and still-valid check (their host's checks are `player_tick`'s).
pub(crate) struct SubMenus;

#[mod_api::sunrise_part]
impl MenuPart for SubMenus {
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        removed(host, event.uuid, event.menu, event.window);
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = is_open(event.player);
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for menu in MENUS {
        r.menu_part(menu, SubMenus);
        if let Err(e) = r.register_menu_screen(menu, std::sync::Arc::new(menu_screen)) {
            debug(&format!("screens: {menu}: {e}"));
        }
    }
}

// ---- Client

#[derive(Default)]
struct Ui {
    /// The open sub-menu's window and the back tab's icon.
    window: i32,
    icon: String,
    /// SetStockAmountScreen: the key, the field, the most.
    stock: Option<(AeKey, String, i64)>,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    let mut g = UI.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Ui::default))
}

/// An action of the open sub-menu's screen, for the server at the next client tick (`sub <window> <action>`).
pub(crate) fn send(action: &str) {
    let window = with_ui(|u| u.window);
    crate::craft_screens::send(format!("sub {window} {action}"));
}

pub(crate) fn from_server(channel: &str, data: &[u8]) -> bool {
    if channel != NET_SUB {
        return false;
    }
    if data == b"return" {
        crate::screens::returning();
    }
    true
}

fn size(menu: &str) -> [f32; 2] {
    match menu {
        CRAFT_AMOUNT => crate::craft_screens::AMOUNT_SIZE,
        CRAFT_CONFIRM => crate::craft_screens::CONFIRM_SIZE,
        PRIORITY => crate::priority::SIZE,
        _ => STOCK_SIZE,
    }
}

fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let menu: &'static str = MENUS.iter().copied().find(|m| *m == open.menu)?;
    let Some(opening) = Opening::decode(menu, open.extra) else {
        debug(&format!("screens: {menu}: no opening data"));
        return None;
    };
    with_ui(|u| {
        u.window = open.window;
        u.icon = opening.icon.clone();
        u.stock = None;
    });
    match opening.body {
        Body::Amount { key, amount } => crate::craft_screens::open_amount(key, amount),
        Body::Confirm => crate::craft_screens::open_confirm(),
        Body::Priority { value } => crate::priority::open_sub(value),
        Body::Stock { key, amount, max } => with_ui(|u| u.stock = Some((key.clone(), stock_text(&key, amount), max))),
    }
    let [width, height] = size(menu);
    let layout = MenuScreenLayout { width, height, slots: Vec::new(), inventory_y: 0.0, inventory_x: 0.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() };
    let icon = opening.icon;
    let tip_icon = icon.clone();
    Some(
        MenuScreen::new(layout)
            .with_draw(move |host, frame, d| draw(host, menu, &icon, d, frame.origin))
            .with_click(move |host, frame, right| click(host, menu, frame.at, right).then_some(crate::screens::CLIENT_ONLY))
            .with_tooltip(move |host, frame, _slot, lines| {
                if !lines.is_empty() {
                    return;
                }
                let mut own: Vec<String> = Vec::new();
                if menu != CRAFT_CONFIRM && inside(frame.at, BACK_TAB) {
                    own.push(item_name(host, &tip_icon));
                } else if menu == CRAFT_CONFIRM {
                    crate::craft_screens::confirm_tooltip(host, frame.at, &mut own);
                }
                lines.extend(own.into_iter().map(|l| (Text::literal(l.trim_start_matches("§7")), u32::MAX)));
            }),
    )
}

/// The icon's name (TabButton's label: the icon's hover name).
fn item_name(host: &dyn ClientHost, id: &str) -> String {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    host.translate(&format!("item.ae2.{path}")).or_else(|| host.translate(&format!("block.ae2.{path}"))).unwrap_or_else(|| id.to_owned())
}

fn draw(host: &dyn ClientHost, menu: &str, icon: &str, d: &mut dyn DrawContext, o: [f32; 2]) {
    match menu {
        CRAFT_AMOUNT => crate::craft_screens::draw_amount(host, d, o),
        CRAFT_CONFIRM => crate::craft_screens::draw_confirm(host, d, o),
        PRIORITY => crate::priority::draw_sub(host, d, o),
        _ => draw_stock(host, d, o),
    }
    // AESubScreen.addBackButton (CraftConfirmScreen has Cancel instead).
    if menu != CRAFT_CONFIRM {
        spr(d, "ae2:gui/states", o, [BACK_TAB[0], BACK_TAB[1]], TAB_SPRITE);
        if let Some(st) = new_stack(host, icon, 1) {
            d.gui_draw_item_with(&st, [o[0] + BACK_TAB[0] + 3.0, o[1] + BACK_TAB[1] + 3.0], None);
        }
    }
}

/// A press off the slots: the back tab, else the screen's own widgets. True when taken.
fn click(host: &dyn ClientHost, menu: &str, at: [f32; 2], right: bool) -> bool {
    if menu != CRAFT_CONFIRM && inside(at, BACK_TAB) {
        send("back");
        return true;
    }
    match menu {
        CRAFT_AMOUNT => crate::craft_screens::amount_click(host, at),
        CRAFT_CONFIRM => crate::craft_screens::confirm_click(at, right),
        PRIORITY => crate::priority::sub_click(at),
        _ => stock_click(at),
    }
}

/// Keys on a sub-menu's screen (its field has them; Escape closes the menu, as vanilla's container screens do).
pub(crate) fn key(host: &dyn ClientHost, screen: &ScreenView<'_>, key: &str) -> bool {
    match screen.menu {
        Some(CRAFT_AMOUNT) => crate::craft_screens::amount_key(host, key),
        Some(CRAFT_CONFIRM) => crate::craft_screens::confirm_key(key),
        Some(PRIORITY) => crate::priority::sub_key(key),
        Some(SET_STOCK) => stock_key(key),
        _ => false,
    }
}

pub(crate) fn typed(screen: &ScreenView<'_>, ch: char) -> bool {
    match screen.menu {
        Some(CRAFT_AMOUNT) => crate::craft_screens::amount_typed(ch),
        Some(PRIORITY) => crate::priority::sub_typed(ch),
        Some(SET_STOCK) => stock_typed(ch),
        _ => false,
    }
}

pub(crate) fn scrolled(screen: &ScreenView<'_>, dy: f64) -> bool {
    match screen.menu {
        Some(CRAFT_CONFIRM) => crate::craft_screens::confirm_scrolled(dy),
        Some(CRAFT_AMOUNT) => crate::craft_screens::amount_scrolled([screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]], dy),
        Some(m) => is_sub_menu(m),
        None => false,
    }
}

// ---- SetStockAmountScreen

fn draw_stock(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let Some((key, text, max)) = with_ui(|u| u.stock.clone()) else { return };
    spr(d, "ae2:gui/craft_amt", o, [0.0, 0.0], [0.0, 0.0, STOCK_SIZE[0], STOCK_SIZE[1]]);
    d.text(&tr(host, "gui.ae2.SelectAmount", "Select Amount"), [o[0] + 8.0, o[1] + 6.0], TEXT, false);
    for (x, w, n) in STEPS {
        button(d, [o[0] + x, o[1] + 30.0, w, 20.0], &format!("+{n}"), true);
        button(d, [o[0] + x, o[1] + 72.0, w, 20.0], &format!("-{n}"), true);
    }
    let [fx, fy, fw, fh] = STOCK_FIELD;
    d.fill([o[0] + fx - 1.0, o[1] + fy - 1.0, fw + 2.0, fh + 2.0], 0xFFFF_FFFF);
    d.fill([o[0] + fx, o[1] + fy, fw, fh], 0xFF00_0000);
    let valid = stock_amount(&key, &text, max).is_some();
    d.text(&format!("{text}_"), [o[0] + fx + 2.0, o[1] + fy + 2.0], if valid { 0xFFFF_FFFF } else { 0xFFFF_6060 }, false);
    draw_key(host, d, &key, [o[0] + 23.0, o[1] + 53.0], None);
    button(d, [o[0] + SAVE_BUTTON[0], o[1] + SAVE_BUTTON[1], SAVE_BUTTON[2], SAVE_BUTTON[3]], &tr(host, "gui.ae2.Set", "Set"), valid);
}

/// The steps (in the field's unit: items, or buckets of a fluid) and Set.
fn stock_click(at: [f32; 2]) -> bool {
    let Some((key, text, max)) = with_ui(|u| u.stock.clone()) else { return false };
    if inside(at, SAVE_BUTTON) {
        stock_confirm();
        return true;
    }
    let unit = key.key_type().amount_per_unit().max(1);
    let now = stock_amount(&key, &text, max).unwrap_or(0);
    for (x, w, step) in STEPS {
        for (row, sign) in [(30.0, 1), (72.0, -1)] {
            if inside(at, [x, row, w, 20.0]) {
                let n = now.saturating_add(sign * step * unit).clamp(0, max.max(0));
                with_ui(|u| {
                    if let Some(s) = u.stock.as_mut() {
                        s.1 = stock_text(&key, n);
                    }
                });
                return true;
            }
        }
    }
    inside(at, [0.0, 0.0, STOCK_SIZE[0], STOCK_SIZE[1]])
}

/// SetStockAmountScreen.confirm: the field's amount, when it reads as one.
fn stock_confirm() {
    let Some((key, text, max)) = with_ui(|u| u.stock.clone()) else { return };
    if let Some(n) = stock_amount(&key, &text, max) {
        send(&format!("set {n}"));
    }
}

fn stock_key(key: &str) -> bool {
    match key {
        "key.keyboard.escape" => return false,
        "key.keyboard.backspace" => with_ui(|u| {
            if let Some(s) = u.stock.as_mut() {
                s.1.pop();
            }
        }),
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => stock_confirm(),
        _ => {}
    }
    true
}

fn stock_typed(ch: char) -> bool {
    with_ui(|u| {
        if let Some(s) = u.stock.as_mut()
            && crate::mathexpr::allowed(ch)
            && s.1.len() < FIELD_CHARS
        {
            if s.1 == "0" {
                s.1.clear();
            }
            s.1.push(ch);
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn row(n: usize, bytes: i64, co: i64) -> crate::autocraft::CpuRow {
        crate::autocraft::CpuRow { loc: ("minecraft:overworld", [n as i32, 0, 0]), number: n, bytes, co }
    }

    #[test]
    fn a_linked_host_crafts_and_returns_to_no_screen() {
        let linked = MenuHost::Linked { slot: 103, item: "test:helmet".to_owned(), dim: "minecraft:the_nether", pos: [1, 2, 3] };
        assert!(linked.takes(CRAFT_AMOUNT) && linked.takes(CRAFT_CONFIRM) && !linked.takes(PRIORITY) && !linked.takes(SET_STOCK));
        assert!(linked.target() == Target::Close);
        assert_eq!(linked.icon(), "test:helmet");
        assert_eq!(linked_grid(0x5EA3), None);
    }

    #[test]
    fn initial_amounts() {
        // An item starts at 1, a fluid at a bucket, shown as "1" (buckets) in the field.
        let water = AeKey::fluid("minecraft:water", "");
        assert_eq!(initial_amount(&item("minecraft:stick")), 1);
        assert_eq!(initial_amount(&water), 1000);
        assert_eq!(crate::craft_screens::entry_text(water.key_type().amount_per_unit(), initial_amount(&water)), "1");
    }

    #[test]
    fn craft_missing_amounts() {
        assert_eq!(craft_missing(64, 10), 54);
        assert_eq!(craft_missing(64, 64), 0, "covered: back to the host");
        assert_eq!(craft_missing(64, 100), 0);
        assert_eq!(craft_missing(64, 0), 64);
        assert_eq!(craft_missing(i64::from(i32::MAX), i64::MAX), 0, "stored is capped at Integer.MAX_VALUE");
    }

    #[test]
    fn cpu_cycle_order() {
        let mut c = CpuCycler::new();
        assert!(c.differs(&[]), "nothing sent yet");
        c.rebuild(Vec::new());
        assert_eq!(c.sync_line(), "#cpusel 1 0 0 ", "no CPU");
        // Sorted by co-processors, then storage, most first; unnamed ones are "#n" by their place.
        let rows = vec![(row(1, 1024, 0), None), (row(2, 4096, 2), Some("Big".to_owned())), (row(3, 65536, 0), None)];
        assert!(c.differs(&rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>()));
        c.rebuild(rows.clone());
        assert!(!c.differs(&rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>()));
        assert_eq!(c.selected(), None, "automatic first");
        assert_eq!(c.sync_line(), "#cpusel 0 0 0 ");
        let names = |c: &mut CpuCycler, next: bool| {
            c.cycle(next);
            c.selected().map(|(r, n)| (r.number, n.clone()))
        };
        assert_eq!(names(&mut c, true), Some((2, "Big".to_owned())));
        assert_eq!(c.sync_line(), "#cpusel 0 4096 2 Big");
        assert_eq!(names(&mut c, true), Some((3, "#2".to_owned())));
        assert_eq!(names(&mut c, true), Some((1, "#3".to_owned())));
        assert_eq!(names(&mut c, true), None, "past the last: automatic");
        assert_eq!(names(&mut c, false), Some((1, "#3".to_owned())), "back from automatic: the last");
        // The list shrinks under the selection: its index stays, past the end it is automatic.
        let fewer = vec![(row(2, 4096, 2), Some("Big".to_owned()))];
        assert!(c.differs(&[row(2, 4096, 2)]));
        c.rebuild(fewer);
        assert_eq!(c.selected(), None);
        assert_eq!(c.sync_line(), "#cpusel 0 0 0 ");
    }

    #[test]
    fn opening_data_round_trip() {
        let water = AeKey::fluid("minecraft:water", "");
        let bodies = [
            Body::Amount { key: item("minecraft:stick"), amount: 64 },
            Body::Confirm,
            Body::Priority { value: -12 },
            Body::Stock { key: water.clone(), amount: 1500, max: 4000 },
            Body::Stock { key: AeKey::item("minecraft:iron_sword", "minecraft:damage=3", 3, 250), amount: 1, max: 1 },
        ];
        let menus = [CRAFT_AMOUNT, CRAFT_CONFIRM, PRIORITY, SET_STOCK, SET_STOCK];
        for (menu, body) in menus.into_iter().zip(bodies) {
            let o = Opening { icon: "ae2:wireless_terminal".to_owned(), body };
            let back = Opening::decode(menu, &o.encode());
            assert!(back.as_ref() == Some(&o), "{menu}");
        }
        // Another menu's bytes, or none: no screen data.
        let amount = Opening { icon: "ae2:terminal".to_owned(), body: Body::Amount { key: item("minecraft:stick"), amount: 1 } };
        assert!(Opening::decode(PRIORITY, &amount.encode()).is_none());
        assert!(Opening::decode(CRAFT_AMOUNT, b"").is_none());
        assert!(Opening::decode("ae2:terminal", &amount.encode()).is_none());
    }

    #[test]
    fn return_targets() {
        let block = MenuHost::Block { pos: [3, 64, -2], block: "ae2:terminal".to_owned(), chest_term: false };
        assert_eq!(block.target(), Target::Block([3, 64, -2]));
        assert_eq!(block.icon(), "ae2:terminal");
        let part = MenuHost::Block { pos: hosted([3, 64, -2], 4), block: "ae2:terminal".to_owned(), chest_term: false };
        assert_eq!(part.target(), Target::Part([3, 64, -2], 4));
        let chest = MenuHost::Block { pos: [0, 70, 0], block: "ae2:chest".to_owned(), chest_term: true };
        assert_eq!(chest.target(), Target::Block([0, 70, 0]));
        let item = MenuHost::Item { slot: -106, item: "ae2:wireless_crafting_terminal".to_owned() };
        assert_eq!(item.target(), Target::Item(-106));
        assert_eq!(item.icon(), "ae2:wireless_crafting_terminal");
    }

    #[test]
    fn hosts_take_their_menus() {
        let term = MenuHost::Block { pos: [0, 0, 0], block: "ae2:crafting_terminal".to_owned(), chest_term: false };
        assert!(term.takes(CRAFT_AMOUNT) && term.takes(CRAFT_CONFIRM) && !term.takes(PRIORITY) && !term.takes(SET_STOCK));
        let chest_term = MenuHost::Block { pos: [0, 0, 0], block: "ae2:chest".to_owned(), chest_term: true };
        assert!(!chest_term.takes(CRAFT_AMOUNT) && !chest_term.takes(PRIORITY));
        let chest = MenuHost::Block { pos: [0, 0, 0], block: "ae2:chest".to_owned(), chest_term: false };
        assert!(chest.takes(PRIORITY) && !chest.takes(CRAFT_AMOUNT));
        let iface = MenuHost::Block { pos: hosted([0, 0, 0], 1), block: "ae2:cable_interface".to_owned(), chest_term: false };
        assert!(iface.takes(PRIORITY) && iface.takes(SET_STOCK) && !iface.takes(CRAFT_AMOUNT));
        let provider = MenuHost::Block { pos: [0, 0, 0], block: "ae2:pattern_provider".to_owned(), chest_term: false };
        assert!(provider.takes(PRIORITY) && !provider.takes(SET_STOCK));
        let storage = MenuHost::Block { pos: hosted([0, 0, 0], 1), block: "ae2:storage_bus".to_owned(), chest_term: false };
        assert!(!storage.takes(SET_STOCK));
        let wireless = MenuHost::Item { slot: 3, item: "ae2:wireless_terminal".to_owned() };
        assert!(wireless.takes(CRAFT_AMOUNT) && !wireless.takes(PRIORITY) && !wireless.takes(SET_STOCK));
    }

    #[test]
    fn amount_buses_take_the_set_stock_menu() {
        struct Amounts(bool);
        impl crate::api::hosts::BusLogic for Amounts {
            fn config_amounts(&self) -> bool {
                self.0
            }
        }
        static WITH: Amounts = Amounts(true);
        static WITHOUT: Amounts = Amounts(false);
        for (id, logic) in [("tsub:amount_bus", &WITH), ("tsub:plain_bus", &WITHOUT)] {
            let spec = crate::api::hosts::HostSpec::new(id, crate::api::hosts::HostKind::StorageBus);
            assert!(crate::api::hosts::record_host(spec).is_ok());
            assert_eq!(crate::api::hosts::register_bus_logic(id, logic), Ok(()));
        }
        let host = |block: &str| MenuHost::Block { pos: hosted([0, 0, 0], 1), block: block.to_owned(), chest_term: false };
        assert!(host("tsub:amount_bus").takes(SET_STOCK));
        assert!(!host("tsub:plain_bus").takes(SET_STOCK));
        assert!(!host("ae2:storage_bus").takes(SET_STOCK));
        assert_eq!(stock_cells("tsub:amount_bus"), 63);
        assert_eq!(stock_cells("ae2:cable_interface"), crate::api::hosts::interface_slots("ae2:cable_interface"));
        let mut nbt = Compound::new();
        let cobble = item("minecraft:cobblestone");
        let mut cells = vec![None; 63];
        cells[40] = Some((cobble.clone(), 5));
        crate::parts::set_ghosts(&mut nbt, &cells);
        assert!(apply_stock_edit(&mut nbt, stock_cells("tsub:amount_bus"), 40, &cobble, 12));
        assert_eq!(crate::parts::ghosts(&nbt, 63)[40], Some((cobble, 12)));
    }

    #[test]
    fn stock_amounts() {
        let stick = item("minecraft:stick");
        let water = AeKey::fluid("minecraft:water", "");
        assert_eq!(stock_amount(&stick, "12", 64), Some(12));
        assert_eq!(stock_amount(&stick, "2*50", 64), Some(64));
        assert_eq!(stock_amount(&stick, "0", 64), Some(0));
        assert_eq!(stock_amount(&stick, "-1", 64), None);
        assert_eq!(stock_amount(&stick, "1+", 64), None);
        // A fluid's field is in buckets, to the mB.
        assert_eq!(stock_amount(&water, "1.5", 4000), Some(1500));
        assert_eq!(stock_amount(&water, "9", 4000), Some(4000));
        assert_eq!(stock_text(&water, 1500), "1.5");
        assert_eq!(stock_text(&water, 4000), "4");
        assert_eq!(stock_text(&stick, 7), "7");
    }

    #[test]
    fn sub_menu_types() {
        assert!(MENUS.iter().all(|m| is_sub_menu(m)));
        assert!(!is_sub_menu("ae2:terminal") && !is_sub_menu("ae2:wireless_terminal"));
    }

    #[test]
    fn stock_edit_preserves_extended_interface_cells() {
        let cobble = item("minecraft:cobblestone");
        let dirt = item("minecraft:dirt");
        let mut cells = vec![None; 36];
        cells[0] = Some((cobble.clone(), 16));
        cells[35] = Some((dirt.clone(), 32));
        let mut nbt = Compound::new();
        crate::parts::set_ghosts(&mut nbt, &cells);

        assert!(apply_stock_edit(&mut nbt, 36, 35, &dirt, 64));
        let after = crate::parts::ghosts(&nbt, 36);
        assert_eq!(after[0], Some((cobble.clone(), 16)));
        assert_eq!(after[35], Some((dirt.clone(), 64)));

        assert!(apply_stock_edit(&mut nbt, 36, 0, &cobble, 48));
        let after = crate::parts::ghosts(&nbt, 36);
        assert_eq!(after[0], Some((cobble, 48)));
        assert_eq!(after[35], Some((dirt, 64)));
    }
}
