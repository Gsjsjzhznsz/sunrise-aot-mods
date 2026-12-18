//! Menu and screen helpers (lane s0-seam-hosts; docs/addon-api.md, seam 6).
//!
//! What an addon's own AE-style screen needs to look and act like AE2's: keys drawn and named as AE2 draws them
//! (any key type), slot amounts in AE2's small font, AE2's side panel and state buttons, and, on the server, AE2's
//! slot rules and screens opened onto the addon's own hosts. A host registered with its own menu
//! (`hosts::register_host` with `with_menu`) gets AE2's server side for that menu: its button ids (below) and quick
//! moves act as on AE2's host.
//!
//! Mirrors: `appeng.client.gui.AEBaseScreen` (drawing helpers), `appeng.client.gui.me.common.StackSizeRenderer`,
//! `appeng.api.client.AEKeyRendering.drawInGui` / `getDisplayName`, `appeng.client.gui.widgets.UpgradesPanel`,
//! `appeng.client.gui.widgets.SettingToggleButton`, `appeng.menu.slot.AppEngSlot` / `RestrictedInputSlot`
//! (mayPlace, getMaxStackSize), `appeng.menu.MenuOpener.open`, `appeng.menu.implementations.PatternAccessTermMenu`,
//! `appeng.client.gui.me.patternaccess.PatternAccessTermScreen`.

use super::AeKey;
use mod_api::{ClientHost, DrawContext, ItemStack, MenuScreenLayout, ScreenView, ServerHost, WorldDrawContext};
use std::sync::{LazyLock, RwLock};

/// The version every addon payload registrar declares, the same as AE2's own.
pub use crate::PROTOCOL;

/// Whether `player` is within AE2's per-second budget of screen messages; each call counts one.
pub fn rate_ok(player: u128) -> bool {
    crate::storage::rate_ok(player)
}

/// A provider's buttons (PatternProviderScreen's toolbar), as AE2's own screen sends them.
pub const PROVIDER_BLOCKING: i32 = crate::autocraft::PP_BLOCKING;
pub const PROVIDER_LOCK: i32 = crate::autocraft::PP_LOCK;
pub const PROVIDER_SHOW_IN_ACCESS_TERMINAL: i32 = crate::autocraft::PP_PAT_SHOW;
/// The priority buttons: `PROVIDER_PRIORITY + i` for the i-th of AE2's eight.
pub const PROVIDER_PRIORITY: i32 = crate::autocraft::PP_PRIORITY;
/// Toggles Filtered Import on a provider with the advanced logic (AAESettings.FILTERED_IMPORT); its menu's data 4.
pub const PROVIDER_FILTERED_IMPORT: i32 = crate::autocraft::PP_FILTERED_IMPORT;

/// A config cell's click on an interface (or bus) screen, as AE2's own screen sends it:
/// `CONFIG_CELL | cell << 3 | action` (action 0 left, 1 right, 2 wheel up, 3 wheel down).
pub const CONFIG_CELL: i32 = crate::parts::GHOST;
/// AE2's part toolbar buttons, as its part screens send them; `| PART_BACK` is a right-click (the setting before).
pub const PART_REDSTONE: i32 = crate::parts::BTN_REDSTONE;
pub const PART_SCHEDULE: i32 = crate::parts::BTN_SCHEDULE;
pub const PART_CRAFT_ONLY: i32 = crate::parts::BTN_CRAFT_ONLY;
pub const PART_FUZZY: i32 = crate::parts::BTN_FUZZY;
pub const PART_CLEAR: i32 = crate::parts::BTN_CLEAR;
pub const PART_PARTITION: i32 = crate::parts::BTN_PARTITION;
pub const PART_REPORT: i32 = crate::parts::BTN_REPORT;
pub const PART_EXTRACT_FILTER: i32 = crate::parts::BTN_EXTRACT_FILTER;
pub const PART_ACCESS: i32 = crate::parts::BTN_ACCESS;
pub const PART_EMIT_MODE: i32 = crate::parts::BTN_EMIT_MODE;
pub const PART_PLACE: i32 = crate::parts::BTN_PLACE;
pub const PART_BACK: i32 = crate::parts::BACK;

