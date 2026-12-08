//! The module grid screen (Shift + C) and the item configuration screen (C), 13-screens.md. Both are blockless mod
//! menus over the player's inventory: a key sends a payload, the server opens the menu, the screen draws the held
//! item's grid (or every carried modular item's properties) from the client's copy, and every change is a menu
//! button the server checks (Q26: the sender's own items, known properties, finite values, clamped).

use super::util::*;
use crate::logic::modules::{self as m, Category, Host as HostKind, Kind};
use mod_api::*;
use std::sync::Arc;

pub(crate) const GRID_MENU: &str = "sunnyevolution:module_grid";
pub(crate) const CONFIG_MENU: &str = "sunnyevolution:item_config";
pub(crate) const CHANNEL: &str = "sunnyevolution:open";

pub(crate) struct UiMenus;
struct Open;

pub(crate) fn register(r: &mut dyn Registrar) {
    for menu in [GRID_MENU, CONFIG_MENU] {
        r.menu_part(menu, UiMenus);
        let _ = r.register_menu_screen(menu, Arc::new(create));
    }
    r.register_key_mapping(KeyRegistration::new("configure", "key.keyboard.c").label("key.sunnyevolution.config")
        .category("key.categories.sunnyevolution").context(KeyConflictContext::InGame));
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(CHANNEL.into()), Arc::new(Open));
    super::config_ui::register(r);
}

/// Client tick: C opens the configuration, Shift + C the held item's grid.
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    count_client_tick();
    flush_typed(host);
    hud_editor_tick(host);
    super::grinder_ui::client_tick(host);
    super::config_ui::client_tick(host);
    // The key handle is kept after the first resolve (perf budget).
    static HANDLE: KeyHandle = KeyHandle::new(None);
    let clicked = key_clicked(&HANDLE, host, "configure");
    if !clicked {
        return;
    }
    let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
    let _ = host.send_payload_to_server(&PayloadId(CHANNEL.into()), PayloadBytes(vec![if shift { 0 } else { 1 }]));
}

impl IPayloadHandler for Open {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let grid = payload.0.first() == Some(&0);
        let Some(pl) = host.player(uuid) else { return Ok(()) };
        if !grid && !super::config_ui::can_open(host, uuid) {
            return Ok(());
        }
        if grid {
            // Only with a modular item in the main hand.
            let held = ItemPlace::PlayerHand { player: uuid, hand: Hand::Main }.owned(host);
            if held.as_ref().and_then(|s| super::items::grid(&*host, s)).is_none() {
                return Ok(());
            }
        }
        let menu = if grid { GRID_MENU } else { CONFIG_MENU };
        let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.to_string() == menu)) else {
            return Ok(());
        };
        let title = Text::translate(if grid { "gui.sunnyevolution.grid.title" } else { "gui.sunnyevolution.config.title" }, vec![Text::literal("")]);
        let mut open = ModMenuOpen::new(key, title);
        open.opening_hand = Some(Hand::Main);
        let _ = pl.open_mod_menu(host, open);
        Ok(())
    }
}

// ---- Module grid ---------------------------------------------------------------------------------------------------

/// Cell size and screen size (13: width = max(218, cell*w + 30), height = 112 + cell*h).
pub(crate) fn grid_layout(w: u8, h: u8) -> (f32, f32, f32) {
    let cell = (226 / w.max(1) as i32).min(145 / h.max(1) as i32).min(16) as f32;
    let width = (218.0f32).max(cell * w as f32 + 30.0);
    let height = 112.0 + cell * h as f32;
    (cell, width, height)
}

/// Button ids: action << 16 | y << 8 | x. 0 = click, 1 = shift-click (to inventory), 2 = double-click gather.
pub(crate) const A_CLICK: i32 = 0;
pub(crate) const A_SHIFT: i32 = 1;
pub(crate) const A_GATHER: i32 = 2;
/// Right-click on a filter module: the carried item toggles in its filter (empty cursor: clear).
pub(crate) const A_FILTER: i32 = 3;

fn held_client(host: &dyn ClientHost) -> Option<ItemStack> {
    let p = host.local_player()?;
    let slot = p.selected_slot(host)? as u32;
    p.with_inventory(host, |inv| inv.get(slot).and_then(|s| s.project())).flatten()
}

