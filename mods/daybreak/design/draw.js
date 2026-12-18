// Drawing layer. Every call here has a 1:1 counterpart in Sunrise's mod API
// (fill, text, sprite, item, clip), so whatever the mockup draws, the mod can draw.
'use strict';
const cv = document.getElementById('c');
let ctx = cv.getContext('2d', { alpha: false });
const IMG = {};
let S = 2, W = 0, H = 0;
let T = { x: 0, y: 0, s: 1, a: 1 }, C = null;
const TS = [], CS = [];
const clamp = (v, a = 0, b = 1) => v < a ? a : v > b ? b : v;
const lerp = (a, b, t) => a + (b - a) * t;
const mix = (p, q, t) => { t = clamp(t); let o = 0; for (const k of [16, 8, 0]) o |= Math.round(lerp(p >> k & 255, q >> k & 255, t)) << k; return o; };
const hex = c => '#' + c.toString(16).padStart(6, '0');
const lum = c => ((c >> 16 & 255) * .3 + (c >> 8 & 255) * .59 + (c & 255) * .11) / 255;
const px = v => Math.round(v * S);

function push(x, y, s = 1, a = 1) { TS.push(T); T = { x: T.x + x * T.s, y: T.y + y * T.s, s: T.s * s, a: T.a * a }; }
function pop() { T = TS.pop(); }
function clip(x, y, w, h, fn) {
  const r = [T.x + x * T.s, T.y + y * T.s, T.x + (x + w) * T.s, T.y + (y + h) * T.s];
  CS.push(C);
  C = C ? [Math.max(C[0], r[0]), Math.max(C[1], r[1]), Math.min(C[2], r[2]), Math.min(C[3], r[3])] : r;
  ctx.save(); ctx.beginPath();
  ctx.rect(px(C[0]), px(C[1]), Math.max(0, px(C[2]) - px(C[0])), Math.max(0, px(C[3]) - px(C[1]))); ctx.clip();
  fn(); ctx.restore(); C = CS.pop();
}
function fill(x, y, w, h, c, a = 1) {
  a *= T.a; if (a < .004 || w <= 0 || h <= 0) return;
  const x0 = px(T.x + x * T.s), y0 = px(T.y + y * T.s);
  const x1 = Math.max(x0 + 1, px(T.x + (x + w) * T.s)), y1 = Math.max(y0 + 1, px(T.y + (y + h) * T.s));
  ctx.globalAlpha = Math.min(1, a); ctx.fillStyle = hex(c); ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
}
// A box with its four corner pixels cut, the only corner treatment used anywhere.
function box(x, y, w, h, c, a = 1) {
  if (w < 3 || h < 3) return fill(x, y, w, h, c, a);
  fill(x + 1, y, w - 2, 1, c, a); fill(x, y + 1, w, h - 2, c, a); fill(x + 1, y + h - 1, w - 2, 1, c, a);
}
function frame(x, y, w, h, c, a = 1) {
  fill(x + 1, y, w - 2, 1, c, a); fill(x + 1, y + h - 1, w - 2, 1, c, a);
  fill(x, y + 1, 1, h - 2, c, a); fill(x + w - 1, y + 1, 1, h - 2, c, a);
}
function bits(x, y, rows, c, a = 1) {
  rows.forEach((r, j) => { let i = 0; while (i < r.length) { if (r[i] !== '#') { i++; continue; } let n = i; while (r[n] === '#') n++; fill(x + i, y + j, n - i, 1, c, a); i = n; } });
}
const ADV = new Uint8Array(256), TINT = new Map();
function fontInit() {
  const f = IMG.font, k = document.createElement('canvas'); k.width = k.height = 128;
  const g = k.getContext('2d', { willReadFrequently: true }); g.drawImage(f, 0, 0); const d = g.getImageData(0, 0, 128, 128).data;
  for (let i = 0; i < 256; i++) { let m = -1; for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) if (d[(((i >> 4) * 8 + y) * 128 + (i & 15) * 8 + x) * 4 + 3] > 0) m = Math.max(m, x); ADV[i] = m + 2; }
  ADV[32] = 4;
}
function tint(c) {
  let t = TINT.get(c); if (t) return t;
  if (TINT.size > 400) TINT.clear();
  t = document.createElement('canvas'); t.width = t.height = 128; const g = t.getContext('2d');
  g.fillStyle = hex(c); g.fillRect(0, 0, 128, 128); g.globalCompositeOperation = 'destination-in'; g.drawImage(IMG.font, 0, 0);
  TINT.set(c, t); return t;
}
const tw = s => { let w = 0; for (let i = 0; i < s.length; i++) w += ADV[s.charCodeAt(i) & 255]; return w ? w - 1 : 0; };
function text(str, x, y, c, o = {}) {
  const a = (o.a ?? 1) * T.a, s = o.s ?? 1; if (a < .02) return;
  if (o.sh) text(str, x + s, y + s, mix(c, 0, .75), { a: o.a, s });
  const k = Math.max(1, Math.round(T.s * s * S)), im = tint(c); let X = px(T.x + x * T.s); const Y = px(T.y + y * T.s);
  ctx.globalAlpha = Math.min(1, a); ctx.imageSmoothingEnabled = false;
  for (let i = 0; i < str.length; i++) { const n = str.charCodeAt(i) & 255; if (n !== 32) ctx.drawImage(im, (n & 15) * 8, (n >> 4) * 8, 8, 8, X, Y, 8 * k, 8 * k); X += ADV[n] * k; }
}
function wrap(s, w) { const out = []; let l = ''; for (const p of s.split(' ')) { const n = l ? l + ' ' + p : p; if (tw(n) > w && l) { out.push(l); l = p; } else l = n; } if (l) out.push(l); return out; }
function img(id, x, y, w, h, a = 1, src) {
  a *= T.a; if (a < .004 || !IMG[id]) return; ctx.globalAlpha = Math.min(1, a); ctx.imageSmoothingEnabled = false;
  const x0 = px(T.x + x * T.s), y0 = px(T.y + y * T.s), x1 = px(T.x + (x + w) * T.s), y1 = px(T.y + (y + h) * T.s);
  src ? ctx.drawImage(IMG[id], ...src, x0, y0, x1 - x0, y1 - y0) : ctx.drawImage(IMG[id], x0, y0, x1 - x0, y1 - y0);
}