/// An IO port's menu buttons; its menu data is `[active, mode, full, redstone]` (`client_screen_data`).
pub const IO_PORT_DIRECTION: i32 = crate::io_port::BTN_DIRECTION;
pub const IO_PORT_FULLNESS: i32 = crate::io_port::BTN_FULLNESS;
pub const IO_PORT_REDSTONE: i32 = crate::io_port::BTN_REDSTONE;

/// An interface's fuzzy-mode toggle (the left toolbar's button with a Fuzzy Card installed).
pub const INTERFACE_FUZZY: i32 = crate::parts::BTN_FUZZY;

/// The open host screen's config cell `cell` as the server last streamed it (`ae2:part`): its key and amount.
/// None when it is empty or no host screen is open. Client side.
pub fn client_config(cell: usize) -> Option<(AeKey, i64)> {
    crate::part_screens::client_ghost(cell)
}

/// A stored cell's click on an interface with a stack multiplier: `STORAGE_CELL | cell << 3 | flags` (bit 0 right-click,
/// bit 1 shift).
pub const STORAGE_CELL: i32 = crate::parts::STORAGE_CELL;

/// The open interface's stored cell `cell` (an interface with a stack multiplier keeps its stock in NBT, not slots) as
/// the server last streamed it: its key and amount. None when it is empty or no host screen is open. Client side.
pub fn client_storage(cell: usize) -> Option<(AeKey, i64)> {
    crate::part_screens::client_storage(cell)
}

/// Asks the server to write `value` (at most 256 bytes, no newline) into declared setting `key` of the open part
/// screen's part (`BusLogic::settings`); anything else is dropped here and refused again by the server. Client side.
pub fn send_part_setting(key: &str, value: &str) {
    if let Some(message) = setting_message(key, value) {
        crate::part_screens::send_setting(message);
    }
}

fn setting_message(key: &str, value: &str) -> Option<String> {
    let valid = !key.is_empty() && !key.contains(char::is_whitespace) && value.len() <= 256 && !value.contains('\n');
    valid.then(|| format!("set {key}\n{value}"))
}

/// The open part screen's setting `key` as the server last streamed it; None before the first stream. Client side.
pub fn client_part_setting(key: &str) -> Option<String> {
    crate::part_screens::client_setting(key)
}
/// One assembler thread's job as the open variant's screen sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct AssemblerJobView {
    /// The encoded pattern item being crafted.
    pub pattern: AeKey,
    /// The grid's filled cells: index 0..9 (rows top to bottom) and what each holds.
    pub grid: Vec<(usize, AeKey)>,
    /// Progress in percent, 0..=100.
    pub progress: i32,
}

/// The open assembler variant's threads as last streamed, by index; None for an idle thread. Client side.
pub fn client_assembler_jobs() -> Vec<Option<AssemblerJobView>> {
    crate::craft_screens::assembler_jobs()
}
/// The open part screen's menu data slots as last drawn (a storage or I/O bus's nine, an emitter's five). Client side.
pub fn client_screen_data() -> Vec<i32> {
    crate::craft_screens::screen_data()
}

/// Asks the server to open the priority screen for the open host's screen (the priority tab). Client side.
pub fn open_priority() {
    crate::craft_screens::send("subopen priority".to_owned());
}

/// Asks the server to open the set-stock-amount screen for config cell `cell` of the open interface's screen
/// (InterfaceMenu.openSetAmountMenu). Client side.
pub fn open_set_amount(cell: usize) {
    crate::craft_screens::send(format!("subopen stock {cell}"));
}

/// `key`'s name as the lang has it (items, fluids, a registered type's).
pub fn key_name(host: &dyn ClientHost, key: &AeKey) -> String {
    crate::screens::key_name(host, key)
}

/// Draws `key`'s 16×16 icon at `at`, with `label` (an amount) in AE2's slot font.
pub fn draw_key(host: &dyn ClientHost, d: &mut dyn DrawContext, key: &AeKey, at: [f32; 2], label: Option<&str>) {
    crate::craft_screens::draw_key(host, d, key, at, label);
}

