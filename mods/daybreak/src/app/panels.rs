//! The floating ClickGUI: draggable panels over one sky, the search bar, and what a click feels like.
//! Sizes, springs and sounds follow design/clickgui.js, which the user approved as the mockup.
use super::*;
use crate::features::{PANEL_COUNT, PANELS, panel_of};
use crate::search::Hit;
use crate::sound::Cue;
use super::view::Look;

// ==== Palette and pixel art =========================================================================
const GLOW: u32 = 0xFFE3A0;
const STAR: u32 = 0xDDE3FF;
const CHEV: [(f32, f32); 5] = [(-1., -2.), (0., -1.), (1., 0.), (0., 1.), (-1., 2.)];
const SKULL: &[&str] = &[".#####.", "#######", "#..#..#", "#######", ".##.##.", ".#.#.#."];

// ==== Layout (GUI px) ===============================================================================
pub(super) const PW: f32 = 160.;
const HEAD_H: f32 = 19.;
const ROW_H: f32 = 20.;
const GAP: f32 = 8.;
const MARGIN: f32 = 6.;
const TOP: f32 = 34.;
const PAD_T: f32 = 2.;
const PAD_B: f32 = 3.;
const LX: f32 = 10.;
const RX: f32 = PW - 10.;
const BODY_A: f32 = 0.93;
const SEARCH_W: f32 = 180.;
const SNAP: f32 = 5.;
const SWEEP_A: [f32; 3] = [0.13, 0.08, 0.3];

// ==== Motion ==========================================================================================
const MO_PANEL: (f32, f32) = (7., 0.82);
const MO_DRAG: (f32, f32) = (20., 0.9);
const MO_LIFT: (f32, f32) = (7., 0.6);
const MO_RECOIL: (f32, f32) = (6., 0.42);
const RECOIL_KICK: f32 = 34.;
const DROP_KICK: f32 = 26.;
const MO_APPEAR: (f32, f32) = (4.4, 0.6);
const MO_VANISH: (f32, f32) = (9., 1.);
const APPEAR_DROP: f32 = 10.;
const STAGGER: f32 = 0.04;
const CLOSE_STAGGER: f32 = 0.02;
const MO_FOLD: (f32, f32) = (4.5, 1.);
const MO_UNDERLINE: (f32, f32) = (6., 0.8);
const HEAD_HOVER: f32 = 22.;
const LEAD: f32 = 9.;
const TRAIL: f32 = 5.;
const CHASE_Z: f32 = 0.82;
const HL_FADE: f32 = 24.;
const MO_HOP: (f32, f32) = (6.5, 0.38);
const HOVER: f32 = 26.;
const PRESS: f32 = 60.;
const MO_SWEEP_ON: (f32, f32) = (2.3, 0.92);
const MO_SWEEP_OFF: (f32, f32) = (2.9, 1.);
const MO_BAR: (f32, f32) = (4., 0.55);
const ON_TINT: f32 = 18.;
const ROW_KICK: f32 = 80.;
const MO_ROW_RECOIL: (f32, f32) = (9., 0.4);
const MO_EXPAND: (f32, f32) = (3.8, 1.);
const WAVE_SPREAD: f32 = 0.4;
const WAVE_LEN: f32 = 0.6;
const WAVE_DROP: f32 = 3.;
const VIS: f32 = 16.;
const DIM: f32 = 14.;
const CLOTH: (f32, f32) = (12., 0.5);
const CLOTH_STEP: f32 = 1.3;
const CLOTH_MAX: f32 = 7.;
const SCROLL: f32 = 26.;
const FLASH: f32 = 5.;
const MO_SEARCH: (f32, f32) = (5., 0.8);
const MO_CARET: (f32, f32) = (12., 0.9);
const SPARKS_ON: usize = 12;
const SPARKS_OFF: usize = 8;
const SPARK_SPEED: (f32, f32) = (55., 135.);
const GRAVITY: f32 = 420.;
const SEED0: u32 = 7;

// ==== Transient state of the floating menu =============================================================
#[derive(Clone, Copy, Default)]
pub struct Drag {
    pub panel: usize,
    pub gx: f32,
    pub gy: f32,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Copy, Default)]
pub struct Press {
    pub panel: usize,
    pub x0: f32,
    pub y0: f32,
    pub gx: f32,
    pub gy: f32,
}
#[derive(Clone, Copy)]
pub struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    t: f32,
    life: f32,
    sz: f32,
    c: u32,
    a: f32,
}

pub struct Gui {
    pub ot: f32,
    pub ct: f32,
    pub drag: Option<Drag>,
    pub press: Option<Press>,
    pub ox: [f32; COUNT],
    pub sc: [f32; PANEL_COUNT],
    pub bar: [f32; PANEL_COUNT],
    pub sparks: Vec<Spark>,
    pub rpress: bool,
    pub rdelay: u8,
    pub kbd: bool,
    pub see: Option<usize>,
    pub seed: u32,
    pub match_q: String,
    pub hits: [Option<Hit>; COUNT],
    pub rects: [Option<[f32; 4]>; PANEL_COUNT],
    pub rows: [Option<[f32; 3]>; COUNT],
    pub want: [f32; PANEL_COUNT],
    pub d: [f32; PANEL_COUNT],
    pub cap: [f32; PANEL_COUNT],
    pub content: [f32; PANEL_COUNT],
    pub hl: [Option<usize>; PANEL_COUNT],
    pub hover_next: Option<usize>,
    pub spot_next: Option<usize>,
    pub hover_last: Option<usize>,
    pub hover_at: f32,
    pub gx: Option<f32>,
    pub gy: Option<f32>,
    pub gxl: f32,
    pub gyl: f32,
    pub xyz_kept: bool,
    pub bind_kept: bool,
    pub kicks: Vec<(Id, f32)>,
    pub jumps: Vec<(Id, f32)>,
    pub w: f32,
    pub h: f32,
    pub eye: [f64; 3],
    pub dim: String,
}
impl Default for Gui {
    fn default() -> Self {
        Self {
            ot: 0., ct: 0., drag: None, press: None, ox: [PW / 2.; COUNT], sc: [0.; PANEL_COUNT], bar: [0.; PANEL_COUNT], sparks: Vec::new(), rpress: false, rdelay: 0, kbd: false, see: None, seed: SEED0,
            match_q: String::new(), hits: std::array::from_fn(|_| None), rects: [None; PANEL_COUNT], rows: [None; COUNT], want: [0.; PANEL_COUNT], d: [0.; PANEL_COUNT], cap: [0.; PANEL_COUNT],
            content: [0.; PANEL_COUNT], hl: [None; PANEL_COUNT], hover_next: None, spot_next: None, hover_last: None, hover_at: 0., gx: None, gy: None, gxl: 0., gyl: 0., xyz_kept: false, bind_kept: false,
            kicks: Vec::new(), jumps: Vec::new(), w: 960., h: 540., eye: [0.; 3], dim: String::new(),
        }
    }
}
impl Gui {
    fn rnd(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(0x6D2B_79F5);
        let mut t = self.seed;
        t = (t ^ (t >> 15)).wrapping_mul(1 | t);
        t ^= t.wrapping_add(t.wrapping_mul(0x21));
        ((t ^ (t >> 7)) & 0xFF_FFFF) as f32 / 16_777_216.
    }
    pub fn clear(&mut self) {
        self.ot = 0.;
        self.ct = 0.;
        self.drag = None;
        self.press = None;
        self.kbd = false;
        self.rpress = false;
        self.rdelay = 0;
        self.sparks.clear();
        self.kicks.clear();
        self.jumps.clear();
        self.see = None;
        self.sc = [0.; PANEL_COUNT];
        self.bar = [0.; PANEL_COUNT];
        self.gx = None;
        self.gy = None;
    }
}

// ==== Rows and drawer lines =============================================================================
struct Row {
    f: usize,
    y: f32,
    vis: f32,
    ex: f32,
    dh: f32,
    lines: Vec<Item>,
    only: Option<u32>,
}
struct Item {
    h: f32,
    ln: Ln,
}
enum Ln {
    On,
    Desc(Vec<String>),
    Opt { o: usize, bits: u32 },
    Presets,
    Note(Vec<String>),
    SpotRow(usize),
    MarkSpot,
    Xyz(usize),
    PasteAdd,
    DeathInfo { text: String, far: String },
    Forget(At),
    Footer { undo: bool, reset: bool, label: String },
}

