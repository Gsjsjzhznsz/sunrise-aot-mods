//! Drawing: the menu, the first-run card and what is on screen. Sizes and timings come from design/app.js.
use super::*;

struct Rows {
    n: f32,
    y: f32,
    t: f32,
    dir: f32,
}
impl Rows {
    /// Lines arrive one after another, from the side the choice came from.
    fn start(&mut self, p: &mut Painter) {
        let t = if p.m.reduced { 1. } else { out_cubic((self.t - self.n * 0.02) / 0.17) };
        self.n += 1.;
        p.push(0., self.y + (1. - t) * 8. * self.dir, 1., t);
    }
    fn end(&mut self, p: &mut Painter, height: f32) {
        p.pop();
        self.y += height;
    }
}
#[derive(Clone, Copy, Default)]
pub(super) struct Look {
    pub(super) icon: bool,
    pub(super) fill: bool,
    pub(super) plain: bool,
}

pub(super) use crate::clock::clock;
pub(super) fn left(ticks: i32) -> String {
    let s = ticks.saturating_add(19) / 20;
    match ticks {
        ..0 => "\u{221e}".into(),
        _ if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        _ => format!("{}:{:02}", s / 60, s % 60),
    }
}
pub(super) fn facing(yaw: f32) -> &'static str {
    ["south", "south-west", "west", "north-west", "north", "north-east", "east", "south-east"][((yaw / 45.).round() as i32).rem_euclid(8) as usize]
}
/// Slides a highlight to `to`; the edge in front leads, so it stretches as it goes.
fn chase(p: &mut Painter, kind: Id, to: f32, size: f32, fast: f32, slow: f32) -> (f32, f32) {
    let ahead = to > p.m.peek(nth(kind, 0)).unwrap_or(to);
    let (a, b) = if ahead { (slow, fast) } else { (fast, slow) };
    (p.m.spring(nth(kind, 0), to, a, 0.82), p.m.spring(nth(kind, 1), to + size, b, 0.82))
}
fn corners(p: &mut Painter, [x, y, w, h]: [f32; 4], c: u32, a: f32) {
    for (cx, cy, right, low) in [(x, y, false, false), (x + w, y, true, false), (x, y + h, false, true), (x + w, y + h, true, true)] {
        p.fill(if right { cx - 5. } else { cx }, if low { cy - 1. } else { cy }, 5., 1., c, a);
        p.fill(if right { cx - 1. } else { cx }, if low { cy - 5. } else { cy + 1. }, 1., 4., c, a);
    }
}
const SKULL: &[&str] = &[".#####.", "#######", "#..#..#", "#######", ".##.##.", ".#.#.#."];
/// A waypoint's diamond, centred, with a light upper half.
fn gem(p: &mut Painter, x: f32, y: f32, c: u32, a: f32, lit: f32) {
    let rows = [1., 3., 5., 7., 5., 3., 1.];
    for (i, n) in rows.into_iter().enumerate() {
        p.fill(x - n / 2. - 0.5, y - 4. + i as f32, n + 1., 2., INK, a * 0.55);
    }
    for (i, n) in rows.into_iter().enumerate() {
        p.fill(x - n / 2., y - 3.5 + i as f32, n, 1., if i < 3 { mix(c, 0xFF_FFFF, 0.35) } else { c }, a);
    }
    p.fill(x - 0.5, y - 0.5, 1., 1., 0xFF_FFFF, lit * a);
}
fn metres(d: f64) -> String {
    format!("{} m", d.round() as i64)
}
fn part(of: Id, what: &str) -> Id {
    nth(of, id(what) as usize)
}

/// Opens along the horizon: a line of light runs out, then sky and ground unfold from it.
struct Unfold {
    id: Id,
    t: f32,
    rect: [f32; 4],
    head: f32,
    split: f32,
    path: [f32; 2],
    time: f32,
}
impl Unfold {
    fn draw(self, p: &mut Painter, body: impl FnOnce(&mut Painter, f32, bool), title: impl FnOnce(&mut Painter, f32)) {
        let Self { id, t, rect: [x, y, w, h], head, split, path, time } = self;
        let (e1, e2) = (out_cubic(t / 0.4), out_cubic((t - 0.18) / 0.82));
        let (hy, hw, cx) = (y + head, w / 2. * e1, x + w / 2.);
        let (top, low) = (hy - head * e2, hy + (h - head) * e2);
        p.zone(id, x, top, w, low - top);
        p.fill(cx - hw + 2., low, hw * 2. - 4., 3., INK, 0.45 * e2);
        let rise = 1. - p.m.spring_from(part(id, "rise"), if e2 > 0.3 { 1. } else { 0. }, 2.4, 0.72, 0.);
        p.clip(cx - hw, top, hw * 2., low - top, |p| {
            p.fill(x, hy, split, h - head - 1., NIGHT, 1.);
            p.fill(x + 1., y + h - 1., split - 1., 1., NIGHT, 1.);
            p.fill(x + split, hy, w - split, h - head - 1., SLATE, 1.);
            p.fill(x + split.max(1.), y + h - 1., w - split.max(1.) - 1., 1., SLATE, 1.);
            p.shift(x, y);
            Sky { w, h: head, split, rise, path, time }.draw(p);
            p.pop();
            p.push(x, y + (1. - e2) * 6., 1., 1.);
            title(p, e2);
            p.pop();
            p.push(x, hy - (1. - e2) * 16., 1., (e2 * 1.6 - 0.5).clamp(0., 1.));
            body(p, h - head, e2 > 0.);
            p.pop();
        });
        p.fill(cx - hw, hy - 1., hw * 2., 1., 0xFFE3A0, 1. - e2);
    }
}

