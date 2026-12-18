'use strict';
// ---- Look -------------------------------------------------------------
const INK = 0x121117, NIGHT = 0x1B1A22, SLATE = 0x2D2B38, DUSK = 0x3A3746, LINE = 0x545064, ASH = 0xACA6B8, SNOW = 0xF5F0E8, AMBER = 0xFFB445, EMBER = 0xF0714C;
const INKS = [SNOW, AMBER, 0x86D6A4, 0x86BDF5, 0xEBA3CE, EMBER];
const ICON = {
  find: ['.###...', '#...#..', '#...#..', '#...#..', '.###...', '....##.', '.....##'], x: ['#...#', '.#.#.', '..#..', '.#.#.', '#...#'],
  undo: ['..#....', '.##....', '######.', '.##...#', '..#...#', '...###.'], skull: ['.#####.', '#######', '#..#..#', '#######', '.##.##.', '.#.#.#.'],
};
// ---- What the mod does --------------------------------------------------
const tog = (k, label, v) => ({ k, type: 'toggle', label, v }), seg = (k, label, items, v) => ({ k, type: 'seg', label, items, v });
const sld = (k, label, min, max, step, v, unit) => ({ k, type: 'slider', label, min, max, step, v, unit }), key = (k, label, v) => ({ k, type: 'key', label, v });
const look = () => [{ k: 'ink', type: 'ink', label: 'Color', v: 0 }, seg('look', 'Background', ['Plate', 'None'], 0), seg('size', 'Size', ['Small', 'Normal', 'Big'], 1)];
const F = [
  { id: 'coords', g: 'On screen', name: 'Coordinates', icon: 'compass_20', on: true, desc: 'Where you are, which way you face, and the biome.', words: 'xyz position where am i location direction facing biome nether', o: [tog('biome', 'Biome and direction', true), tog('nether', 'Nether position', false), ...look()] },
  { id: 'clock', g: 'On screen', name: 'Clock', icon: 'clock_20', on: true, desc: 'The time in your world, so you know when to head home.', words: 'time day night', o: [tog('h24', '24-hour clock', false), tog('day', 'Day number', true), ...look()] },
  { id: 'perf', g: 'On screen', name: 'Speed', icon: 'comparator', on: false, desc: 'Frames per second, and the delay to the server.', words: 'fps ping lag latency performance ms frames', o: [tog('ping', 'Ping', true), ...look()] },
  { id: 'gear', g: 'On screen', name: 'Armor and tools', icon: 'diamond_chestplate', on: true, desc: 'How much use is left in what you wear and hold.', words: 'durability gear equipment pickaxe sword health', o: [seg('mode', 'Show', ['Uses', 'Percent'], 0), sld('warn', 'Warn below', 0, 50, 5, 10, '%'), ...look()] },
  { id: 'effects', g: 'On screen', name: 'Effects', icon: 'potion', on: true, desc: 'Active potion effects and the time they have left.', words: 'potion beacon timer speed strength buff', o: [sld('soon', 'Blink before it ends', 0, 30, 5, 10, ' s'), ...look()] },
  { id: 'food', g: 'On screen', name: 'Hidden hunger', icon: 'golden_carrot', on: true, desc: 'A thin bar under your food shows saturation, which runs out first.', words: 'saturation food hunger eat appleskin', o: [tog('eat', 'Preview what food gives', true)] },
  { id: 'places', g: 'In the world', name: 'Waypoints', icon: 'ender_eye', on: true, desc: 'Mark a spot and find your way back to it.', words: 'waypoint marker home base map location', o: [{ k: 'list', type: 'places' }, seg('dist', 'Show name', ['Looking', 'Always'], 0), key('key', 'Shortcut', 'B')] },
  { id: 'death', g: 'In the world', name: 'Last death', icon: 'recovery_compass_16', on: true, desc: 'Marks where you died until you get your things back.', words: 'die died grave items lost', o: [tog('clear', 'Remove when I get there', true)] },
  { id: 'light', g: 'In the world', name: 'Safe light', icon: 'torch', on: false, desc: 'Shows the blocks where monsters can appear.', words: 'light level overlay spawn mob monsters torches', o: [key('key', 'Show or hide', 'L'), sld('range', 'Distance', 8, 24, 4, 12, ' blocks')] },
  { id: 'zoom', g: 'View', name: 'Zoom', icon: 'spyglass', on: true, desc: 'Hold a key to look closer. Scroll to change how close.', words: 'optifine fov spyglass magnify', o: [key('key', 'Hold to zoom', 'C'), sld('by', 'How close', 2, 10, 1, 4, 'x'), tog('smooth', 'Smooth', true)] },
  { id: 'self', g: 'Daybreak', name: 'Settings', icon: 'sunflower', fixed: true, on: true, desc: 'How the menu itself looks and sounds.', words: 'daybreak preset minimal survival everything sound motion animation blur key menu', o: [{ k: 'set', type: 'preset' }, tog('snd', 'Menu sounds', true), seg('motion', 'Motion', ['Full', 'Less'], reduced ? 1 : 0), sld('blur', 'Blur', 0, 10, 1, 5, ''), key('key', 'Open the menu', 'Right Shift')] },
];
const by = id => F.find(f => f.id === id), opt = (id, k) => by(id).o.find(o => o.k === k)?.v;
const PRESET = [
  { name: 'Minimal', desc: 'Just where and when', ids: ['coords', 'clock', 'zoom'], icons: ['compass_20', 'clock_20'] },
  { name: 'Survival', desc: 'Gear, food and the way home', ids: ['coords', 'clock', 'gear', 'effects', 'food', 'places', 'death', 'zoom'], icons: ['compass_20', 'diamond_chestplate', 'golden_carrot', 'ender_eye'] },
  { name: 'Everything', desc: 'All of it, trim later', ids: F.map(f => f.id), icons: ['compass_20', 'comparator', 'torch', 'potion', 'spyglass'] },
];
const POS = { coords: { ax: 0, ay: 0, x: 6, y: 6 }, clock: { ax: 1, ay: 0, x: 6, y: 6 }, perf: { ax: 0, ay: 0, x: 6, y: 37 }, effects: { ax: 1, ay: 0, x: 6, y: 26 }, gear: { ax: 1, ay: 1, x: 6, y: 6 } };
let PLACES = [{ id: 1, n: 'Home', c: 1, x: .335, y: .53, d: 214 }, { id: 2, n: 'Lava lakes', c: 5, x: .545, y: .585, d: 388 }, { id: 3, n: 'Maple forest', c: 2, x: .06, y: .66, d: 571 }];
const FIRST = JSON.stringify({ pos: POS, o: F.map(f => f.o.map(o => o.v)) });
const st = { open: false, p: 0, wel: false, wp: 0, wsel: 1, sel: 'coords', selT: 9, dir: 1, q: '', scroll: 0, dscroll: 0, drag: null, dragged: false, time: 23150, undo: [], toast: null, toastT: 9, zoom: false, bind: null, hoverF: null, hoverP: null, slow: false, tipT: 0 };
const RECT = {};

