//! The wireless access point (WirelessAccessPointBlockEntity: its booster slot, range, look and the link slots) and
//! the item-held menus (ItemMenuHost): the wireless terminal and wireless crafting terminal (WirelessTerminalItem,
//! WirelessCraftingTerminalItem, WirelessTerminalMenuHost), the portable item and fluid cells (`portable`) and the
//! network tool's toolbox (`toolbox`, NetworkToolMenuHost / ToolboxMenu).
//!
//! An item opens a blockless mod menu (`PlayerRef::open_mod_menu`, as Java's `MenuOpener.open` with an item locator):
//! one content menu type per kind, `data/ae2/sunrise/menu/<kind>.json`, whose `owned_slots` are the item's own
//! inventories (the upgrade cards, the wireless crafting terminal's grid, the toolbox's nine slots). They are filled
//! from the item as the menu opens and written back onto it after every change (`menu_slot_changed`, in the click's
//! transaction, as Java's item inventories save to the stack). The player's inventory below is the game's own, so
//! every vanilla slot behaviour is the game's. The terminal on top is the block terminal's drawing and grid clicks
//! (`screens`, `craft_screens`, `term_ui`, the menu type naming the kind), and a wireless terminal is a viewer of the
//! linked grid in `storage` like a terminal block's (`storage::opened_remote`): the same list, the same grid clicks
//! (`storage::menu_button`), crafting requests and the crafting status tab.
//!
//! Server rules (ItemMenuHost, AEBaseMenu): the item's inventory slot is locked while the menu is open (its slot
//! takes no click: `lockPlayerInventorySlot`, a DisabledSlot), and with the item in the off hand no hotbar swap is
//! taken (AEBaseMenu.clicked). Every tick and before each click the item must still be in its slot
//! (`ensureItemStillInSlot`: the same item), a wireless terminal linked, powered and in range of a working access
//! point of its grid (`WirelessTerminalMenuHost.rangeCheck`), and every ten ticks it pays its drain
//! (`ItemMenuHost.drainPower`); a failed check closes the menu (`stillValid`).

use crate::cells::*;
use crate::config::config;
use crate::screens::{side_panel, spr, tr};
use crate::storage::{self, Scope};
use crate::util::*;
use crate::world::{item_power, set_item_power};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) const WAP: &str = "ae2:wireless_access_point";
pub(crate) const BOOSTER: &str = "ae2:wireless_booster";
pub(crate) const NET_WIRELESS: &str = "ae2:wireless";
/// The item menus' types (`data/ae2/sunrise/menu/*.json`), which the terminal's code also takes as the screen's menu.
pub(crate) const WT: &str = "ae2:wireless_terminal";
pub(crate) const WCT: &str = "ae2:wireless_crafting_terminal";
pub(crate) const PORTABLE_ITEM: &str = "ae2:portable_item_cell";
pub(crate) const PORTABLE_FLUID: &str = "ae2:portable_fluid_cell";
pub(crate) const TOOLBOX: &str = "ae2:network_tool";

const TEXT: u32 = 0xFF40_4040;
/// The item's custom data: its link (`ae2:link`, the access point's position, and `ae2:link_dim`), the wireless
/// crafting terminal's grid (`ae2:craft_grid`).
const LINK: &str = "ae2:link";
const LINK_DIM: &str = "ae2:link_dim";
const GRID: &str = "ae2:craft_grid";
/// ItemPlace::PlayerSlot's number for the off hand, and the menu rules' (MenuContainer::Player).
const OFF_HAND_SLOT: i32 = -106;
const OFF_HAND_INDEX: usize = 40;
/// ClickType's ordinals as `menu_clicked` gives them.
const QUICK_MOVE: i32 = 1;
const SWAP: i32 = 2;
/// The key mappings (Hotkeys: AE2 binds none by default): id, label, the item kind they open.
const KEYS: [(&str, &str, &str); 3] = [
    ("wireless_terminal", "key.ae2.wireless_terminal", "wireless"),
    ("portable_item_cell", "key.ae2.portable_item_cell", "portable_item"),
    ("portable_fluid_cell", "key.ae2.portable_fluid_cell", "portable_fluid"),
];

// ---- Kinds

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Wireless,
    WirelessCrafting,
    PortableItem,
    PortableFluid,
    Toolbox,
}

impl Kind {
    pub(crate) fn of_item(item: &str) -> Option<Kind> {
        Some(match item {
            WT => Kind::Wireless,
            WCT => Kind::WirelessCrafting,
            TOOLBOX => Kind::Toolbox,
            i if i.starts_with("ae2:portable_item_cell_") => Kind::PortableItem,
            i if i.starts_with("ae2:portable_fluid_cell_") => Kind::PortableFluid,
            _ => return None,
        })
    }

    /// Its menu type.
    pub(crate) fn screen(self) -> &'static str {
        match self {
            Kind::Wireless => WT,
            Kind::WirelessCrafting => WCT,
            Kind::PortableItem => PORTABLE_ITEM,
            Kind::PortableFluid => PORTABLE_FLUID,
            Kind::Toolbox => TOOLBOX,
        }
    }

    pub(crate) fn from_screen(s: &str) -> Option<Kind> {
        [Kind::Wireless, Kind::WirelessCrafting, Kind::PortableItem, Kind::PortableFluid, Kind::Toolbox].into_iter().find(|k| k.screen() == s)
    }

    pub(crate) fn wireless(self) -> bool {
        matches!(self, Kind::Wireless | Kind::WirelessCrafting)
    }

    pub(crate) fn portable(self) -> bool {
        matches!(self, Kind::PortableItem | Kind::PortableFluid)
    }

    /// The item's upgrade slots (its UpgradeInventory): two on a wireless terminal, four on a portable item cell,
    /// three on a portable fluid cell.
    pub(crate) fn card_slots(self) -> usize {
        match self {
            Kind::Wireless | Kind::WirelessCrafting => 2,
            Kind::PortableItem => 4,
            Kind::PortableFluid => 3,
            Kind::Toolbox => 0,
        }
    }

    /// The item's own slots before its cards in the menu: the wireless crafting terminal's grid, the toolbox's nine.
    pub(crate) fn own_slots(self) -> usize {
        match self {
            Kind::WirelessCrafting | Kind::Toolbox => 9,
            _ => 0,
        }
    }

    /// The menu's container slots (its `owned_slots`).
    pub(crate) fn slots(self) -> usize {
        self.own_slots() + self.card_slots()
    }

    /// The cards the item takes and how many of each (Upgrades.add for the item).
    pub(crate) fn card_limit(self, card: &str) -> usize {
        match (self, card) {
            (Kind::Wireless | Kind::WirelessCrafting, "ae2:energy_card") => 2,
            // [tools] InitUpgrades: two Energy Cards on a portable cell.
            (Kind::PortableItem | Kind::PortableFluid, "ae2:energy_card") => 2,
            (Kind::PortableItem, "ae2:fuzzy_card" | "ae2:inverter_card" | "ae2:equal_distribution_card" | "ae2:void_card") => 1,
            (Kind::PortableFluid, "ae2:inverter_card" | "ae2:equal_distribution_card" | "ae2:void_card") => 1,
            _ => 0,
        }
    }

    /// The terminal's rows below its grid (the wireless crafting terminal has the crafting part).
    fn bottom(self) -> f32 {
        if self == Kind::WirelessCrafting { 170.0 } else { 97.0 }
    }

    /// The menu's title (the item's name; a portable cell's screen says "Portable Cell").
    fn title_key(self) -> &'static str {
        match self {
            Kind::Wireless => "item.ae2.wireless_terminal",
            Kind::WirelessCrafting => "item.ae2.wireless_crafting_terminal",
            Kind::PortableItem | Kind::PortableFluid => "gui.ae2.PortableCell",
            Kind::Toolbox => "gui.ae2.NetworkTool",
        }
    }
}

/// Whether `block` is an item menu's terminal kind (the terminal's drawing and clicks take it).
pub(crate) fn is_item_term(block: &str) -> bool {
    matches!(block, WT | WCT | PORTABLE_ITEM | PORTABLE_FLUID)
}

pub(crate) fn is_portable(block: &str) -> bool {
    matches!(block, PORTABLE_ITEM | PORTABLE_FLUID)
}

/// Whether `menu` is one of the item menus.
pub(crate) fn is_item_menu(menu: Option<&str>) -> bool {
    menu.and_then(Kind::from_screen).is_some()
}

/// An item terminal's title.
pub(crate) fn title(host: &dyn ClientHost, block: &str) -> Option<String> {
    Some(match block {
        WT => tr(host, "item.ae2.wireless_terminal", "Wireless Terminal"),
        WCT => tr(host, "item.ae2.wireless_crafting_terminal", "Wireless Crafting Terminal"),
        PORTABLE_ITEM | PORTABLE_FLUID => tr(host, "gui.ae2.PortableCell", "Portable Cell"),
        _ => return None,
    })
}

