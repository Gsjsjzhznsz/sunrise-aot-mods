//! The whistle (SPECS §3.19): a key (G, rebindable in Controls: `crate::keys`) that tells the player's friends (`crate::friend`) to
//! sit, to wander about where they are or to follow, after Ark's whistle.
//!
//! - **A tap** whistles at the friend the player looks at (within `RANGE` blocks, the nearest to their look): it goes
//!   on to the next of what its kind answers (sitting, wandering, following, and round again).
//! - **Held** (`HOLD` ticks), it opens a wheel (the library's own screen, drawn by `draw`): one order a slice, for the
//!   friend looked at ("One", only what its kind answers) or for every friend within `RANGE` ("All"). Letting go of
//!   the key, or a click, gives the order under the cursor; the middle, or Escape, gives none.
//! - The order goes to the server (the `creature:whistle` payload), which finds the friends (only the player's own,
//!   of a kind that answers: `answers`), tells them (`friend::set_mode`, and the mod's own `Whistle::told`) and says
//!   what they do now over the hotbar. Notes rise over each friend that heard.
//! - Each mod says what its kind answers (`answers`, from its `register`): a creature that can't follow leaves
//!   `Mode::Following` out, and the wheel doesn't offer it.
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    ClientHost, DrawContext, EntityRef, Host, PayloadCodec, PayloadId, PlayerRef, Registrar, ScreenRenderPostEvent,
    ServerHost, SoundSource, Text, ToServer,
};

use crate::friend::{self, Mode};
use crate::sync::Locked;

use crate::keys::{MOD_ID, WHISTLE as KEY};

/// How long the key is held before the wheel opens, in ticks.
const HOLD: u32 = 5;
/// How far a whistle is heard, in blocks: the friend looked at, and every friend for "All".
const RANGE: f64 = 32.0;
const SOUND: &str = "minecraft:block.note_block.flute";

/// What a kind of friend answers to, from its mod's `register` (`answers`).
pub struct Whistle {
    /// What it can be told, in the order a tap goes through them.
    pub modes: &'static [Mode],
    /// The mod's own, when it keeps the friend's mode in a state of its own too (the vulture's sitting): called before
    /// the friend is told.
    pub told: Option<fn(&mut dyn ServerHost, u32, Mode)>,
}

impl Whistle {
    /// Its neutral values, for a mod's literal to end with (`..Whistle::DEFAULT`): sitting, wandering, following.
    pub const DEFAULT: Whistle = Whistle {
        modes: &[Mode::Sitting, Mode::Wandering, Mode::Following],
        told: None,
    };
}

static KINDS: Mutex<BTreeMap<&'static str, &'static Whistle>> = Mutex::new(BTreeMap::new());

/// From a mod's `register`: friends of type `kind` answer the whistle as `whistle` says.
pub fn answers(kind: &'static str, whistle: &'static Whistle) {
    KINDS.locked().insert(kind, whistle);
}

fn whistle_of(kind: &str) -> Option<(&'static str, &'static Whistle)> {
    KINDS.locked().get_key_value(kind).map(|(k, w)| (*k, *w))
}

/// An order, from the client to the server: what to do (none: the next, a tap), for whom (all the player's friends
/// around, or the one looked at: the client's guess first).
#[derive(PayloadCodec)]
struct Order {
    all: bool,
    /// 0: the next of its modes; 1, 2, 3: sitting, wandering, following.
    mode: u8,
    /// The entity the client found under the look, -1 for none.
    target: i32,
}

static ORDERS: OnceLock<ToServer<Order>> = OnceLock::new();

fn mode_of(n: u8) -> Option<Mode> {
    match n {
        1 => Some(Mode::Sitting),
        2 => Some(Mode::Wandering),
        3 => Some(Mode::Following),
        _ => None,
    }
}

fn number(mode: Option<Mode>) -> u8 {
    match mode {
        None => 0,
        Some(Mode::Sitting) => 1,
        Some(Mode::Wandering) => 2,
        Some(Mode::Following) => 3,
    }
}

/// From the library's `register`: the order payload (the key is `crate::keys`').
pub fn declare(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let token = view.play_to_server_typed::<Order>(PayloadId("creature:whistle".into()), |order, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        heard(host, player, &order);
        Ok(())
    });
    let _ = ORDERS.set(token);
}

