//! The item configuration screen (C), 13-screens.md "Item configuration screen".
//!
//! Done here: opening (the server picks the first configurable item, or says there is none), hold-to-peek, the
//! simple-mode property list for the selected item (select with the header arrows or by number), rows as the spec
//! draws them (gold name, value centred over the control, toggles, arrow steps by range with Shift doubling, a
//! slider set by clicking the track, value formats), the global toggle per row (applies to every carried item of
//! the same type), presets (save the selected item's values under a name; apply from the screen or with a preset
//! key, in game too), the "Applied to" chat line, the empty state, and the server's checks (own items, known
//! properties, finite values, clamped, 40 packets a second).
//! The advanced mode (floating single-property windows, groups, presets as groups with key binds, drag-and-drop,
//! snapping, hover visualisation, the options menu, the saved UI state) is the "Advanced mode" section at the end.
//! Its mouse, key and scroll input comes from the screen hooks (`mouse_pressed` ... `typed_char`), wired in lib.rs.
//! The panel is really 230 / 97 / 15 high (simple / advanced / minimised) and slides to the screen's bottom edge, linearly at
//! 0.15 of the change per tick: the layout stays the fixed 218 x 230 frame, everything is drawn by this file, and the slots
//! are moved (or hidden when minimised) every frame with `set_screen_slot`. All 41 slots are drawn: the 36 real ones plus
//! the armour and offhand slots. A blockless mod menu has player slots only for the main inventory and hotbar, so those
//! five are drawn here and their clicks are menu buttons (`SLOT_OP`): select, swap with the cursor, Shift to the inventory.
//! Header buttons: advanced, options, HUD editor (`ui::hud_editor`); theme (dark / light), minimise, module grid.
//! The UI state, theme, HUD layout and presets are kept per world (inside the save) or per server address (a client file).
//! Advanced mode: a new window (chosen from the property menu, copied, moved out of a group, or a new group) is attached to
//! the mouse: a quick click leaves it following the mouse until the next press, a drag drops it on release. Snapping runs
//! while a window moves (only against windows it newly overlaps, skipped over a drop target). The words are lang keys
//! (`WORDS_EN`). The six options are kept with the UI state (per world / server), not in the client config file.
//! Not done: owner identities (an entry names an owner by slot and item type); property description tooltips (props have
//! no description text yet).

use super::util::*;
use crate::logic::modules::{self as m, Grid, Host as HostKind, Kind};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub(crate) const PRESET_CHANNEL: &str = "sunnyevolution:preset";
pub(crate) const PRESET_KEYS: usize = 9;

/// A configurable property (07 item config): key, label, range, default, toggle, value format.
#[derive(Clone)]
pub(crate) struct Prop {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub toggle: bool,
    pub integer: bool,
    pub format: Format,
    /// Owned by a module (never global).
    pub module: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Format {
    Plain,
    Area,
    Percent,
    PlusPercent,
    Decimal1,
}

/// The properties an item has with its current modules, in the item's own order.
pub(crate) fn props(g: &Grid) -> Vec<Prop> {
    let mut v = Vec::new();
    let mut p = |key, label, min: f64, max: f64, default: f64, toggle: bool, integer: bool, format, module: bool| {
        v.push(Prop { key, label, min, max, default, toggle, integer, format, module })
    };
    let aoe = g.aoe() as f64;
    if g.host.is_mining() {
        p("mining_speed", "Mining speed", 0.0, 1.0, 1.0, false, false, Format::Percent, false);
        if aoe > 0.0 {
            p("mining_aoe", "Mining area", 0.0, aoe, aoe, false, true, Format::Area, false);
            p("aoe_safe", "Area safe mode", 0.0, 1.0, 0.0, true, true, Format::Plain, false);
        }
    }
    if aoe > 0.0 && g.host.sweeps() {
        p("attack_aoe", "Attack area", 0.0, 1.5 * aoe, 1.5 * aoe, false, false, Format::Decimal1, false);
    }
    if aoe > 0.0 && g.host == HostKind::Hoe {
        p("tool_aoe", "Tilling area", 0.0, aoe, aoe, false, true, Format::Area, false);
    }
    if g.host == HostKind::Chestpiece {
        let s = crate::logic::items::max_speed(super::config(), g.speed());
        if s > 0.0 {
            p("walk_speed", "Walk speed", 0.0, s, 0.0, false, false, Format::PlusPercent, false);
            p("run_speed", "Run speed", 0.0, s, s, false, false, Format::PlusPercent, false);
        }
        let jmp = g.jump();
        if jmp > 0.0 {
            p("jump", "Jump boost", 0.0, jmp, jmp, false, false, Format::PlusPercent, false);
            p("run_jump", "Run jump boost", 0.0, jmp, jmp, false, false, Format::PlusPercent, false);
        }
    }
    if matches!(g.host, HostKind::Capacitor | HostKind::CreativeCapacitor) {
        p("charge_held", "Charge held items", 0.0, 1.0, 0.0, true, true, Format::Plain, false);
        p("charge_armour", "Charge armour", 0.0, 1.0, 0.0, true, true, Format::Plain, false);
        p("charge_hotbar", "Charge hot bar", 0.0, 1.0, 0.0, true, true, Format::Plain, false);
        p("charge_main", "Charge main inventory", 0.0, 1.0, 0.0, true, true, Format::Plain, false);
    }
    // Module-owned properties, in module order.
    if g.has(Kind::TreeHarvest) {
        let r = g.of(Kind::TreeHarvest).map(|mo| m::values(mo.kind, mo.tier).tree_range).max().unwrap_or(0) as f64;
        p("tree_leaves", "Harvest leaves", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
        p("tree_range", "Harvest range", 0.0, r, r, false, true, Format::Plain, true);
    }
    if g.has(Kind::ShieldControl) {
        p("shield_enabled", "Shield", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
        p("shield_visible", "Shield always visible", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
    }
    if g.has(Kind::NightVision) {
        p("night_vision", "Night vision", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
        p("night_vision_level", "Night vision at light <=", 0.0, 15.0, 7.0, false, true, Format::Plain, true);
    }
    if let Some(f) = g.flight() {
        let v = m::values(f.kind, f.tier);
        p("elytra", "Elytra flight", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
        if v.flight_creative {
            p("creative_flight", "Creative flight", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
        }
        p("boost", "Flight boost", 0.0, v.flight_boost, v.flight_boost, false, false, Format::Decimal1, true);
    }
    if g.has(Kind::AutoFeed) {
        p("consume_food", "Eat into storage", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
    }
    if g.has(Kind::EnergyLink) {
        p("enabled", "Energy link", 0.0, 1.0, 1.0, true, true, Format::Plain, true);
    }
    v
}

/// The arrow step by range (13): 0.1 / 0.5 / 1 / 2 / 5 / 10; integers at least 1.
pub(crate) fn step(p: &Prop) -> f64 {
    step_of(p.min, p.max, p.integer)
}

fn step_of(min: f64, max: f64, integer: bool) -> f64 {
    let r = max - min;
    let s: f64 = if r <= 1.0 { 0.1 } else if r <= 5.0 { 0.5 } else if r <= 10.0 { 1.0 } else if r <= 20.0 { 2.0 } else if r <= 50.0 { 5.0 } else { 10.0 };
    if integer { s.max(1.0) } else { s }
}

pub(crate) fn format(p: &Prop, v: f64) -> String {
    format_of(p.toggle, p.format, p.integer, v)
}

impl Format {
    fn to_u8(self) -> u8 {
        match self { Format::Plain => 0, Format::Area => 1, Format::Percent => 2, Format::PlusPercent => 3, Format::Decimal1 => 4 }
    }
    fn from_u8(n: u8) -> Format {
        match n { 1 => Format::Area, 2 => Format::Percent, 3 => Format::PlusPercent, 4 => Format::Decimal1, _ => Format::Plain }
    }
}

fn format_of(toggle: bool, fmt: Format, integer: bool, v: f64) -> String {
    if toggle {
        return if v != 0.0 { "Enabled".into() } else { "Disabled".into() };
    }
    match fmt {
        Format::Plain => if integer { format!("{}", v.round() as i64) } else { format!("{v:.1}") },
        Format::Area => {
            let s = 2 * v.round() as i64 + 1;
            format!("{s}x{s}")
        }
        Format::Percent => format!("{:.0}%", v * 100.0),
        Format::PlusPercent => format!("+{:.0}%", v * 100.0),
        Format::Decimal1 => format!("{v:.1}"),
    }
}

/// The item type of a host stack (for global edits): the host kind name, any tier.
fn item_type(path: &str) -> Option<HostKind> {
    super::items::host_of(path).map(|(h, _)| h)
}

// ---- Server ------------------------------------------------------------------------------------------------------------

/// Inventory slots in the spec's search order: main hand, selected hotbar, offhand, armour (feet to head), main.
fn search_order(selected: i32) -> Vec<i32> {
    let mut v = vec![selected, -106, 100, 101, 102, 103];
    v.extend((0..36).filter(|s| *s != selected));
    v
}

/// "Open item config": true when the player has something configurable, else the red chat line.
pub(crate) fn can_open(host: &mut dyn ServerHost, uuid: u128) -> bool {
    let Some(pl) = host.player(uuid) else { return false };
    let selected = pl.selected_slot(&*host).unwrap_or(0) as i32;
    for slot in search_order(selected) {
        if let Some(s) = (ItemPlace::PlayerSlot { player: uuid, slot }).owned(host)
            && super::items::grid(&*host, &s).is_some_and(|g| !props(&g).is_empty())
        {
            return true;
        }
    }
    let _ = pl.tell(host, super::red(Text::literal("You don't have any configurable items in your inventory!")));
    false
}

static RATE: Mutex<Option<HashMap<u128, Vec<i64>>>> = Mutex::new(None);

/// 40 property packets per player per second.
fn admit(uuid: u128, now: i64) -> bool {
    let mut g = RATE.lock().unwrap_or_else(|e| e.into_inner());
    let list = g.get_or_insert_with(HashMap::new).entry(uuid).or_default();
    list.retain(|t| *t + 20 > now);
    if list.len() >= 40 {
        return false;
    }
    list.push(now);
    true
}

/// Screen slot index (0..41) to the inventory slot number.
pub(crate) fn real_slot(i: i32) -> i32 {
    match i {
        36..=39 => 100 + (i - 36),
        40 => -106,
        s => s,
    }
}

fn inv_index(slot: i32) -> u32 {
    match slot {
        -106 => 40,
        100..=103 => 36 + (slot - 100) as u32,
        s => s as u32,
    }
}

/// Write one property (validated, clamped) to one item; returns the item's name when it changed.
fn write_one(host: &mut dyn ServerHost, uuid: u128, slot: i32, key: &str, value: f64) -> Option<String> {
    let place = ItemPlace::PlayerSlot { player: uuid, slot };
    let stack = place.owned(host)?;
    let g = super::items::grid(&*host, &stack)?;
    let p = props(&g).into_iter().find(|p| p.key == key)?;
    if !value.is_finite() {
        return None;
    }
    let mut v = value.clamp(p.min, p.max);
    if p.integer {
        v = v.round();
    }
    let name = id_of(&*host, &stack);
    super::items::edit_at(host, &place, |s| super::screens::set_setting(s, p.key, v)).then_some(name)
}

/// A click on an armour or offhand slot (they are not menu slots): SLOT_OP | action << 8 | screen slot (36..41).
pub(crate) const SLOT_OP: i32 = 1 << 30;
const SLOT_LEFT: i32 = 0;
const SLOT_RIGHT: i32 = 1;
const SLOT_SHIFT: i32 = 2;

/// The server's half of an armour or offhand click: Shift moves the item to the inventory; any other click swaps it with
/// the cursor (an armour slot takes one item that equips there, the offhand takes anything). The server reads both
/// stacks itself; nothing about the items comes from the client.
pub(crate) fn slot_op(host: &mut dyn ServerHost, uuid: u128, id: i32, carried: &mut Option<ItemStack>) {
    let i = id & 0xFF;
    if !(36..=40).contains(&i) {
        return;
    }
    let action = (id >> 8) & 3;
    let place = ItemPlace::PlayerSlot { player: uuid, slot: real_slot(i) };
    let cur = place.owned(host);
    if action == SLOT_SHIFT {
        let Some(cur) = cur else { return };
        let (res, n) = (ItemResource::of(&cur), cur.count());
        if host.transaction(|h, tx| if place.extract(h, tx, &res, n) == Ok(n) { Ok(()) } else { Err(()) }).is_err() {
            return;
        }
        let Some(pl) = host.player(uuid) else { return };
        if let Ok(Some(left)) = pl.give_stack(host, cur) {
            let (lres, ln) = (ItemResource::of(&left), left.count());
            let _ = host.transaction(|h, tx| place.insert(h, tx, &lres, ln).map(|_| ()).map_err(|_| ()));
        }
        return;
    }
    let armour = i < 40;
    if let Some(c) = carried.as_ref()
        && armour
    {
        let want = ["feet", "legs", "chest", "head"][(i - 36) as usize];
        if ItemResource::of(c).equippable_slot(&*host).as_deref() != Some(want) {
            return;
        }
        // One goes in; the rest would have nowhere to go while the old piece takes the cursor.
        if c.count() > 1 && cur.is_some() {
            return;
        }
    }
    let put = carried.as_ref().map(|c| (ItemResource::of(c), if armour { 1 } else { c.count() }));
    let ok = host.transaction(|h, tx| {
        if let Some(cur) = &cur {
            let n = cur.count();
            if place.extract(h, tx, &ItemResource::of(cur), n) != Ok(n) {
                return Err(());
            }
        }
        if let Some((res, n)) = &put
            && place.insert(h, tx, res, *n) != Ok(*n)
        {
            return Err(());
        }
        Ok(())
    });
    if ok.is_err() {
        return;
    }
    let left = match (carried.take(), put) {
        (Some(c), Some((_, n))) if c.count() > n => with_count(&c, c.count() - n),
        _ => None,
    };
    *carried = cur.or(left);
}

/// One edit from the screen. id = slot << 24 | prop << 18 | op << 15 | value (15 bits).
/// op: 0 down, 1 up, 2 toggle, 3 set (value = fraction * 32767); + 4 for global. Value bit 0 on steps = Shift.
/// `SLOT_OP` ids are armour and offhand clicks.
pub(crate) fn button(host: &mut dyn ServerHost, uuid: u128, id: i32, carried: &mut Option<ItemStack>) {
    if id & SLOT_OP != 0 {
        slot_op(host, uuid, id, carried);
        return;
    }
    let slot = real_slot((id >> 24) & 0x3F);
    let k = ((id >> 18) & 0x3F) as usize;
    let op = (id >> 15) & 0x7;
    let raw = (id & 0x7FFF) as f64;
    let now = host.player(uuid).and_then(|p| p.level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0);
    if !admit(uuid, now) {
        return;
    }
    let place = ItemPlace::PlayerSlot { player: uuid, slot };
    let Some(stack) = place.owned(host) else { return };
    let Some(g) = super::items::grid(&*host, &stack) else { return };
    let list = props(&g);
    let Some(p) = list.get(k) else { return };
    let v = super::screens::setting(&stack, p.key, p.default);
    let st = step(p) * if raw as i32 & 1 == 1 { 2.0 } else { 1.0 };
    let next = match (op & 3, p.toggle) {
        (2, true) => if v != 0.0 { 0.0 } else { 1.0 },
        (0, false) => v - st,
        (1, false) => v + st,
        (3, false) => p.min + (p.max - p.min) * (raw / 32767.0),
        _ => return,
    };
    let global = op >= 4 && !p.module;
    if !global {
        write_one(host, uuid, slot, p.key, next);
        return;
    }
    // Global: every carried item of the same type with that property.
    let Some(kind) = our_path(&*host, &stack).and_then(|s| item_type(&s)) else { return };
    let key = p.key;
    for s in (0..36).chain([100, 101, 102, 103, -106]) {
        let Some(other) = (ItemPlace::PlayerSlot { player: uuid, slot: s }).owned(host) else { continue };
        if our_path(&*host, &other).and_then(|x| item_type(&x)) == Some(kind) {
            write_one(host, uuid, s, key, next);
        }
    }
}

/// A preset applied (payload): name, then (global, slot, key, value) entries.
struct PresetIn;

fn read_str(b: &[u8], i: &mut usize) -> Option<String> {
    let n = *b.get(*i)? as usize;
    let s = std::str::from_utf8(b.get(*i + 1..*i + 1 + n)?).ok()?.to_owned();
    *i += 1 + n;
    Some(s)
}

fn read_preset_entry(b: &[u8], i: &mut usize) -> Option<(bool, u8, i32, f64, String)> {
    let [global, item_kind, slot, value @ ..] = *b.get(*i..)?.first_chunk::<11>()?;
    let mut next = *i + 11;
    let key = read_str(b, &mut next)?;
    *i = next;
    Some((global != 0, item_kind, i32::from(i8::from_le_bytes([slot])), f64::from_le_bytes(value), key))
}

impl IPayloadHandler for PresetIn {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let b = &payload.0;
        let mut i = 0;
        let Some(name) = read_str(b, &mut i) else { return Ok(()) };
        let mut applied: Vec<String> = Vec::new();
        let now = host.player(uuid).and_then(|p| p.level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0);
        while let Some((global, item_kind, slot, value, key)) = read_preset_entry(b, &mut i) {
            if !admit(uuid, now) {
                break;
            }
            let targets: Vec<i32> = if global { (0..36).chain([100, 101, 102, 103, -106]).collect() } else { vec![real_slot(slot)] };
            for s in targets {
                let Some(st) = (ItemPlace::PlayerSlot { player: uuid, slot: s }).owned(host) else { continue };
                let Some(kind) = our_path(&*host, &st).and_then(|x| item_type(&x)) else { continue };
                if global && kind as u8 != item_kind {
                    continue;
                }
                if let Some(n) = write_one(host, uuid, s, &key, value)
                    && !applied.contains(&n)
                {
                    applied.push(n);
                }
            }
        }
        if let Some(pl) = host.player(uuid) {
            let tail = if applied.is_empty() { "[No configurable items found for this preset]".to_owned() } else { applied.join(", ") };
            let _ = pl.tell(host, Text::literal(format!("Config preset: \"{name}\" Applied to: {tail}")));
        }
        Ok(())
    }
}

// ---- Client --------------------------------------------------------------------------------------------------------

/// A saved preset: name, and (item type, global, slot, key, value) entries. Saved in the client's config folder.
#[derive(Clone, Default)]
pub(crate) struct Preset {
    pub name: String,
    pub entries: Vec<(u8, bool, i8, String, f64)>,
}

#[derive(Default)]
struct Ui {
    selected: Option<i32>,
    scroll: usize,
    globals: HashSet<String>,
    presets: Vec<Preset>,
    loaded: bool,
    /// Hold-to-peek: ticks C has been held since the screen opened.
    held: u32,
    open: bool,
    adv: Adv,
    /// Where the UI state and the presets are kept for the world or server in play (None before a world is joined).
    ui_path: Option<std::path::PathBuf>,
    preset_path: Option<std::path::PathBuf>,
    /// Header buttons that need the mutable client host (sent from `client_tick`): the HUD editor, the module grid.
    req_hud: bool,
    req_grid: bool,
    /// Armour and offhand clicks, sent as menu buttons from `client_tick` (`SLOT_OP`).
    slot_ops: Vec<i32>,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);

// ---- Theme and HUD layout (kept with the UI state, outside `UI` so drawing code inside `with_ui` can read them) ----

static LIGHT: AtomicBool = AtomicBool::new(false);

/// The HUD elements' top-left corners in GUI pixels (`ui::HUD_ELEMENTS` order).
static HUD_POS: Mutex<[[f32; 2]; 2]> = Mutex::new(HUD_DEFAULT);
pub(crate) const HUD_DEFAULT: [[f32; 2]; 2] = [[6.0, 6.0], [6.0, 50.0]];

/// The light theme is on (13 "theme toggle"). Read by the other mod screens too.
pub(crate) fn light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// Switch between the dark and light theme from another screen (the reactor's theme button); saved with the UI state.
pub(crate) fn toggle_theme() {
    LIGHT.fetch_xor(true, Ordering::Relaxed);
    with_ui(|u| u.adv.dirty = true);
}

/// The texture folder of the current theme: `dark` or `light`.
pub(crate) fn theme_dir() -> &'static str {
    if light() { "light" } else { "dark" }
}

pub(crate) fn hud_pos(k: usize) -> [f32; 2] {
    HUD_POS.lock().unwrap_or_else(|e| e.into_inner()).get(k).copied().unwrap_or([6.0, 6.0])
}

/// Move a HUD element (the HUD editor); saved with the UI state.
pub(crate) fn set_hud_pos(k: usize, at: [f32; 2]) {
    if let Some(p) = HUD_POS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(k) {
        *p = at;
    }
    with_ui(|u| u.adv.dirty = true);
}

pub(crate) fn reset_hud() {
    *HUD_POS.lock().unwrap_or_else(|e| e.into_inner()) = HUD_DEFAULT;
    with_ui(|u| u.adv.dirty = true);
}

/// The screen's colours in one theme. Rows keep the spec's colours (dark rows in both themes).
struct Theme {
    edge: u32,
    panel: u32,
    list: u32,
    rows: [u32; 2],
    slot_edge: u32,
    slot_fill: u32,
    dim: u32,
    title: u32,
    shadow: bool,
    button: u32,
    button_hot: u32,
    button_off: u32,
    glyph_off: u32,
    win: u32,
    popup: u32,
    hint: u32,
}

const DARK: Theme = Theme { edge: 0xFF1E_1E24, panel: 0xFF2C_2C36, list: 0xFF10_1010, rows: [0xFF10_1010, 0xFF20_2020], slot_edge: 0xFF0C_0C10,
    slot_fill: 0xFF1E_1E26, dim: 0xB000_0000, title: 0xFFE0_E0E0, shadow: true, button: 0xFF40_4050, button_hot: 0xFF60_6070,
    button_off: 0xFF30_3038, glyph_off: 0xFF70_7070, win: 0xFF38_3844, popup: 0xFF20_2028, hint: 0xFFAA_AAAA };

const LIGHT_THEME: Theme = Theme { edge: 0xFF55_555F, panel: 0xFFC6_C6CE, list: 0xFF25_2525, rows: [0xFF25_2525, 0xFF40_4040], slot_edge: 0xFF37_373F,
    slot_fill: 0xFF8B_8B95, dim: 0xA1FF_FFFF, title: 0xFF20_2028, shadow: false, button: 0xFF70_707C, button_hot: 0xFF90_909C,
    button_off: 0xFFA8_A8B0, glyph_off: 0xFF60_6068, win: 0xFF9C_9CA8, popup: 0xFF40_4048, hint: 0xFFCC_CCCC };

fn th() -> &'static Theme {
    if light() { &LIGHT_THEME } else { &DARK }
}

fn with_ui<T>(f: impl FnOnce(&mut Ui) -> T) -> T {
    let mut g = UI.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Ui::default))
}

const PRESET_FILE: &str = "sunnyevolution-presets.txt";

/// A world folder or address as a file name part.
fn safe_key(s: &str) -> String {
    let k: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).take(96).collect();
    k.trim_matches('.').to_owned()
}

/// The UI-state and preset files of the world or server in play: single-player inside the save
/// (`saves/<folder>/sunnyevolution/`), a server in a client file keyed by its address, anything else the shared
/// config files. None while no world is joined.
fn identity_paths(host: &dyn ClientHost) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let srv = host.client_session().client_server()?;
    if srv.integrated_local
        && let Some(f) = srv.save_folder.map(safe_key).filter(|f| !f.is_empty())
    {
        let d = host.instance_dir().join("saves").join(f).join("sunnyevolution");
        return Some((d.join("ui.txt"), d.join("presets.txt")));
    }
    if let Some(k) = srv.address.map(safe_key).filter(|k| !k.is_empty()) {
        let d = config_file(host, "sunnyevolution-servers");
        return Some((d.join(format!("{k}-ui.txt")), d.join(format!("{k}-presets.txt"))));
    }
    Some((config_file(host, UI_FILE), config_file(host, PRESET_FILE)))
}

fn write_path(p: &std::path::Path, text: &str) {
    let _ = p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(p, text));
}

