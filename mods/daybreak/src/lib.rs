//! Daybreak: a survival client mod for Sunrise. This file connects the game's hooks to the menu.
mod app;
mod borders;
mod chat;
mod clock;
mod dark;
mod doc;
mod features;
mod fx;
mod game;
mod hud;
mod motion;
mod pack;
mod paint;
mod search;
mod sky;
mod sound;
mod spots;

use app::{Act, App, Snd};
use dark::Marks;
use doc::Doc;
use features::{BORDERS, BRIGHT, BRIGHT_KEY, EFFECTS, FIRE, KEYS, LIGHT, LIGHT_KEY, MARK_KEY, MENU_KEY, PICKS, SETTINGS, SUPPLIES, ZOOM, ZOOM_KEY};
use game::{Reader, Screen, Want};
use mod_api::prelude::AudioClientHost;
use mod_api::*;
use motion::Motion;
use paint::{AWAY, INKS, Painter, Pointer};
use spots::Book;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::{fs, path::PathBuf, time::Instant};

/// How strong fullbright is, as the bits of an `f32`: 0 off, 1 full. The game reads it while it draws.
static GLOW: AtomicU32 = AtomicU32::new(0);
/// The lightmap brightness the game would use without us, the value we wrote last, and whether we raised it.
static BRIGHTNESS: Mutex<[f32; 3]> = Mutex::new([0.5, 0.5, 0.]);

/// Called from inside the game (`src/mixins/fullbright.rs`) on the renderer's own brightness (the player's Brightness
/// option, 0 to 1) and returns the one to draw with. Fullbright raises it along the same lightmap curve the option
/// uses: on a light level 0 cell (the overworld's ambient light is about 0.039) the curve gives this much light.
pub fn lightmap_brightness(gamma: f32) -> f32 {
    let glow = f32::from_bits(GLOW.load(Ordering::Relaxed)).clamp(0., 1.);
    let mut state = BRIGHTNESS.lock().unwrap_or_else(|e| e.into_inner());
    let [base, written, lifted] = *state;
    // The game wrote it since our last draw (an option changed or the renderer was rebuilt): that is the new base.
    let base = if lifted > 0. && (gamma - written).abs() <= 1e-4 { base } else { gamma };
    if glow < 0.004 {
        *state = [base, base, 0.];
        return base;
    }
    let out = raised_brightness(base, glow);
    *state = [base, out, 1.];
    out
}
/// `base` brightness (the player's Brightness option) raised so a cell at the ambient floor reaches `glow`.
fn raised_brightness(base: f32, glow: f32) -> f32 {
    if glow < 0.004 {
        return base;
    }
    // Lightmap: out = c * (1 - b + b * notGamma(max) / max) = c + b * (notGamma(c) - c) for a cell of colour c,
    // b the brightness, notGamma(m) = 1 - (1 - m)^4. Pick b so a cell at the ambient floor (the overworld's
    // visual/ambient_light_color, #0a0a0a, 0.0392) reaches `glow`.
    const M: f32 = 0.0392;
    let curved = 1. - (1. - M).powi(4);
    base + ((glow - M) / (curved - M)).clamp(0., 20.)
}