// ---- Undo -----------------------------------------------------------------
const snap = () => JSON.stringify({ pos: POS, on: F.map(f => f.on), o: F.map(f => f.o.map(o => o.v)), pl: PLACES });
function load(s) { const d = JSON.parse(s); for (const k in POS) POS[k] = d.pos[k]; F.forEach((f, i) => { f.on = d.on[i]; f.o.forEach((o, j) => o.v = d.o[i][j]); }); PLACES = d.pl; applySelf(); }
function change(fn, before = snap()) { fn(); if (snap() !== before) { st.undo.push(before); if (st.undo.length > 50) st.undo.shift(); } applySelf(); }
const undo = () => { if (st.undo.length) { load(st.undo.pop()); snd.off(); } };
const applySelf = () => { sounds = opt('self', 'snd'); reduced = opt('self', 'motion') === 1; };
function changed(f) { const d = JSON.parse(FIRST), i = F.indexOf(f); return f.o.some((o, j) => o.v !== d.o[i][j] && o.type !== 'places' && o.type !== 'preset') || (POS[f.id] && JSON.stringify(POS[f.id]) !== JSON.stringify(d.pos[f.id])); }
function reset(f) { const d = JSON.parse(FIRST), i = F.indexOf(f); change(() => { f.o.forEach((o, j) => o.v = d.o[i][j]); if (POS[f.id]) POS[f.id] = d.pos[f.id]; }); snd.off(); }
function flip(f) { change(() => f.on = !f.on); f.on ? snd.on() : snd.off(); }
function pick(id) { if (id === st.sel) return; const a = F.findIndex(f => f.id === st.sel), b = F.findIndex(f => f.id === id); st.dir = b > a ? 1 : -1; st.sel = id; st.selT = 0; st.dscroll = 0; st.bind = null; }
function preset(i) { const b = snap(); st.undo.push(b); F.filter(f => !f.fixed && f.on !== PRESET[i].ids.includes(f.id)).forEach((f, n) => setTimeout(() => { f.on = !f.on; blip(380 + n * 45, 480 + n * 45, .04, .035); }, n * 45)); }
const say = t => { st.toast = t; st.toastT = 0; };
function addPlace() { const n = PLACES.length ? Math.max(...PLACES.map(p => p.id)) + 1 : 1; change(() => PLACES.push({ id: n, n: 'Spot ' + n, c: n % 5 + 1, x: .5, y: .56, d: 0 })); snd.drop(); }

// ---- Backdrop ---------------------------------------------------------------
let base = null, soft = [];
function bg(z = 1) { const im = IMG.bg, r = Math.max(cv.width / im.width, cv.height / im.height) * z, w = im.width * r, h = im.height * r; ctx.globalAlpha = 1; ctx.imageSmoothingEnabled = true; ctx.drawImage(im, (cv.width - w) / 2, (cv.height - h) / 2, w, h); }
function vanilla() {
  const x = W / 2 - 91; img('hotbar', x, H - 22, 182, 22); img('hotbar_selection', x - 1, H - 23, 24, 23);
  ['diamond_pickaxe', 'torch', 'golden_carrot', 'ender_eye'].forEach((i, n) => img(i, x + 3 + n * 20, H - 19, 16, 16));
  img('experience_bar_background', x, H - 29, 182, 5); img('experience_bar_progress', x, H - 29, 110, 5, 1, [0, 0, 110, 5]);
  for (let i = 0; i < 10; i++) { img('heart_container', x + i * 8, H - 39, 9, 9); if (i < 8) img('heart_full', x + i * 8, H - 39, 9, 9); if (i === 8) img('heart_half', x + i * 8, H - 39, 9, 9); img(i < 5 ? 'armor_full' : i === 5 ? 'armor_half' : 'armor_empty', x + i * 8, H - 49, 9, 9); const fx = x + 173 - i * 8; img('food_empty', fx, H - 39, 9, 9); if (i < 7) img('food_full', fx, H - 39, 9, 9); if (i === 7) img('food_half', fx, H - 39, 9, 9); }
}
function compose() {
  const main = ctx; const mk = () => { const c = document.createElement('canvas'); c.width = cv.width; c.height = cv.height; return c; };
  base = mk(); ctx = base.getContext('2d'); bg(); vanilla(); soft = [.35, .7, 1.1].map(r => { const c = mk(), g = c.getContext('2d'), b = r * 5 * S; g.filter = `blur(${b}px)`; g.drawImage(base, -b * 2, -b * 2, c.width + b * 4, c.height + b * 4); return c; }); ctx = main;
}

// ---- The sky: the header shows the real time of day ----------------------------
const SKY = [[0, 0x7B94D6, 0xFFC187], [1800, 0x78A8F2, 0xC3DCFF], [10500, 0x78A8F2, 0xC3DCFF], [12600, 0x4C4F8F, 0xFF8C50], [14000, 0x0E0F20, 0x232749], [21800, 0x0E0F20, 0x232749], [23000, 0x3A4684, 0xF59048], [24000, 0x7B94D6, 0xFFC187]];
const skyAt = t => { let i = 0; while (SKY[i + 1][0] < t) i++; const k = (t - SKY[i][0]) / (SKY[i + 1][0] - SKY[i][0]); return [mix(SKY[i][1], SKY[i + 1][1], k), mix(SKY[i][2], SKY[i + 1][2], k)]; };
const hill = (i, a, b) => Math.round(Math.sin(i * a + b) * 1.8 + Math.sin(i * a * 2.3 + b * 3) * 1.1);
function sky(x, y, w, h, split, rise, path) {
  const t = st.time, [a, b] = skyAt(t), n = 9, night = clamp(1 - lum(b) * 2.4);
  for (let i = 0; i < n; i++) { const c = mix(a, b, Math.pow(i / (n - 1), 1.5)), y0 = y + h * i / n, y1 = y + h * (i + 1) / n; if (!i) { fill(x + 1, y, w - 2, 1, c); fill(x, y + 1, w, y1 - y - 1, c); } else fill(x, y0, w, y1 - y0, c); }
  if (night > 0) for (let i = 0; i < 46; i++) fill(x + 3 + (i * 73.7 + i * i * 3.1) % (w - 6), y + 2 + (i * 31.3) % (h - 14), 1, 1, 0xDDE3FF, night * (.35 + (i % 4) * .18));
  const f = ((t + 1000) % 24000) / 14000, m = ((t + 11000) % 24000) / 10000, at = v => [x + lerp(path[0], path[1], v), y + h - 13 - Math.sin(v * Math.PI) * (h - 22) + rise * 22];
  clip(x, y, w, h, () => {
    if (f <= 1) { const [sx, sy] = at(f); fill(sx - 5, sy - 5, 10, 10, 0xFFE3A0); fill(sx - 4, sy - 4, 8, 8, 0xFFF8E2); }
    if (m <= 1) { const [sx, sy] = at(m); fill(sx - 4, sy - 4, 8, 8, 0xC6CFE6); fill(sx - 2, sy - 2, 2, 2, 0xA3AECC); fill(sx + 1, sy + 1, 2, 1, 0xA3AECC); }
    const far = mix(b, NIGHT, .62); for (let i = 0; i * 5 < w; i++) { const q = 7 + hill(i, .42, 1.3); fill(x + i * 5, y + h - q, Math.min(5, w - i * 5), q, far); }
    for (let i = 0; i * 7 < w; i++) { const q = Math.max(1, 3 + hill(i, .36, 4.2)), X = x + i * 7, e = Math.min(X + 7, x + w), s = x + split; if (X < s) fill(X, y + h - q, Math.min(e, s) - X, q, NIGHT); if (e > s) fill(Math.max(X, s), y + h - q, e - Math.max(X, s), q, SLATE); }
  });
}
const onSky = () => lum(mix(...skyAt(st.time), .3)) > .56 ? { c: 0x2B2338, sh: false } : { c: SNOW, sh: true };