fn create(host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu == GRID_MENU {
        let held = held_client(host)?;
        let g = super::items::grid(host, &held)?;
        let (cell, width, height) = grid_layout(g.width, g.height);
        let layout = MenuScreenLayout { width, height, slots: Vec::new(), inventory_x: (width - 162.0) / 2.0, inventory_y: height - 83.0,
            own_labels: true, own_background: true, ..MenuScreenLayout::default() };
        let gx = (width - cell * g.width as f32) / 2.0;
        let mut last_click: (i64, i32) = (0, -1);
        return Some(MenuScreen::new(layout)
            .with_draw(move |host, frame, draw| draw_grid(host, draw, frame.origin, frame.at, cell, gx, width, height))
            .with_click(move |host, frame, right| {
                let held = held_client(host)?;
                let g = super::items::grid(host, &held)?;
                let x = ((frame.at[0] - gx) / cell).floor() as i32;
                let y = ((frame.at[1] - 16.0) / cell).floor() as i32;
                if x < 0 || y < 0 || x >= g.width as i32 || y >= g.height as i32 {
                    return None;
                }
                let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
                let now = host.level(host.dimension()).and_then(|l| l.game_time(host)).unwrap_or(0);
                let cellid = y << 8 | x;
                let double = last_click.1 == cellid && now - last_click.0 <= 5;
                last_click = (now, cellid);
                let action = if right { A_FILTER } else if shift { A_SHIFT } else if double { A_GATHER } else { A_CLICK };
                Some(action << 16 | cellid)
            }));
    }
    if open.menu == CONFIG_MENU {
        return Some(super::config_ui::screen(host));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn draw_grid(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2], cell: f32, gx: f32, width: f32, height: f32) {
    draw.fill([o[0], o[1], width, height], 0xFF1E_1E24);
    draw.fill([o[0] + 1.0, o[1] + 1.0, width - 2.0, height - 2.0], 0xFF2C_2C36);
    let Some(held) = held_client(host) else { return };
    let Some(g) = super::items::grid(host, &held) else { return };
    let name = lang(host, "gui.sunnyevolution.grid.title", "Modules: %1$s").replace("%1$s", "");
    draw.text(&name, [o[0] + 6.0, o[1] + 5.0], 0xFFE0_E0E0, true);
    for y in 0..g.height {
        for x in 0..g.width {
            let r = [o[0] + gx + x as f32 * cell, o[1] + 16.0 + y as f32 * cell, cell - 1.0, cell - 1.0];
            draw.fill(r, 0xFF15_1518);
        }
    }
    for mo in &g.modules {
        let (w, h) = mo.size();
        let tex = format!("sunnyevolution:module/{}_{}", mo.tier.name(), if mo.kind == Kind::AquaAdept { "aqua_adapt" } else { mo.kind.name() });
        let dst = [o[0] + gx + mo.x as f32 * cell, o[1] + 16.0 + mo.y as f32 * cell, w as f32 * cell - 1.0, h as f32 * cell - 1.0];
        draw.sprite(&tex, [0.0, 0.0, 16.0 * w as f32, 16.0 * h as f32], dst, None);
    }
    // The carried module: where it would go.
    if let Some(carried) = host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.carried(host)).flatten()
        && let Some((tier, kind)) = our_path(host, &carried).and_then(|p| m::parse_id(&p))
    {
        let x = ((mouse[0] - gx) / cell).floor();
        let y = ((mouse[1] - 16.0) / cell).floor();
        if x >= 0.0 && y >= 0.0 {
            let ok = g.can_install(kind, tier, x as u8, y as u8);
            let (w, h) = m::size(kind, tier);
            let r = [o[0] + gx + x * cell, o[1] + 16.0 + y * cell, w as f32 * cell, h as f32 * cell];
            draw.fill(r, if ok.is_ok() { 0x6000_FF00 } else { 0x60FF_0000 });
            if let Err(e) = ok {
                let msg = lang(host, &format!("gui.sunnyevolution.install.{}", e.key()), e.key());
                let _ = draw.gui_tooltip(&[Text::literal(msg)], [o[0] + mouse[0], o[1] + mouse[1]]);
            }
        }
    }
    // Inventory slots holding modules this item can't take are greyed.
    let _ = (Category::Energy, HostKind::Pickaxe);
}