/// The player's own controls, resolved once at client setup.
struct Bindings {
    keys: [Option<ModKeyMappingRef>; KEYS.len()],
}
impl Default for Bindings {
    fn default() -> Self {
        Self { keys: [None; KEYS.len()] }
    }
}
thread_local! {
    static BINDINGS: RefCell<Bindings> = RefCell::new(Bindings::default());
}
/// Resolves this mod's keys and the vanilla controls once, at client setup.
fn bind_keys(host: &dyn ClientSetupContext) {
    BINDINGS.with(|b| {
        let mut b = b.borrow_mut();
        for (slot, key) in b.keys.iter_mut().zip(KEYS.iter()) {
            *slot = host.mod_key_mapping(ID, key.id).ok();
        }
    });
    game::bind_vanilla(host);
}
/// The current binding name of key `i` and whether it differs from the default.
fn key_binding(host: &dyn ClientHost, i: usize) -> (String, bool) {
    let key = &KEYS[i];
    let resolve = || BINDINGS.with(|b| b.borrow().keys[i]);
    let mut mapping = resolve();
    if mapping.is_none() {
        mapping = host.mod_key_mapping(ID, key.id).ok();
        BINDINGS.with(|b| b.borrow_mut().keys[i] = mapping);
    }
    let read = |m: ModKeyMappingRef| match m.binding(host) {
        Ok((name, mods)) => Some((name.to_owned(), name != key.default || mods.bits != 0)),
        Err(_) => None,
    };
    if let Some((name, changed)) = mapping.and_then(read) {
        return (name, changed);
    }
    let fresh = host.mod_key_mapping(ID, key.id).ok();
    BINDINGS.with(|b| b.borrow_mut().keys[i] = fresh);
    fresh.and_then(read).unwrap_or_else(|| (key.default.to_owned(), false))
}
/// Whether this mod's key `i` is held.
fn key_down(host: &dyn ClientHost, i: usize) -> bool {
    let mut mapping = BINDINGS.with(|b| b.borrow().keys[i]);
    if mapping.is_none() {
        mapping = host.mod_key_mapping(ID, KEYS[i].id).ok();
        BINDINGS.with(|b| b.borrow_mut().keys[i] = mapping);
    }
    let Some(mapping) = mapping else { return false };
    match mapping.is_down(host) {
        Ok(v) => v,
        Err(_) => {
            let fresh = host.mod_key_mapping(ID, KEYS[i].id).ok();
            BINDINGS.with(|b| b.borrow_mut().keys[i] = fresh);
            fresh.is_some_and(|m| m.is_down(host).unwrap_or(false))
        }
    }
}
/// Takes one pending click of this mod's key `i`.
fn key_click(host: &mut dyn ClientHost, i: usize) -> bool {
    let mut mapping = BINDINGS.with(|b| b.borrow().keys[i]);
    if mapping.is_none() {
        mapping = host.mod_key_mapping(ID, KEYS[i].id).ok();
        BINDINGS.with(|b| b.borrow_mut().keys[i] = mapping);
    }
    let Some(mapping) = mapping else { return false };
    match mapping.consume_click(host) {
        Ok(v) => v,
        Err(_) => {
            let fresh = host.mod_key_mapping(ID, KEYS[i].id).ok();
            BINDINGS.with(|b| b.borrow_mut().keys[i] = fresh);
            fresh.is_some_and(|m| m.consume_click(host).unwrap_or(false))
        }
    }
}
/// Binds this mod's key `i` to `key`, keeping the game's Controls file in step.
fn key_bind(host: &mut dyn ClientHost, i: usize, key: &str) -> Result<(), ModKeyRefusal> {
    let mapping = BINDINGS.with(|b| b.borrow().keys[i]).or_else(|| host.mod_key_mapping(ID, KEYS[i].id).ok());
    let Some(mapping) = mapping else { return Err(ModKeyRefusal::NotRegistered) };
    BINDINGS.with(|b| b.borrow_mut().keys[i] = Some(mapping));
    mapping.set_binding(host, key, ClientModifiers::default())
}
/// Restores this mod's key `i` to its default.
fn key_reset(host: &mut dyn ClientHost, i: usize) {
    let mapping = BINDINGS.with(|b| b.borrow().keys[i]).or_else(|| host.mod_key_mapping(ID, KEYS[i].id).ok());
    if let Some(mapping) = mapping {
        BINDINGS.with(|b| b.borrow_mut().keys[i] = Some(mapping));
        let _ = mapping.reset_binding(host);
    }
}

const ID: &str = "daybreak";
const HUD: &str = "daybreak:hud";

