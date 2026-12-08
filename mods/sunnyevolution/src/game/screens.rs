//! The client side: menu screens (vault, fusion core, generator, grinder), block entity renders (the vault sphere,
//! stabilizer and pylon beams, the build guide, node crystals and beams, injector charge), item settings, and the
//! chestpiece's per-tick effects (server).

use super::util::*;
use super::{fusion, machines, vault};
use crate::logic::modules::{Grid, Kind};
use crate::logic::vault as vrules;
use crate::logic::{Pos, Tier};
use mod_api::*;
use std::sync::Arc;

pub(crate) struct Menus;

pub(crate) fn register(r: &mut dyn Registrar) {
    super::grinder_ui::register(r);
    for menu in ["sunnyevolution:energy_vault", "sunnyevolution:fusion_core", "sunnyevolution:combustion_generator", "sunnyevolution:mob_grinder"] {
        r.menu_part(menu, Menus);
        let _ = r.register_menu_screen(menu, Arc::new(create));
    }
}

#[mod_api::sunrise_part]
impl MenuPart for Menus {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.block.is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let Some(p) = event.context.pos else { return };
        let uuid = event.context.player;
        let id = event.context.id;
        let menu = event.menu;
        // The block entity's fields on a copy; what a button changed is written back and sent to the clients.
        let changed = tick_on_fields(&mut event.subject, |host, _, entity| {
            let Some(level) = host.player(uuid).and_then(|pl| pl.level(&*host)) else { return };
            match menu {
                "sunnyevolution:energy_vault" => vault::menu_button(host, uuid, level, pos(p), id, &mut entity.nbt),
                "sunnyevolution:fusion_core" => fusion::menu_button(host, uuid, level, pos(p), id),
                "sunnyevolution:combustion_generator" => machines::generator_button(&mut entity.nbt, id),
                "sunnyevolution:mob_grinder" => machines::grinder_button(host, uuid, &mut entity.nbt, id),
                _ => {}
            }
        });
        if changed && let Some(handle) = event.subject.with_view(|view| view.handle()) {
            let _ = handle.sync(event.subject.host());
        }
        if changed && let Some((level, at)) = event.subject.with_view(|view| (view.level(), view.position())) {
            // A sleeping block's tick shows the new settings (`sleep`).
            super::sleep::wake(event.subject.host(), level, at);
        }
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        match event.menu {
            "sunnyevolution:combustion_generator" if event.slot < 3 => {
                event.may_place = host.item_burn_time(event.stack.item()).unwrap_or(0) > 0;
            }
            "sunnyevolution:fusion_core" if event.slot == fusion::S_OUTPUT => event.may_place = false,
            _ => {}
        }
    }
}

// ---- Drawing helpers --------------------------------------------------------------------------------------------

const TEXT: u32 = 0xFF40_4040;
const LIGHT_TEXT: u32 = 0xFFE0_E0E0;

/// Label colour for the plain theme panels: light text on the dark theme, dark text on the light one.
fn ink() -> u32 {
    if super::config_ui::theme_dir() == "light" { TEXT } else { LIGHT_TEXT }
}
const RED: u32 = 0xFFFF_5555;
const GREEN: u32 = 0xFF55_FF55;

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn button(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], label: &str, active: bool, mouse: [f32; 2]) {
    let rect = [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let hot = active && inside(r, mouse);
    widget_button(draw, rect, label, active, hot);
}

fn bar(draw: &mut dyn DrawContext, o: [f32; 2], r: [f32; 4], f: f64, colour: u32) {
    draw.fill([o[0] + r[0], o[1] + r[1], r[2], r[3]], 0xFF20_2020);
    let w = (r[2] as f64 * f.clamp(0.0, 1.0)) as f32;
    draw.fill([o[0] + r[0] + 1.0, o[1] + r[1] + 1.0, (w - 2.0).max(0.0), r[3] - 2.0], colour);
}

fn panel(draw: &mut dyn DrawContext, o: [f32; 2], w: f32, h: f32) {
    draw.fill([o[0], o[1], w, h], 0xFF1E_1E24);
    draw.fill([o[0] + 1.0, o[1] + 1.0, w - 2.0, h - 2.0], 0xFF2C_2C36);
}

fn slot_bg(draw: &mut dyn DrawContext, o: [f32; 2], at: [f32; 2]) {
    draw.fill([o[0] + at[0] - 1.0, o[1] + at[1] - 1.0, 18.0, 18.0], 0xFF15_1515);
    draw.fill([o[0] + at[0], o[1] + at[1], 16.0, 16.0], 0xFF55_5560);
}

fn inventory_bg(draw: &mut dyn DrawContext, o: [f32; 2], x: f32, y: f32) {
    for row in 0..3 {
        for col in 0..9 {
            slot_bg(draw, o, [x + col as f32 * 18.0, y + row as f32 * 18.0]);
        }
    }
    for col in 0..9 {
        slot_bg(draw, o, [x + col as f32 * 18.0, y + 58.0]);
    }
}

fn shift(host: &dyn ClientHost) -> bool {
    host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift")
}

fn t(host: &dyn ClientHost, key: &str, english: &str) -> String {
    lang(host, key, english)
}

fn t1(host: &dyn ClientHost, key: &str, english: &str, a: &str) -> String {
    t(host, key, english).replace("%1$s", a).replace("%%", "%")
}

fn slot(at: [f32; 2]) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: at, no_item_icon: None })
}

// ---- Screens ----------------------------------------------------------------------------------------------------