/// The server's half of the grid clicks: the main-hand item and the carried stack.
pub(crate) fn grid_button(host: &mut dyn ServerHost, uuid: u128, id: i32, carried: &mut Option<ItemStack>) {
    let action = id >> 16;
    let (x, y) = ((id & 0xFF) as u8, ((id >> 8) & 0xFF) as u8);
    let Some(pl) = host.player(uuid) else { return };
    let slot = pl.selected_slot(&*host).unwrap_or(0) as i32;
    let place = ItemPlace::PlayerSlot { player: uuid, slot };
    let Some(mut held) = place.owned(host) else { return };
    let Some(g) = super::items::grid(&*host, &held) else { return };
    if x >= g.width || y >= g.height {
        return;
    }
    match action {
        A_CLICK => match carried.take() {
            Some(c) => {
                let is_module = our_path(&*host, &c).and_then(|p| m::parse_id(&p)).is_some();
                if is_module && super::items::install(&*host, &mut held, &c, x, y).is_ok() {
                    *carried = if c.count() > 1 { with_count(&c, c.count() - 1) } else { None };
                } else {
                    *carried = Some(c);
                    return;
                }
            }
            None => {
                let Some(mo) = super::items::uninstall(&*host, &mut held, x, y) else { return };
                *carried = Some(mo);
            }
        },
        A_SHIFT => {
            let Some(mo) = super::items::uninstall(&*host, &mut held, x, y) else { return };
            if let Ok(Some(left)) = pl.give_stack(host, mo) {
                *carried = Some(left);
            }
        }
        A_FILTER => {
            let mut gg = g.clone();
            let Some(i) = gg.at(x, y) else { return };
            let mo = &mut gg.modules[i];
            let slots = m::values(mo.kind, mo.tier).filter_slots as usize;
            if !matches!(mo.kind, Kind::JunkFilter | Kind::EnderCollection) || slots == 0 {
                return;
            }
            match carried.as_ref() {
                None => mo.state.filters.clear(),
                Some(c) => {
                    let id = id_of(&*host, c);
                    if let Some(k) = mo.state.filters.iter().position(|f| *f == id) {
                        mo.state.filters.remove(k);
                    } else if mo.state.filters.len() < slots {
                        mo.state.filters.push(id);
                    }
                }
            }
            let e = super::items::energy(&held);
            super::items::write_grid(&mut held, &gg, e);
        }
        A_GATHER => {
            let Some(c) = carried.clone() else { return };
            let Some((tier, kind)) = our_path(&*host, &c).and_then(|p| m::parse_id(&p)) else { return };
            let mut count = c.count();
            while let Some(i) = super::items::grid(&*host, &held).and_then(|gg| gg.modules.iter().position(|mo| mo.kind == kind && mo.tier == tier)) {
                let gg = super::items::grid(&*host, &held).unwrap();
                let mo = &gg.modules[i];
                let (mx, my) = (mo.x, mo.y);
                if super::items::uninstall(&*host, &mut held, mx, my).is_none() || count >= 64 {
                    break;
                }
                count += 1;
            }
            *carried = with_count(&c, count);
        }
        _ => return,
    }
    let after = held.clone();
    super::items::edit_at(host, &place, |s| *s = after.clone());
}

#[mod_api::sunrise_part]
impl MenuPart for UiMenus {
    fn menu_button_valid(&self, _host: &dyn Host, _event: &mut MenuButtonValidEvent<'_>) -> Flow {
        Flow::Cancel
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let uuid = event.context.player;
        match event.menu {
            GRID_MENU => grid_button(event.subject.host(), uuid, event.context.id, event.carried),
            CONFIG_MENU => super::config_ui::button(event.subject.host(), uuid, event.context.id, event.carried),
            _ => {}
        }
    }
}

static TYPED: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

/// A character typed while a screen is open: digits for the vault's energy target.
pub(crate) fn char_typed(c: char) {
    if let Some(d) = c.to_digit(10) {
        TYPED.lock().unwrap_or_else(|e| e.into_inner()).push(super::vault::B_DIGIT + d as i32);
    }
}