/// The menu rules' inventory index (MenuContainer::Player) of an ItemPlace::PlayerSlot number.
pub(crate) fn inventory_index(slot: i32) -> Option<usize> {
    if slot == OFF_HAND_SLOT { Some(OFF_HAND_INDEX) } else { usize::try_from(slot).ok().filter(|s| *s < 36) }
}

/// Upgrades' rule for card slot `slot` of `kind`'s menu (pure: unit tested): `card` goes in while fewer than its
/// limit are in the other card slots (`others`).
pub(crate) fn card_fits(kind: Kind, card: &str, others: &[String]) -> bool {
    others.iter().filter(|c| c.as_str() == card).count() < kind.card_limit(card)
}

// ---- Range and drain (pure: unit tested)

/// AEConfig.wireless_getMaxRange: base + multiplier * boosters^exp.
pub(crate) fn max_range(base: f64, multiplier: f64, exp: f64, boosters: f64) -> f64 {
    base + multiplier * boosters.max(0.0).powf(exp)
}

/// AEConfig.wireless_getPowerDrain: an access point's idle draw for its boosters.
pub(crate) fn wap_drain(base: f64, multiplier: f64, high: f64, boosters: f64) -> f64 {
    base + multiplier * boosters.powf(1.0 + boosters / high.max(1.0))
}

/// From the player's position to an access point's middle.
pub(crate) fn distance(at: [f64; 3], wap: Pos) -> f64 {
    (0..3).map(|i| (at[i] - f64::from(wap[i]) - 0.5).powi(2)).sum::<f64>().sqrt()
}

/// WirelessTerminalMenuHost.rangeCheck: of the grid's access points that work, the nearest that reaches `at`:
/// its position and distance.
pub(crate) fn best_wap(at: [f64; 3], waps: &[(Pos, f64, bool)]) -> Option<(Pos, f64)> {
    waps.iter()
        .filter(|(_, _, active)| *active)
        .map(|(p, range, _)| (*p, distance(at, *p), *range))
        .filter(|(_, d, range)| d <= range)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, d, _)| (p, d))
}

/// ItemMenuHost.drainPower for a wireless terminal: ten ticks of AEConfig.wireless_getDrainRate (the drain multiplier
/// a block of distance), with the power usage multiplier.
pub(crate) fn drain_ten_ticks(distance: f64, drain_multiplier: f64, usage: f64) -> f64 {
    10.0 * drain_multiplier * distance * usage
}

// ---- The access point

pub(crate) fn has_screen(block: &str) -> bool {
    block == WAP
}

/// Its three slots: the boosters, a terminal to link, the linked terminal (hoppers reach none).
pub(crate) fn container_of(block: &str) -> Option<ModContainer> {
    (block == WAP).then(|| ModContainer { slots: 3, faces: std::array::from_fn(|_| Vec::new()), inputs: (0..3).collect(), outputs: (0..3).collect(), insert_rules: Vec::new(), menu: Some(WAP.to_owned()) })
}

pub(crate) fn slot_rules(menu: &str, slot: usize, stack: &ItemStack, may_place: &mut bool, max_stack: &mut u32) {
    if menu != WAP {
        return;
    }
    match slot {
        0 => {
            *may_place = sid(stack) == BOOSTER;
            *max_stack = 64;
        }
        1 => {
            *may_place = crate::powered::is_wireless_terminal(sid(stack));
            *max_stack = 1;
        }
        _ => *may_place = false,
    }
}

fn boosters(stack: Option<&ItemStack>) -> f64 {
    stack.filter(|s| sid(s) == BOOSTER).map_or(0.0, |s| f64::from(s.count()))
}

fn range_for(boosters: f64) -> f64 {
    let c = config();
    max_range(c.wireless_base_range, c.wireless_booster_range_multiplier, c.wireless_booster_exp, boosters)
}

/// WirelessAccessPointBlockEntity.updatePower: the access point's idle draw with its boosters (the grid's drain).
pub(crate) fn wap_idle(host: &dyn Host, level: LevelRef, pos: Pos) -> f64 {
    let c = config();
    wap_drain(c.wireless_base_cost, c.wireless_cost_multiplier, c.wireless_high_wireless_count, boosters(crate::bus::item_slot(host, level, pos, 0).as_ref()))
}

/// The access point's tick: its range and state for the screen (data slots), its look, and a terminal in the link slot
/// linked here and moved to the out slot.
pub(crate) fn wap_tick(host: &mut dyn ServerHost, pos: Pos, fields: &mut Fields) {
    let dim = host.dimension();
    if fields.items.len() < 3 {
        fields.items.resize(3, None);
    }
    if fields.data.len() < 2 {
        fields.data.resize(2, 0);
    }
    let (_, online, active) = crate::net::device_state(dim, pos);
    let n = boosters(fields.items[0].as_ref());
    fields.data[0] = i32::from(active) | ((n as i32) << 1);
    fields.data[1] = range_for(n).min(32_000.0) as i32;
    let look = if active { "has_channel" } else if online { "on" } else { "off" };
    if let Some(level) = here(&*host)
        && level.block_property(&*host, pos, "state").map(str::to_owned).is_some_and(|v| v != look)
    {
        crate::util::set_prop(host, pos, "state", look, 2);
    }
    let linkable = fields.items[1].as_ref().is_some_and(|s| crate::powered::is_wireless_terminal(sid(s)));
    if linkable && fields.items[2].is_none() {
        if let Some(mut t) = fields.items[1].take() {
            set_link(&mut t, dim, pos);
            fields.items[2] = Some(t);
        }
    }
}

/// A use of the access point (not sneaking) opens its screen, claimed at the block's phase as the charger's is (its
/// beacon template would answer the use first).
pub(crate) fn wap_use(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    if crate::net::block_id(&*host, level, click.pos) != WAP {
        return None;
    }
    // WirelessAccessPointBlock.use: not while sneaking (isInAlternateUseMode).
    if sneaking(&*host, click.player) {
        return None;
    }
    let entity = host.block_entity(level, click.pos)?;
    let player = host.player(click.player)?;
    let _ = player.open_menu(host, entity);
    Some(InteractionResult::SuccessServer)
}

pub(crate) fn screen(block: &str) -> Option<MenuScreenLayout> {
    if block != WAP {
        return None;
    }
    // screens/wireless_access_point.json: the boosters at 80, 47; the link panel's in and out on the right.
    let slots = vec![Some(slot_at([80.0, 47.0])), Some(slot_at([193.0, 10.0])), Some(slot_at([193.0, 68.0]))];
    Some(MenuScreenLayout { width: 222.0, height: 166.0, slots, inventory_y: 84.0, inventory_x: 8.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() })
}

pub(crate) fn screen_draw(host: &dyn ClientHost, block: &str, data: &[i32], d: &mut dyn DrawContext, o: [f32; 2]) -> bool {
    if block != WAP {
        return false;
    }
    let tex = "ae2:gui/wireless_access_point";
    spr(d, tex, o, [0.0, 0.0], [0.0, 0.0, 176.0, 166.0]);
    // The link panel, run down to the window's foot.
    let px = 178.0;
    spr(d, tex, o, [px, 0.0], [198.0, 0.0, 44.0, 94.0]);
    d.sprite(tex, [198.0, 90.0, 44.0, 1.0], [o[0] + px, o[1] + 94.0, 44.0, 68.0], None);
    spr(d, tex, o, [px, 162.0], [198.0, 94.0, 44.0, 4.0]);
    d.text(&tr(host, "gui.ae2.Wireless", "Wireless Access Point"), [o[0] + 8.0, o[1] + 6.0], TEXT, false);
    d.text(&tr(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 166.0 - 93.0], TEXT, false);
    let packed = i32::from(data.first().copied().unwrap_or(0) as u16);
    let range = i32::from(data.get(1).copied().unwrap_or(16) as u16);
    let text = if packed & 1 != 0 {
        tr(host, "gui.ae2.WirelessRange", "Range: %s m").replace("%s", &range.to_string())
    } else {
        tr(host, "gui.ae2.Unlinked", "Offline")
    };
    let w = d.text_width(&text);
    d.text(&text, [o[0] + 88.0 - w / 2.0, o[1] + 20.0], if packed & 1 != 0 { TEXT } else { 0xFFAA_0000 }, false);
    let c = config();
    let drain = wap_drain(c.wireless_base_cost, c.wireless_cost_multiplier, c.wireless_high_wireless_count, f64::from(packed >> 1));
    let text = tr(host, "gui.ae2.PowerUsageRate", "Energy Usage: %s").replace("%s", &format!("{:.1} AE/t", drain));
    let w = d.text_width(&text);
    d.text(&text, [o[0] + 88.0 - w / 2.0, o[1] + 32.0], TEXT, false);
    true
}