fn create(host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let menu = open.menu.to_owned();
    let p = open.pos.map(pos);
    let layout = match menu.as_str() {
        "sunnyevolution:energy_vault" => MenuScreenLayout { width: 180.0, height: 200.0, slots: Vec::new(), inventory_x: 10.0, inventory_y: 118.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        "sunnyevolution:fusion_core" => MenuScreenLayout { width: 218.0, height: 220.0, slots: vec![slot([62.0, 50.0]), slot([140.0, 50.0])], inventory_x: 29.0, inventory_y: 138.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        "sunnyevolution:combustion_generator" => MenuScreenLayout { width: 176.0, height: 166.0, slots: vec![slot([64.0, 28.0]), slot([82.0, 28.0]), slot([100.0, 28.0]), slot([30.0, 52.0])], inventory_x: 8.0, inventory_y: 84.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        "sunnyevolution:mob_grinder" => MenuScreenLayout { width: 270.0, height: 200.0, slots: vec![slot([30.0, 18.0]), slot([12.0, 172.0])], inventory_x: 101.0, inventory_y: 118.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() },
        _ => return None,
    };
    let _ = host;
    let (m1, m2, m3) = (menu.clone(), menu.clone(), menu);
    Some(MenuScreen::new(layout)
        .with_draw(move |host, frame, draw| draw_screen(host, &m1, p, frame.data, draw, frame.origin, frame.at))
        .with_click(move |host, frame, right| click_screen(host, &m2, p, frame.data, frame.at, right))
        .with_tooltip(move |host, frame, _slot, lines| tooltip_screen(host, &m3, frame.data, frame.at, lines)))
}

fn draw_screen(host: &dyn ClientHost, menu: &str, p: Option<Pos>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    match menu {
        "sunnyevolution:energy_vault" => draw_vault(host, p, data, draw, o, mouse),
        "sunnyevolution:fusion_core" => draw_fusion(host, p, data, draw, o, mouse),
        "sunnyevolution:combustion_generator" => draw_generator(host, data, draw, o, mouse),
        "sunnyevolution:mob_grinder" => draw_grinder(host, p, data, draw, o, mouse),
        _ => {}
    }
}

fn click_screen(host: &dyn ClientHost, menu: &str, p: Option<Pos>, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    let b = match menu {
        "sunnyevolution:energy_vault" => click_vault(host, p, data, at, right),
        "sunnyevolution:fusion_core" => (inside([69.0, 112.0, 80.0, 14.0], at) && data.get(fusion::D_READY) == Some(&1)).then_some(fusion::B_CRAFT),
        "sunnyevolution:combustion_generator" => {
            if inside([68.0, 66.0, 100.0, 14.0], at) {
                Some(if right || shift(host) { machines::B_MODE_PREV } else { machines::B_MODE_NEXT })
            } else if inside([152.0, 6.0, 16.0, 16.0], at) {
                Some(machines::B_REDSTONE)
            } else {
                None
            }
        }
        "sunnyevolution:mob_grinder" => click_grinder(host, p, data, at, right),
        _ => None,
    };
    if b.is_some() {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.3), 0);
    }
    b
}

fn tooltip_screen(host: &dyn ClientHost, menu: &str, data: &[i32], at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    match menu {
        "sunnyevolution:combustion_generator" if inside([68.0, 66.0, 100.0, 14.0], at) => {
            let mode = crate::logic::generator::Mode::from_index(data.get(machines::D_MODE).copied().unwrap_or(2));
            let line = t(host, "gui.sunnyevolution.generator.mode_tip", "%1$s E/t at %2$s%% efficiency")
                .replace("%1$s", &mode.output().to_string()).replace("%2$s", &mode.efficiency().to_string()).replace("%%", "%");
            lines.push((Text::literal(line), u32::MAX));
        }
        "sunnyevolution:energy_vault" if inside([6.0, 6.0, 168.0, 54.0], at) => {
            let stored = read_i64(data, vault::D_STORED);
            lines.push((Text::literal(format!("{} E", crate::logic::energy::grouped(&stored.to_string()))), u32::MAX));
        }
        _ => {}
    }
}

// Vault screen ----------------------------------------------------------------------------------------------------

fn vault_data(host: &dyn ClientHost, p: Option<Pos>) -> Compound {
    let Some(p) = p else { return Compound::new() };
    host.level(host.dimension()).and_then(|l| host.block_entity(l, arr(p))).and_then(|e| e.data(host)).unwrap_or_default()
}

fn draw_vault(host: &dyn ClientHost, p: Option<Pos>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    if data.len() < vault::DATA {
        return;
    }
    draw.sprite(&format!("sunnyevolution:gui/{}/energy_vault", super::config_ui::theme_dir()), [0.0, 0.0, 180.0, 200.0], [o[0], o[1], 180.0, 200.0], None);
    inventory_bg(draw, o, 10.0, 118.0);
    let flags = data[vault::D_FLAGS];
    let f = |k: i32| flags & (1 << k) != 0;
    let (active, structure, stabs, needs_large, guide, unlimited) = (f(0), f(1), f(2), f(3), f(4), f(7));
    let tier = data[vault::D_TIER];
    let stored = read_i64(data, vault::D_STORED);
    let cap = read_i64(data, vault::D_CAP);
    let (i, oo) = (read_i64(data, vault::D_IN), read_i64(data, vault::D_OUT));
    panel(draw, [o[0] + 6.0, o[1] + 6.0], 168.0, 56.0);
    let title = t1(host, "gui.sunnyevolution.vault.tier", "Tier %1$s", &tier.to_string());
    draw.text(&format!("{} - {}", t(host, "gui.sunnyevolution.vault.title", "Energy Vault"), title), [o[0] + 10.0, o[1] + 9.0], LIGHT_TEXT, true);
    let over = data[vault::D_OVER] != 0;
    let stored_text = if over { "> 9.22E18".to_owned() } else { crate::logic::energy::short(stored as f64) };
    draw.text(&t1(host, "gui.sunnyevolution.vault.stored", "Operational potential: %1$s E", &stored_text), [o[0] + 10.0, o[1] + 20.0], LIGHT_TEXT, false);
    let cap_text = if unlimited { t(host, "gui.sunnyevolution.vault.infinite", "unlimited") } else { crate::logic::energy::short(cap as f64) };
    draw.text(&t1(host, "gui.sunnyevolution.vault.capacity", "Capacity: %1$s", &cap_text), [o[0] + 10.0, o[1] + 30.0], LIGHT_TEXT, false);
    let io = if shift(host) {
        t(host, "gui.sunnyevolution.vault.io_split", "In %1$s / Out %2$s E/t").replace("%1$s", &i.to_string()).replace("%2$s", &oo.to_string())
    } else {
        let net = i - oo;
        t1(host, "gui.sunnyevolution.vault.io", "IO: %1$s E/t", &format!("{}{}", if net >= 0 { "+" } else { "" }, net))
    };
    draw.text(&io, [o[0] + 10.0, o[1] + 40.0], LIGHT_TEXT, false);
    let nbt = vault_data(host, p);
    let fill = if unlimited {
        vrules::target_fraction(stored as u128, &get_s(&nbt, "target"))
    } else if cap > 0 {
        stored as f64 / cap as f64
    } else {
        0.0
    };
    bar(draw, o, [9.0, 50.0, 162.0, 10.0], fill, 0xFF00_C8FF);
    let mut y = 64.0;
    if unlimited {
        let target = get_s(&nbt, "target");
        draw.fill([o[0] + 9.0, o[1] + y, 162.0, 12.0], 0xFF00_0000);
        draw.text(if target.is_empty() { "0" } else { &target }, [o[0] + 12.0, o[1] + y + 2.0], LIGHT_TEXT, false);
        y += 14.0;
    }
    if !active {
        button(draw, o, [9.0, y, 81.0, 14.0], &t(host, "gui.sunnyevolution.vault.tier_down", "Tier down"), tier > 1, mouse);
        button(draw, o, [90.0, y, 81.0, 14.0], &t(host, "gui.sunnyevolution.vault.tier_up", "Tier up"), tier < 8, mouse);
        button(draw, o, [9.0, y + 14.0, 162.0, 14.0], &t(host, "gui.sunnyevolution.vault.activate", "Activate"), structure && stabs, mouse);
        let guide_label = format!("{}: {}", t(host, "gui.sunnyevolution.vault.build_guide", "Build guide"), if guide { "on" } else { "off" });
        button(draw, o, [9.0, y + 28.0, 81.0, 14.0], &guide_label, true, mouse);
        button(draw, o, [90.0, y + 28.0, 81.0, 14.0], &t(host, "gui.sunnyevolution.vault.assemble", "Assemble"), true, mouse);
    } else {
        button(draw, o, [9.0, y, 162.0, 14.0], &t(host, "gui.sunnyevolution.vault.deactivate", "Shut down"), true, mouse);
    }
    let mut ly = 104.0;
    let mut line = |draw: &mut dyn DrawContext, s: String| {
        draw.text(&s, [o[0] + 10.0, o[1] + ly], RED, false);
        ly += 8.0;
    };
    if !active {
        if !structure {
            line(draw, t(host, "gui.sunnyevolution.vault.structure_invalid", "The shell is not complete"));
        }
        if !stabs {
            line(draw, t(host, "gui.sunnyevolution.vault.stabilizers_invalid", "Stabilizers not found"));
        }
        if needs_large {
            line(draw, t(host, "gui.sunnyevolution.vault.needs_large", "Tier 5 and up need large stabilizers"));
        }
    }
    // Top-right icon buttons: legacy look and custom colours.
    let legacy = f(5);
    let custom = f(6);
    draw.fill([o[0] + 150.0, o[1] + 8.0, 10.0, 10.0], if legacy { 0xFF55_AAFF } else { 0xFF44_4444 });
    draw.fill([o[0] + 162.0, o[1] + 8.0, 10.0, 10.0], if custom { 0xFFFF_AA55 } else { 0xFF44_4444 });
    super::colour_ui::draw(host, p, draw, o, mouse);
}

fn click_vault(host: &dyn ClientHost, p: Option<Pos>, data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    if let Some(id) = super::colour_ui::click(host, p, at, right) {
        return Some(id);
    }
    if super::colour_ui::covers(at) {
        return None;
    }
    if data.len() < vault::DATA {
        return None;
    }
    let flags = data[vault::D_FLAGS];
    let active = flags & 1 != 0;
    let unlimited = flags & (1 << 7) != 0;
    let tier = data[vault::D_TIER];
    if inside([150.0, 8.0, 10.0, 10.0], at) {
        return Some(vault::B_LEGACY);
    }
    if inside([162.0, 8.0, 10.0, 10.0], at) {
        return Some(vault::B_CUSTOM);
    }
    let y = if unlimited { 78.0 } else { 64.0 };
    if unlimited && inside([9.0, 64.0, 162.0, 12.0], at) {
        // Digits typed while the pointer is over the field arrive as key presses (screen_char_typed); a click clears.
        let _ = (host, p);
        return Some(vault::B_CLEAR_TARGET);
    }
    if active {
        return inside([9.0, y, 162.0, 14.0], at).then_some(vault::B_DEACTIVATE);
    }
    if inside([9.0, y, 81.0, 14.0], at) && tier > 1 {
        return Some(vault::B_TIER_DOWN);
    }
    if inside([90.0, y, 81.0, 14.0], at) && tier < 8 {
        return Some(vault::B_TIER_UP);
    }
    if inside([9.0, y + 14.0, 162.0, 14.0], at) {
        return Some(vault::B_ACTIVATE);
    }
    if inside([9.0, y + 28.0, 81.0, 14.0], at) {
        return Some(vault::B_BUILD_GUIDE);
    }
    if inside([90.0, y + 28.0, 81.0, 14.0], at) {
        return Some(vault::B_ASSEMBLE);
    }
    None
}

// Fusion screen ----------------------------------------------------------------------------------------------------

fn draw_fusion(host: &dyn ClientHost, p: Option<Pos>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    if data.len() < fusion::DATA {
        return;
    }
    panel(draw, o, 218.0, 220.0);
    inventory_bg(draw, o, 29.0, 138.0);
    draw.text(&t(host, "gui.sunnyevolution.fusion.title", "Fusion Core"), [o[0] + 8.0, o[1] + 6.0], LIGHT_TEXT, true);
    slot_bg(draw, o, [62.0, 50.0]);
    slot_bg(draw, o, [140.0, 50.0]);
    draw.text("->", [o[0] + 100.0, o[1] + 54.0], LIGHT_TEXT, false);
    // The injector items, as icons around the centre.
    if let Some(p) = p
        && let Some(level) = host.level(host.dimension())
        && let Some(core) = host.block_entity(level, arr(p)).and_then(|e| e.data(host))
    {
        let list = get_positions(&core, "inj");
        for (k, q) in list.iter().enumerate().take(72) {
            let item = host.block_entity(level, arr(*q)).and_then(|e| e.item_slot(host, 0).ok().flatten());
            let col = k / 12;
            let row = k % 12;
            let x = if col % 2 == 0 { 8.0 + (col / 2) as f32 * 18.0 } else { 194.0 - (col / 2) as f32 * 18.0 };
            let y = 18.0 + row as f32 * 9.0;
            if let Some(s) = item {
                draw.item_stack(&s, [o[0] + x, o[1] + y], 8.0);
            }
        }
    }
    let code = data[fusion::D_STATUS];
    let key = fusion::status_key(code);
    let progress = data[fusion::D_PROGRESS] as f64 / 10.0;
    let english = match key {
        "no_recipe" => "Nothing to fuse", "too_close" => "An injector is too close to the core", "tier_too_low" => "An injector's tier is too low",
        "output_obstructed" => "The output slot is blocked", "ready" => "Ready to fuse", "charging" => "Charging %1$s%%",
        "crafting" => "Fusing %1$s%%", _ => "Fusion stopped",
    };
    let line = t1(host, &format!("gui.sunnyevolution.fusion.{key}"), english, &format!("{progress:.1}"));
    let colour = match key { "ready" | "charging" | "crafting" => GREEN, _ => RED };
    let w = draw.text_width(&line);
    draw.text(&line, [o[0] + 109.0 - w / 2.0, o[1] + 80.0], colour, false);
    if code == 5 || code == 6 {
        bar(draw, o, [29.0, 92.0, 160.0, 8.0], progress / 100.0, if code == 5 { 0xFF00_C8FF } else { 0xFFFF_9000 });
    }
    button(draw, o, [69.0, 112.0, 80.0, 14.0], &t(host, "gui.sunnyevolution.fusion.craft", "Fuse"), data[fusion::D_READY] == 1, mouse);
}

// Generator screen -------------------------------------------------------------------------------------------------

fn draw_generator(host: &dyn ClientHost, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    draw.sprite(&format!("sunnyevolution:gui/{}/combustion_generator", super::config_ui::theme_dir()), [0.0, 0.0, 176.0, 166.0], [o[0], o[1], 176.0, 166.0], None);
    // The panel picture is plain: the slot frames and the player's inventory are drawn here.
    for at in [[64.0, 28.0], [82.0, 28.0], [100.0, 28.0], [30.0, 52.0]] {
        slot_bg(draw, o, at);
    }
    inventory_bg(draw, o, 8.0, 84.0);
    draw.text(&t(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 73.0], ink(), false);
    if data.len() < 9 {
        return;
    }
    let stored = read_i64(data, machines::D_STORED);
    bar(draw, o, [8.0, 8.0, 16.0, 70.0], 0.0, 0);
    let f = stored as f64 / crate::logic::generator::CAPACITY as f64;
    let h = (68.0 * f) as f32;
    draw.fill([o[0] + 9.0, o[1] + 9.0 + 68.0 - h, 14.0, h], 0xFFD0_2020);
    draw.text(&t(host, "gui.sunnyevolution.generator.title", "Combustion Generator"), [o[0] + 30.0, o[1] + 6.0], ink(), false);
    let mode = crate::logic::generator::Mode::from_index(data[machines::D_MODE]);
    let mode_name = t(host, &format!("gui.sunnyevolution.generator.mode.{}", mode.key()), mode.key());
    button(draw, o, [68.0, 66.0, 100.0, 14.0], &mode_name, true, mouse);
    let prod = data[machines::D_PRODUCTION] as f64 / 100.0;
    draw.text(&t1(host, "gui.sunnyevolution.generator.production", "Making %1$s E/t", &format!("{prod:.1}")), [o[0] + 64.0, o[1] + 50.0], ink(), false);
    let (fuel, value) = (data[machines::D_FUEL], data[machines::D_FUEL_VALUE].max(1));
    bar(draw, o, [64.0, 46.0, 52.0, 3.0], fuel as f64 / value as f64, 0xFFFF_9000);
    let red = data[machines::D_REDSTONE];
    draw.fill([o[0] + 152.0, o[1] + 6.0, 16.0, 16.0], [0xFF77_7777, 0xFFCC_2222, 0xFF55_2222][red.clamp(0, 2) as usize]);
}

// Grinder screen ---------------------------------------------------------------------------------------------------

const GRINDER_BUTTONS: [(i32, [f32; 4]); 9] = [
    (machines::B_AOE_UP, [101.0, 6.0, 162.0, 12.0]),
    (machines::B_SHOW_AOE, [101.0, 20.0, 162.0, 12.0]),
    (machines::B_COLLECT_ITEMS, [101.0, 34.0, 162.0, 12.0]),
    (machines::B_COLLECT_XP, [101.0, 48.0, 162.0, 12.0]),
    (machines::B_CLAIM_ALL, [101.0, 62.0, 162.0, 12.0]),
    (machines::B_CLAIM_1, [101.0, 76.0, 54.0, 12.0]),
    (machines::B_CLAIM_5, [155.0, 76.0, 54.0, 12.0]),
    (machines::B_CLAIM_10, [209.0, 76.0, 54.0, 12.0]),
    (machines::B_REDSTONE_G, [101.0, 90.0, 162.0, 12.0]),
];

fn draw_grinder(host: &dyn ClientHost, p: Option<Pos>, data: &[i32], draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    // The picture is 270 x 166 and plain; stretched to the screen's 200 rows. Slot frames and inventory drawn here.
    draw.sprite(&format!("sunnyevolution:gui/{}/mob_grinder", super::config_ui::theme_dir()), [0.0, 0.0, 270.0, 166.0], [o[0], o[1], 270.0, 200.0], None);
    slot_bg(draw, o, [30.0, 18.0]);
    slot_bg(draw, o, [12.0, 172.0]);
    inventory_bg(draw, o, 101.0, 118.0);
    if data.len() < 8 {
        return;
    }
    let stored = read_i64(data, machines::DG_STORED);
    let f = stored as f64 / crate::logic::grinder::CAPACITY as f64;
    let h = (90.0 * f) as f32;
    draw.fill([o[0] + 8.0, o[1] + 8.0, 16.0, 92.0], 0xFF20_2020);
    draw.fill([o[0] + 9.0, o[1] + 9.0 + 90.0 - h, 14.0, h], 0xFFD0_2020);
    let a = data[machines::DG_AOE];
    let flags = data[machines::DG_FLAGS];
    let labels = [
        t1(host, "gui.sunnyevolution.grinder.aoe", "Area: %1$s x %1$s x %1$s", &(2 * a - 1).to_string()),
        format!("{}: {}", t(host, "gui.sunnyevolution.grinder.show_aoe", "Show area"), if flags & 1 != 0 { "on" } else { "off" }),
        format!("{}: {}", t(host, "gui.sunnyevolution.grinder.collect_items", "Collect items"), if flags & 2 != 0 { "on" } else { "off" }),
        format!("{}: {}", t(host, "gui.sunnyevolution.grinder.collect_xp", "Collect XP"), if flags & 4 != 0 { "on" } else { "off" }),
        t(host, "gui.sunnyevolution.grinder.claim_xp", "Claim XP"),
        "1L".to_owned(), "5L".to_owned(), "10L".to_owned(),
        t(host, &format!("gui.sunnyevolution.redstone.{}", ["always", "with_signal", "without_signal"][data[machines::DG_REDSTONE].clamp(0, 2) as usize]), "Redstone"),
    ];
    for ((_, r), l) in GRINDER_BUTTONS.iter().zip(labels.iter()) {
        button(draw, o, *r, l, true, mouse);
    }
    draw.text(&t1(host, "gui.sunnyevolution.grinder.stored_xp", "Stored XP: %1$s", &data[machines::DG_XP].to_string()), [o[0] + 101.0, o[1] + 106.0], LIGHT_TEXT, false);
    // The entity filter tree (rows; add / delete through buttons drawn per row).
    super::grinder_ui::draw(host, p, draw, o, mouse);
}

fn click_grinder(host: &dyn ClientHost, p: Option<Pos>, _data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    if let Some(b) = super::grinder_ui::click(host, p, at, right) {
        return Some(b);
    }
    if super::grinder_ui::covers(at) {
        return None;
    }
    for (id, r) in GRINDER_BUTTONS {
        if inside(r, at) {
            if id == machines::B_AOE_UP && (right || shift(host)) {
                return Some(machines::B_AOE_DOWN);
            }
            return Some(id);
        }
    }
    None
}

// ---- Item settings --------------------------------------------------------------------------------------------------

/// An item configuration value saved on the stack (`se_cfg`), or the default.
pub(crate) fn setting(stack: &ItemStack, key: &str, default: f64) -> f64 {
    let c = get_c(&custom_data(stack), "se_cfg");
    if c.contains_key(&j(key)) { get_f(&c, key, default) } else { default }
}

pub(crate) fn set_setting(stack: &mut ItemStack, key: &str, v: f64) {
    let mut d = custom_data(stack);
    let mut c = get_c(&d, "se_cfg");
    set_f(&mut c, key, v);
    set_c(&mut d, "se_cfg", c);
    set_custom_data(stack, d);
}

// ---- Chestpiece (server, each tick while worn) ----------------------------------------------------------------------

pub(crate) fn chestpiece_tick(host: &mut dyn ServerHost, player: PlayerRef, place: &ItemPlace, stack: &ItemStack, g: &Grid, t: i64) {
    let cfg = super::config();
    let mut e = super::items::energy(stack);
    let creative = player.is_creative(&*host).unwrap_or(false);
    let start = e;
    // Undying modules charge (07 "Undying").
    let mut g2 = g.clone();
    for mo in g2.modules.iter_mut().filter(|m| m.kind == Kind::Undying) {
        let u = crate::logic::modules::undying(mo.tier);
        let step = crate::logic::items::undying_step(u.energy, u.recharge_ticks);
        if mo.state.charge < u.recharge_ticks && (e >= step || creative) {
            if !creative {
                e -= step;
            }
            mo.state.charge += 1;
        }
    }
    // Night vision every 20 ticks.
    if t % 20 == 0 && g.has(Kind::NightVision) && setting(stack, "night_vision", 1.0) != 0.0 {
        let light = player.level(&*host).and_then(|l| {
            let at = player.entity().position(&*host)?;
            let p = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
            Some(l.brightness(&*host, LightLayer::Block, p).unwrap_or(0).max(l.brightness(&*host, LightLayer::Sky, p).unwrap_or(0)))
        }).unwrap_or(15);
        let threshold = setting(stack, "night_vision_level", 7.0) as i32;
        if crate::logic::items::night_vision_apply(cfg, e, light, threshold) || creative {
            if let Some(l) = host.living(player.entity()) {
                if let Some(k) = host.effect_key("minecraft:night_vision") {
                    let _ = l.add_effect(host, &ActiveEffect::new(k, 302, 0, false, false, false));
                }
            }
            if !creative {
                e -= cfg.night_vision_energy * 20;
            }
        }
    }
    // Movement speed from speed modules (ADD_MULTIPLIED_BASE), run setting while sprinting.
    if let Some(l) = host.living(player.entity()) {
        let s = crate::logic::items::max_speed(cfg, g.speed());
        let sprint = player.entity().is_sprinting(&*host).unwrap_or(false);
        let boost = crate::logic::items::move_boost(s, setting(stack, "walk_speed", 0.0), setting(stack, "run_speed", s), sprint);
        let id = ident("sunnyevolution:chestpiece_speed");
        let _ = l.replace_attribute_modifier(host, "minecraft:movement_speed",
            AttributeModifier::new(id.clone(), boost, AttributeOperation::AddMultipliedBase), ModifierLifetime::Transient);
        // Hill step.
        let step_id = ident("sunnyevolution:hill_step");
        let sneak = sneaking(&*host, player);
        let step = if g.has(Kind::HillStep) && !sneak { 0.5625 } else { 0.0 };
        let _ = l.replace_attribute_modifier(host, "minecraft:step_height",
            AttributeModifier::new(step_id, step, AttributeOperation::AddValue), ModifierLifetime::Transient);
    }
    // The shield (in memory per wearer; points saved on the item so they survive a relog).
    if let Some(id) = Some(player.entity().id()) {
        let (cost, points) = super::armour::shield_tick(id, g, stack, e, t);
        if !creative {
            e -= cost;
        }
        if t % 20 == 0 {
            let p = points;
            super::items::edit_at(host, place, |s| set_setting(s, "shield_points", p));
        }
    }
    // Auto feed: eat food from the main inventory into storage, then feed a hungry wearer.
    if t % 10 == 0 && let Some(i) = g2.modules.iter().position(|mo| mo.kind == Kind::AutoFeed) {
        let cap = crate::logic::modules::values(g2.modules[i].kind, g2.modules[i].tier).food;
        let mut stored = g2.modules[i].state.food;
        let uuid = player.entity().uuid(host).unwrap_or(0);
        if stored < cap && setting(stack, "consume_food", 1.0) != 0.0 {
            for slot in 0..36 {
                let place = ItemPlace::PlayerSlot { player: uuid, slot };
                let Some(food) = place.owned(host) else { continue };
                let Some(Tag::Compound(f)) = host.item_default_component(food.item(), "minecraft:food") else { continue };
                let nutrition = get_i(&f, "nutrition", 0) as f64;
                let saturation = match f.get(&j("saturation")) { Some(Tag::Float(v)) => *v as f64, _ => 0.0 };
                let effects = host.item_default_component(food.item(), "minecraft:consumable")
                    .is_some_and(|c| matches!(&c, Tag::Compound(cc) if cc.contains_key(&j("on_consume_effects"))));
                if nutrition <= 0.0 || effects {
                    continue;
                }
                let value = nutrition + saturation;
                if !crate::logic::items::feed_accepts(stored, cap, value) {
                    break;
                }
                let res = ItemResource::of(&food);
                if host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) }).is_ok() {
                    stored = (stored + value).min(cap);
                    if let Some(level) = player.level(&*host) {
                        let at = player.entity().position(&*host).unwrap_or([0.0; 3]);
                        let _ = level.play_sound(host, "minecraft:entity.generic.eat", at, SoundSource::Players, 0.5, 1.0, None);
                    }
                }
                break;
            }
        }
        if stored > 0.0 && let Some(food) = player.food(&*host) {
            if food.level < 20 && stored > 1.0 {
                let _ = player.set_food_level(host, food.level + 1);
                stored -= 1.0;
            } else {
                let cap_sat = if g2.modules[i].tier == Tier::Radiant { 20.0 } else { 1.0 };
                if food.saturation < cap_sat && (g2.modules[i].tier != Tier::Radiant || t % 20 == 0) {
                    let add = (cap_sat - food.saturation).min(1.0).min(stored as f32);
                    let _ = player.set_saturation(host, food.saturation + add);
                    stored -= add as f64;
                }
            }
        }
        g2.modules[i].state.food = stored.max(0.0);
    }
    // Jump boost: the jump and fall hooks read this cache.
    let jmp = g.jump();
    let sprinting = player.entity().is_sprinting(&*host).unwrap_or(false);
    let sneak = sneaking(&*host, player);
    super::tooluse::set_jump(player.entity().id(), jmp, setting(stack, "jump", jmp), setting(stack, "run_jump", jmp), sprinting, sneak);
    // Elytra flight: the chestpiece glides while a flight module allows it (the `minecraft:glider` component).
    let can_glide = g.flight().is_some() && cfg.elytra_flight && setting(stack, "elytra", 1.0) != 0.0;
    if let Some(l) = host.living(player.entity())
        && l.is_gliding(&*host).unwrap_or(false)
    {
        let (cost, slow) = crate::logic::items::elytra_tick(cfg, e);
        if !creative {
            e -= cost;
        }
        let ent = player.entity();
        if let Some(v) = ent.delta_movement(&*host) {
            let mut nv = v;
            if slow && !creative {
                nv = [v[0] * 0.95, if v[1] > 0.0 { v[1] * 0.95 } else { v[1] }, v[2] * 0.95];
            } else if sprinting && let Some(f) = g.flight() {
                let b = setting(stack, "boost", crate::logic::modules::values(f.kind, f.tier).flight_boost);
                if let Some(look) = ent.view_vector(&*host) {
                    nv = crate::logic::items::boost(v, look, b);
                    let per = cfg.elytra_boost_energy[f.tier.index().saturating_sub(1).min(2)];
                    if !creative {
                        e -= (b * per as f64) as i64;
                    }
                }
            }
            if nv != v {
                let _ = ent.set_delta_movement(host, nv);
            }
        }
    }
    let has_glider = stack.components().is_some_and(|c| c.as_nbt().contains_key(&j("minecraft:glider")));
    if has_glider != can_glide {
        super::items::edit_at(host, place, |s| {
            let mut patch: Compound = s.components().map(Compound::from).unwrap_or_default();
            if can_glide {
                patch.insert(j("minecraft:glider"), Tag::Compound(Compound::new()));
            } else {
                patch.remove(&j("minecraft:glider"));
            }
            let _ = s.set_components(patch);
        });
    }
    // Creative flight: allowed while the item holds 4096 E; 4096 E per tick while flying.
    if let Some(f) = g.flight() {
        let v = crate::logic::modules::values(f.kind, f.tier);
        let want = v.flight_creative && cfg.creative_flight && setting(stack, "creative_flight", 1.0) != 0.0;
        let survival = !creative && !player.is_spectator(&*host).unwrap_or(false);
        if survival && let Some(mut ab) = player.abilities(&*host) {
            let allowed = want && crate::logic::items::creative_flight_ok(cfg, e);
            if ab.flying && allowed {
                e -= cfg.creative_flight_energy;
            }
            if ab.may_fly != allowed {
                ab.may_fly = allowed;
                if !allowed {
                    ab.flying = false;
                }
                let _ = player.set_abilities(host, ab);
            }
        }
    }
    let _ = Tier::Corona;
    if e != start || g2 != *g {
        super::items::edit_at(host, place, |s| super::items::write_grid(s, &g2, e.max(0)));
    }
}