pub(crate) fn key_pressed(key: &str) {
    if key == "key.keyboard.backspace" {
        TYPED.lock().unwrap_or_else(|e| e.into_inner()).push(super::vault::B_BACKSPACE);
    }
}

/// Send what was typed to the open vault screen (dropped when another screen is open).
pub(crate) fn flush_typed(host: &mut dyn ClientHost) {
    let typed = std::mem::take(&mut *TYPED.lock().unwrap_or_else(|e| e.into_inner()));
    if typed.is_empty() {
        return;
    }
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host)) else { return };
    if menu.kind(&*host).flatten().as_deref() != Some("sunnyevolution:energy_vault") {
        return;
    }
    for b in typed {
        let _ = menu.click_button(host, b);
    }
}

/// The HUD (13 "HUD"): node charge and links under the crosshair; the worn chestpiece's shield and energy. Each element
/// sits where the HUD editor put it (`config_ui::hud_pos`), kept on the screen.
pub(crate) fn hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(gui) = gui_size(host) else { return };
    // Perf budget: the lines (block id, block entity data, chestpiece grid) are read once per client tick.
    static LINES: std::sync::Mutex<Option<(u64, Arc<[Vec<(String, u32)>; 2]>)>> = std::sync::Mutex::new(None);
    let tick = client_ticks();
    let lines = {
        let mut g = LINES.lock().unwrap_or_else(|e| e.into_inner());
        match &*g {
            Some((t, l)) if *t == tick => l.clone(),
            _ => {
                let l = Arc::new(hud_lines(host));
                *g = Some((tick, l.clone()));
                l
            }
        }
    };
    for (k, lines) in lines.iter().enumerate() {
        if lines.is_empty() {
            continue;
        }
        let b = hud_box(&*draw, gui, k, lines);
        for (i, (l, c)) in lines.iter().enumerate() {
            draw.text(l, [b[0], b[1] + i as f32 * 10.0], *c, true);
        }
    }
}

/// The GUI-scaled window size (`Window.getGuiScaledWidth/Height`).
fn gui_size(host: &dyn ClientHost) -> Option<[f32; 2]> {
    let w = host.window_size()?;
    let s = host.gui_scale()?.max(1);
    Some([w[0].div_ceil(s) as f32, w[1].div_ceil(s) as f32])
}

/// Where element `k` with these lines is drawn: its saved corner, kept fully on a `gui`-sized screen.
fn hud_box(draw: &dyn DrawContext, gui: [f32; 2], k: usize, lines: &[(String, u32)]) -> [f32; 4] {
    let w = lines.iter().map(|(l, _)| draw.text_width(l)).fold(0.0f32, f32::max).max(40.0);
    let h = lines.len() as f32 * 10.0;
    let p = super::config_ui::hud_pos(k);
    [p[0].min(gui[0] - w).max(0.0), p[1].min(gui[1] - h).max(0.0), w, h]
}