/// The world or server the paths were last made for: integrated, save folder, address.
static IDENTITY: Mutex<Option<(bool, Option<String>, Option<String>)>> = Mutex::new(None);

/// Switch the state to the world or server now in play: the old one is saved if it changed, the new one loads on demand.
fn sync_identity(host: &dyn ClientHost) {
    // Perf budget: the paths are rebuilt only when the world or server in play changes.
    {
        let Some(srv) = host.client_session().client_server() else { return };
        let mut g = IDENTITY.lock().unwrap_or_else(|e| e.into_inner());
        let same = g.as_ref().is_some_and(|(i, f, a)| {
            *i == srv.integrated_local && f.as_deref() == srv.save_folder && a.as_deref() == srv.address
        });
        if same && with_ui(|u| u.ui_path.is_some()) {
            return;
        }
        *g = Some((srv.integrated_local, srv.save_folder.map(str::to_owned), srv.address.map(str::to_owned)));
    }
    let Some((up, pp)) = identity_paths(host) else { return };
    with_ui(|u| {
        if u.ui_path.as_ref() == Some(&up) {
            return;
        }
        if let Some(old) = &u.ui_path
            && u.adv.dirty
        {
            write_path(old, &ser_ui(&u.adv));
        }
        u.adv = Adv::default();
        u.presets.clear();
        u.loaded = false;
        u.selected = None;
        u.scroll = 0;
        u.ui_path = Some(up);
        u.preset_path = Some(pp);
    });
}

/// Read a state file, falling back to the old shared one (so the first visit to a world starts from it).
fn read_state(path: &std::path::Path, legacy: &str, host: &dyn Host) -> Option<Vec<u8>> {
    std::fs::read(path).or_else(|_| std::fs::read(config_file(host, legacy))).ok()
}

fn load_presets(host: &dyn Host) {
    let (done, path) = with_ui(|u| (u.loaded, u.preset_path.clone()));
    let Some(path) = path else { return };
    if done {
        return;
    }
    let mut out = Vec::new();
    if let Some(bytes) = read_state(&path, PRESET_FILE, host) {
        // name|type,global,slot,key,value;...
        for line in String::from_utf8_lossy(&bytes).lines() {
            let Some((name, rest)) = line.split_once('|') else { continue };
            let mut p = Preset { name: name.to_owned(), entries: Vec::new() };
            for e in rest.split(';').filter(|e| !e.is_empty()) {
                let f: Vec<&str> = e.split(',').collect();
                if f.len() != 5 {
                    continue; // unreadable entries are skipped
                }
                if let (Ok(t), Ok(s), Ok(v)) = (f[0].parse::<u8>(), f[2].parse::<i8>(), f[4].parse::<f64>()) {
                    p.entries.push((t, f[1] == "1", s, f[3].to_owned(), v));
                }
            }
            out.push(p);
        }
    }
    with_ui(|u| {
        u.presets = out;
        u.loaded = true;
    });
}

fn save_presets(_host: &dyn Host) {
    let (text, path): (String, _) = with_ui(|u| (u.presets.iter().map(|p| {
        let entries: Vec<String> = p.entries.iter().map(|(t, g, s, k, v)| format!("{t},{},{s},{k},{v}", if *g { 1 } else { 0 })).collect();
        format!("{}|{}\n", p.name.replace('|', "/"), entries.join(";"))
    }).collect(), u.preset_path.clone()));
    if let Some(p) = path {
        write_path(&p, &text);
    }
}

fn configurable(host: &dyn ClientHost) -> Vec<(i32, ItemStack, Grid)> {
    let Some(p) = host.local_player() else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0..41 {
        let s = p.with_inventory(host, |inv| inv.get(inv_index(real_slot(i))).and_then(|s| s.project())).flatten();
        if let Some(s) = s
            && let Some(g) = super::items::grid(host, &s)
            && !props(&g).is_empty()
        {
            out.push((i, s, g));
        }
    }
    out
}

fn selected(host: &dyn ClientHost) -> Option<(i32, ItemStack, Grid)> {
    let items = configurable(host);
    let sel = with_ui(|u| u.selected);
    match sel.and_then(|s| items.iter().find(|(i, ..)| *i == s).cloned()) {
        Some(x) => Some(x),
        None => {
            let first = items.into_iter().next();
            with_ui(|u| u.selected = first.as_ref().map(|x| x.0));
            first
        }
    }
}

const W: f32 = 218.0;
const H: f32 = 230.0;
const LIST_TOP: f32 = 30.0;
const ROW: f32 = 22.0;
const ROWS: usize = 4;

pub(crate) fn screen(host: &dyn ClientHost) -> MenuScreen {
    sync_identity(host);
    with_ui(|u| {
        u.adv.pinit = false;
        u.open = true;
        u.held = 0;
        u.scroll = 0;
        u.adv.drag = None;
        u.adv.popup = None;
        u.adv.focus = None;
    });
    let layout = MenuScreenLayout { width: W, height: H, slots: Vec::new(), inventory_x: INV_X, inventory_y: INV_Y,
        own_labels: true, own_background: true, ..MenuScreenLayout::default() };
    MenuScreen::new(layout)
        .with_draw(|host, frame, dc| draw(host, dc, frame.origin, frame.at, [frame.gui_size[0] as f32, frame.gui_size[1] as f32]))
        .with_click(|host, frame, right| click(host, frame.origin, frame.at, right))
        .with_tooltip(|host, frame, _slot, lines| tooltip(host, frame.origin, frame.at, lines))
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn shift(host: &dyn ClientHost) -> bool {
    host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift")
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2], gui: [f32; 2]) {
    sync_identity(host);
    load_presets(host);
    ensure_loaded(host);
    load_words(host);
    let now = host.millis();
    with_ui(|u| update_panel(&mut u.adv, o, gui, now));
    place_slots(host, o);
    draw_panel(host, d, o, mouse);
    let sn = snap(host);
    draw_slot_layer(host, d, o, mouse, &sn);
    draw_adv(host, d, o, mouse, gui);
}

/// The panel's mode: 0 simple, 1 advanced, 2 advanced and minimised.
fn mode_of(a: &Adv) -> u8 {
    if !a.on { 0 } else if a.min { 2 } else { 1 }
}

/// Where the panel belongs in a mode, absolute: simple is the centred frame, the others sit on the screen's bottom edge.
fn target_panel(mode: u8, o: [f32; 2], gui: [f32; 2]) -> [f32; 4] {
    match mode {
        0 => [o[0], o[1], W, H],
        m => {
            let h = if m == 2 { MIN_H } else { VP_H };
            [o[0], (gui[1] - h).max(0.0), W, h]
        }
    }
}

/// Panel animation: a mode change moves the panel linearly to its new place at 0.15 of the change per tick (1/3 s).
fn update_panel(a: &mut Adv, o: [f32; 2], gui: [f32; 2], now: u64) {
    let md = mode_of(a);
    let target = target_panel(md, o, gui);
    if !a.pinit {
        a.pinit = true;
        a.pmode = md;
        a.panel = target;
        a.pfrom = target;
        a.pt0 = now;
        a.settled = true;
        return;
    }
    if md != a.pmode {
        a.pmode = md;
        a.pfrom = a.panel;
        a.pt0 = now;
    }
    let t = (now.saturating_sub(a.pt0) as f32 / 333.0).clamp(0.0, 1.0);
    for k in 0..4 {
        a.panel[k] = a.pfrom[k] + (target[k] - a.pfrom[k]) * t;
    }
    a.settled = t >= 1.0;
}

/// Screen slot index (0..41: hotbar, main, armour feet..head, offhand) to its place in the menu's player slots
/// (main rows, then the hotbar). Only 0..36 are menu slots.
fn menu_slot(i: i32) -> usize {
    if i < 9 { 27 + i as usize } else { (i - 9) as usize }
}

/// The 18 x 18 box of screen slot `i` for a panel at `p` (absolute). None while the inventory is hidden (the panel is
/// minimised or still too short to hold it).
fn slot_box(p: [f32; 4], i: i32) -> Option<[f32; 4]> {
    if p[3] < VP_H - 0.5 {
        return None;
    }
    let (x0, y0) = (p[0] + INV_X - 1.0, p[1] + p[3] - 84.0);
    match i {
        0..=8 => Some([x0 + i as f32 * 18.0, y0 + 58.0, 18.0, 18.0]),
        9..=35 => Some([x0 + ((i - 9) % 9) as f32 * 18.0, y0 + ((i - 9) / 9) as f32 * 18.0, 18.0, 18.0]),
        36..=39 => Some([x0 - 20.0, y0 + (39 - i) as f32 * 18.0, 18.0, 18.0]),
        40 => Some([x0 + 164.0, y0 + 58.0, 18.0, 18.0]),
        _ => None,
    }
}

fn slot_at(p: [f32; 4], m: [f32; 2]) -> Option<i32> {
    (0..41).find(|i| slot_box(p, *i).is_some_and(|b| inside(b, m)))
}

/// Move the 36 real slots to where the panel puts them (hidden while minimised). A slot already there costs nothing.
fn place_slots(host: &dyn ClientHost, o: [f32; 2]) {
    let p = with_ui(|u| u.adv.panel);
    for i in 0..36 {
        let pos = slot_box(p, i).map(|b| [b[0] + 1.0 - o[0], b[1] + 1.0 - o[1]]);
        let _ = host.set_screen_slot(super::ui::CONFIG_MENU, menu_slot(i), pos);
    }
}

fn stack_at(host: &dyn ClientHost, i: i32) -> Option<ItemStack> {
    let p = host.local_player()?;
    p.with_inventory(host, |inv| inv.get(inv_index(real_slot(i))).and_then(|s| s.project())).flatten()
}

fn pretty(id: &str) -> String {
    id.rsplit(':').next().unwrap_or("").split('_').map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// Slot frames, the armour and offhand icons, and the overlays (13 "Slot overlays"): configurable items get an orange to
/// yellow border, every other slot is dimmed, the selected item gets a red wash in simple mode.
fn draw_slot_layer(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2], sn: &Snap) {
    let (p, adv, sel) = with_ui(|u| (u.adv.panel, u.adv.on, u.selected));
    let m = [o[0] + mouse[0], o[1] + mouse[1]];
    let t = th();
    for i in 0..41 {
        let Some(b) = slot_box(p, i) else { continue };
        d.fill(b, t.slot_edge);
        d.fill(shrink(b, 1.0), t.slot_fill);
        if i >= 36 {
            match stack_at(host, i) {
                Some(s) => {
                    d.item_stack(&s, [b[0] + 1.0, b[1] + 1.0], 16.0);
                }
                None => {
                    let icon = ["container/slot/boots", "container/slot/leggings", "container/slot/chestplate", "container/slot/helmet", "container/slot/shield"][(i - 36) as usize];
                    d.sprite(icon, [0.0, 0.0, 16.0, 16.0], [b[0] + 1.0, b[1] + 1.0, 16.0, 16.0], None);
                }
            }
        }
        if sn.items.iter().any(|it| it.slot == i) {
            d.fill([b[0], b[1], b[2], 1.0], 0xFFF4_5905);
            d.fill([b[0], b[1] + b[3] - 1.0, b[2], 1.0], 0xFFFB_E555);
            d.fill_gradient([b[0], b[1], 1.0, b[3]], 0xFFF4_5905, 0xFFFB_E555);
            d.fill_gradient([b[0] + b[2] - 1.0, b[1], 1.0, b[3]], 0xFFF4_5905, 0xFFFB_E555);
            if !adv && sel == Some(i) {
                d.fill(shrink(b, 1.0), 0x80FF_0000);
            }
        } else {
            d.fill(b, t.dim);
        }
        if i >= 36 && inside(b, m) {
            d.fill(shrink(b, 1.0), 0x80FF_FFFF);
        }
    }
}

/// Draws over the items (wire to `screen_render_post`): dims the occupied slots that hold nothing configurable, which
/// `draw` can only do behind the items. Optional; without it those slots are dimmed behind their item only.
#[allow(dead_code)] // optional: not wired, it would also dim tooltips over slots (STATUS.md)
pub(crate) fn render_post(host: &dyn ClientHost, d: &mut dyn DrawContext, scr: &ScreenView<'_>) {
    if !is_ours(scr) {
        return;
    }
    let p = with_ui(|u| u.adv.panel);
    let sn = snap(host);
    for i in 0..36 {
        let Some(b) = slot_box(p, i) else { continue };
        if !sn.items.iter().any(|it| it.slot == i) && stack_at(host, i).is_some() {
            d.fill(b, th().dim);
        }
    }
}