// Opens along the horizon: a line of light runs out, then sky and ground unfold from it.
function unfold(p, x, y, w, h, head, split, id, path, ground, over) {
  const e1 = outCubic(p / .4), e2 = outCubic((p - .18) / .82), hy = y + head, hw = w / 2 * e1, cx = x + w / 2, top = hy - head * e2, bot = hy + (h - head) * e2;
  if (p <= 0) return;
  zone(id, x, top, w, bot - top);
  fill(cx - hw + 2, bot, hw * 2 - 4, 3, INK, .45 * e2);
  clip(cx - hw, top, hw * 2, bot - top, () => {
    fill(x, hy, split, h - head - 1, NIGHT); fill(x + 1, y + h - 1, split - 1, 1, NIGHT); fill(x + split, hy, w - split, h - head - 1, SLATE); fill(x + split, y + h - 1, w - split - 1, 1, SLATE);
    sky(x, y, w, head, split, 1 - spring(id + 'rise', e2 > .3 ? 1 : 0, 2.4, .72, 0), path);
    push(x, y + (1 - e2) * 6); over(e2); pop();
    push(x, hy - (1 - e2) * 16); ground(e2, h - head); pop();
  });
  if (e2 < 1) fill(cx - hw, hy - 1, hw * 2, 1, 0xFFE3A0, 1 - e2);
}

// ---- Controls -------------------------------------------------------------------
// The switch is a small window on a horizon: on, the sun is up.
function sun(id, x, y, on, z) {
  const w = 20, hh = 11, h = ease(id + 'h', z.hov ? 1 : 0, 24), t = spring(id + 't', on ? 1 : 0, 4.6, .52), pr = ease(id + 'p', z.act ? 1 : 0, 60), k = clamp(t);
  push(0, pr); box(x, y, w, hh, mix(mix(DUSK, LINE, h), mix(0x6A5568, 0x8C7384, h), k));
  clip(x + 1, y + 1, w - 2, hh - 2, () => {
    fill(x, y, w, 4, mix(0x17161D, 0x655F94, k)); fill(x, y + 4, w, 2, mix(0x1B1A22, 0xC98066, k)); fill(x, y + 6, w, 5, mix(0x201E28, 0xF5AE62, k));
    const sx = x + w / 2 - 2.5 + (t - .5) * 5, sy = lerp(y + hh - 4, y + 2.6, t) - h * (on ? -.8 : 1.6); fill(sx, sy, 5, 5, mix(0x7B7588, 0xFFF6DC, k));
    fill(x, y + hh - 3, w, 3, mix(0x413D4E, 0x3B2A33, k));
  }); pop();
}
function segs(id, rx, y, o) {
  const ws = o.items.map(i => tw(i) + 12), w = ws.reduce((a, b) => a + b, 0), x = rx - w; let X = x, tx = 0; box(x, y, w, 15, INK);
  ws.forEach((v, i) => { if (i < o.v) tx += v; });
  const right = tx > (SP.get(id + 'a')?.x ?? tx), a = spring(id + 'a', tx, right ? 5.5 : 9, .82), b = spring(id + 'b', tx + ws[o.v], right ? 9 : 5.5, .82); box(x + a + 1, y + 1, b - a - 2, 13, LINE);
  o.items.forEach((n, i) => { const z = zone(id + i, X, y, ws[i], 15), h = ease(id + i + 'h', z.hov ? 1 : 0, 24), p = ease(id + i + 'p', z.act ? 1 : 0, 60); text(n, X + 6, y + 4 + p, mix(i === o.v ? SNOW : ASH, SNOW, h)); if (z.hit && i !== o.v) { change(() => o.v = i); snd.click(); } X += ws[i]; });
}
function slide(id, rx, y, o, sw) {
  const x = rx - sw, z = zone(id, x - 4, y, sw + 8, 15); if (z.hit) st.pre = snap();
  if (z.act) { const v = Math.round((o.min + clamp((M.x - T.x) / T.s - x, 0, sw) / sw * (o.max - o.min)) / o.step) * o.step; if (v !== o.v) { o.v = v; snd.tick(); kick(id + 'g', 5); } }
  if (z.up) { const pre = st.pre; change(() => { }, pre); }
  const n = (o.v - o.min) / (o.max - o.min), t = spring(id + 't', n, z.act ? 14 : 7, .85), g = spring(id + 'g', z.act ? 1 : z.hov ? .5 : 0, 7, .5), steps = (o.max - o.min) / o.step;
  if (steps <= 10) for (let i = 0; i <= steps; i++) fill(x + i / steps * (sw - 1), y + 11, 1, 1, LINE, .9);
  fill(x, y + 6, sw, 3, INK); fill(x, y + 6, sw * t, 3, AMBER); const w = 5 + g, hh = 9 + g * 2, cx = clamp(sw * t, 1, sw - 1);
  fill(x + cx - w / 2, y + 7.5 + hh / 2, w, 1, INK, .8); box(x + cx - w / 2, y + 7.5 - hh / 2, w, hh, SNOW);
}
function inks(id, rx, y, o) {
  const x = rx - INKS.length * 14 + 2, r = spring(id + 'r', o.v, 7, .7); frame(x + r * 14 - 2, y, 14, 15, SNOW);
  INKS.forEach((c, i) => { const z = zone(id + i, x + i * 14 - 2, y, 14, 15), h = spring(id + i + 'h', z.hov ? 1 : 0, 8, .45); fill(x + i * 14, y + 12, 10, 1, INK, .7); box(x + i * 14, y + 2.5 - h * 1.5 + (z.act ? 2 : 0), 10, 10, c); if (z.hit && o.v !== i) { change(() => o.v = i); snd.click(); kick(id + i + 'h', -18); } });
}
function keycap(id, rx, y, o) {
  const wait = st.bind === id, s = wait ? 'Press a key' : o.v, w = spring(id + 'w', tw(s) + 14, 7, .8), x = rx - w, z = zone(id, x, y - 1, w, 17), h = ease(id + 'h', z.hov ? 1 : 0, 24), d = spring(id + 'd', z.act || wait ? 1 : 0, 10, .55) * 2;
  box(x, y + 2, w, 14, INK); box(x, y + d, w, 14, wait ? AMBER : mix(DUSK, LINE, h)); if (!wait) fill(x + 1, y + d, w - 2, 1, LINE, .9); clip(x + 2, y, w - 4, 18, () => text(s, x + w / 2 - tw(s) / 2, y + 3 + d, wait ? INK : SNOW));
  if (z.hit) { st.bind = wait ? null : id; st.bindO = o; snd.click(); }
}
function tbtn(id, x, y, label, show, o = {}) {
  const v = ease(id + 'v', show ? 1 : 0, 22), w = tw(label) + (o.icon ? 22 : 12); if (v < .02) return w; const z = show ? zone(id, x, y, w, 15) : {}, h = ease(id + 'h', z.hov ? 1 : 0, 24), p = z.act ? 1 : 0, c = o.fill ? mix(AMBER, 0xFFD084, h) : DUSK;
  push(0, (1 - v) * 4 + p, 1, v); if (o.fill) { if (!p) box(x, y + 1, w, 15, 0xB5732A); box(x, y, w, 15, c); } else box(x, y, w, 15, o.plain ? mix(DUSK, LINE, h) : c, o.plain ? 1 : h); const tc = o.fill ? INK : mix(ASH, SNOW, h); if (o.icon) bits(x + 6, y + 4, ICON[o.icon], tc); text(label, x + (o.icon ? 16 : 6), y + 4, tc); pop(); if (z.hit) o.go(); return w;
}

