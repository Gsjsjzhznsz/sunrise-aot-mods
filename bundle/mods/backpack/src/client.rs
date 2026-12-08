//! The client: the backpack key (KeyInputHandler), the inventory tabs (GuiInventoryTabHandler, InventoryTabVanilla,
//! InventoryTabBackpack), the rename window (GuiBackpackRename), the worn backpack's model (BackpackModelWorker with
//! ModelBackpackS/M/L) and the tooltips (ItemBackpackBase.addInformation).

use crate::kinds::*;
use crate::screens::{self, tr};
use crate::sync::{self, Command, with_client};
use crate::util::*;
use mod_api::*;
use std::sync::{Arc, Mutex};

pub const KEY: &str = "personal_backpack";

fn send(host: &mut dyn ClientHost, open: i32, rename: &str) {
    if open == 0 {
        set_open_worn(true);
    }
    if let Some(t) = sync::COMMAND.get() {
        let _ = t.send(host, &Command { open, rename: rename.to_owned() });
    }
}

/// KeyInputHandler.onInput: the key, with no screen open; sneaking opens the slot, else the worn backpack.
/// Usage requests the tooltip queued (it can't send).
static ASKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn client_tick(host: &mut dyn ClientHost) {
    flush_keys(host);
    let asks = ASKS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    if let Some(t) = sync::ASK_USAGE.get() {
        for uuid in asks {
            let _ = t.send(host, &sync::UsageRequest { uuid });
        }
    }
    let clicked = host.mod_key_mapping(NS, KEY).is_ok_and(|m| m.consume_click(host).unwrap_or(false));
    if !clicked {
        return;
    }
    let Some(p) = host.local_player() else { return };
    let sneaking = p.entity().is_shift_key_down(&*host).unwrap_or(false);
    send(host, if sneaking { 1 } else { 0 }, "");
    crate::sync::forget_usage();
}


/// The local player's worn backpack damage, if any (InventoryTabBackpack.shouldAddToList).
fn local_worn(host: &dyn ClientHost) -> Option<i32> {
    let id = host.local_player()?.entity().id();
    with_client(|c| c.worn.get(&id).copied())
}

// ---- The inventory tabs.

struct Tab {
    rect: [f32; 4],
    /// 0 the inventory (a crafting table), 1 the worn backpack.
    which: u8,
    item: Option<ItemKey>,
    active: bool,
    /// Its place in the row (the texture's first or a middle tab).
    first: bool,
}

impl ScreenWidget for Tab {
    fn bounds(&self) -> [f32; 4] {
        self.rect
    }

    fn render(&mut self, _host: &dyn ClientHost, draw: &mut dyn DrawContext, _mouse: [f32; 2], _hovered: bool, _focused: bool, _partial: f32) {
        let [x, y, _, _] = self.rect;
        let n = if self.first { 1 } else { 2 };
        let sprite = if self.active { format!("container/creative_inventory/tab_top_selected_{n}") } else { format!("container/creative_inventory/tab_top_unselected_{n}") };
        draw.gui_nine_slice(&sprite, [x, y, 26.0, 32.0], 0xFFFF_FFFF);
        if let Some(item) = self.item {
            draw.item(item, [x + 5.0, y + 9.0], 16.0);
        }
    }

    fn mouse_clicked(&mut self, host: &mut dyn ClientHost, mouse: [f32; 2], button: i32, _m: u32, _d: bool) -> bool {
        let [x, y, w, h] = self.rect;
        if button != 0 || self.active || mouse[0] < x || mouse[1] < y || mouse[0] >= x + w || mouse[1] >= y + h {
            return false;
        }
        let mut sound = SoundPlay::ui("minecraft:ui.button.click");
        sound.volume = 0.25;
        let _ = host.play_local_sound(&sound, 0);
        match self.which {
            1 => send(host, 0, ""),
            _ => {
                // InventoryTabVanilla: close the backpack, open the inventory.
                if let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host)) {
                    let _ = menu.close(host);
                }
                let _ = host.open_inventory();
            }
        }
        true
    }
}

