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
struct Look {
    icon: bool,
    fill: bool,
    plain: bool,
}

pub(super) fn clock(time: i64, h24: bool) -> String {
    let minutes = (time + 6000).rem_euclid(24000) * 60 / 1000;
    let (h, m) = (minutes / 60, minutes % 60);
    if h24 { format!("{h}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
}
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
    fn switch(&self, p: &mut Painter, id: Id, x: f32, y: f32, on: bool, z: Zone) {
        let hover = p.m.ease(part(id, "h"), f32::from(u8::from(z.hover)), 24.);
        let t = p.m.spring(part(id, "t"), f32::from(u8::from(on)), 4.6, 0.52);
        let press = p.m.ease(part(id, "p"), f32::from(u8::from(z.held)), 60.);
        switch(p, x, y, on, t, hover, press);
    }
    /// A small text button. Returns its width and whether it was pressed.
    fn button(&mut self, p: &mut Painter, id: Id, x: f32, y: f32, label: &str, show: bool, look: Look) -> (f32, bool) {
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
    fn choices(&mut self, p: &mut Painter, rid: Id, right: f32, items: &[&str], f: usize, o: usize) {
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
    fn slider(&mut self, p: &mut Painter, rid: Id, right: f32, w: f32, [min, max, step]: [i16; 3], f: usize, o: usize) {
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
            self.remember(self.before);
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
    fn inks(&mut self, p: &mut Painter, rid: Id, right: f32, f: usize, o: usize) {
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
    fn keycap(&mut self, p: &mut Painter, rid: Id, right: f32) {
        let label = if self.binding { "Press a key".to_owned() } else { self.key_label.clone() };
        let (cid, tw) = (nth(rid, 0), p.width(&label));
        let w = p.m.spring(part(cid, "w"), tw + 14., 7., 0.8);
        let x = right - w;
        let z = p.zone(cid, x, -2., w, 17.);
        let h = p.m.ease(part(cid, "h"), f32::from(u8::from(z.hover)), 24.);
        let down = p.m.spring(part(cid, "d"), f32::from(u8::from(z.held || self.binding)), 10., 0.55) * 2.;
        p.plate(x, 1., w, 14., INK, 1.);
        p.plate(x, down - 1., w, 14., if self.binding { AMBER } else { mix(DUSK, LINE, h) }, 1.);
        if !self.binding {
            p.fill(x + 1., down - 1., w - 2., 1., LINE, 0.9);
        }
        let c = if self.binding { INK } else { SNOW };
        p.clip(x + 2., -2., w - 4., 19., |p| p.text(&label, x + w / 2. - tw / 2., 2. + down, c, 1.));
        if z.hit {
            self.binding = !self.binding;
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
    fn list(&mut self, p: &mut Painter, w: f32, h: f32) {
        let query = self.query.trim().to_lowercase();
        let found = find(&query);
        let mut at = [None; COUNT];
        let mut heads: Vec<(&str, f32)> = Vec::new();
        let mut y = 5.;
        for &i in &found {
            let group = FEATURES[i].group;
            if query.is_empty() && heads.last().is_none_or(|g| g.0 != group) {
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
                match f.name.to_lowercase().find(&query).filter(|_| !query.is_empty()) {
                    Some(s) => {
                        let mut x = 29.;
                        for (t, c) in [(&f.name[..s], c), (&f.name[s..s + query.len()], AMBER), (&f.name[s + query.len()..], c)] {
                            p.text(t, x, 6., c, 1.);
                            x += if t.is_empty() { 0. } else { p.width(t) + 1. };
                        }
                    }
                    None => p.text(f.name, 29., 6., c, 1.),
                }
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
    fn detail(&mut self, p: &mut Painter, w: f32, h: f32) {
        let i = self.sel;
        let (f, right, fid) = (&FEATURES[i], w - 12., nth(OPT, i));
        let reset = self.doc.changed(i) || (i == SETTINGS && self.key_changed);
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
            if i == SETTINGS && self.key_changed {
                self.acts.push(Act::ResetKey);
            }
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
            Kind::MenuKey => p.width(&self.key_label) + 14.,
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
            Kind::MenuKey => self.keycap(p, rid, edge),
            Kind::Range { min, max, step, .. } => {
                let sw = if under { right - room - 14. } else { (right - room - 20. - label).min(80.) };
                let held = p.ptr.active == nth(rid, 0);
                p.text(&value, right - p.width(&value), 4., if held { AMBER } else { SNOW }, 1.);
                self.slider(p, rid, right - room, sw, [min, max, step], f, n);
            }
            Kind::Presets => {}
        }
        p.pop();
        if under { 32. } else { 19. }
    }
    /// Switches flip one after another, so you can see what changed.
    pub(super) fn start_from(&mut self, preset: usize) {
        self.undo.push(self.doc);
        self.jobs = (0..COUNT).filter(|&i| self.doc.on[i] != PRESETS[preset].on[i]).enumerate().map(|(n, i)| (n as f32 * 0.06, i, PRESETS[preset].on[i])).collect();
        self.play(Snd::Click);
    }
    pub(super) fn menu(&mut self, p: &mut Painter, world: &World) {
        if self.p <= 0. {
            return;
        }
        let w = (p.w * 0.46).round().clamp(304., 392.).min(p.w - 8.);
        let h = (p.h * 0.54).clamp(190., 236.).round().min(p.h - 16.);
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
                this.detail(p, w - LIST, h);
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
    /// Elements hanging on the same corner keep 2 pixels apart, however tall they get. Sizes are last frame's.
    pub(super) fn stack(&self, icons: f32) -> [f32; ELEMENTS] {
        let place = &self.doc.place;
        let mut order: Vec<usize> = (0..ELEMENTS).filter(|&i| self.rects[i].is_some() && self.drag != Some(i) && place[i].anchor[1] != 0.5).collect();
        order.sort_by(|&a, &b| place[a].offset[1].total_cmp(&place[b].offset[1]));
        let (mut push, mut placed) = ([0.; ELEMENTS], Vec::<([f32; 2], [f32; 4])>::new());
        for i in order {
            let (Place { anchor, offset: [x, y] }, Some([_, _, w, h])) = (place[i], self.rects[i]) else { continue };
            // The game's own effect icons sit in the top right corner.
            let mut at = y + if anchor == [1., 0.] { icons } else { 0. };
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
            _ => true,
        };
        let on = self.shown(i) && (says || arranging);
        let v = p.m.spring_from(part(eid, "v"), f32::from(u8::from(on)), 4.6, 0.78, 0.);
        let ghost = p.m.ease(part(eid, "ghost"), f32::from(u8::from(!on && self.open && self.row_hover == Some(i))), 18.);
        if v < 0.02 && ghost < 0.02 && !on {
            self.rects[i] = None;
            return;
        }
        let [cw, ch] = self.content(p, world, i, c, true);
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
                self.drop_at(p, i, [tx, ty - if tx + w / 2. > p.w * 2. / 3. && ty + h / 2. < p.h / 3. { world.icons } else { 0. }], [w, h]);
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
            this.content(p, world, i, c, false);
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
        self.remember(self.before);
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