// Mockup-only asset preparation. The game does both itself: a texture drawn with a tint colour
// (Canvas::texture's argb), and the menu blur behind a screen. Nothing here draws to the screen.
function tinted(id, src, color) {
  const im = IMG[src], c = document.createElement('canvas'); c.width = im.width; c.height = im.height; const g = c.getContext('2d');
  g.drawImage(im, 0, 0); g.globalCompositeOperation = 'source-in'; g.fillStyle = hex(color); g.fillRect(0, 0, c.width, c.height); IMG[id] = c;
}
function blurred(id, src, r) {
  const im = IMG[src], c = document.createElement('canvas'); c.width = im.width; c.height = im.height; const g = c.getContext('2d');
  g.filter = `blur(${r}px)`; g.drawImage(im, -r * 2, -r * 2, c.width + r * 4, c.height + r * 4); IMG[id] = c;
}

// Motion. Two tools only: springs for things that move, eases for things that tint.
let dt = 0, now = 0, tick = 0, reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
const SP = new Map();
function spring(id, to, f = 6, z = .8, from) {
  let s = SP.get(id);
  if (!s || s.n < tick - 2) { s = { x: from ?? to, v: 0, n: tick }; SP.set(id, s); }
  s.n = tick; if (reduced) { s.x = to; s.v = 0; return to; }
  const w = 6.2832 * f, n = Math.max(1, Math.ceil(dt / .004)), h = dt / n;
  for (let i = 0; i < n; i++) { s.v += (w * w * (to - s.x) - 2 * z * w * s.v) * h; s.x += s.v * h; }
  if (Math.abs(to - s.x) < .0008 && Math.abs(s.v) < .01) { s.x = to; s.v = 0; }
  return s.x;
}
const kick = (id, v) => { const s = SP.get(id); if (s && !reduced) s.v += v; };
const jump = (id, x) => SP.set(id, { x, v: 0, n: tick });
const ease = (id, to, rate = 20, from) => {
  let s = SP.get(id); if (!s || s.n < tick - 2) { s = { x: from ?? to, v: 0, n: tick }; SP.set(id, s); }
  s.n = tick; s.x += (to - s.x) * (1 - Math.exp(-rate * dt)); if (Math.abs(to - s.x) < .004) s.x = to; return s.x;
};
const outCubic = t => 1 - Math.pow(1 - clamp(t), 3);

// Pointer. A zone claims the pointer if it was the last one drawn under it.
const M = { x: -99, y: -99, down: false, press: false, release: false, wheel: 0 };
let hot = null, hotNext = null, active = null;
function zone(id, x, y, w, h) {
  const X = T.x + x * T.s, Y = T.y + y * T.s, X1 = X + w * T.s, Y1 = Y + h * T.s;
  const inside = M.x >= X && M.x < X1 && M.y >= Y && M.y < Y1 && (!C || (M.x >= C[0] && M.x < C[2] && M.y >= C[1] && M.y < C[3]));
  if (inside) hotNext = id;
  const z = { hov: hot === id && (!active || active === id), act: active === id, hit: false, up: false };
  if (z.hov && M.press) { active = id; z.act = z.hit = true; M.press = false; }
  if (active === id && M.release) z.up = true;
  return z;
}

let AC = null, sounds = true;
function blip(f0, f1, len = .05, vol = .05, type = 'triangle') {
  if (!sounds) return; try {
    AC ??= new AudioContext(); const t = AC.currentTime, o = AC.createOscillator(), g = AC.createGain();
    o.type = type; o.frequency.setValueAtTime(f0, t); o.frequency.exponentialRampToValueAtTime(f1, t + len);
    g.gain.setValueAtTime(vol, t); g.gain.exponentialRampToValueAtTime(.0001, t + len); o.connect(g).connect(AC.destination); o.start(t); o.stop(t + len);
  } catch { }
}
const snd = { click: () => blip(420, 300, .035, .06), on: () => { blip(440, 660, .06, .06); setTimeout(() => blip(660, 880, .08, .05), 45); }, off: () => blip(520, 300, .08, .05), tick: () => blip(1200, 1000, .015, .02, 'square'), snap: () => blip(900, 700, .02, .035), drop: () => blip(260, 180, .06, .08) };