/// GuiInventoryTabHandler.onInitGui: the tab row above the inventory and above our backpack windows (none on the
/// personal slot).
pub fn screen_init(host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    let s = event.screen;
    if s.id != "inventory" {
        return;
    }
    let ours = s.menu.is_some_and(|m| m.starts_with("backpack:backpack_") || m.starts_with("backpack:workbench_"));
    let vanilla = s.menu.is_none() && s.title.is_none() && s.slots == 46;
    if !ours && !vanilla {
        return;
    }
    let [left, top, _, _] = s.rect;
    let worn = local_worn(host);
    let crafting = item_key(host, "minecraft:crafting_table");
    // The backpack tab is active only on the worn backpack's own window.
    let worn_open = ours && worn.is_some() && OPEN_WORN.lock().map(|g| *g).unwrap_or(false);
    let mut x = left;
    let mut first = true;
    event.widgets.add_widget(Box::new(Tab { rect: [x, top - 28.0, 28.0, 32.0], which: 0, item: crafting, active: vanilla, first }));
    first = false;
    x += 28.0;
    if let Some(meta) = worn {
        let item = Kind::from_meta(meta).and_then(|k| item_key(host, &k.id()));
        event.widgets.add_widget(Box::new(Tab { rect: [x, top - 28.0, 28.0, 32.0], which: 1, item, active: worn_open, first }));
    }
}

/// Whether the window opening now is the worn backpack (the key or the tab opened it).
pub static OPEN_WORN: Mutex<bool> = Mutex::new(false);

pub fn set_open_worn(worn: bool) {
    if let Ok(mut g) = OPEN_WORN.lock() {
        *g = worn;
    }
}

// ---- The rename window (GuiBackpackRename: 240 x 100).

static RENAME: Mutex<String> = Mutex::new(String::new());
const RW: f32 = 240.0;
const RH: f32 = 100.0;

/// Window.initGui: centred on the screen (`rect` is the whole screen for a mod's own one).
fn origin(rect: [f32; 4]) -> [f32; 2] {
    let [x, y, w, h] = rect;
    [x + ((w - RW) / 2.0).floor(), y + ((h - RH) / 2.0).floor()]
}

pub fn open_rename(host: &mut dyn ClientHost) {
    if let Ok(mut g) = RENAME.lock() {
        g.clear();
    }
    let _ = host.mod_screen_open(NS);
}

fn submit(host: &mut dyn ClientHost) {
    let name = RENAME.lock().map(|g| g.trim().to_owned()).unwrap_or_default();
    if name.is_empty() {
        return;
    }
    send(host, -1, &name);
    host.mod_screen_close(NS);
}

pub fn rename_init(_host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if event.screen.mod_screen != Some(NS) {
        return;
    }
    let [x, y] = origin(event.screen.rect);
    let field = TextField::new([x + 20.0, y + 40.0, 200.0, 20.0], 32)
        .on_change(|text: &str, _host: &mut dyn ClientHost| {
            if let Ok(mut g) = RENAME.lock() {
                *g = text.to_owned();
            }
        })
        .on_submit(|_text: &str, host: &mut dyn ClientHost| submit(host));
    let id = event.widgets.add_text_field(field);
    event.widgets.add_button(Button::new([x + RW - 100.0, y + 70.0, 60.0, 20.0], Text::translate("button.backpack.ok".to_owned(), Vec::new()), |_s, host| submit(host)));
    event.widgets.add_button(Button::new([x + 40.0, y + 70.0, 60.0, 20.0], Text::translate("button.backpack.cancel".to_owned(), Vec::new()), |_s, host| host.mod_screen_close(NS)));
    let _ = event.widgets.set_initial_focus(id);
}

pub fn rename_background(_host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
    if event.screen.mod_screen != Some(NS) {
        return;
    }
    let [w, h] = event.draw.size();
    // drawDefaultBackground, then Window's panel.
    event.draw.fill_gradient([0.0, 0.0, w, h], 0xC010_1010, 0xD010_1010);
    screens::panel(event.draw, origin(event.screen.rect), RW, RH);
}

