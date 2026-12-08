//! The three windows (FactoryBackpackNormal, FactoryWorkbenchBackpack, FactoryPersonalSlot with their GuiBackpack,
//! GuiWorkbenchBackpack and GuiPersonalSlot), drawn as guiadvanced's ContainerWindow draws them: a nine-slice panel
//! and one frame per slot from `guiCombined.png`, sized to what the backpack holds.
//!
//! One layout per window serves both sides: the server's slot order and the client's positions.

use crate::kinds::slots_per_row;
use mod_api::*;

pub const GUI: &str = "backpack:gui/gui_combined";
const SLOT: f32 = 18.0;
const X_SPACING: f32 = 8.0;
/// The player inventory's hotbar row below its first row, as Sunrise lays it out (vanilla's 58).
const HOTBAR: f32 = 58.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// GuiSlot's texture row: 0 for the backpack's own slots, 44 for the player's.
    pub yoff: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// A translation key (`container.inventory`) or, for the title, the window's own text.
    pub text: LabelText,
    pub x: f32,
    pub y: f32,
    pub centered: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LabelText {
    Key(&'static str),
    Title,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Btn {
    /// The menu button id sent to the server (GuiCommands: 1 clear, 2 save).
    pub id: i32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: &'static str,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// Item positions of the menu's own slots, in menu order.
    pub slots: Vec<[f32; 2]>,
    pub inv: [f32; 2],
    pub frames: Vec<Frame>,
    pub labels: Vec<Label>,
    pub buttons: Vec<Btn>,
    /// Icons from the sheet: u, v, x, y, w, h (the workbench's arrow).
    pub icons: Vec<[f32; 6]>,
}

impl Layout {
    fn frame(&mut self, x: f32, y: f32, yoff: f32) {
        self.frames.push(Frame { x: x - 1.0, y: y - 1.0, w: 18.0, h: 18.0, yoff });
    }

    /// The player inventory and hotbar at `inv`, and the window's height under them.
    fn player(&mut self, inv: [f32; 2]) {
        self.inv = inv;
        for row in 0..3 {
            for col in 0..9 {
                self.frame(inv[0] + col as f32 * SLOT, inv[1] + row as f32 * SLOT, 44.0);
            }
        }
        for col in 0..9 {
            self.frame(inv[0] + col as f32 * SLOT, inv[1] + HOTBAR, 44.0);
        }
        self.height = inv[1] + HOTBAR + SLOT + 7.0;
    }
}

/// FactoryBackpackNormal: `size` slots, `slots_per_row` wide, the title above and "Inventory" below them.
pub fn normal(size: usize) -> Layout {
    let per_row = slots_per_row(size);
    let rows = size.div_ceil(per_row);
    let mut l = Layout { width: per_row as f32 * SLOT + 2.0 * X_SPACING, ..Layout::default() };
    let mut y = 17.0;
    for row in 0..rows {
        let cols = per_row.min(size - row * per_row);
        for col in 0..cols {
            let at = [X_SPACING + col as f32 * SLOT, y];
            l.slots.push(at);
            l.frame(at[0], at[1], 0.0);
        }
        y += SLOT;
    }
    let label_y = 17.0 + rows as f32 * SLOT + 2.0;
    y += 14.0;
    let inv_x = ((l.width - 9.0 * SLOT) / 2.0).floor();
    l.player([inv_x, y]);
    l.labels.push(Label { text: LabelText::Title, x: X_SPACING, y: 6.0, centered: false });
    let inv_label_x = (l.width / 2.0 - (SLOT * 9.0) / 2.0).round();
    l.labels.push(Label { text: LabelText::Key("container.inventory"), x: inv_label_x, y: label_y, centered: false });
    l
}

/// The workbench menu's slot numbers.
pub const WB_RESULT: usize = 0;
pub const WB_GRID: usize = 1;
pub const WB_RECIPES: usize = 10;

/// The first backpack slot of a workbench menu.
pub fn wb_backpack_start(smart: bool) -> usize {
    if smart { 19 } else { 10 }
}

/// FactoryWorkbenchBackpack: the result, the 3x3 grid, an intelligent one's 9 saved recipes, the 9 or 18 slots.
pub fn workbench(size: usize, smart: bool) -> Layout {
    let mut l = Layout { width: 9.0 * SLOT + 2.0 * X_SPACING, ..Layout::default() };
    let (spacing, rx) = if smart { (X_SPACING, X_SPACING + 72.0) } else { (30.0, 30.0 + 95.0) };
    let y0 = 17.0;
    // The result: a 26 x 26 frame.
    l.slots.push([rx, y0 + 18.0]);
    l.frames.push(Frame { x: rx - 5.0, y: y0 + 18.0 - 5.0, w: 26.0, h: 26.0, yoff: 0.0 });
    for row in 0..3 {
        for col in 0..3 {
            let at = [spacing + col as f32 * SLOT, y0 + row as f32 * SLOT];
            l.slots.push(at);
            l.frame(at[0], at[1], 0.0);
        }
    }
    if smart {
        for row in 0..3 {
            for col in 0..3 {
                let at = [spacing + 108.0 + col as f32 * SLOT, y0 + row as f32 * SLOT];
                l.slots.push(at);
                l.frame(at[0], at[1], 0.0);
            }
        }
    }
    let mut y = y0 + 3.0 * SLOT + 5.0;
    let rows = size / 9;
    for row in 0..rows {
        for col in 0..9 {
            let at = [X_SPACING + col as f32 * SLOT, y];
            l.slots.push(at);
            l.frame(at[0], at[1], 0.0);
        }
        let _ = row;
        y += SLOT;
    }
    y += 14.0;
    l.player([X_SPACING, y]);
    if smart {
        l.buttons.push(Btn { id: 1, x: 66.0, y: 16.0, w: 11.0, h: 11.0, label: "button.backpack.clear" });
        l.buttons.push(Btn { id: 2, x: 81.0, y: 16.0, w: 11.0, h: 11.0, label: "button.backpack.save" });
        l.labels.push(Label { text: LabelText::Key("container.crafting"), x: (l.width / 2.0).floor(), y: 6.0, centered: true });
    } else {
        l.icons.push([0.0, 238.0, 90.0, 35.0, 22.0, 15.0]);
        l.buttons.push(Btn { id: 1, x: 88.0, y: 16.0, w: 11.0, h: 11.0, label: "button.backpack.clear" });
        l.labels.push(Label { text: LabelText::Key("container.crafting"), x: 28.0, y: 6.0, centered: false });
    }
    let label_y = 6.0 + rows as f32 * SLOT + 3.0 * SLOT + 19.0;
    l.labels.push(Label { text: LabelText::Key("container.inventory"), x: X_SPACING, y: label_y, centered: false });
    l
}

/// FactoryPersonalSlot: the worn backpack's slot in the middle, the 9 auto-pickup filters under it.
pub fn personal() -> Layout {
    let max_width = 160.0;
    let mut l = Layout { width: max_width + 2.0 * X_SPACING, ..Layout::default() };
    let x = (max_width / 2.0 - SLOT / 2.0).round() + 1.0;
    let mut y = 17.0;
    l.slots.push([x, y]);
    l.frame(x, y, 0.0);
    y += 15.0 + SLOT;
    for i in 0..9 {
        let at = [X_SPACING + i as f32 * SLOT, y];
        l.slots.push(at);
        l.frame(at[0], at[1], 0.0);
    }
    y += 24.0;
    l.player([X_SPACING, y]);
    l.labels.push(Label { text: LabelText::Title, x: X_SPACING, y: 6.0, centered: false });
    l.labels.push(Label { text: LabelText::Key("text.backpack.autopickup"), x: X_SPACING, y: 38.0, centered: false });
    l
}

// ---- Drawing.

/// `src` drawn into `dst` repeated, not stretched (Rectangle's BackgroundRepeat.REPEAT), the last tiles cut.
fn tile(draw: &mut dyn DrawContext, src: [f32; 4], dst: [f32; 4]) {
    let [sx, sy, sw, sh] = src;
    let [dx, dy, dw, dh] = dst;
    if sw <= 0.0 || sh <= 0.0 || dw <= 0.0 || dh <= 0.0 {
        return;
    }
    let mut y = 0.0;
    while y < dh {
        let h = sh.min(dh - y);
        let mut x = 0.0;
        while x < dw {
            let w = sw.min(dw - x);
            draw.sprite(GUI, [sx, sy, w, h], [dx + x, dy + y, w, h], None);
            x += sw;
        }
        y += sh;
    }
}

/// ContainerWindow.drawGuiContainerBackgroundLayer: corners, borders and the fill.
pub fn panel(draw: &mut dyn DrawContext, o: [f32; 2], w: f32, h: f32) {
    let [x, y] = o;
    tile(draw, [0.0, 0.0, 4.0, 4.0], [x, y, 4.0, 4.0]);
    tile(draw, [4.0, 0.0, 100.0, 4.0], [x + 4.0, y, w - 8.0, 4.0]);
    tile(draw, [172.0, 0.0, 4.0, 4.0], [x + w - 4.0, y, 4.0, 4.0]);
    tile(draw, [0.0, 4.0, 4.0, 100.0], [x, y + 4.0, 4.0, h - 8.0]);
    tile(draw, [4.0, 4.0, 100.0, 100.0], [x + 4.0, y + 4.0, w - 8.0, h - 8.0]);
    tile(draw, [172.0, 4.0, 4.0, 100.0], [x + w - 4.0, y + 4.0, 4.0, h - 8.0]);
    tile(draw, [0.0, 163.0, 4.0, 4.0], [x, y + h - 4.0, 4.0, 4.0]);
    tile(draw, [4.0, 163.0, 100.0, 4.0], [x + 4.0, y + h - 4.0, w - 8.0, 4.0]);
    tile(draw, [172.0, 163.0, 4.0, 4.0], [x + w - 4.0, y + h - 4.0, 4.0, 4.0]);
}

/// GuiSlot.draw: a one-pixel frame and a repeated 14 x 14 inside, from (201, yoff).
pub fn slot_frame(draw: &mut dyn DrawContext, o: [f32; 2], f: &Frame) {
    let (x, y, w, h, v) = (o[0] + f.x, o[1] + f.y, f.w, f.h, f.yoff);
    if w == 18.0 && h == 18.0 {
        draw.sprite(GUI, [201.0, v, 18.0, 18.0], [x, y, 18.0, 18.0], None);
        return;
    }
    tile(draw, [201.0, v, 1.0, 1.0], [x, y, 1.0, 1.0]);
    tile(draw, [218.0, v, 1.0, 1.0], [x + w - 1.0, y, 1.0, 1.0]);
    tile(draw, [201.0, v + 17.0, 1.0, 1.0], [x, y + h - 1.0, 1.0, 1.0]);
    tile(draw, [218.0, v + 17.0, 1.0, 1.0], [x + w - 1.0, y + h - 1.0, 1.0, 1.0]);
    tile(draw, [202.0, v, 16.0, 1.0], [x + 1.0, y, w - 2.0, 1.0]);
    tile(draw, [202.0, v + 17.0, 16.0, 1.0], [x + 1.0, y + h - 1.0, w - 2.0, 1.0]);
    tile(draw, [201.0, v + 1.0, 1.0, 16.0], [x, y + 1.0, 1.0, h - 2.0]);
    tile(draw, [218.0, v + 1.0, 1.0, 16.0], [x + w - 1.0, y + 1.0, 1.0, h - 2.0]);
    tile(draw, [202.0, v + 1.0, 14.0, 14.0], [x + 1.0, y + 1.0, w - 2.0, h - 2.0]);
}

/// The text of a translation key, the key itself when no language has it.
pub fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

pub fn inside(p: [i32; 2], o: [f32; 2], b: &Btn) -> bool {
    let (x, y) = (p[0] as f32 - o[0], p[1] as f32 - o[1]);
    x >= b.x && y >= b.y && x < b.x + b.w && y < b.y + b.h
}

/// Everything a window draws under its items: the panel, the frames, the icons, the buttons and the labels.
pub fn draw_window(host: &dyn ClientHost, layout: &Layout, title: &str, frame: &MenuScreenFrame<'_>, draw: &mut dyn DrawContext) {
    let o = frame.origin;
    panel(draw, o, layout.width, layout.height);
    for f in &layout.frames {
        slot_frame(draw, o, f);
    }
    for [u, v, x, y, w, h] in &layout.icons {
        draw.sprite(GUI, [*u, *v, *w, *h], [o[0] + x, o[1] + y, *w, *h], None);
    }
    for b in &layout.buttons {
        let hover = inside(frame.pointer, o, b);
        let sprite = if hover { "widget/button_highlighted" } else { "widget/button" };
        draw.gui_nine_slice(sprite, [o[0] + b.x, o[1] + b.y, b.w, b.h], 0xFFFF_FFFF);
        let text = tr(host, b.label);
        let tw = draw.text_width(&text);
        let color = if hover { 0xFFFF_FFA0 } else { 0xFFE0_E0E0 };
        // GuiButton.drawCenteredString(x + width / 2 + 1, y + (height - 8) / 2).
        draw.text(&text, [o[0] + b.x + (b.w / 2.0).floor() + 1.0 - (tw / 2.0).floor(), o[1] + b.y + ((b.h - 8.0) / 2.0).floor()], color, true);
    }
    for l in &layout.labels {
        let text = match &l.text {
            LabelText::Key(k) => tr(host, k),
            LabelText::Title => title.to_owned(),
        };
        let mut x = o[0] + l.x;
        if l.centered {
            x -= (draw.text_width(&text) / 2.0).floor();
        }
        draw.text(&text, [x, o[1] + l.y], 0xFF40_4040, false);
    }
}

/// The MenuScreenLayout for `layout`: our own background and labels, the slots where the layout puts them.
pub fn screen_layout(layout: &Layout) -> MenuScreenLayout {
    MenuScreenLayout {
        width: layout.width,
        height: layout.height,
        slots: layout.slots.iter().map(|p| Some(ScreenSlot { position: *p, no_item_icon: None })).collect(),
        inventory_x: layout.inv[0],
        inventory_y: layout.inv[1],
        title_label: None,
        inventory_label: None,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// The opening bytes (`ModMenuOpen.extra`): the title, a translation key (0) or a custom name (1).
pub fn encode_title(key: Option<&str>, literal: Option<&str>) -> Vec<u8> {
    match (literal, key) {
        (Some(l), _) => {
            let mut v = vec![1];
            v.extend_from_slice(l.as_bytes());
            v
        }
        (None, Some(k)) => {
            let mut v = vec![0];
            v.extend_from_slice(k.as_bytes());
            v
        }
        _ => Vec::new(),
    }
}

pub fn decode_title(host: &dyn ClientHost, extra: &[u8]) -> String {
    match extra.split_first() {
        Some((1, rest)) => String::from_utf8_lossy(rest).into_owned(),
        Some((0, rest)) => tr(host, &String::from_utf8_lossy(rest)),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_windows_match_the_factory() {
        let l = normal(36);
        assert_eq!(l.width, 178.0);
        assert_eq!(l.slots.len(), 36);
        assert_eq!(l.slots[0], [8.0, 17.0]);
        assert_eq!(l.slots[35], [8.0 + 8.0 * 18.0, 17.0 + 3.0 * 18.0]);
        // 4 rows: label at 17 + 72 + 2, inventory at 17 + 72 + 14.
        assert_eq!(l.labels[1].y, 91.0);
        assert_eq!(l.inv, [8.0, 103.0]);
        let big = normal(90);
        assert_eq!(big.width, 15.0 * 18.0 + 16.0);
        assert_eq!(big.inv[0], ((big.width - 162.0) / 2.0).floor());
        assert_eq!(big.slots.len(), 90);
    }

    #[test]
    fn workbench_windows_match_the_factory() {
        let l = workbench(18, false);
        assert_eq!(l.slots.len(), 1 + 9 + 18);
        assert_eq!(l.slots[WB_RESULT], [125.0, 35.0]);
        assert_eq!(l.slots[WB_GRID], [30.0, 17.0]);
        assert_eq!(l.slots[wb_backpack_start(false)], [8.0, 76.0]);
        let s = workbench(9, true);
        assert_eq!(s.slots.len(), 1 + 9 + 9 + 9);
        assert_eq!(s.slots[WB_RECIPES], [116.0, 17.0]);
        assert_eq!(s.slots[WB_RESULT], [80.0, 35.0]);
    }

    #[test]
    fn personal_window_matches_the_factory() {
        let l = personal();
        assert_eq!(l.slots[0], [72.0, 17.0]);
        assert_eq!(l.slots[1], [8.0, 50.0]);
        assert_eq!(l.inv, [8.0, 74.0]);
    }
}
