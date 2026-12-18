//! Drawing and pointer handling on top of a few primitives. No game calls: `Canvas` is the seam.
use crate::motion::{Id, Motion};
use std::collections::VecDeque;

pub const INK: u32 = 0x121117;
pub const NIGHT: u32 = 0x1B1A22;
pub const SLATE: u32 = 0x2D2B38;
pub const DUSK: u32 = 0x3A3746;
pub const LINE: u32 = 0x545064;
pub const ASH: u32 = 0xACA6B8;
pub const SNOW: u32 = 0xF5F0E8;
pub const AMBER: u32 = 0xFFB445;
pub const EMBER: u32 = 0xF0714C;
pub const INKS: [u32; 6] = [SNOW, AMBER, 0x86D6A4, 0x86BDF5, 0xEBA3CE, EMBER];

pub const FIND: &[&str] = &[".###...", "#...#..", "#...#..", "#...#..", ".###...", "....##.", ".....##"];
pub const CROSS: &[&str] = &["#...#", ".#.#.", "..#..", ".#.#.", "#...#"];
pub const UNDO: &[&str] = &["..#....", ".##....", "######.", ".##...#", "..#...#", "...###."];

/// What the game gives us to draw with. Rectangles are `[x, y, w, h]` in GUI pixels, colours ARGB.
pub trait Canvas {
    fn fill(&mut self, rect: [f32; 4], argb: u32);
    fn text(&mut self, text: &str, at: [f32; 2], scale: f32, argb: u32, shadow: bool);
    fn width(&self, text: &str) -> f32;
    /// A square texture of `side` texels, by its path under `textures/`.
    fn texture(&mut self, path: &str, side: i32, rect: [f32; 4], argb: u32);
    /// The player's own item, as the inventory draws it.
    fn gear(&mut self, n: usize, at: [f32; 2], size: f32);
    /// A kind of item the player has or had.
    fn item(&mut self, n: usize, at: [f32; 2], size: f32);
    /// Draw `draw` clipped to `rect`, with a canvas of its own for that part of the picture.
    fn clip(&mut self, rect: [f32; 4], draw: &mut dyn FnMut(&mut dyn Canvas));
    /// Where a point in the world is on screen, unless it is behind the player.
    fn project(&self, at: [f64; 3]) -> Option<[f32; 2]>;
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    [16, 8, 0].into_iter().fold(0, |out, k| {
        let (p, q) = ((a >> k & 255) as f32, (b >> k & 255) as f32);
        out | ((p + (q - p) * t).round() as u32) << k
    })
}
pub fn luma(c: u32) -> f32 {
    ((c >> 16 & 255) as f32 * 0.3 + (c >> 8 & 255) as f32 * 0.59 + (c & 255) as f32 * 0.11) / 255.
}

#[derive(Clone, Copy)]
struct Frame {
    x: f32,
    y: f32,
    scale: f32,
    alpha: f32,
}

/// The mouse. A zone gets it when it was the last zone drawn under it in the frame before.
#[derive(Default)]
pub struct Pointer {
    pub at: [f32; 2],
    pub wheel: f32,
    queue: VecDeque<Button>,
    turned: f32,
    waited: bool,
    seen: [f32; 2],
    older: [f32; 2],
    hot: Id,
    next: Id,
    pub active: Id,
    hit: bool,
    up: bool,
}
enum Button {
    Down([f32; 2]),
    Up([f32; 2]),
}
#[derive(Clone, Copy, Default)]
pub struct Zone {
    pub hover: bool,
    pub held: bool,
    pub hit: bool,
    pub up: bool,
}
pub const AWAY: [f32; 2] = [-999., -999.];
impl Pointer {
    pub fn press(&mut self, at: [f32; 2]) {
        self.queue.push_back(Button::Down(at));
    }
    pub fn release(&mut self, at: [f32; 2]) {
        self.queue.push_back(Button::Up(at));
    }
    pub fn turn(&mut self, steps: f32) {
        self.turned += steps;
    }
    pub fn drop_all(&mut self) {
        *self = Self { at: AWAY, seen: AWAY, ..Self::default() };
    }
    /// A button waits one frame when the mouse has just jumped, so it lands on what is under it and not on
    /// what was under it before. A whole drag that fits in one slow frame still plays out in order.
    pub fn begin(&mut self, at: [f32; 2]) {
        self.at = match self.queue.front() {
            Some(Button::Down(p) | Button::Up(p)) => *p,
            None => at,
        };
        let known = self.at == self.seen;
        let idle = self.queue.is_empty();
        if known && let Some(b) = self.queue.pop_front() {
            match b {
                Button::Down(_) => self.hit = true,
                Button::Up(_) => self.up = true,
            }
        }
        if self.turned != 0. && idle {
            if known || self.waited {
                self.wheel = std::mem::take(&mut self.turned);
            }
            self.waited = !known && !self.waited;
        }
    }
    pub fn end(&mut self) {
        if self.up {
            self.active = 0;
        }
        self.hot = self.next;
        self.next = 0;
        self.older = self.seen;
        self.seen = self.at;
        (self.hit, self.up, self.wheel) = (false, false, 0.);
    }
    /// A press landed this frame and nothing has taken it yet.
    pub fn clicked(&self) -> bool {
        self.hit
    }
    /// Nothing is under the mouse.
    pub fn idle(&self) -> bool {
        self.hot == 0
    }
    /// Now or a frame ago: what is under the mouse is only known the frame after it moved.
    pub fn moved(&self) -> bool {
        self.at != self.seen || self.seen != self.older
    }
    pub fn over(&self, id: Id) -> bool {
        self.hot == id && (self.active == 0 || self.active == id)
    }
}