// ---- Feature list ------------------------------------------------------------------
function score(f, q) { if (!q) return 0; const n = f.name.toLowerCase(), i = n.indexOf(q); if (i === 0) return 0; if (i > 0) return n[i - 1] === ' ' ? 1 : 2; return f.words.split(' ').some(w => w.startsWith(q)) || (q.length > 2 && f.words.includes(q)) ? 3 : -1; }
const shown = () => { const q = st.q.trim().toLowerCase(); return F.map(f => [f, score(f, q)]).filter(r => r[1] >= 0).sort((a, b) => a[1] - b[1]).map(r => r[0]); };
function list(w, h) {
  const q = st.q.trim().toLowerCase(), vis = shown(), at = {}, heads = {}; let y = 5, g = null;
  for (const f of vis) { if (!q && f.g !== g) { g = f.g; if (y > 5) y += 5; heads[g] = y; y += 12; } at[f.id] = y; y += 20; }
  const max = Math.max(0, y + 4 - h); st.scroll = clamp(st.scroll, 0, max); if (M.wheel && over(0, 0, w, h)) { st.scroll = clamp(st.scroll + M.wheel * .4, 0, max); M.wheel = 0; st.bar = 1; }
  if (st.see) { const t = at[st.see]; if (t !== undefined) st.scroll = clamp(st.scroll, t + 26 - h, t - 18); st.see = null; }
  const sc = ease('scroll', st.scroll, 26); let hov = null;
  clip(0, 0, w, h, () => {
    push(0, -sc);
    const sy = at[st.sel], a = ease('selA', sy === undefined ? 0 : 1, 24), dn = sy > (SP.get('selT')?.x ?? sy), t = spring('selT', sy ?? SP.get('selT')?.x ?? 0, dn ? 5.2 : 9, .82), b = spring('selB', (sy ?? (SP.get('selB')?.x ?? 20) - 20) + 20, dn ? 9 : 5.2, .82);
    fill(5, t, w - 5, b - t, SLATE, a); fill(4, t + 1, 1, b - t - 2, SLATE, a);
    for (const G of new Set(F.map(f => f.g))) { const v = ease('g' + G, heads[G] === undefined ? 0 : 1, 22); if (v > .02) text(G, 9, spring('gy' + G, heads[G] ?? SP.get('gy' + G)?.x ?? 0, 6, .9) + 2, ASH, { a: v * .75 }); }
    for (const f of F) {
      const live = at[f.id] !== undefined, v = ease('rv' + f.id, live ? 1 : 0, 24), ry = spring('ry' + f.id, at[f.id] ?? SP.get('ry' + f.id)?.x ?? 0, 5.5, .85); if (v < .02) continue;
      const z = live ? zone('row' + f.id, 4, ry, w - 4, 20) : {}, me = z.hov || hot === 'tg' + f.id; if (me) hov = f.id; const hi = me || st.hoverEl === f.id, e = ease('rh' + f.id, hi ? 1 : 0, 26), hop = spring('ri' + f.id, hi ? 1 : 0, 6.5, .38), on = ease('ro' + f.id, f.on ? 1 : 0, 18), p = ease('rp' + f.id, z.act ? 1 : 0, 60);
      push(0, ry + p, 1, v); if (f.id !== st.sel) box(4, 0, w - 8, 20, SLATE, e * .65);
      fill(11, 18, 10 - hop * 1.5, 1, INK, .35 + .25 * hop); const ia = lerp(.5, 1, on); if (f.icon === 'potion') { img('potion_overlay', 8, 2 - hop * 2.2, 16, 16, ia); }
      img(f.icon, 8, 2 - hop * 2.2, 16, 16, ia);
      const c = mix(mix(ASH, SNOW, on), SNOW, e), i = q ? f.name.toLowerCase().indexOf(q) : -1, name = f.name; if (i < 0) text(name, 29, 6, c); else { const A = name.slice(0, i), B = name.slice(i, i + q.length), x1 = 29 + (A ? tw(A) + 1 : 0); text(A, 29, 6, c); text(B, x1, 6, AMBER); text(name.slice(i + q.length), x1 + tw(B) + 1, 6, c); }
      pop();
      if (!f.fixed) { push(0, ry, 1, v); const tz = live ? zone('tg' + f.id, w - 32, 1, 30, 18) : {}; sun('s' + f.id, w - 28, 4.5, f.on, tz); if (tz.hit) { flip(f); pick(f.id); } pop(); }
      if (z.hit) { pick(f.id); snd.click(); kick('ri' + f.id, 16); }
    }
    pop();
    if (!vis.length) { const L = wrap('Nothing matches "' + st.q + '". Try "armor" or "time".', w - 22); L.forEach((l, i) => text(l, 11, 12 + i * 11, ASH)); }
    st.bar = Math.max(0, (st.bar ?? 0) - dt * .9); if (max) { const bh = h * h / (y + 4); fill(w - 3, sc / max * (h - bh - 4) + 2, 2, bh, LINE, clamp(st.bar * 3)); }
  });
  st.hoverF = hov;
}
const over = (x, y, w, h) => !active && M.x >= T.x + x * T.s && M.x < T.x + (x + w) * T.s && M.y >= T.y + y * T.s && M.y < T.y + (y + h) * T.s;