/// One line to the menu's sound stream: what to play, how it is pitched and how loud.
enum AudioCmd {
    Play(sound::Cue, f32, f32),
}
static AUDIO: Mutex<Option<Sender<AudioCmd>>> = Mutex::new(None);
/// The open stream. It must stay alive while sounds play: dropping it stops the stream.
static STREAM: Mutex<Option<AudioStreamRef>> = Mutex::new(None);
static AUDIO_WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The stream's own side: the game's mixer calls `read` for the frames it needs. Queued cues start here, and the
/// buffer is filled with whatever is sounding (silence included) so the stream never takes silence for an end.
struct SoundStream {
    rx: Receiver<AudioCmd>,
    mixer: sound::Mixer,
    out: Vec<i16>,
}
impl AudioStream for SoundStream {
    fn read(&mut self, pcm: &mut [i16]) -> usize {
        loop {
            match self.rx.try_recv() {
                Ok(AudioCmd::Play(cue, pitch, level)) => self.mixer.play(cue, pitch, level),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return 0,
            }
        }
        let frames = pcm.len() / 2;
        self.out.resize(frames * 2, 0);
        self.mixer.render(frames, &mut self.out);
        pcm[..frames * 2].copy_from_slice(&self.out);
        frames
    }
}
/// Opens the menu's sound stream. Where the game will not open one (no sound output, say), the floating menu falls
/// back to the game's own sounds.
fn start_stream<H: AudioClientHost + ?Sized>(host: &H) -> bool {
    let spec = StreamSpec::new(SoundSource::Ui, 2, sound::RATE);
    let (tx, rx) = mpsc::channel::<AudioCmd>();
    let source = SoundStream { rx, mixer: sound::Mixer::new(), out: Vec::new() };
    match host.open_audio_stream(&spec, Box::new(source)) {
        Ok(stream) => {
            *AUDIO.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
            *STREAM.lock().unwrap_or_else(|e| e.into_inner()) = Some(stream);
            true
        }
        Err(e) => {
            if !AUDIO_WARNED.swap(true, Ordering::Relaxed) {
                eprintln!("[daybreak] no sound stream ({e:?}); using the game's sounds for the menu");
            }
            false
        }
    }
}
/// Opens the menu's sound stream at client setup.
fn open_audio(host: &dyn ClientSetupContext) {
    start_stream(host);
}
/// Opens the stream again when the game has stopped it (leaving a level, changing dimension, reloading sound).
fn ensure_audio(host: &dyn ClientHost) {
    let playing = STREAM.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.state() == AudioStreamState::Playing);
    if !playing {
        start_stream(host);
    }
}
/// The game's own sound to stand in for a synth cue, when no stream could be opened.
fn fallback_sound(c: sound::Cue) -> Option<Snd> {
    use sound::Cue::*;
    Some(match c {
        Hover | Type => return None,
        Click | Drawer | Shut => Snd::Click,
        On => Snd::On,
        Off | Close | Deny => Snd::Off,
        Pick | Snap => Snd::Snap,
        Drop => Snd::Drop,
        Tick => Snd::Tick,
        Undo => Snd::Off,
        Open => Snd::Open,
    })
}

struct Day {
    app: App,
    motion: Motion,
    mouse: Pointer,
    reader: Reader,
    marks: Marks,
    last: Option<Instant>,
    file: PathBuf,
    /// This world's waypoints; `None` until we know which world it is.
    book: Option<PathBuf>,
    /// The world `book` belongs to.
    world: String,
    /// The key that opens the menu.
    key: String,
    /// Our screen was open last frame.
    open: bool,
    /// What the clipboard held when the mouse was pressed over our screen.
    clip: Option<String>,
    /// Frames since the world became playable; the first-run card waits for the view to settle.
    settled: u32,
    /// The frame's fraction of a tick, for the attack and item use bars.
    partial: f32,
}
thread_local! {
    // The client's hooks all run on its render thread.
    static DAY: RefCell<Option<Day>> = const { RefCell::new(None) };
    /// Read by the game while we may be drawing, so it stays out of `DAY`.
    static BLUR: Cell<f32> = const { Cell::new(0.) };
    /// How far down the boss bars of this frame reach; the game draws them before our layer.
    static BARS: Cell<f32> = const { Cell::new(0.) };
}
fn with<R>(f: impl FnOnce(&mut Day) -> R) -> Option<R> {
    DAY.with_borrow_mut(|d| d.as_mut().map(f))
}
fn ours(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(ID)
}