// ---- Renders ---------------------------------------------------------------------------------------------------------

/// The vault's sphere diameter per tier (14-visuals size table; cosmetic).
fn sphere_diameter(tier: i32) -> f32 {
    [0.9, 2.5, 3.0, 4.5, 6.5, 8.5, 10.5, 12.5][(tier.clamp(1, 8) - 1) as usize]
}

/// A UV sphere of quads.
fn sphere(draw: &mut dyn BlockEntityDrawContext, sprite: &str, centre: [f32; 3], r: f32, tint: u32, rings: usize, segs: usize, spin: f32) {
    use std::f32::consts::PI;
    let pt = |i: usize, k: usize| {
        let th = PI * i as f32 / rings as f32;
        let ph = 2.0 * PI * k as f32 / segs as f32 + spin;
        [centre[0] + r * th.sin() * ph.cos(), centre[1] + r * th.cos(), centre[2] + r * th.sin() * ph.sin()]
    };
    for i in 0..rings {
        for k in 0..segs {
            let corners = [pt(i, k), pt(i + 1, k), pt(i + 1, k + 1), pt(i, k + 1)];
            // `quad` takes texels of 16 per side: the whole sprite wraps once around the sphere.
            let uv = [16.0 * k as f32 / segs as f32, 16.0 * i as f32 / rings as f32, 16.0 * (k + 1) as f32 / segs as f32,
                      16.0 * (i + 1) as f32 / rings as f32];
            draw.quad(sprite, corners, uv, tint);
        }
    }
}