// ---- Options for the chosen feature ------------------------------------------------------
function detail(w, h) {
  const f = by(st.sel), rx = w - 12, foot = h - 21; st.selT += dt; let y = 10, n = 0; st.hoverP = null;
  if (M.wheel && over(0, 0, w, h)) { st.dscroll = Math.max(0, st.dscroll + M.wheel * .4); M.wheel = 0; } const ds = ease('ds' + f.id, st.dscroll, 26);
  const row = (rh, fn) => { const t = reduced ? 1 : outCubic((st.selT - n++ * .02) / .17); push(0, y + (1 - t) * 8 * st.dir, 1, t); fn(); pop(); y += rh; };
  clip(0, 0, w, foot, () => {
    push(0, -ds);
    row(15, () => { const z = f.fixed ? {} : zone('dt' + f.id, 8, -4, w - 16, 16), e = ease('dth', z.hov ? 1 : 0, 24); text(f.name, 12, 0, SNOW); if (!f.fixed) { text(f.on ? 'On' : 'Off', rx - 26 - tw(f.on ? 'On' : 'Off'), 0, mix(f.on ? AMBER : ASH, SNOW, e * .4)); sun('d' + f.id, rx - 20, -2, f.on, z); if (z.hit) flip(f); } });
    const L = wrap(f.desc, w - 24); row(L.length * 10 + 9, () => L.forEach((l, i) => text(l, 12, i * 10, ASH)));
    for (const o of f.o) {
      const id = f.id + '.' + o.k;
      if (o.type === 'places') { places(row, w, rx); continue; }
      if (o.type === 'preset') { row(33, () => { text('Start again from', 12, 0, ASH); let X = 12; [0, 1, 2].forEach(i => X += tbtn(id + i, X, 12, PRESET[i].name, true, { go: () => preset(i), plain: true }) + 3); }); continue; }
      const val = o.type === 'slider' ? Math.max(tw(o.max + o.unit), tw(o.v + o.unit)) + 8 : 0, need = { toggle: 20, ink: 84, key: tw(o.v + '') + 14, seg: (o.items ?? []).reduce((a, i) => a + tw(i) + 12, 0), slider: 46 + val }[o.type], low = 12 + tw(o.label) + 8 + need > rx;
      row(low ? 32 : 19, () => {
        const z = o.type === 'toggle' ? zone(id, 8, -2, w - 16, 18) : { hov: over(8, -2, w - 16, low ? 31 : 18) || (active ?? '').startsWith(id) }, e = ease(id + 'l', z.hov ? 1 : 0, 24); text(o.label, 12, low ? 0 : 4, mix(ASH, SNOW, e)); if (low) push(0, 12);
        if (o.type === 'toggle') { sun(id, rx - 20, 2, o.v, z); if (z.hit) { change(() => o.v = !o.v); o.v ? snd.on() : snd.off(); } }
        if (o.type === 'seg') segs(id, low ? 12 + need : rx, 0, o); if (o.type === 'ink') inks(id, low ? 12 + need : rx, 0, o); if (o.type === 'key') keycap(id, low ? 12 + need : rx, -1, o);
        if (o.type === 'slider') { const s = o.v + o.unit, sw = low ? rx - val - 14 : Math.min(80, rx - val - 20 - tw(o.label)); text(s, rx - tw(s), 4, mix(SNOW, AMBER, active === id ? 1 : 0)); slide(id, rx - val, 0, o, sw); }
        if (low) pop();
      });
    }
    pop();
  });
  const max = Math.max(0, y + 2 - foot); st.dscroll = Math.min(st.dscroll, max); if (max && ds < max - 2) fill(12, foot - 1, w - 24, 1, LINE, .5);
  tbtn('undo', 8, h - 19, 'Undo', st.undo.length > 0, { icon: 'undo', go: undo }); const R = 'Reset ' + f.name.toLowerCase(); tbtn('reset' + f.id, rx + 4 - tw(R) - 12, h - 19, R, changed(f), { go: () => reset(f) });
}
function places(row, w, rx) {
  for (const p of PLACES) row(16, () => {
    const hv = over(8, -2, w - 16, 16), e = ease('pl' + p.id, hv ? 1 : 0, 26), g = spring('pg' + p.id, 1, 5, .7, 0); if (hv) st.hoverP = p.id; push(0, (1 - g) * -6, 1, clamp(g)); box(8, -2, w - 16, 16, DUSK, e * .7);
    gem(16, 5.5, INKS[p.c], 1, e); text(p.n, 25, 2, SNOW); const s = p.d + ' m'; text(s, rx - tw(s) - 4, 2, ASH, { a: 1 - e }); pop();
    const z = zone('rm' + p.id, rx - 46, -2, 46, 16), k = ease('rk' + p.id, z.hov ? 1 : 0, 26); text('Remove', rx - tw('Remove') - 4, 2, mix(ASH, EMBER, k), { a: e }); if (z.hit) { change(() => PLACES = PLACES.filter(v => v !== p)); snd.off(); }
  });
  row(24, () => tbtn('addp', 12, 4, 'Mark this spot', true, { fill: true, go: addPlace }));
}