fn part(of: Id, what: &str) -> Id {
    nth(of, id(what) as usize)
}
fn pid(pi: usize, what: &str) -> Id {
    nth(nth(id("panel"), pi), id(what) as usize)
}
fn natural(pi: usize) -> f32 {
    PAD_T + PANELS[pi].ids.len() as f32 * ROW_H + PAD_B
}
fn hill(i: f32, a: f32, b: f32) -> f32 {
    (i * a + b).sin() * 1.8 + (i * a * 2.3 + b * 3.).sin() * 1.1
}
fn metres(d: f64) -> String {
    format!("{} m", d.round() as i64)
}
/// Some letters of s lit amber, with a faint underline: the search's matches.
fn lit(p: &mut Painter, s: &str, x: f32, y: f32, c: u32, a: f32, bits: u32) {
    if bits == 0 {
        p.text(s, x, y, c, a);
        return;
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let m = bits >> i & 1 == 1;
        let mut j = i + 1;
        while j < bytes.len() && (bits >> j & 1 == 1) == m {
            j += 1;
        }
        let text = &s[i..j];
        let px = x + if i > 0 { p.width(&s[..i]) + 1. } else { 0. };
        p.text(text, px, y, if m { AMBER } else { c }, a);
        if m && text.trim().len() > 0 {
            p.fill(px, y + 9., p.width(text), 1., AMBER, 0.5 * a);
        }
        i = j;
    }
}
fn chev(p: &mut Painter, cx: f32, cy: f32, turn: f32, c: u32, a: f32) {
    let (si, co) = (turn * std::f32::consts::FRAC_PI_2).sin_cos();
    for (dx, dy) in CHEV {
        p.fill(cx + dx * co - dy * si - 0.5, cy + dx * si + dy * co - 0.5, 1., 1., c, a);
    }
}
fn gem(p: &mut Painter, x: f32, y: f32, c: u32, a: f32, lit: f32) {
    let rows = [1., 3., 5., 7., 5., 3., 1.];
    for (i, n) in rows.into_iter().enumerate() {
        p.fill(x - n / 2. - 0.5, y - 4. + i as f32, n + 1., 2., INK, a * 0.55);
    }
    for (i, n) in rows.into_iter().enumerate() {
        p.fill(x - n / 2., y - 3.5 + i as f32, n, 1., if i < 3 { mix(c, 0xFFFFFF, 0.35) } else { c }, a);
    }
    p.fill(x - 0.5, y - 0.5, 1., 1., 0xFFFFFF, lit * a);
}

impl App {
    pub(super) fn floating_cue(&mut self, c: Cue, pitch: f32) {
        self.cues.push((c, pitch));
    }