fn draw_panel(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let (adv, min, p, settled) = with_ui(|u| (u.adv.on, u.adv.min, u.adv.panel, u.adv.settled));
    let po = [p[0], p[1]];
    let t = th();
    d.fill(p, t.edge);
    d.fill(shrink(p, 1.0), t.panel);
    // Header: < item > and the title.
    let sel = selected(host);
    let name = sel.as_ref().map(|(_, s, _)| s.item().id(host).unwrap_or("").rsplit(':').next().unwrap_or("").replace('_', " "));
    // "Configure <item>" only in simple mode with an item selected (just the name when that does not fit).
    let title = match name.as_ref().filter(|_| !adv) {
        Some(n) => {
            let full = word(wd::CONFIGURE).replace("%1$s", n);
            if d.text_width(&full) > W - 110.0 { n.clone() } else { full }
        }
        None => lang(host, "gui.sunnyevolution.config.title", "Configure Equipment"),
    };
    let tw = d.text_width(&title);
    d.text(&title, [po[0] + (W - tw) / 2.0, po[1] + 5.0], t.title, t.shadow);
    d.text("<", [po[0] + 40.0, po[1] + 5.0], 0xFFFF_D070, false);
    d.text(">", [po[0] + W - 48.0, po[1] + 5.0], 0xFFFF_D070, false);
    let abs = [o[0] + mouse[0], o[1] + mouse[1]];
    for (k, (r, glyph, on)) in header_buttons(adv, min).into_iter().enumerate() {
        let r = [po[0] + r[0], po[1] + r[1], r[2], r[3]];
        let enabled = header_enabled(k, adv);
        let col = if !enabled { t.button_off } else if on { 0xFF33_AA33 } else if inside(r, abs) { t.button_hot } else { t.button };
        d.fill(r, col);
        ctext(d, glyph, r, if enabled { 0xFFE0_E0E0 } else { t.glyph_off });
    }
    // The list and the preset strip belong to the settled simple panel, which is the frame at `o`.
    if adv || !settled {
        return;
    }
    // Presets strip: [Save] and the saved presets' apply buttons.
    let presets = with_ui(|u| u.presets.clone());
    d.fill([o[0] + 4.0, o[1] + 16.0, 30.0, 11.0], t.button);
    d.text("Save", [o[0] + 7.0, o[1] + 18.0], 0xFF55_FF55, false);
    for (k, p) in presets.iter().take(PRESET_KEYS).enumerate() {
        let x = o[0] + 36.0 + k as f32 * 20.0;
        d.fill([x, o[1] + 16.0, 19.0, 11.0], t.button);
        d.text(&format!("P{}", k + 1), [x + 3.0, o[1] + 18.0], 0xFFFF_D070, false);
        let _ = p;
    }
    // The list area.
    let list_h = ROWS as f32 * ROW;
    d.fill([o[0] + 15.0, o[1] + LIST_TOP, W - 30.0, list_h], t.list);
    let Some((_, stack, g)) = sel else {
        let t = word(wd::EMPTY);
        let w = d.text_width(&t);
        d.text(&t, [o[0] + (W - w) / 2.0, o[1] + LIST_TOP + list_h / 2.0 - 4.0], th().hint, false);
        return;
    };
    let list = props(&g);
    let scroll = with_ui(|u| u.scroll.min(list.len().saturating_sub(ROWS)));
    let globals = with_ui(|u| u.globals.clone());
    for (n, p) in list.iter().enumerate().skip(scroll).take(ROWS) {
        let y = o[1] + LIST_TOP + (n - scroll) as f32 * ROW;
        let x0 = o[0] + 15.0;
        let w = W - 30.0;
        d.fill([x0, y, w, ROW], t.rows[n % 2]);
        d.text(p.label, [x0 + 10.0, y + 1.0], 0xFFFF_AA00, false);
        // Global toggle (not for module properties).
        if !p.module {
            let on = globals.contains(p.key);
            d.fill([x0 + 1.0, y + 1.0, 8.0, 8.0], if on { 0xFF33_CC33 } else { 0xFF55_5555 });
        }
        let v = super::screens::setting(&stack, p.key, p.default);
        let hot = inside([x0, y + 10.0, w, 12.0], [mouse[0] + o[0], mouse[1] + o[1]]) || inside([15.0, y - o[1] + 10.0, w, 12.0], mouse);
        if !p.toggle {
            d.text("<", [x0 + 2.0, y + 12.0], 0xFFE0_E0E0, false);
            d.text(">", [x0 + w - 8.0, y + 12.0], 0xFFE0_E0E0, false);
            let tx = x0 + 12.0;
            let tw = w - 24.0;
            d.fill([tx, y + 15.0, tw, 2.0], 0xFF80_8080);
            let f = if p.max > p.min { ((v - p.min) / (p.max - p.min)) as f32 } else { 0.0 };
            d.fill([tx + f * tw - 3.0, y + 12.0, 6.0, 8.0], if hot { 0xFF90_FFFF } else { 0xFFE0_E0E0 });
        }
        let vt = format(p, v);
        let vw = d.text_width(&vt);
        d.text(&vt, [x0 + (w - vw) / 2.0, y + 12.0], if hot { 0xFF55_FFFF } else { 0xFF00_AAAA }, false);
    }
    // Scroll arrows when the list overflows.
    if list.len() > ROWS {
        d.text("^", [o[0] + W - 12.0, o[1] + LIST_TOP], 0xFFE0_E0E0, false);
        d.text("v", [o[0] + W - 12.0, o[1] + LIST_TOP + list_h - 9.0], 0xFFE0_E0E0, false);
    }
}

fn tooltip(host: &dyn ClientHost, o: [f32; 2], at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let panel = with_ui(|u| u.adv.panel);
    if let Some(i) = slot_at(panel, [o[0] + at[0], o[1] + at[1]])
        && i >= 36
        && let Some(st) = stack_at(host, i)
    {
        lines.push((Text::literal(pretty(st.item().id(host).unwrap_or(""))), u32::MAX));
    }
    if let Some(i) = slot_at(panel, [o[0] + at[0], o[1] + at[1]])
        && i >= 36
    {
        lines.push((Text::literal(lang(host, "gui.sunnyevolution.config.equip_help", "Click with an item to swap it in, Shift + click to move it to the inventory")), 0xAAAAAA));
    }
    adv_tooltip(host, o, at, lines);
    if with_ui(|u| u.adv.on) {
        return;
    }
    if inside([4.0, 16.0, 30.0, 11.0], at) {
        lines.push((Text::literal("Save the selected item's settings as a preset"), u32::MAX));
    }
    let presets = with_ui(|u| u.presets.clone());
    for (k, p) in presets.iter().take(PRESET_KEYS).enumerate() {
        if inside([36.0 + k as f32 * 20.0, 16.0, 19.0, 11.0], at) {
            lines.push((Text::literal(format!("Apply preset \"{}\" (key: preset {})", p.name, k + 1)), u32::MAX));
            lines.push((Text::literal("Shift + click: delete"), 0xAAAAAA));
        }
    }
    let _ = host;
}

/// Button id for a row action.
fn id(slot: i32, prop: usize, op: i32, value: i32) -> i32 {
    (slot & 0x3F) << 24 | (prop as i32 & 0x3F) << 18 | (op & 7) << 15 | (value & 0x7FFF)
}

fn click(host: &dyn ClientHost, o: [f32; 2], at: [f32; 2], right: bool) -> Option<i32> {
    // The header and the advanced mode are handled by the screen hooks (`press_inner`); this is the settled simple panel.
    let _ = o;
    if with_ui(|u| u.adv.on || !u.adv.settled) {
        return None;
    }
    let sel = selected(host);
    // Presets.
    if inside([4.0, 16.0, 30.0, 11.0], at) {
        let (slot, stack, g) = sel?;
        let kind = super::items::host_of(our_path(host, &stack)?.as_str())?.0 as u8;
        let globals = with_ui(|u| u.globals.clone());
        let entries = props(&g).into_iter().map(|p| {
            let gl = globals.contains(p.key) && !p.module;
            (kind, gl, slot as i8, p.key.to_owned(), super::screens::setting(&stack, p.key, p.default))
        }).collect();
        with_ui(|u| {
            let n = u.presets.len() + 1;
            if u.presets.len() < PRESET_KEYS {
                u.presets.push(Preset { name: format!("Preset {n}"), entries });
            }
        });
        save_presets(host);
        return None;
    }
    for k in 0..PRESET_KEYS {
        if inside([36.0 + k as f32 * 20.0, 16.0, 19.0, 11.0], at) {
            if shift(host) {
                with_ui(|u| {
                    if k < u.presets.len() {
                        u.presets.remove(k);
                    }
                });
                save_presets(host);
            } else {
                queue_preset(k);
            }
            return None;
        }
    }
    // Scroll arrows.
    let (slot, stack, g) = sel?;
    let list = props(&g);
    if list.len() > ROWS && inside([W - 14.0, LIST_TOP, 12.0, 10.0], at) {
        with_ui(|u| u.scroll = u.scroll.saturating_sub(1));
        return None;
    }
    if list.len() > ROWS && inside([W - 14.0, LIST_TOP + ROWS as f32 * ROW - 10.0, 12.0, 10.0], at) {
        with_ui(|u| u.scroll = (u.scroll + 1).min(list.len() - ROWS));
        return None;
    }
    let scroll = with_ui(|u| u.scroll).min(list.len().saturating_sub(ROWS));
    let n = ((at[1] - LIST_TOP) / ROW).floor();
    if n < 0.0 || n >= ROWS as f32 || at[0] < 15.0 || at[0] > W - 15.0 {
        return None;
    }
    let k = n as usize + scroll;
    let p = list.get(k)?;
    let y = at[1] - LIST_TOP - n * ROW;
    let x = at[0] - 15.0;
    let w = W - 30.0;
    // Global toggle.
    if !p.module && y < 10.0 && x < 10.0 {
        let key = p.key;
        with_ui(|u| {
            if !u.globals.remove(key) {
                u.globals.insert(key.to_owned());
            }
        });
        return None;
    }
    if y < 10.0 {
        return None;
    }
    let global = with_ui(|u| u.globals.contains(p.key)) && !p.module;
    let g4 = if global { 4 } else { 0 };
    let _ = stack;
    if p.toggle {
        return Some(id(slot, k, 2 + g4, 0));
    }
    let sh = shift(host) as i32;
    if x < 12.0 || right {
        return Some(id(slot, k, g4, sh));
    }
    if x > w - 12.0 {
        return Some(id(slot, k, 1 + g4, sh));
    }
    let f = ((x - 12.0) / (w - 24.0)).clamp(0.0, 1.0);
    Some(id(slot, k, 3 + g4, (f * 32767.0) as i32))
}

static PENDING_PRESET: Mutex<Option<usize>> = Mutex::new(None);

fn queue_preset(k: usize) {
    *PENDING_PRESET.lock().unwrap_or_else(|e| e.into_inner()) = Some(k);
}

/// Send a preset's entries to the server (payload).
fn send_preset(host: &mut dyn ClientHost, k: usize) {
    sync_identity(&*host);
    load_presets(&*host);
    let Some(p) = with_ui(|u| u.presets.get(k).cloned()) else { return };
    send_entries(host, &p.name, &p.entries);
}

/// The preset payload: name, then (global, item type, slot, value, key) per entry.
fn send_entries(host: &mut dyn ClientHost, name: &str, entries: &[(u8, bool, i8, String, f64)]) {
    let mut b = Vec::new();
    let name = name.as_bytes();
    let n = name.len().min(255);
    b.push(n as u8);
    b.extend_from_slice(&name[..n]);
    for (t, g, s, key, v) in entries {
        b.push(*g as u8);
        b.push(*t);
        b.push(*s as u8);
        b.extend_from_slice(&v.to_le_bytes());
        b.push(key.len().min(255) as u8);
        b.extend_from_slice(&key.as_bytes()[..key.len().min(255)]);
    }
    let _ = host.send_payload_to_server(&PayloadId(PRESET_CHANNEL.into()), PayloadBytes(b));
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for k in 1..=PRESET_KEYS {
        r.register_key_mapping(KeyRegistration::new(&format!("preset_{k}"), "key.keyboard.unknown")
            .label(&format!("key.sunnyevolution.preset_{k}")).category("key.categories.sunnyevolution").context(KeyConflictContext::InGame));
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(PRESET_CHANNEL.into()), Arc::new(PresetIn));
}

/// The preset keys' ids and handles, resolved once (perf budget: no id text or lookup per key per tick).
const PRESET_IDS: [&str; PRESET_KEYS] = ["preset_1", "preset_2", "preset_3", "preset_4", "preset_5", "preset_6", "preset_7", "preset_8", "preset_9"];
static PRESET_KEY_HANDLES: [KeyHandle; PRESET_KEYS] = [const { KeyHandle::new(None) }; PRESET_KEYS];

/// Client tick: preset keys (in game), presets clicked on the screen, hold-to-peek.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    sync_identity(&*host);
    ensure_loaded(&*host);
    if let Some(k) = PENDING_PRESET.lock().unwrap_or_else(|e| e.into_inner()).take() {
        send_preset(host, k);
    }
    // Header buttons and armour / offhand clicks from the screen hooks, which only get a shared host.
    let (hud, grid, ops) = with_ui(|u| (std::mem::take(&mut u.req_hud), std::mem::take(&mut u.req_grid), std::mem::take(&mut u.slot_ops)));
    if !ops.is_empty()
        && let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host))
        && menu.kind(&*host).flatten().as_deref() == Some(super::ui::CONFIG_MENU)
    {
        for b in ops {
            let _ = menu.click_button(host, b);
        }
    }
    if grid {
        // The server opens the grid for the main-hand item (its own choice, as for C), replacing this screen.
        let _ = host.send_payload_to_server(&PayloadId(super::ui::CHANNEL.into()), PayloadBytes(vec![0]));
    }
    if hud {
        host.mod_screen_open(super::ui::MOD_ID);
    }
    for k in 1..=PRESET_KEYS {
        let pressed = key_clicked(&PRESET_KEY_HANDLES[k - 1], host, PRESET_IDS[k - 1]);
        if pressed {
            send_preset(host, k - 1);
        }
    }
    // Hold-to-peek: C held more than 10 ticks after opening; releasing it closes the screen.
    let open = host.local_player().and_then(|p| p.container_menu(&*host)).and_then(|m| m.kind(&*host)).flatten()
        .is_some_and(|k| k == super::ui::CONFIG_MENU);
    poll_binds(host, open);
    flush(host, open);
    if !open {
        with_ui(|u| {
            u.open = false;
            u.adv.drag = None;
            u.adv.popup = None;
            u.adv.focus = None;
        });
        save_if_dirty(&*host);
        return;
    }
    if with_ui(|u| u.adv.drag.is_none()) {
        save_if_dirty(&*host);
    }
    let down = host.is_key_down("key.keyboard.c");
    let close = with_ui(|u| {
        if down {
            u.held += 1;
            false
        } else {
            let c = u.held > 10;
            u.held = 0;
            c
        }
    });
    if close {
        host.close_screen();
    }
}

// ---- Advanced mode (13-screens.md "Floating windows, groups and presets") --------------------------------------------
//
// The layout of a MenuScreen is fixed when it opens (the 218 x 230 frame, centred). The advanced panel is therefore drawn
// by this file at its own place (`target_panel`: 97 or 15 high on the screen's bottom edge), animated by `update_panel`, and
// the inventory slots follow it through `set_screen_slot` (`place_slots`; hidden while minimised). All windows are drawn in
// `draw`, and their input comes from the screen hooks below.

const VP_H: f32 = 97.0;
const MIN_H: f32 = 15.0;
const HDR: f32 = 12.0;
const RH: f32 = 22.0;
const INV_X: f32 = 28.0;
const INV_Y: f32 = H - 83.0;
const MAX_WINS: usize = 64;
const UI_FILE: &str = "sunnyevolution-ui.txt";

/// Header buttons, panel-relative (13 "Header buttons", 3 px inside the corners, 1 px apart): left the advanced toggle,
/// options (gear) and the HUD editor; right, from the corner inwards, the theme toggle, minimise and the module grid.
fn header_buttons(adv: bool, min: bool) -> Vec<([f32; 4], &'static str, bool)> {
    let right = |k: usize| W - 13.0 - k as f32 * 11.0;
    vec![
        ([3.0, 3.0, 10.0, 10.0], "A", adv),
        ([14.0, 3.0, 10.0, 10.0], "*", false),
        ([25.0, 3.0, 10.0, 10.0], "H", false),
        ([right(0), 3.0, 10.0, 10.0], if light() { "L" } else { "D" }, false),
        ([right(1), 3.0, 10.0, 10.0], if min { "v" } else { "^" }, min),
        ([right(2), 3.0, 10.0, 10.0], "#", false),
    ]
}

/// Options and minimise work only in advanced mode.
fn header_enabled(k: usize, adv: bool) -> bool {
    adv || !matches!(k, 1 | 4)
}

/// One of our config icons (`tools/make_config_icons.py`: 8 x 8, or 16 x 16 for `bin` and `new_group`) filling `r`.
fn icon(d: &mut dyn DrawContext, name: &str, r: [f32; 4], a: f32) {
    let px = if matches!(name, "bin" | "new_group") { 16.0 } else { 8.0 };
    let _ = d.sprite(&format!("sunnyevolution:config/{name}"), [0.0, 0.0, px, px], r, Some(ca(0xFFFF_FFFF, a)));
}

fn ctext(d: &mut dyn DrawContext, s: &str, r: [f32; 4], col: u32) {
    let tw = d.text_width(s);
    d.text(s, [r[0] + (r[2] - tw) / 2.0, r[1] + (r[3] - 8.0) / 2.0], col, false);
}

/// `c` with its alpha multiplied by `a`.
fn ca(c: u32, a: f32) -> u32 {
    let al = (((c >> 24) as f32) * a) as u32;
    (al << 24) | (c & 0x00FF_FFFF)
}

fn shrink(r: [f32; 4], by: f32) -> [f32; 4] {
    [r[0] + by, r[1] + by, (r[2] - 2.0 * by).max(0.0), (r[3] - 2.0 * by).max(0.0)]
}

// ---- Words of the advanced mode (lang keys with their English fallback; looked up once a frame in `draw`) ----

mod wd {
    pub const DROP_HERE: usize = 0;
    pub const APPLY: usize = 1;
    pub const NOT_BOUND: usize = 2;
    pub const GROUP: usize = 3;
    pub const T_MOVE: usize = 4;
    pub const T_COPY: usize = 5;
    pub const T_DELETE: usize = 6;
    pub const T_COLLAPSE: usize = 7;
    pub const T_EXPAND: usize = 8;
    pub const T_EDIT_PRESET: usize = 9;
    pub const T_PRESET: usize = 10;
    pub const T_PRESET_NOTE: usize = 11;
    pub const T_GBIND: usize = 12;
    pub const T_KEYBIND: usize = 13;
    pub const T_ROW_MOVE: usize = 14;
    pub const T_ROW_COPY: usize = 15;
    pub const T_ROW_DELETE: usize = 16;
    pub const T_GLOBAL: usize = 17;
    pub const T_GLOBAL_NOTE: usize = 18;
    pub const T_MISSING: usize = 19;
    pub const T_DELZONE: usize = 20;
    pub const T_NEWGRP: usize = 21;
    pub const T_DROP_DELETE: usize = 22;
    pub const T_ADD_GROUP: usize = 23;
    pub const T_NEW_GROUP: usize = 24;
    pub const EMPTY: usize = 25;
    pub const OPT: usize = 26; // 26..31: the six option names
    pub const SHOWN: usize = 32;
    pub const HIDDEN: usize = 33;
    pub const ENABLED: usize = 34;
    pub const DISABLED: usize = 35;
    pub const CONFIGURE: usize = 36;
    pub const T_NAME: usize = 37;
    pub const T_RESIZE: usize = 38;
    pub const T_APPLY: usize = 39;
}