// ---- Things in the world --------------------------------------------------------------------
function gem(x, y, c, a = 1, big = 0) { const r = [1, 3, 5, 7, 5, 3, 1]; r.forEach((n, i) => fill(x - n / 2 - .5, y - 4 + i, n + 1, 2, INK, a * .55)); r.forEach((n, i) => fill(x - n / 2, y - 3.5 + i, n, 1, i < 3 ? mix(c, 0xFFFFFF, .35) : c, a)); if (big > .02) fill(x - .5, y - .5, 1, 1, 0xFFFFFF, big); }
function marker(id, x, y, name, d, c, on, icon) {
  const v = spring('mv' + id, on ? 1 : 0, 4.5, .6, 0); if (v < .02) return; const menu = st.p > .5, mx = menu || st.wp > 0 ? M.x : W / 2, my = menu || st.wp > 0 ? M.y : H / 2; const ghost = st.hoverF === (icon ? 'death' : 'places'), want = st.hoverP === id || ghost || opt('places', 'dist') === 1 || Math.hypot(mx - x, my - y) < 24 && hotNext === null;
  const u = spring('mu' + id, want ? 1 : 0, 5.5, .75), s = name + '  ' + d + ' m', w = tw(s) + 18; push(x, y - (1 - v) * 26 - spring('mb' + id, st.hoverP === id ? 3 : 0, 5, .4), 1, clamp(v));
  if (u > .03) clip(-7, -8, 7 + w * clamp(u), 16, () => { box(-6, -7, w, 14, NIGHT, .82); text(s.split('  ')[0], 8, -3.5, SNOW, { a: u }); text(d + ' m', 8 + tw(name) + 5, -3.5, ASH, { a: u }); });
  icon ? (bits(-4.5, -4, ICON.skull, INK, .5), bits(-3.5, -3.5, ICON.skull, c)) : gem(0, 0, c, 1, u); pop();
}
// ---- Things on screen ------------------------------------------------------------------------
const clockText = h24 => { const m = Math.floor((st.time + 6000) % 24000 / 1000 * 60), H_ = Math.floor(m / 60), mm = String(m % 60).padStart(2, '0'); return h24 ? H_ + ':' + mm : (H_ % 12 || 12) + ':' + mm + (H_ < 12 ? ' am' : ' pm'); };
const GEAR = [['iron_helmet', 165, 165], ['diamond_chestplate', 402, 528], ['iron_boots', 88, 195], ['diamond_pickaxe', 109, 1561]], FX = [['speed', 'Speed II', 94], ['fire_resistance', 'Fire Resistance', 21]];
let fps = 120;
const EL = {
  coords(c, dry) { const P = [['X', '-1797'], ['Y', '71'], ['Z', '799']]; let x = 0; for (const [k, v] of P) { if (!dry) { text(k, x, 0, ASH, { sh: 1 }); text(v, x + 9, 0, c, { sh: 1 }); } x += 9 + tw(v) + 9; } let w = x - 9, h = 8; const ln = s => { if (!dry) text(s, 0, h + 3, ASH, { sh: 1 }); w = Math.max(w, tw(s)); h += 11; }; if (opt('coords', 'biome')) ln('Cherry grove, facing east'); if (opt('coords', 'nether')) ln('Nether: -225, 100'); return [w, h]; },
  clock(c, dry) { const s = clockText(opt('clock', 'h24')), d = opt('clock', 'day') ? 'Day 14' : '', day = (st.time + 1000) % 24000 < 14000; if (!dry) { fill(0, 1, 6, 6, day ? AMBER : 0xC6CFE6); fill(1, 2, 4, 4, day ? 0xFFE3A0 : 0xE6EBF7); text(s, 11, 0, c, { sh: 1 }); if (d) text(d, 11 + tw(s) + 8, 0, ASH, { sh: 1 }); } return [11 + tw(s) + (d ? 8 + tw(d) : 0), 8]; },
  perf(c, dry) { const a = fps + '', b = opt('perf', 'ping') ? '24' : ''; let x = 0; const u = (n, k) => { if (!dry) { text(n, x, 0, c, { sh: 1 }); text(k, x + tw(n) + 4, 0, ASH, { sh: 1 }); } x += tw(n) + 4 + tw(k) + 8; }; u(a, 'fps'); if (b) u(b, 'ms'); return [x - 8, 8]; },
  gear(c, dry) { let w = 0; GEAR.forEach(([i, n, m], k) => { const r = n / m, s = opt('gear', 'mode') ? Math.round(r * 100) + '%' : n + '', low = r * 100 < opt('gear', 'warn'); w = Math.max(w, 21 + tw('1561')); if (!dry) { img(i, 0, k * 17, 16, 16); text(s, 21, k * 17 + 4, low ? mix(EMBER, 0xFFD0B8, .5 + .5 * Math.sin(now * 5)) : c, { sh: 1 }); } }); return [w, GEAR.length * 17 - 1]; },
  effects(c, dry) { const z = 18 * Math.round(S * .5) / S; let w = 0; FX.forEach(([i, n, t], k) => { const left = Math.max(0, Math.ceil(t - now % t)), s = Math.floor(left / 60) + ':' + String(left % 60).padStart(2, '0'), soon = left <= opt('effects', 'soon'); w = Math.max(w, z + 5 + tw(n) + 8 + tw('0:00')); if (!dry) { const y = k * (z + 3); img(i, 0, y, z, z); text(n, z + 5, y + z / 2 - 4, c, { sh: 1 }); } }); if (!dry) FX.forEach(([i, n, t], k) => { const left = Math.max(0, Math.ceil(t - now % t)), s = Math.floor(left / 60) + ':' + String(left % 60).padStart(2, '0'), soon = left <= opt('effects', 'soon'); text(s, w - tw(s), k * (z + 3) + z / 2 - 4, ASH, { sh: 1, a: soon ? .45 + .55 * Math.abs(Math.cos(now * 4)) : 1 }); }); return [w, FX.length * (z + 3) - 3]; },
};
const inset = 6;
function element(id) {
  const f = by(id), plate = opt(id, 'look') === 0, c = INKS[opt(id, 'ink')], sz = [(S - 1) / S, 1, (S + 1) / S][opt(id, 'size')], pd = plate ? 5 : 1;
  const on = st.wp > 0 && st.wel ? PRESET[st.wsel].ids.includes(id) : f.on, v = spring('ev' + id, on ? 1 : 0, 4.6, .78, 0), gh = ease('eg' + id, !on && st.open && st.hoverF === id ? 1 : 0, 18);
  const [cw, ch] = EL[id](c, true), w = (cw + pd * 2) * sz, h = (ch + pd * 2) * sz, P = POS[id], edit = st.open && st.p > .4 || st.drag;
  let tx = P.ax === 0 ? P.x : P.ax === 1 ? W - P.x - w : W / 2 + P.x - w / 2, ty = P.ay === 0 ? P.y : P.ay === 1 ? H - P.y - h : H / 2 + P.y - h / 2; tx = clamp(tx, 0, W - w); ty = clamp(ty, 0, H - h);
  if (st.drag === id) { const s = magnet(id, M.x - st.gx, M.y - st.gy, w, h); tx = s[0]; ty = s[1]; }
  const go = st.drag === id ? 15 : 6.5, x = spring('ex' + id, tx, go, .8), y = spring('ey' + id, ty, go, .8), a = Math.max(clamp(v), gh * .55), rv = Math.max(clamp(v, 0, 1.02), gh); RECT[id] = on ? [x, y, w, h] : null; if (a < .02) return;
  const z = edit && on ? zone('el' + id, x - 2, y - 2, w + 4, h + 4) : {}; if (z.hov || st.drag === id) st.hoverEl = id;
  if (z.hit) { st.pre = snap(); st.gx = M.x - tx; st.gy = M.y - ty; st.sx = M.x; st.sy = M.y; }
  if (z.act && !st.drag && Math.hypot(M.x - st.sx, M.y - st.sy) > 3) { st.drag = id; st.dragged = true; snd.snap(); }
  if (z.hov && M.wheel) { const o = f.o.find(o => o.k === 'size'), n = clamp(o.v - Math.sign(M.wheel), 0, 2); if (n !== o.v) { change(() => o.v = n); snd.tick(); } M.wheel = 0; }
  if (z.up) { if (st.drag === id) drop(id, tx, ty, w, h); else { pick(id); st.q = ''; st.see = id; snd.click(); kick('ri' + id, 16); } }
  const lift = spring('el' + id, st.drag === id ? 1 : 0, 7, .6), left = P.ax !== 1, W_ = w * rv;
  clip(left ? x - 8 : x + w - W_ - 8, y - 10, W_ + 16, h + 24, () => { push(x, y - lift * 2, sz, a); if (plate) { if (lift > .02) box(1, 1 + lift * 3, cw + pd * 2, ch + pd * 2, INK, .5 * lift); box(0, 0, cw + pd * 2, ch + pd * 2, NIGHT, .78); } push(pd, pd); EL[id](c, false); pop(); pop(); });
  const s = ease('bs' + id, edit && on && (z.hov || st.drag === id || st.hoverF === id) ? 1 : 0, 26), q = ease('bq' + id, st.open && st.sel === id && (on || gh > .5) ? 1 : 0, 22), k = Math.max(s, q), o = spring('bo' + id, s > .5 ? 2 : 4, 8, .5);
  if (k > .02) corners(x - o, y - o - lift * 2, w + o * 2, h + o * 2, q > .5 ? AMBER : SNOW, k * (st.p > 0 || st.drag ? 1 : 0));
}
function corners(x, y, w, h, c, a) { for (const [X, Y, sx, sy] of [[x, y, 1, 1], [x + w, y, -1, 1], [x, y + h, 1, -1], [x + w, y + h, -1, -1]]) { fill(sx > 0 ? X : X - 5, sy > 0 ? Y : Y - 1, 5, 1, c, a); fill(sx > 0 ? X : X - 1, sy > 0 ? Y + 1 : Y - 5, 1, 4, c, a); } }
let GX = null, GY = null;
function magnet(id, x, y, w, h) {
  const cx = [[inset, inset], [W - inset - w, W - inset], [W / 2 - w / 2, W / 2]], cy = [[inset, inset], [H - inset - h, H - inset], [H / 2 - h / 2, H / 2]];
  for (const k in RECT) if (k !== id && RECT[k]) { const [a, b, c, d] = RECT[k]; cx.push([a, a], [a + c - w, a + c]); cy.push([b, b], [b + d - h, b + d], [b + d + 2, b + d + 1], [b - h - 2, b - 1]); }
  if (x < inset) x = inset; if (x > W - inset - w) x = W - inset - w; if (y < inset) y = inset; if (y > H - inset - h) y = H - inset - h; const best = (v, L) => { let r = null; for (const [p, g] of L) { const d = Math.abs(v - p); if (d < 5 && (!r || d < r[2])) r = [p, g, d]; } return r; }, a = best(x, cx), b = best(y, cy);
  if ((a && a[1] !== GX) || (b && b[1] !== GY)) snd.snap(); GX = a ? a[1] : null; GY = b ? b[1] : null; st.gxL = GX ?? st.gxL; st.gyL = GY ?? st.gyL; return [clamp(a ? a[0] : x, 0, W - w), clamp(b ? b[0] : y, 0, H - h)];
}
function drop(id, x, y, w, h) { const ax = x + w / 2 < W / 3 ? 0 : x + w / 2 > W * 2 / 3 ? 1 : .5, ay = y + h / 2 < H / 3 ? 0 : y + h / 2 > H * 2 / 3 ? 1 : .5; change(() => POS[id] = { ax, ay, x: ax === 0 ? x : ax === 1 ? W - x - w : x + w / 2 - W / 2, y: ay === 0 ? y : ay === 1 ? H - y - h : y + h / 2 - H / 2 }, st.pre); st.drag = null; GX = GY = null; pick(id); st.see = id; snd.drop(); }
function guides() { const a = ease('ga', GX === null ? 0 : 1, 30), b = ease('gb', GY === null ? 0 : 1, 30), cy = M.y, cx = M.x; if (a > .02) { fill(st.gxL - .5, cy - (cy) * a, 1, H * a, AMBER, a * .8); } if (b > .02) fill(cx - cx * b, st.gyL - .5, W * b, 1, AMBER, b * .8); }
function saturation() { const v = spring('food', (st.wel ? PRESET[st.wsel].ids.includes('food') : by('food').on) ? 1 : st.hoverF === 'food' ? .5 : 0, 5, .8, 0); if (v < .02) return; const w = 81 * .62 * v, x = W / 2 + 91; fill(x - 81, H - 41, 81, 1, INK, .5 * clamp(v)); fill(x - w, H - 41, w, 1, AMBER); if (st.hoverF === 'food') corners(x - 84, H - 44, 87, 17, SNOW, 1); }