pub fn rename_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if event.screen.mod_screen != Some(NS) {
        return;
    }
    let [x, y] = origin(event.screen.rect);
    let title = tr(host, "text.backpack.rename");
    let tw = event.draw.text_width(&title);
    event.draw.text(&title, [x + (RW / 2.0).floor() - (tw / 2.0).floor(), y + 10.0], 0xFF00_0000, false);
    event.draw.text(&tr(host, "text.backpack.new_name"), [x + 20.0, y + 30.0], 0xFF40_4040, false);
}

// ---- The worn model.

/// ModelBackpackS/M/L's boxes: texture offset (u, v), corner, size (texels of the 64 x 32 texture; the shipped
/// texture is 256 x 128).
struct Cube {
    uv: [f32; 2],
    from: [f32; 3],
    size: [f32; 3],
}

const fn c(u: f32, v: f32, x: f32, y: f32, z: f32, w: f32, h: f32, d: f32) -> Cube {
    Cube { uv: [u, v], from: [x, y, z], size: [w, h, d] }
}

const SMALL: [Cube; 8] = [
    c(42.0, 6.0, -3.5, 0.0, 2.0, 7.0, 8.0, 4.0),
    c(44.0, 0.0, -3.0, -0.5, 2.0, 6.0, 1.0, 4.0),
    c(33.0, 5.0, 3.5, 4.4, 2.5, 1.0, 3.0, 3.0),
    c(33.0, 13.0, -4.5, 4.4, 2.5, 1.0, 3.0, 3.0),
    c(15.0, 27.0, -2.0, 4.0, 6.2, 4.0, 3.0, 1.0),
    c(0.0, 23.0, -3.0, 1.0, 5.3, 6.0, 6.0, 1.0),
    c(1.0, 20.0, -2.0, 0.6, 5.3, 4.0, 1.0, 1.0),
    c(1.0, 17.0, -2.0, 6.5, 5.3, 4.0, 1.0, 1.0),
];

fn models() -> [&'static [Cube]; 3] {
    [&SMALL, &MEDIUM, &LARGE]
}

const MEDIUM: [Cube; 9] = [
    c(42.0, 6.0, -3.5, 0.0, 2.0, 7.0, 9.0, 4.0),
    c(44.0, 0.0, -3.0, -0.5, 2.0, 6.0, 1.0, 4.0),
    c(33.0, 5.0, 3.5, 4.0, 2.5, 1.0, 4.0, 3.0),
    c(33.0, 13.0, -4.5, 4.0, 2.5, 1.0, 4.0, 3.0),
    c(15.0, 28.0, -2.0, 1.3, 5.8, 4.0, 2.0, 1.0),
    c(15.0, 27.0, -2.0, 3.7, 6.2, 4.0, 4.0, 1.0),
    c(0.0, 23.0, -3.0, 1.0, 5.3, 6.0, 7.0, 1.0),
    c(1.0, 20.0, -2.0, 0.6, 5.3, 4.0, 1.0, 1.0),
    c(1.0, 17.0, -2.0, 7.5, 5.3, 4.0, 1.0, 1.0),
];

const LARGE: [Cube; 11] = [
    c(42.0, 6.0, -3.5, 0.0, 2.0, 7.0, 10.0, 4.0),
    c(44.0, 0.0, -3.0, -0.5, 2.0, 6.0, 1.0, 4.0),
    c(33.0, 5.0, 3.2, 4.0, 2.5, 1.0, 2.0, 3.0),
    c(33.0, 5.0, 3.5, 6.4, 2.5, 1.0, 3.0, 3.0),
    c(33.0, 13.0, -4.2, 4.0, 2.5, 1.0, 2.0, 3.0),
    c(33.0, 13.0, -4.5, 6.4, 2.5, 1.0, 3.0, 3.0),
    c(15.0, 27.0, -2.0, 1.3, 6.0, 4.0, 3.0, 1.0),
    c(15.0, 27.0, -2.0, 4.7, 6.2, 4.0, 4.0, 1.0),
    c(0.0, 23.0, -3.0, 1.0, 5.3, 6.0, 8.0, 1.0),
    c(1.0, 20.0, -2.0, 0.6, 5.3, 4.0, 1.0, 1.0),
    c(1.0, 17.0, -2.0, 8.5, 5.3, 4.0, 1.0, 1.0),
];