/// StackSizeRenderer: `text` in a slot's lower right corner at `at` (the slot's top left), small or large font as the
/// client's setting.
pub fn slot_amount(d: &mut dyn DrawContext, text: &str, at: [f32; 2]) {
    crate::craft_screens::slot_amount(d, text, at);
}

/// `text` cut with an ellipsis to fit `width`.
pub fn fit_text(d: &dyn DrawContext, text: &str, width: f32) -> String {
    crate::screens::fit_text(d, text, width)
}

/// The lang's text for `key`, or `fallback`.
pub fn translate(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    crate::screens::tr(host, key, fallback)
}

/// AE2's panel beside a screen of `width` for `slots` upgrade slots (UpgradesPanel), at the screen's origin `o`.
pub fn side_panel(d: &mut dyn DrawContext, o: [f32; 2], width: f32, slots: usize) {
    crate::screens::side_panel(d, o, width, slots);
}

/// A SettingToggleButton at `at` (from the origin `o`) showing the states.png icon at `icon`.
pub fn state_button(d: &mut dyn DrawContext, o: [f32; 2], at: [f32; 2], icon: [f32; 2]) {
    crate::screens::state_button(d, o, at, icon);
}

/// AppEngSlot.mayPlace / getMaxStackSize for `stack` in `slot` of an AE2 menu or a registered host's menu: whether it
/// may go there, and the most that may.
pub fn slot_accepts(menu: &str, slot: usize, stack: &ItemStack) -> (bool, u32) {
    let mut may_place = true;
    let mut max_stack = 64;
    crate::storage::slot_rules(menu, slot, stack, &mut may_place, &mut max_stack);
    crate::parts::slot_rules(menu, slot, stack, &mut may_place, &mut max_stack);
    crate::autocraft::slot_rules(menu, slot, stack, &mut may_place, &mut max_stack);
    (may_place, max_stack)
}

/// MenuOpener.open: opens the screen of the AE2 host (or registered variant) at `pos` in the host's level for
/// `player`; false when there is none or the player can't open it.
pub fn open_host_screen(host: &mut dyn ServerHost, player: u128, pos: super::Pos) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    let block = crate::net::block_id(&*host, level, pos);
    crate::devices::open_block_menu(host, player, pos, &block, false, false)
}

/// The Cell Workbench hosted by the item in the player's inventory slot `slot` (ItemPlace::PlayerSlot's numbers, the
/// armour slots 100..=103 included), as an `ItemMenuHost` opens CellWorkbenchMenu: its cell, cards and config are
/// kept on that item, and it closes when the item leaves the slot. False when nothing opened.
/// Call it from a server tick: a payload handler cannot read the player's slots.
pub fn open_item_cell_workbench(host: &mut dyn ServerHost, player: u128, slot: i32) -> bool {
    crate::wireless::open_workbench(host, player, slot)
}

/// CraftAmountMenu.open for the item in `slot`, crafting on its linked grid `node`; it returns to no screen.
/// False when nothing opened. Call it from a server tick: a payload handler cannot read the player's slots.
pub fn open_craft_amount(host: &mut dyn ServerHost, player: u128, slot: i32, node: super::wireless::LinkedNode, key: &AeKey) -> bool {
    crate::submenu::open_linked_amount(host, player, slot, (node.dim, node.pos), key.clone())
}

// ---- Extended crafting terminals (API 1.6; docs/addon-api.md §14)

/// The open terminal's mode as the server last streamed it; 0 (crafting) for AE2's terminal. Client side.
pub fn client_terminal_mode() -> u8 {
    crate::screens::client_terminal_mode()
}

/// The open terminal's stonecutting choices as streamed: recipe id, output and count. Client side.
pub fn client_terminal_choices() -> Vec<(String, AeKey, i64)> {
    crate::screens::client_terminal_choices()
}

/// The button that picks mode `m`: `TERMINAL_MODE_BASE | m`.
pub const TERMINAL_MODE_BASE: i32 = crate::storage::CT_MODE;