/// (lang key, English) per `wd` index; the same keys are in tools/static/lang_*.json.
const WORDS_EN: [(&str, &str); 40] = [
    ("gui.sunnyevolution.config.drop_here", "Drop Property Here"),
    ("gui.sunnyevolution.config.apply_preset", "Apply Preset"),
    ("gui.sunnyevolution.config.not_bound", "Not Bound"),
    ("gui.sunnyevolution.config.group", "Group"),
    ("gui.sunnyevolution.config.tip.move", "Drag to move"),
    ("gui.sunnyevolution.config.tip.copy", "Copy Group"),
    ("gui.sunnyevolution.config.tip.delete", "Delete"),
    ("gui.sunnyevolution.config.tip.collapse", "Collapse Group"),
    ("gui.sunnyevolution.config.tip.expand", "Expand Group"),
    ("gui.sunnyevolution.config.tip.edit_preset", "Edit Preset Properties"),
    ("gui.sunnyevolution.config.tip.preset", "Toggle preset mode"),
    ("gui.sunnyevolution.config.tip.preset_note", "Turns this group into a preset: its values are stored and applied only on demand."),
    ("gui.sunnyevolution.config.tip.global_bind", "Global binding: the key also applies this preset while this screen is closed, even if it clashes with another binding."),
    ("gui.sunnyevolution.config.tip.key_bind", "Click, then press a key (with Shift, Ctrl or Alt). Esc clears the binding."),
    ("gui.sunnyevolution.config.tip.row_move", "Click: take this property out of the group"),
    ("gui.sunnyevolution.config.tip.row_copy", "Shift + click: copy it out"),
    ("gui.sunnyevolution.config.tip.row_delete", "Ctrl + click: remove it"),
    ("gui.sunnyevolution.config.tip.global", "Global mode applies this property to all equipment of the same type."),
    ("gui.sunnyevolution.config.tip.global_note", "The value shown may not match every item."),
    ("gui.sunnyevolution.config.tip.missing", "Item not available."),
    ("gui.sunnyevolution.config.tip.delete_zone", "Drop a property or group here to delete it."),
    ("gui.sunnyevolution.config.tip.new_group", "Add a New Property Group"),
    ("gui.sunnyevolution.config.tip.drop_delete", "Drop to delete."),
    ("gui.sunnyevolution.config.tip.add_to_group", "Add to Group"),
    ("gui.sunnyevolution.config.tip.create_group", "Drop to Create Group"),
    ("gui.sunnyevolution.config.empty", "Select a configurable item to get started."),
    ("gui.sunnyevolution.config.opt.unavailable", "Unavailable"),
    ("gui.sunnyevolution.config.opt.snapping", "Snapping"),
    ("gui.sunnyevolution.config.opt.visualization", "Visualization"),
    ("gui.sunnyevolution.config.opt.new_group", "\"New Group\" Button"),
    ("gui.sunnyevolution.config.opt.delete_zone", "\"Delete Zone\""),
    ("gui.sunnyevolution.config.opt.crossover", "Advanced Crossover"),
    ("gui.sunnyevolution.config.opt.shown", "Shown"),
    ("gui.sunnyevolution.config.opt.hidden", "Hidden"),
    ("gui.sunnyevolution.config.opt.enabled", "Enabled"),
    ("gui.sunnyevolution.config.opt.disabled", "Disabled"),
    ("gui.sunnyevolution.config.configure_item", "Configure %1$s"),
    ("gui.sunnyevolution.config.tip.name", "Click to rename the group"),
    ("gui.sunnyevolution.config.tip.resize", "Drag to resize"),
    ("gui.sunnyevolution.config.tip.apply", "Sends every stored value of this preset to your items."),
];

static WORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Look the words up in the selected language (once a frame, from `draw`).
fn load_words(host: &dyn ClientHost) {
    let v: Vec<String> = WORDS_EN.iter().map(|(k, en)| lang(host, k, en)).collect();
    *WORDS.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// Word `k` (`wd`) in the selected language, English before the first frame.
fn word(k: usize) -> String {
    WORDS.lock().unwrap_or_else(|e| e.into_inner()).get(k).cloned().unwrap_or_else(|| WORDS_EN.get(k).map_or("", |w| w.1).to_owned())
}

#[derive(Clone, Copy)]
struct Opts {
    unavail: bool,
    snap: bool,
    vis: bool,
    newgrp: bool,
    delzone: bool,
    cross: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { unavail: true, snap: true, vis: true, newgrp: true, delzone: true, cross: false }
    }
}

fn opt_mut(o: &mut Opts, i: usize) -> &mut bool {
    match i {
        0 => &mut o.unavail,
        1 => &mut o.snap,
        2 => &mut o.vis,
        3 => &mut o.newgrp,
        4 => &mut o.delzone,
        _ => &mut o.cross,
    }
}

fn opt_label(i: usize, o: &Opts) -> String {
    let mut c = *o;
    let on = *opt_mut(&mut c, i);
    let shown = matches!(i, 0 | 3 | 4);
    let state = match (shown, on) {
        (true, true) => wd::SHOWN,
        (true, false) => wd::HIDDEN,
        (false, true) => wd::ENABLED,
        (false, false) => wd::DISABLED,
    };
    format!("{}: {}", word(wd::OPT + i.min(5)), word(state))
}

/// One property of one item, kept by a window (13: item type, owner, property id, global flag, stored value, range).
#[derive(Clone)]
struct Entry {
    kind: u8,
    /// Screen slot index (0..41) of the owner item when the entry was made.
    slot: i32,
    key: String,
    label: String,
    global: bool,
    module: bool,
    integer: bool,
    toggle: bool,
    fmt: u8,
    min: f64,
    max: f64,
    def: f64,
    value: f64,
}

#[derive(Clone)]
struct Win {
    id: u32,
    group: bool,
    preset: bool,
    collapsed: bool,
    manual_h: bool,
    gbind: bool,
    name: String,
    key: String,
    mods: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scroll: f32,
    entries: Vec<Entry>,
}

#[derive(Clone)]
enum Drag {
    /// `attach`: 0 a plain drag (ends on release); 1 a window just made "attached to the mouse" (a release after moving
    /// less than 3 px keeps it attached, as `attach` 2, until the next press); 2 attached until the next press.
    /// `from`: where the press was. `pre`: the windows it already overlapped when the drag began (snapping only pushes it
    /// out of windows it newly overlaps).
    Move { id: u32, grab: [f32; 2], attach: u8, from: [f32; 2], pre: Vec<u32> },
    Resize { id: u32, edges: u8, mouse: [f32; 2], start: [f32; 4] },
    Slider { id: u32, e: usize, x0: f32, x1: f32 },
}

#[derive(Clone)]
enum Popup {
    Props { slot: i32, at: [f32; 2] },
    Options { at: [f32; 2] },
}

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Name(u32),
    Key(u32),
}

#[derive(Default)]
struct Pending {
    sets: Vec<((u32, usize), i32)>,
    once: Vec<i32>,
    apply: Vec<(String, Vec<Entry>)>,
}

#[derive(Default)]
struct Adv {
    on: bool,
    min: bool,
    opts: Opts,
    wins: Vec<Win>,
    next_id: u32,
    drag: Option<Drag>,
    popup: Option<Popup>,
    focus: Option<Focus>,
    gui: [f32; 2],
    origin: [f32; 2],
    mouse: [f32; 2],
    anim: Vec<(i32, u64)>,
    loaded: bool,
    dirty: bool,
    pending: Pending,
    down: HashSet<String>,
    rot: HashMap<String, usize>,
    /// The last press was taken by a window, popup or button: its release is taken too.
    took: bool,
    /// The panel as drawn this frame (absolute), its animation (mode, start rectangle, start time) and whether it has arrived.
    panel: [f32; 4],
    pmode: u8,
    pfrom: [f32; 4],
    pt0: u64,
    pinit: bool,
    settled: bool,
}

fn blank(id: u32, group: bool) -> Win {
    Win { id, group, preset: false, collapsed: false, manual_h: false, gbind: false, name: "Group".into(), key: String::new(), mods: 0,
        x: 0.0, y: 0.0, w: 150.0, h: if group { 37.0 } else { 24.0 }, scroll: 0.0, entries: Vec::new() }
}

fn rect_of(w: &Win) -> [f32; 4] {
    [w.x, w.y, w.w, w.h]
}

fn content_h(n: usize) -> f32 {
    (n as f32 * RH + 15.0).clamp(24.0, 300.0)
}

fn auto_h(w: &Win) -> f32 {
    if !w.group { 24.0 } else if w.collapsed { if w.preset { 25.0 } else { HDR } } else { 13.0 + content_h(w.entries.len()) }
}

/// Size rules: single 150 x 24 (80..250 wide); group height follows its content unless set by hand; collapsed 12 (preset 25).
fn fix_h(w: &mut Win) {
    w.w = w.w.clamp(80.0, 250.0);
    if !w.group {
        w.h = 24.0;
        return;
    }
    if w.collapsed {
        w.h = if w.preset { 25.0 } else { HDR };
        return;
    }
    let auto = auto_h(w);
    if w.manual_h {
        w.h = w.h.clamp(37.0, auto.max(37.0));
        if (w.h - auto).abs() < 0.5 {
            w.manual_h = false;
            w.h = auto;
        }
    } else {
        w.h = auto;
    }
}

fn clamp_win(w: &mut Win, gui: [f32; 2]) {
    if gui[0] <= 0.0 || gui[1] <= 0.0 {
        return;
    }
    w.x = w.x.min(gui[0] - w.w).max(0.0);
    w.y = w.y.min(gui[1] - w.h).max(0.0);
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 2]> {
    let ox = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let oy = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    (ox > 0.0 && oy > 0.0).then_some([ox, oy])
}

/// Push `w` out of `o` along the axis where the overlap is the smaller fraction of its own size.
fn push_out(w: &mut Win, o: [f32; 4]) {
    let Some(ov) = overlap(rect_of(w), o) else { return };
    if ov[0] / w.w < ov[1] / w.h {
        w.x = if w.x + w.w / 2.0 < o[0] + o[2] / 2.0 { o[0] - w.w } else { o[0] + o[2] };
    } else {
        w.y = if w.y + w.h / 2.0 < o[1] + o[3] / 2.0 { o[1] - w.h } else { o[1] + o[3] };
    }
}

/// The rectangle the panel and the inventory slots occupy; windows never stay on it.
fn obstacle(a: &Adv) -> [f32; 4] {
    a.panel
}

/// Snapping (13 "Window behaviour"): `r` pushed out of every rectangle in `others` it overlaps, each along the axis where
/// the overlap is the smaller fraction of its own size. Pure; `others` are the windows it newly overlaps.
fn snap_rect(r: [f32; 4], others: &[[f32; 4]]) -> [f32; 4] {
    let mut w = blank(0, false);
    (w.x, w.y, w.w, w.h) = (r[0], r[1], r[2], r[3]);
    for o in others {
        push_out(&mut w, *o);
    }
    rect_of(&w)
}

/// The ids of the windows (other than `id`) that `r` overlaps.
fn overlapping(wins: &[Win], id: u32, r: [f32; 4]) -> Vec<u32> {
    wins.iter().filter(|w| w.id != id && overlap(r, rect_of(w)).is_some()).map(|w| w.id).collect()
}

/// The rectangles a moved window snaps against: the others it overlaps now but did not when the drag began.
fn snap_targets(wins: &[Win], id: u32, r: [f32; 4], pre: &[u32]) -> Vec<[f32; 4]> {
    wins.iter().filter(|w| w.id != id && !pre.contains(&w.id) && overlap(r, rect_of(w)).is_some()).map(rect_of).collect()
}

/// Start moving window `id` (it is brought to the front by the caller).
fn start_move(a: &mut Adv, id: u32, grab: [f32; 2], attach: u8, from: [f32; 2]) {
    let pre = a.wins.iter().find(|w| w.id == id).map(|w| overlapping(&a.wins, id, rect_of(w))).unwrap_or_default();
    a.drag = Some(Drag::Move { id, grab, attach, from, pre });
}

/// Where a moved window goes for the mouse at `m`: under the mouse, snapped (when on and not over a drop target), on screen.
fn move_to(a: &mut Adv, id: u32, grab: [f32; 2], pre: &[u32], m: [f32; 2], snap_on: bool) {
    let gui = a.gui;
    let Some(i) = a.wins.iter().position(|w| w.id == id) else { return };
    let mut w = a.wins[i].clone();
    w.x = m[0] - grab[0];
    w.y = m[1] - grab[1];
    clamp_win(&mut w, gui);
    if snap_on {
        let t = snap_targets(&a.wins, id, rect_of(&w), pre);
        let r = snap_rect(rect_of(&w), &t);
        (w.x, w.y) = (r[0], r[1]);
        clamp_win(&mut w, gui);
    }
    a.wins[i] = w;
}

/// After a move: off the panel, then back on screen (snapping already ran while it moved).
fn settle(a: &mut Adv, id: u32) {
    let obst = obstacle(a);
    let gui = a.gui;
    if let Some(w) = a.wins.iter_mut().find(|w| w.id == id) {
        push_out(w, obst);
        clamp_win(w, gui);
    }
}

fn new_id(a: &mut Adv) -> u32 {
    a.next_id += 1;
    a.next_id
}

// ---- What the inventory holds now ----

struct SItem {
    slot: i32,
    stack: ItemStack,
    props: Vec<Prop>,
    kind: u8,
}

struct Snap {
    items: Vec<SItem>,
}

fn snap(host: &dyn ClientHost) -> Snap {
    let items = configurable(host).into_iter().map(|(slot, stack, g)| {
        let kind = our_path(host, &stack).and_then(|p| item_type(&p)).map(|h| h as u8).unwrap_or(255);
        SItem { slot, props: props(&g), stack, kind }
    }).collect();
    Snap { items }
}

impl Snap {
    fn owner(&self, e: &Entry) -> Option<&SItem> {
        self.items.iter().find(|i| i.slot == e.slot && i.kind == e.kind && i.props.iter().any(|p| p.key == e.key))
    }
    fn any(&self, e: &Entry) -> Option<&SItem> {
        self.items.iter().find(|i| i.kind == e.kind && i.props.iter().any(|p| p.key == e.key))
    }
    /// The item and property index an edit of `e` is sent through (a global entry may use any item of its type).
    fn target(&self, e: &Entry) -> Option<(i32, usize)> {
        let it = self.owner(e).or_else(|| if e.global { self.any(e) } else { None })?;
        let k = it.props.iter().position(|p| p.key == e.key)?;
        Some((it.slot, k))
    }
    /// The value a row shows: stored for presets and global entries, else the owner's current value.
    fn shown(&self, e: &Entry, preset: bool) -> f64 {
        if preset || e.global {
            return e.value;
        }
        self.owner(e).map_or(e.value, |i| super::screens::setting(&i.stack, &e.key, e.def))
    }
}

fn refresh(e: &mut Entry, sn: &Snap) {
    if let Some(it) = sn.owner(e)
        && let Some(p) = it.props.iter().find(|p| p.key == e.key)
    {
        e.label = p.label.to_owned();
        e.min = p.min;
        e.max = p.max;
        e.def = p.default;
        e.integer = p.integer;
        e.toggle = p.toggle;
        e.fmt = p.format.to_u8();
        e.module = p.module;
    }
}

fn entry_for(sn: &Snap, slot: i32, k: usize) -> Option<Entry> {
    let it = sn.items.iter().find(|i| i.slot == slot)?;
    let p = it.props.get(k)?;
    Some(Entry { kind: it.kind, slot, key: p.key.to_owned(), label: p.label.to_owned(), global: false, module: p.module, integer: p.integer,
        toggle: p.toggle, fmt: p.format.to_u8(), min: p.min, max: p.max, def: p.default, value: super::screens::setting(&it.stack, p.key, p.default) })
}

/// Entries shown in a window: with "Unavailable: Hidden", only those whose owner is present (global ones always show).
fn vis(w: &Win, sn: &Snap, o: &Opts) -> Vec<usize> {
    (0..w.entries.len()).filter(|i| {
        let e = &w.entries[*i];
        o.unavail || e.global || sn.owner(e).is_some()
    }).collect()
}

fn hidden(w: &Win, v: &[usize]) -> bool {
    !w.group && v.is_empty()
}

fn rows(w: &Win, v: &[usize]) -> Vec<(usize, [f32; 4])> {
    if !w.group {
        return v.first().map(|e| vec![(*e, [w.x + 1.0, w.y + 1.0, w.w - 2.0, RH])]).unwrap_or_default();
    }
    if w.collapsed {
        return Vec::new();
    }
    v.iter().enumerate().map(|(k, e)| (*e, [w.x + 1.0, w.y + HDR + 1.0 + k as f32 * RH - w.scroll, w.w - 2.0, RH])).collect()
}

fn content_rect(w: &Win) -> [f32; 4] {
    [w.x, w.y + HDR, w.w, (w.h - HDR).max(0.0)]
}

fn max_scroll(w: &Win, v: &[usize]) -> f32 {
    (v.len() as f32 * RH + 2.0 - (w.h - HDR)).max(0.0)
}

fn key_label(w: &Win) -> String {
    if w.key.is_empty() {
        return word(wd::NOT_BOUND);
    }
    let k = w.key.rsplit('.').next().unwrap_or("");
    let mut s = String::new();
    if w.mods & 2 != 0 {
        s += "Ctrl+";
    }
    if w.mods & 1 != 0 {
        s += "Shift+";
    }
    if w.mods & 4 != 0 {
        s += "Alt+";
    }
    s + &k.to_uppercase()
}

fn bound(w: &Win) -> bool {
    w.preset && !w.key.is_empty()
}

fn apply_rects(w: &Win) -> ([f32; 4], [f32; 4]) {
    let kw = ((w.w - 6.0) / 2.0).floor();
    ([w.x + 3.0, w.y + 13.0, w.w - 6.0 - kw - 2.0, 10.0], [w.x + w.w - 3.0 - kw, w.y + 13.0, kw, 10.0])
}

fn name_rect(w: &Win) -> [f32; 4] {
    [w.x + 12.0, w.y + 1.0, w.w - 12.0 - if bound(w) { 34.0 } else { 24.0 }, 10.0]
}

// ---- Hit testing ----

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Body,
    Move,
    Collapse,
    Name,
    PresetT,
    GBind,
    Apply,
    KeyBtn,
    Resize(u8),
    RowBtn(usize),
    Global(usize),
    Arrow(usize, bool),
    Track(usize),
    Toggle(usize),
}