impl Day {
    fn new(host: &dyn ClientHost) -> Self {
        let file = host.instance_dir().join("config").join("daybreak.txt");
        let saved = fs::read_to_string(&file).ok();
        let doc = saved.as_deref().map(Doc::read).unwrap_or_default();
        let mut day = Self {
            app: App::new(doc, saved.is_none()), motion: Motion::default(), mouse: Pointer::default(), reader: Reader::default(), marks: Marks::default(),
            last: None, file, book: None, world: String::new(), key: String::new(), open: false, clip: None, settled: 0, partial: 0.,
        };
        day.read_keys(host);
        day
    }
    fn read_keys(&mut self, host: &dyn ClientHost) {
        for (i, cap) in self.app.keys.iter_mut().enumerate() {
            let (now, changed) = key_binding(host, i);
            (cap.label, cap.changed) = (game::key_name(host, &now), changed);
            if i == MENU_KEY {
                self.key = now;
            }
        }
    }
    /// Opens this world's waypoints, as soon as the game says it is another world than before. Asking every time
    /// means the marks of one world can never end up in the file of the next.
    fn find_book(&mut self, host: &dyn ClientHost) {
        let Some(world) = game::world_id(host).filter(|w| *w != self.world) else { return };
        if self.book.is_some() {
            self.save();
        }
        let file = spots::file(&host.instance_dir().join("sunrise-mod-data").join(ID), &world);
        self.app.enter(Book::read(&spots::read_any(&file), INKS.len()));
        (self.book, self.world) = (Some(file), world);
    }
    fn save(&self) {
        if let Err(e) = self.app.doc.save(&self.file) {
            eprintln!("[daybreak] could not save {}: {e}", self.file.display());
        }
        let Some(file) = &self.book else { return };
        // A world without waypoints leaves no file behind.
        if self.app.book == Book::default() && !file.exists() {
            return;
        }
        if let Err(e) = spots::write_whole(file, &self.app.book.write()) {
            eprintln!("[daybreak] could not save {}: {e}", file.display());
        }
    }
    fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        if !self.reader.frame(host, self.partial) {
            return;
        }
        self.reader.world.bars = BARS.take();
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0., |l| (now - l).as_secs_f32());
        self.motion.begin(dt);
        self.mouse.begin(mouse);
        let size = draw.size();
        let px = host.gui_scale().unwrap_or(2).max(1) as f32;
        self.app.clip = self.clip.clone();
        let mut screen = Screen { host, draw, stacks: &self.reader.stacks, items: &self.reader.items };
        self.app.frame(&mut Painter::new(&mut screen, &mut self.motion, &mut self.mouse, px, size), &self.reader.world);
        self.mouse.end();
        let mut sounds = std::mem::take(&mut self.app.sounds);
        sounds.dedup();
        for s in sounds.into_iter().filter(|_| !self.app.muted()) {
            game::play(host, s);
        }
        let cues = std::mem::take(&mut self.app.cues);
        if !cues.is_empty() && !self.app.muted() {
            ensure_audio(host);
            let level = if self.app.doc.get(SETTINGS, "vol") == 1 { 1. } else { 0.55 };
            let unsent = {
                let mut guard = AUDIO.lock().unwrap_or_else(|e| e.into_inner());
                match guard.take() {
                    Some(tx) => {
                        let mut failed = Vec::new();
                        for (cue, pitch) in cues {
                            if tx.send(AudioCmd::Play(cue, pitch, level)).is_err() {
                                failed.push((cue, pitch));
                            }
                        }
                        if failed.is_empty() {
                            *guard = Some(tx);
                        }
                        failed
                    }
                    None => cues,
                }
            };
            for (cue, _) in unsent {
                if let Some(s) = fallback_sound(cue) {
                    game::play(host, s);
                }
            }
        }
    }
}

/// Draws burning flames lower than the game's own, or not at all, when the game asks for a fire overlay.
struct LowFire;
static LOW_FIRE: LowFire = LowFire;
impl BlockScreenEffectRenderer for LowFire {
    fn submit(&self, _: &dyn ClientHost, render: BlockScreenEffectRender<'_>) -> bool {
        if with(|d| d.app.doc.get(FIRE, "how") == 0) == Some(true) {
            game::low_fire(render.draw);
        }
        // Either way the game's own quads stay out.
        true
    }
}

#[derive(Default)]
struct Daybreak;