// ---- The two screens ---------------------------------------------------------------------------
const HEAD = 36;
function menu() {
  const want = st.open && !st.drag; st.p = reduced ? +want : clamp(st.p + dt / (want ? .28 : -.16)); if (st.p <= 0) return;
  const w = clamp(Math.round(W * .46), 304, 392), h = Math.round(clamp(H * .54, 176, 256)), x = Math.round((W - w) / 2), y = Math.round((H - h) / 2 - 8), lw = 144;
  unfold(st.p, x, y, w, h, HEAD, lw, 'panel', [118, w - 136], (e, gh) => { push(0, 0, 1, clamp(e * 1.6 - .5)); list(lw, gh); push(lw, 0); detail(w - lw, gh); pop(); pop(); }, e => {
    const s = onSky(); text('Daybreak', 12, 10, s.c, { s: 2, sh: s.sh, a: e }); const sw = 112, sx = w - sw - 10, z = zone('find', sx, 9, sw, 17), hv = ease('fh', z.hov || st.q ? 1 : 0, 22); box(sx, 9, sw, 17, INK, lerp(.55, .8, hv)); bits(sx + 6, 14, ICON.find, mix(ASH, SNOW, hv));
    clip(sx + 16, 9, sw - 30, 17, () => { const t = tw(st.q), o = Math.max(0, t - (sw - 36)); text(st.q || 'Search', sx + 18 - o, 14, st.q ? SNOW : ASH); const c = spring('caret', t ? t + 1 : -2, 12, .9); if ((now * 1.8 % 2 < 1.2) || st.keyT < .4) fill(sx + 18 - o + c, 13, 1, 9, AMBER, e); });
    if (st.q) { const q = zone('clr', sx + sw - 15, 9, 15, 17), k = ease('ch', q.hov ? 1 : 0, 24); bits(sx + sw - 11, 15, ICON.x, mix(ASH, SNOW, k)); if (q.hit) { st.q = ''; snd.click(); } }
  });
  const tip = ease('tip', st.dragged || st.q ? 0 : 1, 8) * clamp(st.p * 3 - 2), t = 'Drag anything on your screen to move it. Scroll over it to resize.'; text(t, W / 2 - tw(t) / 2, y + h + 9, SNOW, { sh: 1, a: tip });
}
function firstRun() {
  st.wp = reduced ? +st.wel : clamp(st.wp + dt / (st.wel ? .34 : -.16)); if (st.wp <= 0) return; const w = Math.min(340, Math.round(W) - 14), cw = (w - 28 - 16) / 3, intro = wrap('Pick a starting point. Your screen shows what you get.', w - 28), dl = Math.max(...PRESET.map(p => wrap(p.desc, cw - 18).length)), ch = 48 + dl * 10 + 4, top = 18 + intro.length * 10, h = 40 + top + ch + 12, x = Math.round((W - w) / 2), y = Math.round((H - h) / 2 - 10);
  unfold(st.wp, x, y, w, h, 40, 0, 'wel', [w * .7, w - 26], e => {
    intro.forEach((l, i) => text(l, 14, 10 + i * 10, ASH, { a: e }));
    PRESET.forEach((p, i) => {
      const X = 14 + i * (cw + 8), z = zone('w' + i, X, top, cw, ch + 2); if (z.hov && st.wsel !== i) { st.wsel = i; snd.tick(); } const me = st.wsel === i, t = spring('wc' + i, me ? 1 : 0, 6, .5), a = outCubic((st.wp - .35 - i * .09) / .45), pr = z.act ? 3 : 0;
      push(X, top + (1 - a) * 12, 1, a); box(0, 2, cw, ch + 1, INK, .8); push(0, -t * 3 + pr); box(0, 0, cw, ch, mix(DUSK, LINE, t * .75)); if (me) frame(0, 0, cw, ch, AMBER, clamp(t));
      p.icons.forEach((c, n) => { const hop = spring('wi' + i + n, me && SP.get('wc' + i).x > n * .16 ? 1 : 0, 5.5, .35); const st_ = Math.min(17, (cw - 16 - 16) / (p.icons.length - 1)), ix = 8 + n * st_; if (c === 'potion') img('potion_overlay', ix, 9 - hop * 2, 16, 16); img(c, ix, 9 - hop * 2, 16, 16); });
      text(p.name, 9, 34, mix(ASH, SNOW, .4 + t * .6)); wrap(p.desc, cw - 18).forEach((l, n) => text(l, 9, 47 + n * 10, ASH)); pop(); pop(); if (z.hit) choose(i);
    });
  }, e => { const s = onSky(); const hr = (st.time / 1000 + 6) % 24; text(hr < 4 || hr >= 18 ? 'Good evening' : hr < 12 ? 'Good morning' : 'Good afternoon', 14, 12, s.c, { s: 2, sh: s.sh, a: e }); });
}
function choose(i) { F.forEach(f => f.fixed || (f.on = PRESET[i].ids.includes(f.id))); st.wel = false; st.undo = []; snd.on(); say('Press Right Shift to change anything'); }