fn hit_win(w: &Win, v: &[usize], m: [f32; 2]) -> Option<Hit> {
    if !inside(rect_of(w), m) {
        return None;
    }
    let btn = |dx: f32| inside([w.x + w.w - dx, w.y + 2.0, 8.0, 8.0], m);
    if btn(10.0) {
        return Some(Hit::Move);
    }
    if w.group {
        if inside([w.x + 2.0, w.y + 2.0, 8.0, 8.0], m) {
            return Some(Hit::Collapse);
        }
        if btn(20.0) {
            return Some(Hit::PresetT);
        }
        if bound(w) && btn(30.0) {
            return Some(Hit::GBind);
        }
        if inside(name_rect(w), m) {
            return Some(Hit::Name);
        }
        if w.preset && w.collapsed {
            let (ap, kb) = apply_rects(w);
            if inside(ap, m) {
                return Some(Hit::Apply);
            }
            if inside(kb, m) {
                return Some(Hit::KeyBtn);
            }
        }
    }
    // Resize handles: 3 px on every side of a group, 1 px left and right of a single window.
    let edges = handle_edges(w, m);
    if edges != 0 {
        return Some(Hit::Resize(edges));
    }
    if w.group && !inside(content_rect(w), m) {
        return Some(Hit::Body);
    }
    for (e, r) in rows(w, v) {
        if !inside(r, m) {
            continue;
        }
        let (lx, ly) = (m[0] - r[0], m[1] - r[1]);
        if w.group && inside([r[0] + r[2] - 8.0, r[1] + 1.0, 6.0, 6.0], m) {
            return Some(Hit::RowBtn(e));
        }
        let ent = &w.entries[e];
        if ly < 10.0 {
            return Some(if !ent.module && lx < 10.0 { Hit::Global(e) } else { Hit::Body });
        }
        if ent.toggle {
            return Some(Hit::Toggle(e));
        }
        if lx < 12.0 {
            return Some(Hit::Arrow(e, false));
        }
        if lx > r[2] - 12.0 {
            return Some(Hit::Arrow(e, true));
        }
        return Some(Hit::Track(e));
    }
    Some(Hit::Body)
}

fn delzone(gui: [f32; 2]) -> [f32; 4] {
    [gui[0] - 16.0, 0.0, 16.0, 16.0]
}

fn newgrp(gui: [f32; 2], o: &Opts) -> [f32; 4] {
    [gui[0] - 16.0, if o.delzone { 16.0 } else { 0.0 }, 16.0, 16.0]
}

// ---- Drop targets ----

enum DropAt {
    Group { tid: u32, at: usize },
    New { tid: u32, after: bool },
}

fn drop_target(a: &Adv, sn: &Snap, id: u32, m: [f32; 2]) -> Option<DropAt> {
    let dragged = a.wins.iter().find(|w| w.id == id)?;
    if dragged.group {
        return None;
    }
    for w in a.wins.iter().rev() {
        if w.id == id {
            continue;
        }
        let v = vis(w, sn, &a.opts);
        if hidden(w, &v) {
            continue;
        }
        if !w.group {
            let r = [w.x + 1.0, w.y + 1.0, w.w - 2.0, RH];
            if inside(shrink(r, 8.0), m) {
                return Some(DropAt::New { tid: w.id, after: m[1] > r[1] + RH / 2.0 });
            }
            continue;
        }
        if w.collapsed || !inside(shrink(content_rect(w), 8.0), m) {
            continue;
        }
        return Some(DropAt::Group { tid: w.id, at: insert_index(&rows(w, &v), w.entries.len(), m[1]) });
    }
    None
}

/// Where a dropped entry goes in a group (13 "Drag-and-drop"): before the hovered row in its upper half, after it in the
/// lower half, at the end (`len`) off every row. `rows` are (entry index, rectangle) as drawn.
fn insert_index(rows: &[(usize, [f32; 4])], len: usize, y: f32) -> usize {
    for (e, r) in rows {
        if y >= r[1] && y < r[1] + RH {
            return if y < r[1] + RH / 2.0 { *e } else { *e + 1 };
        }
    }
    len
}

fn apply_drop(a: &mut Adv, id: u32, d: DropAt) {
    let Some(di) = a.wins.iter().position(|w| w.id == id) else { return };
    let dropped = a.wins.remove(di);
    let Some(ent) = dropped.entries.first().cloned() else { return };
    match d {
        DropAt::Group { tid, at } => {
            if let Some(g) = a.wins.iter_mut().find(|w| w.id == tid) {
                let at = at.min(g.entries.len());
                g.entries.insert(at, ent);
                fix_h(g);
            }
        }
        DropAt::New { tid, after } => {
            let Some(ti) = a.wins.iter().position(|w| w.id == tid) else { return };
            let t = a.wins.remove(ti);
            let Some(te) = t.entries.first().cloned() else { return };
            let nid = new_id(a);
            let mut g = blank(nid, true);
            g.name = word(wd::GROUP);
            // Placed at the target row minus 2 px across and 12 px up, 3 px wider than the row.
            g.x = t.x + 1.0 - 2.0;
            g.y = t.y + 1.0 - 12.0;
            g.w = t.w - 2.0 + 3.0;
            g.entries = if after { vec![te, ent] } else { vec![ent, te] };
            fix_h(&mut g);
            clamp_win(&mut g, a.gui);
            a.wins.push(g);
        }
    }
    a.dirty = true;
}

// ---- Editing a value ----

enum Op {
    Set(f64),
    Step(bool, bool),
    Flip,
}

fn clampv(e: &Entry, v: f64) -> f64 {
    let v = v.clamp(e.min, e.max);
    if e.integer { v.round() } else { v }
}

fn edit_entry(a: &mut Adv, sn: &Snap, wi: usize, ei: usize, op: Op, now: u64) {
    let (preset, wid) = (a.wins[wi].preset, a.wins[wi].id);
    let e = a.wins[wi].entries[ei].clone();
    let cur = sn.shown(&e, preset);
    let next = match &op {
        Op::Set(v) => clampv(&e, *v),
        Op::Step(up, sh) => {
            let st = step_of(e.min, e.max, e.integer) * if *sh { 2.0 } else { 1.0 };
            clampv(&e, cur + if *up { st } else { -st })
        }
        Op::Flip => if cur != 0.0 { 0.0 } else { 1.0 },
    };
    a.wins[wi].entries[ei].value = next;
    a.dirty = true;
    if preset {
        return; // A preset never applies values while it is edited.
    }
    let Some((slot, k)) = sn.target(&e) else { return };
    let g4 = if e.global && !e.module { 4 } else { 0 };
    if a.pending.once.len() + a.pending.sets.len() < 64 {
        match op {
            Op::Set(_) => {
                let frac = ((next - e.min) / (e.max - e.min).max(1e-9) * 32767.0).clamp(0.0, 32767.0) as i32;
                let v = id(slot, k, 3 + g4, frac);
                match a.pending.sets.iter_mut().find(|(key, _)| *key == (wid, ei)) {
                    Some(s) => s.1 = v,
                    None => a.pending.sets.push(((wid, ei), v)),
                }
            }
            Op::Step(up, sh) => a.pending.once.push(id(slot, k, (if up { 1 } else { 0 }) + g4, sh as i32)),
            Op::Flip => a.pending.once.push(id(slot, k, 2 + g4, 0)),
        }
    }
    // The update animation on every affected slot.
    for s in affected_slots(sn, &e) {
        a.anim.push((s, now));
    }
}

/// The slots an entry applies to: every carried item of its type with that property when global, else its owner.
fn affected_slots(sn: &Snap, e: &Entry) -> Vec<i32> {
    if e.global && !e.module {
        sn.items.iter().filter(|i| i.kind == e.kind && i.props.iter().any(|p| p.key == e.key)).map(|i| i.slot).collect()
    } else {
        sn.owner(e).map(|i| vec![i.slot]).unwrap_or_default()
    }
}

/// Windows not drawn now (a single window whose item is missing while "Unavailable: Hidden"): nothing snaps against them.
fn hidden_ids(a: &Adv, sn: &Snap) -> Vec<u32> {
    a.wins.iter().filter(|w| hidden(w, &vis(w, sn, &a.opts))).map(|w| w.id).collect()
}

/// A slider position (absolute x) to a value.
fn slider_value(e: &Entry, x0: f32, x1: f32, x: f32) -> f64 {
    let f = if x1 > x0 { ((x - x0) / (x1 - x0)).clamp(0.0, 1.0) as f64 } else { 0.0 };
    e.min + (e.max - e.min) * f
}

fn row_rect(w: &Win, v: &[usize], e: usize) -> Option<[f32; 4]> {
    rows(w, v).into_iter().find(|(i, _)| *i == e).map(|x| x.1)
}

// ---- Popups ----

fn popup_labels(u: &Ui, sn: &Snap, p: &Popup) -> Vec<String> {
    match p {
        Popup::Props { slot, .. } => sn.items.iter().find(|i| i.slot == *slot).map(|i| i.props.iter().map(|p| p.label.to_owned()).collect()).unwrap_or_default(),
        Popup::Options { .. } => (0..6).map(|i| opt_label(i, &u.adv.opts)).collect(),
    }
}

fn popup_at(p: &Popup) -> [f32; 2] {
    match p {
        Popup::Props { at, .. } | Popup::Options { at } => *at,
    }
}

fn popup_rect(at: [f32; 2], labels: &[String], gui: [f32; 2]) -> [f32; 4] {
    let w = 8.0 + 6.0 * labels.iter().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
    let h = labels.len() as f32 * 11.0 + 2.0;
    let (mut x, mut y) = (at[0], at[1]);
    if gui[0] > 0.0 {
        x = x.min(gui[0] - w).max(0.0);
        y = y.min(gui[1] - h).max(0.0);
    }
    [x, y, w, h]
}

// ---- Input, called from the screen hooks ----

fn is_ours(scr: &ScreenView<'_>) -> bool {
    scr.menu.is_some_and(|m| m == super::ui::CONFIG_MENU)
}

/// New single window for entry `e`, attached to the mouse.
fn spawn_single(a: &mut Adv, e: Entry, m: [f32; 2], grab: [f32; 2]) {
    if a.wins.len() >= MAX_WINS {
        return;
    }
    let nid = new_id(a);
    let mut w = blank(nid, false);
    w.x = m[0] - grab[0];
    w.y = m[1] - grab[1];
    w.entries.push(e);
    clamp_win(&mut w, a.gui);
    a.wins.push(w);
    start_move(a, nid, grab, 1, m);
    a.dirty = true;
}

/// New empty group at the mouse, attached to it (the corner button).
fn spawn_group(a: &mut Adv, m: [f32; 2]) {
    if a.wins.len() >= MAX_WINS {
        return;
    }
    let nid = new_id(a);
    let mut g = blank(nid, true);
    g.name = word(wd::GROUP);
    let grab = [10.0, 6.0];
    g.x = m[0] - grab[0];
    g.y = m[1] - grab[1];
    clamp_win(&mut g, a.gui);
    a.wins.push(g);
    start_move(a, nid, grab, 1, m);
    a.dirty = true;
}

/// Resize rule (13): from `start` by the mouse moved `d`, on `edges` (1 left, 2 right, 4 top, 8 bottom). Widths 80..250;
/// a group's height 37..`max_h` (its content height). Returns the new rectangle and whether the height was set by hand.
fn resize_rect(start: [f32; 4], edges: u8, d: [f32; 2], group: bool, max_h: f32) -> ([f32; 4], bool) {
    let mut r = start;
    let mut wd = start[2];
    if edges & 1 != 0 {
        wd = start[2] - d[0];
    }
    if edges & 2 != 0 {
        wd = start[2] + d[0];
    }
    wd = wd.clamp(80.0, 250.0);
    if edges & 1 != 0 {
        r[0] = start[0] + start[2] - wd;
    }
    r[2] = wd;
    let mut manual = false;
    if group && edges & 12 != 0 {
        let mut ht = start[3];
        if edges & 4 != 0 {
            ht = start[3] - d[1];
        }
        if edges & 8 != 0 {
            ht = start[3] + d[1];
        }
        ht = ht.clamp(37.0, max_h.max(37.0));
        if edges & 4 != 0 {
            r[1] = start[1] + start[3] - ht;
        }
        r[3] = ht;
        manual = true;
    }
    (r, manual)
}

/// Resize-handle edges under `m` (1 left, 2 right, 4 top, 8 bottom): 3 px on every side of an expanded group, 1 px left and
/// right of a single window, 3 px left and right of a collapsed group.
fn handle_edges(w: &Win, m: [f32; 2]) -> u8 {
    let hw = if w.group { 3.0 } else { 1.0 };
    let mut edges = 0u8;
    if m[0] < w.x + hw {
        edges |= 1;
    }
    if m[0] >= w.x + w.w - hw {
        edges |= 2;
    }
    if w.group && !w.collapsed {
        if m[1] < w.y + 3.0 {
            edges |= 4;
        }
        if m[1] >= w.y + w.h - 3.0 {
            edges |= 8;
        }
    }
    edges
}

/// A press on the panel's header: the four buttons and the item arrows. `m` is absolute.
fn header_press(u: &mut Ui, slots: &[i32], m: [f32; 2]) -> bool {
    let p = u.adv.panel;
    let (adv, min) = (u.adv.on, u.adv.min);
    let hat = [m[0] - p[0], m[1] - p[1]];
    for (k, (r, ..)) in header_buttons(adv, min).into_iter().enumerate() {
        if !inside(r, hat) || !header_enabled(k, adv) {
            continue;
        }
        let abs = [p[0] + r[0], p[1] + r[1] + r[3]];
        match k {
            0 => {
                u.adv.on = !u.adv.on;
                u.adv.popup = None;
                u.adv.dirty = true;
            }
            1 => u.adv.popup = if matches!(u.adv.popup, Some(Popup::Options { .. })) { None } else { Some(Popup::Options { at: abs }) },
            2 => u.req_hud = true,
            3 => {
                LIGHT.fetch_xor(true, Ordering::Relaxed);
                u.adv.dirty = true;
            }
            4 => {
                u.adv.min = !u.adv.min;
                u.adv.dirty = true;
            }
            _ => u.req_grid = true,
        }
        return true;
    }
    // Header arrows: select the previous / next configurable item.
    if inside([36.0, 0.0, 14.0, 14.0], hat) || inside([W - 50.0, 0.0, 14.0, 14.0], hat) {
        let fwd = hat[0] > W / 2.0;
        let pos = slots.iter().position(|i| Some(*i) == u.selected).unwrap_or(0);
        let n = slots.len().max(1);
        let next = if fwd { (pos + 1) % n } else { (pos + n - 1) % n };
        u.selected = slots.get(next).copied();
        u.scroll = 0;
        return true;
    }
    false
}