/// Picks the stonecutting recipe (the part setting `stonecuttingRecipe`). Client side.
pub fn send_terminal_choice(recipe: &str) {
    send_part_setting("stonecuttingRecipe", recipe);
}

// ---- The pattern access terminal (AE2's server side serves an addon's variant)

/// The access terminal's display-mode button (ShowPatternProviders), forward and back.
pub const PATTERN_SHOW: i32 = crate::access_term::PAT_SHOW;
pub const PATTERN_SHOW_BACK: i32 = crate::access_term::PAT_SHOW_BACK;

/// A slot click on the access terminal (PatternAccessTermMenu.doAction).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternClick {
    Pickup,
    Split,
    Shift,
    Duplicate,
}

/// The button id for `click` on slot `slot` of the `provider`-th provider the server sent.
pub fn pattern_slot_button(provider: usize, slot: usize, click: PatternClick) -> i32 {
    crate::access_term::slot_button(provider, slot, click)
}

/// One provider as the server last sent it to the open access terminal. Client side.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PatternProviderView {
    /// The group's icon item id (PatternContainerGroup).
    pub group: String,
    /// The tooltip's item ids when it faces several machines.
    pub machines: Vec<String>,
    pub sort: i64,
    /// Where it is in the world.
    pub pos: super::Pos,
    /// Its part side (0 down, 1 up, 2 north, 3 south, 4 west, 5 east); None for a block.
    pub side: Option<u8>,
    /// Its pattern slots: a pattern's key, or empty.
    pub slots: Vec<Option<AeKey>>,
}

/// The providers the open access terminal lists, in the server's order. Client side.
pub fn client_pattern_providers() -> Vec<PatternProviderView> {
    crate::access_term::client_providers()
}

/// The access terminal's display mode (0..=2) and whether its grid is online. Client side.
pub fn client_pattern_terminal() -> (i64, bool) {
    crate::access_term::client_state()
}

// ---- The assembler matrix menu (API 1.5; ContainerAssemblerMatrix)

/// The open assembler matrix as the server last streamed it (ContainerAssemblerMatrix): each pattern core's slots
/// (ordered by position; a core's `group` is its block id), the busy threads over all craft cores, and whether its
/// cores show in pattern access terminals. Client side.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct MatrixView {
    pub cores: Vec<PatternProviderView>,
    pub running: usize,
    pub shown: bool,
}

/// The open assembler matrix, None before the server sent one. Client side.
pub fn client_matrix_view() -> Option<MatrixView> {
    crate::matrix::client_view()
}

/// A pattern core slot click: core index in `MatrixView::cores`, slot 0..36.
pub fn matrix_slot_button(core: usize, slot: usize, click: PatternClick) -> i32 {
    crate::matrix::slot_button(core, slot, click)
}

/// Stop every craft core's jobs and return their ingredients (the cancel button).
pub const MATRIX_CANCEL: i32 = crate::matrix::BTN_CANCEL;
/// Toggle whether the matrix's pattern cores show in pattern access terminals (the pattern_mode button).
pub const MATRIX_SHOW: i32 = crate::matrix::BTN_SHOW;

/// An encoded pattern's inputs (the first possible of each) and outputs; None for anything else.
pub fn pattern_io(host: &dyn ClientHost, pattern: &AeKey) -> Option<(Vec<AeKey>, Vec<AeKey>)> {
    crate::access_term::pattern_io(host, pattern)
}

/// AE2's pattern tooltip lines.
pub fn pattern_tooltip(host: &dyn ClientHost, pattern: &AeKey) -> Vec<String> {
    crate::access_term::pattern_tooltip(host, pattern)
}

/// TerminalStyle.getRows: the rows of a terminal screen with `bottom` pixels below them.
pub fn terminal_rows(bottom: f32) -> usize {
    crate::screens::style_rows(bottom)
}

/// The terminal style: 0 small, 1 medium, 2 tall, 3 full.
pub fn terminal_style() -> u8 {
    crate::screens::style()
}