pub const MODEL_SPRITE: &str = "backpack:block/worn_backpack";

/// A box's faces as ModelBox unwraps them, in the cube's Direction order (down, up, north, south, west, east) of the
/// entity's frame (model x and y flipped).
fn faces(cube: &Cube) -> [Option<CubeFace<'static>>; 6] {
    let [u, v] = cube.uv;
    let [dx, dy, dz] = cube.size;
    // Texels of 64 x 32 to texels of 16 per side.
    let r = |a: f32, b: f32, c: f32, d: f32| Some(CubeFace::new(MODEL_SPRITE).with_uv([a / 4.0, b / 2.0, c / 4.0, d / 2.0]));
    [
        // down: the model's bottom (+y)
        r(u + dz + dx, v, u + dz + 2.0 * dx, v + dz),
        // up: its top (-y)
        r(u + dz, v, u + dz + dx, v + dz),
        // north (-z): its back face (+z), away from the body
        r(u + 2.0 * dz + dx, v + dz, u + 2.0 * dz + 2.0 * dx, v + dz + dy),
        // south (+z): its front face (-z), against the body
        r(u + dz, v + dz, u + dz + dx, v + dz + dy),
        // west (-x): its -x side
        r(u, v + dz, u + dz, v + dz + dy),
        // east (+x): its +x side
        r(u + dz + dx, v + dz, u + 2.0 * dz + dx, v + dz + dy),
    ]
}

struct WornLayer;

impl EntityRenderLayer for WornLayer {
    fn submit(&self, entity: &EntityRenderState, model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext, _stock: &mut dyn StockLayerDraw) -> Result<(), String> {
        crate::meter::time(false, || draw_worn(entity, model, draw))
    }
}

fn draw_worn(entity: &EntityRenderState, model: Option<&dyn FrameModel>, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
    {
        let Some(meta) = with_client(|c| c.worn.get(&entity.id).copied()) else { return Ok(()) };
        let Some(kind) = Kind::from_meta(meta) else { return Ok(()) };
        let body = model.and_then(|m| m.part("body"));
        if body.as_ref().is_some_and(|b| !b.visible) {
            return Ok(());
        }
        // The body's pose (x, y, z, then its turns): the bag follows it, as bagMain's 0.5 turn follows a sneak.
        let pose = body.map_or([0.0; 9], |b| *b.local_pose);
        let [col_r, col_g, col_b] = kind.model_color();
        let tint = ((col_r * 255.0) as u32) << 16 | ((col_g * 255.0) as u32) << 8 | (col_b * 255.0) as u32;
        draw.push();
        // Model space (y down from the neck, 24 texels above the feet, the back +z) to the entity's frame: a turn of
        // 180 degrees about x, (x, y, z) -> (x, 24 - y, -z), which keeps x and y-z turns' senses as below.
        draw.translate([pose[0] / 16.0, -pose[1] / 16.0, -pose[2] / 16.0]);
        let piv_blocks = [0.0, 24.0 / 16.0, 0.0];
        if pose[5] != 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], -pose[5].to_degrees(), piv_blocks);
        }
        if pose[4] != 0.0 {
            draw.rotate_about([0.0, 1.0, 0.0], -pose[4].to_degrees(), piv_blocks);
        }
        if pose[3] != 0.0 {
            draw.rotate_about([1.0, 0.0, 0.0], pose[3].to_degrees(), piv_blocks);
        }
        for cube in models()[kind.model_index()] {
            let [x, y, z] = cube.from;
            let [w, h, d] = cube.size;
            let from = [x, 24.0 - (y + h), -(z + d)];
            let to = [x + w, 24.0 - y, -z];
            draw.cube(from, to, faces(cube), tint);
        }
        draw.pop();
        Ok(())
    }
}