/// A thin beam (two crossed quads) between two points, in the block entity's frame.
fn beam(draw: &mut dyn BlockEntityDrawContext, from: [f32; 3], to: [f32; 3], width: f32, tint: u32) {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-4);
    let n = [d[0] / len, d[1] / len, d[2] / len];
    // Two perpendicular offsets.
    let up = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let a = cross(n, up);
    let b = cross(n, a);
    for o in [a, b] {
        let w = [o[0] * width, o[1] * width, o[2] * width];
        let corners = [
            [from[0] - w[0], from[1] - w[1], from[2] - w[2]],
            [from[0] + w[0], from[1] + w[1], from[2] + w[2]],
            [to[0] + w[0], to[1] + w[1], to[2] + w[2]],
            [to[0] - w[0], to[1] - w[1], to[2] - w[2]],
        ];
        draw.quad("sunnyevolution:block/energy_core/stabilizer_beam", corners, [0.0, 0.0, 1.0, 1.0], tint);
    }
}

pub(crate) fn render_vault(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // A field guide scene (GuideME, `nbt='{scene:1,tier:4,...}'`; the key is not `guide`, which is the vault's saved
    // build-guide toggle): the formed look drawn here, without the world or the world passes.
    if get_b(event.entity.nbt(), "scene") {
        super::vault_fx::guide_vault(&mut *event.draw, event.entity.nbt());
        return;
    }
    // The shader look (vault_fx) when its pipelines loaded; these textured quads are the fallback.
    let fx = super::vault_fx::ready(host);
    let (active, guide) = (get_b(event.entity.nbt(), "active"), get_b(event.entity.nbt(), "guide"));
    // Idle (perf budget): inactive with no build guide draws nothing (the note is dropped once) and is kept, so the
    // engine stops calling here until its data (`active`, `guide`) changes.
    if !active && !guide {
        if fx {
            super::vault_fx::note_vault(event);
        }
        keep_world(event);
        return;
    }
    // The sphere is a big effect: not drawn (nor noted) beyond `EFFECT_DISTANCE`.
    if active && far(&*event.draw, event.pos, EFFECT_DISTANCE) {
        return;
    }
    if fx {
        super::vault_fx::note_vault(event);
    }
    let nbt = event.entity.nbt();
    let tier = get_i(nbt, "tier", 1);
    let draw = &mut *event.draw;
    let time = draw.animation_time() as f32;
    if active && !fx {
        let f = get_i(nbt, "fill", 0) as f64 / 1000.0;
        let c = vrules::sphere_colour(tier as u8, f);
        let rgb = ((c[0] * 255.0) as u32) << 16 | ((c[1] * 255.0) as u32) << 8 | (c[2] * 255.0) as u32;
        let d = sphere_diameter(tier);
        let centre = [0.5, 0.5, 0.5];
        draw.set_light(0xF000F0);
        // The inner core (fill colour), slowly turning.
        sphere(draw, "sunnyevolution:block/energy_core/energy_vault_base", centre, d * 0.32, rgb, 12, 24, time * 0.01);
        // The shell: frame / inner / effect colours (legacy: one plain shell).
        let colours = get_ints(nbt, "colours");
        let (frame, _inner, effect) = if get_b(nbt, "custom") && colours.len() == 3 {
            (colours[0] as u32, colours[1] as u32, colours[2] as u32)
        } else {
            vrules::default_colours(tier as u8)
        };
        if get_b(nbt, "legacy") {
            sphere(draw, "sunnyevolution:block/energy_core/energy_vault_overlay", centre, d * 0.5, effect, 12, 24, -time * 0.004);
        } else {
            sphere(draw, "sunnyevolution:block/energy_core/energy_vault_overlay", centre, d * 0.5, frame, 16, 32, -time * 0.004);
            sphere(draw, "sunnyevolution:block/energy_core/energy_vault_overlay", centre, d * 0.52, effect, 16, 32, time * 0.006);
        }
        // Beams to the stabilizers.
        for s in get_positions(nbt, "stabs") {
            let to = [(s.x - event.pos[0]) as f32 + 0.5, (s.y - event.pos[1]) as f32 + 0.5, (s.z - event.pos[2]) as f32 + 0.5];
            beam(draw, centre, to, 0.08, effect);
        }
    } else if !active && get_b(nbt, "guide") {
        // The build guide (14-visuals): every empty cell of the selected tier's structure shows the expected block at
        // 80 % size at a fixed medium light (skipped within 4 blocks of the eyes); every wrong block gets a red
        // outline. The white tint pulse and the outlines are drawn by `guide_fx` from what is noted here.
        // Each cell names one block (`vault::need_block`), so there is nothing to cycle through.
        let level = host.level(host.dimension());
        let eye = draw.view().camera_position();
        let m = super::guide_fx::GHOST_MARGIN as f32;
        let (mut ghosts, mut wrong) = (Vec::new(), Vec::new());
        draw.set_light(0x0080_0080);
        for &(off, need) in &vrules::layout(tier as u8).cells {
            let p = pos(event.pos) + off;
            let Some(l) = level else { break };
            let id = l.block(host, arr(p)).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default();
            match vault::classify(host, &id) {
                vrules::Cell::Air => {}
                c if c == vrules::Cell::Block(need) => continue,
                _ => {
                    wrong.push(arr(p));
                    continue;
                }
            }
            let c = [p.x as f64 + 0.5 - eye[0], p.y as f64 + 0.5 - eye[1], p.z as f64 + 0.5 - eye[2]];
            if (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() < 4.0 {
                continue;
            }
            let Some(state) = host.block_key(vault::need_block(need)).and_then(|k| host.block_state_default(k)) else { continue };
            draw.push();
            draw.translate([off.x as f32 + m, off.y as f32 + m, off.z as f32 + m]);
            draw.scale([1.0 - 2.0 * m, 1.0 - 2.0 * m, 1.0 - 2.0 * m]);
            draw.block(state);
            draw.pop();
            ghosts.push(arr(p));
        }
        super::guide_fx::note(event.pos, ghosts, wrong);
    }
}

pub(crate) fn vault_bounds(event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
    // Bounds are in blocks from the block's lower north-west corner (relative), not world coordinates: absolute
    // ones put the box far away and the engine culled the render every frame.
    let r = 22.0;
    *event.bounds = [-r, -r, -r, r + 1.0, r + 1.0, r + 1.0];
}

// Formed blocks are drawn by their structure (the vault's sphere, the large stabilizer's ring, the pylon); their
// block entity has no render hook of its own.

/// The large stabilizer ring's texture: a 32 x 16 sheet (UVs in texels of 16 per side, so a pixel is 0.5 across and
/// 1 down): a gold band in pixel rows 0-3 (columns 0-23) for the edges, three 8 x 8 cyan ring tiles below it.
const RING_SPRITE: &str = "sunnyevolution:block/energy_core/stabilizer_large";
const RING_EDGE: [f32; 4] = [0.0, 0.0, 12.0, 4.0];

fn ring_tile(i: usize) -> [f32; 4] {
    let u = 4.0 * i as f32;
    [u, 4.0, u + 4.0, 12.0]
}

/// Each formed large stabilizer centre's ring angle while it last spun: (spinning, angle or phase in degrees).
/// Spinning: the phase for `spin` (angle = animation time + phase). Frozen: the angle it stopped at.
static RING_ANGLES: std::sync::Mutex<Option<std::collections::HashMap<[i32; 3], (bool, f32)>>> = std::sync::Mutex::new(None);

/// The ring's boxes in ring coordinates (blocks from the centre): (a0, a1, b0, b1, d0, d1), front tile.
const RING_BOXES: [([f32; 6], usize); 9] = [
    // Corner frame boxes, 0.75 square, the full depth.
    ([-1.5, -0.75, -1.5, -0.75, -0.5, 0.5], 0),
    ([0.75, 1.5, -1.5, -0.75, -0.5, 0.5], 0),
    ([-1.5, -0.75, 0.75, 1.5, -0.5, 0.5], 0),
    ([0.75, 1.5, 0.75, 1.5, -0.5, 0.5], 0),
    // Side segments between the corners, 0.4 thick at the outer edge, 0.7 deep.
    ([-0.75, 0.75, -1.5, -1.1, -0.35, 0.35], 1),
    ([-0.75, 0.75, 1.1, 1.5, -0.35, 0.35], 1),
    ([-1.5, -1.1, -0.75, 0.75, -0.35, 0.35], 1),
    ([1.1, 1.5, -0.75, 0.75, -0.35, 0.35], 1),
    // The cross-bar through the middle, 0.2 square.
    ([-1.1, 1.1, -0.1, 0.1, -0.1, 0.1], 2),
];

/// Each vault's `active` property as last read, and the game tick it was read in: the stabilizers around one vault
/// read it once per tick, not once each per frame (perf budget: the property read builds a text).
static VAULT_ACTIVE: std::sync::Mutex<Option<std::collections::HashMap<[i32; 3], (i64, bool)>>> = std::sync::Mutex::new(None);

fn vault_active(host: &dyn ClientHost, v: [i32; 3], now: i64) -> bool {
    let mut g = VAULT_ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(Default::default);
    if let Some(&(t, on)) = m.get(&v)
        && t == now
    {
        return on;
    }
    let on = host.level(host.dimension()).and_then(|l| l.block_property(host, v, "active")).as_deref() == Some("true");
    if m.len() > 1024 {
        m.clear();
    }
    m.insert(v, (now, on));
    on
}

/// A formed large stabilizer (14-visuals "large stabilizer ring"): the centre block draws a square ring 3 x 3 x 1,
/// our own model of 4 corner boxes, 4 side segments and a cross-bar, flat face along the group's axis (toward the
/// vault). Fronts show the cyan ring tiles, edges the gold band. Vault active: full-bright, turning 1 degree per tick
/// about that axis; inactive: world light, frozen at its last angle.
pub(crate) fn render_stabilizer(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    if !event.block.contains("vault_stabilizer") {
        return;
    }
    let state = state_text(host, event.state).unwrap_or_default();
    if !state.contains("large=true") {
        // A small stabilizer draws nothing (its block model is its look): kept, so it is not called again until its
        // state or data changes (perf budget).
        keep_world(event);
        return;
    }
    let axis = state.split("axis=").nth(1).and_then(|a| a.chars().next()).unwrap_or('y');
    // A field guide scene (`nbt='{guide:1}'`, `active:0` for a frozen ring): no world to read, nothing noted.
    let guide = get_b(event.entity.nbt(), "guide") || get_b(event.entity.nbt(), "scene");
    let active = if guide {
        get_i(event.entity.nbt(), "active", 1) != 0
    } else {
        get_pos(event.entity.nbt(), "vault").is_some_and(|v| vault_active(host, arr(v), event.draw.game_time()))
    };
    // (a, b, d) ring coordinates -> block x, y, z: `a` and `b` across the face, `d` along the axis.
    let n: usize = match axis {
        'x' => 0,
        'z' => 2,
        _ => 1,
    };
    let (ai, bi) = match n {
        0 => (1, 2),
        2 => (0, 1),
        _ => (0, 2),
    };
    let to_xyz = |a: f32, b: f32, d: f32| {
        let mut v = [0.5f32; 3];
        v[ai] += a;
        v[bi] += b;
        v[n] += d;
        v
    };
    let draw = &mut *event.draw;
    let now = draw.animation_time() as f32;
    let spin_axis = {
        let mut v = [0.0f32; 3];
        v[n] = 1.0;
        v
    };
    if guide {
        draw.push();
        if active {
            draw.unlit(true);
            draw.set_light(0xF000F0);
            draw.spin(spin_axis, [0.5, 0.5, 0.5], 1.0, 0.0);
        }
    } else {
        let mut guard = RING_ANGLES.lock().unwrap_or_else(|e| e.into_inner());
        let map = guard.get_or_insert_with(Default::default);
        let entry = map.entry(event.pos).or_insert((false, 0.0));
        draw.push();
        if active {
            if !entry.0 {
                // Resume from the frozen angle.
                *entry = (true, entry.1 - now);
            }
            draw.unlit(true);
            draw.set_light(0xF000F0);
            draw.spin(spin_axis, [0.5, 0.5, 0.5], 1.0, entry.1);
        } else {
            if entry.0 {
                *entry = (false, (now + entry.1).rem_euclid(360.0));
            }
            draw.level_light();
            draw.rotate_about(spin_axis, entry.1, [0.5, 0.5, 0.5]);
        }
    }
    for &(bx, tile) in &RING_BOXES {
        let lo = to_xyz(bx[0], bx[2], bx[4]);
        let hi = to_xyz(bx[1], bx[3], bx[5]);
        let from = [lo[0].min(hi[0]) * 16.0, lo[1].min(hi[1]) * 16.0, lo[2].min(hi[2]) * 16.0];
        let to = [lo[0].max(hi[0]) * 16.0, lo[1].max(hi[1]) * 16.0, lo[2].max(hi[2]) * 16.0];
        // Faces by Direction: down, up, north, south, west, east = -y, +y, -z, +z, -x, +x.
        let face_axis = [1usize, 1, 2, 2, 0, 0];
        let faces: [Option<CubeFace<'_>>; 6] = std::array::from_fn(|f| {
            let uv = if face_axis[f] == n { ring_tile(tile) } else { RING_EDGE };
            Some(CubeFace::new(RING_SPRITE).with_uv(uv))
        });
        draw.cube(from, to, faces, 0xFFFFFF);
    }
    draw.pop();
}