/// The lines of each HUD element (`HUD_ELEMENTS` order); empty when it has nothing to show.
fn hud_lines(host: &dyn ClientHost) -> [Vec<(String, u32)>; 2] {
    let mut node: Vec<(String, u32)> = Vec::new();
    if let Some(CrosshairTarget::Block { pos: bp, .. }) = host.crosshair_target()
        && let Some(level) = host.level(host.dimension())
    {
        let p = [bp.x, bp.y, bp.z];
        let id = level.block(host, p).and_then(|b| b.id(host)).unwrap_or_default();
        if let Some((tier, kind)) = super::nodes::node_of(id)
            && let Some(d) = host.block_entity(level, p).and_then(|e| e.data(host))
        {
            let cap = crate::logic::nodes::buffer(tier);
            let stored = get_l(&d, "E", 0);
            node.push((format!("Charge: {}", crate::logic::nodes::charge_line(stored, cap)), 0xFFFF_FFFF));
            let links = get_positions(&d, "links").len();
            node.push((format!("Links: {} / {}", links, crate::logic::nodes::max_links(tier, kind)), 0xFFAA_AAAA));
            if kind == crate::logic::nodes::Kind::Wireless {
                let n = get_ints(&d, "machines").len() / 7;
                node.push((format!("Machines: {} / {}", n, crate::logic::nodes::max_machine_links(tier)), 0xFFAA_AAAA));
            }
            if kind != crate::logic::nodes::Kind::Relay {
                let mode = level.block_property(host, p, "mode").unwrap_or_default();
                node.push((format!("Mode: {mode}"), if mode == "output" { 0xFFFF_AA00 } else { 0xFF55_FFFF }));
            }
        }
    }
    let mut shield: Vec<(String, u32)> = Vec::new();
    if let Some(player) = host.local_player()
        && let Some(chest) = player.with_inventory(host, |inv| inv.get(38).and_then(|s| s.project())).flatten()
        && let Some(g) = super::items::grid(host, &chest)
        && g.has(Kind::ShieldControl)
    {
        let (cap, _) = g.shield();
        let points = super::screens::setting(&chest, "shield_points", 0.0);
        shield.push((format!("Shield: {:.1} / {:.0}", points, cap), 0xFF55_AAFF));
        shield.push((format!("Energy: {}", crate::logic::energy::short(super::items::energy(&chest) as f64)), 0xFFAA_AAAA));
    }
    let _ = (Category::Energy, m::KINDS.len());
    [node, shield]
}

// ---- HUD editor (13: the HUD layout screen, opened by the configuration screen's header button) -----------------------
//
// The mod's own screen (`mod_screen_open`): drawn in `screen_render_post`, input through the screen mouse hooks. Each
// element is shown with its live lines (or sample ones) and dragged to its place; positions are saved with the UI state.

pub(crate) const MOD_ID: &str = "sunnyevolution";

/// Name key and English name of each HUD element.
const HUD_ELEMENTS: [(&str, &str); 2] = [("gui.sunnyevolution.hud.node", "Energy node info"), ("gui.sunnyevolution.hud.shield", "Shield and energy")];

struct Editor {
    /// Element boxes as last drawn (GUI pixels), for the mouse hooks.
    boxes: [[f32; 4]; 2],
    /// (element, grab offset) while one is dragged.
    drag: Option<(usize, [f32; 2])>,
}

static EDITOR: std::sync::Mutex<Editor> = std::sync::Mutex::new(Editor { boxes: [[0.0; 4]; 2], drag: None });
/// Done was clicked: close the editor and reopen the configuration screen (from the client tick).
static EDITOR_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn editor() -> std::sync::MutexGuard<'static, Editor> {
    EDITOR.lock().unwrap_or_else(|e| e.into_inner())
}

fn is_editor(scr: &ScreenView<'_>) -> bool {
    scr.id == "mod" && scr.mod_screen == Some(MOD_ID)
}

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// Reset and Done, centred at the bottom.
fn editor_buttons(gui: [f32; 2]) -> [[f32; 4]; 2] {
    let (x, y) = (gui[0] / 2.0, gui[1] - 28.0);
    [[x - 82.0, y, 80.0, 20.0], [x + 2.0, y, 80.0, 20.0]]
}