pub(crate) fn screen_tooltip(host: &dyn ClientHost, block: &str, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    if block != WAP {
        return false;
    }
    let inside = |x: f32, y: f32| at[0] >= x && at[0] < x + 16.0 && at[1] >= y && at[1] < y + 16.0;
    if inside(80.0, 47.0) {
        lines.push(tr(host, "gui.tooltips.ae2.PlaceWirelessBooster", "Increase range with Wireless Boosters"));
        return true;
    }
    if inside(193.0, 10.0) || inside(193.0, 68.0) {
        lines.push(tr(host, "gui.tooltips.ae2.LinkWirelessTerminal", "Link Wireless Terminals here"));
        return true;
    }
    false
}

// ---- What the item carries

fn set_link(stack: &mut ItemStack, dim: &str, pos: Pos) {
    edit_custom_data(stack, |d| {
        d.insert(java(LINK), Tag::IntArray(pos.to_vec()));
        d.insert(java(LINK_DIM), Tag::String(java(dim)));
    });
}

/// The access point a wireless terminal is linked to: its level and position.
pub(crate) fn link_of(stack: &ItemStack) -> Option<(String, Pos)> {
    let d = custom_data(stack)?;
    let pos = match d.get(&java(LINK)) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => return None,
    };
    let dim = match d.get(&java(LINK_DIM)) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => "minecraft:overworld".to_owned(),
    };
    Some((dim, pos))
}

/// The wireless crafting terminal's grid, as saved on it.
pub(crate) fn grid_of(host: &dyn Host, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let mut out = vec![None; 9];
    if let Some(Tag::List(cells)) = custom_data(stack).and_then(|d| d.get(&java(GRID))) {
        for (i, c) in cells.iter().enumerate().take(9) {
            if let Tag::Compound(c) = c
                && !c.is_empty()
            {
                out[i] = ItemStack::from_nbt(host, c);
            }
        }
    }
    out
}

/// The grid as saved on the item (none for an empty grid): made before the item is edited, as the edit holds the host.
pub(crate) fn grid_tag(host: &dyn Host, grid: &[Option<ItemStack>]) -> Option<Tag> {
    if grid.iter().all(Option::is_none) {
        return None;
    }
    Some(Tag::List((0..9).map(|i| Tag::Compound(grid.get(i).cloned().flatten().and_then(|s| s.to_nbt(host)).unwrap_or_default())).collect()))
}

pub(crate) fn set_grid(stack: &mut ItemStack, tag: Option<Tag>) {
    edit_custom_data(stack, |d| match tag {
        Some(t) => {
            d.insert(java(GRID), t);
        }
        None => {
            d.remove(&java(GRID));
        }
    });
}

/// The item's upgrade cards (`ae2:upgrades`, as the cell workbench writes a cell's).
pub(crate) fn set_cards(stack: &mut ItemStack, cards: &[String]) {
    edit_custom_data(stack, |d| {
        if cards.is_empty() {
            d.remove(&java("ae2:upgrades"));
        } else {
            d.insert(java("ae2:upgrades"), Tag::List(cards.iter().map(|c| Tag::String(java(c))).collect()));
        }
    });
}

// ---- Sessions (server): the ItemMenuHost of each player's open item menu

#[derive(Clone, Debug)]
pub(crate) struct Session {
    pub(crate) kind: Kind,
    /// The item's slot (`ItemPlace::PlayerSlot`'s numbers: 0..36, the off hand -106): ItemMenuHost.getSlot.
    pub(crate) slot: i32,
    item: &'static str,
    dim: &'static str,
    /// The access point it reaches its grid through now (wireless kinds).
    pub(crate) wap: Option<Pos>,
    distance: f64,
    ticks: u64,
    /// The menu's window, once known (a menu opened inside a transaction installs later).
    window: Option<i32>,
    /// The menu's slots were filled from the item (no click is taken before).
    seeded: bool,
    /// Why the server closes it (AE2's message), said as the menu is removed.
    why: Option<&'static str>,
}

#[derive(Default)]
struct Server {
    sessions: HashMap<u128, Session>,
    /// JEI's "+" on a wireless crafting terminal, for the player's tick: (player, recipe, Ctrl).
    transfers: Vec<(u128, String, bool)>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);

fn with_server<R>(f: impl FnOnce(&mut Server) -> R) -> R {
    let mut g = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Server::default))
}

pub(crate) fn forget_all() {
    *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = None;
    crate::portable::forget_all();
}

fn session(player: u128) -> Option<Session> {
    with_server(|s| s.sessions.get(&player).cloned())
}

fn update(player: u128, f: impl FnOnce(&mut Session)) {
    with_server(|sv| {
        if let Some(s) = sv.sessions.get_mut(&player) {
            f(s);
        }
    });
}

/// Whether the player has a wireless terminal open that passed its checks (storage's viewer record stands on it).
pub(crate) fn session_ok(player: u128) -> bool {
    with_server(|s| s.sessions.get(&player).is_some_and(|x| x.kind.wireless()))
}

/// ItemMenuHost.ensureItemStillInSlot: the session's item, if its slot still holds that item.
pub(crate) fn held(host: &mut dyn ServerHost, player: u128, s: &Session) -> Option<ItemStack> {
    let st = ItemPlace::PlayerSlot { player, slot: s.slot }.stack_owned(host)?;
    (sid(&st) == s.item).then_some(st)
}

/// Changes the session's item in its slot (count and item kept): false, and nothing changed, when it isn't there.
pub(crate) fn edit_held(host: &mut dyn ServerHost, player: u128, s: &Session, f: impl FnOnce(&mut ItemStack)) -> bool {
    if held(host, player, s).is_none() {
        return false;
    }
    let place = ItemPlace::PlayerSlot { player, slot: s.slot };
    host.transaction(|host, tx| crate::cells::edit_stack(&place, host, tx, f)).is_ok()
}

fn creative(host: &dyn Host, player: u128) -> bool {
    host.player(player).and_then(|p| p.is_creative(host)).unwrap_or(false)
}

fn say(host: &mut dyn ServerHost, player: u128, key: &str) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::translate(key, Vec::new()));
    }
}

/// The access point the player reaches the terminal's network through: WirelessTerminalItem's checks (the link and its
/// network), then the range (the nearest working access point of that grid in reach). The message key on a failure.
fn reach(host: &mut dyn ServerHost, player: u128, stack: &ItemStack) -> Result<(Pos, f64), &'static str> {
    let (dim, link) = link_of(stack).ok_or("chat.ae2.DeviceNotLinked")?;
    let here_dim = host.dimension();
    let level = here(&*host).ok_or("chat.ae2.LinkedNetworkNotFound")?;
    if dim != here_dim {
        // Another level: its network is out of reach.
        return Err("chat.ae2.OutOfRange");
    }
    if crate::net::block_id(&*host, level, link) != WAP {
        return Err("chat.ae2.LinkedNetworkNotFound");
    }
    let devices = crate::net::grid_devices(here_dim, link, false).ok_or("chat.ae2.LinkedNetworkNotFound")?;
    let waps: Vec<(Pos, f64, bool)> = devices
        .into_iter()
        .filter(|(_, b)| b == WAP)
        .map(|(p, _)| {
            let n = boosters(crate::bus::item_slot(&*host, level, p, 0).as_ref());
            (p, range_for(n), crate::net::device_state(here_dim, p).2)
        })
        .collect();
    let at = host.player(player).and_then(|p| p.entity().position(&*host)).ok_or("chat.ae2.OutOfRange")?;
    best_wap(at, &waps).ok_or("chat.ae2.OutOfRange")
}

/// The menu type's key, by its id.
fn menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|n| n.as_str() == id))
}

/// The player's open menu, if it is the session's (its type, and its window once known).
fn open_menu(host: &dyn Host, player: u128, s: &Session) -> Option<MenuRef> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(s.kind.screen()) {
        return None;
    }
    let id = menu.container_id(host)?;
    s.window.is_none_or(|w| w == id).then_some(menu)
}

/// The menu's slots `from..` set to `new` in one transaction (each through the slot's own rules).
fn set_slots(host: &mut dyn ServerHost, menu: MenuRef, from: usize, new: &[Option<ItemStack>]) -> bool {
    let now: Vec<Option<ItemStack>> = (0..new.len()).map(|i| menu.slot(&*host, from + i).flatten()).collect();
    if now == new {
        return true;
    }
    host.transaction(|host, tx| {
        for (i, (a, b)) in now.iter().zip(new).enumerate() {
            if a == b {
                continue;
            }
            let place = ItemPlace::MenuSlot { menu, slot: from + i };
            if let Some(a) = a
                && place.extract(host, tx, &ItemResource::of(a), a.count()).unwrap_or(0) != a.count()
            {
                return Err(());
            }
            if let Some(b) = b
                && place.insert(host, tx, &ItemResource::of(b), b.count()).unwrap_or(0) != b.count()
            {
                return Err(());
            }
        }
        Ok(())
    })
    .is_ok()
}