fn press_inner(u: &mut Ui, sn: &Snap, m: [f32; 2], right: bool, mods: u32, now: u64, free_hand: bool) -> bool {
    // A window attached to the mouse is put down by the next press.
    if let Some(Drag::Move { id, attach: 2, .. }) = &u.adv.drag {
        let id = *id;
        u.adv.drag = None;
        finish_move(&mut u.adv, sn, id, m);
        return true;
    }
    // Any press ends name editing and key capture (a press on the name field starts it again below).
    u.adv.focus = None;
    // The open popup takes the press first.
    if let Some(p) = u.adv.popup.clone() {
        let labels = popup_labels(u, sn, &p);
        let r = popup_rect(popup_at(&p), &labels, u.adv.gui);
        if inside(r, m) {
            let k = ((m[1] - r[1] - 1.0) / 11.0).floor().max(0.0) as usize;
            match p {
                Popup::Props { slot, .. } => {
                    u.adv.popup = None;
                    if let Some(e) = entry_for(sn, slot, k) {
                        spawn_single(&mut u.adv, e, m, [10.0, 6.0]);
                    }
                }
                Popup::Options { .. } => {
                    if k < 6 {
                        let on = opt_mut(&mut u.adv.opts, k);
                        *on = !*on;
                        u.adv.dirty = true;
                    }
                }
            }
        } else {
            u.adv.popup = None;
        }
        return true;
    }
    let slots: Vec<i32> = sn.items.iter().map(|i| i.slot).collect();
    if header_press(u, &slots, m) {
        return true;
    }
    let active = u.adv.on || u.adv.opts.cross;
    if active {
        let gui = u.adv.gui;
        let opts = u.adv.opts;
        if u.adv.on {
            if opts.delzone && inside(delzone(gui), m) {
                return true;
            }
            if opts.newgrp && inside(newgrp(gui, &opts), m) {
                spawn_group(&mut u.adv, m);
                return true;
            }
        }
        for wi in (0..u.adv.wins.len()).rev() {
            let v = vis(&u.adv.wins[wi], sn, &opts);
            if hidden(&u.adv.wins[wi], &v) {
                continue;
            }
            if let Some(hit) = hit_win(&u.adv.wins[wi], &v, m) {
                win_click(u, sn, wi, &v, hit, m, right, mods, now);
                return true;
            }
        }
    }
    // Selecting an item by clicking its slot (left click, no Shift, empty cursor). The armour and offhand slots are not menu
    // slots: any other press on one is sent as a `SLOT_OP` button (the server swaps with the cursor or moves the item).
    if let Some(i) = slot_at(u.adv.panel, m) {
        if !right && mods & 1 == 0 && free_hand && sn.items.iter().any(|it| it.slot == i) {
            u.selected = Some(i);
            u.scroll = 0;
            if u.adv.on {
                u.adv.popup = Some(Popup::Props { slot: i, at: m });
            }
            return true;
        }
        if i >= 36 {
            let action = if mods & 1 != 0 { SLOT_SHIFT } else if right { SLOT_RIGHT } else { SLOT_LEFT };
            u.slot_ops.push(SLOT_OP | action << 8 | i);
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn win_click(u: &mut Ui, sn: &Snap, wi: usize, v: &[usize], hit: Hit, m: [f32; 2], right: bool, mods: u32, now: u64) {
    let (shift, ctrl) = (mods & 1 != 0, mods & 2 != 0);
    let a = &mut u.adv;
    let id = a.wins[wi].id;
    match hit {
        Hit::Move => {
            a.dirty = true;
            if ctrl {
                a.wins.remove(wi);
            } else if shift {
                if a.wins.len() < MAX_WINS {
                    let mut c = a.wins[wi].clone();
                    c.id = new_id(a);
                    c.x += 8.0;
                    c.y += 8.0;
                    let (nid, grab) = (c.id, [m[0] - c.x, m[1] - c.y]);
                    a.wins.push(c);
                    start_move(a, nid, grab, 1, m);
                }
            } else {
                let w = a.wins.remove(wi);
                let grab = [m[0] - w.x, m[1] - w.y];
                a.wins.push(w);
                start_move(a, id, grab, 0, m);
            }
        }
        Hit::Collapse => {
            let w = &mut a.wins[wi];
            w.collapsed = !w.collapsed;
            w.scroll = 0.0;
            fix_h(w);
            a.dirty = true;
            if !a.wins[wi].collapsed {
                let w = a.wins.remove(wi);
                a.wins.push(w);
            }
        }
        Hit::Name => a.focus = Some(Focus::Name(id)),
        Hit::PresetT => {
            let w = &mut a.wins[wi];
            w.preset = !w.preset;
            w.collapsed = w.preset;
            w.scroll = 0.0;
            fix_h(w);
            a.dirty = true;
        }
        Hit::GBind => {
            let w = &mut a.wins[wi];
            w.gbind = !w.gbind;
            a.dirty = true;
        }
        Hit::Apply => {
            let w = &a.wins[wi];
            let item = (w.name.clone(), w.entries.clone());
            let slots: Vec<i32> = w.entries.iter().flat_map(|e| affected_slots(sn, e)).collect();
            a.anim.extend(slots.into_iter().map(|s| (s, now)));
            a.pending.apply.push(item);
        }
        Hit::KeyBtn => a.focus = Some(Focus::Key(id)),
        Hit::Resize(edges) => {
            let w = &a.wins[wi];
            a.drag = Some(Drag::Resize { id, edges, mouse: m, start: rect_of(w) });
        }
        Hit::RowBtn(e) => {
            a.dirty = true;
            let ent = a.wins[wi].entries[e].clone();
            if ctrl {
                a.wins[wi].entries.remove(e);
            } else {
                if !shift {
                    a.wins[wi].entries.remove(e);
                }
                spawn_single(a, ent, m, [10.0, 12.0]);
            }
            let id2 = a.wins.iter().position(|w| w.id == id);
            if let Some(i) = id2 {
                a.wins[i].scroll = 0.0;
                fix_h(&mut a.wins[i]);
            }
        }
        Hit::Global(e) => {
            let preset = a.wins[wi].preset;
            let cur = sn.shown(&a.wins[wi].entries[e], preset);
            let ent = &mut a.wins[wi].entries[e];
            ent.value = cur;
            ent.global = !ent.global;
            a.dirty = true;
        }
        Hit::Arrow(e, up) => edit_entry(a, sn, wi, e, Op::Step(up && !right, shift), now),
        Hit::Toggle(e) => edit_entry(a, sn, wi, e, Op::Flip, now),
        Hit::Track(e) => {
            if let Some(r) = row_rect(&a.wins[wi], v, e) {
                let (x0, x1) = (r[0] + 12.0, r[0] + r[2] - 12.0);
                let val = slider_value(&a.wins[wi].entries[e], x0, x1, m[0]);
                edit_entry(a, sn, wi, e, Op::Set(val), now);
                a.drag = Some(Drag::Slider { id, e, x0, x1 });
            }
        }
        Hit::Body => {}
    }
}

/// A press over the open config screen. Returns true to cancel it (a window, popup or corner button took it).
pub(crate) fn mouse_pressed(host: &dyn ClientHost, scr: &ScreenView<'_>, button: i32, mods: u32) -> bool {
    if !is_ours(scr) || button > 1 {
        return false;
    }
    let sn = snap(host);
    let now = host.millis();
    let carried = host.local_player().and_then(|p| p.container_menu(host)).and_then(|mn| mn.carried(host)).flatten();
    let free = carried.is_none();
    with_ui(|u| {
        u.adv.origin = [scr.rect[0], scr.rect[1]];
        u.adv.mouse = scr.mouse;
        let took = press_inner(u, &sn, scr.mouse, button == 1, mods, now, free);
        u.adv.took = took;
        took
    })
}

fn drag_inner(u: &mut Ui, sn: Option<&Snap>, m: [f32; 2], now: u64) {
    let a = &mut u.adv;
    let gui = a.gui;
    let Some(d) = a.drag.clone() else { return };
    match d {
        Drag::Move { id, grab, mut pre, .. } => {
            // Snapping is skipped while a single window hovers over a valid drop target.
            let over = sn.is_some_and(|sn| drop_target(a, sn, id, m).is_some());
            if let Some(sn) = sn {
                pre.extend(hidden_ids(a, sn));
            }
            let snap_on = a.opts.snap && !over;
            move_to(a, id, grab, &pre, m, snap_on);
        }
        Drag::Resize { id, edges, mouse, start } => {
            if let Some(w) = a.wins.iter_mut().find(|w| w.id == id) {
                let max_h = auto_h(&Win { collapsed: false, ..w.clone() });
                let (r, manual) = resize_rect(start, edges, [m[0] - mouse[0], m[1] - mouse[1]], w.group, max_h);
                (w.x, w.y, w.w) = (r[0], r[1], r[2]);
                if manual {
                    w.h = r[3];
                    w.manual_h = true;
                }
                fix_h(w);
                clamp_win(w, gui);
                a.dirty = true;
            }
        }
        Drag::Slider { id, e, x0, x1 } => {
            let Some(sn) = sn else { return };
            if let Some(wi) = a.wins.iter().position(|w| w.id == id)
                && e < a.wins[wi].entries.len()
            {
                let val = slider_value(&a.wins[wi].entries[e], x0, x1, m[0]);
                edit_entry(a, sn, wi, e, Op::Set(val), now);
            }
        }
    }
}

/// The mouse moved with a button held. Returns true while one of our drags runs (the screen's own drag handlers are skipped).
pub(crate) fn mouse_dragged(host: &dyn ClientHost, scr: &ScreenView<'_>, _button: i32, _delta: [f32; 2]) -> bool {
    if !is_ours(scr) {
        return false;
    }
    // Resizing needs no inventory; moving (drop targets) and sliders do.
    let kind = with_ui(|u| u.adv.drag.as_ref().map(|d| !matches!(d, Drag::Resize { .. })));
    let Some(need) = kind else { return false };
    let sn = need.then(|| snap(host));
    let now = host.millis();
    with_ui(|u| {
        u.adv.mouse = scr.mouse;
        drag_inner(u, sn.as_ref(), scr.mouse, now);
    });
    true
}

/// End a window move at `m`: over the delete zone it is deleted, over a drop target it joins a group or forms one,
/// otherwise it stays (kept off the panel and on screen).
fn finish_move(a: &mut Adv, sn: &Snap, id: u32, m: [f32; 2]) {
    a.dirty = true;
    if a.on && a.opts.delzone && inside(delzone(a.gui), m) {
        a.wins.retain(|w| w.id != id);
    } else if let Some(dr) = drop_target(a, sn, id, m) {
        apply_drop(a, id, dr);
    } else {
        settle(a, id);
    }
}

/// A release while moving: true when the window stays attached to the mouse (a quick click made it; the next press drops it).
fn keeps_attached(attach: u8, from: [f32; 2], m: [f32; 2]) -> bool {
    attach == 2 || (attach == 1 && (m[0] - from[0]).abs() < 3.0 && (m[1] - from[1]).abs() < 3.0)
}

/// A button went up. Ends our drag: a dropped window deletes, joins a group, forms a group or settles.
pub(crate) fn mouse_released(host: &dyn ClientHost, scr: &ScreenView<'_>, _button: i32, _mods: u32) -> bool {
    if !is_ours(scr) {
        return false;
    }
    if with_ui(|u| u.adv.drag.is_none()) {
        return with_ui(|u| std::mem::take(&mut u.adv.took));
    }
    let sn = snap(host);
    let m = scr.mouse;
    with_ui(|u| {
        let a = &mut u.adv;
        let Some(d) = a.drag.take() else { return };
        a.took = false;
        a.dirty = true;
        if let Drag::Move { id, grab, attach, from, pre } = d {
            if keeps_attached(attach, from, m) {
                a.drag = Some(Drag::Move { id, grab, attach: 2, from, pre });
                return;
            }
            finish_move(a, &sn, id, m);
        }
    });
    true
}

/// The wheel: Shift + wheel over a slider changes it by 5 % of its range; the wheel scrolls a group's content or the
/// simple list. Returns true when it was used.
pub(crate) fn mouse_scrolled(host: &dyn ClientHost, scr: &ScreenView<'_>, scroll: [f64; 2], mods: u32) -> bool {
    if !is_ours(scr) {
        return false;
    }
    let sn = snap(host);
    let now = host.millis();
    let m = scr.mouse;
    let up = scroll[1] > 0.0;
    with_ui(|u| {
        u.adv.origin = [scr.rect[0], scr.rect[1]];
        let opts = u.adv.opts;
        if u.adv.on || opts.cross {
            for wi in (0..u.adv.wins.len()).rev() {
                let v = vis(&u.adv.wins[wi], &sn, &opts);
                if hidden(&u.adv.wins[wi], &v) {
                    continue;
                }
                let Some(hit) = hit_win(&u.adv.wins[wi], &v, m) else { continue };
                if mods & 1 != 0 && let Hit::Track(e) | Hit::Arrow(e, _) = hit {
                    let ent = u.adv.wins[wi].entries[e].clone();
                    let cur = sn.shown(&ent, u.adv.wins[wi].preset);
                    let d = (ent.max - ent.min) * 0.05 * if up { 1.0 } else { -1.0 };
                    edit_entry(&mut u.adv, &sn, wi, e, Op::Set(cur + d), now);
                    return true;
                }
                let w = &mut u.adv.wins[wi];
                if w.group && !w.collapsed && inside(content_rect(w), m) {
                    let ms = max_scroll(w, &v);
                    if ms > 0.0 {
                        w.scroll = (w.scroll - scroll[1] as f32 * 11.0).clamp(0.0, ms);
                        return true;
                    }
                }
                return true;
            }
        }
        // The simple list.
        let o = u.adv.origin;
        if !u.adv.on && u.adv.settled && inside([o[0] + 15.0, o[1] + LIST_TOP, W - 30.0, ROWS as f32 * ROW], m) {
            let len = u.selected.and_then(|s| sn.items.iter().find(|i| i.slot == s)).map_or(0, |i| i.props.len());
            let max = len.saturating_sub(ROWS);
            u.scroll = if up { u.scroll.saturating_sub(1) } else { (u.scroll + 1).min(max) };
            return true;
        }
        false
    })
}

/// A key went down on the config screen. Returns true to cancel it (typing a name, capturing a key bind).
pub(crate) fn screen_key(scr: &ScreenView<'_>, key: &str, mods: u32) -> bool {
    if !is_ours(scr) {
        return false;
    }
    with_ui(|u| {
        let a = &mut u.adv;
        match a.focus {
            Some(Focus::Name(id)) => {
                match key {
                    "key.keyboard.backspace" => {
                        if let Some(w) = a.wins.iter_mut().find(|w| w.id == id) {
                            w.name.pop();
                            a.dirty = true;
                        }
                    }
                    "key.keyboard.enter" | "key.keyboard.keypad.enter" | "key.keyboard.escape" | "key.keyboard.tab" => a.focus = None,
                    _ => {}
                }
                true
            }
            Some(Focus::Key(id)) => {
                if key.contains("shift") || key.contains("control") || key.contains(".alt") || key.contains("super") {
                    return true; // Wait for the real key.
                }
                if let Some(w) = a.wins.iter_mut().find(|w| w.id == id) {
                    if key == "key.keyboard.escape" {
                        w.key.clear();
                        w.mods = 0;
                    } else {
                        w.key = key.to_owned();
                        w.mods = mods & 7;
                        // The press that bound it must not apply the preset.
                        a.down.insert(format!("{}|{}", w.key, w.mods));
                    }
                    a.dirty = true;
                }
                a.focus = None;
                true
            }
            None => false,
        }
    })
}

/// A character was typed on the config screen: goes into a group's name. Returns true to cancel it.
pub(crate) fn typed_char(c: char) -> bool {
    with_ui(|u| {
        let a = &mut u.adv;
        let Some(Focus::Name(id)) = a.focus else { return false };
        if !c.is_control() && let Some(w) = a.wins.iter_mut().find(|w| w.id == id) && w.name.chars().count() < 24 {
            w.name.push(c);
            a.dirty = true;
        }
        true
    })
}

// ---- Presets applied from groups, and the queue to the server ----

fn payload_entries(es: &[Entry]) -> Vec<(u8, bool, i8, String, f64)> {
    es.iter().map(|e| (e.kind, e.global && !e.module, e.slot as i8, e.key.clone(), e.value)).collect()
}

/// Send the queued edits and group applies (two edits a tick, below the server's 40 a second).
fn flush(host: &mut dyn ClientHost, open: bool) {
    let (mut ids, applies) = with_ui(|u| {
        let p = &mut u.adv.pending;
        let mut ids: Vec<i32> = p.once.drain(..).collect();
        ids.extend(p.sets.drain(..).map(|(_, i)| i));
        (ids, p.apply.drain(..).collect::<Vec<_>>())
    });
    let rest = ids.split_off(ids.len().min(2));
    if !rest.is_empty() {
        with_ui(|u| {
            let mut v = rest;
            v.extend(u.adv.pending.once.drain(..));
            u.adv.pending.once = v;
        });
    }
    if open && !ids.is_empty()
        && let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host))
    {
        for id in ids {
            menu.click_button(host, id);
        }
    }
    for (name, entries) in applies {
        send_entries(host, &name, &payload_entries(&entries));
    }
}

/// Key binds of preset groups: a global bind works in game with no screen open, a normal one while this screen is open.
/// Several presets on one key and modifier apply in turn.
fn poll_binds(host: &mut dyn ClientHost, open: bool) {
    let binds: Vec<(String, u32, bool, usize)> = with_ui(|u| {
        u.adv.wins.iter().enumerate().filter(|(_, w)| w.group && bound(w)).map(|(i, w)| (w.key.clone(), w.mods, w.gbind, i)).collect()
    });
    if binds.is_empty() {
        with_ui(|u| u.adv.down.clear());
        return;
    }
    let playing = host.playing();
    let held = |h: &dyn ClientHost, a: &str, b: &str| h.is_key_down(a) || h.is_key_down(b);
    let have = held(&*host, "key.keyboard.left.shift", "key.keyboard.right.shift") as u32
        | (held(&*host, "key.keyboard.left.control", "key.keyboard.right.control") as u32) << 1
        | (held(&*host, "key.keyboard.left.alt", "key.keyboard.right.alt") as u32) << 2;
    let editing = with_ui(|u| u.adv.focus.is_some());
    let mut now_down: HashSet<String> = HashSet::new();
    let mut fire: Vec<(String, Vec<usize>)> = Vec::new();
    for (key, mods, global, i) in binds {
        let combo = format!("{key}|{mods}");
        if !(host.is_key_down(&key) && have == mods) {
            continue;
        }
        now_down.insert(combo.clone());
        let active = if global { playing } else { open && !editing };
        if !active {
            continue;
        }
        match fire.iter_mut().find(|(c, _)| *c == combo) {
            Some((_, l)) => l.push(i),
            None => fire.push((combo, vec![i])),
        }
    }
    with_ui(|u| {
        let a = &mut u.adv;
        for (combo, list) in fire {
            if a.down.contains(&combo) {
                continue;
            }
            let r = a.rot.entry(combo).or_insert(0);
            let idx = list[*r % list.len()];
            *r += 1;
            if let Some(w) = a.wins.get(idx) {
                a.pending.apply.push((w.name.clone(), w.entries.clone()));
            }
        }
        a.down = now_down;
    });
}

// ---- Drawing ---------------------------------------------------------------------------------------------------------

fn border(d: &mut dyn DrawContext, r: [f32; 4], col: u32) {
    d.fill([r[0], r[1], r[2], 1.0], col);
    d.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], col);
    d.fill([r[0], r[1], 1.0, r[3]], col);
    d.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], col);
}

