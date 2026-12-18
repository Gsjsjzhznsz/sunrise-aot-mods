// Daybreak's floating ClickGUI, as a mockup and as the spec for the Rust port.
// Everything on the canvas goes through draw.js (push/pop/fill/box/frame/bits/text/wrap/img/clip/zone,
// spring/ease/kick/jump), so each call has a counterpart in src/paint.rs. Constants sit at the top of
// each section, in the units the mod uses: GUI pixels, seconds, springs as [hz, damping], eases as rates.
(() => {
'use strict';
// Where each zone was last drawn, so tests and ?shot= can click a control by its id. Not part of the design.
const ZR = {}, zone = (id, x, y, w, h) => { ZR[id] = [T.x + x * T.s, T.y + y * T.s, w * T.s, h * T.s]; return window.zone(id, x, y, w, h); };

// ==== Palette (src/paint.rs) and pixel art ==================================================
const INK = 0x121117, NIGHT = 0x1B1A22, SLATE = 0x2D2B38, DUSK = 0x3A3746, LINE = 0x545064, ASH = 0xACA6B8, SNOW = 0xF5F0E8, AMBER = 0xFFB445, EMBER = 0xF0714C;
const GLOW = 0xFFE3A0, DARK_INK = 0x2B2338, STAR = 0xDDE3FF; // the sun's rim and the sky ink, from src/sky.rs
const INKS = [SNOW, AMBER, 0x86D6A4, 0x86BDF5, 0xEBA3CE, EMBER];
const ICON = {
  find: ['.###...', '#...#..', '#...#..', '#...#..', '.###...', '....##.', '.....##'], x: ['#...#', '.#.#.', '..#..', '.#.#.', '#...#'],
  undo: ['..#....', '.##....', '######.', '.##...#', '..#...#', '...###.'], skull: ['.#####.', '#######', '#..#..#', '#######', '.##.##.', '.#.#.#.'],
};
const CHEV = [[-1, -2], [0, -1], [1, 0], [0, 1], [-1, 2]]; // a ">" around its middle pixel; turned with 1x1 fills

// ==== Layout (GUI px) ===========================================================================
const PW = 160, HEAD = 19, ROW = 20, GAP = 8, MARGIN = 6, TOP = 34, PAD_T = 2, PAD_B = 3;
const LX = 10, RX = PW - 10;           // drawer content edges: 140 px inside
const BODY_A = .93, SEARCH_W = 180, SNAP = 5;
const SWEEP_A = [.13, .08, .3];       // an on row: whole row, lower half again, the 1 px horizon line

// ==== Motion ====================================================================================
const MO = {
  panel: [7, .82], drag: [20, .9], lift: [7, .6], recoil: [6, .42], recoilKick: 34, dropKick: 26,
  appear: [4.4, .6], vanish: [9, 1], appearDrop: 10, stagger: .04, closeStagger: .02, blurIn: .3, blurOut: .2,
  fold: [4.5, 1], underline: [6, .8], headHover: 22,
  lead: 9, trail: 5, chaseZ: .82, hlFade: 24,           // the gliding highlight: front edge fast, back edge slow
  hop: [6.5, .38], hopKick: 16, hover: 26, press: 60,
  sweepOn: [2.3, .92], sweepOff: [2.9, 1], bar: [4, .55], onTint: 18,
  rowKick: 80, rowRecoil: [9, .4],
  expand: [3.8, 1], waveSpread: .4, waveLen: .6, waveDrop: 3,
  vis: 16, dim: 14, cloth: [12, .5], clothStep: 1.3, clothMax: 7,
  scroll: 26, flash: 5, search: [5, .8], caret: [12, .9],
  sparks: [12, 8], sparkLife: [.35, .45], sparkSpeed: [55, 135], gravity: 420,
  presetStep: .06, element: [4.6, .78], ghost: 18,
};

// ==== Sound: one table for the browser and the mod ================================================
// Each voice is a list of notes: an oscillator gliding f0 -> f1 (Hz) over ms, with a 3 ms attack and an
// exponential fall to silence. `at` delays a note (ms). play(name, pitch) multiplies every frequency.
const SOUND_LEVELS = { off: 0, soft: .55, full: 1 };
const ATTACK = .003;
const SND = {
  hover:  [{ type: 'triangle', f0: 1500, f1: 1200, ms: 18, vol: .022, at: 0 }],
  click:  [{ type: 'triangle', f0: 500, f1: 420, ms: 35, vol: .05, at: 0 }],
  on:     [{ type: 'sine', f0: 440, f1: 440, ms: 85, vol: .075, at: 0 }, { type: 'triangle', f0: 880, f1: 880, ms: 45, vol: .014, at: 0 },
           { type: 'sine', f0: 660, f1: 660, ms: 95, vol: .06, at: 48 }, { type: 'triangle', f0: 1320, f1: 1320, ms: 40, vol: .01, at: 48 }],
  off:    [{ type: 'sine', f0: 440, f1: 295, ms: 90, vol: .05, at: 0 }, { type: 'triangle', f0: 443, f1: 297, ms: 90, vol: .014, at: 0 }],
  drawer: [{ type: 'triangle', f0: 300, f1: 420, ms: 55, vol: .035, at: 0 }],
  shut:   [{ type: 'triangle', f0: 420, f1: 300, ms: 55, vol: .03, at: 0 }],
  pick:   [{ type: 'sine', f0: 190, f1: 150, ms: 40, vol: .09, at: 0 }],
  snap:   [{ type: 'triangle', f0: 950, f1: 880, ms: 14, vol: .028, at: 0 }],
  drop:   [{ type: 'sine', f0: 230, f1: 130, ms: 75, vol: .1, at: 0 }, { type: 'triangle', f0: 900, f1: 700, ms: 12, vol: .02, at: 0 }],
  tick:   [{ type: 'triangle', f0: 1000, f1: 1000, ms: 12, vol: .016, at: 0 }],
  type:   [{ type: 'triangle', f0: 700, f1: 640, ms: 10, vol: .012, at: 0 }],
  undo:   [{ type: 'sine', f0: 330, f1: 220, ms: 110, vol: .05, at: 0 }, { type: 'triangle', f0: 332, f1: 221, ms: 110, vol: .012, at: 0 }],
  open:   [{ type: 'sine', f0: 300, f1: 520, ms: 90, vol: .03, at: 0 }, { type: 'sine', f0: 520, f1: 380, ms: 80, vol: .022, at: 55 }],
  close:  [{ type: 'sine', f0: 480, f1: 300, ms: 90, vol: .028, at: 0 }],
  deny:   [{ type: 'square', f0: 200, f1: 160, ms: 50, vol: .018, at: 0 }],
};
// Rows on one panel are neighbours on A minor pentatonic (A C D E G), an octave up every five rows.
const PENTA = [0, 3, 5, 7, 10];
const rowPitch = n => 2 ** ((PENTA[n % 5] + 12 * Math.floor(n / 5)) / 12);
function play(name, pitch = 1) {
  const lv = SOUND_LEVELS[st.level]; if (!lv || !AC || !SND[name] || SHOT) return;
  try {
    const t0 = AC.currentTime + .004;
    for (const n of SND[name]) {
      const t = t0 + n.at / 1000, len = n.ms / 1000, o = AC.createOscillator(), g = AC.createGain();
      o.type = n.type; o.frequency.setValueAtTime(n.f0 * pitch, t); if (n.f1 !== n.f0) o.frequency.exponentialRampToValueAtTime(n.f1 * pitch, t + len);
      g.gain.setValueAtTime(.0001, t); g.gain.exponentialRampToValueAtTime(n.vol * lv, t + ATTACK); g.gain.exponentialRampToValueAtTime(.0001, t + len);
      o.connect(g).connect(AC.destination); o.start(t); o.stop(t + len + .02);
    }
  } catch { }
}
const audio = () => { try { AC ??= new AudioContext(); if (AC.state === 'suspended') AC.resume(); } catch { } };

// ==== What the mod offers (src/features.rs, same order) ========================================
const tog = (k, label, v) => ({ k, type: 'toggle', label, v }), pick = (k, label, items, v = 0) => ({ k, type: 'seg', label, items, v });
const range = (k, label, min, max, step, v, unit) => ({ k, type: 'slider', label, min, max, step, v, unit }), key = (k, label, key) => ({ k, type: 'key', label, key });
const LOOK = () => [{ k: 'ink', type: 'ink', label: 'Color', v: 0 }, pick('look', 'Background', ['Plate', 'None']), pick('size', 'Size', ['Small', 'Normal', 'Big'], 1)];
const F = [
  { id: 'coords', name: 'Coordinates', icon: 'map', on: true, desc: 'Where you are, which way you face, and the biome.', words: 'xyz position where am i location direction facing biome nether', o: [tog('biome', 'Biome and direction', true), tog('nether', 'Nether position', false), ...LOOK()] },
  { id: 'clock', name: 'Clock', icon: 'clock_20', on: true, desc: 'The time in your world, so you know when to head home.', words: 'time day night', o: [tog('h24', '24-hour clock', false), tog('day', 'Day number', true), ...LOOK()] },
  { id: 'compass', name: 'Compass', icon: 'compass_20', on: false, desc: 'Which way you look, with your waypoints and last death on it.', words: 'direction north south east west heading bearing navigation', o: [tog('marks', 'Waypoints and last death', true), ...LOOK()] },
  { id: 'speed', name: 'Speed', icon: 'comparator', on: false, desc: 'Frames per second, and the delay to the server.', words: 'fps ping lag latency performance ms frames', o: [tog('ping', 'Ping', true), ...LOOK()] },
  { id: 'gear', name: 'Armor and tools', icon: 'diamond_chestplate', on: true, desc: 'How much use is left in what you wear and hold.', words: 'durability gear equipment pickaxe sword health', o: [pick('show', 'Show', ['Uses', 'Percent']), range('warn', 'Warn below', 0, 50, 5, 10, '%'), ...LOOK()] },
  { id: 'supplies', name: 'Supplies', icon: 'bundle', on: false, desc: 'How many you have left of what you hold and what you need on the way.', words: 'inventory count arrows torches rockets totems blocks items slots free space total bag', o: [tog('held', 'What you hold', true), tog('kit', 'Arrows, torches and such', true), tog('free', 'Free slots', true), ...LOOK()] },
  { id: 'effects', name: 'Effects', icon: 'potion', on: true, desc: 'Active potion effects and the time they have left.', words: 'potion beacon timer speed strength buff', o: [range('soon', 'Blink before it ends', 0, 30, 5, 10, ' s'), ...LOOK()] },
  { id: 'picks', name: 'Pickups', icon: 'hopper', on: true, desc: 'What you just picked up, added together.', words: 'items collected loot log feed inventory', o: [tog('names', 'Names', true), range('stay', 'Show for', 2, 8, 1, 4, ' s'), ...LOOK()] },
  { id: 'keystrokes', name: 'Keystrokes', icon: 'oak_sign', on: false, desc: 'Your movement keys and clicks on screen, so you can see what you press.', words: 'wasd keys cps clicks mouse sprint jump sneak movement input', o: [tog('mouse', 'Mouse buttons', true), tog('cps', 'Clicks per second', true), ...LOOK()] },
  { id: 'attack', name: 'Attack indicator', icon: 'iron_sword', on: false, desc: 'A bar under your crosshair that fills as your swing comes back to full strength.', words: 'cooldown charge swing hit ready crit', o: [tog('hide', 'Hide when full', true), ...LOOK()] },
  { id: 'pace', name: 'Pace', icon: 'rabbit_foot', on: false, desc: 'How fast you are going, in blocks per second or kilometres per hour.', words: 'speed meter velocity movement blocks km/h walk sprint fly elytra', o: [tog('kmh', 'Kilometres per hour', false), ...LOOK()] },
  { id: 'lightlevel', name: 'Light level', icon: 'redstone_lamp_on', on: false, desc: 'How much light is where you stand, and whether monsters can appear there.', words: 'light level brightness spawn torch f7 dark safe', o: [tog('sky', 'Sky light', true), tog('warn', 'Spawn warning', true), ...LOOK()] },
  { id: 'use', name: 'Item use', icon: 'bow', on: false, desc: 'A bar under your crosshair while you eat, drink, draw a bow or use an item.', words: 'bow charge eat drink potion shield trident use progress', o: [tog('seconds', 'Seconds left', true), ...LOOK()] },
  { id: 'hunger', name: 'Hidden hunger', icon: 'golden_carrot', on: true, desc: 'A thin bar above your food shows saturation, which runs out first.', words: 'saturation food hunger eat appleskin', o: [tog('preview', 'Preview what food gives', true)] },
  { id: 'chat', name: 'Chat clock', icon: 'paper', on: false, desc: "Shows your world's time next to each chat message.", words: 'chat timestamp time message log history', o: [tog('h24', '24-hour clock', true)] },
  { id: 'spots', name: 'Waypoints', icon: 'ender_eye', on: true, desc: 'Mark where you stand, or add a spot by its coordinates. Click a name to change it.', words: 'waypoint marker home base map location spot coords coordinates paste clipboard add', o: [{ k: 'list', type: 'spots', label: '' }, pick('names', 'Show name', ['Looking', 'Always']), key('key', 'Shortcut', 'mark')] },
  { id: 'death', name: 'Last death', icon: 'recovery_compass_16', on: true, desc: 'Marks where you died until you get your things back.', words: 'die died grave items lost death', o: [{ k: 'where', type: 'death', label: '' }, tog('clear', 'Remove when I get there', true)] },
  { id: 'light', name: 'Safe light', icon: 'lantern', on: false, desc: 'Marks where monsters can appear. Red is always, blue is only at night.', words: 'light level overlay spawn mobs monsters torch dark f7', o: [key('key', 'On and off', 'light'), range('far', 'How far', 8, 24, 4, 16, ' m'), tog('night', 'Night spots too', true)] },
  { id: 'borders', name: 'Chunk borders', icon: 'filled_map', on: false, desc: 'Lines on the ground at every chunk edge around you.', words: 'chunk grid border boundary 16 cells', o: [range('far', 'How far', 1, 6, 1, 2, ' chunks')] },
  { id: 'zoom', name: 'Zoom', icon: 'spyglass', on: true, desc: 'Hold a key to look closer. Scroll to change how close.', words: 'optifine fov spyglass magnify', o: [key('key', 'Hold to zoom', 'zoom'), range('by', 'How close', 2, 10, 1, 4, 'x'), tog('smooth', 'Smooth', true)] },
  { id: 'bright', name: 'Fullbright', icon: 'glowstone_dust', on: false, desc: 'See in the dark as if every corner had a torch, in your own worlds and on servers.', words: 'gamma brightness night vision dark cave light server', o: [key('key', 'On and off', 'bright'), range('by', 'Strength', 20, 100, 10, 100, '%')] },
  { id: 'fire', name: 'Low fire', icon: 'fire_charge', on: true, desc: 'Flames cover less of your view when you burn.', words: 'burning lava overlay flames', o: [pick('how', 'Flames', ['Low', 'Hidden'])] },
  { id: 'fog', name: 'Clear fog', icon: 'glass', on: false, desc: 'See further through water, lava, powder snow and darkness.', words: 'fog clear water lava underwater view distance clarity blindness darkness', o: [pick('how', 'How', ['Light', 'Off'])] },
  { id: 'fov', name: 'Steady FOV', icon: 'feather', on: false, desc: 'Keep your field of view still when you sprint, fly or get a speed boost.', words: 'fov field of view dynamic sprint speed motion sickness zoom steady', o: [] },
  { id: 'clean', name: 'Clean view', icon: 'item_frame', on: false, desc: 'Hide your hand and the outline around the block you look at.', words: 'hide hand block outline selection box clean first person', o: [tog('hand', 'Hide my hand', true), tog('outline', 'Hide block outline', true)] },
  { id: 'menu', name: 'Settings', icon: 'sunflower', fixed: true, on: true, desc: 'How the menu itself looks and sounds.', words: 'daybreak preset minimal survival everything sound motion animation blur key menu', o: [{ k: 'presets', type: 'presets', label: 'Start again from' }, tog('sounds', 'Menu sounds', true), pick('motion', 'Motion', ['Full', 'Less']), range('blur', 'Blur', 0, 10, 1, 5, ''), key('key', 'Open the menu', 'menu')] },
];
const by = id => F.find(f => f.id === id), opt = (id, k) => by(id).o.find(o => o.k === k);
const KEYS = { menu: 'Right Shift', mark: 'B', zoom: 'C', bright: 'N', light: 'H' };
const ON = s => s.split('').map(c => c === '1'); // 26 flags, one per feature
// Same order as F: coords clock compass speed gear supplies effects picks keystrokes attack pace lightlevel use
// hunger chat spots death light borders zoom bright fire fog fov clean menu.
const PRESETS = [
  { name: 'Minimal', on: ON('11000000000000000001000001'), icons: ['map', 'clock_20'] },
  { name: 'Survival', on: ON('11001011010101011001010001'), icons: ['map', 'diamond_chestplate', 'golden_carrot', 'ender_eye'] },
  { name: 'Everything', on: ON('11111111111111111011011111'), icons: ['compass_20', 'comparator', 'diamond_chestplate', 'bundle', 'spyglass'] },
];

// The panels: what the floating menu groups, in model order.
const PANELS = [
  { k: 'look', title: 'At a glance', ids: ['coords', 'clock', 'compass', 'speed', 'pace', 'lightlevel'] },
  { k: 'survive', title: 'Survival', ids: ['gear', 'supplies', 'effects', 'picks', 'hunger'] },
  { k: 'action', title: 'Action', ids: ['keystrokes', 'attack', 'use', 'chat'] },
  { k: 'world', title: 'In the world', ids: ['spots', 'death', 'light', 'borders'] },
  { k: 'view', title: 'View', ids: ['zoom', 'bright', 'fire', 'fog', 'fov', 'clean'] },
  { k: 'daybreak', title: 'Daybreak', ids: ['menu'] },
];
const panelOf = id => PANELS.find(p => p.ids.includes(id));

// Waypoints: where they sit in the backdrop screenshot (fractions of it) and their blocks.
const ME = [-1797, 114, 799];
let SPOTS = [
  { id: 1, n: 'Home', c: 1, at: [-1646, 114, 799], fx: 1045 / 1920, fy: 828 / 1080 },
  { id: 2, n: 'Lava pools', c: 3, at: [-1545, 114, 799], fx: 1010 / 1920, fy: 730 / 1080 },
  { id: 3, n: 'Iron mine', c: 4, at: [-1467, 114, 799], fx: 796 / 1920, fy: 607 / 1080 },
  { id: 4, n: 'Fortress', c: 5, at: [-1385, 114, 799], fx: 1050 / 1920, fy: 761 / 1080 },
];
let DEATH = { at: [-1771, 64, 812], fx: 908 / 1920, fy: 813 / 1080 };
const dist = at => Math.round(Math.hypot(at[0] + .5 - ME[0], at[1] + .5 - ME[1], at[2] + .5 - ME[2]));
const XYZ_DIGITS = [8, 5, 8], XYZ_MAX = [30000000, 4096, 30000000];
const CLIP_SAMPLES = ['-19444 -42 -10739', 'X: -1612, Y: 70, Z: 920', '/tp Steve -2010 64 655'];

// ==== State ==========================================================================================
const SHOT = new URLSearchParams(location.search).get('shot');
const st = {
  open: false, ot: 0, ct: 9, p: 0, q: '', sel: null, kbd: false, see: null, time: 23150, level: 'soft', blur: 5,
  undo: [], bind: null, naming: null, xyz: ['', '', ''], xyzAt: null, typed: 9, drag: null, press: null, sparks: [], jobs: [], jobT: 0,
  ox: {}, sc: {}, hoverRow: null, hoverSpot: null, lastHot: null, hoverAt: 0, moved: false, clipN: 0, seed: 7,
};
const PS = {}; for (const P of PANELS) PS[P.k] = { x: 0, y: 0, fold: false, open: null };
let ORDER = PANELS.map(P => P.k);
const RECT = {}, CONTENT = {}, WANT = {}, D = {}, CAP = {}, HL = {}, ROWS = {};
let MATCH = {}, MATCH_Q = null, BG = { x: 0, y: 0, w: 1, h: 1 }, GX = null, GY = null, GXL = 0, GYL = 0;
const rnd = () => { let t = st.seed += 0x6D2B79F5; t = Math.imul(t ^ t >>> 15, t | 1); t ^= t + Math.imul(t ^ t >>> 7, t | 61); return ((t ^ t >>> 14) >>> 0) / 4294967296; };

// ==== Undo, saving ==================================================================================
const FIRST = { o: F.map(f => f.o.map(o => o.v)) };
st.keys = { ...KEYS };
const snap = () => JSON.stringify({ on: F.map(f => f.on), o: F.map(f => f.o.map(o => o.v)), keys: st.keys, spots: SPOTS, death: DEATH });
function load(s) { const d = JSON.parse(s); F.forEach((f, i) => { f.on = d.on[i]; f.o.forEach((o, j) => o.v = d.o[i][j]); }); st.keys = d.keys; SPOTS = d.spots; DEATH = d.death; st.naming = null; applySelf(); }
function remember(before) { if (snap() !== before) { st.undo.push(before); if (st.undo.length > 50) st.undo.shift(); } }
function change(fn, before = snap()) { fn(); remember(before); applySelf(); }
function undo() { if (!st.undo.length) return play('deny'); load(st.undo.pop()); st.jobs = []; play('undo'); }
function changed(f) { const i = F.indexOf(f); return f.o.some((o, j) => o.v !== FIRST.o[i][j]) || f.o.some(o => o.type === 'key' && st.keys[o.key] !== KEYS[o.key]); }
function reset(f) { const i = F.indexOf(f); change(() => { f.o.forEach((o, j) => o.v = FIRST.o[i][j]); f.o.forEach(o => { if (o.type === 'key') st.keys[o.key] = KEYS[o.key]; }); }); play('off', .8); }
// Daybreak > Settings drives the mockup's own sound, motion and blur, and the toolbar mirrors it.
function applySelf() {
  const snd = opt('menu', 'sounds').v; if (!snd) st.level = 'off'; else if (st.level === 'off') st.level = 'soft';
  reduced = opt('menu', 'motion').v === 1; st.blur = opt('menu', 'blur').v; bar();
}
const STORE = 'daybreak-clickgui';
function save() { if (SHOT) return; try { localStorage.setItem(STORE, JSON.stringify({ v: 1, panels: PS, order: ORDER })); } catch { } }
function restore() {
  if (SHOT) return false;
  try { const d = JSON.parse(localStorage.getItem(STORE)); if (!d || d.v !== 1) return false; for (const k in PS) if (d.panels[k]) Object.assign(PS[k], d.panels[k]); if (d.order?.length === ORDER.length && d.order.every(k => PS[k])) ORDER = d.order; return true; } catch { return false; }
}

// ==== Search: AxolotlClient's FuzzySearch, plus keywords, typos, panels and option labels ===========
const bound = c => !/[a-z0-9]/.test(c);
// exact 1000 > prefix 800 > word start 600 > inside 400 > letters in order (up to 399).
function token(q, t, pos, sub = true) {
  const mark = (a, n) => { if (pos) for (let i = a; i < a + n && i < pos.length; i++) pos[i] = true; };
  if (t === q) { mark(0, q.length); return 1000; }
  if (t.startsWith(q)) { mark(0, q.length); return 800 - Math.min(100, t.length - q.length); }
  for (let from = 0; ;) { const i = t.indexOf(q, from); if (i < 0) break; if (i === 0 || bound(t[i - 1])) { mark(i, q.length); return 600 - Math.min(100, i); } from = i + 1; }
  const i = t.indexOf(q); if (i >= 0) { mark(i, q.length); return 400 - Math.min(100, i); }
  return sub && q.length > 1 ? subseq(q, t, pos) : -1;
}
const isSub = (q, qf, t, tf) => { let ti = tf; for (let qi = qf; qi < q.length; qi++) { ti = t.indexOf(q[qi], ti); if (ti < 0) return false; ti++; } return true; };
function subseq(q, t, pos) {
  const got = []; let ti = 0, score = 100, run = 0;
  for (let qi = 0; qi < q.length; qi++) {
    const c = q[qi]; let found = -1;
    for (let k = ti; k < t.length; k++) if (t[k] === c && (k === 0 || bound(t[k - 1]))) { found = k; break; }
    const plain = t.indexOf(c, ti); if (plain < 0) return -1;
    if (found < 0 || (plain === ti && run > 0) || !isSub(q, qi + 1, t, found + 1)) found = plain;
    if (found === ti && qi > 0) { run++; score += 6 * run; } else { run = 0; score -= Math.min(20, found - ti); }
    if (found === 0 || bound(t[found - 1])) score += 15;
    got.push(found); ti = found + 1;
  }
  if (pos) for (const i of got) pos[i] = true;
  return Math.max(1, Math.min(score, 399));
}
// Typos ("armroe"): one slip in a word of 4-5 letters, two from 6, first letter right. Up to 300.
function osa(a, b) {
  const d = Array.from({ length: a.length + 1 }, (_, i) => [i, ...Array(b.length).fill(0)]); for (let j = 1; j <= b.length; j++) d[0][j] = j;
  for (let i = 1; i <= a.length; i++) for (let j = 1; j <= b.length; j++) {
    d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
  }
  return d[a.length][b.length];
}
function typo(q, t, pos) {
  if (q.length < 4) return -1; const max = q.length >= 6 ? 2 : 1; let best = -1, at = 0, len = 0;
  for (const m of t.matchAll(/[a-z0-9]+/g)) {
    const w = m[0]; if (w[0] !== q[0]) continue;
    for (let L = q.length - 1; L <= Math.min(w.length, q.length + 1); L++) { const d = osa(q, w.slice(0, L)), s = 300 - 60 * d; if (d <= max && s > best) { best = s; at = m.index; len = L; } }
  }
  if (best > 0 && pos) for (let i = at; i < at + len; i++) if (q.includes(t[i])) pos[i] = true;
  return best;
}
function keyword(q, words) {
  let best = -1;
  for (const w of words.split(' ')) best = Math.max(best, w === q ? 700 : w.startsWith(q) ? 560 - Math.min(60, w.length - q.length) : q.length > 2 && w.includes(q) ? 360 : -1);
  if (best < 0 && q.length >= 6) { const t = typo(q, words, null); if (t > 0) best = t - 120; }
  return best;
}
// Every word of the query has to land somewhere: the name, a keyword, the panel, or an option label.
// A module found only through its options opens its drawer and shows just those options.
function matchMod(f, P, toks) {
  const name = f.name.toLowerCase(), pos = Array(name.length).fill(false), opts = {}; let total = 0, via = false;
  for (const t of toks) {
    const p = Array(name.length).fill(false); let s = token(t, name, p); if (s < 0) s = typo(t, name, p);
    let best = s, how = s >= 0 ? 'name' : null;
    const kw = keyword(t, f.words); if (kw > best) { best = kw; how = 'kw'; }
    if (token(t, P.title.toLowerCase(), null, false) >= 0 && best < 200) { best = 200; how = 'panel'; }
    let ob = -1;
    for (const o of f.o) {
      if (!o.label) continue; const l = o.label.toLowerCase(), lp = Array(l.length).fill(false); let s2 = token(t, l, lp, false); if (s2 < 0) s2 = typo(t, l, lp);
      if (s2 >= 0) { ob = Math.max(ob, s2); opts[o.k] = (opts[o.k] ?? lp).map((v, i) => v || lp[i]); }
    }
    if (how === 'name') p.forEach((v, i) => { if (v) pos[i] = true; });
    if (best < 0) { if (ob < 0) return null; best = ob - 250; via = true; }
    total += best;
  }
  return { s: total, pos, opts: via ? opts : null };
}
function searchNow() {
  const q = st.q.trim().toLowerCase(); if (q === MATCH_Q) return; MATCH_Q = q; MATCH = {};
  const toks = q.split(/\s+/).filter(Boolean); if (!toks.length) return;
  for (const P of PANELS) for (const id of P.ids) { const m = matchMod(by(id), P, toks); if (m) MATCH[id] = m; }
}
const searching = () => st.q.trim().length > 0;
const best = () => { let b = null; for (const id in MATCH) if (!b || MATCH[id].s > MATCH[b].s) b = id; return b; };
// Matches in reading order: panels top to bottom, left to right, then rows.
function visibleOrder() {
  const ps = [...PANELS].sort((a, b) => Math.round((D[a.k] ?? 0) / 40) - Math.round((D[b.k] ?? 0) / 40) || PS[a.k].x - PS[b.k].x);
  return ps.flatMap(P => P.ids.filter(id => !searching() || MATCH[id]));
}

// ==== Actions ========================================================================================
const local = () => [(M.x - T.x) / T.s, (M.y - T.y) / T.s];
function sparks(x, y, on) {
  if (reduced) return; const n = on ? MO.sparks[0] : MO.sparks[1];
  for (let i = 0; i < n; i++) {
    const a = -Math.PI * (.08 + .84 * rnd()), sp = lerp(...MO.sparkSpeed, rnd()) * (on ? 1 : .7), life = lerp(...MO.sparkLife, rnd());
    st.sparks.push({ x, y, vx: Math.cos(a) * sp, vy: Math.sin(a) * sp - 20, t: 0, life, sz: rnd() < .45 ? 2 : 1.5, c: on ? [AMBER, GLOW, AMBER, SNOW][i % 4] : [ASH, LINE][i % 2], a: on ? 1 : .6 });
  }
}
function flip(f, ox, sx, sy) {
  if (f.fixed) return; change(() => f.on = !f.on); const P = panelOf(f.id), n = P.ids.indexOf(f.id);
  st.ox[f.id] = ox; play(f.on ? 'on' : 'off', rowPitch(n)); sparks(sx, sy, f.on);
  kick('rk' + f.id, MO.rowKick); kick('rc' + P.k, MO.recoilKick);
}
function toggleDrawer(P, f) {
  const S_ = PS[P.k], open = S_.open !== f.id; S_.open = open ? f.id : null; play(open ? 'drawer' : 'shut');
  if (open) { st.see = f.id; if (S_.fold) S_.fold = false; } finishNaming(); st.xyzAt = null; st.bind = null; save();
}
function preset(i) {
  const before = snap(), list = F.filter((f, j) => !f.fixed && f.on !== PRESETS[i].on[j]);
  if (!list.length) return play('deny');
  st.undo.push(before); if (st.undo.length > 50) st.undo.shift();
  st.jobs = list.map((f, n) => ({ t: n * MO.presetStep, f, on: !f.on, n })); st.jobT = 0; play('click');
}
function runJobs() {
  if (!st.jobs.length) return; st.jobT += dt;
  while (st.jobs.length && st.jobs[0].t <= st.jobT) {
    const j = st.jobs.shift(); j.f.on = j.on; st.ox[j.f.id] = PW / 2; play(j.on ? 'on' : 'off', rowPitch(j.n));
    const r = ROWS[j.f.id]; if (r && r[3] > 4) sparks(r[0] + PW / 2, r[1] + ROW / 2, j.on); kick('rk' + j.f.id, MO.rowKick * .6);
  }
}
function nextSpotName() { const taken = n => SPOTS.some(s => s.n === n); if (!taken('Spot')) return 'Spot'; for (let n = 2; ; n++) if (!taken('Spot ' + n)) return 'Spot ' + n; }
function addSpot(at) {
  const id = Math.max(0, ...SPOTS.map(s => s.id)) + 1, c = SPOTS.length ? SPOTS[SPOTS.length - 1].c % 5 + 1 : 1, k = SPOTS.length;
  change(() => SPOTS.push({ id, n: nextSpotName(), c, at, fx: .47 + (k % 4) * .025, fy: .6 + (k % 3) * .03 })); play('drop');
}
// spots::numbers: whole numbers out of however people copy coordinates.
function numbers(text) {
  const out = []; let i = 0; const dig = c => c >= '0' && c <= '9';
  while (i < text.length) {
    const sign = (text[i] === '-' || text[i] === '+') && i + 1 < text.length && (dig(text[i + 1]) || text[i + 1] === '.');
    if (dig(text[i]) || sign) { const s = i; i += sign ? 1 : 0; while (i < text.length && (dig(text[i]) || text[i] === '.')) i++; const v = parseFloat(text.slice(s, i)); if (Number.isFinite(v)) out.push(Math.floor(v)); }
    else i++;
  }
  return out;
}
function paste(text) { const n = numbers(text ?? ''); if (!n.length) return false; n.slice(0, 3).forEach((v, k) => st.xyz[k] = String(v)); st.xyzAt = Math.min(n.length, 3) - 1; st.typed = 0; return true; }
// The real clipboard when the browser hands it over quickly, else the next sample (Firefox asks first).
function pasteClick() {
  let done = false; const take = t => { if (done) return; done = true; if (!paste(t)) { paste(CLIP_SAMPLES[st.clipN++ % CLIP_SAMPLES.length]); } play('click'); };
  try { navigator.clipboard.readText().then(take, () => take('')); } catch { take(''); }
  setTimeout(() => take(''), 600);
}
const xyzBad = k => { const t = st.xyz[k]; return t !== '' && !(/^-?\d+$/.test(t) && Math.abs(+t) <= XYZ_MAX[k]); };
const xyzValue = () => [0, 1, 2].every(k => st.xyz[k] !== '' && !xyzBad(k)) ? st.xyz.map(Number) : null;
function addAt() { const v = xyzValue(); if (!v) return play('deny'); addSpot(v); st.xyz = ['', '', '']; st.xyzAt = null; }
function finishNaming() { const n = st.naming; if (!n) return; st.naming = null; const name = n.text.trim().slice(0, 24); const s = SPOTS.find(s => s.id === n.id); if (s && name && name !== s.n) change(() => s.n = name); }
function setOpen(v) {
  if (st.open === v) return; st.open = v; st.ot = 0; st.ct = 0; play(v ? 'open' : 'close');
  if (!v) { finishNaming(); st.drag = null; st.press = null; st.bind = null; st.xyzAt = null; GX = GY = null; save(); }
}
function front(k) { ORDER = ORDER.filter(o => o !== k).concat(k); }

// ==== Layout: AxolotlClient's layoutColumns, as an even grid ===============================================
const natural = P => PAD_T + P.ids.length * ROW + PAD_B;
function layout(animate) {
  const n = PANELS.length, fit = Math.max(1, Math.floor((W - 2 * MARGIN + GAP) / (PW + GAP))), rows = Math.ceil(n / Math.min(n, fit)), cols = Math.ceil(n / rows);
  const x0 = Math.round((W - (cols * PW + (cols - 1) * GAP)) / 2); let y = TOP;
  for (let r = 0; r < rows; r++) {
    let tall = 0;
    for (let c = 0; c < cols && r * cols + c < n; c++) {
      const P = PANELS[r * cols + c], S_ = PS[P.k]; S_.x = x0 + c * (PW + GAP); S_.y = y; S_.open = null;
      S_.fold = y + HEAD + Math.min(natural(P), ROW * 3 + 4) > H - MARGIN; tall = Math.max(tall, HEAD + natural(P));
      if (!animate) { jump('px' + P.k, S_.x); jump('py' + P.k, S_.y); }
    }
    y += tall + GAP;
  }
  ORDER = PANELS.map(P => P.k); save();
}
const overlapX = (a, b) => PS[a].x < PS[b].x + PW && PS[a].x + PW > PS[b].x;
// Panels below an opening drawer make room as far as the screen allows; whatever is left over scrolls.
function arrange() {
  const dragged = st.drag?.k, list = ORDER.filter(k => k !== dragged).sort((a, b) => PS[a].y - PS[b].y || ORDER.indexOf(a) - ORDER.indexOf(b));
  for (const a of list) {
    let y = PS[a].y;
    for (const b of list) { if (b === a) break; if (overlapX(a, b)) y = Math.max(y, D[b] + HEAD + (WANT[b] ?? 0) + GAP); }
    D[a] = Math.min(y, Math.max(PS[a].y, H - MARGIN - HEAD));
  }
  for (const a of list) {
    let lim = H - MARGIN - D[a] - HEAD;
    for (const b of list) if (b !== a && overlapX(a, b) && D[b] > D[a] + HEAD / 2) lim = Math.min(lim, D[b] - GAP - D[a] - HEAD);
    CAP[a] = Math.max(0, lim);
  }
  if (dragged) { D[dragged] = st.drag.y; CAP[dragged] = Math.max(0, H - MARGIN - st.drag.y - HEAD); }
}
function clampAll() { for (const k in PS) { PS[k].x = clamp(PS[k].x, 0, Math.max(0, W - PW)); PS[k].y = clamp(PS[k].y, 0, Math.max(0, H - HEAD)); } }

// ==== Controls (the classic menu's, src/app/view.rs) ======================================================
// The switch is a small window on a horizon: on, the sun is up.
function sun(id, x, y, on, z) {
  const w = 20, hh = 11, h = ease(id + 'h', z.hov ? 1 : 0, 24), t = spring(id + 't', on ? 1 : 0, 4.6, .52), pr = ease(id + 'p', z.act ? 1 : 0, 60), k = clamp(t);
  push(0, pr); box(x, y, w, hh, mix(mix(DUSK, LINE, h), mix(0x6A5568, 0x8C7384, h), k));
  clip(x + 1, y + 1, w - 2, hh - 2, () => {
    fill(x, y, w, 4, mix(0x17161D, 0x655F94, k)); fill(x, y + 4, w, 2, mix(0x1B1A22, 0xC98066, k)); fill(x, y + 6, w, 5, mix(0x201E28, 0xF5AE62, k));
    fill(x + w / 2 - 2.5 + (t - .5) * 5, lerp(y + hh - 4, y + 2.6, t) - h * (on ? -.8 : 1.6), 5, 5, mix(0x7B7588, 0xFFF6DC, k));
    fill(x, y + hh - 3, w, 3, mix(0x413D4E, 0x3B2A33, k));
  }); pop();
}
function chase(id, to, size, fast, slow) {
  const ahead = to > (SP.get(id + 'a')?.x ?? to);
  return [spring(id + 'a', to, ahead ? slow : fast, MO.chaseZ), spring(id + 'b', to + size, ahead ? fast : slow, MO.chaseZ)];
}
function segs(id, rx, y, o) {
  const ws = o.items.map(i => tw(i) + 12), w = ws.reduce((a, b) => a + b, 0), x = rx - w; let X = x; box(x, y, w, 15, INK);
  const [a, b] = chase(id + 'th', ws.slice(0, o.v).reduce((s, v) => s + v, 0), ws[o.v], 9, 5.5); box(x + a + 1, y + 1, b - a - 2, 13, LINE);
  o.items.forEach((n, i) => {
    const z = zone(id + i, X, y, ws[i], 15), h = ease(id + i + 'h', z.hov ? 1 : 0, 24), p = ease(id + i + 'p', z.act ? 1 : 0, 60);
    text(n, X + 6, y + 4 + p, mix(i === o.v ? SNOW : ASH, SNOW, h)); if (z.hit && i !== o.v) { change(() => o.v = i); play('click'); } X += ws[i];
  });
}
function slide(id, rx, y, o, sw) {
  const x = rx - sw, z = zone(id, x - 4, y, sw + 8, 15); if (z.hit) st.pre = snap();
  if (z.act) {
    const v = Math.round((o.min + clamp(local()[0] - x, 0, sw) / sw * (o.max - o.min)) / o.step) * o.step;
    if (v !== o.v) { o.v = v; applySelf(); play('tick', 1 + .3 * (v - o.min) / (o.max - o.min)); kick(id + 'g', 5); }
  }
  if (z.up && st.pre) { remember(st.pre); st.pre = null; }
  const n = (o.v - o.min) / (o.max - o.min), t = spring(id + 't', n, z.act ? 14 : 7, .85), g = spring(id + 'g', z.act ? 1 : z.hov ? .5 : 0, 7, .5), steps = (o.max - o.min) / o.step;
  if (steps <= 10) for (let i = 0; i <= steps; i++) fill(x + i / steps * (sw - 1), y + 11, 1, 1, LINE, .9);
  fill(x, y + 6, sw, 3, INK); fill(x, y + 6, sw * t, 3, AMBER); const w = 5 + g, hh = 9 + g * 2, cx = clamp(sw * t, 1, sw - 1);
  fill(x + cx - w / 2, y + 7.5 + hh / 2, w, 1, INK, .8); box(x + cx - w / 2, y + 7.5 - hh / 2, w, hh, SNOW);
}
function inks(id, rx, y, o) {
  const x = rx - INKS.length * 14 + 2, r = spring(id + 'r', o.v, 7, .7); frame(x + r * 14 - 2, y, 14, 15, SNOW);
  INKS.forEach((c, i) => {
    const z = zone(id + i, x + i * 14 - 2, y, 14, 15), h = spring(id + i + 'h', z.hov ? 1 : 0, 8, .45); fill(x + i * 14, y + 12, 10, 1, INK, .7);
    box(x + i * 14, y + 2.5 - h * 1.5 + (z.act ? 2 : 0), 10, 10, c); if (z.hit && o.v !== i) { change(() => o.v = i); play('click'); kick(id + i + 'h', -18); }
  });
}
function keycap(id, rx, y, o) {
  const wait = st.bind?.id === id, s = wait ? 'Press a key' : st.keys[o.key], w = spring(id + 'w', tw(s) + 14, 7, .8), x = rx - w, z = zone(id, x, y - 1, w, 17);
  const h = ease(id + 'h', z.hov ? 1 : 0, 24), d = spring(id + 'd', z.act || wait ? 1 : 0, 10, .55) * 2;
  box(x, y + 2, w, 14, INK); box(x, y + d, w, 14, wait ? AMBER : mix(DUSK, LINE, h)); if (!wait) fill(x + 1, y + d, w - 2, 1, LINE, .9);
  clip(x + 2, y - 1, w - 4, 19, () => text(s, x + w / 2 - tw(s) / 2, y + 3 + d, wait ? INK : SNOW));
  if (z.hit) { st.bind = wait ? null : { id, o }; play('click'); }
}
function tbtn(id, x, y, label, show, o = {}) {
  const v = ease(id + 'v', show ? 1 : 0, 22), w = o.w ?? tw(label) + (o.icon ? 22 : 12); if (v < .02) return w;
  const z = show ? zone(id, x, y, w, 15) : {}, h = ease(id + 'h', z.hov ? 1 : 0, 24), p = z.act ? 1 : 0;
  push(0, (1 - v) * 4 + p, 1, v);
  if (o.fill) { if (!p) box(x, y + 1, w, 15, 0xB5732A); box(x, y, w, 15, mix(AMBER, 0xFFD084, h)); } else box(x, y, w, 15, o.plain ? mix(DUSK, LINE, h) : DUSK, o.plain ? 1 : h);
  const tc = o.fill ? INK : mix(o.c ?? ASH, SNOW, h); if (o.icon) bits(x + 6, y + 4, ICON[o.icon], tc); text(label, x + (o.icon ? 16 : 6), y + 4, tc); pop();
  if (z.hit) o.go(); return w;
}
// Text with some letters lit: the search's matches.
function lit(s, x, y, c, pos, a = 1) {
  if (!pos || !pos.some(Boolean)) return text(s, x, y, c, { a });
  let i = 0; while (i < s.length) { const m = !!pos[i]; let j = i; while (j < s.length && !!pos[j] === m) j++; const part = s.slice(i, j), X = x + (i ? tw(s.slice(0, i)) + 1 : 0); text(part, X, y, m ? AMBER : c, { a }); if (m && part.trim()) fill(X, y + 9, tw(part), 1, AMBER, .5 * a); i = j; }
}
function chev(cx, cy, turn, c, a = 1) {
  const r = turn * Math.PI / 2, co = Math.cos(r), si = Math.sin(r);
  for (const [dx, dy] of CHEV) fill(cx + dx * co - dy * si - .5, cy + dx * si + dy * co - .5, 1, 1, c, a);
}
const inside = (x, y, w, h) => { const X = T.x + x * T.s, Y = T.y + y * T.s; return M.x >= X && M.x < X + w * T.s && M.y >= Y && M.y < Y + h * T.s && (!C || (M.x >= C[0] && M.x < C[2] && M.y >= C[1] && M.y < C[3])); };

// ==== The sky behind every header (src/sky.rs, in screen coordinates) =====================================
const SKY = [[0, 0x7B94D6, 0xFFC187], [1800, 0x78A8F2, 0xC3DCFF], [10500, 0x78A8F2, 0xC3DCFF], [12600, 0x4C4F8F, 0xFF8C50], [14000, 0x0E0F20, 0x232749], [21800, 0x0E0F20, 0x232749], [23000, 0x3A4684, 0xF59048], [24000, 0x7B94D6, 0xFFC187]];
const skyAt = t => { let i = 0; while (SKY[i + 1][0] < t) i++; const k = (t - SKY[i][0]) / (SKY[i + 1][0] - SKY[i][0]); return [mix(SKY[i][1], SKY[i + 1][1], k), mix(SKY[i][2], SKY[i + 1][2], k)]; };
const skyInk = () => lum(mix(...skyAt(st.time), .3)) > .66 ? { c: DARK_INK, sh: false } : { c: SNOW, sh: true };
const hill = (i, a, b) => Math.sin(i * a + b) * 1.8 + Math.sin(i * a * 2.3 + b * 3) * 1.1;
const SKY_PATH = [.04, .96], SUN = 8, MOON = 6, FAR = [4, .7], NEAR = [2, .5];
// ax is the header's x on screen: the sun's path, the stars and the hills belong to the screen, so a
// header is a window onto one shared sky and a dragged panel carries its view across it.
// The sun and moon show in one header only: the highest one under them.
const skyX = v => lerp(W * SKY_PATH[0], W * SKY_PATH[1], v);
function owner(v) { let o = null; if (v > 1) return o; const x = skyX(v); for (const k of ORDER) { const r = RECT[k]; if (r && x > r[0] - SUN && x < r[0] + PW + SUN && (!o || r[1] < RECT[o][1])) o = k; } return o; }
function skyHead(k, ax, w, h) {
  const t = st.time, [top, low] = skyAt(t), night = clamp(1 - lum(low) * 2.4);
  for (let i = 0; i < 9; i++) { const c = mix(top, low, Math.pow(i / 8, 1.5)), y0 = h * i / 9, y1 = h * (i + 1) / 9; if (!i) { fill(1, 0, w - 2, 1, c); fill(0, 1, w, y1 - 1, c); } else fill(0, y0, w, y1 - y0, c); }
  clip(0, 1, w, h - 2, () => {
    if (night > 0) for (let i = 0, n = Math.ceil(W / 6); i < n; i++) { const sx = (i * 73.7 + i * i * 3.1) % W, sy = 2 + (i * 31.3) % (h - 9); if (sx > ax - 2 && sx < ax + w + 2) fill(Math.floor(sx - ax), Math.floor(sy), 1, 1, STAR, night * (.35 + (i % 4) * .18)); }
    const at = v => [skyX(v) - ax, h - 5 - Math.sin(v * Math.PI) * (h - 10)];
    const f = ((t + 1000) % 24000) / 14000, m = ((t + 11000) % 24000) / 10000;
    if (f <= 1 && owner(f) === k) { const [sx, sy] = at(f), X = Math.round(sx - SUN / 2), Y = Math.round(sy - SUN / 2); fill(X, Y, SUN, SUN, GLOW); fill(X + 1, Y + 1, SUN - 2, SUN - 2, 0xFFF8E2); }
    if (m <= 1 && owner(m) === k) { const [sx, sy] = at(m), X = Math.round(sx - MOON / 2), Y = Math.round(sy - MOON / 2); fill(X, Y, MOON, MOON, 0xC6CFE6); fill(X + 1, Y + 1, 2, 2, 0xA3AECC); fill(X + 4, Y + 3, 1, 2, 0xA3AECC); }
    const far = mix(low, NIGHT, .62);
    for (let i = Math.floor(ax / 5), e = Math.ceil((ax + w) / 5); i <= e; i++) { const q = Math.round(FAR[0] + hill(i, .42, 1.3) * FAR[1]); fill(i * 5 - ax, h - q, 5, q, far); }
    for (let i = Math.floor(ax / 7), e = Math.ceil((ax + w) / 7); i <= e; i++) { const q = Math.max(1, Math.round(NEAR[0] + hill(i, .36, 4.2) * NEAR[1])); fill(i * 7 - ax, h - q, 7, q, NIGHT); }
  });
}

// ==== Panels =================================================================================================
function appear(k, i) {
  const n = PANELS.length, gate = st.open ? st.ot >= i * MO.stagger : st.ct < (n - 1 - i) * MO.closeStagger;
  return spring('ap' + k, gate ? 1 : 0, ...(st.open ? MO.appear : MO.vanish), 0);
}
function magnet(k, x, y) {
  const h = RECT[k]?.[3] ?? HEAD, cx = [[MARGIN, MARGIN], [W - MARGIN - PW, W - MARGIN], [W / 2 - PW / 2, W / 2]], cy = [[MARGIN, MARGIN], [TOP, TOP], [H - MARGIN - h, H - MARGIN], [H / 2 - h / 2, H / 2]];
  for (const o of ORDER) {
    if (o === k || !RECT[o]) continue; const [a, b, , hb] = RECT[o];
    cx.push([a, a], [a + PW + GAP, a + PW + GAP / 2], [a - GAP - PW, a - GAP / 2]);
    cy.push([b, b], [b + hb + GAP, b + hb + GAP / 2], [b + hb / 2 - h / 2, b + hb / 2], [b - h - GAP, b - GAP / 2]);
  }
  const pickBest = (v, L) => { let r = null; for (const [p, g] of L) { const d = Math.abs(v - p); if (d < SNAP && (!r || d < r[2])) r = [p, g, d]; } return r; }, A = pickBest(x, cx), B = pickBest(y, cy);
  if ((A && A[1] !== GX) || (B && B[1] !== GY)) play('snap');
  GX = A ? A[1] : null; GY = B ? B[1] : null; if (A) GXL = A[1]; if (B) GYL = B[1];
  return [clamp(A ? A[0] : x, 0, W - PW), clamp(B ? B[0] : y, 0, H - HEAD)];
}
function guides() {
  const a = ease('ga', GX === null ? 0 : 1, 30), b = ease('gb', GY === null ? 0 : 1, 30);
  if (a > .02) fill(GXL - .5, M.y - M.y * a, 1, H * a, AMBER, a * .8);
  if (b > .02) fill(M.x - M.x * b, GYL - .5, W * b, 1, AMBER, b * .8);
}

function drawPanel(P, idx) {
  const k = P.k, S_ = PS[k], ap = appear(k, idx); if (ap < .01) { RECT[k] = null; return; }
  const dragging = st.drag?.k === k;
  if (dragging) [st.drag.x, st.drag.y] = magnet(k, M.x - st.drag.gx, M.y - st.drag.gy);
  const x = spring('px' + k, dragging ? st.drag.x : S_.x, ...(dragging ? MO.drag : MO.panel)), yb = spring('py' + k, D[k] ?? S_.y, ...(dragging ? MO.drag : MO.panel));
  const lift = spring('lf' + k, dragging ? 1 : 0, ...MO.lift), rec = spring('rc' + k, 0, ...MO.recoil);
  const y = Math.round((yb - lift * 2 + rec - (1 - ap) * MO.appearDrop) * S) / S;
  const q = searching(), any = !q || P.ids.some(id => MATCH[id]), open = q ? any : !S_.fold;
  const bo = spring('bo' + k, open ? 1 : 0, ...MO.fold), dim = ease('dm' + k, q ? (any ? 1 : .38) : 1, MO.dim), a = clamp(ap * 1.6) * dim;

  // Row layout: each row's height is its header plus its open drawer, folded away when search hides it.
  let cy = PAD_T; const L = [];
  P.ids.forEach((id, i) => {
    const f = by(id), m = MATCH[id], vis = ease('rv' + id, !q || m ? 1 : 0, MO.vis), want = S_.open === id || !!(q && m?.opts), ex = clamp(spring('ex' + id, want ? 1 : 0, ...MO.expand));
    const lines = ex > .004 ? drawer(f, P, q && m?.opts) : null, dh = lines ? lines.reduce((s, l) => s + l.h, 0) + 8 : 0;
    L.push({ f, i, y: cy, h: (ROW + dh * ex) * vis, vis, ex, lines, dh }); cy += (ROW + dh * ex) * vis;
  });
  const content = cy + PAD_B, view = Math.min(content, CAP[k] ?? 999), bodyH = Math.max(0, view * clamp(bo));
  CONTENT[k] = content; WANT[k] = open ? Math.min(content, Math.max(0, H - MARGIN - HEAD - (D[k] ?? S_.y))) : 0;
  const total = HEAD + bodyH; RECT[k] = [x, y, PW, total];

  // Scrolling, and keeping a row someone went to in view (with its drawer, as much as fits).
  const max = Math.max(0, content - view); let sc = st.sc[k] ?? 0;
  if (M.wheel && bodyH > 4 && M.x >= x && M.x < x + PW && M.y >= y + HEAD && M.y < y + total && !active) { sc += M.wheel * .4; M.wheel = 0; st['bar' + k] = 1; }
  const seen = L.find(r => r.f.id === st.see);
  if (seen) { sc = Math.min(Math.max(sc, seen.y + seen.h + 2 - view), seen.y - 2); if (seen.ex > .98 || !(S_.open === seen.f.id || (q && MATCH[seen.f.id]?.opts))) st.see = null; }
  st.sc[k] = sc = clamp(sc, 0, max); const scr = ease('sc' + k, sc, MO.scroll);

  push(x, y, 1, a);
  // Shadow, edge, body.
  box(1, 2 + lift * 3, PW, total, INK, .34 + .2 * lift); if (lift > .02) box(-2, 1 + lift * 2, PW + 4, total + 3 + lift * 4, INK, .16 * lift);
  frame(-1, -1, PW + 2, total + 2, INK, .6);
  zone('_pb' + k, -1, -1, PW + 2, total + 2);
  if (bodyH > .5) { fill(0, HEAD, PW, bodyH - 1, NIGHT, BODY_A); fill(1, HEAD + bodyH - 1, PW - 2, Math.min(1, bodyH), NIGHT, BODY_A); }
  if (bodyH > .5) clip(0, HEAD, PW, bodyH, () => rows(P, L, x, y, scr));
  else HL[k] = null;
  if (max > 0 && bodyH > 4) { st['bar' + k] = Math.max(0, (st['bar' + k] ?? 0) - dt * .9); const bh = Math.max(10, bodyH * view / content); fill(PW - 2, HEAD + (bodyH - bh) * (scr / max), 1, bh, LINE, .5 + Math.min(.5, st['bar' + k] * 2)); }

  // Header: a window on the sky. Click folds, drag moves.
  const hz = zone('hd' + k, 0, 0, PW, HEAD), hh = ease('hh' + k, hz.hov || dragging ? 1 : 0, MO.headHover), ink = skyInk();
  skyHead(k, x, PW, HEAD);
  fill(bodyH < 1 ? 1 : 0, HEAD - 1, bodyH < 1 ? PW - 2 : PW, 1, NIGHT, BODY_A);
  fill(1, 0, PW - 2, 1, 0xFFFFFF, .1 + .08 * hh);
  const uw = (PW - 12) * spring('uw' + k, hh > .5 ? 1 : open ? .55 : 0, ...MO.underline);
  if (uw > .5) fill(PW / 2 - uw / 2, HEAD - 1, uw, 1, AMBER, .55 + .45 * hh);
  text(P.title, 7 + hh, 6, ink.c, { sh: ink.sh });
  const togg = P.ids.filter(id => !by(id).fixed), n = togg.filter(id => by(id).on).length;
  if (togg.length) { const s = n + '/' + togg.length; text(s, PW - 17 - tw(s), 6, ink.c, { a: .62, sh: ink.sh }); }
  chev(PW - 9, 9.5, clamp(bo), ink.c, .85);
  pop();

  if (hz.hit) st.press = { k, x0: M.x, y0: M.y, gx: M.x - x, gy: M.y - yb };
  if (hz.act && st.press?.k === k && !st.drag && Math.hypot(M.x - st.press.x0, M.y - st.press.y0) > 3) { st.drag = { k, gx: st.press.gx, gy: st.press.gy, x, y: yb }; play('pick'); }
  if (hz.up) {
    if (st.drag?.k === k) { S_.x = st.drag.x; S_.y = st.drag.y; st.drag = null; GX = GY = null; play('drop'); kick('rc' + k, MO.dropKick); save(); }
    else if (st.press?.k === k) { S_.fold = !S_.fold; play(S_.fold ? 'shut' : 'click'); save(); }
    st.press = null;
  }
  if (hz.hov && M.rpress) { M.rpress = false; S_.fold = !S_.fold; play(S_.fold ? 'shut' : 'click'); save(); }
}

function rows(P, L, px_, py_, scr) {
  const k = P.k;
  push(0, HEAD - scr);
  // Rows sway a little behind the panel while it moves, the lower ones more: cloth.
  const cl = L.map((r, i) => reduced ? [0, 0] : [clamp(spring('cx' + r.f.id, px_, MO.cloth[0] - i * MO.clothStep, MO.cloth[1]) - px_, -3, 3) * .5, clamp(spring('cy' + r.f.id, py_, MO.cloth[0] - i * MO.clothStep, MO.cloth[1]) - py_, -MO.clothMax, MO.clothMax)]);
  // 1. The highlight glides between rows: the front edge leads, the back edge catches up. Under the sunrise.
  const hr = L.find(r => r.f.id === HL[k] && r.vis > .5), ha = ease('hla' + k, hr ? 1 : 0, MO.hlFade);
  if (hr && ha < .05) { jump('hl' + k + 'a', hr.y); jump('hl' + k + 'b', hr.y + ROW); }
  const to = hr ? hr.y : SP.get('hl' + k + 'a')?.x ?? 0, [ta, tb] = chase('hl' + k, to, ROW, MO.lead, MO.trail);
  if (ha > .01) { const o = cl[hr ? L.indexOf(hr) : 0] ?? [0, 0]; box(2 + o[0], ta + o[1], PW - 4, tb - ta, SLATE, .9 * ha); fill(PW - 3.5, ta + 3 + o[1], 1.5, tb - ta - 6, AMBER, ha); }
  // 2. The sunrise behind every row that is on, and drawer backgrounds.
  L.forEach((r, i) => {
    if (r.vis < .02) return; const f = r.f, id = f.id; push(cl[i][0], r.y + cl[i][1], 1, r.vis);
    if (!f.fixed) {
      const tgt = f.on ? 1 : 0, p = clamp(spring('sw' + id, tgt, ...(f.on ? MO.sweepOn : MO.sweepOff))), ox = st.ox[id] ?? PW / 2, bar = clamp(spring('sb' + id, tgt, ...MO.bar), 0, 1.2);
      if (p > .004) {
        const L_ = lerp(ox, 2, p), R_ = lerp(ox, PW - 2, p), moving = Math.abs(tgt - p) > .003 ? Math.sin(Math.PI * p) : 0, k3 = Math.min(1, p * 3);
        fill(L_, 1, R_ - L_, ROW - 2, AMBER, SWEEP_A[0] * k3); fill(L_, ROW / 2, R_ - L_, ROW / 2 - 1, AMBER, SWEEP_A[1] * k3); fill(L_, ROW - 2, R_ - L_, 1, GLOW, SWEEP_A[2] * k3);
        if (moving > .02) { fill(L_, 1, 1, ROW - 2, GLOW, .9 * moving); fill(R_ - 1, 1, 1, ROW - 2, GLOW, .9 * moving); }
      }
      const bh = (ROW - 6) * bar; if (bh > .3) fill(2, ROW / 2 - bh / 2, 2, bh, AMBER);
    }
    const fl = ease('fl' + id, 0, MO.flash); if (fl > .02) box(2, 1, PW - 4, ROW - 2, SNOW, .28 * fl);
    if (r.dh * r.ex > .5) { const dh = r.dh * r.ex; fill(2, ROW, PW - 4, dh - 1, DUSK, .38); fill(5, ROW + 2, 1, Math.max(0, dh - 6) * r.ex, AMBER, .55); }
    pop();
  });
  // 3. Icons, names, arrows and drawers.
  let hov = null;
  L.forEach((r, i) => {
    if (r.vis < .02) return; const f = r.f, id = f.id, m = MATCH[id], live = r.vis > .5;
    push(cl[i][0], r.y + cl[i][1], 1, r.vis);
    const z = live ? zone('row' + id, 2, 0, PW - 4, ROW) : {}, az = live ? zone('ar' + id, PW - 19, 0, 17, ROW) : {};
    const me = z.hov || az.hov, sel = st.kbd && st.sel === id; if (me || sel) hov = id; if (me) st.hoverNext = id;
    ROWS[id] = [T.x, T.y, PW, ROW * r.vis];
    const e = ease('rh' + id, me || sel ? 1 : 0, MO.hover), hop = spring('hop' + id, me || sel ? 1 : 0, ...MO.hop), on = ease('ro' + id, f.on || f.fixed ? 1 : 0, MO.onTint);
    const rk = spring('rk' + id, 0, ...MO.rowRecoil), pr = ease('rp' + id, z.act ? 1 : 0, MO.press);
    push(0, rk + pr);
    fill(9, 18, 10 - hop * 1.5, 1, INK, .35 + .25 * hop);
    const ia = lerp(.5, 1, on); if (f.icon === 'potion') img('potion_tint', 6, 2 - hop * 2.2, 16, 16, ia); img(f.icon, 6, 2 - hop * 2.2, 16, 16, ia);
    lit(f.name, 27, 6, mix(mix(ASH, SNOW, on), SNOW, e), searching() && m ? m.pos : null);
    pop();
    chev(PW - 10, 10, clamp(r.ex), mix(LINE, SNOW, Math.max(az.hov ? 1 : 0, e * .55, r.ex * .6)), 1);
    if (z.hit) { if (f.fixed) toggleDrawer(P, f); else { const [lx] = local(); flip(f, clamp(lx, 2, PW - 2), M.x, M.y); } }
    if (az.hit) toggleDrawer(P, f);
    if ((z.hov || az.hov) && M.rpress) { M.rpress = false; toggleDrawer(P, f); }
    if (r.dh * r.ex > .5) clip(2, ROW, PW - 4, r.dh * r.ex, () => drawLines(f, r));
    pop();
  });
  pop();
  HL[k] = hov;
}
function drawLines(f, r) {
  zone('_dw' + f.id, 2, ROW, PW - 4, r.dh);
  const n = r.lines.length; let ly = ROW + 4;
  r.lines.forEach((ln, i) => {
    const dl = n <= 1 ? 0 : i / (n - 1) * MO.waveSpread, kk = reduced ? 1 : outCubic((r.ex - dl) / MO.waveLen);
    if (kk > .01 && ln.h > .5) { push(0, ly + (1 - kk) * -MO.waveDrop, 1, kk); ln.draw(); pop(); }
    ly += ln.h;
  });
}

// ==== Drawers: the module's options, laid out for 140 px ====================================================
function drawer(f, P, only) {
  const out = [], id = f.id;
  if (!f.fixed) out.push({ h: 18, draw: () => {
    const z = zone('dsw' + id, 6, -1, PW - 12, 18), e = ease('dsh' + id, z.hov ? 1 : 0, 24), w = f.on ? 'On' : 'Off';
    text(w, LX, 4, mix(f.on ? AMBER : ASH, SNOW, e * .4)); sun('ds' + id, RX - 20, 2.5, f.on, z);
    if (z.hit) flip(f, PW - 20, M.x, M.y);
  } });
  if (!only) { const ls = wrap(f.desc, RX - LX); out.push({ h: ls.length * 10 + 5, draw: () => ls.forEach((l, i) => text(l, LX, i * 10 + 1, ASH)) }); }
  for (const o of f.o) {
    if (only && !only[o.k]) continue;
    if (o.type === 'spots') { out.push(...spotLines()); continue; }
    if (o.type === 'death') { out.push(...deathLines()); continue; }
    out.push(optLine(f, o, only?.[o.k]));
  }
  const show = st.undo.length > 0 || changed(f), fh = spring('ft' + id, show ? 20 : 0, 6, .9);
  out.push({ h: Math.max(0, fh), draw: () => {
    if (fh < 2) return; tbtn('undo' + id, LX - 4, 3, 'Undo', st.undo.length > 0, { icon: 'undo', go: undo });
    const R = 'Reset ' + f.name.toLowerCase(), rw = Math.min(tw(R) + 12, RX - LX - 40); tbtn('rs' + id, RX + 4 - rw, 3, R, changed(f), { go: () => reset(f), w: rw });
  } });
  return out;
}
function optLine(f, o, pos) {
  const id = f.id + '.' + o.k;
  if (o.type === 'presets') return { h: 12 + PRESETS.length * 18 + 2, draw: () => {
    text(o.label, LX, 0, ASH);
    PRESETS.forEach((p, i) => {
      const y = 12 + i * 18, z = zone(id + i, LX - 2, y, RX - LX + 4, 16), h = ease(id + i + 'h', z.hov ? 1 : 0, 24), d = z.act ? 1 : 0;
      box(LX - 2, y + 1, RX - LX + 4, 16, INK, .6); box(LX - 2, y + d, RX - LX + 4, 16, mix(DUSK, LINE, h));
      text(p.name, LX + 3, y + 4 + d, mix(ASH, SNOW, .4 + .6 * h));
      const step = 11, x0 = RX - 15 - (p.icons.length - 1) * step;
      p.icons.forEach((ic, n) => { const hop = spring(id + i + 'i' + n, z.hov && h > n * .15 ? 1 : 0, 5.5, .35); img(ic, x0 + n * step, y - hop * 1.5 + d, 16, 16, .9); });
      if (z.hit) preset(i);
    });
  } };
  const val = o.type === 'slider' ? Math.max(tw(o.max + o.unit), tw(o.v + o.unit)) + 8 : 0;
  const need = { toggle: 20, ink: 84, key: tw(st.keys[o.key] ?? '') + 14, seg: (o.items ?? []).reduce((s, i) => s + tw(i) + 12, 0), slider: 46 + val }[o.type];
  const under = o.type !== 'toggle' && LX + tw(o.label) + 6 + need > RX, lines = o.type === 'toggle' ? wrap(o.label, RX - 26 - LX) : [o.label], extra = (lines.length - 1) * 10;
  return { h: (under ? 32 : 19) + extra, draw: () => {
    const z = o.type === 'toggle' ? zone(id, 6, -2, PW - 12, 18 + extra) : { hov: !active && inside(6, -2, PW - 12, under ? 31 : 18) || (active ?? '').startsWith(id) };
    const e = ease(id + 'l', z.hov ? 1 : 0, 24); if (lines.length > 1) lines.forEach((l, i) => text(l, LX, 4 + i * 10, mix(ASH, SNOW, e))); else lit(o.label, LX, under ? 0 : 4, mix(ASH, SNOW, e), pos); if (under) push(0, 12);
    const edge = under ? LX + need : RX;
    if (o.type === 'toggle') { sun(id, RX - 20, 2 + extra / 2, o.v, z); if (z.hit) { change(() => o.v = !o.v); play(o.v ? 'on' : 'off', 1.5); } }
    if (o.type === 'seg') segs(id, edge, 0, o);
    if (o.type === 'ink') inks(id, edge, 0, o);
    if (o.type === 'key') keycap(id, edge, -1, o);
    if (o.type === 'slider') { const s = o.v + o.unit, sw = under ? RX - val - LX - 4 : Math.min(80, RX - val - 16 - tw(o.label)); text(s, RX - tw(s), 4, mix(SNOW, AMBER, active === id ? 1 : 0)); slide(id, RX - val, 0, o, sw); }
    if (under) pop();
  } };
}
function gem(x, y, c, a = 1, big = 0) { const r = [1, 3, 5, 7, 5, 3, 1]; r.forEach((n, i) => fill(x - n / 2 - .5, y - 4 + i, n + 1, 2, INK, a * .55)); r.forEach((n, i) => fill(x - n / 2, y - 3.5 + i, n, 1, i < 3 ? mix(c, 0xFFFFFF, .35) : c, a)); if (big > .02) fill(x - .5, y - .5, 1, 1, 0xFFFFFF, big * a); }
function spotLines() {
  const out = [];
  if (!SPOTS.length) { const ls = wrap('No waypoints in this world yet. Stand somewhere worth finding again, then mark it.', RX - LX); out.push({ h: ls.length * 10 + 4, draw: () => ls.forEach((l, i) => text(l, LX, i * 10, SNOW, { a: .85 })) }); }
  for (const s of SPOTS) out.push({ h: 16, draw: () => {
    const sid = 'sp' + s.id, naming = st.naming?.id === s.id, over = !active && inside(6, 0, PW - 12, 16); if (over) st.spotNext = s.id;
    const e = ease(sid + 'h', over && !naming ? 1 : 0, 26), pp = spring(sid + 'pop', 1, 5, .6, 0); push(0, (1 - pp) * -5, 1, clamp(pp));
    box(6, 0, PW - 12, 16, DUSK, e * .8);
    const gz = zone(sid + 'g', 6, 0, 15, 16), g = spring(sid + 'gh', gz.hov ? 1 : 0, 8, .4); gem(14, 8 - g * 1.5, INKS[s.c], 1, e);
    if (gz.hit) { change(() => s.c = s.c % 5 + 1); play('click', 1.2); kick(sid + 'gh', -16); }
    if (naming) {
      const fz = zone(sid + 'field', 21, 0, RX - 19, 16); box(21, 0, RX - 19, 16, INK); frame(21, 0, RX - 19, 16, AMBER, .7); text(st.naming.text, 25, 4, SNOW);
      if (!st.naming.text) text(s.n, 25, 4, ASH, { a: .5 });
      const cx = spring(sid + 'caret', st.naming.text ? tw(st.naming.text) + 1 : -1, ...MO.caret); if (now * 1.8 % 2 < 1.2 || st.typed < .4) fill(25 + cx, 3, 1, 10, AMBER);
      if (fz.hit) st.keepNaming = true;
    } else {
      const cut = RX - 40, nz = zone(sid + 'n', 21, 0, cut - 21, 16), u = ease(sid + 'nu', nz.hov ? 1 : 0, 26);
      clip(21, 0, cut - 21, 16, () => { text(s.n, 24, 4, SNOW); fill(24, 13, tw(s.n) * u, 1, LINE); });
      if (nz.hit) { finishNaming(); st.naming = { id: s.id, text: s.n }; st.keepNaming = true; st.typed = 0; play('click'); }
      const d = dist(s.at), ds = d < 3 ? 'Here' : d + ' m'; text(ds, RX - tw(ds) - 2, 4, ASH, { a: 1 - e });
      const rz = zone(sid + 'rm', cut, 0, RX - cut + 4, 16), rk = ease(sid + 'rk', rz.hov ? 1 : 0, 26); text('Remove', RX - tw('Remove') - 2, 4, mix(ASH, EMBER, .35 + .65 * rk), { a: e });
      if (rz.hit) { change(() => SPOTS = SPOTS.filter(v => v !== s)); play('off', .9); }
    }
    pop();
  } });
  out.push({ h: 24, draw: () => tbtn('mark', LX - 2, 5, 'Mark this spot', true, { fill: true, go: () => addSpot([...ME]) }) });
  ['X', 'Y', 'Z'].forEach((l, k) => out.push({ h: 18, draw: () => {
    const fid = 'xyz' + k, x = LX + 10, w = RX - x, z = zone(fid, x, 0, w, 16), focus = st.xyzAt === k, h = ease(fid + 'h', z.hov || focus ? 1 : 0, 24), bad = xyzBad(k);
    text(l, LX, 4, focus ? AMBER : ASH); box(x, 0, w, 16, INK); frame(x, 0, w, 16, bad ? EMBER : mix(LINE, AMBER, focus ? 1 : 0), focus || bad ? 1 : .5 + .5 * h);
    clip(x + 2, 0, w - 4, 16, () => { text(st.xyz[k], x + 4, 4, bad ? EMBER : SNOW); if (focus && (now * 1.8 % 2 < 1.2 || st.typed < .4)) fill(x + 5 + (st.xyz[k] ? tw(st.xyz[k]) : -1), 3, 1, 10, AMBER); });
    if (z.hit) { st.xyzAt = k; st.typed = 0; play('click'); }
  } }));
  out.push({ h: 24, draw: () => {
    const pw = tw('Paste') + 12, ok = !!xyzValue(); tbtn('paste', LX - 2, 4, 'Paste', true, { plain: true, go: pasteClick });
    tbtn('addat', LX + pw + 2, 4, 'Add waypoint', ok, { fill: true, go: addAt });
    const ha = 1 - ease('addatv', ok ? 1 : 0, 22); if (ha > .02) text('Type or paste', LX + pw + 6, 8, ASH, { a: .6 * ha });
  } });
  return out;
}
function deathLines() {
  if (!DEATH) return [{ h: 14, draw: () => text('Nothing to go back for.', LX, 2, SNOW, { a: .85 }) }];
  const [x, y, z] = DEATH.at, far = dist(DEATH.at) + ' m away';
  return [
    { h: 14, draw: () => { bits(LX, 2, ICON.skull, EMBER); text(x + ' ' + y + ' ' + z, LX + 12, 1, SNOW); text(far, RX - tw(far), 1, ASH); } },
    { h: 23, draw: () => tbtn('forget', LX - 2, 3, 'Remove the mark', true, { plain: true, go: () => { change(() => DEATH = null); play('off', .8); } }) },
  ];
}

// ==== Search bar ==================================================================================================
function searchBar() {
  const v = spring('sbar', st.open ? 1 : 0, ...MO.search, 0); if (v < .01) return;
  const w = SEARCH_W, x = Math.round(W / 2 - w / 2), y = 8 - (1 - v) * 10, focus = !st.naming && st.xyzAt === null && !st.bind;
  push(x, y, 1, clamp(v));
  box(1, 2, w, 17, INK, .45); box(0, 0, w, 17, NIGHT, .94); frame(-1, -1, w + 2, 19, INK, .6);
  const z = zone('find', 0, 0, w, 17), hv = ease('fh', z.hov || st.q ? 1 : 0, 22);
  if (z.hit) { finishNaming(); st.xyzAt = null; }
  bits(6, 5, ICON.find, mix(ASH, SNOW, hv));
  clip(16, 0, w - 30, 17, () => {
    const t = tw(st.q), o = Math.max(0, t - (w - 36)); text(st.q || 'Type to search', 18 - o, 5, st.q ? SNOW : ASH, { a: st.q ? 1 : .75 });
    const c = spring('caret', t ? t + 1 : -2, ...MO.caret); if (focus && (now * 1.8 % 2 < 1.2 || st.typed < .4)) fill(18 - o + c, 4, 1, 9, AMBER);
  });
  const qa = ease('qa', st.q ? 1 : 0, 26); fill(w / 2 - (w - 8) * qa / 2, 16, (w - 8) * qa, 1, AMBER, .6 * qa);
  if (st.q) { const cz = zone('clr', w - 15, 0, 15, 17), k = ease('ch', cz.hov ? 1 : 0, 24); bits(w - 11, 6, ICON.x, mix(ASH, SNOW, k)); if (cz.hit) { st.q = ''; play('click'); } }
  pop();
}
// Said under the search bar, over the panels, when nothing matches.
function noMatch() {
  const y = 8 - (1 - (SP.get('sbar')?.x ?? 1)) * 10;
  const none = searching() && !Object.keys(MATCH).length, na = ease('none', none ? 1 : 0, 18);
  if (na > .02) {
    const s = 'Nothing matches "' + st.q.trim() + '". Try "armor" or "time".', ls = wrap(s, 240), bw = Math.max(...ls.map(tw)) + 16, bh = ls.length * 10 + 9;
    push(Math.round(W / 2 - bw / 2), y + 23 + (1 - na) * -4, 1, na); box(1, 2, bw, bh, INK, .45); box(0, 0, bw, bh, NIGHT, .94); ls.forEach((l, i) => text(l, 8, 5 + i * 10, ASH)); pop();
  }
}

// ==== The world behind: backdrop, blur, waypoints and HUD elements =============================================
const BLUR = [4, 8, 13];
function backdrop() {
  const im = IMG.bg, r = Math.max(W / im.width, H / im.height), w = im.width * r, h = im.height * r; BG = { x: (W - w) / 2, y: (H - h) / 2, w, h };
  img('bg', BG.x, BG.y, w, h);
  const p = outCubic(st.p), b = clamp(p * st.blur / 5 * 1.5, 0, 3), i = Math.floor(b);
  if (i > 0) img('bg' + i, BG.x, BG.y, w, h); if (b > i && i < 3) img('bg' + (i + 1), BG.x, BG.y, w, h, b - i);
  if (by('bright').on) fill(0, 0, W, H, 0xFFF4E0, .05 * opt('bright', 'by').v / 100);
  fill(0, 0, W, H, INK, .22 * p);
}
// The backdrop has the real HUD in it, so the mockup draws its own only over the blur, while the menu is open.
const clockText = h24 => { const m = Math.floor((st.time + 6000) % 24000 / 1000 * 60), h = Math.floor(m / 60), mm = String(m % 60).padStart(2, '0'); return h24 ? h + ':' + mm : (h % 12 || 12) + ':' + mm + (h < 12 ? ' am' : ' pm'); };
function parts(list, dry, y = 0) { let x = 0; for (const [s, c, g = 4] of list) { if (!dry) text(s, x, y, c, { sh: 1 }); x += tw(s) + g; } return x - (list.at(-1)?.[2] ?? 4); }
const EL = {
  coords(c, d) { let w = parts([['X', ASH, 3], ['-1797', c, 7], ['Y', ASH, 3], ['114', c, 7], ['Z', ASH, 3], ['799', c]], d), h = 8; const ln = s => { if (!d) text(s, 0, h + 3, ASH, { sh: 1 }); w = Math.max(w, tw(s)); h += 11; }; if (opt('coords', 'biome').v) ln('Cherry Grove, facing east'); if (opt('coords', 'nether').v) ln('Nether: -225, 100'); return [w, h]; },
  clock(c, d) { const s = clockText(opt('clock', 'h24').v), dn = opt('clock', 'day').v ? 'Day 1' : '', day = (st.time + 1000) % 24000 < 14000; if (!d) { fill(0, 1, 6, 6, day ? AMBER : 0xC6CFE6); text(s, 10, 0, c, { sh: 1 }); if (dn) text(dn, 10 + tw(s) + 7, 0, ASH, { sh: 1 }); } return [10 + tw(s) + (dn ? 7 + tw(dn) : 0), 8]; },
  compass(c, d) { const mk = opt('compass', 'marks').v; if (!d) { ['NE', 'E', 'SE'].forEach((s, i) => text(s, 25 + i * 50 - tw(s) / 2, 0, i === 1 ? c : ASH, { sh: 1 })); for (let i = 0; i < 7; i++) fill(i * 25, 2, 1, 4, LINE); if (mk) { gem(67, 14, INKS[4], 1); bits(71, 11, ICON.skull, EMBER); gem(84, 14, AMBER, 1); } } return [150, mk ? 18 : 8]; },
  speed(c, d) { return [parts([['120', c], ['fps', ASH, 8], ...(opt('speed', 'ping').v ? [['24', c], ['ms', ASH]] : [])], d), 8]; },
  pace(c, d) { const k = opt('pace', 'kmh').v; return [parts([[k ? '15.5' : '4.3', c], [k ? 'km/h' : 'blocks/s', ASH]], d), 8]; },
  lightlevel(c, d) { const L = [['Light', ASH, 3], ['11', c, 8], ...(opt('lightlevel', 'sky').v ? [['Sky', ASH, 3], ['15', c]] : [])]; let w = parts(L, d), h = 8; if (opt('lightlevel', 'warn').v) { if (!d) text('Safe from monsters', 0, 11, ASH, { sh: 1 }); w = Math.max(w, tw('Safe from monsters')); h = 19; } return [w, h]; },
  gear(c, d) { const G = [['diamond_chestplate', 400, 528], ['diamond_pickaxe', 1200, 1561]]; G.forEach(([i, n, m], k) => { const s = opt('gear', 'show').v ? Math.round(n / m * 100) + '%' : n + ''; if (!d) { img(i, 0, k * 17, 16, 16); text(s, 21, k * 17 + 4, c, { sh: 1 }); } }); return [21 + tw('1200'), 33]; },
  supplies(c, d) { const R = [...(opt('supplies', 'held').v ? [['cobblestone', '10']] : []), ...(opt('supplies', 'kit').v ? [['firework_rocket', '10'], ['torch', '48']] : []), ...(opt('supplies', 'free').v ? [['bundle', '28 free']] : [])]; R.forEach(([i, s], k) => { if (!d) { img(i, 0, k * 17, 16, 16); text(s, 21, k * 17 + 4, c, { sh: 1 }); } }); return [21 + tw('28 free'), Math.max(8, R.length * 17 - 1)]; },
  effects(c, d) { const X = [['speed', 'Speed II', '1:34'], ['fire_resistance', 'Fire Resistance', '3:30']], w = 14 + tw('Fire Resistance') + 10 + tw('0:00'); if (!d) X.forEach(([i, n, t], k) => { img(i, 0, k * 12, 9, 9); text(n, 14, k * 12 + 1, c, { sh: 1 }); text(t, w - tw(t), k * 12 + 1, ASH, { sh: 1 }); }); return [w, 21]; },
  picks(c, d) { const R = [['oak_log', '+3', 'Oak Log'], ['cobblestone', '+12', 'Cobblestone']], nm = opt('picks', 'names').v; let w = 0; R.forEach(([i, n, s], k) => { const t = nm ? n + ' ' + s : n; w = Math.max(w, 21 + tw(t)); if (!d) { img(i, 0, k * 17, 16, 16); text(n, 21, k * 17 + 4, AMBER, { sh: 1 }); if (nm) text(s, 21 + tw(n) + 4, k * 17 + 4, c, { sh: 1 }); } }); return [w, 33]; },
  keystrokes(c, d) { const cap = (s, x, y, w, on) => { box(x, y, w, 14, on ? c : INK, on ? .9 : .6); text(s, x + w / 2 - tw(s) / 2, y + 3, on ? INK : c); }, ms = opt('keystrokes', 'mouse').v, cps = opt('keystrokes', 'cps').v; if (!d) { cap('W', 16, 0, 15, true); cap('A', 0, 16, 15); cap('S', 16, 16, 15); cap('D', 32, 16, 15); if (ms) { cap('LMB', 0, 32, 23); cap('RMB', 24, 32, 23); } if (cps) text('7 cps', 52, ms ? 36 : 20, ASH, { sh: 1 }); } return [cps ? 52 + tw('7 cps') : 47, ms ? 46 : 30]; },
  attack(c, d) { if (!d) { fill(0, 0, 16, 2, INK, .7); fill(0, 0, 11, 2, c); } return [16, 2]; },
  use(c, d) { const s = opt('use', 'seconds').v; if (!d) { fill(0, 0, 40, 2, INK, .7); fill(0, 0, 26, 2, AMBER); if (s) text('0.4 s', 20 - tw('0.4 s') / 2, 5, c, { sh: 1 }); } return [40, s ? 13 : 2]; },
};
const STACKS = [[0, 0, ['coords', 'speed', 'pace', 'lightlevel']], [1, 0, ['clock', 'effects']], [1, 1, ['gear', 'supplies']], [0, .5, ['picks']], [0, 1, ['keystrokes']], [.5, 0, ['compass']], [.5, .5, ['attack', 'use']]];
function hud(vis) {
  for (const [ax, ay, ids] of STACKS) {
    let off = ay === .5 ? (ax === .5 ? 10 : -16) : 6;
    for (const id of ids) {
      const f = by(id), v = spring('ev' + id, f.on ? 1 : 0, ...MO.element, 0), g = ease('eg' + id, !f.on && st.hoverRow === id ? 1 : 0, MO.ghost), a = Math.max(clamp(v), g * .55) * vis;
      const c = INKS[opt(id, 'ink').v], plate = opt(id, 'look').v === 0 && id !== 'attack' && id !== 'use', sz = [(S - 1) / S, 1, (S + 1) / S][opt(id, 'size').v], pd = plate ? 5 : 1;
      const [cw, ch] = EL[id](c, true), w = (cw + pd * 2) * sz, h = (ch + pd * 2) * sz;
      const tx = ax === 0 ? 6 : ax === 1 ? W - 6 - w : W / 2 - w / 2, ty = ay === 0 ? off : ay === 1 ? H - off - h : H / 2 + off;
      const x = spring('elx' + id, tx, 6, .85), y = spring('ely' + id, ty, 6, .85);
      if (a > .02) {
        push(x, y, sz, a); if (plate) box(0, 0, cw + pd * 2, ch + pd * 2, NIGHT, .78); push(pd, pd); EL[id](c, false); pop(); pop();
        const k = ease('ec' + id, st.hoverRow === id ? 1 : 0, 26); if (k > .02) corners(x - 3, y - 3, w + 6, h + 6, f.on ? SNOW : AMBER, k * vis);
      }
      off += (h + 3) * Math.max(clamp(v), g);
    }
  }
  // Hidden hunger sits on the backdrop's own food bar.
  const hv = spring('food', by('hunger').on ? 1 : st.hoverRow === 'hunger' ? .5 : 0, 5, .8, 0);
  if (hv > .02) {
    const x0 = BG.x + 985 / 1920 * BG.w, x1 = BG.x + 1141 / 1920 * BG.w, y = Math.round(BG.y + 997 / 1080 * BG.h), bw = x1 - x0, f = bw * .26 * hv;
    fill(x0, y, bw, 1, INK, .5 * clamp(hv) * vis); fill(x1 - f, y, f, 1, AMBER, vis); if (st.hoverRow === 'hunger') corners(x0 - 3, y - 3, bw + 6, 7, SNOW, vis);
  }
}
function corners(x, y, w, h, c, a) { for (const [X, Y, sx, sy] of [[x, y, 1, 1], [x + w, y, -1, 1], [x, y + h, 1, -1], [x + w, y + h, -1, -1]]) { fill(sx > 0 ? X : X - 5, sy > 0 ? Y : Y - 1, 5, 1, c, a); fill(sx > 0 ? X : X - 1, sy > 0 ? Y + 1 : Y - 5, 1, 4, c, a); } }
function markers(vis) {
  const on = by('spots').on, always = opt('spots', 'names').v === 1;
  SPOTS.forEach(s => {
    const x = BG.x + s.fx * BG.w, y = BG.y + s.fy * BG.h, v = spring('mv' + s.id, on ? 1 : 0, 4.5, .6, 0); if (v < .02) return;
    const show = st.hoverSpot === s.id || st.hoverRow === 'spots' || always, u = spring('mu' + s.id, show ? 1 : 0, 5.5, .75), d = dist(s.at), ds = d < 3 ? 'Here' : d + ' m', w = tw(s.n) + tw(ds) + 22;
    push(x, y - (1 - v) * 20 - spring('mb' + s.id, st.hoverSpot === s.id ? 3 : 0, 5, .4), 1, clamp(v) * vis);
    if (u > .03) clip(-7, -8, 7 + w * clamp(u), 16, () => { box(-6, -7, w, 14, NIGHT, .82); text(s.n, 8, -3.5, SNOW, { a: u }); text(ds, 8 + tw(s.n) + 5, -3.5, ASH, { a: u }); });
    gem(0, 0, INKS[s.c], 1, u); pop();
  });
  if (DEATH) {
    const x = BG.x + DEATH.fx * BG.w, y = BG.y + DEATH.fy * BG.h, v = spring('mvd', by('death').on ? 1 : 0, 4.5, .6, 0), u = spring('mud', st.hoverRow === 'death' ? 1 : 0, 5.5, .75); if (v < .02) return;
    const s = 'You died here', ds = dist(DEATH.at) + ' m', w = tw(s) + tw(ds) + 22;
    push(x, y - (1 - v) * 20, 1, clamp(v) * vis); if (u > .03) clip(-7, -8, 7 + w * clamp(u), 16, () => { box(-6, -7, w, 14, NIGHT, .82); text(s, 8, -3.5, SNOW, { a: u }); text(ds, 8 + tw(s) + 5, -3.5, ASH, { a: u }); });
    bits(-4.5, -4, ICON.skull, INK, .5); bits(-3.5, -3.5, ICON.skull, EMBER); pop();
  }
}
function drawSparks() {
  st.sparks = st.sparks.filter(s => (s.t += dt) < s.life);
  for (const s of st.sparks) { s.vy += MO.gravity * dt; s.x += s.vx * dt; s.y += s.vy * dt; const k = 1 - s.t / s.life, z = Math.max(1, s.sz * (.5 + .5 * k)); fill(s.x - z / 2, s.y - z / 2, z, z, s.c, s.a * Math.min(1, k * 1.8)); }
}

// ==== Frame =========================================================================================================
function step() {
  tick++; st.typed += dt; T = { x: 0, y: 0, s: 1, a: 1 }; C = null;
  if (st.open) st.ot += dt; else st.ct += dt;
  st.p = reduced ? +st.open : clamp(st.p + dt / (st.open ? MO.blurIn : -MO.blurOut));
  if (M.press && st.open) for (let i = ORDER.length - 1; i >= 0; i--) { const r = RECT[ORDER[i]]; if (r && M.x >= r[0] && M.x < r[0] + r[2] && M.y >= r[1] && M.y < r[1] + r[3]) { front(ORDER[i]); break; } }
  const pressed = M.press; st.keepNaming = false;
  searchNow(); runJobs(); arrange();
  st.hoverRow = st.hoverNext ?? null; st.hoverSpot = st.spotNext ?? null; st.hoverNext = st.spotNext = null;
  backdrop();
  const vis = clamp(st.p * 2 - .6);
  if (vis > 0) { markers(vis); hud(vis); }
  if (st.open || st.ct < 1) {
    searchBar();
    ORDER.forEach(k => { if (st.drag && k === st.drag.k) guides(); drawPanel(PANELS.find(P => P.k === k), PANELS.findIndex(P => P.k === k)); });
    if (!st.drag) guides();
    noMatch();
  }
  drawSparks();
  if (pressed && st.naming && !st.keepNaming) finishNaming();
  if (pressed && st.xyzAt !== null && !/^(xyz|paste|addat)/.test(active ?? '')) st.xyzAt = null;
  if (pressed && st.bind && active !== st.bind.id) st.bind = null;
  if (!M.down) active = null; hot = hotNext; hotNext = null;
  const hk = hot && !hot.startsWith('_') ? hot.replace(/^ar/, 'row') : null;
  if (hk !== st.lastHot) { if (hk && st.moved && !M.down && now - st.hoverAt > .04) { play('hover'); st.hoverAt = now; } st.lastHot = hk; }
  st.moved = false; M.press = M.release = M.rpress = false; M.wheel = 0;
}
function run(ms) { for (let t = 0; t < ms; t += 8) { dt = .008; now += dt; step(); } }

// ==== Input =========================================================================================================
const NAMES = { ' ': 'Space', ShiftRight: 'Right Shift', ShiftLeft: 'Left Shift', ControlLeft: 'Left Ctrl', ControlRight: 'Right Ctrl', AltLeft: 'Left Alt', AltRight: 'Right Alt', Enter: 'Enter', Tab: 'Tab' };
function keydown(e) {
  const k = e.key, ctrl = e.ctrlKey || e.metaKey;
  if (st.bind) { if (k !== 'Escape') { const o = st.bind.o; change(() => st.keys[o.key] = NAMES[e.code] ?? NAMES[k] ?? (k.length === 1 ? k.toUpperCase() : k)); play('on', 1.5); } else play('shut'); st.bind = null; return true; }
  // Right Shift toggles when it is let go alone, so a capital typed with it stays a capital.
  if (e.code === 'ShiftRight') { if (!e.repeat) st.shiftAlone = true; return false; }
  st.shiftAlone = false;
  if (!st.open) return false;
  if (st.naming) {
    if (k === 'Enter') { finishNaming(); play('click'); } else if (k === 'Escape') st.naming = null; else if (k === 'Backspace') st.naming.text = ctrl ? '' : st.naming.text.slice(0, -1);
    else if (k.length === 1 && !ctrl && st.naming.text.length < 24) st.naming.text += k; else return false;
    st.typed = 0; return true;
  }
  if (st.xyzAt !== null) {
    const f = st.xyzAt;
    if (k === 'Escape') st.xyzAt = null; else if (k === 'Enter') addAt(); else if (k === 'Tab') st.xyzAt = (f + (e.shiftKey ? 2 : 1)) % 3;
    else if (k === 'Backspace') st.xyz[f] = ctrl ? '' : st.xyz[f].slice(0, -1);
    else if (ctrl && k.toLowerCase() === 'v') return false; // the paste event brings the text
    else if (/^\d$/.test(k) && st.xyz[f].replace('-', '').length < XYZ_DIGITS[f] || k === '-' && !st.xyz[f]) { st.xyz[f] += k; play('type'); }
    else if (k.length === 1) play('deny'); else return false;
    st.typed = 0; return true;
  }
  if (ctrl && k.toLowerCase() === 'z') { undo(); return true; }
  if (ctrl && k === 'Backspace') { st.q = ''; afterType(); return true; }
  if (ctrl || e.altKey) return false;
  if (k === 'Escape') { if (st.q) { st.q = ''; afterType(); play('click'); } else setOpen(false); return true; }
  if (k === 'Backspace') { st.q = st.q.slice(0, -1); afterType(); return true; }
  if (k === 'ArrowDown' || k === 'ArrowUp') {
    const v = visibleOrder(); if (!v.length) { play('deny'); return true; } const i = v.indexOf(st.sel), n = i < 0 ? 0 : clamp(i + (k === 'ArrowDown' ? 1 : -1), 0, v.length - 1);
    st.sel = v[n]; st.kbd = true; st.see = v[n]; play('tick', 1 + n / v.length * .3); return true;
  }
  if (k === 'Enter') {
    const id = st.kbd && st.sel && (!searching() || MATCH[st.sel]) ? st.sel : searching() ? best() : null; if (!id) { play('deny'); return true; }
    const f = by(id), P = panelOf(id), r = ROWS[id]; PS[P.k].fold = false;
    if (f.fixed) toggleDrawer(P, f); else flip(f, PW / 2, r ? r[0] + 30 : W / 2, r ? r[1] + ROW / 2 : H / 2);
    jump('fl' + id, 1); st.sel = id; st.kbd = true; return true;
  }
  if (k.length === 1 && (k !== ' ' || st.q) && st.q.length < 24) { st.q += k; play('type'); afterType(); return true; }
  return false;
}
function afterType() { st.typed = 0; searchNow(); const b = best(); st.sel = b; st.kbd = !!b; if (b) st.see = b; for (const k in st.sc) st.sc[k] = 0; }
const pos = e => { const b = cv.getBoundingClientRect(); M.x = (e.clientX - b.left) / b.width * W; M.y = (e.clientY - b.top) / b.height * H; };
cv.addEventListener('pointermove', e => { pos(e); st.kbd = false; st.moved = true; });
cv.addEventListener('pointerdown', e => { audio(); cv.focus(); pos(e); if (e.button === 2) { M.rpress = true; return; } if (e.button) return; cv.setPointerCapture(e.pointerId); M.down = M.press = true; });
cv.addEventListener('pointerup', e => { if (e.button) return; pos(e); M.down = false; M.release = true; });
cv.addEventListener('pointerleave', () => { if (!M.down) M.x = M.y = -99; });
cv.addEventListener('contextmenu', e => e.preventDefault());
cv.addEventListener('wheel', e => { e.preventDefault(); M.wheel += e.deltaY * (e.deltaMode === 1 ? 16 : 1); }, { passive: false });
addEventListener('paste', e => {
  const t = e.clipboardData?.getData('text') ?? ''; if (!st.open) return;
  if (st.naming) { st.naming.text = (st.naming.text + t.replace(/[\x00-\x1f]/g, '')).slice(0, 24); st.typed = 0; e.preventDefault(); }
  else if (st.xyzAt !== null || PS.world.open === 'spots') { if (paste(t)) play('click'); else play('deny'); e.preventDefault(); }
});
addEventListener('keydown', e => { if (e.target !== cv && e.target !== document.body) return; audio(); if (keydown(e)) e.preventDefault(); });
addEventListener('keyup', e => { if (e.code === 'ShiftRight' && st.shiftAlone && !st.bind && !st.naming && st.xyzAt === null) setOpen(!st.open); st.shiftAlone = false; });

// ==== Toolbar ======================================================================================================
const $ = i => document.getElementById(i);
function bar() { if (!$('bsound')) return; $('bsound').value = st.level; $('bmotion').value = reduced ? 'less' : 'full'; }
function size() {
  const r = devicePixelRatio || 1, b = cv.getBoundingClientRect(); cv.width = Math.round(b.width * r); cv.height = Math.round(b.height * r);
  S = +$('bs').value * Math.max(1, Math.round(r)); W = cv.width / S; H = cv.height / S; clampAll();
}
function wire() {
  $('bmenu').onclick = () => { audio(); setOpen(!st.open); cv.focus(); };
  $('breset').onclick = () => { audio(); layout(true); st.q = ''; play('drop'); cv.focus(); };
  $('bs').onchange = () => { size(); layout(false); cv.focus(); };
  $('bt').oninput = e => st.time = +e.target.value;
  $('bsound').onchange = e => { audio(); st.level = e.target.value; opt('menu', 'sounds').v = st.level !== 'off'; play('click'); cv.focus(); };
  $('bmotion').onchange = e => { opt('menu', 'motion').v = e.target.value === 'less' ? 1 : 0; applySelf(); cv.focus(); };
  addEventListener('resize', () => { size(); arrange(); });
}

// ==== Start, and deterministic screenshots (?shot=open|drawer|search&q=..|toggle|drag|spots|settings|closed) =======
const rowAt = id => { const r = ROWS[id]; return r ? [r[0] + 60, r[1] + ROW / 2] : [W / 2, H / 2]; };
const fake = (k, code = '') => ({ key: k, code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, repeat: false });
const mock = window.mock = {
  st, F, PS, PANELS, ROWS, RECT, SND, SOUND_LEVELS, run, step, layout, undo, setOpen, match: () => MATCH,
  move(x, y) { M.x = x; M.y = y; st.moved = true; run(40); },
  click(x, y, button = 0) { M.x = x; M.y = y; run(24); if (button === 2) M.rpress = true; else M.down = M.press = true; run(8); if (button !== 2) { M.down = false; M.release = true; } run(16); },
  type(s) { for (const c of s) { keydown(fake(c)); run(50); } },
  key(k) { keydown(fake(k, k === 'ShiftRight' ? 'ShiftRight' : '')); run(16); },
  row: rowAt,
  zr: id => ZR[id], at: id => { const r = ZR[id]; return r ? [r[0] + r[2] / 2, r[1] + r[3] / 2] : null; },
  hit(id, button = 0) { const c = this.at(id); if (!c) return false; this.click(c[0], c[1], button); return true; },
  open(id) { toggleDrawer(panelOf(id), by(id)); st.see = id; run(1500); },
  wheel(x, y, dy) { M.x = x; M.y = y; run(24); M.wheel = dy; run(400); },
  hot: () => hot,
};
function shot(s, u) {
  st.time = +(u.get('time') ?? st.time); if (u.get('scale')) { $('bs').value = u.get('scale'); size(); layout(false); arrange(); }
  if (s !== 'closed') setOpen(true);
  run(1400);
  if (s === 'open') { mock.move(...rowAt('speed')); run(700); }
  if (s === 'drawer') { toggleDrawer(PANELS[1], by('gear')); run(900); mock.move(...rowAt('effects')); run(500); }
  if (s === 'search') { mock.type(u.get('q') ?? 'cord'); run(900); }
  if (s === 'toggle') { const [x, y] = rowAt('compass'); mock.click(x + 20, y); run(+(u.get('ms') ?? 90)); }
  if (s === 'drag') { const r = RECT.daybreak, to = RECT.view; M.x = r[0] + 40; M.y = r[1] + 8; run(24); M.down = M.press = true; run(16); const dx = (to[0] + 2 - r[0]) / 30, dy = (to[1] + to[3] + GAP + 3 - r[1]) / 30; for (let i = 0; i < 30; i++) { M.x += dx; M.y += dy; run(16); } run(+(u.get('ms') ?? 60)); }
  if (s === 'spots') { toggleDrawer(PANELS[3], by('spots')); run(1200); mock.move(...rowAt('spots')); run(400); }
  if (s === 'settings') { toggleDrawer(PANELS[5], by('menu')); run(1200); }
  if (s === 'death') { mock.open('death'); mock.hit('death.clear'); run(900); mock.move(...(mock.at('death.clear') ?? [0, 0])); run(300); }
}
Promise.all(Object.entries(ASSETS).map(([k, u]) => new Promise(r => { const i = new Image(); i.onload = () => { IMG[k] = i; r(); }; i.onerror = r; i.style.display = 'none'; document.body.appendChild(i); i.src = u; }))).then(() => {
  fontInit(); tinted('potion_tint', 'potion_overlay', 0xE5577F); BLUR.forEach((r, i) => blurred('bg' + (i + 1), 'bg', r));
  wire(); size(); if (!restore()) layout(false); else clampAll(); arrange(); applySelf(); bar(); cv.focus();
  const u = new URLSearchParams(location.search);
  if (SHOT) { opt('menu', 'motion').v = u.get('motion') === 'less' ? 1 : 0; applySelf(); shot(SHOT, u); return; }
  let last = performance.now();
  const loop = t => { dt = Math.min(.05, (t - last) / 1000); last = t; now += dt; step(); requestAnimationFrame(loop); };
  requestAnimationFrame(loop);
});
})();