/// What the item's menu slots hold, from the item: its own inventory, then its cards.
fn slots_of(host: &dyn Host, kind: Kind, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let mut out = match kind {
        Kind::WirelessCrafting => grid_of(host, stack),
        Kind::Toolbox => crate::toolbox::items_of(host, stack),
        _ => Vec::new(),
    };
    // Each card in its own slot, as UpgradeInventory saves them.
    let cards = card_slots(stack);
    out.extend((0..kind.card_slots()).map(|i| cards.get(i).filter(|c| !c.is_empty()).and_then(|c| new_stack(host, c, 1))));
    out
}

/// The menu's slots filled from the item (as Java's menu slots show the item's inventories).
fn seed(host: &mut dyn ServerHost, player: u128) -> bool {
    let Some(s) = session(player) else { return false };
    if s.seeded {
        return true;
    }
    let Some(menu) = open_menu(&*host, player, &s) else { return false };
    let Some(stack) = held(host, player, &s) else { return false };
    let window = menu.container_id(&*host);
    let vals = slots_of(&*host, s.kind, &stack);
    // Marked first: the writes' own change notice (`slots_changed`) writes the same values back.
    update(player, |x| {
        x.seeded = true;
        x.window = window;
    });
    if !set_slots(host, menu, 0, &vals) {
        update(player, |x| x.seeded = false);
        return false;
    }
    true
}

/// Opens the item in `slot` (its use, or a hotkey): AE2's checks, then its menu (MenuOpener.open with the item's
/// locator).
pub(crate) fn open(host: &mut dyn ServerHost, player: u128, slot: i32) -> bool {
    open_as(host, player, slot, MenuReplace::CloseFirst)
}

/// `open`, the old menu replaced as `replace` says (a sub-menu returning: `MenuReplace::InPlace`).
fn open_as(host: &mut dyn ServerHost, player: u128, slot: i32, replace: MenuReplace) -> bool {
    crate::cells::ids(&*host);
    let Some(stack) = ItemPlace::PlayerSlot { player, slot }.stack_owned(host) else { return false };
    let item = sid(&stack);
    let Some(kind) = Kind::of_item(item) else { return false };
    if session(player).is_some() {
        close(host, player, None);
    }
    let creative = creative(&*host, player);
    let dim = host.dimension();
    let mut wap = None;
    let mut dist = 0.0;
    if kind.wireless() {
        // WirelessTerminalItem.checkPreconditions: linked, powered; then the network in range.
        if link_of(&stack).is_none() {
            say(host, player, "chat.ae2.DeviceNotLinked");
            return false;
        }
        if !creative && item_power(&stack) < 0.5 {
            say(host, player, "chat.ae2.DeviceNotPowered");
            return false;
        }
        match reach(host, player, &stack) {
            Ok((p, d)) => {
                wap = Some(p);
                dist = d;
            }
            Err(key) => {
                say(host, player, key);
                return false;
            }
        }
    } else if kind.portable() && !creative && item_power(&stack) < 0.5 {
        say(host, player, "chat.ae2.DeviceNotPowered");
        return false;
    }
    let Some(key) = menu_key(&*host, kind.screen()) else {
        debug(&format!("wireless: no menu type {}", kind.screen()));
        return false;
    };
    let Some(index) = inventory_index(slot) else { return false };
    let selected = host.player(player).and_then(|p| p.selected_slot(&*host)).map(|s| s as i32);
    let mut request = ModMenuOpen::new(key, Text::translate(kind.title_key(), Vec::new()));
    request.replace = replace;
    request.opening_hand = if slot == OFF_HAND_SLOT {
        Some(Hand::Off)
    } else if selected == Some(slot) {
        Some(Hand::Main)
    } else {
        None
    };
    // The locked slot, for the client's own slot rules (it predicts clicks).
    request.extra = (index as u32).to_le_bytes().to_vec();
    // The session first: the slot rules and `menu_still_valid` ask for it as the menu installs.
    let s = Session { kind, slot, item, dim, wap, distance: dist, ticks: 0, window: None, seeded: false, why: None };
    with_server(|sv| sv.sessions.insert(player, s));
    let Some(p) = host.player(player) else { return false };
    let window = match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => menu.container_id(&*host).filter(|w| *w >= 0),
        other => {
            debug(&format!("wireless: {} not opened: {:?}", kind.screen(), other.is_ok()));
            with_server(|sv| sv.sessions.remove(&player));
            return false;
        }
    };
    update(player, |x| x.window = window);
    match kind {
        Kind::Wireless => storage::opened_remote(player, dim, wap.unwrap_or_default(), "ae2:terminal"),
        Kind::WirelessCrafting => storage::opened_remote(player, dim, wap.unwrap_or_default(), "ae2:crafting_terminal"),
        Kind::PortableItem | Kind::PortableFluid => crate::portable::opened(player),
        Kind::Toolbox => {}
    }
    // A staged open fills its slots at the player's next tick.
    if window.is_some() {
        seed(host, player);
    }
    debug(&format!("wireless: {player:x} opened {item} in slot {slot}, window {window:?}"));
    true
}

/// Closes the player's item menu (`stillValid` false), with AE2's message for why, if any; the menu's removal ends
/// the session (`removed`).
pub(crate) fn close(host: &mut dyn ServerHost, player: u128, why: Option<&'static str>) {
    let Some(s) = session(player) else { return };
    update(player, |x| x.why = why);
    // A sub-menu of the terminal is open (its host is this session): it closes, and its removal ends the session.
    if crate::submenu::is_open(player) {
        crate::submenu::close(host, player);
        return;
    }
    if let Some(menu) = open_menu(&*host, player, &s)
        && menu.close_container(host)
        && session(player).is_none()
    {
        return;
    }
    end(host, player);
}

/// The session's end, as its menu is removed (Java's menu `removed`): the wireless crafting terminal's grid into the
/// network when the player asked for that (clearGridOnClose), the viewer records, AE2's message. The menu's slots
/// mirror the item (written after each change), so what they held is already on it.
fn end(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = with_server(|sv| sv.sessions.remove(&player)) else { return };
    if s.kind == Kind::WirelessCrafting
        && s.why.is_none()
        && crate::autocraft::clears_grid(player)
        && let Some(wap) = s.wap
        && let Some(stack) = held(host, player, &s)
    {
        let mut grid = grid_of(&*host, &stack);
        for cell in grid.iter_mut() {
            let Some(st) = cell.take() else { continue };
            let key = key_of(&*host, &st);
            let stored = storage::insert(host, Scope::Grid(wap), None, &key, i64::from(st.count())).clamp(0, i64::from(st.count())) as u32;
            *cell = with_count(&st, st.count() - stored);
        }
        let tag = grid_tag(&*host, &grid);
        let _ = edit_held(host, player, &s, |st| set_grid(st, tag));
    }
    if s.kind.wireless() && storage::is_remote(player) {
        storage::closed(player);
    }
    if s.kind.portable() {
        crate::portable::closed(player);
    }
    if let Some(key) = s.why {
        say(host, player, key);
    }
    debug(&format!("wireless: {player:x} closed ({:?})", s.why));
}

/// MenuPart::menu_removed for an item menu: its session ends, if it was this window's. Not while a sub-menu opens over
/// it: the item stays its host (Java's sub-menus find the item again through their locator).
fn removed(host: &mut dyn ServerHost, player: u128, menu: &str, window: i32) {
    let Some(s) = session(player) else { return };
    if s.kind.screen() != menu || s.window.is_some_and(|w| w != window) {
        return;
    }
    if crate::submenu::keeps_host(player) {
        debug(&format!("wireless: {player:x}'s {menu} kept for its sub-menu"));
        return;
    }
    end(host, player);
}

/// The wireless terminal a sub-menu may open from (ISubMenuHost, WirelessTerminalMenuHost): its slot, item and the hand
/// it is in (`None` off the hands).
pub(crate) fn sub_host(host: &dyn Host, player: u128) -> Option<(i32, &'static str, Option<Hand>)> {
    let s = session(player).filter(|s| s.kind.wireless())?;
    let selected = host.player(player).and_then(|p| p.selected_slot(host)).map(|x| x as i32);
    let hand = if s.slot == OFF_HAND_SLOT {
        Some(Hand::Off)
    } else if selected == Some(s.slot) {
        Some(Hand::Main)
    } else {
        None
    };
    Some((s.slot, s.item, hand))
}