pub struct Painter<'a> {
    canvas: &'a mut dyn Canvas,
    pub m: &'a mut Motion,
    pub ptr: &'a mut Pointer,
    /// Screen pixels per GUI pixel.
    pub px: f32,
    pub w: f32,
    pub h: f32,
    t: Frame,
    frames: Vec<Frame>,
    clips: Vec<[f32; 4]>,
}

impl<'a> Painter<'a> {
    pub fn new(canvas: &'a mut dyn Canvas, m: &'a mut Motion, ptr: &'a mut Pointer, px: f32, [w, h]: [f32; 2]) -> Self {
        Self { canvas, m, ptr, px, w, h, t: Frame { x: 0., y: 0., scale: 1., alpha: 1. }, frames: Vec::new(), clips: Vec::new() }
    }
    pub fn project(&self, at: [f64; 3]) -> Option<[f32; 2]> {
        self.canvas.project(at).map(|p| p.map(|v| self.snap(v)))
    }
    fn snap(&self, v: f32) -> f32 {
        (v * self.px).round() / self.px
    }
    pub fn push(&mut self, x: f32, y: f32, scale: f32, alpha: f32) {
        self.frames.push(self.t);
        self.t = Frame { x: self.t.x + x * self.t.scale, y: self.t.y + y * self.t.scale, scale: self.t.scale * scale, alpha: self.t.alpha * alpha };
    }
    pub fn shift(&mut self, x: f32, y: f32) {
        self.push(x, y, 1., 1.);
    }
    pub fn pop(&mut self) {
        if let Some(t) = self.frames.pop() {
            self.t = t;
        }
    }
    fn place(&self, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
        let t = self.t;
        let (a, b) = (self.snap(t.x + x * t.scale), self.snap(t.y + y * t.scale));
        let (c, d) = (self.snap(t.x + (x + w) * t.scale), self.snap(t.y + (y + h) * t.scale));
        [a, b, c - a, d - b]
    }
    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32, draw: impl FnOnce(&mut Painter<'_>)) {
        let [x, y, w, h] = self.place(x, y, w, h);
        let mut r = [x, y, x + w.max(0.), y + h.max(0.)];
        if let Some(o) = self.clips.last() {
            r = [r[0].max(o[0]), r[1].max(o[1]), r[2].min(o[2]), r[3].min(o[3])];
        }
        if r[2] <= r[0] || r[3] <= r[1] {
            return;
        }
        let rect = [r[0], r[1], r[2] - r[0], r[3] - r[1]];
        self.clips.push(r);
        let (px, ww, hh, mut t) = (self.px, self.w, self.h, self.t);
        let mut frames = std::mem::take(&mut self.frames);
        let mut clips = std::mem::take(&mut self.clips);
        let (m, ptr) = (&mut *self.m, &mut *self.ptr);
        let canvas = &mut *self.canvas;
        let mut once = Some(draw);
        canvas.clip(rect, &mut |c| {
            let Some(draw) = once.take() else { return };
            let mut inner = Painter { canvas: c, m: &mut *m, ptr: &mut *ptr, px, w: ww, h: hh, t, frames: std::mem::take(&mut frames), clips: std::mem::take(&mut clips) };
            draw(&mut inner);
            frames = std::mem::take(&mut inner.frames);
            clips = std::mem::take(&mut inner.clips);
            t = inner.t;
        });
        self.frames = frames;
        self.clips = clips;
        self.t = t;
        self.clips.pop();
    }
    fn argb(&self, c: u32, a: f32) -> Option<u32> {
        let a = (a * self.t.alpha).clamp(0., 1.);
        (a > 0.016).then(|| ((a * 255.).round() as u32) << 24 | c & 0xFF_FFFF)
    }
    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32, a: f32) {
        let Some(argb) = self.argb(c, a) else { return };
        if w <= 0. || h <= 0. {
            return;
        }
        let mut r = self.place(x, y, w, h);
        r[2] = r[2].max(1. / self.px);
        r[3] = r[3].max(1. / self.px);
        self.canvas.fill(r, argb);
    }
    /// A box with its corner pixels cut: the one corner treatment used anywhere.
    pub fn plate(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32, a: f32) {
        if w < 3. || h < 3. {
            return self.fill(x, y, w, h, c, a);
        }
        self.fill(x + 1., y, w - 2., 1., c, a);
        self.fill(x, y + 1., w, h - 2., c, a);
        self.fill(x + 1., y + h - 1., w - 2., 1., c, a);
    }
    pub fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32, a: f32) {
        self.fill(x + 1., y, w - 2., 1., c, a);
        self.fill(x + 1., y + h - 1., w - 2., 1., c, a);
        self.fill(x, y + 1., 1., h - 2., c, a);
        self.fill(x + w - 1., y + 1., 1., h - 2., c, a);
    }
    pub fn bits(&mut self, x: f32, y: f32, rows: &[&str], c: u32, a: f32) {
        for (j, row) in rows.iter().enumerate() {
            let mut from = None;
            for (i, b) in row.bytes().chain([b'.']).enumerate() {
                match (b, from) {
                    (b'#', None) => from = Some(i),
                    (b'#', _) | (_, None) => {}
                    (_, Some(s)) => {
                        self.fill(x + s as f32, y + j as f32, (i - s) as f32, 1., c, a);
                        from = None;
                    }
                }
            }
        }
    }
    /// The ink of `text`, without the empty column the font puts after it.
    pub fn width(&self, text: &str) -> f32 {
        (self.canvas.width(text) - 1.).max(0.)
    }
    pub fn wrap(&self, text: &str, w: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split(' ') {
            match lines.last_mut() {
                Some(line) if self.width(line) + 4. + self.width(word) <= w => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        lines
    }
    pub fn text(&mut self, text: &str, x: f32, y: f32, c: u32, a: f32) {
        self.text_at(text, x, y, 1., c, a, false);
    }
    pub fn text_sh(&mut self, text: &str, x: f32, y: f32, c: u32, a: f32) {
        self.text_at(text, x, y, 1., c, a, true);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text_at(&mut self, text: &str, x: f32, y: f32, size: f32, c: u32, a: f32, shadow: bool) {
        let Some(argb) = self.argb(c, a).filter(|_| !text.is_empty()) else { return };
        let [x, y, ..] = self.place(x, y, 0., 0.);
        self.canvas.text(text, [x, y], self.t.scale * size, argb, shadow);
    }
    pub fn texture(&mut self, path: &str, side: i32, x: f32, y: f32, size: f32, a: f32, tint: u32) {
        if let Some(argb) = self.argb(tint, a) {
            let r = self.place(x, y, size, size);
            self.canvas.texture(path, side, r, argb);
        }
    }
    /// A feature's icon, 16 pixels square.
    pub fn icon(&mut self, path: &str, x: f32, y: f32, a: f32) {
        if path == "item/potion" {
            self.texture("item/potion_overlay", 16, x, y, 16., a, 0xE5577F);
        }
        self.texture(path, 16, x, y, 16., a, 0xFF_FFFF);
    }
    pub fn gear(&mut self, n: usize, x: f32, y: f32, size: f32) {
        let r = self.place(x, y, size, size);
        self.canvas.gear(n, [r[0], r[1]], size * self.t.scale);
    }
    pub fn item(&mut self, n: usize, x: f32, y: f32, size: f32) {
        let r = self.place(x, y, size, size);
        self.canvas.item(n, [r[0], r[1]], size * self.t.scale);
    }
    /// Whether the mouse is in a box, without claiming it.
    pub fn inside(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let t = self.t;
        let [mx, my] = self.ptr.at;
        let (a, b) = (t.x + x * t.scale, t.y + y * t.scale);
        mx >= a && mx < a + w * t.scale && my >= b && my < b + h * t.scale && self.clips.last().is_none_or(|c| mx >= c[0] && mx < c[2] && my >= c[1] && my < c[3])
    }
    /// The mouse, seen from where drawing is now.
    pub fn local(&self) -> [f32; 2] {
        [(self.ptr.at[0] - self.t.x) / self.t.scale, (self.ptr.at[1] - self.t.y) / self.t.scale]
    }
    pub fn zone(&mut self, id: Id, x: f32, y: f32, w: f32, h: f32) -> Zone {
        let inside = self.inside(x, y, w, h);
        let p = &mut *self.ptr;
        if inside {
            p.next = id;
        }
        let mut z = Zone { hover: inside && p.over(id), held: p.active == id, hit: false, up: false };
        if z.hover && p.hit {
            p.hit = false;
            p.active = id;
            (z.held, z.hit) = (true, true);
        }
        z.up = p.active == id && p.up;
        z
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    /// Records what is drawn; every character is 6 wide, as most of the game's are.
    #[derive(Default)]
    pub struct Paper {
        pub texts: Vec<(String, [f32; 2], u32)>,
        pub fills: Vec<([f32; 4], u32)>,
        pub depth: i32,
    }
    impl Canvas for Paper {
        fn fill(&mut self, rect: [f32; 4], argb: u32) {
            assert!(rect.iter().all(|v| v.is_finite()) && rect[2] > 0. && rect[3] > 0., "{rect:?}");
            self.fills.push((rect, argb));
        }
        fn text(&mut self, text: &str, at: [f32; 2], _: f32, argb: u32, _: bool) {
            self.texts.push((text.to_owned(), at, argb));
        }
        fn width(&self, text: &str) -> f32 {
            text.chars().count() as f32 * 6.
        }
        fn texture(&mut self, _: &str, _: i32, _: [f32; 4], _: u32) {}
        fn gear(&mut self, _: usize, _: [f32; 2], _: f32) {}
        fn item(&mut self, _: usize, _: [f32; 2], _: f32) {}
        fn clip(&mut self, _: [f32; 4], draw: &mut dyn FnMut(&mut dyn Canvas)) {
            self.depth += 1;
            draw(self);
            self.depth -= 1;
        }
        /// Looks along x from -1796.5, 72.6, 799.5 onto 960 by 540.
        fn project(&self, [x, y, z]: [f64; 3]) -> Option<[f32; 2]> {
            let depth = x + 1796.5;
            (depth > 0.1).then(|| [480. + ((z - 799.5) / depth * 400.) as f32, 270. - ((y - 72.6) / depth * 400.) as f32])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::id;
    fn frame(ptr: &mut Pointer, at: [f32; 2]) -> (Zone, Zone) {
        let (mut paper, mut m) = (fake::Paper::default(), Motion::default());
        ptr.begin(at);
        let mut p = Painter::new(&mut paper, &mut m, ptr, 2., [400., 200.]);
        let out = (p.zone(id("a"), 0., 0., 10., 10.), p.zone(id("b"), 20., 0., 10., 10.));
        ptr.end();
        out
    }
    #[test]
    fn a_fast_flick_and_click_lands_where_the_mouse_is() {
        let mut ptr = Pointer::default();
        frame(&mut ptr, [5., 5.]);
        ptr.press([25., 5.]);
        ptr.release([25., 5.]);
        let first = frame(&mut ptr, [25., 5.]);
        assert!(!first.0.hit && !first.1.hit, "waits until it knows what is there");
        let second = frame(&mut ptr, [25., 5.]);
        assert!(!second.0.hit && second.1.hit);
        assert!(frame(&mut ptr, [25., 5.]).1.up);
        assert_eq!(ptr.active, 0);
    }
    #[test]
    fn a_held_zone_keeps_the_mouse() {
        let mut ptr = Pointer::default();
        frame(&mut ptr, [5., 5.]);
        ptr.press([5., 5.]);
        assert!(frame(&mut ptr, [5., 5.]).0.hit);
        let away = frame(&mut ptr, [25., 5.]);
        assert!(away.0.held && !away.1.hover);
        ptr.release([25., 5.]);
        assert!(frame(&mut ptr, [25., 5.]).0.up);
    }
    #[test]
    fn words_wrap() {
        let (mut paper, mut m, mut ptr) = (fake::Paper::default(), Motion::default(), Pointer::default());
        let p = Painter::new(&mut paper, &mut m, &mut ptr, 2., [400., 200.]);
        assert_eq!(p.wrap("one two three", 45.), ["one two", "three"]);
    }
    #[test]
    fn colours_mix() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
        assert_eq!(mix(AMBER, SNOW, 0.), AMBER);
    }
}