pub fn register_layers(event: &mut RegisterEntityLayersEvent<'_>) {
    let layer: Arc<dyn EntityRenderLayer> = Arc::new(WornLayer);
    for target in [LayerTarget::Player(PlayerModel::Wide), LayerTarget::Player(PlayerModel::Slim)] {
        let _ = event.layers.add(target, layer.clone());
    }
}

// ---- Tooltips (ItemBackpackBase.addInformation, ItemWorkbenchBackpack's).

fn colored(text: Text, color: &str) -> Text {
    let mut t = text;
    t.style.color = Some(color.into());
    t
}

pub fn tooltip_ro(host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<Text>) {
    let Some(kind) = Kind::from_id(&id_of(&*host, stack.item())) else { return };
    let tag = custom_data(stack);
    match kind {
        Kind::Ender => {
            lines.push(colored(Text::translate("tooltip.ender".to_owned(), Vec::new()), "aqua"));
        }
        Kind::Workbench { big } => {
            let slots = if big { 18 } else { 9 };
            lines.push(colored(Text::translate("tooltip.crafting_slots".to_owned(), vec![Text::literal(slots.to_string())]), "aqua"));
            if get_b(&tag, crate::store::INTELLIGENT) {
                lines.push(Text::translate("tooltip.intelligent".to_owned(), Vec::new()));
            }
        }
        Kind::Normal { tier, .. } => {
            lines.push(colored(Text::translate("tooltip.slots".to_owned(), vec![Text::literal(kind.size().to_string())]), "aqua"));
            if host.modifiers().shift() {
                lines.push(colored(Text::literal(format!("{} {}", tr(&*host, "tooltip.tier"), tier + 1)), "yellow"));
                let uuid = get_s(&tag, crate::store::UID);
                if !uuid.is_empty() {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                    let (info, ask) = with_client(|c| {
                        let info = c.usage.get(&uuid).copied();
                        let ask = info.is_none() && c.asked.get(&uuid).is_none_or(|t| now.saturating_sub(*t) > 1000);
                        if ask {
                            c.asked.insert(uuid.clone(), now);
                        }
                        (info, ask)
                    });
                    if let Some((used, total)) = info {
                        lines.push(Text::literal(format!("{used}/{total} {}", tr(&*host, "tooltip.slots_used"))));
                    } else if ask && let Ok(mut q) = ASKS.lock() {
                        q.push(uuid);
                    }
                }
            } else {
                lines.push(Text::translate("tooltip.more_information".to_owned(), Vec::new()));
            }
        }
    }
}

/// getItemStackDisplayName: the custom name when it has one.
pub fn custom_name(stack: &ItemStackView<'_>) -> Option<Text> {
    let tag = stack.get(&CustomData)?;
    let name = get_s(&tag, crate::store::CUSTOM_NAME);
    (!name.is_empty()).then(|| Text::literal(name))
}

pub fn ender_title() -> Text {
    Text::translate("container.enderchest".to_owned(), Vec::new())
}

/// The workbench window's keys: c clears, s saves (GuiWorkbenchBackpack.keyTyped).
static KEYS_PRESSED: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// Sends the queued c/s presses as menu buttons (the key hook can't).
fn flush_keys(host: &mut dyn ClientHost) {
    let keys = KEYS_PRESSED.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    for id in keys {
        if let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host)) {
            let _ = menu.click_button(host, id);
        }
    }
}

pub fn workbench_key(menu: Option<&str>, c: char) -> bool {
    let Some(m) = menu else { return false };
    if !m.starts_with("backpack:workbench_") {
        return false;
    }
    let id = match c {
        'c' => 1,
        's' => 2,
        _ => return false,
    };
    if let Ok(mut q) = KEYS_PRESSED.lock() {
        q.push(id);
    }
    true
}