/// A sub-menu of a wireless terminal closed (not back to the terminal): the session ends with AE2's message, if any.
/// The crafting grid stays: Java clears it only from the terminal's own screen (CraftingTermScreen.onClose).
pub(crate) fn sub_ended(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = with_server(|sv| sv.sessions.remove(&player)) else {
        storage::closed(player);
        return;
    };
    if storage::is_remote(player) {
        storage::closed(player);
    }
    if let Some(key) = s.why {
        say(host, player, key);
    }
    debug(&format!("wireless: {player:x}'s sub-menu closed ({:?})", s.why));
}

/// WirelessTerminalMenuHost's return to its main menu (the item's locator): the terminal in `slot` opens again in place
/// of the sub-menu, with every check of a first open. The old session goes without its close (the grid is not
/// cleared: no screen closed).
pub(crate) fn reopen(host: &mut dyn ServerHost, player: u128, slot: i32) -> bool {
    if with_server(|sv| sv.sessions.remove(&player)).is_some() && storage::is_remote(player) {
        storage::closed(player);
    }
    open_as(host, player, slot, MenuReplace::InPlace)
}

pub(crate) fn logged_out(player: u128) {
    drop(take_inbox(player));
    with_server(|sv| {
        sv.sessions.remove(&player);
        sv.transfers.retain(|t| t.0 != player);
    });
    crate::portable::closed(player);
}

/// The session and its item, after every check of the kind (the item in its slot; a wireless terminal's power, link
/// and range, the range each operation and every fifth tick when not `full`): a failed check closes the menu.
pub(crate) fn checked(host: &mut dyn ServerHost, player: u128) -> Option<(Session, ItemStack)> {
    checked_as(host, player, true)
}

fn checked_as(host: &mut dyn ServerHost, player: u128, full: bool) -> Option<(Session, ItemStack)> {
    let mut s = session(player)?;
    let Some(stack) = held(host, player, &s) else {
        close(host, player, None);
        return None;
    };
    if host.dimension() != s.dim && !s.kind.wireless() {
        close(host, player, None);
        return None;
    }
    let creative = creative(&*host, player);
    if (s.kind.wireless() || s.kind.portable()) && !creative && item_power(&stack) <= 0.0 {
        close(host, player, Some("chat.ae2.DeviceNotPowered"));
        return None;
    }
    if s.kind.wireless() {
        if !storage::is_remote(player) || (host.dimension() != s.dim && !full) {
            close(host, player, if storage::is_remote(player) { Some("chat.ae2.OutOfRange") } else { None });
            return None;
        }
        if !full {
            return Some((s, stack));
        }
        match reach(host, player, &stack) {
            Ok((wap, d)) => {
                if s.wap != Some(wap) {
                    storage::set_remote_pos(player, wap);
                }
                s.wap = Some(wap);
                s.distance = d;
                update(player, |x| {
                    x.wap = Some(wap);
                    x.distance = d;
                });
            }
            Err(key) => {
                close(host, player, Some(key));
                return None;
            }
        }
    }
    Some((s, stack))
}

/// The player's tick (the menu's broadcastChanges: ItemMenuHost.onBroadcastChanges): the item checked, the menu's
/// slots filled once it is installed, the drain taken every ten ticks, JEI's "+" moves, a portable cell's list.
pub(crate) fn player_tick(host: &mut dyn ServerHost, player: u128) {
    for msg in take_inbox(player) {
        handle_client(host, player, &msg);
    }
    let Some(ticks) = with_server(|sv| {
        let x = sv.sessions.get_mut(&player)?;
        x.ticks += 1;
        Some(x.ticks)
    }) else {
        return;
    };
    // A staged open: its slots once it is installed (none after two seconds: the open was refused).
    if session(player).is_some_and(|s| !s.seeded) && !seed(host, player) {
        if ticks > 40 {
            close(host, player, None);
        }
        return;
    }
    let Some((s, stack)) = checked_as(host, player, ticks % 5 == 1) else { return };
    if ticks % 10 == 0 && !creative(&*host, player) {
        let c = config();
        let cost = match s.kind {
            Kind::Wireless | Kind::WirelessCrafting => drain_ten_ticks(s.distance, c.wireless_terminal_drain_multiplier, c.power_usage_multiplier),
            // PortableCellItem.getIdleDrain: half an AE a tick.
            Kind::PortableItem | Kind::PortableFluid => 5.0 * c.power_usage_multiplier,
            Kind::Toolbox => 0.0,
        };
        if cost > 0.0 {
            let mut ok = true;
            let edited = edit_held(host, player, &s, |st| ok = crate::powered::use_power(st, cost));
            if !edited || !ok {
                close(host, player, Some("chat.ae2.DeviceNotPowered"));
                return;
            }
        }
    }
    let moves: Vec<(String, bool)> = with_server(|sv| {
        let mut mine = Vec::new();
        sv.transfers.retain(|(p, r, c)| {
            if *p == player {
                mine.push((r.clone(), *c));
                false
            } else {
                true
            }
        });
        mine
    });
    for (recipe, ctrl) in moves {
        crate::wct_transfer::fill(host, player, ctrl, &recipe);
    }
    if s.kind.portable()
        && let Some(stack) = held(host, player, &s).or(Some(stack))
    {
        crate::portable::stream(host, player, &stack);
    }
}

// ---- The item's slots (server)

/// The wireless crafting terminal's grid now (the open menu's first nine slots).
pub(crate) fn grid_now(host: &mut dyn ServerHost, player: u128) -> Option<Vec<Option<ItemStack>>> {
    let s = session(player).filter(|s| s.kind == Kind::WirelessCrafting && s.seeded)?;
    let menu = open_menu(&*host, player, &s)?;
    Some((0..9).map(|i| menu.slot(&*host, i).flatten()).collect())
}

/// The wireless crafting terminal's grid set (its menu slots; the item follows through `slots_changed`).
pub(crate) fn set_grid_now(host: &mut dyn ServerHost, player: u128, grid: &[Option<ItemStack>]) -> bool {
    let Some(s) = session(player).filter(|s| s.kind == Kind::WirelessCrafting && s.seeded) else { return false };
    let Some(menu) = open_menu(&*host, player, &s) else { return false };
    set_slots(host, menu, 0, &grid[..grid.len().min(9)])
}

/// MenuPart::menu_slot_changed: the menu's slots written onto the item (Java's item inventories save to the stack on
/// each change): the cards (an Energy Card taken out takes the charge above the new capacity with it), the crafting
/// grid, the toolbox.
fn slots_changed(host: &mut dyn ServerHost, player: u128, menu: &str, read: &dyn Fn(usize) -> Option<ItemStack>) {
    let Some(s) = session(player).filter(|s| s.kind.screen() == menu && s.seeded) else { return };
    let Some(stack) = held(host, player, &s) else { return };
    let kind = s.kind;
    let own: Vec<Option<ItemStack>> = (0..kind.own_slots()).map(read).collect();
    let cards = cards_to_save(&(kind.own_slots()..kind.slots()).map(|i| read(i).map(|c| sid(&c).to_owned())).collect::<Vec<_>>());
    let tag = match kind {
        Kind::WirelessCrafting => (grid_of(&*host, &stack) != own).then(|| grid_tag(&*host, &own)),
        Kind::Toolbox => (crate::toolbox::items_of(&*host, &stack) != own).then(|| crate::toolbox::toolbox_tag(&*host, &own)),
        _ => None,
    };
    let new_cards = kind.card_slots() > 0 && card_slots(&stack) != cards;
    if tag.is_none() && !new_cards {
        return;
    }
    let ok = edit_held(host, player, &s, |st| {
        if let Some(tag) = tag {
            if kind == Kind::Toolbox {
                crate::toolbox::set_toolbox(st, tag);
            } else {
                set_grid(st, tag);
            }
        }
        if new_cards {
            set_cards(st, &cards);
            if let Some(most) = crate::powered::capacity(st) {
                let p = item_power(st);
                if p > most {
                    set_item_power(st, most);
                }
            }
        }
    });
    if !ok {
        debug(&format!("wireless: {player:x}'s {} not written", s.item));
    }
}