/// The terminal style button's cycle.
pub fn cycle_terminal_style(back: bool) {
    crate::screens::cycle_style(back);
}

/// A pattern access terminal variant's screen as a cable bus part, which opens the bus's menu and not its own.
#[derive(Clone, Copy)]
pub struct PartScreen {
    /// Asked once as the screen opens.
    pub layout: fn() -> MenuScreenLayout,
    /// Draws the screen with its corner at the point.
    pub draw: fn(&dyn ClientHost, &mut dyn DrawContext, [f32; 2]),
    /// A press at a point from the corner (true: right button): a button to send, `Some(None)` for one it keeps.
    pub click: fn(&dyn ClientHost, [f32; 2], bool) -> Option<Option<i32>>,
    /// Tooltip lines at a point from the corner; true: handled.
    pub tooltip: fn(&dyn ClientHost, [f32; 2], &mut Vec<String>) -> bool,
}

static PART_SCREENS: RwLock<Vec<(&'static str, PartScreen)>> = RwLock::new(Vec::new());

/// The screen of a cable bus part registered with the menu `menu`; the first registration wins.
pub fn register_part_screen(menu: &'static str, screen: PartScreen) {
    let mut g = PART_SCREENS.write().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|(m, _)| *m == menu) {
        g.push((menu, screen));
    }
}

/// The screen registered for the part `block`'s own menu; None: AE2's answer stands.
pub(crate) fn part_screen(block: &str) -> Option<PartScreen> {
    let menu = super::hosts::menu_of(block)?;
    PART_SCREENS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(m, _)| *m == menu).map(|(_, s)| *s)
}

// ---- Hook (s0-seam-hooks puts the calls in)

/// The AE2 menu a registered host's own menu stands in for, and its pattern or config slots (autocraft::slot_rules,
/// parts' slot rules); None for any menu not registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn menu_base(menu: &str) -> Option<(&'static str, usize)> {
    super::hosts::menu_base_of(menu)
}

pub type ScreenKeyFn = fn(&mut dyn ClientHost, &ScreenView<'_>, &str) -> bool;
pub type ScreenCharFn = fn(&mut dyn ClientHost, &ScreenView<'_>, char) -> bool;
pub type ScreenTickFn = fn(&mut dyn ClientHost);

struct ScreenInputEntry {
    menu: &'static str,
    on_key: ScreenKeyFn,
    on_char: ScreenCharFn,
    on_tick: Option<ScreenTickFn>,
}

static SCREEN_INPUT_HANDLERS: LazyLock<RwLock<Vec<ScreenInputEntry>>> =
    LazyLock::new(|| RwLock::new(Vec::new()));

pub fn register_screen_input(
    menu: &'static str,
    on_key: ScreenKeyFn,
    on_char: ScreenCharFn,
    on_tick: Option<ScreenTickFn>,
) {
    let mut g = SCREEN_INPUT_HANDLERS.write().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|e| e.menu == menu) {
        g.push(ScreenInputEntry { menu, on_key, on_char, on_tick });
    }
}

pub(crate) fn dispatch_screen_key(host: &mut dyn ClientHost, screen: &ScreenView<'_>, key: &str) -> bool {
    let Some(menu) = crate::bus::menu(screen.menu) else { return false };
    let handler = {
        let g = SCREEN_INPUT_HANDLERS.read().unwrap_or_else(|e| e.into_inner());
        g.iter().find(|e| e.menu == menu).map(|e| e.on_key)
    };
    handler.is_some_and(|f| f(host, screen, key))
}

pub(crate) fn dispatch_screen_char(host: &mut dyn ClientHost, screen: &ScreenView<'_>, ch: char) -> bool {
    let Some(menu) = crate::bus::menu(screen.menu) else { return false };
    let handler = {
        let g = SCREEN_INPUT_HANDLERS.read().unwrap_or_else(|e| e.into_inner());
        g.iter().find(|e| e.menu == menu).map(|e| e.on_char)
    };
    handler.is_some_and(|f| f(host, screen, ch))
}

pub(crate) fn dispatch_screen_tick(host: &mut dyn ClientHost) {
    let handlers: Vec<ScreenTickFn> = {
        let g = SCREEN_INPUT_HANDLERS.read().unwrap_or_else(|e| e.into_inner());
        g.iter().filter_map(|e| e.on_tick).collect()
    };
    for f in handlers {
        f(host);
    }
}

/// Called on the server for every player every tick (`player_tick_post`); the addon checks its own sessions.
pub type ServerTickFn = fn(&mut dyn ServerHost, u128);

static SERVER_TICKS: RwLock<Vec<ServerTickFn>> = RwLock::new(Vec::new());

/// Registering the same function twice keeps one.
pub fn register_server_tick(f: ServerTickFn) {
    let mut g = SERVER_TICKS.write().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|h| *h as usize == f as usize) {
        g.push(f);
    }
}