#[allow(clippy::too_many_arguments)]
fn draw_row(d: &mut dyn DrawContext, r: [f32; 4], par: usize, e: &Entry, val: f64, m: [f32; 2], a: f32, missing: bool, group: bool, interactive: bool) {
    d.fill(r, ca(th().rows[par % 2], a));
    d.text(&e.label, [r[0] + 10.0, r[1] + 1.0], ca(0xFFFF_AA00, a), false);
    if !e.module {
        d.fill([r[0] + 1.0, r[1] + 1.0, 8.0, 8.0], ca(if e.global { 0xFF33_CC33 } else { 0xFF55_5555 }, a));
    }
    let line = [r[0], r[1] + 10.0, r[2], 12.0];
    let hot = interactive && inside(line, m);
    if !e.toggle {
        d.text("<", [r[0] + 2.0, r[1] + 12.0], ca(0xFFE0_E0E0, a), false);
        d.text(">", [r[0] + r[2] - 8.0, r[1] + 12.0], ca(0xFFE0_E0E0, a), false);
        let (tx, tw) = (r[0] + 12.0, r[2] - 24.0);
        if hot && m[0] >= tx && m[0] < tx + tw {
            d.fill([tx, r[1] + 11.0, tw, 10.0], ca(0x2060_80C0, a));
        }
        d.fill([tx, r[1] + 15.0, tw, 2.0], ca(0xFF80_8080, a));
        let f = if e.max > e.min { ((val - e.min) / (e.max - e.min)).clamp(0.0, 1.0) as f32 } else { 0.0 };
        d.fill([tx + f * tw - 3.0, r[1] + 12.0, 6.0, 8.0], ca(if hot { 0xFF90_FFFF } else { 0xFFE0_E0E0 }, a));
    }
    let vt = format_of(e.toggle, Format::from_u8(e.fmt), e.integer, val);
    let vw = d.text_width(&vt);
    d.text(&vt, [r[0] + (r[2] - vw) / 2.0, r[1] + 12.0], ca(if hot { 0xFF55_FFFF } else { 0xFF00_AAAA }, a), false);
    if group {
        d.fill([r[0] + r[2] - 8.0, r[1] + 1.0, 6.0, 6.0], ca(0xFF90_9090, a));
    }
    if missing {
        d.fill(r, ca(0x80FF_8080, a));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_win(d: &mut dyn DrawContext, w: &Win, v: &[usize], sn: &Snap, m: [f32; 2], a: f32, focus: Option<Focus>, now: u64, mods: u32, interactive: bool) {
    let r = rect_of(w);
    d.fill(r, ca(0xFF00_0000, a));
    d.fill(shrink(r, 1.0), ca(th().win, a));
    let (shift, ctrl) = (mods & 1 != 0, mods & 2 != 0);
    let mb = [w.x + w.w - 10.0, w.y + 2.0, 8.0, 8.0];
    d.fill(mb, ca(if interactive && inside(mb, m) { 0xFFC0_C0C0 } else { 0xFF90_9090 }, a));
    icon(d, if ctrl { "delete" } else if shift { "copy" } else { "move" }, mb, a);
    let row_of = |d: &mut dyn DrawContext, k: usize, e: usize, rr: [f32; 4]| {
        let ent = &w.entries[e];
        let missing = !ent.global && sn.owner(ent).is_none();
        draw_row(d, rr, k, ent, sn.shown(ent, w.preset), m, a, missing, w.group, interactive);
    };
    if !w.group {
        for (k, (e, rr)) in rows(w, v).into_iter().enumerate() {
            row_of(d, k, e, rr);
        }
        return;
    }
    let cb = [w.x + 2.0, w.y + 2.0, 8.0, 8.0];
    d.fill(cb, ca(0xFF90_9090, a));
    icon(d, if w.collapsed { "expand" } else { "collapse" }, cb, a);
    let nf = name_rect(w);
    let editing = focus == Some(Focus::Name(w.id));
    d.fill(nf, ca(if editing { 0xFF00_0000 } else { 0xFF20_2028 }, a));
    let mut name = w.name.clone();
    if editing && (now / 500) % 2 == 0 {
        name.push('_');
    }
    let _ = d.with_scissor(nf, &mut |d| d.text(&name, [nf[0] + 2.0, nf[1] + 1.0], ca(0xFFFF_FFFF, a), false));
    let pb = [w.x + w.w - 20.0, w.y + 2.0, 8.0, 8.0];
    d.fill(pb, ca(if w.preset { 0xFF33_AA33 } else { 0xFF70_7070 }, a));
    icon(d, "preset", pb, a);
    if bound(w) {
        let gb = [w.x + w.w - 30.0, w.y + 2.0, 8.0, 8.0];
        d.fill(gb, ca(if w.gbind { 0xFF33_AA33 } else { 0xFF70_7070 }, a));
        icon(d, "global", gb, a);
    }
    if w.preset && w.collapsed {
        let (ap, kb) = apply_rects(w);
        d.fill(ap, ca(if interactive && inside(ap, m) { 0xFF60_7060 } else { 0xFF40_5040 }, a));
        ctext(d, &word(wd::APPLY), ap, ca(0xFFFF_FFFF, a));
        d.fill(kb, ca(if interactive && inside(kb, m) { 0xFF60_6070 } else { 0xFF40_4050 }, a));
        let label = if focus == Some(Focus::Key(w.id)) { ">key<".to_owned() } else { key_label(w) };
        let _ = d.with_scissor(kb, &mut |d| ctext(d, &label, kb, ca(0xFFFF_FFFF, a)));
        return;
    }
    if w.collapsed {
        return;
    }
    let c = content_rect(w);
    if v.is_empty() {
        ctext(d, &word(wd::DROP_HERE), c, ca(0xFFA0_A0A0, a));
    }
    let _ = d.with_scissor(c, &mut |d| {
        for (k, (e, rr)) in rows(w, v).into_iter().enumerate() {
            if rr[1] + rr[3] >= c[1] && rr[1] <= c[1] + c[3] {
                row_of(d, k, e, rr);
            }
        }
    });
    let ms = max_scroll(w, v);
    if ms > 0.0 {
        let tot = v.len() as f32 * RH + 2.0;
        let bh = (c[3] / tot * c[3]).max(8.0);
        d.fill([w.x + w.w - 4.0, c[1] + w.scroll / ms * (c[3] - bh), 3.0, bh], ca(0xFFA0_A0A0, a));
    }
}

fn draw_adv(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], rel: [f32; 2], gui: [f32; 2]) {
    let m = [o[0] + rel[0], o[1] + rel[1]];
    let now = host.millis();
    let mods = host.modifiers().bits;
    let sn = snap(host);
    with_ui(|u| {
        u.adv.gui = gui;
        u.adv.origin = o;
        u.adv.mouse = m;
        if u.adv.on || u.adv.opts.cross {
            draw_windows(d, u, &sn, m, now, mods);
        }
    });
}

fn draw_windows(d: &mut dyn DrawContext, u: &mut Ui, sn: &Snap, m: [f32; 2], now: u64, mods: u32) {
    let a = &mut u.adv;
    let (gui, opts, on, pan) = (a.gui, a.opts, a.on, a.panel);
    a.anim.retain(|(_, t)| now.saturating_sub(*t) < 500);
    for w in a.wins.iter_mut() {
        for e in w.entries.iter_mut() {
            refresh(e, sn);
        }
        fix_h(w);
        let v = vis(w, sn, &opts);
        w.scroll = w.scroll.clamp(0.0, max_scroll(w, &v));
        clamp_win(w, gui);
    }
    // A window attached to the mouse follows it with no button held (drags with a button held move in `mouse_dragged`).
    if let Some(Drag::Move { id, grab, attach: 2, mut pre, .. }) = a.drag.clone() {
        pre.extend(hidden_ids(a, sn));
        let snap_on = opts.snap && drop_target(a, sn, id, m).is_none();
        move_to(a, id, grab, &pre, m, snap_on);
    }
    let drag_id = match &a.drag {
        Some(Drag::Move { id, .. }) => Some(*id),
        _ => None,
    };
    let dt = drag_id.and_then(|id| drop_target(a, sn, id, m));
    let focus = a.focus;
    let dragging = a.drag.is_some();
    for w in &a.wins {
        let v = vis(w, sn, &opts);
        if !hidden(w, &v) {
            draw_win(d, w, &v, sn, m, if Some(w.id) == drag_id { 0.38 } else { 1.0 }, focus, now, mods, !dragging);
        }
    }
    // Drop feedback: green bars on the hovered row's edge (or under the header and at the foot), or the target row.
    if let Some(dr) = &dt {
        let green = |d: &mut dyn DrawContext, r: [f32; 4], top_edge: bool| {
            if top_edge {
                d.fill_gradient([r[0], r[1], r[2], 6.0], 0xFF00_FF00, 0x0000_FF00);
            } else {
                d.fill_gradient([r[0], r[1] + r[3] - 6.0, r[2], 6.0], 0x0000_FF00, 0xFF00_FF00);
            }
        };
        match dr {
            DropAt::Group { tid, .. } => {
                if let Some(w) = a.wins.iter().find(|w| w.id == *tid) {
                    let v = vis(w, sn, &opts);
                    match rows(w, &v).into_iter().find(|(_, r)| m[1] >= r[1] && m[1] < r[1] + RH) {
                        Some((_, r)) => green(d, r, m[1] < r[1] + RH / 2.0),
                        None => {
                            green(d, [w.x, w.y + HDR, w.w, 0.0], true);
                            green(d, [w.x, w.y, w.w, w.h], false);
                        }
                    }
                }
            }
            DropAt::New { tid, .. } => {
                if let Some(w) = a.wins.iter().find(|w| w.id == *tid) {
                    border(d, [w.x + 1.0, w.y + 1.0, w.w - 2.0, RH], 0xFF00_FF00);
                }
            }
        }
    }
    // Hover visualisation and the update animation.
    if opts.vis {
        if on {
            let hs = slot_at(pan, m).filter(|s| sn.items.iter().any(|i| i.slot == *s));
            for w in &a.wins {
                let v = vis(w, sn, &opts);
                if hidden(w, &v) {
                    continue;
                }
                for (e, r) in rows(w, &v) {
                    let ent = &w.entries[e];
                    if let Some(s) = hs
                        && let Some(it) = sn.items.iter().find(|i| i.slot == s)
                        && it.kind == ent.kind
                    {
                        let col = if ent.global { 0x80FF_FF00 } else if ent.slot == s { 0x8000_FF00 } else { 0 };
                        if col != 0 {
                            border(d, r, col);
                        }
                    }
                    if inside([r[0] + 10.0, r[1], r[2] - 20.0, 10.0], m) && !dragging {
                        let want = sn.shown(ent, w.preset);
                        for it in &sn.items {
                            let applies = it.kind == ent.kind && it.props.iter().any(|p| p.key == ent.key) && (ent.global || it.slot == ent.slot);
                            let Some(sr) = slot_box(pan, it.slot) else { continue };
                            if applies {
                                let cur = super::screens::setting(&it.stack, &ent.key, ent.def);
                                let col = if (cur - want).abs() < 1e-6 { 0x8000_FF00 } else { 0x80FF_9100 };
                                d.fill([sr[0] + 1.0, sr[1] + 1.0, 16.0, 16.0], col);
                            }
                        }
                    }
                }
            }
        }
        for (s, t) in &a.anim {
            if let Some(sr) = slot_box(pan, *s) {
                let f = 1.0 - now.saturating_sub(*t) as f32 / 500.0;
                let sz = 16.0 * f;
                d.fill([sr[0] + 1.0 + (16.0 - sz) / 2.0, sr[1] + 1.0 + (16.0 - sz) / 2.0, sz, sz], 0x8000_FFFF);
            }
        }
    }
    // The corner buttons.
    if on {
        if opts.delzone {
            let r = delzone(gui);
            let over = matches!(&a.drag, Some(Drag::Move { .. })) && inside(r, m);
            d.fill(r, if over { 0xFFCC_3333 } else { 0xFF60_2020 });
            icon(d, "bin", r, 1.0);
        }
        if opts.newgrp {
            let r = newgrp(gui, &opts);
            d.fill(r, if inside(r, m) { 0xFF50_7050 } else { 0xFF30_5030 });
            icon(d, "new_group", r, 1.0);
        }
    }
    // A popup menu over everything.
    if let Some(p) = u.adv.popup.clone() {
        let labels = popup_labels(u, sn, &p);
        let r = popup_rect(popup_at(&p), &labels, gui);
        d.fill(r, 0xFF00_0000);
        d.fill(shrink(r, 1.0), th().popup);
        for (k, l) in labels.iter().enumerate() {
            let line = [r[0] + 1.0, r[1] + 1.0 + k as f32 * 11.0, r[2] - 2.0, 11.0];
            if inside(line, m) {
                d.fill(line, 0xFF40_4860);
            }
            d.text(l, [line[0] + 3.0, line[1] + 2.0], if matches!(p, Popup::Props { .. }) { 0xFFFF_AA00 } else { 0xFFE0_E0E0 }, false);
        }
    }
}

fn adv_tooltip(host: &dyn ClientHost, o: [f32; 2], at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let m = [o[0] + at[0], o[1] + at[1]];
    let mods = host.modifiers().bits;
    let (shift, ctrl) = (mods & 1 != 0, mods & 2 != 0);
    let sn = snap(host);
    let heads = [
        lang(host, "gui.sunnyevolution.config.advanced", "Toggle advanced config mode"),
        lang(host, "gui.sunnyevolution.config.options", "Options"),
        lang(host, "gui.sunnyevolution.config.hud_editor", "Open HUD configuration GUI."),
        if light() { lang(host, "gui.sunnyevolution.config.theme_light", "Theme: Light (click for dark)") }
        else { lang(host, "gui.sunnyevolution.config.theme_dark", "Theme: Dark (click for light)") },
        lang(host, "gui.sunnyevolution.config.minimise", "Show / Hide Inventory"),
        lang(host, "gui.sunnyevolution.config.module_grid", "Open Module Configuration GUI"),
    ];
    let mut add = |s: &str| lines.push((Text::literal(s), u32::MAX));
    with_ui(|u| {
        let a = &u.adv;
        let hat = [m[0] - a.panel[0], m[1] - a.panel[1]];
        for (k, (r, ..)) in header_buttons(a.on, a.min).into_iter().enumerate() {
            if inside(r, hat) && header_enabled(k, a.on) {
                add(&heads[k]);
                return;
            }
        }
        if !(a.on || a.opts.cross) {
            return;
        }
        if a.popup.is_some() {
            return;
        }
        if let Some(Drag::Move { id, .. }) = &a.drag {
            if a.on && a.opts.delzone && inside(delzone(a.gui), m) {
                add(&word(wd::T_DROP_DELETE));
            } else {
                match drop_target(a, &sn, *id, m) {
                    Some(DropAt::Group { .. }) => add(&word(wd::T_ADD_GROUP)),
                    Some(DropAt::New { .. }) => add(&word(wd::T_NEW_GROUP)),
                    None => {}
                }
            }
            return;
        }
        if a.on && a.opts.delzone && inside(delzone(a.gui), m) {
            add(&word(wd::T_DELZONE));
            return;
        }
        if a.on && a.opts.newgrp && inside(newgrp(a.gui, &a.opts), m) {
            add(&word(wd::T_NEWGRP));
            return;
        }
        for w in a.wins.iter().rev() {
            let v = vis(w, &sn, &a.opts);
            if hidden(w, &v) {
                continue;
            }
            let Some(h) = hit_win(w, &v, m) else { continue };
            match h {
                Hit::Move => add(&word(if ctrl { wd::T_DELETE } else if shift { wd::T_COPY } else { wd::T_MOVE })),
                Hit::Collapse => add(&word(if w.preset && w.collapsed { wd::T_EDIT_PRESET } else if w.collapsed { wd::T_EXPAND } else { wd::T_COLLAPSE })),
                Hit::PresetT => {
                    add(&word(wd::T_PRESET));
                    add(&word(wd::T_PRESET_NOTE));
                }
                Hit::GBind => add(&word(wd::T_GBIND)),
                Hit::Apply => add(&word(wd::T_APPLY)),
                Hit::KeyBtn => add(&word(wd::T_KEYBIND)),
                Hit::Name => add(&word(wd::T_NAME)),
                Hit::Resize(_) => add(&word(wd::T_RESIZE)),
                Hit::RowBtn(_) => {
                    add(&word(wd::T_ROW_MOVE));
                    add(&word(wd::T_ROW_COPY));
                    add(&word(wd::T_ROW_DELETE));
                }
                Hit::Global(_) => {
                    add(&word(wd::T_GLOBAL));
                    add(&word(wd::T_GLOBAL_NOTE));
                }
                Hit::Body | Hit::Arrow(..) | Hit::Track(..) | Hit::Toggle(..) => {
                    if let Some((e, r)) = rows(w, &v).into_iter().find(|(_, r)| inside(*r, m)) {
                        let ent = &w.entries[e];
                        if !ent.global && sn.owner(ent).is_none() {
                            add(&word(wd::T_MISSING));
                        }
                        let _ = r;
                    }
                }
            }
            return;
        }
    });
}

// ---- Saved state -----------------------------------------------------------------------------------------------------

fn ensure_loaded(host: &dyn Host) {
    // The path is copied only while the state still has to load (perf budget).
    let (done, path) = with_ui(|u| (u.adv.loaded, if u.adv.loaded { None } else { u.ui_path.clone() }));
    let Some(path) = path else { return };
    if done {
        return;
    }
    let mut text = String::new();
    if let Some(bytes) = read_state(&path, UI_FILE, host) {
        text = String::from_utf8_lossy(&bytes).into_owned();
    }
    with_ui(|u| {
        parse_ui(&text, &mut u.adv);
        u.adv.loaded = true;
    });
}

fn save_if_dirty(_host: &dyn Host) {
    let saved = with_ui(|u| {
        if !u.adv.dirty {
            return None;
        }
        u.adv.dirty = false;
        u.ui_path.clone().map(|p| (p, ser_ui(&u.adv)))
    });
    if let Some((p, t)) = saved {
        write_path(&p, &t);
    }
}

fn ser_ui(a: &Adv) -> String {
    let b = |x: bool| if x { 1 } else { 0 };
    let o = &a.opts;
    let mut s = String::from("SE-UI 1\n");
    s += &format!("O {},{},{},{},{},{},{},{}\n", b(a.on), b(a.min), b(o.unavail), b(o.snap), b(o.vis), b(o.newgrp), b(o.delzone), b(o.cross));
    s += &format!("T {}\n", b(light()));
    for (k, p) in HUD_POS.lock().unwrap_or_else(|e| e.into_inner()).iter().enumerate() {
        s += &format!("H {k},{},{}\n", p[0], p[1]);
    }
    for w in &a.wins {
        s += &format!("W {},{},{},{},{},{},{},{},{},{},{}|{}\n", b(w.group), b(w.preset), b(w.collapsed), b(w.manual_h), b(w.gbind),
            w.x, w.y, w.w, w.h, w.mods, w.key, w.name.replace(['|', '\n', '\r'], "/"));
        for e in &w.entries {
            s += &format!("E {},{},{},{},{},{},{},{},{},{},{},{},{}\n", e.kind, e.slot, b(e.global), b(e.integer), b(e.toggle), e.fmt, b(e.module),
                e.min, e.max, e.def, e.value, e.key, e.label.replace([',', '\n', '\r'], " "));
        }
    }
    s
}

/// Unreadable lines are skipped.
fn parse_ui(text: &str, a: &mut Adv) {
    let mut wins: Vec<Win> = Vec::new();
    let mut cur: Option<Win> = None;
    let mut id = 0u32;
    LIGHT.store(false, Ordering::Relaxed);
    let mut hud = HUD_DEFAULT;
    for line in text.lines() {
        let (tag, rest) = line.split_once(' ').unwrap_or((line, ""));
        match tag {
            "T" => LIGHT.store(rest.trim() == "1", Ordering::Relaxed),
            "H" => {
                let f: Vec<&str> = rest.split(',').collect();
                if let [k, x, y] = f[..]
                    && let (Ok(k), Ok(x), Ok(y)) = (k.parse::<usize>(), x.parse::<f32>(), y.parse::<f32>())
                    && k < hud.len()
                    && x.is_finite()
                    && y.is_finite()
                {
                    hud[k] = [x, y];
                }
            }
            "O" => {
                let f: Vec<&str> = rest.split(',').collect();
                if f.len() >= 8 {
                    let b = |i: usize| f[i] == "1";
                    a.on = b(0);
                    a.min = b(1);
                    a.opts = Opts { unavail: b(2), snap: b(3), vis: b(4), newgrp: b(5), delzone: b(6), cross: b(7) };
                }
            }
            "W" => {
                if let Some(w) = cur.take() {
                    wins.push(w);
                }
                id += 1;
                cur = (|| -> Option<Win> {
                    let (head, name) = rest.split_once('|')?;
                    let f: Vec<&str> = head.split(',').collect();
                    if f.len() < 11 {
                        return None;
                    }
                    let b = |i: usize| f[i] == "1";
                    let n = |i: usize| f[i].parse::<f32>().ok().filter(|v| v.is_finite());
                    Some(Win { id, group: b(0), preset: b(1), collapsed: b(2), manual_h: b(3), gbind: b(4), name: name.chars().take(24).collect(),
                        key: f[10].to_owned(), mods: f[9].parse::<u32>().ok()? & 7, x: n(5)?, y: n(6)?, w: n(7)?, h: n(8)?, scroll: 0.0, entries: Vec::new() })
                })();
            }
            "E" => {
                if let Some(w) = cur.as_mut() {
                    let e = (|| -> Option<Entry> {
                        let f: Vec<&str> = rest.splitn(13, ',').collect();
                        if f.len() < 13 {
                            return None;
                        }
                        let b = |i: usize| f[i] == "1";
                        let n = |i: usize| f[i].parse::<f64>().ok().filter(|v| v.is_finite());
                        Some(Entry { kind: f[0].parse().ok()?, slot: f[1].parse().ok()?, global: b(2), integer: b(3), toggle: b(4), fmt: f[5].parse().ok()?,
                            module: b(6), min: n(7)?, max: n(8)?, def: n(9)?, value: n(10)?, key: f[11].to_owned(), label: f[12].to_owned() })
                    })();
                    if let Some(e) = e {
                        w.entries.push(e);
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(w) = cur.take() {
        wins.push(w);
    }
    for w in wins.iter_mut() {
        if !w.group {
            w.entries.truncate(1);
        }
        fix_h(w);
    }
    wins.retain(|w| w.group || !w.entries.is_empty());
    wins.truncate(MAX_WINS);
    *HUD_POS.lock().unwrap_or_else(|e| e.into_inner()) = hud;
    a.wins = wins;
    a.next_id = id;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_preset_entry_is_rejected() {
        let mut payload = vec![1, b'P', 1, 2, (-8_i8).to_le_bytes()[0]];
        payload.extend_from_slice(&2.5_f64.to_le_bytes());
        payload.extend_from_slice(&[3, b'k', b'e', b'y']);

        for end in 2..payload.len() {
            let mut cursor = 0;
            let truncated = &payload[..end];
            assert_eq!(read_str(truncated, &mut cursor).as_deref(), Some("P"));
            assert_eq!(read_preset_entry(truncated, &mut cursor), None);
            assert_eq!(cursor, 2);
        }

        let mut cursor = 2;
        assert_eq!(read_preset_entry(&payload, &mut cursor), Some((true, 2, -8, 2.5, "key".into())));
        assert_eq!(cursor, payload.len());
    }

    fn ent(key: &str) -> Entry {
        Entry { kind: 3, slot: 0, key: key.into(), label: key.into(), global: false, module: false, integer: false, toggle: false, fmt: 0,
            min: 0.0, max: 10.0, def: 5.0, value: 5.0 }
    }

    fn single(id: u32, x: f32, y: f32, key: &str) -> Win {
        let mut w = blank(id, false);
        (w.x, w.y) = (x, y);
        w.entries.push(ent(key));
        w
    }

    fn group(id: u32, x: f32, y: f32, keys: &[&str]) -> Win {
        let mut w = blank(id, true);
        (w.x, w.y) = (x, y);
        w.entries = keys.iter().map(|k| ent(k)).collect();
        fix_h(&mut w);
        w
    }

    fn adv(wins: Vec<Win>) -> Adv {
        let next_id = wins.iter().map(|w| w.id).max().unwrap_or(0);
        Adv { wins, next_id, gui: [800.0, 600.0], ..Adv::default() }
    }

    fn no_items() -> Snap {
        Snap { items: Vec::new() }
    }

    fn keys(w: &Win) -> Vec<&str> {
        w.entries.iter().map(|e| e.key.as_str()).collect()
    }

    #[test]
    fn snapping_pushes_along_the_smaller_overlap_fraction() {
        // 10 of 100 across vs 24 of 24 down: pushed out to the left.
        assert_eq!(snap_rect([0.0, 0.0, 100.0, 24.0], &[[90.0, 0.0, 100.0, 24.0]]), [-10.0, 0.0, 100.0, 24.0]);
        // 4 of 24 down vs 100 of 100 across: pushed up.
        assert_eq!(snap_rect([0.0, 0.0, 100.0, 24.0], &[[0.0, 20.0, 100.0, 24.0]]), [0.0, -4.0, 100.0, 24.0]);
        // Right of the other's centre: pushed to the right.
        assert_eq!(snap_rect([95.0, 0.0, 100.0, 24.0], &[[0.0, 0.0, 100.0, 24.0]]), [100.0, 0.0, 100.0, 24.0]);
        // No overlap: unchanged.
        assert_eq!(snap_rect([0.0, 0.0, 10.0, 10.0], &[[20.0, 0.0, 10.0, 10.0]]), [0.0, 0.0, 10.0, 10.0]);
    }

    #[test]
    fn snapping_only_counts_newly_overlapped_windows() {
        let wins = vec![single(1, 0.0, 0.0, "a"), single(2, 100.0, 0.0, "b"), single(3, 400.0, 0.0, "c")];
        let r = [50.0, 0.0, 150.0, 24.0];
        assert_eq!(overlapping(&wins, 9, r), vec![1, 2]);
        assert_eq!(snap_targets(&wins, 9, r, &[1]).len(), 1);
        assert!(snap_targets(&wins, 9, r, &[1, 2]).is_empty());
        assert_eq!(
            snap_targets(&wins, 1, rect_of(&wins[0]), &[]),
            vec![rect_of(&wins[1])],
            "a window never snaps against itself",
        );
    }

    #[test]
    fn moving_snaps_and_stays_on_screen() {
        let mut a = adv(vec![single(1, 0.0, 100.0, "a"), single(2, 300.0, 100.0, "b")]);
        // Window 1 (150 wide) dragged to x 160 overlaps window 2 by 10 px across: pushed back to touch it.
        move_to(&mut a, 1, [0.0, 0.0], &[], [160.0, 100.0], true);
        assert_eq!((a.wins[0].x, a.wins[0].y), (150.0, 100.0));
        // Snapping off: it stays where the mouse put it.
        move_to(&mut a, 1, [0.0, 0.0], &[], [160.0, 100.0], false);
        assert_eq!(a.wins[0].x, 160.0);
        // Already overlapping window 2 when the drag began: not pushed.
        move_to(&mut a, 1, [0.0, 0.0], &[2], [160.0, 100.0], true);
        assert_eq!(a.wins[0].x, 160.0);
        // Never off screen.
        move_to(&mut a, 1, [0.0, 0.0], &[], [-50.0, 900.0], true);
        assert_eq!((a.wins[0].x, a.wins[0].y), (0.0, 576.0));
    }

    #[test]
    fn drop_index_by_half_rows() {
        let rows = [(0, [0.0, 10.0, 100.0, RH]), (1, [0.0, 32.0, 100.0, RH])];
        assert_eq!(insert_index(&rows, 2, 15.0), 0);
        assert_eq!(insert_index(&rows, 2, 25.0), 1);
        assert_eq!(insert_index(&rows, 2, 40.0), 1);
        assert_eq!(insert_index(&rows, 2, 50.0), 2);
        assert_eq!(insert_index(&rows, 2, 5.0), 2, "off every row: the end");
        assert_eq!(insert_index(&[], 0, 5.0), 0);
    }

    #[test]
    fn drop_targets_singles_and_groups() {
        let a = adv(vec![single(1, 0.0, 0.0, "drag"), single(2, 100.0, 100.0, "t"), group(3, 300.0, 100.0, &["g0", "g1"])]);
        let sn = no_items();
        // The target single's row is [101, 101, 148, 22]; the drop area is that shrunk by 8 px.
        assert!(matches!(drop_target(&a, &sn, 1, [150.0, 110.0]), Some(DropAt::New { tid: 2, after: false })));
        assert!(matches!(drop_target(&a, &sn, 1, [150.0, 114.0]), Some(DropAt::New { tid: 2, after: true })));
        assert!(drop_target(&a, &sn, 1, [150.0, 103.0]).is_none(), "the 8-px rim is not a target");
        // Group rows start at y 113: the lower half of row 0 inserts at 1.
        assert!(matches!(drop_target(&a, &sn, 1, [350.0, 128.0]), Some(DropAt::Group { tid: 3, at: 1 })));
        // A group is never dropped onto anything.
        assert!(drop_target(&a, &sn, 3, [150.0, 110.0]).is_none());
        // A collapsed group takes nothing.
        let mut b = adv(vec![single(1, 0.0, 0.0, "drag"), group(3, 300.0, 100.0, &["g0", "g1"])]);
        b.wins[1].collapsed = true;
        fix_h(&mut b.wins[1]);
        assert!(drop_target(&b, &sn, 1, [350.0, 104.0]).is_none());
    }

    #[test]
    fn dropping_into_a_group_and_making_a_group() {
        let mut a = adv(vec![group(3, 300.0, 100.0, &["g0", "g1"]), single(1, 0.0, 0.0, "x")]);
        apply_drop(&mut a, 1, DropAt::Group { tid: 3, at: 1 });
        assert_eq!(a.wins.len(), 1);
        assert_eq!(keys(&a.wins[0]), ["g0", "x", "g1"]);
        assert_eq!(a.wins[0].h, 13.0 + content_h(3), "the height follows the content");

        let mut b = adv(vec![single(2, 100.0, 100.0, "t"), single(1, 0.0, 0.0, "x")]);
        apply_drop(&mut b, 1, DropAt::New { tid: 2, after: true });
        assert_eq!(b.wins.len(), 1, "both singles are replaced by the group");
        let g = &b.wins[0];
        assert!(g.group);
        assert_eq!((g.x, g.y, g.w), (99.0, 89.0, 151.0), "row minus 2 across, 12 up, 3 wider than the row");
        assert_eq!(keys(g), ["t", "x"]);
        assert_eq!(g.name, "Group");

        let mut c = adv(vec![single(2, 100.0, 100.0, "t"), single(1, 0.0, 0.0, "x")]);
        apply_drop(&mut c, 1, DropAt::New { tid: 2, after: false });
        assert_eq!(keys(&c.wins[0]), ["x", "t"]);
    }

    #[test]
    fn resize_limits() {
        // Width 80..250, from either side; a single window keeps its height.
        assert_eq!(resize_rect([100.0, 100.0, 150.0, 24.0], 2, [500.0, 50.0], false, 24.0), ([100.0, 100.0, 250.0, 24.0], false));
        assert_eq!(resize_rect([100.0, 100.0, 150.0, 24.0], 1, [100.0, 0.0], false, 24.0), ([170.0, 100.0, 80.0, 24.0], false));
        // A group's height 37..content height; the top edge moves y.
        assert_eq!(resize_rect([0.0, 100.0, 150.0, 81.0], 8, [0.0, 500.0], true, 81.0), ([0.0, 100.0, 150.0, 81.0], true));
        assert_eq!(resize_rect([0.0, 100.0, 150.0, 81.0], 4, [0.0, 100.0], true, 81.0), ([0.0, 144.0, 150.0, 37.0], true));
        assert!(!resize_rect([0.0, 100.0, 150.0, 81.0], 2, [10.0, 10.0], true, 81.0).1, "a side handle leaves the height");
    }

    #[test]
    fn group_heights() {
        assert_eq!(content_h(0), 24.0);
        assert_eq!(content_h(2), 59.0);
        assert_eq!(content_h(20), 300.0);
        let mut g = group(1, 0.0, 0.0, &[]);
        assert_eq!((g.w, g.h), (150.0, 37.0), "an empty group is 150 x 37");
        g.entries = vec![ent("a"), ent("b")];
        fix_h(&mut g);
        assert_eq!(g.h, 72.0);
        // A manual height sticks ...
        g.h = 50.0;
        g.manual_h = true;
        fix_h(&mut g);
        assert_eq!(g.h, 50.0);
        // ... until it equals the content height again.
        g.h = 72.0;
        fix_h(&mut g);
        assert!(!g.manual_h);
        g.collapsed = true;
        fix_h(&mut g);
        assert_eq!(g.h, HDR);
        g.preset = true;
        fix_h(&mut g);
        assert_eq!(g.h, 25.0);
    }

    #[test]
    fn handles_are_one_pixel_on_singles_three_on_groups() {
        let s = single(1, 100.0, 100.0, "a");
        assert_eq!(handle_edges(&s, [100.5, 110.0]), 1);
        assert_eq!(handle_edges(&s, [101.5, 110.0]), 0);
        assert_eq!(handle_edges(&s, [249.5, 110.0]), 2);
        assert_eq!(handle_edges(&s, [150.0, 100.5]), 0, "a single window has no top handle");
        let g = group(2, 100.0, 100.0, &["a"]);
        assert_eq!(handle_edges(&g, [102.5, 120.0]), 1);
        assert_eq!(handle_edges(&g, [102.5, 101.0]), 5);
        assert_eq!(handle_edges(&g, [150.0, 100.0 + g.h - 1.0]), 8);
    }

    #[test]
    fn row_buttons_move_copy_delete() {
        let sn = no_items();
        let mk = || Ui { adv: adv(vec![group(3, 300.0, 100.0, &["a", "b"])]), ..Ui::default() };
        let v = [0usize, 1];
        // Click: out of the group, into a new single window attached to the mouse.
        let mut u = mk();
        win_click(&mut u, &sn, 0, &v, Hit::RowBtn(0), [440.0, 115.0], false, 0, 0);
        assert_eq!(u.adv.wins.len(), 2);
        assert_eq!(keys(&u.adv.wins[0]), ["b"]);
        assert_eq!(keys(&u.adv.wins[1]), ["a"]);
        assert!(!u.adv.wins[1].group);
        assert!(matches!(u.adv.drag, Some(Drag::Move { attach: 1, .. })));
        // Shift: copied out, the group unchanged.
        let mut u = mk();
        win_click(&mut u, &sn, 0, &v, Hit::RowBtn(1), [440.0, 137.0], false, 1, 0);
        assert_eq!(keys(&u.adv.wins[0]), ["a", "b"]);
        assert_eq!(keys(&u.adv.wins[1]), ["b"]);
        // Ctrl: deleted from the group.
        let mut u = mk();
        win_click(&mut u, &sn, 0, &v, Hit::RowBtn(0), [440.0, 115.0], false, 2, 0);
        assert_eq!(u.adv.wins.len(), 1);
        assert_eq!(keys(&u.adv.wins[0]), ["b"]);
        assert!(u.adv.drag.is_none());
    }

    #[test]
    fn move_button_moves_copies_deletes() {
        let sn = no_items();
        let mk = || Ui { adv: adv(vec![single(1, 0.0, 0.0, "a"), single(2, 0.0, 200.0, "b")]), ..Ui::default() };
        let mut u = mk();
        win_click(&mut u, &sn, 0, &[0], Hit::Move, [145.0, 5.0], false, 0, 0);
        assert_eq!(u.adv.wins[1].id, 1, "brought to the front");
        assert!(matches!(u.adv.drag, Some(Drag::Move { id: 1, attach: 0, .. })));
        let mut u = mk();
        win_click(&mut u, &sn, 0, &[0], Hit::Move, [145.0, 5.0], false, 1, 0);
        assert_eq!(u.adv.wins.len(), 3, "Shift copies");
        let mut u = mk();
        win_click(&mut u, &sn, 0, &[0], Hit::Move, [145.0, 5.0], false, 2, 0);
        assert_eq!(u.adv.wins.len(), 1, "Ctrl deletes");
        assert_eq!(u.adv.wins[0].id, 2);
    }

    #[test]
    fn collapse_and_preset_toggles() {
        let sn = no_items();
        let mut u = Ui { adv: adv(vec![group(1, 0.0, 0.0, &["a"]), single(2, 0.0, 200.0, "b")]), ..Ui::default() };
        win_click(&mut u, &sn, 0, &[0], Hit::Collapse, [3.0, 3.0], false, 0, 0);
        assert!(u.adv.wins[0].collapsed);
        assert_eq!(u.adv.wins[0].h, HDR);
        win_click(&mut u, &sn, 0, &[0], Hit::Collapse, [3.0, 3.0], false, 0, 0);
        assert_eq!(u.adv.wins[1].id, 1, "expanding brings it to the front");
        win_click(&mut u, &sn, 1, &[0], Hit::PresetT, [3.0, 3.0], false, 0, 0);
        assert!(u.adv.wins[1].preset && u.adv.wins[1].collapsed);
        assert_eq!(u.adv.wins[1].h, 25.0);
    }

    #[test]
    fn new_group_is_empty_150_by_37_and_attached() {
        let mut a = adv(Vec::new());
        spawn_group(&mut a, [400.0, 300.0]);
        let g = &a.wins[0];
        assert!(g.group && g.entries.is_empty());
        assert_eq!((g.x, g.y, g.w, g.h), (390.0, 294.0, 150.0, 37.0));
        assert!(matches!(a.drag, Some(Drag::Move { attach: 1, .. })));
    }

    #[test]
    fn preset_edits_store_without_sending() {
        let sn = no_items();
        let mut a = adv(vec![group(1, 0.0, 0.0, &["a"])]);
        a.wins[0].preset = true;
        edit_entry(&mut a, &sn, 0, 0, Op::Step(true, false), 0);
        assert_eq!(a.wins[0].entries[0].value, 6.0);
        edit_entry(&mut a, &sn, 0, 0, Op::Set(99.0), 0);
        assert_eq!(a.wins[0].entries[0].value, 10.0, "clamped to the range");
        edit_entry(&mut a, &sn, 0, 0, Op::Step(false, true), 0);
        assert_eq!(a.wins[0].entries[0].value, 8.0, "Shift doubles the step");
        assert!(a.pending.once.is_empty() && a.pending.sets.is_empty());
    }

    #[test]
    fn attached_windows() {
        assert!(keeps_attached(1, [10.0, 10.0], [11.0, 12.0]), "a click keeps the new window on the mouse");
        assert!(!keeps_attached(1, [10.0, 10.0], [30.0, 10.0]), "a drag gesture drops it on release");
        assert!(!keeps_attached(0, [10.0, 10.0], [10.0, 10.0]));
        assert!(keeps_attached(2, [10.0, 10.0], [90.0, 10.0]));
    }

    #[test]
    fn finishing_a_move_over_the_delete_zone_deletes() {
        let sn = no_items();
        let mut a = adv(vec![single(1, 0.0, 0.0, "a"), group(2, 200.0, 200.0, &[])]);
        a.on = true;
        finish_move(&mut a, &sn, 2, [795.0, 5.0]);
        assert_eq!(a.wins.len(), 1);
        a.opts.delzone = false;
        finish_move(&mut a, &sn, 1, [795.0, 5.0]);
        assert_eq!(a.wins.len(), 1, "a hidden delete zone deletes nothing");
    }

    #[test]
    fn options_labels_follow_the_setting() {
        let mut o = Opts::default();
        assert_eq!(opt_label(1, &o), "Snapping: Enabled");
        assert_eq!(opt_label(0, &o), "Unavailable: Shown");
        assert_eq!(opt_label(5, &o), "Advanced Crossover: Disabled");
        *opt_mut(&mut o, 1) = false;
        *opt_mut(&mut o, 4) = false;
        assert_eq!(opt_label(1, &o), "Snapping: Disabled");
        assert_eq!(opt_label(4, &o), "\"Delete Zone\": Hidden");
    }

    #[test]
    fn hidden_entries_and_windows() {
        let sn = no_items();
        let mut o = Opts::default();
        let s = single(1, 0.0, 0.0, "a");
        assert_eq!(vis(&s, &sn, &o), vec![0]);
        o.unavail = false;
        assert!(vis(&s, &sn, &o).is_empty());
        assert!(hidden(&s, &vis(&s, &sn, &o)));
        let mut g = s.clone();
        g.entries[0].global = true;
        assert_eq!(vis(&g, &sn, &o), vec![0], "global entries always show");
    }

    #[test]
    fn words_have_one_key_each() {
        let mut seen = HashSet::new();
        for (k, en) in WORDS_EN {
            assert!(k.split('.').take(3).eq(["gui", "sunnyevolution", "config"]), "{k}");
            assert!(!en.is_empty());
            assert!(seen.insert(k), "duplicate {k}");
        }
        assert_eq!(word(wd::DROP_HERE), "Drop Property Here");
    }

    #[test]
    fn layout_round_trips() {
        let mut a = adv(vec![group(1, 10.0, 20.0, &["a", "b"]), single(2, 30.0, 40.0, "c")]);
        a.on = true;
        a.opts.snap = false;
        a.wins[0].name = "Mine".into();
        a.wins[0].preset = true;
        a.wins[0].key = "key.keyboard.g".into();
        a.wins[0].mods = 2;
        a.wins[1].entries[0].global = true;
        a.wins[1].entries[0].value = 7.5;
        let text = ser_ui(&a);
        let mut b = Adv::default();
        parse_ui(&format!("{text}E garbage\nW broken\n"), &mut b);
        assert!(b.on && !b.opts.snap);
        assert_eq!(b.wins.len(), 2, "unreadable lines are skipped");
        assert_eq!((b.wins[0].name.as_str(), b.wins[0].key.as_str(), b.wins[0].mods, b.wins[0].preset), ("Mine", "key.keyboard.g", 2, true));
        assert_eq!(keys(&b.wins[0]), ["a", "b"]);
        assert_eq!((b.wins[1].x, b.wins[1].y), (30.0, 40.0));
        assert!(b.wins[1].entries[0].global);
        assert_eq!(b.wins[1].entries[0].value, 7.5);
    }
}