/// MenuPart::menu_slot_rules for an item menu: the item's own slot locked (DisabledSlot), the cards by Upgrades' rules
/// (one a slot), the toolbox's cards only, the crafting grid anything.
fn item_slot_rules(event: &mut MenuSlotRulesEvent<'_>) {
    let Some(kind) = Kind::from_screen(event.menu) else { return };
    match event.container {
        MenuContainer::Player => {
            if locked_slot(event.context.player, event.menu) == Some(event.slot) {
                event.may_place = false;
                event.may_pickup = false;
            }
        }
        MenuContainer::Main => {
            let slot = event.slot;
            if slot < kind.own_slots() {
                if kind == Kind::Toolbox && !crate::toolbox::is_card(sid(event.stack)) {
                    event.may_place = false;
                }
                return;
            }
            if slot >= kind.slots() {
                event.may_place = false;
                event.may_pickup = false;
                return;
            }
            let others: Vec<String> = (kind.own_slots()..kind.slots())
                .filter(|j| *j != slot)
                .filter_map(|j| event.context.slot(MenuContainer::Main, j))
                .map(|c| sid(&c).to_owned())
                .collect();
            if !card_fits(kind, sid(event.stack), &others) {
                event.may_place = false;
            }
            event.max_stack = event.max_stack.min(1);
        }
        _ => {}
    }
}

/// The locked inventory slot of `player`'s item menu `menu`: the server's session, else what the client was told as
/// it opened.
fn locked_slot(player: Option<u128>, menu: &str) -> Option<usize> {
    if let Some(s) = player.and_then(session).filter(|s| s.kind.screen() == menu) {
        return inventory_index(s.slot);
    }
    CLIENT_LOCK.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(m, _)| m == menu).map(|(_, i)| *i)
}

/// MenuPart::menu_clicked for an item menu: nothing before its slots are filled or with the item gone; no hotbar
/// swap while the off hand holds it (AEBaseMenu.clicked); a shift-click in the inventory goes into the terminal's
/// storage first (MEStorageMenu.transferStackToMenu), then into a card slot that takes it.
fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent<'_>) -> Flow {
    let player = event.uuid;
    let Some(s) = session(player).filter(|s| s.kind.screen() == event.menu) else { return Flow::Continue };
    if !s.seeded {
        return Flow::Cancel;
    }
    if held(host, player, &s).is_none() {
        close(host, player, None);
        return Flow::Cancel;
    }
    if event.mode == SWAP && s.slot == OFF_HAND_SLOT {
        return Flow::Cancel;
    }
    if event.mode != QUICK_MOVE || event.slot < 0 || s.kind == Kind::Toolbox {
        return Flow::Continue;
    }
    let Some(menu) = open_menu(&*host, player, &s) else { return Flow::Continue };
    let Some(MenuSlotBacking::Player(index)) = menu.slot_backing(&*host, event.slot as usize) else { return Flow::Continue };
    if index >= 36 || inventory_index(s.slot) == Some(index) {
        return Flow::Cancel;
    }
    quick_move_in(host, player, s.kind, menu, index as i32);
    Flow::Cancel
}

/// AEBaseMenu.quickMoveStack from the player's side: into the network (a wireless terminal, through its access
/// point) or the cell (a portable cell), the rest into a card slot that takes it; what is left stays.
fn quick_move_in(host: &mut dyn ServerHost, player: u128, kind: Kind, menu: MenuRef, slot: i32) {
    let Some((s, stack)) = checked(host, player).filter(|(x, _)| x.kind == kind) else { return };
    let Some(p) = host.player(player) else { return };
    let Some(st) = (ItemPlace::PlayerSlot { player, slot }).stack_owned(host) else { return };
    if p.set_inventory_slot(host, slot as u32, None).is_err() {
        return;
    }
    let stored = match s.kind {
        Kind::Wireless | Kind::WirelessCrafting => match s.wap {
            Some(wap) => {
                let key = key_of(&*host, &st);
                storage::insert(host, Scope::Grid(wap), None, &key, i64::from(st.count())).clamp(0, i64::from(st.count())) as u32
            }
            None => 0,
        },
        Kind::PortableItem | Kind::PortableFluid => crate::portable::store(host, player, &s, &stack, &st),
        Kind::Toolbox => 0,
    }
    .min(st.count());
    let mut left = with_count(&st, st.count() - stored);
    if let Some(l) = left.clone()
        && s.kind.card_limit(sid(&l)) > 0
        && let Some(i) = (s.kind.own_slots()..s.kind.slots()).find(|i| menu.slot(&*host, *i).flatten().is_none())
        && set_slots(host, menu, i, &[with_count(&l, 1)])
    {
        left = with_count(&l, l.count() - 1);
    }
    if let Some(l) = left
        && p.set_inventory_slot(host, slot as u32, Some(l.clone())).is_err()
    {
        give_back(host, player, l);
    }
}

/// MenuPart::menu_button for an item menu: a terminal's grid and crafting buttons (`storage::menu_button`, on the
/// grid the access point reaches, the crafting grid from the menu's slots), a portable cell's grid (`portable`).
fn menu_button(host: &mut dyn ServerHost, player: u128, menu: &str, id: i32, carried: &mut Option<ItemStack>) {
    let Some((s, stack)) = checked(host, player) else { return };
    if s.kind.screen() != menu || !s.seeded {
        return;
    }
    match s.kind {
        Kind::Wireless | Kind::WirelessCrafting => {
            let Some(wap) = s.wap else { return };
            let grid = if s.kind == Kind::WirelessCrafting { grid_now(host, player).unwrap_or_else(|| vec![None; 9]) } else { vec![None; 9] };
            let mut fields = Fields { items: vec![None; 11], ..Fields::default() };
            for (i, g) in grid.iter().enumerate() {
                fields.items[1 + i] = g.clone();
            }
            storage::menu_button(host, player, wap, id, &mut fields, carried);
            if s.kind == Kind::WirelessCrafting {
                let now: Vec<Option<ItemStack>> = fields.items[1..10].to_vec();
                if now != grid && !set_grid_now(host, player, &now) {
                    debug(&format!("wireless: {player:x}'s crafting grid not written"));
                }
            }
        }
        Kind::PortableItem | Kind::PortableFluid => {
            if storage::rate_ok(player) {
                crate::portable::button(host, player, &s, stack, id, carried);
            }
        }
        Kind::Toolbox => {}
    }
}

/// The wireless crafting terminal's result now, for storage's stream (none when the grid makes nothing).
pub(crate) fn grid_result(host: &mut dyn ServerHost, player: u128) -> Option<ItemStack> {
    let cells = grid_now(host, player)?;
    if cells.iter().all(Option::is_none) {
        return None;
    }
    let level = here(&*host)?;
    let crafting = Identifier::parse("minecraft:crafting").ok()?;
    level.recipe_for(&*host, &crafting, &RecipeInput::Crafting { width: 3, height: 3, slots: cells }).ok().flatten().map(|m| m.output)
}

// ---- The inventory (server)

/// PICKUP between the cursor and a slot holding up to `limit` (AbstractContainerMenu.doClick): an empty cursor takes all
/// (or half, `right`); a full one puts all (or one) in, tops up the same item, or swaps with another. What the cursor
/// and the slot hold after. (The toolbelt beside a machine's menu.)
pub(crate) fn pickup(host: &dyn Host, cursor: Option<ItemStack>, slot: Option<ItemStack>, right: bool, limit: u32, may_place: bool) -> (Option<ItemStack>, Option<ItemStack>) {
    match (cursor, slot) {
        (None, None) => (None, None),
        (None, Some(s)) => {
            let take = if right { s.count().div_ceil(2) } else { s.count() };
            (with_count(&s, take), with_count(&s, s.count() - take))
        }
        (Some(c), None) => {
            if !may_place {
                return (Some(c), None);
            }
            let most = limit.min(max_stack(host, &c));
            let put = if right { 1 } else { c.count() }.min(most);
            (with_count(&c, c.count() - put), with_count(&c, put))
        }
        (Some(c), Some(s)) => {
            if c.is_stackable_with(&s) {
                if !may_place {
                    // A slot that takes nothing: the cursor takes from it, as far as it holds.
                    let room = max_stack(host, &c).saturating_sub(c.count());
                    let take = s.count().min(room);
                    return (with_count(&c, c.count() + take), with_count(&s, s.count() - take));
                }
                let most = limit.min(max_stack(host, &s));
                let room = most.saturating_sub(s.count());
                let put = if right { 1 } else { c.count() }.min(room);
                (with_count(&c, c.count() - put), with_count(&s, s.count() + put))
            } else if may_place && c.count() <= limit.min(max_stack(host, &c)) {
                (Some(s), Some(c))
            } else {
                (Some(c), Some(s))
            }
        }
    }
}

/// A stack into the player's inventory (Inventory.add), what doesn't fit at their feet.
pub(crate) fn give_back(host: &mut dyn ServerHost, player: u128, st: ItemStack) {
    let Some(p) = host.player(player) else { return };
    if p.give_stack(host, st.clone()).is_err() {
        let _ = p.drop_stack(host, st, false);
    }
}

// ---- Messages from the client (server): the hotkeys and the toolbelt