pub(crate) fn render_pylon(_host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // A field guide scene (`nbt='{guide:1,glass:"down"}'`, `beam` for dyed glass): the sphere and pulse in the glass
    // cell, the mode from the scene's block state; no world read, nothing noted.
    let nbt = event.entity.nbt();
    if get_b(nbt, "guide") || get_b(nbt, "scene") {
        let Some(d) = crate::logic::Dir::from_name(&get_s(nbt, "glass")) else { return };
        let o = d.offset();
        let at = [0.5 + o.x as f64, 0.5 + o.y as f64, 0.5 + o.z as f64];
        let colour = get_i(nbt, "beam", 0x00C8FF) as u32 & 0xFF_FFFF;
        let input = state_text(_host, event.state).is_some_and(|st| st.contains("mode=input"));
        super::vault_fx::guide_pylon(&mut *event.draw, at, colour, input);
        return;
    }
    let fx = super::vault_fx::ready(_host);
    // Idle (perf budget): unlinked (no vault or no glass) draws nothing; its note is dropped once and the draw is
    // kept, so the engine stops calling here until its data changes.
    if get_pos(event.entity.nbt(), "vault").is_none() || get_dir(event.entity.nbt(), "glass").is_none() {
        if fx {
            super::vault_fx::note_pylon(_host, event);
        }
        keep_world(event);
        return;
    }
    if fx {
        super::vault_fx::note_pylon(_host, event);
        return;
    }
    let nbt = event.entity.nbt();
    let Some(v) = get_pos(nbt, "vault") else { return };
    let colour = get_i(nbt, "beam", 0x00C8FF) as u32;
    let draw = &mut *event.draw;
    draw.set_light(0xF000F0);
    let to = [(v.x - event.pos[0]) as f32 + 0.5, (v.y - event.pos[1]) as f32 + 0.5, (v.z - event.pos[2]) as f32 + 0.5];
    // The pylon's sphere over its glass, and a faint beam towards the vault.
    if let Some(d) = get_dir(nbt, "glass") {
        let o = d.offset();
        let c = [0.5 + o.x as f32, 0.5 + o.y as f32, 0.5 + o.z as f32];
        let spin = draw.animation_time() as f32 * 0.02;
        sphere(draw, "sunnyevolution:block/pylon_sphere_texture", c, 0.45, colour, 10, 20, spin);
        beam(draw, c, to, 0.03, colour);
    }
}

