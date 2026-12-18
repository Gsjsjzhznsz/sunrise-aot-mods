//! Daybreak: a survival client mod for Sunrise. This file connects the game's hooks to the menu.
mod app;
mod doc;
mod features;
mod game;
mod motion;
mod paint;
mod sky;

use app::{Act, App};
use doc::Doc;
use game::{Reader, Screen};
use mod_api::*;
use motion::Motion;
use paint::{AWAY, Painter, Pointer};
use std::cell::{Cell, RefCell};
use std::{fs, path::PathBuf, time::Instant};

const ID: &str = "daybreak";
const MENU: &str = "menu";
const HUD: &str = "daybreak:hud";
const DEFAULT_KEY: &str = "key.keyboard.right.shift";

struct Day {
    app: App,
    motion: Motion,
    mouse: Pointer,
    reader: Reader,
    last: Option<Instant>,
    file: PathBuf,
    key: String,
    /// Our screen was open last frame.
    open: bool,
    /// Frames since the world became playable; the first-run card waits for the view to settle.
    settled: u32,
}
thread_local! {
    // The client's hooks all run on its render thread.
    static DAY: RefCell<Option<Day>> = const { RefCell::new(None) };
    /// Read by the game while we may be drawing, so it stays out of `DAY`.
    static BLUR: Cell<f32> = const { Cell::new(0.) };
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
            app: App::new(doc, saved.is_none()), motion: Motion::default(), mouse: Pointer::default(), reader: Reader::default(),
            last: None, file, key: String::new(), open: false, settled: 0,
        };
        day.read_key(host);
        day
    }
    fn read_key(&mut self, host: &dyn ClientHost) {
        self.key = host.mod_key(ID, MENU).map_or_else(|| DEFAULT_KEY.to_owned(), |k| k.0);
        self.app.key_label = game::key_name(host, &self.key);
        self.app.key_changed = self.key != DEFAULT_KEY;
    }
    fn save(&self) {
        if let Err(e) = self.app.doc.save(&self.file) {
            eprintln!("[daybreak] could not save {}: {e}", self.file.display());
        }
    }
    fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        if !self.reader.frame(host) {
            return;
        }
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0., |l| (now - l).as_secs_f32());
        self.motion.begin(dt);
        self.mouse.begin(mouse);
        let size = draw.size();
        let px = host.gui_scale().unwrap_or(2).max(1) as f32;
        let mut screen = Screen { draw, stacks: &self.reader.stacks };
        self.app.frame(&mut Painter::new(&mut screen, &mut self.motion, &mut self.mouse, px, size), &self.reader.world);
        self.mouse.end();
        let mut sounds = std::mem::take(&mut self.app.sounds);
        sounds.dedup();
        for s in sounds.into_iter().filter(|_| !self.app.muted()) {
            game::play(host, s);
        }
    }
}

#[derive(Default)]
struct Daybreak;

#[mod_api::sunrise_mod]
impl Hooks for Daybreak {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(KeyRegistration::new(MENU, DEFAULT_KEY).label("daybreak.key.menu"));
    }
    fn register_gui_layers(&self, _: &RegistrationContext, e: &mut RegisterGuiLayersEvent<'_>) {
        e.layers.push(GuiLayer { id: HUD.into(), placement: GuiLayerPlacement::AboveAll });
    }
    fn client_stopping(&self, _: &mut dyn ClientHost, _: &mut ClientStoppingEvent) {
        with(|d| if !d.app.welcome { d.save() });
    }
    fn client_player_logging_in(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        with(|d| {
            d.settled = 0;
            d.reader.forget_names();
        });
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        with(|d| {
            let shown = d.app.doc.on[features::EFFECTS];
            d.reader.tick(host, shown);
        });
    }

    /// Opening, closing and binding need the game itself, so they wait for this moment and never happen while `DAY` is borrowed.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        let pressed = host.consume_click(ID, MENU);
        let playing = host.playing() && host.local_player().is_some();
        let open = ours(host);
        // The game's folder cannot be read before there is a world.
        if host.local_player().is_some() && DAY.with_borrow(Option::is_none) {
            let day = Day::new(host);
            DAY.set(Some(day));
        }
        let Some((want, acts)) = with(|d| {
            if d.open && !open {
                d.mouse.drop_all();
                d.app.closed();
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
                Act::Bind(key) => {
                    let done = host.set_mod_key(ID, MENU, &key, ClientModifiers::default());
                    if let Err(e) = done {
                        eprintln!("[daybreak] could not bind {key}: {e:?}");
                    }
                    with(|d| d.read_key(host));
                }
                Act::ResetKey => {
                    let _ = host.reset_mod_key(ID, MENU);
                    with(|d| d.read_key(host));
                }
            }
        }
        if want && host.mod_screen_open(ID) {
            with(|d| {
                d.read_key(host);
                d.mouse.drop_all();
                d.open = true;
                d.app.opened();
            });
        }
    }

    fn gui_layer_pre(&self, _: &dyn ClientHost, e: &mut GuiLayerPreEvent<'_>) -> Flow {
        // Our list of effects replaces the game's icons.
        if e.layer == "minecraft:effects" && with(|d| d.app.doc.on[features::EFFECTS] && !d.app.welcome) == Some(true) { Flow::Cancel } else { Flow::Continue }
    }
    fn gui_layer_draw(&self, host: &dyn ClientHost, e: &mut GuiLayerDrawEvent<'_>) {
        // While our screen is open it draws these itself, sharp, over the blur.
        if e.layer == HUD && !ours(host) && (!host.debug_overlay_visible() || with(|d| d.app.busy()) == Some(true)) {
            with(|d| d.draw(host, e.draw, AWAY));
        }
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

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        if e.button == 0 {
            with(|d| d.mouse.press(e.screen.mouse));
        }
        Flow::Cancel
    }
    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        if e.button == 0 {
            with(|d| d.mouse.release(e.screen.mouse));
        }
        Flow::Cancel
    }
    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        with(|d| d.mouse.turn(e.scroll[1] as f32));
        Flow::Cancel
    }
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        // Control, or Command on a Mac.
        let ctrl = e.modifiers & (2 | 8) != 0;
        let took = with(|d| {
            let key = d.key.clone();
            d.app.key(e.key, ctrl, e.repeat, &key)
        });
        if took == Some(true) { Flow::Cancel } else { Flow::Continue }
    }
    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        if e.modifiers & (2 | 4 | 8) == 0 {
            with(|d| d.app.typed(e.c));
        }
        Flow::Cancel
    }
}