/// The client's messages, kept for the player's next server tick: a payload handler can't reach the player's
/// inventory slots (they read empty there and transactions are refused), so every check and edit runs from
/// `player_tick`.
static INBOX: std::sync::Mutex<Vec<(u128, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

/// At most this many waiting messages per player; more are dropped (a flood, not play).
const INBOX_PER_PLAYER: usize = 64;

pub(crate) fn from_client(_host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if data.len() > 128 {
        return;
    }
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    if inbox.iter().filter(|(p, _)| *p == player).count() < INBOX_PER_PLAYER {
        inbox.push((player, data.to_vec()));
    }
}

/// The player's waiting messages, oldest first.
fn take_inbox(player: u128) -> Vec<Vec<u8>> {
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    let mut mine = Vec::new();
    inbox.retain(|(p, d)| {
        if *p == player {
            mine.push(d.clone());
            false
        } else {
            true
        }
    });
    mine
}

fn handle_client(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if data.len() > 128 || !storage::rate_ok(player) {
        return;
    }
    crate::cells::ids(&*host);
    let text = String::from_utf8_lossy(data).to_string();
    let w: Vec<&str> = text.split_whitespace().collect();
    let num = |i: usize| w.get(i).and_then(|v| v.parse::<i64>().ok());
    let flag = |i: usize| w.get(i) == Some(&"1");
    match w.first().copied() {
        Some("key") => hotkey(host, player, w.get(1).copied().unwrap_or("")),
        Some("belt") => {
            if let Some(i) = num(1).filter(|c| (0..9).contains(c)) {
                crate::toolbox::belt_click(host, player, i as usize, flag(2));
            }
        }
        _ => {}
    }
}

/// Hotkeys.checkHotkeys: the first such item the player carries opens (the inventory, then the off hand).
fn hotkey(host: &mut dyn ServerHost, player: u128, name: &str) {
    let fits = |item: &str| match name {
        "wireless" => crate::powered::is_wireless_terminal(item),
        "portable_item" => item.starts_with("ae2:portable_item_cell_"),
        "portable_fluid" => item.starts_with("ae2:portable_fluid_cell_"),
        _ => false,
    };
    let slot = (0..36).chain(std::iter::once(OFF_HAND_SLOT)).find(|&slot| ItemPlace::PlayerSlot { player, slot }.stack_owned(host).is_some_and(|s| fits(sid(&s))));
    if let Some(slot) = slot {
        open(host, player, slot);
    }
}

// ---- Parts

/// The wireless terminals', portable cells' and network tool's use in the air: their menu (the network tool's toolbox;
/// its use on a block is the network status and the wrench).
pub(crate) struct ItemScreen;

#[mod_api::sunrise_part]
impl ItemPart for ItemScreen {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                crate::cells::ids(&*host);
                // Sneaking, an empty portable cell is taken apart (PortableCellItem.disassembleDrive) instead.
                if let Some(result) = crate::cell_tools::use_item(host, event.stack, event.hand, event.player) {
                    return Some(result);
                }
                let slot = match event.hand {
                    Hand::Main => host.player(event.player).and_then(|p| p.selected_slot(&*host)).unwrap_or(0) as i32,
                    Hand::Off => OFF_HAND_SLOT,
                };
                open(host, event.player, slot);
                Some(InteractionResult::Success)
            }
            HostSide::Client(_) => Some(InteractionResult::Success),
        }
    }
}

/// The item menus' Part (the menu side of ItemMenuHost and AEBaseMenu).
pub(crate) struct ItemMenus;

#[mod_api::sunrise_part]
impl MenuPart for ItemMenus {
    /// Every button id reaches `menu_button`, which checks it against the session (and refuses what isn't its).
    fn menu_button_valid(&self, _host: &dyn Host, _event: &mut MenuButtonValidEvent<'_>) -> Flow {
        Flow::Cancel
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        let menu = event.menu.to_owned();
        menu_button(event.subject.host(), player, &menu, id, &mut *event.carried);
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        clicked(host, event)
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        removed(host, event.uuid, event.menu, event.window);
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else { return };
        let context = event.context;
        let read = |i: usize| context.slot(MenuContainer::Main, i);
        slots_changed(host, player, event.menu, &read);
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let _ = crate::cells::ids(host);
        item_slot_rules(event);
    }

    /// ItemMenuHost's checks stand in for the block's reach: the session lives while they pass (`player_tick`).
    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = session(event.player).is_some_and(|s| s.kind.screen() == event.menu);
    }

    /// JEI's "+" on the wireless crafting terminal (WirelessCraftingTermMenu as CraftingTermMenu): moved at the
    /// player's tick (`wct_transfer::fill`), Ctrl as the client last told it (craft what is missing).
    fn menu_transfer(&self, host: &mut dyn ServerHost, event: &mut MenuTransferEvent<'_>) -> Option<RecipeTransferResult> {
        if event.menu != WCT {
            return None;
        }
        if !crate::wct_transfer::valid_recipe_id(event.recipe) || crate::ct_transfer::layout(&*host, event.recipe).is_none() {
            return Some(RecipeTransferResult::NotIntoMenu);
        }
        if event.dry_run {
            return Some(RecipeTransferResult::Moves);
        }
        let player = event.player;
        if !storage::rate_ok(player) {
            return Some(RecipeTransferResult::NotIntoMenu);
        }
        let ctrl = crate::ct_transfer::ctrl_held(player);
        let recipe = event.recipe.to_owned();
        with_server(|sv| {
            sv.transfers.retain(|t| t.0 != player);
            sv.transfers.push((player, recipe, ctrl));
        });
        Some(RecipeTransferResult::Moves)
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let mut items: Vec<String> = vec![WT.to_owned(), WCT.to_owned(), TOOLBOX.to_owned()];
    for size in ["1k", "4k", "16k", "64k", "256k"] {
        items.push(format!("ae2:portable_item_cell_{size}"));
        items.push(format!("ae2:portable_fluid_cell_{size}"));
    }
    for id in &items {
        let k = r.item_key(id);
        r.item_part(k, ItemScreen);
    }
    for kind in [Kind::Wireless, Kind::WirelessCrafting, Kind::PortableItem, Kind::PortableFluid, Kind::Toolbox] {
        r.menu_part(kind.screen(), ItemMenus);
        if let Err(e) = r.register_menu_screen(kind.screen(), std::sync::Arc::new(menu_screen)) {
            debug(&format!("screens: {}: {e}", kind.screen()));
        }
    }
    for (id, label, _) in KEYS {
        r.register_key_mapping(KeyRegistration::new(id, "key.keyboard.unknown").label(label).category("key.ae2.category").context(KeyConflictContext::InGame));
    }
}

// ---- The screens (client)

/// The open item menu's locked slot, as the server said (the client's slot rules predict with it).
static CLIENT_LOCK: Mutex<Option<(String, usize)>> = Mutex::new(None);

/// Messages for the server from a screen hook (the toolbelt's clicks, the hotkeys), sent at the next client tick.
static QUEUED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn client_forget() {
    *CLIENT_LOCK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    QUEUED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn queue(msg: String) {
    let mut q = QUEUED.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 32 {
        q.push(msg);
    }
}

/// Where a card slot is: the upgrade panel beside the window (as the view cells beside a terminal's).
fn card_slot(i: usize) -> [f32; 2] {
    [205.0, 8.0 + 18.0 * i as f32]
}

/// The menu's layout: a terminal's (its rows by the terminal style; a portable cell's three), the crafting grid at
/// crafting_terminal.json's place, the cards beside it; the toolbox's three by three (toolbox.png).
fn layout(kind: Kind) -> MenuScreenLayout {
    let base = |width: f32, height: f32, slots: Vec<[f32; 2]>, inventory_y: f32| MenuScreenLayout {
        width,
        height,
        slots: slots.into_iter().map(|s| Some(slot_at(s))).collect(),
        inventory_y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    if kind == Kind::Toolbox {
        return base(176.0, 166.0, (0..9).map(|i| [62.0 + (i % 3) as f32 * 18.0, 17.0 + (i / 3) as f32 * 18.0]).collect(), 84.0);
    }
    let fixed = if kind.portable() { Some(3) } else { None };
    let rows = crate::screens::item_rows(crate::screens::gui(), kind.bottom(), fixed);
    let h = 17.0 + 18.0 * rows as f32 + kind.bottom();
    let mut slots: Vec<[f32; 2]> = Vec::new();
    if kind == Kind::WirelessCrafting {
        slots.extend((0..9).map(|i| [37.0 + (i % 3) as f32 * 18.0, h - 154.0 + (i / 3) as f32 * 18.0]));
    }
    slots.extend((0..kind.card_slots()).map(card_slot));
    base(195.0, h, slots, h - 82.0)
}

/// The screen factory of the item menus: the block terminal's drawing, clicks and tooltips over the menu's slots.
fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let kind = Kind::from_screen(open.menu)?;
    if let Ok(b) = <[u8; 4]>::try_from(open.extra) {
        *CLIENT_LOCK.lock().unwrap_or_else(|e| e.into_inner()) = Some((open.menu.to_owned(), u32::from_le_bytes(b) as usize));
    }
    let locked = CLIENT_LOCK.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(m, _)| m == open.menu).map(|(_, i)| *i);
    let layout = layout(kind);
    let inv_y = layout.inventory_y;
    Some(
        MenuScreen::new(layout)
            .with_draw(move |host, frame, d| draw(host, kind, d, frame.origin, inv_y, locked))
            .with_click(move |host, frame, right| if kind == Kind::Toolbox { None } else { crate::screens::screen_click(host, kind.screen(), frame.at, right) })
            .with_tooltip(move |host, frame, _slot, lines| {
                if !lines.is_empty() || kind == Kind::Toolbox {
                    return;
                }
                let mut own: Vec<String> = Vec::new();
                if (0..kind.card_slots()).any(|i| {
                    let p = card_slot(i);
                    frame.at[0] >= p[0] && frame.at[0] < p[0] + 16.0 && frame.at[1] >= p[1] && frame.at[1] < p[1] + 16.0
                }) {
                    own.push(tr(host, "gui.ae2.CompatibleUpgrades", "Compatible Upgrades:"));
                } else if !crate::craft_screens::covered() && !crate::term_ui::settings_open() {
                    crate::screens::screen_tooltip(host, kind.screen(), frame.at, &mut own);
                }
                lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
            }),
    )
}