// ---- Frame ----------------------------------------------------------------------------------------
function draw() {
  tick++; st.keyT = (st.keyT ?? 9) + dt; st.hoverEl = null; if (tick % 40 === 0) fps = 117 + Math.floor(Math.random() * 4);
  const z = spring('zoom', st.zoom && by('zoom').on ? opt('zoom', 'by') : 1, opt('zoom', 'smooth') ? 2.6 : 20, 1), p = Math.max(st.p, st.wp), blur = opt('self', 'blur') / 5; T = { x: 0, y: 0, s: 1, a: 1 };
  if (p > 0 && z < 1.01) { ctx.globalAlpha = 1; ctx.drawImage(base, 0, 0); const b = clamp(outCubic(p) * blur * 1.5, 0, 3), i = Math.min(2, Math.floor(b)); if (i > 0) { ctx.globalAlpha = 1; ctx.drawImage(soft[i - 1], 0, 0); } ctx.globalAlpha = Math.min(1, b - i); ctx.drawImage(soft[i], 0, 0); fill(0, 0, W, H, INK, .22 * outCubic(p)); }
  else { bg(z); vanilla(); }
  if (z < 1.05) { for (const m of PLACES) marker(m.id, m.x * W, m.y * H, m.n, m.d, INKS[m.c], st.wel ? PRESET[st.wsel].ids.includes('places') : by('places').on); marker('rip', .69 * W, .62 * H, 'You died here', 61, EMBER, st.wel ? PRESET[st.wsel].ids.includes('death') : by('death').on, true); }
  saturation(); for (const id in EL) if (id !== st.drag) element(id); if (st.drag) { guides(); element(st.drag); } else guides();
  if (p <= 0) img('crosshair', W / 2 - 7.5, H / 2 - 7.5, 15, 15, .85);
  menu(); firstRun();
  st.toastT += dt; const ta = spring('toast', st.toast && st.toastT < 3.2 ? 1 : 0, 5, .7, 0); if (ta > .02 && st.toast) { const w = tw(st.toast) + 16; push(W / 2 - w / 2, H - 78 + (1 - ta) * 10, 1, clamp(ta)); box(0, 0, w, 16, NIGHT, .88); text(st.toast, 8, 4, SNOW); pop(); }
  if (!M.down) active = null; hot = hotNext; hotNext = null; M.press = M.release = false; M.wheel = 0;
}
let last = 0;
function loop(t) { const d = Math.min(.05, (t - last) / 1000); last = t; dt = d * (st.slow ? .15 : 1); now += dt; draw(); requestAnimationFrame(loop); }
function size() { const r = devicePixelRatio || 1, b = cv.getBoundingClientRect(); cv.width = Math.round(b.width * r); cv.height = Math.round(b.height * r); S = +document.getElementById('bs').value * Math.max(1, Math.round(r)); W = cv.width / S; H = cv.height / S; compose(); }
function toggleMenu() { if (st.wel) return; st.open = !st.open; st.q = ''; st.bind = null; st.zoom = false; st.drag = null; st.open ? blip(300, 520, .12, .05) : blip(420, 240, .08, .05); }
const at = e => { const b = cv.getBoundingClientRect(); M.x = (e.clientX - b.left) / b.width * W; M.y = (e.clientY - b.top) / b.height * H; };
cv.addEventListener('pointermove', at); cv.addEventListener('pointerdown', e => { cv.focus(); if (e.button) return; cv.setPointerCapture(e.pointerId); at(e); M.down = M.press = true; hot = hot ?? null; }); cv.addEventListener('pointerup', e => { at(e); M.down = false; M.release = true; }); cv.addEventListener('pointerleave', () => { if (!M.down) M.x = M.y = -99; });
cv.addEventListener('wheel', e => { e.preventDefault(); if (st.zoom) { const o = by('zoom').o.find(o => o.k === 'by'); o.v = clamp(o.v - Math.sign(e.deltaY), o.min, o.max); } else M.wheel += e.deltaY; }, { passive: false });
const NAMES = { ' ': 'Space', ShiftRight: 'Right Shift', ShiftLeft: 'Left Shift', ControlLeft: 'Left Ctrl', ControlRight: 'Right Ctrl', AltLeft: 'Left Alt', AltRight: 'Right Alt' };
addEventListener('keydown', e => {
  if (e.target !== cv && e.target !== document.body) return; const k = e.key;
  if (st.bind) { e.preventDefault(); if (k !== 'Escape') { const o = st.bindO; change(() => o.v = NAMES[e.code] ?? NAMES[k] ?? (k.length === 1 ? k.toUpperCase() : k)); snd.on(); } st.bind = null; return; }
  if (e.code === 'ShiftRight' && !e.repeat) return toggleMenu();
  if (st.wel) { if (k === 'ArrowRight' || k === 'ArrowLeft') { st.wsel = clamp(st.wsel + (k === 'ArrowRight' ? 1 : -1), 0, 2); snd.tick(); } if (k === 'Enter') choose(st.wsel); return; }
  if (!st.open) { if (k.toLowerCase() === 'c') st.zoom = true; if (k.toLowerCase() === 'b' && !e.repeat) { addPlace(); say('Spot marked'); } return; }
  st.keyT = 0; if ((e.ctrlKey || e.metaKey) && k.toLowerCase() === 'z') { e.preventDefault(); return undo(); } if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (k === 'Escape') { if (st.q) st.q = ''; else toggleMenu(); } else if (k === 'Backspace') st.q = st.q.slice(0, -1); else if (k === 'ArrowDown' || k === 'ArrowUp') { e.preventDefault(); const v = shown(), i = v.findIndex(f => f.id === st.sel), n = v[clamp(i + (k === 'ArrowDown' ? 1 : -1), 0, v.length - 1)]; if (n) { pick(n.id); st.see = n.id; snd.tick(); } }
  else if (k === 'Enter') { const f = by(st.sel); if (shown().includes(f) && !f.fixed) flip(f); } else if (k.length === 1 && (k !== ' ' || st.q) && st.q.length < 24) { e.preventDefault(); st.q += k; } else return;
  const v = shown(); if (st.q && v.length && k.length === 1 || k === 'Backspace' && v.length) { if (v[0].id !== st.sel) pick(v[0].id); st.scroll = 0; }
});
addEventListener('keyup', e => { if (e.key.toLowerCase() === 'c') st.zoom = false; });
const $ = i => document.getElementById(i);
$('bmenu').onclick = () => { if (st.wel) st.wel = false; toggleMenu(); cv.focus(); }; $('bwel').onclick = () => { st.open = false; st.wel = !st.wel; cv.focus(); }; $('bs').onchange = () => { size(); cv.focus(); }; $('bt').oninput = e => st.time = +e.target.value; $('bslow').onchange = e => { st.slow = e.target.checked; cv.focus(); };
addEventListener('resize', size); window.mock = { st, M, F, POS, EL, RECT, run(ms) { for (let t = 0; t < ms; t += 8) { dt = .008; now += dt; draw(); } }, size };
Promise.all(Object.entries(ASSETS).map(([k, u]) => new Promise(r => { const i = new Image(); i.onload = () => { IMG[k] = i; r(); }; i.src = u; }))).then(() => {
  fontInit(); // The overlay texture is grey in the game too; it is tinted there per potion.
  const c = document.createElement('canvas'); c.width = c.height = 16; const g = c.getContext('2d'); g.drawImage(IMG.potion_overlay, 0, 0); g.globalCompositeOperation = 'source-in'; g.fillStyle = '#e5577f'; g.fillRect(0, 0, 16, 16); IMG.potion_overlay = c;
  size(); st.wel = true; cv.focus(); requestAnimationFrame(t => { last = t; loop(t); });
});