impl App {
    // ---- Controls ------------------------------------------------------------
    pub(super) fn switch(&self, p: &mut Painter, id: Id, x: f32, y: f32, on: bool, z: Zone) {
        let hover = p.m.ease(part(id, "h"), f32::from(u8::from(z.hover)), 24.);
        let t = p.m.spring(part(id, "t"), f32::from(u8::from(on)), 4.6, 0.52);
        let press = p.m.ease(part(id, "p"), f32::from(u8::from(z.held)), 60.);
        switch(p, x, y, on, t, hover, press);
    }
    /// A small text button. Returns its width and whether it was pressed.
    pub(super) fn button(&mut self, p: &mut Painter, id: Id, x: f32, y: f32, label: &str, show: bool, look: Look) -> (f32, bool) {
        let a = p.m.ease(part(id, "v"), f32::from(u8::from(show)), 22.);
        let w = p.width(label) + if look.icon { 22. } else { 12. };
        if a < 0.02 {
            return (w, false);
        }
        let z = if show { p.zone(id, x, y, w, 15.) } else { Zone::default() };
        let h = p.m.ease(part(id, "h"), f32::from(u8::from(z.hover)), 24.);
        p.push(x, y + (1. - a) * 4. + f32::from(u8::from(z.held)), 1., a);
        if look.fill {
            if !z.held {
                p.plate(0., 1., w, 15., 0xB5732A, 1.);
            }
            p.plate(0., 0., w, 15., mix(AMBER, 0xFFD084, h), 1.);
        } else if look.plain {
            p.plate(0., 0., w, 15., mix(DUSK, LINE, h), 1.);
        } else {
            p.plate(0., 0., w, 15., DUSK, h);
        }
        let c = if look.fill { INK } else { mix(ASH, SNOW, h) };
        if look.icon {
            p.bits(6., 4., UNDO, c, 1.);
        }
        p.text(label, if look.icon { 16. } else { 6. }, 4., c, 1.);
        p.pop();
        (w, z.hit)
    }
    pub(super) fn choices(&mut self, p: &mut Painter, rid: Id, right: f32, items: &[&str], f: usize, o: usize) {
        let now = self.doc.val[f][o] as usize;
        let widths: Vec<f32> = items.iter().map(|i| p.width(i) + 12.).collect();
        let w: f32 = widths.iter().sum();
        let mut x = right - w;
        p.plate(x, 0., w, 15., INK, 1.);
        let (a, b) = chase(p, part(rid, "thumb"), widths[..now].iter().sum(), widths[now], 9., 5.5);
        p.plate(x + a + 1., 1., b - a - 2., 13., LINE, 1.);
        for (i, item) in items.iter().enumerate() {
            let cid = nth(rid, i);
            let z = p.zone(cid, x, 0., widths[i], 15.);
            let h = p.m.ease(part(cid, "h"), f32::from(u8::from(z.hover)), 24.);
            let press = p.m.ease(part(cid, "p"), f32::from(u8::from(z.held)), 60.);
            p.text(item, x + 6., 4. + press, mix(if i == now { SNOW } else { ASH }, SNOW, h), 1.);
            if z.hit && i != now {
                self.change(|d| d.val[f][o] = i as i16);
                self.play(Snd::Click);
            }
            x += widths[i];
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn slider(&mut self, p: &mut Painter, rid: Id, right: f32, w: f32, [min, max, step]: [i16; 3], f: usize, o: usize) {
        let (x, cid) = (right - w, nth(rid, 0));
        let z = p.zone(cid, x - 4., 0., w + 8., 15.);
        if z.hit {
            self.before = self.doc;
        }
        let span = f32::from(max - min);
        if z.held {
            let t = ((p.local()[0] - x) / w).clamp(0., 1.);
            let v = min + (t * span / f32::from(step)).round() as i16 * step;
            if v != self.doc.val[f][o] {
                self.doc.val[f][o] = v;
                self.play(Snd::Tick);
                p.m.kick(part(cid, "g"), 5.);
            }
        }
        if z.up {
            self.remember(self.before, self.book.clone());
        }
        let to = f32::from(self.doc.val[f][o] - min) / span;
        let t = p.m.spring(part(cid, "t"), to, if z.held { 14. } else { 7. }, 0.85);
        let g = p.m.spring(part(cid, "g"), if z.held { 1. } else if z.hover { 0.5 } else { 0. }, 7., 0.5);
        let steps = (max - min) / step;
        for i in (0..=steps).filter(|_| steps <= 10) {
            p.fill(x + f32::from(i) / f32::from(steps) * (w - 1.), 11., 1., 1., LINE, 0.9);
        }
        p.fill(x, 6., w, 3., INK, 1.);
        p.fill(x, 6., w * t, 3., AMBER, 1.);
        let (tw, th, cx) = (5. + g, 9. + g * 2., x + (w * t).clamp(1., w - 1.));
        p.fill(cx - tw / 2., 7.5 + th / 2., tw, 1., INK, 0.8);
        p.plate(cx - tw / 2., 7.5 - th / 2., tw, th, SNOW, 1.);
    }
    pub(super) fn inks(&mut self, p: &mut Painter, rid: Id, right: f32, f: usize, o: usize) {
        let (x, now) = (right - INKS.len() as f32 * 14. + 2., self.doc.val[f][o] as usize);
        let ring = p.m.spring(part(rid, "ring"), now as f32, 7., 0.7);
        p.outline(x + ring * 14. - 2., 0., 14., 15., SNOW, 1.);
        for (i, c) in INKS.into_iter().enumerate() {
            let (cid, x) = (nth(rid, i), x + i as f32 * 14.);
            let z = p.zone(cid, x - 2., 0., 14., 15.);
            let h = p.m.spring(part(cid, "h"), f32::from(u8::from(z.hover)), 8., 0.45);
            p.fill(x, 12., 10., 1., INK, 0.7);
            p.plate(x, 2.5 - h * 1.5 + if z.held { 2. } else { 0. }, 10., 10., c, 1.);
            if z.hit && i != now {
                self.change(|d| d.val[f][o] = i as i16);
                self.play(Snd::Click);
                p.m.kick(part(cid, "h"), -18.);
            }
        }
    }
    fn keycap(&mut self, p: &mut Painter, rid: Id, right: f32, k: usize) {
        let asking = self.binding == Some(k);
        let label = if asking { "Press a key".to_owned() } else { self.keys[k].label.clone() };
        let (cid, tw) = (nth(rid, 0), p.width(&label));
        let w = p.m.spring(part(cid, "w"), tw + 14., 7., 0.8);
        let x = right - w;
        let z = p.zone(cid, x, -2., w, 17.);
        let h = p.m.ease(part(cid, "h"), f32::from(u8::from(z.hover)), 24.);
        let down = p.m.spring(part(cid, "d"), f32::from(u8::from(z.held || asking)), 10., 0.55) * 2.;
        p.plate(x, 1., w, 14., INK, 1.);
        p.plate(x, down - 1., w, 14., if asking { AMBER } else { mix(DUSK, LINE, h) }, 1.);
        if !asking {
            p.fill(x + 1., down - 1., w - 2., 1., LINE, 0.9);
        }
        let c = if asking { INK } else { SNOW };
        p.clip(x + 2., -2., w - 4., 19., |p| p.text(&label, x + w / 2. - tw / 2., 2. + down, c, 1.));
        if z.hit {
            self.binding = (!asking).then_some(k);
            self.play(Snd::Click);
        }
    }

    // ---- The menu ----------------------------------------------------------------
    fn scrolled(&mut self, p: &mut Painter, n: usize, w: f32, h: f32, content: f32) -> f32 {
        let max = (content - h).max(0.);
        if p.ptr.wheel != 0. && p.ptr.active == 0 && p.inside(0., 0., w, h) {
            self.scroll[n] -= p.ptr.wheel * 24.;
            p.ptr.wheel = 0.;
            self.bar = 1.;
        }
        self.scroll[n] = self.scroll[n].clamp(0., max);
        p.m.ease(nth(id("scroll"), n), self.scroll[n], 26.)
    }
    /// There whenever something is out of view, brighter while it moves.
    fn scrollbar(&self, p: &mut Painter, w: f32, h: f32, content: f32, scroll: f32) {
        if content - h > 1. {
            let len = h * h / content;
            let y = (scroll / (content - h)).clamp(0., 1.) * (h - len - 4.) + 2.;
            p.fill(w - 3., y, 2., len, LINE, 0.55 + (self.bar * 3.).min(0.45));
        }
    }
    pub(super) fn list(&mut self, p: &mut Painter, w: f32, h: f32) {
        let text = self.query.trim();
        let empty = text.is_empty();
        let (found, bits): (Vec<usize>, [u32; COUNT]) = if empty {
            ((0..COUNT).collect(), [0; COUNT])
        } else {
            let hits = crate::search::search(text, false);
            let mut bits = [0u32; COUNT];
            for h in &hits {
                bits[h.feature] = h.name_bits;
            }
            (hits.iter().map(|h| h.feature).collect(), bits)
        };
        let mut at = [None; COUNT];
        let mut heads: Vec<(&str, f32)> = Vec::new();
        let mut y = 5.;
        for &i in &found {
            let group = FEATURES[i].group;
            if empty && heads.last().is_none_or(|g| g.0 != group) {
                y += if y > 5. { 5. } else { 0. };
                heads.push((group, y));
                y += 12.;
            }
            at[i] = Some(y);
            y += 20.;
        }
        if let Some(t) = self.reveal.take().and_then(|i| at[i]) {
            self.scroll[0] = self.scroll[0].clamp((t + 26. - h).min(t - 18.), t - 18.);
        }
        let scroll = self.scrolled(p, 0, w, h, y + 4.);
        let mut hover = None;
        p.clip(0., 0., w, h, |p| {
            p.shift(0., -scroll);
            let (sel, last) = (at[self.sel], p.m.peek(nth(id("selected"), 0)).unwrap_or(0.));
            let a = p.m.ease(id("selected-a"), f32::from(u8::from(sel.is_some())), 24.);
            let (t, b) = chase(p, id("selected"), sel.unwrap_or(last), 20., 9., 5.2);
            p.fill(5., t, w - 5., b - t, SLATE, a);
            p.fill(4., t + 1., 1., b - t - 2., SLATE, a);
            for (n, f) in FEATURES.iter().enumerate().filter(|(n, f)| *n == 0 || FEATURES[n - 1].group != f.group) {
                let (gid, pos) = (nth(id("group"), n), heads.iter().find(|g| g.0 == f.group).map(|g| g.1));
                let a = p.m.ease(part(gid, "v"), f32::from(u8::from(pos.is_some())), 22.);
                let y = pos.or(p.m.peek(gid)).unwrap_or(0.);
                let y = p.m.spring(gid, y, 6., 0.9);
                p.text(f.group, 9., y + 2., ASH, a * 0.75);
            }
            for (i, f) in FEATURES.iter().enumerate() {
                let (rid, live) = (nth(ROW, i), at[i].is_some());
                let v = p.m.ease(part(rid, "v"), f32::from(u8::from(live)), 24.);
                let y = at[i].or(p.m.peek(part(rid, "y"))).unwrap_or(0.);
                let y = p.m.spring(part(rid, "y"), y, 5.5, 0.85);
                if v < 0.02 {
                    continue;
                }
                p.push(0., y, 1., v);
                let z = if live { p.zone(rid, 4., 0., w - 4., 20.) } else { Zone::default() };
                let sid = part(rid, "switch");
                if z.hover || p.ptr.over(sid) {
                    hover = Some(i);
                }
                let lit = f32::from(u8::from(hover == Some(i) || self.el_hover == Some(i)));
                let e = p.m.ease(part(rid, "h"), lit, 26.);
                let hop = p.m.spring(part(rid, "hop"), lit, 6.5, 0.38);
                let on = p.m.ease(part(rid, "on"), f32::from(u8::from(self.doc.on[i])), 18.);
                let press = p.m.ease(part(rid, "p"), f32::from(u8::from(z.held)), 60.);
                if i != self.sel {
                    p.plate(4., 0., w - 8., 20., SLATE, e * 0.65);
                }
                p.shift(0., press);
                p.fill(11., 18., 10. - hop * 1.5, 1., INK, 0.35 + 0.25 * hop);
                p.icon(f.icon, 8., 2. - hop * 2.2, lerp(0.5, 1., on));
                let c = mix(mix(ASH, SNOW, on), SNOW, e);
                let b = bits[i];
                if b == 0 {
                    p.text(f.name, 29., 6., c, 1.);
                } else {
                    let mut x = 29.;
                    let mut a = 0;
                    while a < f.name.len() {
                        let m = b >> a & 1 == 1;
                        let mut e = a + 1;
                        while e < f.name.len() && (b >> e & 1 == 1) == m {
                            e += 1;
                        }
                        let part = &f.name[a..e];
                        p.text(part, x, 6., if m { AMBER } else { c }, 1.);
                        x += p.width(part) + 1.;
                        a = e;
                    }
                }
                let new = p.m.ease(part(rid, "new"), f32::from(u8::from(self.fresh[i])), 12.);
                p.fill(33. + p.width(f.name), 8., 3., 3., AMBER, new * (0.75 + 0.25 * (p.m.now * 4.).sin()));
                p.pop();
                if !f.fixed {
                    let z = if live { p.zone(sid, w - 32., 1., 30., 18.) } else { Zone::default() };
                    self.switch(p, sid, w - 28., 4.5, self.doc.on[i], z);
                    if z.hit {
                        self.flip(i);
                        self.pick(i);
                    }
                }
                p.pop();
                if z.hit {
                    self.pick(i);
                    self.play(Snd::Click);
                    p.m.kick(part(rid, "hop"), 16.);
                }
            }
            p.pop();
            if found.is_empty() {
                let text = format!("Nothing matches \"{}\". Try \"armor\" or \"time\".", self.query.trim());
                for (i, line) in p.wrap(&text, w - 22.).iter().enumerate() {
                    p.text(line, 11., 12. + i as f32 * 11., ASH, 1.);
                }
            }
        });
        self.bar = (self.bar - p.m.dt * 0.9).max(0.);
        self.scrollbar(p, w, h, y + 4., scroll);
        self.row_hover = hover;
    }
    fn detail(&mut self, p: &mut Painter, world: &World, w: f32, h: f32) {
        let i = self.sel;
        let (f, right, fid) = (&FEATURES[i], w - 12., nth(OPT, i));
        let keys: Vec<usize> = f.opts.iter().filter_map(|o| if let Kind::Key(k) = o.kind { Some(k) } else { None }).filter(|&k| self.keys[k].changed).collect();
        let reset = self.doc.changed(i) || !keys.is_empty();
        let buttons = p.m.spring(id("buttons"), f32::from(u8::from(reset || !self.undo.is_empty())), 6., 0.9);
        let foot = h - 2. - 19. * buttons.clamp(0., 1.);
        let mut rows = Rows { n: 0., y: 10., t: self.sel_t, dir: self.dir };
        let scroll = p.m.ease(nth(id("scroll"), 1), self.scroll[1], 26.);
        p.clip(0., 0., w, foot, |p| {
            p.shift(0., -scroll);
            rows.start(p);
            let z = if f.fixed { Zone::default() } else { p.zone(fid, 8., -4., w - 16., 16.) };
            let e = p.m.ease(part(fid, "h"), f32::from(u8::from(z.hover)), 24.);
            p.text(f.name, 12., 0., SNOW, 1.);
            if !f.fixed {
                let (word, c) = if self.doc.on[i] { ("On", AMBER) } else { ("Off", ASH) };
                p.text(word, right - 26. - p.width(word), 0., mix(c, SNOW, e * 0.4), 1.);
                self.switch(p, part(fid, "switch"), right - 20., -2., self.doc.on[i], z);
                if z.hit {
                    self.flip(i);
                }
            }
            rows.end(p, 15.);
            rows.start(p);
            let lines = p.wrap(f.desc, w - 24.);
            for (n, line) in lines.iter().enumerate() {
                p.text(line, 12., n as f32 * 10., ASH, 1.);
            }
            rows.end(p, lines.len() as f32 * 10. + 9.);
            for (n, o) in f.opts.iter().enumerate() {
                let rid = nth(fid, n + 1);
                match o.kind {
                    Kind::Spots => {
                        self.spot_rows(p, &mut rows, world, w);
                        continue;
                    }
                    Kind::Death => {
                        self.death_rows(p, &mut rows, world, w);
                        continue;
                    }
                    _ => {}
                }
                rows.start(p);
                let height = self.option(p, rid, i, n, o, w);
                rows.end(p, height);
            }
            p.pop();
        });
        // Measured after drawing, so the limit is right from the next frame on.
        self.scrolled(p, 1, w, foot, rows.y + 2.);
        self.scrollbar(p, w, foot, rows.y + 2., scroll);
        if self.button(p, id("undo"), 8., h - 19., "Undo", !self.undo.is_empty(), Look { icon: true, ..Look::default() }).1 {
            self.undo();
        }
        let label = format!("Reset {}", f.name.to_lowercase());
        let x = right + 4. - p.width(&label) - 12.;
        if self.button(p, part(fid, "reset"), x, h - 19., &label, reset, Look::default()).1 {
            self.change(|d| d.reset(i));
            self.acts.extend(keys.into_iter().map(Act::ResetKey));
            self.play(Snd::Off);
        }
    }
    /// One option. The control goes under its label when they do not fit side by side.
    fn option(&mut self, p: &mut Painter, rid: Id, f: usize, n: usize, o: &'static Opt, w: f32) -> f32 {
        let right = w - 12.;
        if matches!(o.kind, Kind::Presets) {
            p.text(o.label, 12., 0., ASH, 1.);
            let mut x = 12.;
            for (k, preset) in PRESETS.iter().enumerate() {
                let (bw, hit) = self.button(p, nth(rid, k), x, 12., preset.name, true, Look { plain: true, ..Look::default() });
                x += bw + 3.;
                if hit {
                    self.start_from(k);
                }
            }
            return 33.;
        }
        let (value, room) = match o.kind {
            Kind::Range { max, unit, .. } => {
                let now = format!("{}{unit}", self.doc.val[f][n]);
                let room = p.width(&format!("{max}{unit}")).max(p.width(&now)) + 8.;
                (now, room)
            }
            _ => (String::new(), 0.),
        };
        let need = match o.kind {
            Kind::Toggle => 20.,
            Kind::Ink => 84.,
            Kind::Key(k) => p.width(&self.keys[k].label) + 14.,
            Kind::Pick(items) => items.iter().map(|i| p.width(i) + 12.).sum(),
            _ => 46. + room,
        };
        let label = p.width(o.label);
        let under = 12. + label + 4. + need > right;
        let z = if matches!(o.kind, Kind::Toggle) { p.zone(rid, 8., -2., w - 16., 18.) } else { Zone::default() };
        let mine = z.hover || p.ptr.active == 0 && p.inside(8., -2., w - 16., if under { 31. } else { 18. }) || p.ptr.active == nth(rid, 0);
        let e = p.m.ease(part(rid, "label"), f32::from(u8::from(mine)), 24.);
        p.text(o.label, 12., if under { 0. } else { 4. }, mix(ASH, SNOW, e), 1.);
        p.shift(0., if under { 12. } else { 0. });
        let edge = if under { 12. + need } else { right };
        match o.kind {
            Kind::Toggle => {
                let on = self.doc.val[f][n] != 0;
                self.switch(p, rid, right - 20., 2., on, z);
                if z.hit {
                    self.change(|d| d.val[f][n] = i16::from(!on));
                    self.play(if on { Snd::Off } else { Snd::On });
                }
            }
            Kind::Pick(items) => self.choices(p, rid, edge, items, f, n),
            Kind::Ink => self.inks(p, rid, edge, f, n),
            Kind::Key(k) => self.keycap(p, rid, edge, k),
            Kind::Range { min, max, step, .. } => {
                let sw = if under { right - room - 14. } else { (right - room - 20. - label).min(80.) };
                let held = p.ptr.active == nth(rid, 0);
                p.text(&value, right - p.width(&value), 4., if held { AMBER } else { SNOW }, 1.);
                self.slider(p, rid, right - room, sw, [min, max, step], f, n);
            }
            Kind::Presets | Kind::Spots | Kind::Death => {}
        }
        p.pop();
        if under { 32. } else { 19. }
    }
    /// Switches flip one after another, so you can see what changed.
    pub(super) fn start_from(&mut self, preset: usize) {
        self.undo.push((self.doc, self.book.clone()));
        self.jobs = (0..COUNT).filter(|&i| self.doc.on[i] != PRESETS[preset].on[i]).enumerate().map(|(n, i)| (n as f32 * 0.06, i, PRESETS[preset].on[i])).collect();
        self.play(Snd::Click);
    }
    pub(super) fn menu(&mut self, p: &mut Painter, world: &World) {
        if self.p <= 0. {
            return;
        }
        let w = (p.w * 0.46).round().clamp(304., 392.).min(p.w - 8.);
        let h = (p.h * 0.54).clamp(190., 256.).round().min(p.h - 16.);
        let (x, y) = (((p.w - w) / 2.).round(), ((p.h - h) / 2. - 8.).round().max(4.));
        let time = world.time.rem_euclid(24000) as f32;
        // Title and body both need the whole menu, one after the other.
        let this = std::cell::RefCell::new(&mut *self);
        let t = this.borrow().p;
        Unfold { id: id("menu"), t, rect: [x, y, w, h], head: HEAD, split: LIST, path: [118., w - 136.], time }.draw(
            p,
            |p, h, _| {
                let mut this = this.borrow_mut();
                this.list(p, LIST, h);
                p.shift(LIST, 0.);
                this.detail(p, world, w - LIST, h);
                p.pop();
            },
            |p, a| this.borrow_mut().title(p, a, w, time),
        );
        let show = f32::from(u8::from(!self.doc.moved && self.query.is_empty()));
        let a = p.m.ease(id("tip"), show, 8.) * (self.p * 3. - 2.).clamp(0., 1.);
        let long = "Drag anything on your screen to move it. Scroll over it to resize.";
        let tip = if p.width(long) > w { "Drag anything on your screen to move it." } else { long };
        p.text_sh(tip, p.w / 2. - p.width(tip) / 2., y + h + 9., SNOW, a);
    }
    fn title(&mut self, p: &mut Painter, a: f32, w: f32, time: f32) {
        let (c, shadow) = sky::ink(time);
        p.text_at("Daybreak", 12., 10., 2., c, a, shadow);
        let (sw, sx) = (112., w - 122.);
        let z = p.zone(id("find"), sx, 9., sw, 17.);
        let h = p.m.ease(id("find-h"), f32::from(u8::from(z.hover || !self.query.is_empty())), 22.);
        p.plate(sx, 9., sw, 17., INK, lerp(0.55, 0.8, h));
        p.bits(sx + 6., 14., FIND, mix(ASH, SNOW, h), a);
        let caret = if p.m.now * 1.8 % 2. < 1.2 || self.typed < 0.4 { a } else { 0. };
        p.clip(sx + 16., 9., sw - 30., 17., |p| {
            let tw = p.width(&self.query);
            let x = sx + 18. - (tw - (sw - 36.)).max(0.);
            if self.query.is_empty() {
                p.text("Search", x, 14., ASH, a);
            } else {
                p.text(&self.query, x, 14., SNOW, a);
            }
            let cx = p.m.spring(id("caret"), if tw > 0. { tw + 1. } else { -2. }, 12., 0.9);
            p.fill(x + cx, 13., 1., 9., AMBER, caret);
        });
        if !self.query.is_empty() {
            let z = p.zone(id("clear"), sx + sw - 15., 9., 15., 17.);
            let h = p.m.ease(id("clear-h"), f32::from(u8::from(z.hover)), 24.);
            p.bits(sx + sw - 11., 15., CROSS, mix(ASH, SNOW, h), a);
            if z.hit {
                self.query.clear();
                self.play(Snd::Click);
            }
        }
    }

    /// The waypoints: click a diamond for its next colour, a name to change it.
    fn spot_rows(&mut self, p: &mut Painter, rows: &mut Rows, world: &World, w: f32) {
        let right = w - 12.;
        if self.book.spots.is_empty() {
            rows.start(p);
            let lines = p.wrap("No waypoints in this world yet. Stand somewhere worth finding again, then mark it.", w - 24.);
            for (n, line) in lines.iter().enumerate() {
                p.text(line, 12., n as f32 * 10., SNOW, 0.85);
            }
            rows.end(p, lines.len() as f32 * 10. + 4.);
        }
        for n in 0..self.book.spots.len() {
            let Some(spot) = self.book.spots.get(n).cloned() else { break };
            let sid = nth(id("spot"), spot.id);
            let naming = self.naming.as_ref().filter(|e| e.0 == spot.id).map(|e| e.1.clone());
            rows.start(p);
            let over = p.ptr.active == 0 && p.inside(8., -2., w - 16., 16.);
            if over {
                self.spot_hover = Some(spot.id);
            }
            let e = p.m.ease(part(sid, "h"), f32::from(u8::from(over && naming.is_none())), 26.);
            let pop = p.m.spring_from(part(sid, "pop"), 1., 5., 0.6, 0.);
            p.shift(0., (1. - pop) * -5.);
            p.plate(8., -2., w - 16., 16., DUSK, e * 0.8);
            let z = p.zone(part(sid, "gem"), 8., -2., 15., 16.);
            let g = p.m.spring(part(sid, "gem-h"), f32::from(u8::from(z.hover)), 8., 0.4);
            gem(p, 16., 6. - g * 1.5, INKS[usize::from(spot.ink) % INKS.len()], 1., e);
            if z.hit {
                self.change_book(|b| b.spots[n].ink = (spot.ink + 1) % INKS.len() as u8);
                self.play(Snd::Click);
                p.m.kick(part(sid, "gem-h"), -16.);
            }
            if let Some(name) = naming {
                let z = p.zone(part(sid, "field"), 22., -2., w - 30., 16.);
                self.kept |= z.hit;
                p.plate(22., -2., w - 30., 16., INK, 1.);
                p.text(&name, 26., 2., SNOW, 1.);
                let caret = if p.m.now * 1.8 % 2. < 1.2 || self.typed < 0.4 { 1. } else { 0. };
                let cx = p.m.spring(part(sid, "caret"), if name.is_empty() { 0. } else { p.width(&name) + 1. }, 12., 0.9);
                p.fill(26. + cx, 1., 1., 9., AMBER, caret);
                if name.is_empty() {
                    p.text(&spot.name, 29., 2., ASH, 0.6);
                }
            } else {
                let cut = right - 48.;
                let z = p.zone(part(sid, "name"), 23., -2., cut - 23., 16.);
                let u = p.m.ease(part(sid, "name-h"), f32::from(u8::from(z.hover)), 26.);
                p.clip(23., -3., cut - 23., 18., |p| {
                    p.text(&spot.name, 26., 2., SNOW, 1.);
                    p.fill(26., 11., p.width(&spot.name) * u, 1., LINE, 1.);
                });
                if z.hit {
                    self.finish_naming();
                    (self.naming, self.kept, self.typed) = (Some((spot.id, spot.name.clone())), true, 0.);
                    self.play(Snd::Click);
                }
                let far = spot.at.distance(world.eye, &world.dimension).map_or_else(|| dimension_name(&spot.at.dimension), |d| if d < 2.5 { "Here".into() } else { metres(d) });
                p.text(&far, right - 4. - p.width(&far), 2., ASH, 1. - e);
                let z = p.zone(part(sid, "remove"), cut, -2., 48., 16.);
                let k = p.m.ease(part(sid, "remove-h"), f32::from(u8::from(z.hover)), 26.);
                p.text("Remove", right - 4. - p.width("Remove"), 2., mix(ASH, EMBER, k), e);
                if z.hit {
                    self.change_book(|b| _ = b.spots.remove(n));
                    self.play(Snd::Off);
                }
            }
            p.pop();
            rows.end(p, 16.);
        }
        rows.start(p);
        if self.button(p, id("mark"), 12., 4., "Mark this spot", true, Look { fill: true, ..Look::default() }).1 {
            self.want_mark = true;
        }
        rows.end(p, 26.);
        self.at_rows(p, rows, w);
    }
    /// One coordinate box. Clicking it puts the caret there.
    fn xyz_field(&mut self, p: &mut Painter, k: usize, x: f32, w: f32, hint: bool) {
        let fid = nth(id("coords"), k);
        let z = p.zone(fid, x, 0., w, 16.);
        let focus = self.xyz_at == Some(k);
        let h = p.m.ease(part(fid, "h"), f32::from(u8::from(z.hover || focus)), 24.);
        let bad = self.xyz_bad(k);
        p.plate(x, 0., w, 16., INK, 1.);
        let edge = if bad { EMBER } else { mix(LINE, AMBER, f32::from(u8::from(focus)) * h) };
        p.outline(x, 0., w, 16., edge, if focus { 1. } else { 0.55 + 0.45 * h });
        let text = self.xyz[k].clone();
        p.clip(x + 2., -2., w - 4., 20., |p| {
            if text.is_empty() {
                if hint {
                    p.text(["X", "Y", "Z"][k], x + 4., 4., ASH, 0.55);
                }
            } else {
                p.text(&text, x + 4., 4., if bad { EMBER } else { SNOW }, 1.);
            }
            if focus {
                let blink = if p.m.now * 1.8 % 2. < 1.2 || self.typed < 0.4 { 1. } else { 0. };
                p.fill(x + 5. + p.width(&text), 3., 1., 10., AMBER, blink);
            }
        });
        if z.hit {
            self.xyz_at = Some(k);
            self.typed = 0.;
            self.play(Snd::Click);
        }
    }
    fn paste_button(&mut self, p: &mut Painter, x: f32, w: f32) {
        let pid = id("paste");
        let z = p.zone(pid, x, 0., w, 16.);
        let h = p.m.ease(part(pid, "h"), f32::from(u8::from(z.hover)), 24.);
        p.plate(x, 1., w, 15., mix(DUSK, LINE, h), 1.);
        p.text("Paste", x + (w - p.width("Paste")) / 2., 4. + f32::from(u8::from(z.held)), mix(ASH, SNOW, h), 1.);
        if z.hit {
            let clip = self.clip.clone();
            if self.paste(clip.as_deref()) { self.play(Snd::Click); } else { self.play(Snd::Off); }
        }
    }
    /// A new waypoint where the numbers say: three boxes, Paste, and Add waypoint.
    fn at_rows(&mut self, p: &mut Painter, rows: &mut Rows, w: f32) {
        let inner = w - 24.;
        let widths = [p.width("000000000") + 8., p.width("000000") + 8., p.width("000000000") + 8.];
        let paste_w = p.width("Paste") + 10.;
        let wide = widths.iter().sum::<f32>() + 4. + paste_w <= inner;
        if wide {
            rows.start(p);
            let mut x = 12.;
            for (k, width) in widths.into_iter().enumerate() {
                self.xyz_field(p, k, x, width, true);
                x += width + 2.;
            }
            self.paste_button(p, x + 2., paste_w);
            rows.end(p, 18.);
            rows.start(p);
            if self.button(p, id("addat"), 12., 4., "Add waypoint", self.xyz_value().is_some(), Look { fill: true, ..Look::default() }).1 {
                self.want_add = true;
            }
            rows.end(p, 26.);
        } else {
            for k in 0..3 {
                rows.start(p);
                p.text(["X", "Y", "Z"][k], 12., 4., ASH, 1.);
                self.xyz_field(p, k, 22., inner - 10., false);
                rows.end(p, 18.);
            }
            rows.start(p);
            self.paste_button(p, 12., paste_w);
            if self.button(p, id("addat"), 16. + paste_w, 4., "Add waypoint", self.xyz_value().is_some(), Look { fill: true, ..Look::default() }).1 {
                self.want_add = true;
            }
            rows.end(p, 26.);
        }
    }
    fn death_rows(&mut self, p: &mut Painter, rows: &mut Rows, world: &World, w: f32) {
        rows.start(p);
        let found = self.death(world).cloned();
        let Some(at) = found else {
            p.text("Nothing to go back for.", 12., 0., SNOW, 0.85);
            rows.end(p, 15.);
            return;
        };
        let [x, y, z] = at.pos;
        let far = at.distance(world.eye, &world.dimension).map_or_else(|| format!("in the {}", dimension_name(&at.dimension)), |d| format!("{} away", metres(d)));
        p.bits(12., 1., SKULL, EMBER, 1.);
        p.text(&format!("{x} {y} {z}"), 24., 0., SNOW, 1.);
        p.text(&far, w - 12. - p.width(&far), 0., ASH, 1.);
        rows.end(p, 13.);
        rows.start(p);
        if self.button(p, id("forget"), 12., 0., "Remove the mark", true, Look { plain: true, ..Look::default() }).1 {
            self.change_book(|b| b.settled = Some(at));
            self.play(Snd::Off);
        }
        rows.end(p, 23.);
    }

    // ---- First run -----------------------------------------------------------------
    pub(super) fn first_run(&mut self, p: &mut Painter, world: &World) {
        if self.wp <= 0. {
            return;
        }
        let w = (p.w - 14.).round().min(340.);
        let cw = (w - 28. - 16.) / 3.;
        let intro = p.wrap("Pick a starting point. Your screen shows what you get.", w - 28.);
        let lines = PRESETS.iter().map(|c| p.wrap(c.desc, cw - 18.).len()).max().unwrap_or(1) as f32;
        let (ch, top) = (52. + lines * 10., 18. + intro.len() as f32 * 10.);
        let h = 40. + top + ch + 12.;
        let (x, y) = (((p.w - w) / 2.).round(), ((p.h - h) / 2. - 10.).round());
        let (t, time) = (self.wp, world.time.rem_euclid(24000) as f32);
        Unfold { id: id("card"), t, rect: [x, y, w, h], head: 40., split: 0., path: [w * 0.7, w - 26.], time }.draw(
            p,
            |p, _, _| {
                for (i, line) in intro.iter().enumerate() {
                    p.text(line, 14., 10. + i as f32 * 10., ASH, 1.);
                }
                for (i, card) in PRESETS.iter().enumerate() {
                    let cid = nth(id("preset"), i);
                    let x = 14. + i as f32 * (cw + 8.);
                    let z = p.zone(cid, x, top, cw, ch + 2.);
                    // A mouse lying still must not fight the arrow keys.
                    if z.hover && p.ptr.moved() && self.preset != i {
                        self.preset = i;
                        self.play(Snd::Tick);
                    }
                    let me = self.preset == i;
                    let lift = p.m.spring(part(cid, "lift"), f32::from(u8::from(me)), 6., 0.5);
                    let a = if p.m.reduced { 1. } else { out_cubic((t - 0.35 - i as f32 * 0.09) / 0.45) };
                    p.push(x, top + (1. - a) * 12., 1., a);
                    p.plate(0., 2., cw, ch + 1., INK, 0.8);
                    p.shift(0., -lift * 3. + if z.held { 3. } else { 0. });
                    p.plate(0., 0., cw, ch, mix(DUSK, LINE, lift * 0.75), 1.);
                    if me {
                        p.outline(0., 0., cw, ch, AMBER, lift.clamp(0., 1.));
                    }
                    let step = ((cw - 32.) / (card.icons.len() - 1) as f32).min(17.);
                    for (n, icon) in card.icons.iter().enumerate() {
                        let up = me && lift > n as f32 * 0.16;
                        let hop = p.m.spring(nth(part(cid, "hop"), n), f32::from(u8::from(up)), 5.5, 0.35);
                        p.icon(icon, 8. + n as f32 * step, 9. - hop * 2., 1.);
                    }
                    p.text(card.name, 9., 34., mix(ASH, SNOW, 0.4 + lift * 0.6), 1.);
                    for (n, line) in p.wrap(card.desc, cw - 18.).iter().enumerate() {
                        p.text(line, 9., 47. + n as f32 * 10., ASH, 1.);
                    }
                    p.pop();
                    p.pop();
                    if z.hit {
                        self.choose(i);
                    }
                }
            },
            |p, a| {
                let (c, shadow) = sky::ink(time);
                p.text_at(sky::greeting(time), 14., 12., 2., c, a, shadow);
            },
        );
    }

    // ---- In the world ------------------------------------------------------------------
    /// Waypoints and the last death, far ones first so near ones stay on top.
    pub(super) fn markers(&mut self, p: &mut Painter, world: &World) {
        let mut all: Vec<(f64, Id, At, String, u32, bool, bool)> = Vec::new();
        for s in &self.book.spots {
            if let Some(d) = s.at.distance(world.eye, &world.dimension) {
                let point = self.spot_hover == Some(s.id) || self.row_hover == Some(SPOTS);
                all.push((d, nth(id("marker"), s.id), s.at.clone(), s.name.clone(), INKS[usize::from(s.ink) % INKS.len()], false, point));
            }
        }
        if let Some((d, at)) = self.death(world).and_then(|at| Some((at.distance(world.eye, &world.dimension)?, at.clone()))) {
            all.push((d, id("grave"), at, "You died here".into(), EMBER, true, self.row_hover == Some(DEATH) || self.sel == DEATH && self.open));
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let middle = [p.w / 2., p.h / 2.];
        // With the menu open you look with the mouse, as long as it is not on something.
        let look = if self.open || self.card { if p.ptr.idle() { p.ptr.at } else { AWAY } } else { middle };
        let place = |p: &Painter, at: &At| {
            let [x, y, z] = at.pos.map(f64::from);
            p.project([x + 0.5, y + 1.3, z + 0.5])
        };
        // Only the one you look at opens, so names never cover each other.
        let off = |q: [f32; 2]| (look[0] - q[0]).hypot(look[1] - q[1]);
        let seen = all.iter().filter(|m| self.shown(if m.5 { DEATH } else { SPOTS }) && m.0 > 2.);
        let aim = seen.filter_map(|m| Some((off(place(p, &m.2)?), m.1))).filter(|m| m.0 < 24.).min_by(|a, b| a.0.total_cmp(&b.0)).map(|m| m.1);
        for (d, mid, at, name, c, grave, point) in all {
            let on = self.shown(if grave { DEATH } else { SPOTS });
            let v = p.m.spring_from(part(mid, "v"), f32::from(u8::from(on)), 4.5, 0.6, 0.);
            let Some([x, y]) = place(p, &at) else { continue };
            // Fades away as you arrive, so it never covers what you came for.
            let a = v.clamp(0., 1.) * ((d - 1.5) / 3.).clamp(0., 1.) as f32;
            if a < 0.02 || x < -200. || x > p.w + 8. || y < -20. || y > p.h + 20. {
                continue;
            }
            let want = point || self.doc.get(SPOTS, "names") == 1 || aim == Some(mid);
            let u = p.m.spring(part(mid, "u"), f32::from(u8::from(want)), 5.5, 0.75);
            let hop = p.m.spring(part(mid, "hop"), if point { 3. } else { 0. }, 5., 0.4);
            let far = metres(d);
            let (nw, fw) = (p.width(&name), p.width(&far));
            let w = nw + fw + 25.;
            p.push(x, y - (1. - v) * 26. - hop, 1., a);
            if u > 0.03 {
                p.clip(-7., -8., 7. + w * u.clamp(0., 1.), 16., |p| {
                    p.plate(-6., -7., w, 14., NIGHT, 0.82);
                    p.text(&name, 8., -3.5, SNOW, u);
                    p.text(&far, 13. + nw, -3.5, ASH, u);
                });
            }
            if grave {
                p.bits(-2.5, -2., SKULL, INK, 0.6);
                p.bits(-3.5, -3., SKULL, c, 1.);
            } else {
                gem(p, 0., 0., c, 1., u);
            }
            p.pop();
        }
    }
    /// Saturation, as a thin bar over the food the game draws.
    pub(super) fn hunger(&mut self, p: &mut Painter, world: &World) {
        let Some(food) = world.food else { return };
        let shown = if self.shown(HUNGER) { 1. } else if self.row_hover == Some(HUNGER) { 0.55 } else { 0. };
        let v = p.m.spring_from(id("hunger"), shown, 5., 0.8, 0.);
        let s = p.m.spring(id("hunger-s"), food.saturation.clamp(0., 20.), 3., 1.);
        if v < 0.02 {
            return;
        }
        let a = v.clamp(0., 1.);
        let (right, y) = (p.w / 2. + 91., p.h - 41.);
        let bar = |s: f32| 81. * s / 20. * a;
        p.fill(right - 81., y, 81., 1., INK, 0.5 * a);
        let gain = food.gain.filter(|_| self.doc.is(HUNGER, "preview"));
        let pulse = 0.35 + 0.35 * (p.m.now * 5.).sin();
        if let Some((level, saturation)) = gain {
            p.fill(right - bar(saturation), y, bar(saturation), 1., AMBER, pulse * a);
            for i in 0..10 {
                let (have, will) = ((food.level - i * 2).clamp(0, 2), (level - i * 2).clamp(0, 2));
                if will > have {
                    let icon = if will == 2 { "gui/sprites/hud/food_full" } else { "gui/sprites/hud/food_half" };
                    p.texture(icon, 9, right - 9. - i as f32 * 8., p.h - 39., 9., pulse * a, 0xFF_FFFF);
                }
            }
        }
        p.fill(right - bar(s), y, bar(s), 1., AMBER, a);
        if self.row_hover == Some(HUNGER) || self.open && self.sel == HUNGER {
            let c = if self.sel == HUNGER { AMBER } else { SNOW };
            corners(p, [right - 84., p.h - 44., 87., 17.], c, a);
        }
    }

    // ---- On screen --------------------------------------------------------------------
    /// Draws what an element says, or only measures it.
    fn content(&self, p: &mut Painter, world: &World, i: usize, c: u32, dry: bool) -> [f32; 2] {
        let d = &self.doc;
        let say = |p: &mut Painter, text: &str, x: f32, y: f32, c: u32, a: f32| {
            if !dry {
                p.text_sh(text, x, y, c, a);
            }
            x + p.width(text)
        };
        match i {
            COORDS => {
                let [x, y, z] = world.pos;
                let mut at = 0.;
                for (name, v) in [("X", x), ("Y", y), ("Z", z)] {
                    say(p, name, at, 0., ASH, 1.);
                    at = say(p, &v.to_string(), at + 9., 0., c, 1.) + 9.;
                }
                let (mut w, mut h) = (at - 9., 8.);
                let mut lines = Vec::new();
                if d.is(COORDS, "biome") {
                    let way = facing(world.yaw);
                    lines.push(world.biome.as_ref().map_or_else(|| format!("Facing {way}"), |b| format!("{b}, facing {way}")));
                }
                if d.is(COORDS, "nether") {
                    match world.dimension.as_str() {
                        "minecraft:overworld" => lines.push(format!("Nether: {}, {}", x.div_euclid(8), z.div_euclid(8))),
                        "minecraft:the_nether" => lines.push(format!("Overworld: {}, {}", x.saturating_mul(8), z.saturating_mul(8))),
                        _ => {}
                    }
                }
                for line in lines {
                    w = w.max(say(p, &line, 0., h + 3., ASH, 1.));
                    h += 11.;
                }
                [w, h]
            }
            CLOCK => {
                let day = (world.time + 1000).rem_euclid(24000) < 14000;
                if !dry {
                    p.fill(0., 1., 6., 6., if day { AMBER } else { 0xC6CFE6 }, 1.);
                    p.fill(1., 2., 4., 4., if day { 0xFFE3A0 } else { 0xE6EBF7 }, 1.);
                }
                let mut w = say(p, &clock(world.time, d.is(CLOCK, "h24")), 11., 0., c, 1.);
                if d.is(CLOCK, "day") {
                    w = say(p, &format!("Day {}", world.time.div_euclid(24000) + 1), w + 8., 0., ASH, 1.);
                }
                [w, 8.]
            }
            COMPASS => {
                const W: f32 = 172.;
                const SEEN: f32 = 80.;
                let marks = d.is(COMPASS, "marks");
                if !dry {
                    // Where a direction is on the strip, and how clear: it fades toward the ends.
                    let spot = |way: f32| {
                        let off = (way - world.yaw + 180.).rem_euclid(360.) - 180.;
                        (W / 2. + off / SEEN * (W / 2. - 4.), 1. - (off.abs() / SEEN).powi(3))
                    };
                    for n in 0..24 {
                        let (x, a) = spot(n as f32 * 15.);
                        if a <= 0. {
                            continue;
                        }
                        match n {
                            0 | 6 | 12 | 18 => {
                                let t = ["S", "W", "N", "E"][n / 6];
                                p.text_sh(t, x - p.width(t) / 2., 0., c, a);
                            }
                            3 | 9 | 15 | 21 => {
                                let t = ["SW", "NW", "NE", "SE"][n / 6];
                                p.text_sh(t, x - p.width(t) / 2., 0., ASH, a * 0.8);
                            }
                            _ => p.fill(x - 0.5, 2., 1., 4., ASH, a * 0.5),
                        }
                    }
                    p.fill(W / 2. - 0.5, 9., 1., if marks { 7. } else { 2. }, AMBER, 1.);
                    let way = |at: &At| {
                        let (x, z) = (f64::from(at.pos[0]) + 0.5 - world.eye[0], f64::from(at.pos[2]) + 0.5 - world.eye[2]);
                        ((-x).atan2(z).to_degrees() as f32, x.hypot(z))
                    };
                    let here = |at: &At| at.dimension == world.dimension;
                    if marks && self.shown(SPOTS) {
                        let mut near: Vec<_> = self.book.spots.iter().filter(|s| here(&s.at)).map(|s| (way(&s.at), s.ink)).filter(|s| s.0.1 > 2.).collect();
                        near.sort_by(|a, b| b.0.1.total_cmp(&a.0.1));
                        for ((way, _), ink) in near {
                            let (x, a) = spot(way);
                            if a > 0. {
                                gem(p, x, 13., INKS[usize::from(ink) % INKS.len()], a, 0.);
                            }
                        }
                    }
                    // The way back to your things stays in view, at the end you should turn to.
                    if marks && self.shown(DEATH) && let Some(at) = self.death(world).filter(|at| here(at)) {
                        let (x, a) = spot(way(at).0);
                        p.bits(x.clamp(4., W - 4.) - 3.5, 10., SKULL, EMBER, a.max(0.6));
                    }
                }
                [W, if marks { 17. } else { 11. }]
            }
            SUPPLIES => {
                // Nothing to count yet: show what it would look like.
                let sample = world.supplies.is_empty() && !d.is(SUPPLIES, "free");
                let mut rows: Vec<(Option<usize>, &str, String, u32)> = Vec::new();
                for s in &world.supplies {
                    rows.push((Some(s.item), "", s.count.to_string(), if s.count == 0 { EMBER } else { c }));
                }
                if sample {
                    rows.extend([(None, "item/arrow", "64".into(), c), (None, "block/torch", "32".into(), c)]);
                }
                if d.is(SUPPLIES, "free") {
                    let (text, c) = if world.free == 0 { ("Full".to_owned(), EMBER) } else { (format!("{} free", world.free), c) };
                    rows.push((None, "item/bundle", text, c));
                }
                let mut w = 0_f32;
                for (n, (item, icon, text, c)) in rows.iter().enumerate() {
                    let y = n as f32 * 17.;
                    w = w.max(21. + p.width(text));
                    if !dry {
                        match item {
                            Some(item) => p.item(*item, 0., y, 16.),
                            None => p.icon(icon, 0., y, 1.),
                        }
                        say(p, text, 21., y + 4., *c, 1.);
                    }
                }
                [w, rows.len() as f32 * 17. - 1.]
            }
            PICKS => {
                let names = d.is(PICKS, "names");
                let stay = f32::from(d.get(PICKS, "stay"));
                let last = self.feed.iter().all(|f| f.age >= stay);
                // Icon, name, count, how much of the line is there, and how far the count hops.
                let mut rows: Vec<(Result<usize, &str>, &str, u32, f32, f32)> = Vec::new();
                for f in &self.feed {
                    // The last ones fold away with the whole list.
                    let v = out_cubic(f.age / 0.18) * if last { 1. } else { 1. - out_cubic((f.age - stay) / 0.3) };
                    rows.push((Ok(f.item), &f.name, f.count, if p.m.reduced { 1. } else { v }, if p.m.reduced { 0. } else { 1. - out_cubic(f.bump / 0.25) }));
                }
                if rows.is_empty() {
                    rows.extend([(Err("block/oak_log"), "Oak Log", 3, 1., 0.), (Err("block/cobblestone"), "Cobblestone", 12, 1., 0.)]);
                }
                let (mut w, mut y) = (0_f32, 0.);
                for (item, name, count, v, hop) in rows {
                    let count = format!("+{count}");
                    let tw = p.width(&count);
                    w = w.max(21. + tw + if names { 5. + p.width(name) } else { 0. });
                    if !dry {
                        p.push((1. - v) * -12., y, 1., v);
                        match item {
                            // Items cannot fade, so they come once the line is nearly there.
                            Ok(n) if v > 0.6 => p.item(n, 0., -hop * 2., 16.),
                            Ok(_) => {}
                            Err(icon) => p.icon(icon, 0., 0., 1.),
                        }
                        say(p, &count, 21., 4. - hop * 2., mix(c, AMBER, hop), 1.);
                        if names {
                            say(p, name, 26. + tw, 4., ASH, 1.);
                        }
                        p.pop();
                    }
                    y += 17. * v;
                }
                if dry {
                    w = p.m.ease(id("picks-w"), w, 22.);
                } else {
                    w = p.m.peek(id("picks-w")).unwrap_or(w);
                }
                [w, (y - 1.).max(0.)]
            }
            SPEED => {
                let mut w = say(p, &world.fps.to_string(), 0., 0., c, 1.);
                w = say(p, "fps", w + 4., 0., ASH, 1.);
                // There is no ping to your own computer.
                if let Some(ping) = world.ping.filter(|_| d.is(SPEED, "ping")) {
                    w = say(p, &ping.to_string(), w + 8., 0., c, 1.);
                    w = say(p, "ms", w + 4., 0., ASH, 1.);
                }
                [w, 8.]
            }
            GEAR => {
                let sample = world.gear.is_empty();
                let rows: Vec<Gear> = if sample { SAMPLE_GEAR.iter().map(|s| s.1).collect() } else { world.gear.clone() };
                let percent = d.get(GEAR, "show") == 1;
                let mut w = 0_f32;
                for (n, g) in rows.iter().enumerate() {
                    let y = n as f32 * 17.;
                    let part = g.left as f32 / g.max.max(1) as f32 * 100.;
                    let text = if percent { format!("{}%", part.ceil()) } else { g.left.to_string() };
                    let widest = if percent { p.width("100%") } else { p.width(&g.max.to_string()) };
                    w = w.max(21. + widest);
                    if !dry {
                        if sample { p.icon(SAMPLE_GEAR[n].0, 0., y, 1.) } else { p.gear(n, 0., y, 16.) }
                        let low = part < f32::from(d.get(GEAR, "warn"));
                        let c = if low { mix(EMBER, 0xFFD0B8, 0.5 + 0.5 * (p.m.now * 5.).sin()) } else { c };
                        say(p, &text, 21., y + 4., c, 1.);
                    }
                }
                [w, rows.len() as f32 * 17. - 1.]
            }
            KEYSTROKES | ATTACK | PACE | LIGHT_LEVEL | USE => crate::hud::content(i, p, world, d, c, dry),
            _ => {
                let sample = [Effect { name: "Speed II".into(), icon: Some("mob_effect/speed".into()), ticks: 1880 }, Effect { name: "Fire Resistance".into(), icon: Some("mob_effect/fire_resistance".into()), ticks: 4200 }];
                let rows = if world.effects.is_empty() { &sample[..] } else { &world.effects[..] };
                // The icons are 18 pixels; this is the size nearest to 9 that keeps them sharp.
                let z = 18. * (p.px * 0.5).round().max(1.) / p.px;
                let w = rows.iter().map(|e| z + 5. + p.width(&e.name) + 8. + p.width(&left(e.ticks)).max(p.width("0:00"))).fold(0., f32::max);
                for (n, e) in rows.iter().enumerate().filter(|_| !dry) {
                    let y = n as f32 * (z + 3.);
                    if let Some(icon) = &e.icon {
                        p.texture(icon, 18, 0., y, z, 1., 0xFF_FFFF);
                    }
                    say(p, &e.name, z + 5., y + z / 2. - 4., c, 1.);
                    let time = left(e.ticks);
                    let soon = e.ticks >= 0 && e.ticks <= i32::from(d.get(EFFECTS, "soon")) * 20;
                    let a = if soon { 0.45 + 0.55 * (p.m.now * 4.).cos().abs() } else { 1. };
                    say(p, &time, w - p.width(&time), y + z / 2. - 4., ASH, a);
                }
                [w, rows.len() as f32 * (z + 3.) - 3.]
            }
        }
    }
    /// What the game itself draws there: effect icons in the top right corner, boss bars at the top.
    fn taken(anchor: [f32; 2], world: &World) -> f32 {
        if anchor == [1., 0.] { world.icons } else if anchor == [0.5, 0.] { world.bars } else { 0. }
    }
    /// Elements hanging on the same corner keep 2 pixels apart, however tall they get. Sizes are last frame's.
    pub(super) fn stack(&self, world: &World) -> [f32; ELEMENTS] {
        let place = &self.doc.place;
        let mut order: Vec<usize> = (0..ELEMENTS).filter(|&i| self.rects[i].is_some() && self.drag != Some(i) && place[i].anchor[1] != 0.5).collect();
        order.sort_by(|&a, &b| place[a].offset[1].total_cmp(&place[b].offset[1]));
        let (mut push, mut placed) = ([0.; ELEMENTS], Vec::<([f32; 2], [f32; 4])>::new());
        for i in order {
            let (Place { anchor, offset: [x, y] }, Some([_, _, w, h])) = (place[i], self.rects[i]) else { continue };
            let mut at = y + Self::taken(anchor, world);
            for &(a, [px, py, pw, ph]) in &placed {
                if a == anchor && x < px + pw && px < x + w && at < py + ph + 2. && py < at + h {
                    at = py + ph + 2.;
                }
            }
            push[i] = at - y;
            placed.push((anchor, [x, at, w, h]));
        }
        push
    }
    pub(super) fn element(&mut self, p: &mut Painter, world: &World, i: usize) {
        let eid = nth(EL, i);
        let d = self.doc;
        let (plate, c) = (d.get(i, "look") == 0, INKS[d.get(i, "ink") as usize]);
        // Whole screen pixels per font pixel at every size, so text stays sharp.
        let scale = [(p.px - 1.).max(1.) / p.px, 1., (p.px + 1.) / p.px][d.get(i, "size") as usize];
        let pad = if plate { 5. } else { 1. };
        let arranging = self.open || self.card;
        let says = match i {
            GEAR => !world.gear.is_empty(),
            EFFECTS => !world.effects.is_empty(),
            SUPPLIES => !world.supplies.is_empty() || d.is(SUPPLIES, "free"),
            PICKS => self.feed.iter().any(|f| f.age < f32::from(d.get(PICKS, "stay"))),
            ATTACK => world.attack < 0.999 || !d.is(ATTACK, "hide"),
            USE => world.item_use.is_some(),
            LIGHT_LEVEL => world.light.is_some(),
            _ => true,
        };
        // Folding away with nothing left to say: the plate stays as it was, without its sample.
        let hovered = self.open && self.row_hover == Some(i);
        let blank = !says && !arranging && (i != PICKS || self.feed.is_empty()) && !hovered;
        let on = self.shown(i) && (says || arranging);
        let v = p.m.spring_from(part(eid, "v"), f32::from(u8::from(on)), 4.6, 0.78, 0.);
        let ghost = p.m.ease(part(eid, "ghost"), f32::from(u8::from(!on && self.open && self.row_hover == Some(i))), 18.);
        if v < 0.02 && ghost < 0.02 && !on {
            self.rects[i] = None;
            return;
        }
        if !blank {
            self.size[i] = self.content(p, world, i, c, true);
        }
        let [cw, ch] = self.size[i];
        let (pw, ph) = (cw + pad * 2., ch + pad * 2.);
        let (w, h) = (pw * scale, ph * scale);
        let Place { anchor: [ax, ay], offset: [ox, oy] } = d.place[i];
        let side = |a: f32, o: f32, size: f32, full: f32| if a == 0. { o } else if a == 1. { full - o - size } else { full / 2. + o - size / 2. };
        let mut tx = side(ax, ox, w, p.w).clamp(0., (p.w - w).max(0.));
        let push = if ay == 1. { -self.push[i] } else { self.push[i] };
        let mut ty = (side(ay, oy, h, p.h) + push).clamp(0., (p.h - h).max(0.));
        let dragged = self.drag == Some(i);
        if dragged {
            [tx, ty] = self.magnet(p, i, [p.ptr.at[0] - self.grab[0], p.ptr.at[1] - self.grab[1]], [w, h]);
        }
        let hz = if dragged { 15. } else { 6.5 };
        let (x, y) = (p.m.spring(part(eid, "x"), tx, hz, 0.8), p.m.spring(part(eid, "y"), ty, hz, 0.8));
        self.rects[i] = on.then_some([x, y, w, h]);
        let edit = self.open && self.p > 0.4 || self.drag.is_some();
        let z = if edit && on { p.zone(eid, x - 2., y - 2., w + 4., h + 4.) } else { Zone::default() };
        if z.hover || dragged {
            self.el_hover = Some(i);
        }
        if z.hit {
            self.before = self.doc;
            self.grab = [p.ptr.at[0] - tx, p.ptr.at[1] - ty];
            self.from = p.ptr.at;
        }
        if z.held && self.drag.is_none() && (p.ptr.at[0] - self.from[0]).hypot(p.ptr.at[1] - self.from[1]) > 3. {
            self.drag = Some(i);
            self.play(Snd::Snap);
        }
        if z.hover && p.ptr.wheel != 0. {
            let n = FEATURES[i].opts.iter().position(|o| o.key == "size").unwrap_or(0);
            let to = (d.val[i][n] + if p.ptr.wheel > 0. { 1 } else { -1 }).clamp(0, 2);
            p.ptr.wheel = 0.;
            if to != d.val[i][n] {
                self.change(|d| d.val[i][n] = to);
                self.play(Snd::Tick);
            }
        }
        if z.up {
            if self.drag.take().is_some() {
                let third = |v: f32, full: f32| if v < full / 3. { 0. } else if v > full * 2. / 3. { 1. } else { 0.5 };
                let anchor = [third(tx + w / 2., p.w), third(ty + h / 2., p.h)];
                self.drop_at(p, i, [tx, ty - Self::taken(anchor, world)], [w, h]);
            } else {
                self.query.clear();
                self.play(Snd::Click);
                p.m.kick(part(nth(ROW, i), "hop"), 16.);
            }
            self.pick(i);
            self.reveal = Some(i);
        }
        let lift = p.m.spring(part(eid, "lift"), f32::from(u8::from(dragged)), 7., 0.6);
        let (alpha, shown) = (v.clamp(0., 1.).max(ghost * 0.55), v.clamp(0., 1.).max(ghost));
        let body = |this: &Self, p: &mut Painter| {
            p.push(x, y - lift * 2., scale, alpha);
            if plate {
                p.plate(1., 1. + lift * 3., pw, ph, INK, 0.5 * lift);
                p.plate(0., 0., pw, ph, NIGHT, 0.78);
            }
            p.shift(pad, pad);
            if !blank {
                this.content(p, world, i, c, false);
            }
            p.pop();
            p.pop();
        };
        if shown > 0.995 {
            body(self, p);
        } else {
            // Unfolds from the edge it hangs on.
            let sw = w * shown;
            p.clip(if ax == 1. { x + w - sw - 8. } else { x - 8. }, y - 10., sw + 16., h + 24., |p| body(self, p));
        }
        let hot = edit && on && (z.hover || dragged || self.row_hover == Some(i));
        let s = p.m.ease(part(eid, "hot"), f32::from(u8::from(hot)), 26.);
        let q = p.m.ease(part(eid, "sel"), f32::from(u8::from(self.open && self.sel == i && (on || ghost > 0.5))), 22.);
        let o = p.m.spring(part(eid, "gap"), if s > 0.5 { 2. } else { 4. }, 8., 0.5);
        corners(p, [x - o, y - o - lift * 2., w + o * 2., h + o * 2.], if q > 0.5 { AMBER } else { SNOW }, s.max(q));
    }
    /// Pulls a dragged box to the screen's edges and middle, and to the other boxes.
    fn magnet(&mut self, p: &Painter, i: usize, at: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        let full = [p.w, p.h];
        let (mut out, old) = (at, self.guide);
        for k in 0..2 {
            let (s, f) = (size[k], full[k]);
            let v = at[k].clamp(INSET, (f - INSET - s).max(INSET));
            let mut lines = vec![(INSET, INSET), (f - INSET - s, f - INSET), (f / 2. - s / 2., f / 2.)];
            for r in self.rects.iter().enumerate().filter(|r| r.0 != i).filter_map(|r| *r.1) {
                let (a, b) = (r[k], r[k] + r[k + 2]);
                lines.extend([(a, a), (b - s, b)]);
                if k == 1 {
                    lines.extend([(b + 2., b + 1.), (a - s - 2., a - 1.)]);
                }
            }
            let near = lines.into_iter().map(|(to, line)| ((v - to).abs(), to, line)).filter(|n| n.0 < 5.).min_by(|a, b| a.0.total_cmp(&b.0));
            out[k] = near.map_or(v, |n| n.1);
            self.guide[k] = near.map(|n| n.2);
            if let Some(line) = self.guide[k] {
                self.guide_at[k] = line;
                if old[k] != Some(line) {
                    self.play(Snd::Snap);
                }
            }
        }
        out
    }
    /// Remembers a place by its nearest corner, edge or middle, so it holds on any window size.
    fn drop_at(&mut self, p: &Painter, i: usize, at: [f32; 2], size: [f32; 2]) {
        let full = [p.w, p.h];
        let mut place = Place { anchor: [0.; 2], offset: [0.; 2] };
        for k in 0..2 {
            let mid = at[k] + size[k] / 2.;
            (place.anchor[k], place.offset[k]) = if mid < full[k] / 3. {
                (0., at[k])
            } else if mid > full[k] * 2. / 3. {
                (1., full[k] - at[k] - size[k])
            } else {
                (0.5, mid - full[k] / 2.)
            };
        }
        self.doc.place[i] = place;
        self.doc.moved = true;
        self.before.moved = true;
        self.remember(self.before, self.book.clone());
        self.guide = [None; 2];
        self.play(Snd::Drop);
    }
    pub(super) fn guides(&mut self, p: &mut Painter) {
        let [mx, my] = p.ptr.at;
        let a = p.m.ease(nth(id("guide"), 0), f32::from(u8::from(self.guide[0].is_some())), 30.);
        let b = p.m.ease(nth(id("guide"), 1), f32::from(u8::from(self.guide[1].is_some())), 30.);
        let (w, h) = (p.w, p.h);
        p.fill(self.guide_at[0] - 0.5, my - my * a, 1., h * a, AMBER, a * 0.8);
        p.fill(mx - mx * b, self.guide_at[1] - 0.5, w * b, 1., AMBER, b * 0.8);
    }
}