pub(crate) fn render_node(_host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    if super::vault_fx::ready(_host) {
        super::vault_fx::note_node(event);
        return;
    }
    let nbt = event.entity.nbt();
    let links = get_positions(nbt, "links");
    let flows = get_ints(nbt, "flow");
    let Some((tier, _)) = super::nodes::node_of(event.block) else { return };
    let colour = tier.shield_colour();
    let cap = crate::logic::nodes::buffer(tier);
    let draw = &mut *event.draw;
    draw.set_light(0xF000F0);
    for (i, q) in links.iter().enumerate() {
        // Each link is drawn once, from the node with the smaller position.
        if arr(*q) < event.pos {
            continue;
        }
        let flow = flows.get(i).copied().unwrap_or(0) as f64;
        let b = flow / (cap as f64 * 0.001 + flow);
        let to = [(q.x - event.pos[0]) as f32 + 0.5, (q.y - event.pos[1]) as f32 + 0.5, (q.z - event.pos[2]) as f32 + 0.5];
        let scale = (0.3 + 0.7 * b) as f32;
        let c = (((colour >> 16 & 0xFF) as f32 * scale) as u32) << 16 | (((colour >> 8 & 0xFF) as f32 * scale) as u32) << 8 | ((colour & 0xFF) as f32 * scale) as u32;
        beam(draw, [0.5, 0.5, 0.5], to, 0.02, c);
    }
}