#[mod_api::sunrise_mod]
impl Hooks for Daybreak {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for key in &KEYS {
            r.register_key_mapping(KeyRegistration::new(key.id, key.default).label(key.label));
        }
    }
    fn register_gui_layers(&self, _: &RegistrationContext, e: &mut RegisterGuiLayersEvent<'_>) {
        // While our screen is open it draws these itself, sharp, over the blur.
        let _ = e.layers.register(
            HUD.to_owned(),
            GuiLayerPlacement::AboveAll,
            Box::new(|host, draw| {
                if !ours(host) && (!host.debug_overlay_visible() || with(|d| d.app.busy()) == Some(true)) {
                    with(|d| d.draw(host, draw, AWAY));
                }
            }),
        );
    }
    fn client_setup(&self, context: &mut dyn ClientSetupContext, _: &mut ClientSetupEvent) {
        open_audio(context);
        bind_keys(context);
    }
    fn client_stopping(&self, _: &mut dyn ClientHost, _: &mut ClientStoppingEvent) {
        with(|d| if !d.app.welcome { d.save() });
        // Dropping the sender ends the stream's source, and dropping the handle stops the stream.
        let _ = AUDIO.lock().unwrap_or_else(|e| e.into_inner()).take();
        let _ = STREAM.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
    fn client_player_logging_in(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        with(|d| {
            d.settled = 0;
            d.reader.forget();
            d.marks.clear();
        });
    }
    fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
        with(|d| {
            if !d.app.welcome {
                d.save();
            }
            (d.book, d.world) = (None, String::new());
        });
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        with(|d| {
            // The menu shows these with the player's own things before they are switched on.
            let (arranging, on) = (d.app.busy(), &d.app.doc.on);
            let want = Want { effects: on[EFFECTS], supplies: on[SUPPLIES] || arranging, picks: on[PICKS] };
            let dimension = d.reader.world.dimension.clone();
            d.reader.tick(host, want);
            if d.reader.world.dimension != dimension {
                d.marks.clear();
            }
            for (item, name, count) in std::mem::take(&mut d.reader.gained) {
                d.app.picked(item, name, count);
            }
            if d.app.showing(LIGHT) {
                let radius = i32::from(d.app.doc.get(LIGHT, "far"));
                d.reader.scan(host, &mut d.marks, radius);
            }
            d.find_book(host);
            if d.book.is_some() {
                d.app.tick(&d.reader.world);
            }
        });
    }

    /// Opening, closing and binding need the game itself, so they wait for this moment and never happen while `DAY` is borrowed.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, e: &mut RenderFramePreEvent) {
        let pressed = key_click(&mut *host, MENU_KEY);
        let mark = key_click(&mut *host, MARK_KEY);
        let zoom = key_down(&*host, ZOOM_KEY);
        let switches = [(BRIGHT, BRIGHT_KEY), (LIGHT, LIGHT_KEY)].map(|(i, k)| (i, key_click(&mut *host, k)));
        let playing = host.playing() && host.local_player().is_some();
        let open = ours(host);
        // The game's folder cannot be read before there is a world.
        if host.local_player().is_some() && DAY.with_borrow(Option::is_none) {
            let day = Day::new(host);
            DAY.set(Some(day));
        }
        let Some((want, acts)) = with(|d| {
            let dt = e.elapsed.as_secs_f32();
            d.partial = e.world_partial_tick;
            d.app.look(dt, zoom && playing);
            for (i, _) in switches.into_iter().filter(|s| s.1 && playing) {
                d.app.press(i);
            }
            GLOW.store(d.app.glow(dt).to_bits(), Ordering::Relaxed);
            d.marks.step(dt, d.reader.world.pos, d.app.showing(LIGHT), d.app.reduced());
            if mark && playing {
                d.find_book(host);
                if d.book.is_some() {
                    d.app.mark(&d.reader.world);
                }
            }
            if d.open && !open {
                d.mouse.drop_all();
                d.app.closed();
            }
            if !open {
                d.clip = None;
            }
            d.open = open;
            d.settled = if playing { d.settled.saturating_add(1) } else { 0 };
            let first = d.app.welcome && d.settled > 90;
            (playing && !open && (pressed || first), std::mem::take(&mut d.app.acts))
        }) else {
            return;
        };
        for act in acts {
            match act {
                Act::Close => host.mod_screen_close(ID),
                Act::Save => {
                    with(|d| d.save());
                }
                Act::Bind(k, key) => {
                    if let Err(e) = key_bind(&mut *host, k, &key) {
                        eprintln!("[daybreak] could not bind {key}: {e:?}");
                    }
                    with(|d| d.read_keys(&*host));
                }
                Act::ResetKey(k) => {
                    key_reset(&mut *host, k);
                    with(|d| d.read_keys(&*host));
                }
            }
        }
        if want && host.mod_screen_open(ID) {
            with(|d| {
                d.read_keys(&*host);
                d.mouse.drop_all();
                d.open = true;
                d.app.opened();
            });
        }
    }

    fn compute_fov(&self, _: &dyn ClientHost, e: &mut ComputeFovEvent) {
        with(|d| e.degrees = d.app.fov(e.degrees));
    }
    fn calculate_player_turn(&self, _: &dyn ClientHost, e: &mut CalculatePlayerTurnEvent) {
        with(|d| e.mouse_sensitivity = d.app.sensitivity(e.mouse_sensitivity));
    }
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, e: &mut MouseScrollingEvent) -> Flow {
        let held = key_down(&*host, ZOOM_KEY) && e.scroll[1] != 0.;
        if held && with(|d| d.app.doc.on[ZOOM].then(|| d.app.zoom_by(e.scroll[1] > 0.))).flatten().is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn submit_custom_geometry(&self, _: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
        let Some((quads, lines)) = with(|d| {
            let night = d.app.doc.is(LIGHT, "night");
            let quad = |p: dark::Patch| WorldQuad::new(p.corners, ((p.alpha * 255.) as u32) << 24 | p.color, WorldDepth::Tested);
            let quads: Vec<WorldQuad> = if d.marks.is_empty() {
                Vec::new()
            } else {
                d.marks.patches(e.view.camera_position(), night).into_iter().map(quad).collect()
            };
            let lines = if d.app.doc.on[BORDERS] {
                borders::lines(d.reader.world.pos, i32::from(d.app.doc.get(BORDERS, "far")))
            } else {
                Vec::new()
            };
            (quads, lines)
        }) else {
            return;
        };
        if !quads.is_empty() {
            let _ = e.draw.quads(&quads);
        }
        if !lines.is_empty() {
            let _ = e.draw.lines(&lines);
        }
    }
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, e: &mut MouseButtonPreEvent) -> Flow {
        if e.pressed && host.playing() {
            let now = host.millis();
            if e.button == 0 {
                with(|d| {
                    d.reader.swing();
                    d.reader.click(e.button, now);
                });
            } else if e.button == 1 {
                with(|d| d.reader.click(e.button, now));
            }
        }
        Flow::Continue
    }
    fn render_fog(&self, host: &dyn ClientHost, e: &mut RenderFogEvent<'_>) {
        with(|d| fx::fog(host, &d.app.doc, e));
    }
    fn compute_fov_modifier(&self, _host: &dyn ClientHost, e: &mut ComputeFovModifierEvent) {
        with(|d| fx::fov(&d.app.doc, e));
    }
    fn render_hand(&self, _host: &dyn ClientHost, _e: &mut RenderHandEvent<'_, '_>) -> Flow {
        if with(|d| fx::hide_hand(&d.app.doc)) == Some(true) { Flow::Cancel } else { Flow::Continue }
    }
    fn block_highlight(&self, _host: &dyn ClientHost, _e: &mut BlockHighlightEvent) -> Flow {
        if with(|d| fx::hide_outline(&d.app.doc)) == Some(true) { Flow::Cancel } else { Flow::Continue }
    }
    fn client_chat_received(&self, host: &mut dyn ClientHost, e: &mut ClientChatReceivedEvent<'_>) -> Flow {
        if !e.overlay {
            let now = host.clock().map(|c| c.day_time);
            with(|d| chat::stamp(&d.app.doc, now.unwrap_or(d.reader.world.time), e.message));
        }
        Flow::Continue
    }
    fn extract_block_screen_effect(&self, _: &dyn ClientHost, e: &mut ExtractBlockScreenEffectEvent) -> Flow {
        if e.effect == BlockScreenEffect::Fire && with(|d| d.app.doc.on[FIRE]) == Some(true) {
            e.set_custom_renderer(&LOW_FIRE);
        }
        Flow::Continue
    }
    fn customize_boss_event_progress(&self, _: &dyn ClientHost, e: &mut CustomizeBossEventProgressEvent<'_>) -> Flow {
        BARS.set(BARS.get().max(e.y as f32 + 7.));
        Flow::Continue
    }

    fn gui_layer_pre(&self, _: &dyn ClientHost, e: &mut GuiLayerPreEvent<'_>) -> Flow {
        // Our list of effects replaces the game's icons.
        if e.layer == "minecraft:effects" && with(|d| d.app.doc.on[EFFECTS] && !d.app.welcome) == Some(true) { Flow::Cancel } else { Flow::Continue }
    }
    fn menu_background(&self, host: &dyn ClientHost, e: &mut MenuBackgroundEvent<'_>) {
        if ours(host) {
            *e.radius = Some(BLUR.get()).filter(|r| *r > 0.1);
        }
    }
    fn screen_render_post(&self, host: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
        if !ours(host) {
            return;
        }
        if BLUR.get() > 0.1 {
            host.apply_screen_blur();
        }
        let mouse = e.screen.mouse;
        let blur = with(|d| {
            d.draw(host, e.draw, mouse);
            d.app.blur()
        });
        BLUR.set(blur.unwrap_or(0.));
    }

    fn screen_mouse_button_pressed_pre(&self, host: &mut dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        with(|d| match e.button {
            0 => {
                // Read now: the clipboard is only there while a key or mouse event is handled.
                d.clip = host.clipboard_text();
                d.mouse.press(e.screen.mouse);
            }
            // While a key is asked for, the other mouse buttons count as keys. Otherwise the right button
            // opens and closes a module's options in the floating menu.
            1 if d.app.binding.is_some() => d.app.bind("key.mouse.right"),
            1 => d.app.right_click(),
            2 => d.app.bind("key.mouse.middle"),
            n => d.app.bind(&format!("key.mouse.{}", n + 1)),
        });
        Flow::Cancel
    }
    fn screen_mouse_button_released_pre(&self, host: &mut dyn ClientHost, e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        if e.button == 0 {
            with(|d| d.mouse.release(e.screen.mouse));
        }
        Flow::Cancel
    }
    fn screen_mouse_scrolled_pre(&self, host: &mut dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        with(|d| d.mouse.turn(e.scroll[1] as f32));
        Flow::Cancel
    }
    fn screen_key_pressed_pre(&self, host: &mut dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        // Control, or Command on a Mac.
        let ctrl = e.modifiers & (2 | 8) != 0;
        let took = with(|d| {
            if ctrl && e.key == "key.keyboard.v" && !e.repeat && let Some(clip) = host.clipboard_text() && d.app.paste(Some(&clip)) {
                return true;
            }
            let key = d.key.clone();
            d.app.key(e.key, ctrl, e.repeat, &key)
        });
        if took == Some(true) { Flow::Cancel } else { Flow::Continue }
    }
    fn screen_char_typed_pre(&self, host: &mut dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        if e.modifiers & (2 | 4 | 8) == 0 {
            with(|d| d.app.typed(e.c));
        }
        Flow::Cancel
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// What the game's lightmap does to a cell of colour `c` at brightness `b` (`native_lightmap`'s curve).
    fn light(c: f32, b: f32) -> f32 {
        let curved = 1. - (1. - c).powi(4);
        (c + b * (curved - c)).clamp(0., 1.)
    }
    #[test]
    fn fullbright_lifts_the_darkest_cell_to_its_strength() {
        let floor = 0.0392;
        assert_eq!(raised_brightness(0.5, 0.), 0.5);
        assert!((light(floor, raised_brightness(0., 1.)) - 1.).abs() < 0.002);
        assert!((light(floor, raised_brightness(0., 0.5)) - 0.5).abs() < 0.002);
        assert!((light(floor, raised_brightness(0., 0.2)) - 0.2).abs() < 0.002);
        assert!(raised_brightness(0., 1.) > raised_brightness(0., 0.5));
    }
    #[test]
    fn fullbright_leaves_lit_cells_at_least_as_bright() {
        for c in [0.0392, 0.1, 0.5, 1.0] {
            let b = raised_brightness(0.5, 1.);
            assert!(light(c, b) >= light(c, 0.5));
        }
    }
}