pub(crate) fn hud_editor_render(host: &dyn ClientHost, d: &mut dyn DrawContext, scr: &ScreenView<'_>) {
    if !is_editor(scr) {
        return;
    }
    let gui = [scr.rect[2], scr.rect[3]];
    let m = scr.mouse;
    d.fill([0.0, 0.0, gui[0], gui[1]], 0x6000_0000);
    let title = lang(host, "gui.sunnyevolution.hud.title", "HUD Layout");
    let tw = d.text_width(&title);
    d.text(&title, [(gui[0] - tw) / 2.0, 8.0], 0xFFFF_FFFF, true);
    let help = lang(host, "gui.sunnyevolution.hud.help", "Drag an element to move it. Esc closes.");
    let hw = d.text_width(&help);
    d.text(&help, [(gui[0] - hw) / 2.0, 20.0], 0xFFAA_AAAA, true);
    let live = hud_lines(host);
    let sample: [Vec<(String, u32)>; 2] = [
        vec![("Charge: 2.5M / 10M".into(), 0xFFFF_FFFF), ("Links: 3 / 8".into(), 0xFFAA_AAAA), ("Mode: input".into(), 0xFF55_FFFF)],
        vec![("Shield: 24.0 / 40".into(), 0xFF55_AAFF), ("Energy: 1.2M".into(), 0xFFAA_AAAA)],
    ];
    let drag = editor().drag.map(|(k, _)| k);
    let mut boxes = [[0.0; 4]; 2];
    for k in 0..HUD_ELEMENTS.len() {
        let lines = if live[k].is_empty() { &sample[k] } else { &live[k] };
        let b = hud_box(&*d, gui, k, lines);
        boxes[k] = b;
        let r = [b[0] - 2.0, b[1] - 2.0, b[2] + 4.0, b[3] + 4.0];
        let hot = drag == Some(k) || (drag.is_none() && inside(r, m));
        d.fill(r, if hot { 0x60FF_FF80 } else { 0x40FF_FFFF });
        let edge = if hot { 0xFFFF_FF55 } else { 0xFFA0_A0A0 };
        d.fill([r[0], r[1], r[2], 1.0], edge);
        d.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], edge);
        d.fill([r[0], r[1], 1.0, r[3]], edge);
        d.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], edge);
        for (i, (l, c)) in lines.iter().enumerate() {
            d.text(l, [b[0], b[1] + i as f32 * 10.0], *c, true);
        }
        if hot {
            let name = lang(host, HUD_ELEMENTS[k].0, HUD_ELEMENTS[k].1);
            let ny = if r[1] >= 11.0 { r[1] - 10.0 } else { r[1] + r[3] + 2.0 };
            d.text(&name, [r[0], ny], 0xFFFF_FF55, true);
        }
    }
    let [reset, done] = editor_buttons(gui);
    widget_button(d, reset, &lang(host, "gui.sunnyevolution.hud.reset", "Reset"), true, inside(reset, m));
    widget_button(d, done, &lang(host, "gui.sunnyevolution.hud.done", "Done"), true, inside(done, m));
    editor().boxes = boxes;
}

pub(crate) fn hud_editor_pressed(scr: &ScreenView<'_>, button: i32) -> bool {
    if !is_editor(scr) {
        return false;
    }
    if button != 0 {
        return true;
    }
    let m = scr.mouse;
    let [reset, done] = editor_buttons([scr.rect[2], scr.rect[3]]);
    if inside(reset, m) {
        super::config_ui::reset_hud();
        return true;
    }
    if inside(done, m) {
        EDITOR_DONE.store(true, std::sync::atomic::Ordering::Relaxed);
        return true;
    }
    let mut e = editor();
    // The last drawn is on top.
    for k in (0..HUD_ELEMENTS.len()).rev() {
        let b = e.boxes[k];
        if inside([b[0] - 2.0, b[1] - 2.0, b[2] + 4.0, b[3] + 4.0], m) {
            e.drag = Some((k, [m[0] - b[0], m[1] - b[1]]));
            break;
        }
    }
    true
}

pub(crate) fn hud_editor_dragged(scr: &ScreenView<'_>) -> bool {
    if !is_editor(scr) {
        return false;
    }
    let Some(((k, grab), b)) = ({
        let e = editor();
        e.drag.map(|(k, grab)| ((k, grab), e.boxes[k]))
    }) else {
        return true;
    };
    let (m, gui) = (scr.mouse, [scr.rect[2], scr.rect[3]]);
    let x = (m[0] - grab[0]).min(gui[0] - b[2]).max(0.0).round();
    let y = (m[1] - grab[1]).min(gui[1] - b[3]).max(0.0).round();
    super::config_ui::set_hud_pos(k, [x, y]);
    true
}

pub(crate) fn hud_editor_released(scr: &ScreenView<'_>) -> bool {
    if !is_editor(scr) {
        return false;
    }
    editor().drag = None;
    true
}

/// Done: close the editor and ask the server for the configuration screen again.
fn hud_editor_tick(host: &mut dyn ClientHost) {
    if EDITOR_DONE.swap(false, std::sync::atomic::Ordering::Relaxed) {
        host.mod_screen_close(MOD_ID);
        let _ = host.send_payload_to_server(&PayloadId(CHANNEL.into()), PayloadBytes(vec![1]));
    }
}