/// The window: the terminal (or the toolbox), the upgrade panel, the locked slot dimmed.
fn draw(host: &dyn ClientHost, kind: Kind, d: &mut dyn DrawContext, o: [f32; 2], inv_y: f32, locked: Option<usize>) {
    if kind == Kind::Toolbox {
        crate::toolbox::draw(host, d, o);
    } else {
        crate::screens::screen_draw(host, kind.screen(), d, o);
        if kind.card_slots() > 0 {
            side_panel(d, o, 195.0, kind.card_slots());
        }
    }
    // The item's own slot takes no click (a DisabledSlot).
    if let Some(i) = locked.filter(|i| *i < 36) {
        let p = if i < 9 { [8.0 + 18.0 * i as f32, inv_y + 58.0] } else { [8.0 + 18.0 * ((i - 9) % 9) as f32, inv_y + 18.0 * ((i - 9) / 9) as f32] };
        d.fill([o[0] + p[0], o[1] + p[1], 16.0, 16.0], 0x80_202020);
    }
}

/// jeix: the terminal entry under the pointer on an item menu's terminal, for JEI's R and U (its slots are JEI's own):
/// its id and, for a facade, its components as JEI's facade stacks write them.
pub(crate) fn hovered_stack(_host: &dyn ClientHost, v: &ScreenView<'_>) -> Option<(String, String)> {
    if !v.menu.is_some_and(is_item_term) {
        return None;
    }
    let at = [v.mouse[0] - v.rect[0], v.mouse[1] - v.rect[1]];
    let (_, key, _) = crate::screens::entry_index_at(at)?;
    (key.key_type() == crate::core::KeyType::Items).then(|| (key.id().to_owned(), String::new()))
}

/// A middle press on a portable cell's grid asks nothing of the network (it has none): taken before the crafting
/// dialogs see it.
pub(crate) fn portable_middle(screen: &ScreenView<'_>, button: i32) -> bool {
    button == 2 && screen.menu.is_some_and(is_portable)
}

/// The client's tick: the hotkeys (with no screen open) and the queued messages.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    for (id, _, name) in KEYS {
        let clicked = host.mod_key_mapping("ae2", id).is_ok_and(|m| m.consume_click(host).unwrap_or(false));
        if clicked {
            queue(format!("key {name}"));
        }
    }
    let queued = std::mem::take(&mut *QUEUED.lock().unwrap_or_else(|e| e.into_inner()));
    for msg in queued {
        let _ = send_to_server(host, NET_WIRELESS, msg.as_bytes());
    }
}

/// The server's messages on the wireless channel (none since the item screens became menus).
pub(crate) fn from_server(_host: &mut dyn ClientHost, channel: &str, _data: &[u8]) -> bool {
    channel == NET_WIRELESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_follows_boosters() {
        assert_eq!(max_range(16.0, 1.0, 1.5, 0.0), 16.0);
        assert_eq!(max_range(16.0, 1.0, 1.5, 4.0), 24.0);
        assert!((max_range(16.0, 1.0, 1.5, 64.0) - 528.0).abs() < 1e-9);
    }

    #[test]
    fn access_point_drain_grows_with_boosters() {
        assert_eq!(wap_drain(8.0, 1.0, 64.0, 0.0), 8.0);
        assert!((wap_drain(8.0, 1.0, 64.0, 1.0) - (8.0 + 1f64.powf(1.0 + 1.0 / 64.0))).abs() < 1e-9);
        assert!(wap_drain(8.0, 1.0, 64.0, 32.0) > wap_drain(8.0, 1.0, 64.0, 16.0));
    }

    #[test]
    fn nearest_working_access_point_in_range() {
        let at = [0.5, 64.5, 0.5];
        // Far and in range, near but off, near and in range, out of range.
        let waps = [([0, 64, 20], 24.0, true), ([0, 64, 2], 16.0, false), ([0, 64, 10], 16.0, true), ([0, 64, 40], 16.0, true)];
        assert_eq!(best_wap(at, &waps).map(|(p, _)| p), Some([0, 64, 10]));
        assert_eq!(best_wap(at, &waps[3..]), None);
        assert_eq!(best_wap(at, &[]), None);
        assert!((distance(at, [0, 64, 10]) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn drain_by_distance() {
        assert_eq!(drain_ten_ticks(0.0, 1.0, 1.0), 0.0);
        assert_eq!(drain_ten_ticks(12.0, 1.0, 1.0), 120.0);
        assert_eq!(drain_ten_ticks(12.0, 0.5, 2.0), 120.0);
    }

    #[test]
    fn kinds_and_cards() {
        assert_eq!(Kind::of_item("ae2:portable_fluid_cell_4k"), Some(Kind::PortableFluid));
        assert_eq!(Kind::of_item("ae2:wireless_crafting_terminal"), Some(Kind::WirelessCrafting));
        assert_eq!(Kind::of_item("ae2:terminal"), None);
        assert_eq!(Kind::Wireless.card_limit("ae2:energy_card"), 2);
        assert_eq!(Kind::PortableFluid.card_limit("ae2:fuzzy_card"), 0);
        assert_eq!(Kind::PortableItem.card_slots(), 4);
        assert!(is_item_term(WCT) && is_portable(PORTABLE_FLUID) && !is_item_term(TOOLBOX));
        assert!(is_item_menu(Some(TOOLBOX)) && !is_item_menu(Some("ae2:terminal")) && !is_item_menu(None));
    }

    #[test]
    fn menu_slots_by_kind() {
        // The menu types' `owned_slots` (data/ae2/sunrise/menu/*.json) have these counts.
        assert_eq!(Kind::Wireless.slots(), 2);
        assert_eq!(Kind::WirelessCrafting.slots(), 11);
        assert_eq!(Kind::WirelessCrafting.own_slots(), 9);
        assert_eq!(Kind::PortableItem.slots(), 4);
        assert_eq!(Kind::PortableFluid.slots(), 3);
        assert_eq!(Kind::Toolbox.slots(), 9);
        for kind in [Kind::Wireless, Kind::WirelessCrafting, Kind::PortableItem, Kind::PortableFluid, Kind::Toolbox] {
            assert_eq!(Kind::from_screen(kind.screen()), Some(kind));
        }
    }

    #[test]
    fn upgrade_rules() {
        let e = "ae2:energy_card".to_owned();
        assert!(card_fits(Kind::Wireless, "ae2:energy_card", &[]));
        assert!(card_fits(Kind::Wireless, "ae2:energy_card", std::slice::from_ref(&e)));
        assert!(!card_fits(Kind::Wireless, "ae2:energy_card", &[e.clone(), e.clone()]));
        assert!(!card_fits(Kind::Wireless, "ae2:fuzzy_card", &[]));
        assert!(card_fits(Kind::PortableItem, "ae2:fuzzy_card", std::slice::from_ref(&e)));
        assert!(!card_fits(Kind::PortableItem, "ae2:fuzzy_card", &["ae2:fuzzy_card".to_owned()]));
    }

    #[test]
    fn locked_slots() {
        assert_eq!(inventory_index(0), Some(0));
        assert_eq!(inventory_index(35), Some(35));
        assert_eq!(inventory_index(OFF_HAND_SLOT), Some(OFF_HAND_INDEX));
        assert_eq!(inventory_index(36), None);
        assert_eq!(inventory_index(-1), None);
    }
}