/// Of `candidates` (an id and its middle), the one a look from `eye` along `look` (a unit vector) points at most
/// nearly, ahead and within `RANGE`: off the look by less than a block and a bit more far away.
fn aimed(eye: [f64; 3], look: [f64; 3], candidates: impl Iterator<Item = (u32, [f64; 3])>) -> Option<u32> {
    candidates
        .filter_map(|(id, at)| {
            let to = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
            let along = to[0] * look[0] + to[1] * look[1] + to[2] * look[2];
            let off = [0, 1, 2].map(|k| to[k] - look[k] * along);
            let off = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
            (along > 0.0 && along <= RANGE && off <= 1.0 + along * 0.08).then_some((id, off / along))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// The middle of `entity`'s box (its feet and half a block up without one).
fn middle(host: &dyn Host, entity: EntityRef) -> Option<[f64; 3]> {
    match entity.bounding_box(host) {
        Some([low, high]) => Some([0, 1, 2].map(|k| (low[k] + high[k]) / 2.0)),
        None => entity.position(host).map(|p| [p[0], p[1] + 0.5, p[2]]),
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    crate::body::distance(a, b)
}

// The server.

/// A friend that heard: its id, its kind, what its kind answers, its middle.
type Heard = (u32, &'static str, &'static Whistle, [f64; 3]);

/// From the `creature:whistle` payload: `player` whistled `order`.
fn heard(host: &mut dyn ServerHost, player: PlayerRef, order: &Order) {
    let e = player.entity();
    let (Some(at), Some(level), Some(eye), Some(look)) = (
        e.position(&*host),
        e.level(&*host),
        e.eye_position(&*host),
        e.view_vector(&*host),
    ) else {
        return;
    };
    level.play_sound(host, SOUND, at, SoundSource::Players, 1.0, 1.6, None);
    let uuid = player.uuid();
    let from = at.map(|v| v - RANGE);
    let to = at.map(|v| v + RANGE);
    let friends: Vec<Heard> = level
        .entities_in(&*host, from, to)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| {
            let (kind, whistle) = whistle_of(&f.kind(&*host)?.id(&*host))?;
            friend::of(f.id()).filter(|friend| friend.is(uuid))?;
            Some((f.id(), kind, whistle, middle(&*host, f)?))
        })
        .filter(|f| distance(f.3, at) <= RANGE)
        .collect();
    let mode = mode_of(order.mode);
    let said = if order.all {
        let Some(mode) = mode else {
            return;
        };
        let told: Vec<&Heard> = friends.iter().filter(|f| f.2.modes.contains(&mode)).collect();
        for f in &told {
            tell(host, level, f, mode);
        }
        if told.is_empty() {
            Text::translate("creature.whistle.none", vec![])
        } else {
            let count = Text::literal(told.len().to_string());
            Text::translate(format!("creature.whistle.all.{}", name(mode)), vec![count])
        }
    } else {
        let hint = u32::try_from(order.target).ok();
        let looked = hint
            .filter(|h| friends.iter().any(|f| f.0 == *h))
            .or_else(|| aimed(eye, look, friends.iter().map(|f| (f.0, f.3))));
        let Some(f) = looked.and_then(|id| friends.iter().find(|f| f.0 == id)) else {
            let _ = player.action_bar(host, Text::translate("creature.whistle.no_one", vec![]));
            return;
        };
        let now = friend::of(f.0).map_or(Mode::Following, |fr| fr.mode());
        let mode = mode.unwrap_or_else(|| next(f.2.modes, now));
        let who = Text::translate(format!("entity.{}", f.1.replace(':', ".")), vec![]);
        if f.2.modes.contains(&mode) {
            tell(host, level, f, mode);
            Text::translate(format!("creature.whistle.{}", name(mode)), vec![who])
        } else {
            Text::translate("creature.whistle.cannot", vec![who])
        }
    };
    let _ = player.action_bar(host, said);
}

/// What comes after `now` in `modes` (the first when `now` isn't one of them).
fn next(modes: &[Mode], now: Mode) -> Mode {
    let i = modes.iter().position(|m| *m == now).map_or(0, |i| i + 1);
    modes.get(i % modes.len().max(1)).copied().unwrap_or(now)
}

fn name(mode: Mode) -> &'static str {
    match mode {
        Mode::Sitting => "sitting",
        Mode::Wandering => "wandering",
        Mode::Following => "following",
    }
}

fn tell(host: &mut dyn ServerHost, level: mod_api::LevelRef, f: &Heard, mode: Mode) {
    if let Some(told) = f.2.told {
        told(host, f.0, mode);
    }
    friend::set_mode(f.0, mode);
    crate::particles::puff(host, level, "minecraft:note", [f.3[0], f.3[1] + 1.0, f.3[2]], 0.2, 1);
}

// The client.

/// The key held, with no screen open: for how long, and the friend looked at when it went down (`spent` once the
/// wheel was shown: nothing more until it is let go).
#[derive(Clone, Copy, Debug)]
struct Held {
    ticks: u32,
    target: Option<(u32, &'static str)>,
    spent: bool,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// One slice of the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Choice {
    mode: Mode,
    all: bool,
}

/// The slices, clockwise from the top: the one looked at on the right, all of them on the left, following at the
/// top and sitting at the bottom. Each is a sixth of the wheel, in its place even when another isn't offered.
const SLICES: [Choice; 6] = [
    Choice {
        mode: Mode::Following,
        all: false,
    },
    Choice {
        mode: Mode::Wandering,
        all: false,
    },
    Choice {
        mode: Mode::Sitting,
        all: false,
    },
    Choice {
        mode: Mode::Sitting,
        all: true,
    },
    Choice {
        mode: Mode::Wandering,
        all: true,
    },
    Choice {
        mode: Mode::Following,
        all: true,
    },
];

/// The wheel open: the friend it is about, the slices offered (by index in `SLICES`), the one clicked, and its middle
/// on the screen (GUI pixels, from the last frame drawn).
#[derive(Clone, Debug)]
struct Wheel {
    target: Option<(u32, &'static str)>,
    offered: Vec<usize>,
    clicked: Option<usize>,
    centre: Option<[f32; 2]>,
}

static WHEEL: Mutex<Option<Wheel>> = Mutex::new(None);

/// Whether the library's screen open is the wheel (not the book).
pub fn wheel_open() -> bool {
    WHEEL.locked().is_some()
}

/// The creature of a kind that answers the whistle that the camera looks at, if any (whose friend it is, only the
/// server knows).
fn looked_at(host: &dyn ClientHost) -> Option<(u32, &'static str)> {
    let camera = host.camera_entity()?;
    let (eye, look, level) = (
        camera.eye_position(host)?,
        camera.view_vector(host)?,
        camera.level(host)?,
    );
    let mut kinds: BTreeMap<u32, &'static str> = BTreeMap::new();
    let candidates: Vec<(u32, [f64; 3])> = level
        .entities_in(host, eye.map(|v| v - RANGE), eye.map(|v| v + RANGE))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| {
            let (kind, _) = whistle_of(&e.kind(host)?.id(host))?;
            kinds.insert(e.id(), kind);
            Some((e.id(), middle(host, e)?))
        })
        .collect();
    let id = aimed(eye, look, candidates.into_iter())?;
    Some((id, kinds.get(&id).copied()?))
}

fn send(host: &mut dyn ClientHost, all: bool, mode: Option<Mode>, target: Option<u32>) {
    if let Some(token) = ORDERS.get() {
        let order = Order {
            all,
            mode: number(mode),
            target: target.and_then(|t| i32::try_from(t).ok()).unwrap_or(-1),
        };
        let _ = token.send(host, &order);
    }
}

/// Whether the key the whistle is bound to is down, a screen open or not (`is_down` says no while one is).
fn key_down(host: &dyn ClientHost) -> bool {
    host.mod_key(MOD_ID, KEY).is_some_and(|(key, _)| host.is_key_down(&key))
}

/// From the library's `client_tick_post`: a tap whistles at the friend looked at, a key held opens the wheel, let go
/// (or a click) gives its order.
pub fn client_tick(host: &mut dyn ClientHost) {
    let wheel = WHEEL.locked().clone();
    if let Some(wheel) = wheel {
        if host.mod_screen() != Some(MOD_ID) {
            *WHEEL.locked() = None;
            return;
        }
        let released = !key_down(&*host);
        if wheel.clicked.is_none() && !released {
            return;
        }
        let picked = wheel.clicked.or_else(|| hovered(&*host, &wheel));
        *WHEEL.locked() = None;
        host.mod_screen_close(MOD_ID);
        mark_spent();
        if let Some(c) = picked.map(|i| SLICES[i]) {
            send(host, c.all, Some(c.mode), wheel.target.map(|t| t.0));
        }
        return;
    }
    // Its clicks aren't used (a held key's are many): taken, so none waits.
    while host.consume_click(MOD_ID, KEY) {}
    let down = host.mod_screen().is_none() && host.is_down(MOD_ID, KEY);
    let held = *HELD.locked();
    match (held, down) {
        (None, false) => {}
        (None, true) => {
            let target = looked_at(&*host);
            *HELD.locked() = Some(Held {
                ticks: 1,
                target,
                spent: false,
            });
        }
        (Some(h), true) if h.spent => {}
        (Some(h), true) if h.ticks + 1 >= HOLD => {
            mark_spent();
            open(host, h.target);
        }
        (Some(h), true) => {
            *HELD.locked() = Some(Held {
                ticks: h.ticks + 1,
                ..h
            });
        }
        (Some(h), false) => {
            *HELD.locked() = None;
            if !h.spent {
                send(host, false, None, h.target.map(|t| t.0));
            }
        }
    }
}

/// The key held is spent: until it is let go, nothing more.
fn mark_spent() {
    *HELD.locked() = Some(Held {
        ticks: HOLD,
        target: None,
        spent: true,
    });
}

/// Opens the wheel, about `target` (the friend looked at, if any).
fn open(host: &mut dyn ClientHost, target: Option<(u32, &'static str)>) {
    let one: &[Mode] = target
        .and_then(|(_, kind)| whistle_of(kind))
        .map_or(&[], |(_, w)| w.modes);
    let offered = (0..SLICES.len())
        .filter(|&i| SLICES[i].all || one.contains(&SLICES[i].mode))
        .collect();
    *WHEEL.locked() = Some(Wheel {
        target,
        offered,
        clicked: None,
        centre: None,
    });
    if !host.mod_screen_open(MOD_ID) {
        *WHEEL.locked() = None;
    }
}

/// From the library's `screen_closing`: the wheel closed by Escape gives no order.
pub fn closing(host: &dyn ClientHost) {
    if host.mod_screen() == Some(MOD_ID) {
        *WHEEL.locked() = None;
    }
}

/// From the library's `screen_mouse_button_pressed_pre`: a click on the wheel gives the slice under the cursor (the
/// next tick sends it). Whether it took the click.
pub fn clicked(host: &dyn ClientHost, button: i32) -> bool {
    let Some(wheel) = WHEEL.locked().clone() else {
        return false;
    };
    if host.mod_screen() != Some(MOD_ID) || button != 0 {
        return true;
    }
    let picked = hovered(host, &wheel);
    if let Some(w) = WHEEL.locked().as_mut() {
        w.clicked = picked;
    }
    true
}

/// The wheel's size, in GUI pixels: its outer radius, its middle's, how far out the labels stand, and the middle
/// where the cursor picks nothing.
const OUTER: f32 = 84.0;
const INNER: f32 = 22.0;
const LABELS: f32 = 54.0;
const DEAD: f32 = 16.0;

const SHADE: u32 = 0xC0141414;
const TEAL: u32 = 0xFF2FB8B0;
const WHITE: u32 = 0xFFFFFFFF;
const GREY: u32 = 0xFF8A8A8A;

/// The middle of a screen's `rect`, in GUI pixels.
fn centre(rect: [f32; 4]) -> [f32; 2] {
    [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0]
}

/// The slice under the cursor, among those offered: by its angle, out of the middle (none before a frame is drawn).
fn hovered(host: &dyn ClientHost, wheel: &Wheel) -> Option<usize> {
    let [cx, cy] = wheel.centre?;
    let [mx, my] = host.cursor();
    slice_at([mx - cx, my - cy]).filter(|i| wheel.offered.contains(i))
}

/// The slice at `d` from the middle (GUI pixels, down being +y): none in the middle.
fn slice_at(d: [f32; 2]) -> Option<usize> {
    if d[0].hypot(d[1]) < DEAD {
        return None;
    }
    // Clockwise from the top, in turns; the first slice is centred a twelfth of a turn after it.
    let turn = d[0].atan2(-d[1]).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    Some((turn * SLICES.len() as f32) as usize % SLICES.len())
}

/// Where slice `i`'s label is centred, from the middle.
fn label_at(i: usize) -> [f32; 2] {
    let turn = (i as f32 + 0.5) / SLICES.len() as f32 * std::f32::consts::TAU;
    [turn.sin() * LABELS, -turn.cos() * LABELS]
}

/// A disc of `colour` around `c`, in strips.
fn disc(batch: &mut dyn DrawContext, c: [f32; 2], r: f32, colour: u32) {
    let mut y = -r;
    while y < r {
        let half = (r * r - (y + 1.0) * (y + 1.0)).max(0.0).sqrt().round();
        batch.fill([c[0] - half, c[1] + y, 2.0 * half, 2.0], colour);
        y += 2.0;
    }
}

fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

/// `text` centred on `at`.
fn centred(host: &dyn ClientHost, batch: &mut dyn DrawContext, text: &str, at: [f32; 2], colour: u32) {
    let w = host.text_width(&Text::literal(text)).map_or(0.0, |w| w as f32);
    batch.text(text, [(at[0] - w / 2.0).round(), (at[1] - 4.0).round()], colour, true);
}

/// From the library's `screen_render_post`: the wheel, its slices' orders, the one under the cursor in teal, who it is
/// about under it.
pub fn draw(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let Some(wheel) = WHEEL.locked().clone() else {
        return;
    };
    if host.mod_screen() != Some(MOD_ID) {
        return;
    }
    let batch = &mut *event.draw;
    let c = centre(event.screen.rect);
    if let Some(w) = WHEEL.locked().as_mut() {
        w.centre = Some(c);
    }
    let wheel = Wheel {
        centre: Some(c),
        ..wheel
    };
    let over = hovered(host, &wheel);
    disc(batch, c, OUTER, SHADE);
    disc(batch, c, INNER, TEAL);
    disc(batch, c, INNER - 3.0, SHADE);
    // A dot from the middle towards the slice under the cursor.
    if let Some(i) = over {
        let [x, y] = label_at(i).map(|v| v * (INNER - 9.0) / LABELS);
        batch.fill([c[0] + x - 2.0, c[1] + y - 2.0, 4.0, 4.0], TEAL);
    }
    for (i, slice) in SLICES.iter().enumerate() {
        let [x, y] = label_at(i);
        let at = [c[0] + x, c[1] + y];
        let offered = wheel.offered.contains(&i);
        let colour = match (offered, over == Some(i)) {
            (false, _) => GREY,
            (true, true) => TEAL,
            (true, false) => WHITE,
        };
        if !offered && wheel.target.is_some() {
            // Not something this friend does (it can't follow): left out.
            continue;
        }
        let order = tr(host, &format!("creature.whistle.wheel.{}", name(slice.mode)));
        let whom = tr(
            host,
            if slice.all {
                "creature.whistle.wheel.all"
            } else {
                "creature.whistle.wheel.one"
            },
        );
        centred(host, batch, &order, [at[0], at[1] - 5.0], colour);
        centred(host, batch, &whom, [at[0], at[1] + 5.0], colour);
    }
    let title = tr(host, "key.creature.whistle");
    centred(host, batch, &title, [c[0], c[1] - OUTER - 10.0], WHITE);
    let whom = match wheel.target {
        Some((_, kind)) => tr(host, &format!("entity.{}", kind.replace(':', "."))),
        None => tr(host, "creature.whistle.wheel.no_one"),
    };
    centred(host, batch, &whom, [c[0], c[1] + OUTER + 10.0], WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_picks_the_creature_nearest_to_it_ahead() {
        let eye = [0.0, 0.0, 0.0];
        let look = [0.0, 0.0, 1.0];
        let around = [(1, [0.5, 0.0, 10.0]), (2, [3.0, 0.0, 10.0]), (3, [0.0, 0.0, -5.0])];
        assert_eq!(aimed(eye, look, around.into_iter()), Some(1));
        // Behind, or too far off the look: none.
        assert_eq!(aimed(eye, look, [(3, [0.0, 0.0, -5.0])].into_iter()), None);
        assert_eq!(aimed(eye, look, [(2, [4.0, 0.0, 5.0])].into_iter()), None);
        // Out of hearing.
        assert_eq!(aimed(eye, look, [(4, [0.0, 0.0, RANGE + 1.0])].into_iter()), None);
    }

    #[test]
    fn a_tap_goes_through_what_the_kind_answers() {
        let all = Whistle::DEFAULT.modes;
        assert_eq!(next(all, Mode::Sitting), Mode::Wandering);
        assert_eq!(next(all, Mode::Wandering), Mode::Following);
        assert_eq!(next(all, Mode::Following), Mode::Sitting);
        // One that can't follow: sitting and wandering, round again.
        let stays = &[Mode::Sitting, Mode::Wandering];
        assert_eq!(next(stays, Mode::Wandering), Mode::Sitting);
        assert_eq!(next(stays, Mode::Following), Mode::Sitting);
    }

    #[test]
    fn the_cursor_picks_the_slice_it_points_to() {
        // Straight up: the first slice; to the right: the second; down-left: the fourth; in the middle: none.
        assert_eq!(slice_at([5.0, -50.0]), Some(0));
        assert_eq!(slice_at([50.0, 0.0]), Some(1));
        assert_eq!(slice_at([-5.0, 50.0]), Some(3));
        assert_eq!(slice_at([3.0, 3.0]), None);
        // Each label stands in its own slice.
        for i in 0..SLICES.len() {
            assert_eq!(slice_at(label_at(i)), Some(i));
        }
    }

    #[test]
    fn an_order_goes_through_its_number_and_back() {
        for mode in [None, Some(Mode::Sitting), Some(Mode::Wandering), Some(Mode::Following)] {
            assert_eq!(mode_of(number(mode)), mode);
        }
    }
}