pub(crate) fn node_bounds(event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
    // Relative to the block's corner (see `vault_bounds`).
    let r = 130.0;
    *event.bounds = [-r, -r, -r, r, r, r];
}

pub(crate) fn render_injector(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // The held item floats in front of the pedestal (toward the core it faces); the charge glows as it fills.
    let state = state_text(host, event.state).unwrap_or_default();
    let facing = state
        .split("facing=")
        .nth(1)
        .and_then(|f| crate::logic::Dir::from_name(f.split([',', ']']).next().unwrap_or("up")))
        .unwrap_or(crate::logic::Dir::Up);
    // A field guide scene (`guide:1`) has no level: its item and its core come from the SNBT, and it plays the craft.
    if get_b(event.entity.nbt(), "guide") {
        fusion::render_injector_guide(host, &mut *event.draw, event.entity.nbt(), event.pos, facing);
        return;
    }
    // The turning item and the charge glow are small details: not drawn beyond `DETAIL_DISTANCE` (no slot read).
    if far(&*event.draw, event.pos, DETAIL_DISTANCE) {
        return;
    }
    let spot = fusion::injector_item_spot(facing);
    let level = host.level(host.dimension());
    let item = level.and_then(|l| host.block_entity(l, event.pos)).and_then(|e| e.item_slot(host, 0).ok().flatten());
    let nbt = event.entity.nbt();
    let draw = &mut *event.draw;
    if let Some(s) = item {
        draw.push();
        draw.translate(spot);
        // `spin`'s pivot is from the block's corner whatever the pose: the item's own centre.
        draw.spin([0.0, 1.0, 0.0], spot, 3.0, 0.0);
        draw.scale([0.4, 0.4, 0.4]);
        draw.item(&s, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    let target = get_l(nbt, "target", 0);
    if target > 0 {
        let f = (get_l(nbt, "E", 0) as f64 / target as f64).min(1.0) as f32;
        draw.set_light(0xF000F0);
        sphere(draw, "sunnyevolution:block/crafting/fusion_particle", [0.5, 0.45, 0.5], 0.05 + 0.1 * f, 0xFFAA33, 6, 12, 0.0);
    }
}