    // ---- State and layout ----------------------------------------------------------------------------
    fn ensure_hits(&mut self) {
        let q = self.query.trim().to_lowercase();
        if q == self.gui.match_q {
            return;
        }
        self.gui.match_q = q.clone();
        self.gui.hits = std::array::from_fn(|_| None);
        if q.is_empty() {
            return;
        }
        for h in crate::search::search(&q, true) {
            self.gui.hits[h.feature] = Some(h.clone());
        }
    }
    fn hit(&self, f: usize) -> Option<&Hit> {
        self.gui.hits[f].as_ref()
    }
    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }
    fn best_hit(&self) -> Option<usize> {
        let mut best: Option<(usize, i32)> = None;
        for i in 0..COUNT {
            if let Some(h) = &self.gui.hits[i] && best.is_none_or(|b| h.score > b.1) {
                best = Some((i, h.score));
            }
        }
        best.map(|b| b.0)
    }
    /// Where an unplaced panel sits in the default grid, and whether its body should start folded to fit.
    fn grid_pos(pi: usize, w: f32, h: f32) -> (f32, f32, bool) {
        let n = PANEL_COUNT;
        let fit = (((w - 2. * MARGIN + GAP) / (PW + GAP)).floor().max(1.) as usize).clamp(1, n);
        let rows = n.div_ceil(fit);
        let cols = n.div_ceil(rows);
        let x0 = ((w - (cols as f32 * PW + (cols as f32 - 1.) * GAP)) / 2.).round();
        let mut y = TOP;
        for r in 0..rows {
            let mut tall: f32 = 0.;
            for c in 0..cols {
                let i = r * cols + c;
                if i >= n {
                    break;
                }
                let nat = natural(i);
                if i == pi {
                    let fold = y + HEAD_H + nat.min(ROW_H * 3. + 4.) > h - MARGIN;
                    return (x0 + c as f32 * (PW + GAP), y, fold);
                }
                tall = tall.max(HEAD_H + nat);
            }
            y += tall + GAP;
        }
        (0., TOP, false)
    }
    /// A panel's target position now, and whether it is folded.
    fn panel_pos(&self, pi: usize, w: f32, h: f32) -> (f32, f32, bool) {
        let pane = self.doc.panes[pi];
        if pane.placed {
            (pane.x.clamp(0., (w - PW).max(0.)), pane.y.clamp(0., (h - HEAD_H).max(0.)), pane.folded)
        } else {
            let (x, y, fold) = Self::grid_pos(pi, w, h);
            (x, y, fold || pane.folded)
        }
    }
    /// Makes a panel real where it currently sits and opens its body.
    fn show_panel(&mut self, pi: usize) {
        let (x, y, _) = self.panel_pos(pi, self.gui.w, self.gui.h);
        let pane = &mut self.doc.panes[pi];
        if !pane.placed {
            pane.placed = true;
            pane.x = x;
            pane.y = y;
        }
        pane.folded = false;
    }
    fn arrange(&mut self, w: f32, h: f32) {
        let order = self.doc.order;
        let dragged = self.gui.drag.map(|d| d.panel);
        let mut list: Vec<usize> = (0..PANEL_COUNT).map(|s| order[s] as usize).filter(|&i| Some(i) != dragged).collect();
        let pos: Vec<(f32, f32)> = (0..PANEL_COUNT).map(|i| {
            let (x, y, _) = self.panel_pos(i, w, h);
            (x, y)
        }).collect();
        list.sort_by(|&a, &b| pos[a].1.total_cmp(&pos[b].1));
        let want = self.gui.want;
        for n in 0..list.len() {
            let a = list[n];
            let mut y = pos[a].1;
            for &b in &list[..n] {
                if pos[a].0 < pos[b].0 + PW && pos[a].0 + PW > pos[b].0 {
                    y = y.max(self.gui.d[b] + HEAD_H + want[b] + GAP);
                }
            }
            self.gui.d[a] = y.min((h - MARGIN - HEAD_H).max(pos[a].1));
        }
        for n in 0..list.len() {
            let a = list[n];
            let mut lim = h - MARGIN - self.gui.d[a] - HEAD_H;
            for &b in &list[..n] {
                if pos[a].0 < pos[b].0 + PW && pos[a].0 + PW > pos[b].0 && self.gui.d[b] > self.gui.d[a] + HEAD_H / 2. {
                    lim = lim.min(self.gui.d[b] - GAP - self.gui.d[a] - HEAD_H);
                }
            }
            self.gui.cap[a] = lim.max(0.);
        }
        if let Some(d) = self.gui.drag {
            self.gui.d[d.panel] = d.y;
            self.gui.cap[d.panel] = (h - MARGIN - d.y - HEAD_H).max(0.);
        }
    }
    fn pmagnet(&mut self, pi: usize, x: f32, y: f32, h: f32, w_scr: f32, h_scr: f32) -> [f32; 2] {
        let mut cx: Vec<(f32, f32)> = vec![(MARGIN, MARGIN), (w_scr - MARGIN - PW, w_scr - MARGIN), (w_scr / 2. - PW / 2., w_scr / 2.)];
        let mut cy: Vec<(f32, f32)> = vec![(MARGIN, MARGIN), (TOP, TOP), (h_scr - MARGIN - h, h_scr - MARGIN), (h_scr / 2. - h / 2., h_scr / 2.)];
        let order = self.doc.order;
        for slot in 0..PANEL_COUNT {
            let o = order[slot] as usize;
            if o == pi {
                continue;
            }
            let Some(r) = self.gui.rects[o] else { continue };
            let (a, b, hb) = (r[0], r[1], r[3]);
            cx.extend([(a, a), (a + PW + GAP, a + PW + GAP / 2.), (a - GAP - PW, a - GAP / 2.)]);
            cy.extend([(b, b), (b + hb + GAP, b + hb + GAP / 2.), (b + hb / 2. - h / 2., b + hb / 2.), (b - h - GAP, b - GAP / 2.)]);
        }
        let pick_best = |v: f32, list: &[(f32, f32)]| -> Option<(f32, f32)> {
            let mut r: Option<(f32, f32, f32)> = None;
            for &(p, g) in list {
                let d = (v - p).abs();
                if d < SNAP && r.is_none_or(|q| d < q.2) {
                    r = Some((p, g, d));
                }
            }
            r.map(|q| (q.0, q.1))
        };
        let a = pick_best(x, &cx);
        let b = pick_best(y, &cy);
        if (a.is_some_and(|a| Some(a.1) != self.gui.gx)) || (b.is_some_and(|b| Some(b.1) != self.gui.gy)) {
            self.play(Snd::Snap);
        }
        self.gui.gx = a.map(|a| a.1);
        self.gui.gy = b.map(|b| b.1);
        if let Some(a) = a {
            self.gui.gxl = a.1;
        }
        if let Some(b) = b {
            self.gui.gyl = b.1;
        }
        [(a.map_or(x, |a| a.0)).clamp(0., (w_scr - PW).max(0.)), (b.map_or(y, |b| b.0)).clamp(0., (h_scr - HEAD_H).max(0.))]
    }
    fn fguides(&mut self, p: &mut Painter) {
        let a = p.m.ease(id("fga"), f32::from(u8::from(self.gui.gx.is_some())), 30.);
        let b = p.m.ease(id("fgb"), f32::from(u8::from(self.gui.gy.is_some())), 30.);
        if a > 0.02 {
            p.fill(self.gui.gxl - 0.5, 0., 1., p.h, AMBER, a * 0.8);
        }
        if b > 0.02 {
            p.fill(0., self.gui.gyl - 0.5, p.w, 1., AMBER, b * 0.8);
        }
    }

    // ---- What a toggle does ----------------------------------------------------------------------------
    fn sparks(&mut self, x: f32, y: f32, on: bool) {
        if self.reduced() {
            return;
        }
        let n = if on { SPARKS_ON } else { SPARKS_OFF };
        for i in 0..n {
            let a = -std::f32::consts::PI * (0.08 + 0.84 * self.gui.rnd());
            let r = self.gui.rnd();
            let sp = lerp(SPARK_SPEED.0, SPARK_SPEED.1, r) * if on { 1. } else { 0.7 };
            let life = lerp(0.35, 0.45, self.gui.rnd());
            let sz = if self.gui.rnd() < 0.45 { 2. } else { 1.5 };
            let (c, al) = if on {
                (match i % 4 {
                    0 => AMBER,
                    1 => GLOW,
                    2 => AMBER,
                    _ => SNOW,
                }, 1.)
            } else if i % 2 == 0 {
                (ASH, 0.6)
            } else {
                (LINE, 0.6)
            };
            self.gui.sparks.push(Spark { x, y, vx: a.cos() * sp, vy: a.sin() * sp - 20., t: 0., life, sz, c, a: al });
        }
    }
    fn draw_sparks(&mut self, p: &mut Painter) {
        let dt = p.m.dt;
        let sparks = std::mem::take(&mut self.gui.sparks);
        let mut keep = Vec::with_capacity(sparks.len());
        for mut s in sparks {
            s.t += dt;
            if s.t >= s.life {
                continue;
            }
            s.vy += GRAVITY * dt;
            s.x += s.vx * dt;
            s.y += s.vy * dt;
            let k = 1. - s.t / s.life;
            let z = (s.sz * (0.5 + 0.5 * k)).max(1.);
            p.fill(s.x - z / 2., s.y - z / 2., z, z, s.c, s.a * (k * 1.8).min(1.));
            keep.push(s);
        }
        self.gui.sparks = keep;
    }
    pub(super) fn row_pitch(f: usize) -> f32 {
        let pi = panel_of(f);
        let n = PANELS[pi].ids.iter().position(|&x| x == f).unwrap_or(0);
        crate::sound::row_pitch(n)
    }
    /// Turn a module on or off from its row: the light from the cursor, sparks, the recoil, the note.
    fn flip_row(&mut self, f: usize, ox: f32, sx: f32, sy: f32) {
        if FEATURES[f].fixed {
            return;
        }
        self.change(|d| d.on[f] = !d.on[f]);
        self.gui.ox[f] = ox.clamp(2., PW - 2.);
        let on = self.doc.on[f];
        self.floating_cue(if on { Cue::On } else { Cue::Off }, Self::row_pitch(f));
        self.sparks(sx, sy, on);
        self.gui.kicks.push((part(nth(id("row"), f), "rk"), ROW_KICK));
        self.gui.kicks.push((pid(panel_of(f), "rc"), RECOIL_KICK));
    }
    fn toggle_drawer(&mut self, pi: usize, f: usize) {
        let cur = self.doc.panes[pi].open;
        let opening = cur != f as i16;
        self.doc.panes[pi].open = if opening { f as i16 } else { -1 };
        self.floating_cue(if opening { Cue::Drawer } else { Cue::Shut }, 1.);
        if opening {
            self.gui.see = Some(f);
            self.show_panel(pi);
        }
        self.finish_naming();
        self.xyz_at = None;
        self.binding = None;
        self.acts.push(Act::Save);
    }
    pub(super) fn after_type(&mut self) {
        self.typed = 0.;
        self.gui.match_q.clear();
        self.gui.hits = std::array::from_fn(|_| None);
        self.ensure_hits();
        let b = self.best_hit();
        if let Some(f) = b {
            self.sel = f;
        }
        self.gui.kbd = b.is_some();
        self.gui.see = b;
        for s in &mut self.gui.sc {
            *s = 0.;
        }
    }
    fn visible_order(&self) -> Vec<usize> {
        let mut ps: Vec<usize> = (0..PANEL_COUNT).collect();
        ps.sort_by(|&a, &b| {
            let row = |i: usize| (self.gui.d[i] / 40.).round() as i32;
            row(a).cmp(&row(b)).then(self.panel_pos(a, self.gui.w, self.gui.h).0.total_cmp(&self.panel_pos(b, self.gui.w, self.gui.h).0))
        });
        ps.into_iter().flat_map(|pi| PANELS[pi].ids.iter().copied().filter(|&f| !self.searching() || self.hit(f).is_some())).collect()
    }
    pub(super) fn float_arrow(&mut self, dir: i32) {
        let v = self.visible_order();
        if v.is_empty() {
            self.floating_cue(Cue::Deny, 1.);
            return;
        }
        let at = v.iter().position(|&i| i == self.sel);
        let to = match at {
            Some(i) => (i as i32 + dir).clamp(0, v.len() as i32 - 1) as usize,
            None => 0,
        };
        let f = v[to];
        self.sel = f;
        self.gui.kbd = true;
        self.gui.see = Some(f);
        self.floating_cue(Cue::Tick, 1. + to as f32 / v.len() as f32 * 0.3);
    }
    pub(super) fn float_enter(&mut self) {
        let choice = if self.gui.kbd && (!self.searching() || self.hit(self.sel).is_some()) {
            Some(self.sel)
        } else if self.searching() {
            self.best_hit()
        } else {
            None
        };
        let Some(f) = choice else {
            self.floating_cue(Cue::Deny, 1.);
            return;
        };
        let pi = panel_of(f);
        self.show_panel(pi);
        if FEATURES[f].fixed {
            self.toggle_drawer(pi, f);
        } else {
            let r = self.gui.rows[f];
            let (sx, sy) = r.map_or((self.gui.w / 2., self.gui.h / 2.), |r| (r[0] + 30., r[1] + ROW_H / 2.));
            self.flip_row(f, PW / 2., sx, sy);
            self.gui.jumps.push((part(nth(id("row"), f), "fl"), 1.));
        }
        self.sel = f;
        self.gui.kbd = true;
    }
    /// One module a preset flipped, with its own note and a little life on its row.
    pub(super) fn float_job(&mut self, f: usize, on: bool) {
        self.gui.ox[f] = PW / 2.;
        self.floating_cue(if on { Cue::On } else { Cue::Off }, Self::row_pitch(f));
        if !self.reduced() && let Some(r) = self.gui.rows[f] {
            self.sparks(r[0] + PW / 2., r[1] + ROW_H / 2., on);
        }
        self.gui.kicks.push((part(nth(id("row"), f), "rk"), ROW_KICK * 0.6));
    }

    // ---- The frame ---------------------------------------------------------------------------------------
    pub(super) fn floating_menu(&mut self, p: &mut Painter, world: &World) {
        let dt = p.m.dt;
        let (w, h) = (p.w, p.h);
        self.gui.w = w;
        self.gui.h = h;
        self.gui.eye = world.eye;
        self.gui.dim = world.dimension.clone();
        for (kid, v) in std::mem::take(&mut self.gui.kicks) {
            p.m.kick(kid, v);
        }
        for (jid, v) in std::mem::take(&mut self.gui.jumps) {
            p.m.jump(jid, v);
        }
        self.gui.xyz_kept = false;
        self.gui.bind_kept = false;
        self.gui.hover_next = None;
        self.gui.spot_next = None;
        if self.open {
            self.gui.ot += dt;
        } else {
            self.gui.ct += dt;
        }
        self.ensure_hits();
        self.arrange(w, h);
        if self.p > 0. || self.open {
            self.search_bar(p);
            let order = self.doc.order;
            let drag = self.gui.drag.map(|d| d.panel);
            for slot in 0..PANEL_COUNT {
                let pi = order[slot] as usize;
                if Some(pi) == drag {
                    self.fguides(p);
                }
                self.draw_panel(p, world, pi);
            }
            if drag.is_none() {
                self.guides(p);
            }
            self.no_match(p);
        }
        self.draw_sparks(p);
        let click = p.ptr.clicked();
        if click && !self.gui.xyz_kept && self.xyz_at.is_some() {
            self.xyz_at = None;
        }
        if click && self.binding.is_some() && !self.gui.bind_kept {
            self.binding = None;
        }
        let hover = self.gui.hover_next;
        if hover != self.gui.hover_last && hover.is_some() && p.ptr.moved() && p.m.now - self.gui.hover_at > 0.04 {
            self.floating_cue(Cue::Hover, 1.);
            self.gui.hover_at = p.m.now;
        }
        self.gui.hover_last = hover;
        self.row_hover = hover;
        // A right click waits a frame for the row under the mouse to be known, as a left click does.
        if self.gui.rdelay == 0 {
            self.gui.rpress = false;
        } else {
            self.gui.rdelay -= 1;
        }
    }

    // ---- Search bar -----------------------------------------------------------------------------------------
    fn search_bar(&mut self, p: &mut Painter) {
        let v = p.m.spring_from(id("fsbar"), f32::from(u8::from(self.open)), MO_SEARCH.0, MO_SEARCH.1, 0.);
        if v < 0.01 {
            return;
        }
        let w = SEARCH_W;
        let x = (p.w / 2. - w / 2.).round();
        let y = 8. - (1. - v) * 10.;
        let focus = self.naming.is_none() && self.xyz_at.is_none() && self.binding.is_none();
        p.push(x, y, 1., v.clamp(0., 1.));
        p.plate(1., 2., w, 17., INK, 0.45);
        p.plate(0., 0., w, 17., NIGHT, 0.94);
        p.outline(-1., -1., w + 2., 19., INK, 0.6);
        let z = p.zone(id("ffind"), 0., 0., w, 17.);
        let hv = p.m.ease(id("ffh"), f32::from(u8::from(z.hover || self.searching())), 22.);
        if z.hit {
            self.finish_naming();
            self.xyz_at = None;
        }
        p.bits(6., 5., FIND, mix(ASH, SNOW, hv), 1.);
        p.clip(16., 0., w - 30., 17., |p| {
            let tw = p.width(&self.query);
            let o = (tw - (w - 36.)).max(0.);
            if self.query.is_empty() {
                p.text("Type to search", 18. - o, 5., ASH, 0.75);
            } else {
                p.text(&self.query, 18. - o, 5., SNOW, 1.);
            }
            let c = p.m.spring(id("fcaret"), if tw > 0. { tw + 1. } else { -2. }, MO_CARET.0, MO_CARET.1);
            let blink = if p.m.now * 1.8 % 2. < 1.2 || self.typed < 0.4 { 1. } else { 0. };
            if focus {
                p.fill(18. - o + c, 4., 1., 9., AMBER, blink);
            }
        });
        let qa = p.m.ease(id("fqa"), f32::from(u8::from(!self.query.is_empty())), 26.);
        p.fill(w / 2. - (w - 8.) * qa / 2., 16., (w - 8.) * qa, 1., AMBER, 0.6 * qa);
        if !self.query.is_empty() {
            let cz = p.zone(id("fclr"), w - 15., 0., 15., 17.);
            let k = p.m.ease(id("fch"), f32::from(u8::from(cz.hover)), 24.);
            p.bits(w - 11., 6., CROSS, mix(ASH, SNOW, k), 1.);
            if cz.hit {
                self.query.clear();
                self.play(Snd::Click);
            }
        }
        p.pop();
    }
    fn no_match(&mut self, p: &mut Painter) {
        let y = 8. - (1. - p.m.peek(id("fsbar")).unwrap_or(1.)) * 10.;
        let none = self.searching() && self.gui.hits.iter().all(Option::is_none);
        let na = p.m.ease(id("fnone"), f32::from(u8::from(none)), 18.);
        if na > 0.02 {
            let s = format!("Nothing matches \"{}\". Try \"armor\" or \"time\".", self.query.trim());
            let ls = p.wrap(&s, 240.);
            let bw = ls.iter().map(|l| p.width(l)).fold(0_f32, f32::max) + 16.;
            let bh = ls.len() as f32 * 10. + 9.;
            p.push((p.w / 2. - bw / 2.).round(), y + 23. + (1. - na) * -4., 1., na);
            p.plate(1., 2., bw, bh, INK, 0.45);
            p.plate(0., 0., bw, bh, NIGHT, 0.94);
            for (i, l) in ls.iter().enumerate() {
                p.text(l, 8., 5. + i as f32 * 10., ASH, 1.);
            }
            p.pop();
        }
    }

    // ---- One panel --------------------------------------------------------------------------------------------
    fn sky_owner(&self, v: f32) -> Option<usize> {
        if v > 1. {
            return None;
        }
        let x = lerp(self.gui.w * 0.04, self.gui.w * 0.96, v);
        let mut owner: Option<usize> = None;
        let order = self.doc.order;
        for slot in 0..PANEL_COUNT {
            let pi = order[slot] as usize;
            let Some(r) = self.gui.rects[pi] else { continue };
            if x > r[0] - 8. && x < r[0] + PW + 8. && owner.is_none_or(|o| r[1] < self.gui.rects[o].unwrap()[1]) {
                owner = Some(pi);
            }
        }
        owner
    }
    fn sky_head(&self, p: &mut Painter, pi: usize, ax: f32, w: f32, h: f32, time: f32) {
        let (top, low) = sky::colours(time);
        let night = (1. - luma(low) * 2.4).clamp(0., 1.);
        for i in 0..9 {
            let c = mix(top, low, (i as f32 / 8.).powf(1.5));
            let (y0, y1) = (h * i as f32 / 9., h * (i + 1) as f32 / 9.);
            if i == 0 {
                p.fill(1., 0., w - 2., 1., c, 1.);
                p.fill(0., 1., w, y1 - 1., c, 1.);
            } else {
                p.fill(0., y0, w, y1 - y0, c, 1.);
            }
        }
        let w_scr = p.w;
        let (f, m) = (((time + 1000.).rem_euclid(24000.)) / 14000., ((time + 11000.).rem_euclid(24000.)) / 10000.);
        let owner_f = self.sky_owner(f);
        let owner_m = self.sky_owner(m);
        p.clip(0., 1., w, h - 2., |p| {
            if night > 0. {
                let n = (w_scr / 6.).ceil() as usize;
                for i in 0..n {
                    let fi = i as f32;
                    let sx = (fi * 73.7 + fi * fi * 3.1) % w_scr;
                    let sy = 2. + (fi * 31.3) % (h - 9.);
                    if sx > ax - 2. && sx < ax + w + 2. {
                        p.fill((sx - ax).floor(), sy.floor(), 1., 1., STAR, night * (0.35 + (i % 4) as f32 * 0.18));
                    }
                }
            }
            let at = |v: f32| ((w_scr * 0.04 + (w_scr * 0.96 - w_scr * 0.04) * v) - ax, h - 5. - (v * std::f32::consts::PI).sin() * (h - 10.));
            if f <= 1. && owner_f == Some(pi) {
                let (sx, sy) = at(f);
                let (x, y) = ((sx - 4.).round(), (sy - 4.).round());
                p.fill(x, y, 8., 8., GLOW, 1.);
                p.fill(x + 1., y + 1., 6., 6., 0xFFF8E2, 1.);
            }
            if m <= 1. && owner_m == Some(pi) {
                let (sx, sy) = at(m);
                let (x, y) = ((sx - 3.).round(), (sy - 3.).round());
                p.fill(x, y, 6., 6., 0xC6CFE6, 1.);
                p.fill(x + 1., y + 1., 2., 2., 0xA3AECC, 1.);
                p.fill(x + 4., y + 3., 1., 2., 0xA3AECC, 1.);
            }
            let far = mix(low, NIGHT, 0.62);
            let (i0, i1) = ((ax / 5.).floor() as i32, ((ax + w) / 5.).ceil() as i32);
            for i in i0..=i1 {
                let q = (4. + hill(i as f32, 0.42, 1.3) * 0.7).round();
                p.fill(i as f32 * 5. - ax, h - q, 5., q, far, 1.);
            }
            let (i0, i1) = ((ax / 7.).floor() as i32, ((ax + w) / 7.).ceil() as i32);
            for i in i0..=i1 {
                let q = (2. + hill(i as f32, 0.36, 4.2) * 0.5).round().max(1.);
                p.fill(i as f32 * 7. - ax, h - q, 7., q, NIGHT, 1.);
            }
        });
    }
    fn appear(&mut self, p: &mut Painter, pi: usize) -> f32 {
        let n = PANEL_COUNT;
        let gate = if self.open { self.gui.ot >= pi as f32 * STAGGER } else { self.gui.ct < (n - 1 - pi) as f32 * CLOSE_STAGGER };
        let (hz, z) = if self.open { MO_APPEAR } else { MO_VANISH };
        p.m.spring_from(pid(pi, "ap"), f32::from(u8::from(gate)), hz, z, 0.)
    }

    fn draw_panel(&mut self, p: &mut Painter, world: &World, pi: usize) {
        let (w, h) = (p.w, p.h);
        let ap = self.appear(p, pi);
        if ap < 0.01 {
            self.gui.rects[pi] = None;
            return;
        }
        let dragging = self.gui.drag.is_some_and(|d| d.panel == pi);
        if dragging {
            let mut d = self.gui.drag.unwrap();
            let xy = self.pmagnet(pi, p.ptr.at[0] - d.gx, p.ptr.at[1] - d.gy, HEAD_H + 40., w, h);
            d.x = xy[0];
            d.y = xy[1];
            self.gui.drag = Some(d);
        }
        let (tx, _, folded) = self.panel_pos(pi, w, h);
        let (x, yb) = if dragging {
            let d = self.gui.drag.unwrap();
            (p.m.spring(pid(pi, "px"), d.x, MO_DRAG.0, MO_DRAG.1), p.m.spring(pid(pi, "py"), d.y, MO_DRAG.0, MO_DRAG.1))
        } else {
            (p.m.spring(pid(pi, "px"), tx, MO_PANEL.0, MO_PANEL.1), p.m.spring(pid(pi, "py"), self.gui.d[pi], MO_PANEL.0, MO_PANEL.1))
        };
        let lift = p.m.spring(pid(pi, "lf"), f32::from(u8::from(dragging)), MO_LIFT.0, MO_LIFT.1);
        let rec = p.m.spring(pid(pi, "rc"), 0., MO_RECOIL.0, MO_RECOIL.1);
        let y = ((yb - lift * 2. + rec - (1. - ap) * APPEAR_DROP) * p.px).round() / p.px;

        let q = self.searching();
        let any = !q || PANELS[pi].ids.iter().any(|&f| self.hit(f).is_some());
        let open = if q { any } else { !folded };
        let bo = p.m.spring(pid(pi, "bo"), f32::from(u8::from(open)), MO_FOLD.0, MO_FOLD.1);
        let dim = p.m.ease(pid(pi, "dm"), if q { if any { 1. } else { 0.38 } } else { 1. }, DIM);
        let a = (ap * 1.6).clamp(0., 1.) * dim;

        // Rows: each row's height is its header plus its open drawer, folded away when search hides it.
        let pane = self.doc.panes[pi];
        let mut rows: Vec<Row> = Vec::new();
        let mut cy = PAD_T;
        for &f in PANELS[pi].ids {
            let m_opts = self.hit(f).and_then(|h| h.opts);
            let vis = p.m.ease(part(nth(id("row"), f), "rv"), f32::from(u8::from(!q || self.hit(f).is_some())), VIS);
            let want = pane.open == f as i16 || (q && m_opts.is_some());
            let ex = p.m.spring(part(nth(id("row"), f), "ex"), f32::from(u8::from(want)), MO_EXPAND.0, MO_EXPAND.1).clamp(0., 1.);
            let only = if q { m_opts } else { None };
            let lines = if ex > 0.004 { self.build_lines(p, world, f, only) } else { Vec::new() };
            let dh = lines.iter().map(|l| l.h).sum::<f32>() + if lines.is_empty() { 0. } else { 8. };
            let rh = (ROW_H + dh * ex) * vis;
            rows.push(Row { f, y: cy, vis, ex, dh, lines, only });
            cy += rh;
        }
        let content = cy + PAD_B;
        let cap = self.gui.cap[pi];
        let view = content.min(if cap > 0. { cap } else { 9999. });
        let body_h = (view * bo.clamp(0., 1.)).max(0.);
        self.gui.content[pi] = content;
        let dy = self.gui.d[pi];
        self.gui.want[pi] = if open { content.min((h - MARGIN - HEAD_H - dy).max(0.)) } else { 0. };
        let total = HEAD_H + body_h;
        self.gui.rects[pi] = Some([x, y, PW, total]);

        // Scrolling, and keeping a row someone went to in view.
        let max = (content - view).max(0.);
        let mut sc = self.gui.sc[pi];
        if p.ptr.wheel != 0. && body_h > 4. && p.ptr.active == 0 && p.ptr.at[0] >= x && p.ptr.at[0] < x + PW && p.ptr.at[1] >= y + HEAD_H && p.ptr.at[1] < y + total {
            sc -= p.ptr.wheel * 24.;
            p.ptr.wheel = 0.;
            self.gui.bar[pi] = 1.;
        }
        if let Some(seen) = self.gui.see.and_then(|f| rows.iter().find(|r| r.f == f)) {
            sc = sc.max(seen.y + seen.vis * (ROW_H + seen.dh * seen.ex) + 2. - view).min(seen.y - 2.);
            let want_open = pane.open == seen.f as i16 || (q && self.hit(seen.f).and_then(|h| h.opts).is_some());
            if seen.ex > 0.98 || !want_open {
                self.gui.see = None;
            }
        }
        sc = sc.clamp(0., max);
        self.gui.sc[pi] = sc;
        let scr = p.m.ease(pid(pi, "sc"), sc, SCROLL);

        p.push(x, y, 1., a);
        p.plate(1., 2. + lift * 3., PW, total, INK, 0.34 + 0.2 * lift);
        if lift > 0.02 {
            p.plate(-2., 1. + lift * 2., PW + 4., total + 3. + lift * 4., INK, 0.16 * lift);
        }
        p.outline(-1., -1., PW + 2., total + 2., INK, 0.6);
        p.zone(pid(pi, "pb"), -1., -1., PW + 2., total + 2.);
        if body_h > 0.5 {
            p.fill(0., HEAD_H, PW, body_h - 1., NIGHT, BODY_A);
            p.fill(1., HEAD_H + body_h - 1., PW - 2., body_h.min(1.), NIGHT, BODY_A);
            p.clip(0., HEAD_H, PW, body_h, |p| self.rows(p, pi, &rows, x, y, scr));
        } else {
            self.gui.hl[pi] = None;
        }
        if max > 0. && body_h > 4. {
            self.gui.bar[pi] = (self.gui.bar[pi] - p.m.dt * 0.9).max(0.);
            let bh = (body_h * view / content).max(10.);
            p.fill(PW - 2., HEAD_H + (body_h - bh) * (scr / max), 1., bh, LINE, 0.5 + (self.gui.bar[pi] * 2.).min(0.5));
        }

        // Header: a window on the sky.
        let hz = p.zone(pid(pi, "hd"), 0., 0., PW, HEAD_H);
        let hh = p.m.ease(pid(pi, "hh"), f32::from(u8::from(hz.hover || dragging)), HEAD_HOVER);
        let time = world.time.rem_euclid(24000) as f32;
        let (ink, shadow) = sky::ink(time);
        self.sky_head(p, pi, x, PW, HEAD_H, time);
        if body_h < 1. {
            p.fill(1., HEAD_H - 1., PW - 2., 1., NIGHT, BODY_A);
        } else {
            p.fill(0., HEAD_H - 1., PW, 1., NIGHT, BODY_A);
        }
        p.fill(1., 0., PW - 2., 1., 0xFFFFFF, 0.1 + 0.08 * hh);
        let uw = (PW - 12.) * p.m.spring(pid(pi, "uw"), if hh > 0.5 { 1. } else if open { 0.55 } else { 0. }, MO_UNDERLINE.0, MO_UNDERLINE.1);
        if uw > 0.5 {
            p.fill(PW / 2. - uw / 2., HEAD_H - 1., uw, 1., AMBER, 0.55 + 0.45 * hh);
        }
        let title = PANELS[pi].title;
        if shadow {
            p.text_sh(title, 7. + hh, 6., ink, 1.);
        } else {
            p.text(title, 7. + hh, 6., ink, 1.);
        }
        let togg: Vec<usize> = PANELS[pi].ids.iter().copied().filter(|&f| !FEATURES[f].fixed).collect();
        if !togg.is_empty() {
            let n = togg.iter().filter(|&&f| self.doc.on[f]).count();
            let s = format!("{n}/{}", togg.len());
            let tx = PW - 17. - p.width(&s);
            if shadow {
                p.text_sh(&s, tx, 6., ink, 0.62);
            } else {
                p.text(&s, tx, 6., ink, 0.62);
            }
        }
        chev(p, PW - 10., 10., bo.clamp(0., 1.), if shadow { mix(ink, SNOW, 0.4) } else { ink }, 0.85);
        p.pop();

        if hz.hit && self.gui.drag.is_none() {
            self.gui.press = Some(Press { panel: pi, x0: p.ptr.at[0], y0: p.ptr.at[1], gx: p.ptr.at[0] - x, gy: p.ptr.at[1] - yb });
        }
        if hz.held && let Some(pr) = self.gui.press && pr.panel == pi && self.gui.drag.is_none() && (p.ptr.at[0] - pr.x0).hypot(p.ptr.at[1] - pr.y0) > 3. {
            self.gui.drag = Some(Drag { panel: pi, gx: pr.gx, gy: pr.gy, x, y: yb });
            self.floating_cue(Cue::Pick, 1.);
        }
        if hz.up {
            if self.gui.drag.is_some_and(|d| d.panel == pi) {
                let d = self.gui.drag.unwrap();
                let pane = &mut self.doc.panes[pi];
                pane.placed = true;
                pane.x = d.x;
                pane.y = d.y;
                self.gui.drag = None;
                self.gui.gx = None;
                self.gui.gy = None;
                self.play(Snd::Drop);
                self.gui.kicks.push((pid(pi, "rc"), DROP_KICK));
                self.acts.push(Act::Save);
            } else if self.gui.press.is_some_and(|pr| pr.panel == pi) {
                self.fold_panel(pi, x, y, folded);
            }
            self.gui.press = None;
        }
        if self.gui.rdelay == 0 && hz.hover && std::mem::take(&mut self.gui.rpress) {
            self.fold_panel(pi, x, y, folded);
        }
    }
    fn fold_panel(&mut self, pi: usize, x: f32, y: f32, folded: bool) {
        let was_placed = self.doc.panes[pi].placed;
        let was_folded = if was_placed { self.doc.panes[pi].folded } else { folded };
        let now = {
            let pane = &mut self.doc.panes[pi];
            if !was_placed {
                pane.placed = true;
                pane.x = x;
                pane.y = y;
            }
            pane.folded = !was_folded;
            pane.folded
        };
        if now {
            self.floating_cue(Cue::Shut, 1.);
        } else {
            self.floating_cue(Cue::Click, 1.);
        }
        self.acts.push(Act::Save);
    }

    fn rows(&mut self, p: &mut Painter, pi: usize, rows: &[Row], x: f32, y: f32, scr: f32) {
        p.push(0., HEAD_H - scr, 1., 1.);
        let reduced = p.m.reduced;
        let cloth: Vec<[f32; 2]> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if reduced {
                    return [0., 0.];
                }
                let (hx, hz) = (CLOTH.0 - i as f32 * CLOTH_STEP, CLOTH.1);
                let sx = p.m.spring_from(part(nth(id("row"), r.f), "cx"), x, hx, hz, x) - x;
                let sy = p.m.spring_from(part(nth(id("row"), r.f), "cy"), y, hx, hz, y) - y;
                [sx.clamp(-3., 3.) * 0.5, sy.clamp(-CLOTH_MAX, CLOTH_MAX)]
            })
            .collect();
        // 1. The highlight glides between rows, under the sunrise.
        let prev_hl = self.gui.hl[pi];
        let hr = rows.iter().find(|r| Some(r.f) == prev_hl && r.vis > 0.5);
        let ha = p.m.ease(pid(pi, "hla"), f32::from(u8::from(hr.is_some())), HL_FADE);
        let hl_id = pid(pi, "hl");
        if let Some(hr) = hr && ha < 0.05 {
            p.m.jump(hl_id, hr.y);
            p.m.jump(nth(hl_id, 1), hr.y + ROW_H);
        }
        let to = hr.map_or_else(|| p.m.peek(hl_id).unwrap_or(0.), |r| r.y);
        let ahead = to > p.m.peek(hl_id).unwrap_or(to);
        let (fa, fb) = if ahead { (TRAIL, LEAD) } else { (LEAD, TRAIL) };
        let ta = p.m.spring(hl_id, to, fa, CHASE_Z);
        let tb = p.m.spring(nth(hl_id, 1), to + ROW_H, fb, CHASE_Z);
        if ha > 0.01 {
            let o = hr.and_then(|r| rows.iter().position(|q| q.f == r.f)).map_or([0., 0.], |i| cloth[i]);
            p.plate(2. + o[0], ta + o[1], PW - 4., tb - ta, SLATE, 0.9 * ha);
            p.fill(PW - 3.5, ta + 3. + o[1], 1.5, tb - ta - 6., AMBER, ha);
        }
        // 2. The sunrise behind every row that is on, and the drawer backgrounds.
        for (i, r) in rows.iter().enumerate() {
            if r.vis < 0.02 {
                continue;
            }
            let f = r.f;
            p.push(cloth[i][0], r.y + cloth[i][1], 1., r.vis);
            if !FEATURES[f].fixed {
                let tgt = f32::from(u8::from(self.doc.on[f]));
                let (hz, z) = if self.doc.on[f] { MO_SWEEP_ON } else { MO_SWEEP_OFF };
                let sw = p.m.spring(part(nth(id("row"), f), "sw"), tgt, hz, z).clamp(0., 1.);
                let ox = self.gui.ox[f];
                let bar = p.m.spring(part(nth(id("row"), f), "sb"), tgt, MO_BAR.0, MO_BAR.1).clamp(0., 1.2);
                if sw > 0.004 {
                    let l = lerp(ox, 2., sw);
                    let rr = lerp(ox, PW - 2., sw);
                    let moving = if (tgt - sw).abs() > 0.003 { (std::f32::consts::PI * sw).sin() } else { 0. };
                    let k3 = (sw * 3.).min(1.);
                    p.fill(l, 1., rr - l, ROW_H - 2., AMBER, SWEEP_A[0] * k3);
                    p.fill(l, ROW_H / 2., rr - l, ROW_H / 2. - 1., AMBER, SWEEP_A[1] * k3);
                    p.fill(l, ROW_H - 2., rr - l, 1., GLOW, SWEEP_A[2] * k3);
                    if moving > 0.02 {
                        p.fill(l, 1., 1., ROW_H - 2., GLOW, 0.9 * moving);
                        p.fill(rr - 1., 1., 1., ROW_H - 2., GLOW, 0.9 * moving);
                    }
                }
                let bh = (ROW_H - 6.) * bar;
                if bh > 0.3 {
                    p.fill(2., ROW_H / 2. - bh / 2., 2., bh, AMBER, 1.);
                }
            }
            let fl = p.m.ease(part(nth(id("row"), f), "fl"), 0., FLASH);
            if fl > 0.02 {
                p.plate(2., 1., PW - 4., ROW_H - 2., SNOW, 0.28 * fl);
            }
            if r.dh * r.ex > 0.5 {
                let dh = r.dh * r.ex;
                p.fill(2., ROW_H, PW - 4., dh - 1., DUSK, 0.38);
                p.fill(5., ROW_H + 2., 1., (dh - 6.).max(0.) * r.ex, AMBER, 0.55);
            }
            p.pop();
        }
        // 3. Icons, names, arrows and drawers.
        let mut hov: Option<usize> = None;
        for (i, r) in rows.iter().enumerate() {
            if r.vis < 0.02 {
                continue;
            }
            let f = r.f;
            p.push(cloth[i][0], r.y + cloth[i][1], 1., r.vis);
            let live = r.vis > 0.5;
            let z = if live { p.zone(part(nth(id("row"), f), "row"), 2., 0., PW - 4., ROW_H) } else { Zone::default() };
            let az = if live { p.zone(part(nth(id("row"), f), "ar"), PW - 19., 0., 17., ROW_H) } else { Zone::default() };
            let me = z.hover || az.hover;
            let sel = self.gui.kbd && self.sel == f;
            if me || sel {
                hov = Some(f);
            }
            if me {
                self.gui.hover_next = Some(f);
            }
            let abs_x = x + cloth[i][0];
            let abs_y = y + HEAD_H - scr + r.y + cloth[i][1];
            self.gui.rows[f] = Some([abs_x, abs_y, ROW_H]);
            let e = p.m.ease(part(nth(id("row"), f), "rh"), f32::from(u8::from(me || sel)), HOVER);
            let hop = p.m.spring(part(nth(id("row"), f), "hop"), f32::from(u8::from(me || sel)), MO_HOP.0, MO_HOP.1);
            let on = p.m.ease(part(nth(id("row"), f), "ro"), f32::from(u8::from(self.doc.on[f] || FEATURES[f].fixed)), ON_TINT);
            let rk = p.m.spring(part(nth(id("row"), f), "rk"), 0., MO_ROW_RECOIL.0, MO_ROW_RECOIL.1);
            let pr = p.m.ease(part(nth(id("row"), f), "rp"), f32::from(u8::from(z.held)), PRESS);
            p.push(0., rk + pr, 1., 1.);
            p.fill(9., 18., 10. - hop * 1.5, 1., INK, 0.35 + 0.25 * hop);
            p.icon(FEATURES[f].icon, 6., 2. - hop * 2.2, lerp(0.5, 1., on));
            let c = mix(mix(ASH, SNOW, on), SNOW, e);
            let bits = if self.searching() { self.hit(f).map_or(0, |h| h.name_bits) } else { 0 };
            lit(p, FEATURES[f].name, 27., 6., c, 1., bits);
            p.pop();
            let turn = r.ex.clamp(0., 1.);
            let cc = mix(LINE, SNOW, f32::from(u8::from(az.hover)).max(e * 0.55).max(turn * 0.6));
            chev(p, PW - 10., 10., turn, cc, 1.);
            if z.hit {
                if FEATURES[f].fixed {
                    self.toggle_drawer(pi, f);
                } else {
                    let lx = p.local()[0] - cloth[i][0];
                    self.flip_row(f, lx, p.ptr.at[0], p.ptr.at[1]);
                }
            }
            if az.hit {
                self.toggle_drawer(pi, f);
            }
            if self.gui.rdelay == 0 && (z.hover || az.hover) && std::mem::take(&mut self.gui.rpress) {
                self.toggle_drawer(pi, f);
            }
            if r.dh * r.ex > 0.5 {
                let hgt = r.dh * r.ex;
                p.clip(2., ROW_H, PW - 4., hgt, |p| self.draw_lines(p, f, r));
            }
            p.pop();
        }
        p.pop();
        self.gui.hl[pi] = hov;
    }

    fn draw_lines(&mut self, p: &mut Painter, f: usize, r: &Row) {
        p.zone(part(nth(id("row"), f), "dw"), 2., ROW_H, PW - 4., r.dh);
        let reduced = p.m.reduced;
        let n = r.lines.len();
        let mut ly = ROW_H + 4.;
        for (i, ln) in r.lines.iter().enumerate() {
            let dl = if n <= 1 { 0. } else { i as f32 / (n - 1) as f32 * WAVE_SPREAD };
            let kk = if reduced { 1. } else { out_cubic((r.ex - dl) / WAVE_LEN) };
            if kk > 0.01 && ln.h > 0.5 {
                p.push(0., ly + (1. - kk) * -WAVE_DROP, 1., kk);
                self.draw_line(p, f, &ln.ln, r.only);
                p.pop();
            }
            ly += ln.h;
        }
    }

    // ---- Drawer contents: measured first, then drawn ---------------------------------------------------------
    fn opt_need(&self, p: &Painter, f: usize, o: usize) -> f32 {
        let opt = &FEATURES[f].opts[o];
        match opt.kind {
            Kind::Toggle => 20.,
            Kind::Ink => 84.,
            Kind::Key(k) => p.width(&self.keys[k].label) + 14.,
            Kind::Pick(items) => items.iter().map(|i| p.width(i) + 12.).sum(),
            Kind::Range { max, unit, .. } => {
                let now = format!("{}{unit}", self.doc.val[f][o]);
                let room = p.width(&format!("{max}{unit}")).max(p.width(&now)) + 8.;
                46. + room
            }
            _ => 0.,
        }
    }
    fn opt_under(&self, p: &Painter, f: usize, o: usize) -> bool {
        let opt = &FEATURES[f].opts[o];
        !matches!(opt.kind, Kind::Toggle) && LX + p.width(opt.label) + 6. + self.opt_need(p, f, o) > RX
    }
    fn build_lines(&mut self, p: &mut Painter, world: &World, f: usize, only: Option<u32>) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        let bits_all = self.gui.hits[f].as_ref().map_or([0u32; MAX_OPTS], |h| h.opt_bits);
        if !FEATURES[f].fixed {
            out.push(Item { h: 18., ln: Ln::On });
        }
        if only.is_none() {
            let ls = p.wrap(FEATURES[f].desc, RX - LX);
            let h = ls.len() as f32 * 10. + 5.;
            out.push(Item { h, ln: Ln::Desc(ls) });
        }
        for (o, opt) in FEATURES[f].opts.iter().enumerate() {
            if let Some(mask) = only && mask >> o & 1 == 0 {
                continue;
            }
            match opt.kind {
                Kind::Spots => {
                    if self.book.spots.is_empty() {
                        let ls = p.wrap("No waypoints in this world yet. Stand somewhere worth finding again, then mark it.", RX - LX);
                        let h = ls.len() as f32 * 10. + 4.;
                        out.push(Item { h, ln: Ln::Note(ls) });
                    }
                    for n in 0..self.book.spots.len() {
                        out.push(Item { h: 16., ln: Ln::SpotRow(n) });
                    }
                    out.push(Item { h: 24., ln: Ln::MarkSpot });
                    for k in 0..3 {
                        out.push(Item { h: 18., ln: Ln::Xyz(k) });
                    }
                    out.push(Item { h: 24., ln: Ln::PasteAdd });
                }
                Kind::Death => {
                    if let Some(at) = self.death(world).cloned() {
                        let [x, y, z] = at.pos;
                        let far = at.distance(world.eye, &world.dimension).map_or_else(|| format!("in the {}", dimension_name(&at.dimension)), |d| format!("{} away", metres(d)));
                        out.push(Item { h: 14., ln: Ln::DeathInfo { text: format!("{x} {y} {z}"), far } });
                        out.push(Item { h: 23., ln: Ln::Forget(at) });
                    } else {
                        out.push(Item { h: 14., ln: Ln::Note(vec!["Nothing to go back for.".into()]) });
                    }
                }
                Kind::Presets => {
                    out.push(Item { h: 12. + PRESETS.len() as f32 * 18. + 2., ln: Ln::Presets });
                }
                _ => {
                    let mut h = if self.opt_under(p, f, o) { 32. } else { 19. };
                    if matches!(opt.kind, Kind::Toggle) {
                        let ls = p.wrap(opt.label, RX - 26. - LX);
                        h = 19. + (ls.len() as f32 - 1.) * 10.;
                    }
                    out.push(Item { h, ln: Ln::Opt { o, bits: bits_all[o] } });
                }
            }
        }
        // Undo and Reset for this module.
        let keys: Vec<usize> = FEATURES[f].opts.iter().filter_map(|o| if let Kind::Key(k) = o.kind { Some(k) } else { None }).filter(|&k| self.keys[k].changed).collect();
        let reset = self.doc.changed(f) || !keys.is_empty();
        let undo = !self.undo.is_empty();
        let show = reset || undo;
        let fh = p.m.spring(part(nth(id("row"), f), "ft"), if show { 20. } else { 0. }, 6., 0.9).max(0.);
        if !show && fh < 0.5 {
            return out;
        }
        let label = format!("Reset {}", FEATURES[f].name.to_lowercase());
        out.push(Item { h: fh, ln: Ln::Footer { undo, reset, label } });
        out
    }
    fn draw_line(&mut self, p: &mut Painter, f: usize, ln: &Ln, _only: Option<u32>) {
        let rid = nth(id("row"), f);
        match ln {
            Ln::On => {
                let z = p.zone(part(rid, "dsw"), 6., -1., PW - 12., 18.);
                let e = p.m.ease(part(rid, "dsh"), f32::from(u8::from(z.hover)), 24.);
                let w = if self.doc.on[f] { "On" } else { "Off" };
                p.text(w, LX, 4., mix(if self.doc.on[f] { AMBER } else { ASH }, SNOW, e * 0.4), 1.);
                self.switch(p, part(rid, "dss"), RX - 20., 2.5, self.doc.on[f], z);
                if z.hit {
                    self.flip_row(f, PW - 20., p.ptr.at[0], p.ptr.at[1]);
                }
            }
            Ln::Desc(ls) => {
                for (i, l) in ls.iter().enumerate() {
                    p.text(l, LX, i as f32 * 10. + 1., ASH, 1.);
                }
            }
            Ln::Note(ls) => {
                for (i, l) in ls.iter().enumerate() {
                    p.text(l, LX, i as f32 * 10., SNOW, 0.85);
                }
            }
            Ln::Opt { o, bits } => self.draw_opt(p, f, *o, *bits),
            Ln::Presets => {
                p.text("Start again from", LX, 0., ASH, 1.);
                for (i, preset) in PRESETS.iter().enumerate() {
                    let y = 12. + i as f32 * 18.;
                    let pid_ = nth(part(rid, "ps"), i);
                    let z = p.zone(pid_, LX - 2., y, RX - LX + 4., 16.);
                    let h = p.m.ease(nth(pid_, 1), f32::from(u8::from(z.hover)), 24.);
                    let d = f32::from(u8::from(z.held));
                    p.plate(LX - 2., y + 1., RX - LX + 4., 16., INK, 0.6);
                    p.plate(LX - 2., y + d, RX - LX + 4., 16., mix(DUSK, LINE, h), 1.);
                    p.text(preset.name, LX + 3., y + 4. + d, mix(ASH, SNOW, 0.4 + 0.6 * h), 1.);
                    let step = 11.;
                    let x0 = RX - 15. - (preset.icons.len() - 1) as f32 * step;
                    for (n, ic) in preset.icons.iter().enumerate() {
                        let hop = p.m.spring(nth(pid_, 10 + n), f32::from(u8::from(z.hover && h > n as f32 * 0.15)), 5.5, 0.35);
                        p.icon(ic, x0 + n as f32 * step, y - hop * 1.5 + d, 0.9);
                    }
                    if z.hit {
                        self.start_from(i);
                    }
                }
            }
            Ln::SpotRow(n) => self.draw_spot(p, *n),
            Ln::MarkSpot => {
                if self.button(p, part(rid, "mark"), LX - 2., 5., "Mark this spot", true, Look { fill: true, ..Look::default() }).1 {
                    self.want_mark = true;
                }
            }
            Ln::Xyz(k) => self.draw_xyz(p, *k),
            Ln::PasteAdd => {
                let (pw, hit) = self.button(p, part(rid, "paste"), LX - 2., 4., "Paste", true, Look { plain: true, ..Look::default() });
                if hit {
                    let clip = self.clip.clone();
                    if self.paste(clip.as_deref()) {
                        self.play(Snd::Click);
                    } else {
                        self.floating_cue(Cue::Deny, 1.);
                    }
                    self.gui.xyz_kept = true;
                }
                if self.button(p, part(rid, "addat"), LX + pw + 2., 4., "Add waypoint", self.xyz_value().is_some(), Look { fill: true, ..Look::default() }).1 {
                    self.want_add = true;
                    self.gui.xyz_kept = true;
                }
            }
            Ln::DeathInfo { text, far } => {
                p.bits(LX, 2., SKULL, EMBER, 1.);
                p.text(text, LX + 12., 1., SNOW, 1.);
                p.text(far, RX - p.width(far), 1., ASH, 1.);
            }
            Ln::Forget(at) => {
                if self.button(p, part(rid, "forget"), LX - 2., 3., "Remove the mark", true, Look { plain: true, ..Look::default() }).1 {
                    let at = at.clone();
                    self.change_book(|b| b.settled = Some(at));
                    self.play(Snd::Off);
                }
            }
            Ln::Footer { undo, reset, label } => {
                if self.button(p, part(rid, "undo"), LX - 4., 3., "Undo", *undo, Look { icon: true, ..Look::default() }).1 {
                    self.undo();
                }
                let mut lab = label.clone();
                let undo_w = 45.;
                if p.width(&lab) + 12. > RX + 4. - (LX - 4. + undo_w) - 2. {
                    lab = "Reset".into();
                }
                let lw = p.width(&lab) + 12.;
                if self.button(p, part(rid, "rs"), RX + 4. - lw, 3., &lab, *reset, Look::default()).1 {
                    let keys: Vec<usize> = FEATURES[f].opts.iter().filter_map(|o| if let Kind::Key(k) = o.kind { Some(k) } else { None }).filter(|&k| self.keys[k].changed).collect();
                    self.change(|d| d.reset(f));
                    self.acts.extend(keys.into_iter().map(Act::ResetKey));
                    self.play(Snd::Off);
                }
            }
        }
    }
    fn draw_opt(&mut self, p: &mut Painter, f: usize, o: usize, bits: u32) {
        let under = self.opt_under(p, f, o);
        let need = self.opt_need(p, f, o);
        let rid = nth(part(nth(id("row"), f), "op"), o);
        let opt = &FEATURES[f].opts[o];
        let extra = if matches!(opt.kind, Kind::Toggle) {
            (p.wrap(opt.label, RX - 26. - LX).len() as f32 - 1.) * 10.
        } else {
            0.
        };
        let z = if matches!(opt.kind, Kind::Toggle) {
            p.zone(rid, 6., -2., PW - 12., 18. + extra)
        } else {
            let inside = p.ptr.active == 0 && p.inside(6., -2., PW - 12., if under { 31. } else { 18. });
            let mine = p.ptr.active == nth(rid, 0);
            Zone { hover: inside || mine, ..Zone::default() }
        };
        let e = p.m.ease(part(rid, "l"), f32::from(u8::from(z.hover)), 24.);
        if matches!(opt.kind, Kind::Toggle) {
            let ls = p.wrap(opt.label, RX - 26. - LX);
            for (i, l) in ls.iter().enumerate() {
                p.text(l, LX, 4. + i as f32 * 10., mix(ASH, SNOW, e), 1.);
            }
        } else if under {
            lit(p, opt.label, LX, 0., mix(ASH, SNOW, e), 1., bits);
        } else {
            lit(p, opt.label, LX, 4., mix(ASH, SNOW, e), 1., bits);
        }
        if under {
            p.push(0., 12., 1., 1.);
        }
        let edge = if under { LX + need } else { RX };
        match opt.kind {
            Kind::Toggle => {
                let on = self.doc.val[f][o] != 0;
                self.switch(p, rid, RX - 20., 2. + extra / 2., on, z);
                if z.hit {
                    self.change(|d| d.val[f][o] = i16::from(!on));
                    self.play(if on { Snd::Off } else { Snd::On });
                }
            }
            Kind::Pick(items) => self.choices(p, rid, edge, items, f, o),
            Kind::Ink => self.inks(p, rid, edge, f, o),
            Kind::Key(k) => self.draw_keycap(p, rid, edge, k),
            Kind::Range { min, max, step, unit } => {
                let val = format!("{}{}", self.doc.val[f][o], unit);
                let held = p.ptr.active == nth(rid, 0);
                let lab_w = p.width(opt.label);
                let vw = p.width(&val);
                p.text(&val, RX - vw, 4., if held { AMBER } else { SNOW }, 1.);
                let sw = if under { RX - vw - LX - 4. } else { (RX - vw - 16. - lab_w).min(80.) };
                self.slider(p, rid, RX - vw, sw, [min, max, step], f, o);
            }
            _ => {}
        }
        if under {
            p.pop();
        }
    }
    fn draw_keycap(&mut self, p: &mut Painter, rid: Id, right: f32, k: usize) {
        let asking = self.binding == Some(k);
        let label = if asking { "Press a key".to_owned() } else { self.keys[k].label.clone() };
        let cid = nth(rid, 0);
        let tw = p.width(&label);
        let w = p.m.spring(part(cid, "w"), tw + 14., 7., 0.8);
        let x = right - w;
        let z = p.zone(cid, x, -1., w, 17.);
        let h = p.m.ease(part(cid, "h"), f32::from(u8::from(z.hover)), 24.);
        let down = p.m.spring(part(cid, "d"), f32::from(u8::from(z.held || asking)), 10., 0.55) * 2.;
        p.plate(x, 2., w, 14., INK, 1.);
        p.plate(x, down, w, 14., if asking { AMBER } else { mix(DUSK, LINE, h) }, 1.);
        if !asking {
            p.fill(x + 1., down, w - 2., 1., LINE, 0.9);
        }
        let c = if asking { INK } else { SNOW };
        p.clip(x + 2., -1., w - 4., 19., |p| p.text(&label, x + w / 2. - tw / 2., 3. + down, c, 1.));
        if z.hit {
            self.gui.bind_kept = true;
            self.binding = if asking { None } else { Some(k) };
            self.play(Snd::Click);
        }
    }
    fn draw_xyz(&mut self, p: &mut Painter, k: usize) {
        let fid = nth(id("fxyz"), k);
        let x = LX + 10.;
        let w = RX - x;
        let z = p.zone(fid, x, 0., w, 16.);
        let focus = self.xyz_at == Some(k);
        let h = p.m.ease(part(fid, "h"), f32::from(u8::from(z.hover || focus)), 24.);
        let bad = self.xyz_bad(k);
        p.text(["X", "Y", "Z"][k], LX, 4., if focus { AMBER } else { ASH }, 1.);
        p.plate(x, 0., w, 16., INK, 1.);
        let edge = if bad { EMBER } else { mix(LINE, AMBER, f32::from(u8::from(focus))) };
        p.outline(x, 0., w, 16., edge, if focus || bad { 1. } else { 0.5 + 0.5 * h });
        let text = self.xyz[k].clone();
        p.clip(x + 2., 0., w - 4., 16., |p| {
            if !text.is_empty() {
                p.text(&text, x + 4., 4., if bad { EMBER } else { SNOW }, 1.);
            }
            if focus {
                let blink = if p.m.now * 1.8 % 2. < 1.2 || self.typed < 0.4 { 1. } else { 0. };
                let cx = if text.is_empty() { x + 3. } else { x + 4. + p.width(&text) + 1. };
                p.fill(cx, 3., 1., 10., AMBER, blink);
            }
        });
        if z.hit {
            self.xyz_at = Some(k);
            self.typed = 0.;
            self.gui.xyz_kept = true;
            self.play(Snd::Click);
        }
    }
    fn draw_spot(&mut self, p: &mut Painter, n: usize) {
        let Some(spot) = self.book.spots.get(n).cloned() else { return };
        let sid = nth(id("fspot"), spot.id);
        let naming = self.naming.as_ref().filter(|e| e.0 == spot.id).map(|e| e.1.clone());
        let over = p.ptr.active == 0 && p.inside(6., 0., PW - 12., 16.);
        if over {
            self.gui.spot_next = Some(spot.id);
        }
        let e = p.m.ease(part(sid, "h"), f32::from(u8::from(over && naming.is_none())), 26.);
        let pp = p.m.spring_from(part(sid, "pop"), 1., 5., 0.6, 0.);
        p.push(0., (1. - pp) * -5., 1., pp.clamp(0., 1.));
        p.plate(6., 0., PW - 12., 16., DUSK, e * 0.8);
        let gz = p.zone(part(sid, "g"), 6., 0., 15., 16.);
        let g = p.m.spring(part(sid, "gh"), f32::from(u8::from(gz.hover)), 8., 0.4);
        gem(p, 14., 8. - g * 1.5, INKS[usize::from(spot.ink) % INKS.len()], 1., e);
        if gz.hit {
            let ink = (spot.ink + 1) % (INKS.len() as u8);
            self.change_book(|b| {
                if let Some(s) = b.spots.iter_mut().find(|s| s.id == spot.id) {
                    s.ink = ink;
                }
            });
            self.play(Snd::Click);
            p.m.kick(part(sid, "gh"), -16.);
        }
        if let Some(name) = naming {
            let fz = p.zone(part(sid, "field"), 21., 0., RX - 19., 16.);
            self.kept |= fz.hit || fz.held;
            p.plate(21., 0., RX - 19., 16., INK, 1.);
            p.outline(21., 0., RX - 19., 16., AMBER, 0.7);
            p.text(&name, 25., 4., SNOW, 1.);
            if name.is_empty() {
                p.text(&spot.name, 25., 4., ASH, 0.5);
            }
            let cx = p.m.spring(part(sid, "caret"), if name.is_empty() { 0. } else { p.width(&name) + 1. }, MO_CARET.0, MO_CARET.1);
            let blink = if p.m.now * 1.8 % 2. < 1.2 || self.typed < 0.4 { 1. } else { 0. };
            p.fill(25. + cx, 3., 1., 10., AMBER, blink);
        } else {
            let cut = RX - 40.;
            let nz = p.zone(part(sid, "n"), 21., 0., cut - 21., 16.);
            let u = p.m.ease(part(sid, "nu"), f32::from(u8::from(nz.hover)), 26.);
            p.clip(21., 0., cut - 21., 16., |p| {
                p.text(&spot.name, 24., 4., SNOW, 1.);
                p.fill(24., 13., p.width(&spot.name) * u, 1., LINE, 1.);
            });
            if nz.hit {
                self.finish_naming();
                self.naming = Some((spot.id, spot.name.clone()));
                self.kept = true;
                self.typed = 0.;
                self.play(Snd::Click);
            }
            let far = spot.at.distance(self.gui.eye, &self.gui.dim).map_or_else(
                || dimension_name(&spot.at.dimension),
                |d| if d < 2.5 { "Here".into() } else { metres(d) },
            );
            p.text(&far, RX - p.width(&far) - 2., 4., ASH, 1. - e);
            let rz = p.zone(part(sid, "rm"), cut, 0., RX - cut + 4., 16.);
            let rk = p.m.ease(part(sid, "rk"), f32::from(u8::from(rz.hover)), 26.);
            let txt = "Remove";
            p.text(txt, RX - p.width(txt) - 2., 4., mix(ASH, EMBER, 0.35 + 0.65 * rk), e);
            if rz.hit {
                let id = spot.id;
                self.change_book(|b| b.spots.retain(|s| s.id != id));
                self.play(Snd::Off);
            }
        }
        p.pop();
    }
}