pub(crate) fn dispatch_server_tick(host: &mut dyn ServerHost, player: u128) {
    let handlers = SERVER_TICKS.read().unwrap_or_else(|e| e.into_inner()).clone();
    for f in handlers {
        f(host, player);
    }
}

/// The mouse wheel over a screen of `menu` (vertical delta); true: taken.
pub type ScreenScrollFn = fn(&mut dyn ClientHost, &ScreenView<'_>, f64) -> bool;

static SCREEN_SCROLL_HANDLERS: RwLock<Vec<(&'static str, ScreenScrollFn)>> = RwLock::new(Vec::new());

/// First registration for a menu wins, as `register_screen_input`.
pub fn register_screen_scroll(menu: &'static str, f: ScreenScrollFn) {
    let mut g = SCREEN_SCROLL_HANDLERS.write().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|(m, _)| *m == menu) {
        g.push((menu, f));
    }
}

fn scroll_handler(menu: &str) -> Option<ScreenScrollFn> {
    SCREEN_SCROLL_HANDLERS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(m, _)| *m == menu).map(|(_, f)| *f)
}

pub(crate) fn dispatch_screen_scroll(host: &mut dyn ClientHost, screen: &ScreenView<'_>, dy: f64) -> bool {
    crate::bus::menu(screen.menu).and_then(scroll_handler).is_some_and(|f| f(host, screen, dy))
}

/// The pointer moved with a button held over a screen of `menu`; true: taken.
pub type ScreenDragFn = fn(&mut dyn ClientHost, &ScreenView<'_>) -> bool;
/// A mouse button released over any screen.
pub type ScreenReleaseFn = fn();
/// The middle button on a screen of `menu`: a button id to send, or None to pass it.
pub type ScreenMiddleFn = fn(&mut dyn ClientHost, &ScreenView<'_>) -> Option<i32>;

#[derive(Clone, Copy)]
struct PointerHandlers {
    drag: ScreenDragFn,
    release: ScreenReleaseFn,
    middle: ScreenMiddleFn,
}

static SCREEN_POINTER_HANDLERS: RwLock<Vec<(&'static str, PointerHandlers)>> = RwLock::new(Vec::new());

/// The pointer input a screen of `menu` takes beyond MenuScreen's click; `scroll` as `register_screen_scroll`.
pub fn register_screen_pointer(menu: &'static str, scroll: ScreenScrollFn, drag: ScreenDragFn, release: ScreenReleaseFn, middle: ScreenMiddleFn) {
    register_screen_scroll(menu, scroll);
    let mut g = SCREEN_POINTER_HANDLERS.write().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|(m, _)| *m == menu) {
        g.push((menu, PointerHandlers { drag, release, middle }));
    }
}

fn pointer_handlers(menu: &str) -> Option<PointerHandlers> {
    SCREEN_POINTER_HANDLERS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(m, _)| *m == menu).map(|(_, h)| *h)
}

pub(crate) fn dispatch_screen_drag(host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> bool {
    crate::bus::menu(screen.menu).and_then(pointer_handlers).is_some_and(|h| (h.drag)(host, screen))
}

pub(crate) fn dispatch_screen_release() {
    let handlers: Vec<ScreenReleaseFn> = SCREEN_POINTER_HANDLERS.read().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, h)| h.release).collect();
    for f in handlers {
        f();
    }
}

pub(crate) fn dispatch_screen_middle(host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> Option<i32> {
    crate::bus::menu(screen.menu).and_then(pointer_handlers).and_then(|h| (h.middle)(host, screen))
}

/// World lines an addon draws each frame (client side), after AE2's own.
pub type WorldOverlayFn = fn(&dyn ClientHost, &mut dyn WorldDrawContext);

static WORLD_OVERLAYS: RwLock<Vec<WorldOverlayFn>> = RwLock::new(Vec::new());

/// Registering the same function twice keeps one.
pub fn register_world_overlay(f: WorldOverlayFn) {
    let mut g = WORLD_OVERLAYS.write().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|h| *h as usize == f as usize) {
        g.push(f);
    }
}

pub(crate) fn dispatch_world_overlays(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    let handlers = WORLD_OVERLAYS.read().unwrap_or_else(|e| e.into_inner()).clone();
    for f in handlers {
        f(host, draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_registry_and_button_consts() {
        assert_eq!(menu_base("unreg:menu"), None);
        assert_eq!(menu_base("ae2:pattern_provider"), None);
        assert_eq!(PROVIDER_BLOCKING, crate::autocraft::PP_BLOCKING);
        assert_eq!(PROVIDER_LOCK, crate::autocraft::PP_LOCK);
        assert_eq!(PROVIDER_SHOW_IN_ACCESS_TERMINAL, crate::autocraft::PP_PAT_SHOW);
        assert_eq!(PROVIDER_PRIORITY, crate::autocraft::PP_PRIORITY);
        assert_eq!(PROVIDER_FILTERED_IMPORT, crate::autocraft::PP_FILTERED_IMPORT);
        assert_eq!(PROVIDER_FILTERED_IMPORT, crate::autocraft::ENC | 37);
    }

    #[test]
    fn part_toolbar_ids_are_ae2s() {
        assert_eq!(
            [PART_REDSTONE, PART_SCHEDULE, PART_CRAFT_ONLY, PART_FUZZY, PART_CLEAR, PART_PARTITION, PART_REPORT, PART_EXTRACT_FILTER, PART_ACCESS, PART_EMIT_MODE, PART_PLACE],
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 20]
        );
        assert_eq!(PART_BACK, 1 << 8);
        assert_eq!(PART_FUZZY, INTERFACE_FUZZY);
    }

    #[test]
    fn part_setting_wire_and_accessors() {
        assert_eq!(client_part_setting("unset:key"), None);
        assert_eq!(setting_message("oreExp", "c:ingots").as_deref(), Some("set oreExp\nc:ingots"));
        assert_eq!(setting_message("oreExp", ""), Some("set oreExp\n".to_owned()));
        assert!(setting_message("oreExp", &"x".repeat(256)).is_some());
        assert_eq!(setting_message("oreExp", &"x".repeat(257)), None);
        assert_eq!(setting_message("oreExp", "a\nb"), None);
        assert_eq!(setting_message("bad key", "v"), None);
        assert_eq!(setting_message("", "v"), None);
    }

    #[test]
    fn terminal_mode_answers_and_buttons() {
        assert_eq!(client_terminal_mode(), 0);
        assert!(client_terminal_choices().is_empty());
        assert_eq!(TERMINAL_MODE_BASE & 0xFF, 0);
        for ct in [crate::storage::CT_STASH, crate::storage::CT_STASH_PLAYER, crate::storage::CT_TAKE, crate::storage::CT_TAKE_ALL] {
            assert_ne!(ct & !0xFF, TERMINAL_MODE_BASE);
        }
    }

    #[test]
    fn interface_button_golden_values() {
        assert_eq!(CONFIG_CELL, 1 << 20);
        assert_eq!(INTERFACE_FUZZY, 4);
    }

    #[test]
    fn screen_input_empty_registry_is_noop() {
        let g = SCREEN_INPUT_HANDLERS.read().unwrap_or_else(|e| e.into_inner());
        assert!(g.iter().all(|e| e.menu != "unreg:menu"));
    }

    #[test]
    fn server_tick_registered_twice_is_kept_once() {
        fn tick(_: &mut dyn ServerHost, _: u128) {}
        let count = || SERVER_TICKS.read().unwrap().iter().filter(|h| **h as usize == tick as ServerTickFn as usize).count();
        assert_eq!(count(), 0);
        register_server_tick(tick);
        register_server_tick(tick);
        assert_eq!(count(), 1);
    }

    #[test]
    fn screen_scroll_first_registration_wins() {
        fn first(_: &mut dyn ClientHost, _: &ScreenView<'_>, _: f64) -> bool {
            true
        }
        fn second(_: &mut dyn ClientHost, _: &ScreenView<'_>, _: f64) -> bool {
            false
        }
        assert!(scroll_handler("tmenu:scroll").is_none());
        register_screen_scroll("tmenu:scroll", first);
        register_screen_scroll("tmenu:scroll", second);
        assert_eq!(scroll_handler("tmenu:scroll").map(|f| f as usize), Some(first as ScreenScrollFn as usize));
        assert!(scroll_handler("ae2:terminal").is_none());
    }

    #[test]
    fn pattern_buttons_are_ae2s() {
        assert_eq!(PATTERN_SHOW, crate::access_term::PAT_SHOW);
        assert_eq!(PATTERN_SHOW_BACK, crate::access_term::PAT_SHOW_BACK);
        assert_eq!(pattern_slot_button(1023, 35, PatternClick::Duplicate), crate::autocraft::PAT_SLOT + ((1023 << 8) | (35 << 2) | 3));
    }

    #[test]
    fn pointer_registration_and_empty_registry() {
        static RELEASED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn scroll(_: &mut dyn ClientHost, _: &ScreenView<'_>, _: f64) -> bool {
            true
        }
        fn drag(_: &mut dyn ClientHost, _: &ScreenView<'_>) -> bool {
            true
        }
        fn release() {
            RELEASED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        fn middle(_: &mut dyn ClientHost, _: &ScreenView<'_>) -> Option<i32> {
            None
        }
        dispatch_screen_release();
        assert_eq!(RELEASED.load(std::sync::atomic::Ordering::SeqCst), 0);
        for menu in ["ae2:pattern_access_terminal", "ae2:cable_bus", "tmenu:pointer"] {
            assert!(pointer_handlers(menu).is_none() && scroll_handler(menu).is_none());
        }
        register_screen_pointer("tmenu:pointer", scroll, drag, release, middle);
        register_screen_pointer("tmenu:pointer", scroll, drag, release, middle);
        assert!(pointer_handlers("tmenu:pointer").is_some());
        assert_eq!(scroll_handler("tmenu:pointer").map(|f| f as usize), Some(scroll as ScreenScrollFn as usize));
        dispatch_screen_release();
        assert_eq!(RELEASED.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(pointer_handlers("ae2:pattern_access_terminal").is_none());
    }

    #[test]
    fn world_overlay_empty_registry_and_kept_once() {
        fn overlay(_: &dyn ClientHost, _: &mut dyn WorldDrawContext) {}
        let count = || WORLD_OVERLAYS.read().unwrap().len();
        assert_eq!(count(), 0);
        register_world_overlay(overlay);
        register_world_overlay(overlay);
        assert_eq!(count(), 1);
    }

    #[test]
    fn part_screen_follows_the_parts_menu() {
        use crate::api::hosts::{HostKind, HostSpec, record_host};
        let screen = PartScreen { layout: MenuScreenLayout::default, draw: |_, _, _| {}, click: |_, _, _| None, tooltip: |_, _, _| false };
        let spec = HostSpec::new("tmenu:part", HostKind::PatternProviderPart { slots: 9 }).with_menu("tmenu:part_menu");
        assert_eq!(record_host(spec), Ok(true));
        assert!(part_screen("tmenu:part").is_none());
        register_part_screen("tmenu:part_menu", screen);
        assert!(part_screen("tmenu:part").is_some());
        assert!(part_screen("ae2:pattern_access_terminal").is_none());
    }
}
