//! Its gear and its riders (SPECS §3): a tamed elephant wears no gear until its owner fits a vanilla saddle, drawn as a
//! woven blanket (the model's `saddle` group, in `elephant_saddle.png`'s neutral colours) and dyed in place with any of
//! the 16 dyes. Saddled, it carries two riders: its owner in front, who steers (`Ride`), and any player behind, who
//! rides along. Its owner fits two chests together on each flank, a 54-slot pack a side, kept and shown by the
//! library (`creature::pack`): sneak + right-click opens its screen (`ElephantScreens`). Its saddle, its chests and all
//! they hold drop when it dies.
//!
//! The gear is saved on the elephant (`elephant:gear`), read the first time its tick sees it, and kept here by its id
//! for the drawing (single player: the renderer reads it).
use creature::body::{Behaviour, Body, World};
use creature::friend::Mode;
use creature::pack::{Page, Screens};
use creature::state::EntityMap;
use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, EntityRef, Hand, Holder, MenuReplace, PlayerRef,
    Registrar, ServerHost, Tag, Text,
};

use crate::ELEPHANT;

pub(crate) const SADDLE: &str = "minecraft:saddle";
/// The 16 dyes, in vanilla's order, and the colours their blankets are drawn in (vanilla's `DyeColor.textureDiffuse`).
const DYES: [(&str, u32); 16] = [
    ("white", 0xF9FFFE),
    ("orange", 0xF9801D),
    ("magenta", 0xC74EBD),
    ("light_blue", 0x3AB3DA),
    ("yellow", 0xFED83D),
    ("lime", 0x80C71F),
    ("pink", 0xF38BAA),
    ("gray", 0x474F52),
    ("light_gray", 0x9D9D97),
    ("cyan", 0x169C9C),
    ("purple", 0x8932B8),
    ("blue", 0x3C44AA),
    ("brown", 0x835432),
    ("green", 0x5E7C16),
    ("red", 0xB02E26),
    ("black", 0x1D1D21),
];
/// Riding (SPECS §3): its speed under its owner (blocks a tick, times its pace), backward and sideways a share of it,
/// and how fast it turns toward where its rider looks (degrees a tick).
const RIDE_SPEED: f64 = 0.39;
const BACKWARD: f64 = 0.4;
const SIDEWAYS: f64 = 0.4;
const TURN: f32 = 9.0;

/// Its guide facts (SPECS §6).
pub(crate) const SADDLED_FACT: &str = "saddled";
pub(crate) const COLOURED_FACT: &str = "coloured";
pub(crate) const RODE_FACT: &str = "rode";
pub(crate) const TWO_RIDERS_FACT: &str = "two_riders";
pub(crate) const PACKED_FACT: &str = "packed";
pub(crate) const BOTH_SIDES_FACT: &str = "both_sides";

const CHEST: &str = "minecraft:chest";
/// Its packs (SPECS §3): two chests together on each flank, 54 slots a side (the left's first in its storage).
const PER_SIDE: usize = 54;
const SIZE: usize = 2 * PER_SIDE;
/// Its screen's gear page: its saddle, staying, wandering or following (a click goes on to the next), a button per side (a click opens that side's page, a
/// shift-click takes its chests off, with what they hold); then a page per side, its 54 slots.
const GEAR_PAGE: u8 = 0;
const LEFT_PAGE: u8 = 1;
const RIGHT_PAGE: u8 = 2;
const SADDLE_BUTTON: usize = 0;
const STAY_BUTTON: usize = 2;
const LEFT_BUTTON: usize = 6;
const RIGHT_BUTTON: usize = 7;

/// What it wears: its saddle, the dye of its blanket (an index in `DYES`), and its chests on each flank.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Gear {
    pub saddle: bool,
    pub dye: Option<u8>,
    pub left: bool,
    pub right: bool,
}

static GEAR: AttachmentType<Gear> = AttachmentType {
    namespace: "elephant",
    name: "gear",
    default: Gear::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: false,
};

/// Each elephant's gear, once read.
static KNOWN: EntityMap<Gear> = EntityMap::new();

/// From `register`: its gear's attachment is declared.
pub(crate) fn declare(r: &mut dyn Registrar) {
    let _ = r.register_attachment_type("elephant:gear", false);
}

fn encode(g: &Gear) -> Result<Compound, AttachmentError> {
    let mut c = Compound::new();
    c.insert("Saddle".into(), Tag::Byte(i8::from(g.saddle)));
    c.insert("Dye".into(), Tag::Byte(g.dye.map_or(-1, |d| d as i8)));
    c.insert("Left".into(), Tag::Byte(i8::from(g.left)));
    c.insert("Right".into(), Tag::Byte(i8::from(g.right)));
    Ok(c)
}

fn decode(c: &Compound) -> Result<Gear, AttachmentError> {
    let byte = |key: &str| match c.get(&key.into()) {
        Some(Tag::Byte(b)) => *b,
        _ => 0,
    };
    let dye = byte("Dye");
    Ok(Gear {
        saddle: byte("Saddle") == 1,
        dye: (0..16).contains(&dye).then_some(dye as u8),
        left: byte("Left") == 1,
        right: byte("Right") == 1,
    })
}

/// Its gear (none until read).
pub(crate) fn of(id: u32) -> Gear {
    KNOWN.locked().get(&id).copied().unwrap_or_default()
}

/// The colour its blanket is drawn in (0xRRGGBB, white undyed).
pub(crate) fn blanket(gear: Gear) -> u32 {
    gear.dye.map_or(creature::model::WHITE, |d| DYES[usize::from(d)].1)
}

/// From its tick: its gear read the first time.
pub(crate) fn tick(host: &mut dyn ServerHost, id: u32) {
    if KNOWN.locked().contains_key(&id) {
        return;
    }
    // Not readable yet (its first tick after loading): next tick.
    if let Ok(saved) = GEAR.get_existing(host, Holder::Entity(id)) {
        KNOWN.locked().insert(id, saved.unwrap_or_default());
    }
}

/// Its gear changed: kept and saved.
fn set(host: &mut dyn ServerHost, id: u32, gear: Gear) {
    KNOWN.locked().insert(id, gear);
    let _ = GEAR.set(host, Holder::Entity(id), gear);
}

/// Its right-click (SPECS §3), on the server, before its owner's other uses (`tame`): its owner fits a saddle, dyes the
/// blanket, or gets on in front; another player gets on behind its owner. Whether it took the click.
pub(crate) fn interact(host: &mut dyn ServerHost, id: u32, player: PlayerRef, hand: Hand, item: Option<&str>) -> bool {
    let Some(e) = host.entity(id) else {
        return false;
    };
    let owner = creature::friend::of(id);
    let mine = owner.is_some_and(|f| f.is(player.uuid()));
    let gear = of(id);
    let creative = player.has_infinite_materials(&*host).unwrap_or(false);
    let use_one = |host: &mut dyn ServerHost| {
        if !creative {
            creature::hand::use_one(host, player, hand);
        }
    };
    // Only a grown elephant is fitted or ridden (SPECS §3).
    if creature::growth::is_young(id) {
        return false;
    }
    if mine && player.entity().is_shift_key_down(&*host).unwrap_or(false) {
        creature::pack::open(host, player.uuid(), id, &SCREENS, GEAR_PAGE, MenuReplace::CloseFirst);
        return true;
    }
    match item {
        Some(CHEST) if mine && !(gear.left && gear.right) => {
            let held = creature::hand::held(&*host, player, hand).map_or(0, |s| s.count());
            if held < 2 && !creative {
                let _ = player.action_bar(host, Text::translate("elephant.two_chests", vec![]));
                return true;
            }
            use_one(host);
            use_one(host);
            let fitted = if gear.left {
                Gear { right: true, ..gear }
            } else {
                Gear { left: true, ..gear }
            };
            set(host, id, fitted);
            creature::sounds::queue(id, "minecraft:entity.donkey.chest", 1.0, 0.8);
            creature::bestiary::learn(host, player.uuid(), ELEPHANT, PACKED_FACT);
            if fitted.left && fitted.right {
                creature::bestiary::learn(host, player.uuid(), ELEPHANT, BOTH_SIDES_FACT);
            }
            true
        }
        Some(SADDLE) if mine && !gear.saddle => {
            use_one(host);
            set(host, id, Gear { saddle: true, ..gear });
            creature::sounds::queue(id, "minecraft:entity.horse.saddle", 1.0, 0.8);
            creature::bestiary::learn(host, player.uuid(), ELEPHANT, SADDLED_FACT);
            true
        }
        Some(dye) if mine && gear.saddle => {
            let Some(index) = DYES.iter().position(|(name, _)| dye == format!("minecraft:{name}_dye")) else {
                return false;
            };
            if gear.dye == Some(index as u8) {
                return false;
            }
            use_one(host);
            set(
                host,
                id,
                Gear {
                    dye: Some(index as u8),
                    ..gear
                },
            );
            creature::sounds::queue(id, "minecraft:item.dye.use", 1.0, 1.0);
            creature::bestiary::learn(host, player.uuid(), ELEPHANT, COLOURED_FACT);
            true
        }
        None if gear.saddle && owner.is_some() => mount(host, e, player, mine),
        _ => false,
    }
}

/// `player` gets on: its owner in front (any rider already on moving behind), another player behind its owner only.
fn mount(host: &mut dyn ServerHost, elephant: EntityRef, player: PlayerRef, owner: bool) -> bool {
    let riders = elephant.passengers(&*host).unwrap_or_default();
    if riders.len() >= 2 || riders.iter().any(|r| r.id() == player.entity().id()) {
        return false;
    }
    if !owner {
        if riders.is_empty() {
            let _ = player.action_bar(host, Text::translate("elephant.owner_in_front", vec![]));
            return true;
        }
        if player.entity().start_riding(host, elephant, true).is_ok() {
            two_riders(host, elephant);
        }
        return true;
    }
    // Its owner takes the front seat: whoever sat there gets back on behind.
    for r in &riders {
        r.stop_riding(host);
    }
    creature::friend::set_staying(elephant.id(), false);
    if player.entity().start_riding(host, elephant, true).is_ok() {
        creature::bestiary::learn(host, player.uuid(), ELEPHANT, RODE_FACT);
    }
    for r in riders {
        let _ = r.start_riding(host, elephant, true);
    }
    if elephant.passengers(&*host).is_some_and(|p| p.len() == 2) {
        two_riders(host, elephant);
    }
    true
}

/// Both its riders learn the guide's "Two riders".
fn two_riders(host: &mut dyn ServerHost, elephant: EntityRef) {
    let riders = elephant.passengers(&*host).unwrap_or_default();
    for r in riders {
        if let Some(player) = creature::mob::player_of(&*host, r.id()) {
            creature::bestiary::learn(host, player, ELEPHANT, TWO_RIDERS_FACT);
        }
    }
}

/// From `living_death`: its saddle, its chests and all they hold drop, and its screen closes.
pub(crate) fn died(host: &mut dyn ServerHost, id: u32) {
    let gear = of(id);
    let Some(e) = host.entity(id) else {
        return;
    };
    let (Some(at), Some(level)) = (e.position(&*host), e.level(&*host)) else {
        return;
    };
    let at = [at[0], at[1] + 1.0, at[2]];
    let chests = 2 * (u32::from(gear.left) + u32::from(gear.right));
    let stacks = [
        gear.saddle.then(|| creature::hand::stack(&*host, SADDLE, 1)).flatten(),
        (chests > 0)
            .then(|| creature::hand::stack(&*host, CHEST, chests))
            .flatten(),
    ];
    for stack in stacks.into_iter().flatten() {
        creature::hand::drop_stack(host, level, at, stack);
    }
    creature::pack::died(host, id, SIZE, level, at);
}

/// Its screen (the library's `pack`).
pub(crate) struct ElephantScreens;

pub(crate) static SCREENS: ElephantScreens = ElephantScreens;

impl Screens for ElephantScreens {
    fn size(&self) -> usize {
        SIZE
    }

    fn page(&self, host: &dyn ServerHost, id: u32, page: u8) -> Option<Page> {
        let gear = of(id);
        let side = |storage: std::ops::Range<usize>, title: &str| Page {
            rows: 6,
            title: Text::translate(title, vec![]),
            buttons: Vec::new(),
            first: 0,
            storage: storage.collect(),
        };
        match page {
            GEAR_PAGE => {
                let mode = creature::friend::of(id).map_or(Mode::Following, |f| f.mode());
                let button = |id: &str, name: &str, hint: &str| creature::hand::button(host, id, name, Some(hint));
                let saddle = || button(SADDLE, "container.elephant.saddle", "container.elephant.take_off");
                let stay = match mode {
                    Mode::Sitting => button(
                        "minecraft:lead",
                        "container.elephant.staying",
                        "container.elephant.to_wander",
                    ),
                    Mode::Wandering => button(
                        "minecraft:short_grass",
                        "container.elephant.wandering",
                        "container.elephant.to_follow",
                    ),
                    Mode::Following => button(
                        "minecraft:feather",
                        "container.elephant.following",
                        "container.elephant.to_stay",
                    ),
                };
                let mut buttons = vec![(SADDLE_BUTTON, gear.saddle.then(saddle).flatten()), (STAY_BUTTON, stay)];
                if gear.left {
                    buttons.push((
                        LEFT_BUTTON,
                        button(CHEST, "container.elephant.left", "container.elephant.chests"),
                    ));
                }
                if gear.right {
                    buttons.push((
                        RIGHT_BUTTON,
                        button(CHEST, "container.elephant.right", "container.elephant.chests"),
                    ));
                }
                Some(Page {
                    rows: 1,
                    title: Text::translate("container.elephant.elephant", vec![]),
                    buttons,
                    first: 0,
                    storage: Vec::new(),
                })
            }
            LEFT_PAGE if gear.left => Some(side(0..PER_SIDE, "container.elephant.left")),
            RIGHT_PAGE if gear.right => Some(side(PER_SIDE..SIZE, "container.elephant.right")),
            _ => None,
        }
    }

    /// The gear page's buttons: the saddle taken off (its riders getting off), staying or following, a side's page
    /// opened, or with a shift-click its chests taken off (given back with what they held).
    fn button(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        id: u32,
        _: u8,
        slot: usize,
        shift: bool,
    ) -> Option<u8> {
        let gear = of(id);
        match slot {
            SADDLE_BUTTON if gear.saddle => {
                if let Some(e) = host.entity(id) {
                    e.eject_passengers(host);
                }
                set(
                    host,
                    id,
                    Gear {
                        saddle: false,
                        dye: None,
                        ..gear
                    },
                );
                if let Some(s) = creature::hand::stack(&*host, SADDLE, 1) {
                    creature::hand::give(host, player, s);
                }
            }
            STAY_BUTTON => {
                // Following, sitting, wandering, and round again.
                let next = match creature::friend::of(id).map(|f| f.mode()) {
                    Some(Mode::Following) => Mode::Sitting,
                    Some(Mode::Sitting) => Mode::Wandering,
                    _ => Mode::Following,
                };
                creature::friend::set_mode(id, next);
            }
            LEFT_BUTTON | RIGHT_BUTTON => {
                let left = slot == LEFT_BUTTON;
                if !(if left { gear.left } else { gear.right }) {
                    return Some(GEAR_PAGE);
                }
                if !shift {
                    return Some(if left { LEFT_PAGE } else { RIGHT_PAGE });
                }
                let range = if left { 0..PER_SIDE } else { PER_SIDE..SIZE };
                let taken = creature::pack::take(host, id, SIZE, range);
                for s in taken.into_iter().chain(creature::hand::stack(&*host, CHEST, 2)) {
                    creature::hand::give(host, player, s);
                }
                let off = if left {
                    Gear { left: false, ..gear }
                } else {
                    Gear { right: false, ..gear }
                };
                set(host, id, off);
            }
            _ => {}
        }
        Some(GEAR_PAGE)
    }
}

/// Its charge forward under its rider (SPECS §3, the library's special ability key): how long it lasts and until the
/// next (ticks), how fast it runs (blocks a tick, times its pace), how far ahead of its middle it strikes and how wide
/// (blocks).
const RUSH_FOR: i32 = 30;
const RUSH_COOLDOWN: i32 = 80;
const RUSH_SPEED: f64 = 0.63;
const RUSH_AHEAD: f64 = 2.2;
const RUSH_WIDE: f64 = 1.6;

/// Ridden (SPECS §3): its owner in front steers, toward where they look, forward and back, sideways a little; their
/// special ability key (the library's `ride::ability`, R) sends it charging forward, trumpeting, and the first
/// creature in its way takes its blow (`crate::charge`). With another in front (its owner got off), it stands.
#[derive(Debug, Default)]
pub(crate) struct Ride {
    /// Ticks left of its charge, and until it may charge again.
    rush: i32,
    cooldown: i32,
    /// How far it has got up to its full pace under its rider, and into its charge's (0 to 1).
    pace: f64,
    rush_pace: f64,
}

/// Its pace under its rider (SPECS §3): it starts at `RIDE_START` of its full speed and gets up to it over
/// `1 / RIDE_ACCEL` ticks (2.5 seconds) while its rider steers it on, slowing down over `1 / RIDE_SLOW` ticks with no
/// key held; a charge reaches its own speed over `1 / RUSH_ACCEL` ticks, and leaves it tired: back to its start.
const RIDE_START: f64 = 0.25;
const RIDE_ACCEL: f64 = 1.0 / 50.0;
const RIDE_SLOW: f64 = 1.0 / 15.0;
const RUSH_ACCEL: f64 = 1.0 / 10.0;

/// Its speed at `pace` into its stride (blocks a tick, before its own pace), and at `rush_pace` into a charge from it.
fn ride_speed(pace: f64, rush_pace: f64) -> f64 {
    let ride = RIDE_SPEED * (RIDE_START + (1.0 - RIDE_START) * pace);
    ride + (RUSH_SPEED - ride) * rush_pace
}

/// The first living creature in its way, charging: within `RUSH_AHEAD` before its middle and `RUSH_WIDE` across, not
/// itself nor one riding it.
fn in_the_way(m: &Body, cx: &World<'_>) -> Option<u32> {
    let host = cx.host();
    let (sin, cos) = f64::from(m.yaw).to_radians().sin_cos();
    let ahead = [
        m.position.x - sin * RUSH_AHEAD,
        m.position.y + 1.0,
        m.position.z + cos * RUSH_AHEAD,
    ];
    let r = RUSH_WIDE;
    cx.ground
        .level
        .entities_in(
            host,
            [ahead[0] - r, ahead[1] - 1.5, ahead[2] - r],
            [ahead[0] + r, ahead[1] + 1.5, ahead[2] + r],
        )
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.id() != m.id && host.living(*e).is_some())
        .filter(|e| e.vehicle(host).is_none_or(|v| v.id() != m.id))
        .map(|e| e.id())
        .next()
}

impl Behaviour for Ride {
    fn can_use(&mut self, m: &mut Body, _: &World<'_>) -> bool {
        creature::ride::of(m.id).is_some()
    }
    fn stop(&mut self, m: &mut Body, _: &World<'_>) {
        if self.rush > 0 {
            self.rush = 0;
            crate::charge::set_charging(m.id, false);
        }
    }
    fn tick(&mut self, m: &mut Body, cx: &World<'_>) {
        m.stop_walking = true;
        let Some(rider) = creature::ride::of(m.id) else {
            return;
        };
        let steering = creature::friend::of(m.id).is_some_and(|f| f.is(rider.player));
        self.cooldown = (self.cooldown - 1).max(0);
        if !steering {
            if self.rush > 0 {
                crate::charge::set_charging(m.id, false);
            }
            self.rush = 0;
            m.velocity.x = 0.0;
            m.velocity.z = 0.0;
            return;
        }
        if creature::ride::ability(rider.player) && self.rush == 0 && self.cooldown == 0 && m.on_ground {
            self.rush = RUSH_FOR;
            crate::charge::set_charging(m.id, true);
            creature::sounds::queue(m.id, crate::charge::TRUMPET, 1.5, 0.9 + m.random.next_float() * 0.2);
        }
        let turn = creature::flight::wrap(rider.yaw - m.yaw).clamp(-TURN, TURN);
        m.yaw = creature::flight::wrap(m.yaw + turn);
        m.body_yaw = m.yaw;
        m.head_yaw = m.yaw;
        crate::steered(m.id, m.yaw);
        if self.rush > 0 {
            self.rush -= 1;
            if let Some(target) = in_the_way(m, cx) {
                crate::charge::land(m.id, target);
                self.rush = 0;
            }
            if self.rush == 0 {
                self.cooldown = RUSH_COOLDOWN;
                crate::charge::set_charging(m.id, false);
                // Tired: back to its slowest, to get up to speed again.
                self.pace = 0.0;
            }
        }
        let rushing = self.rush > 0;
        let moving = rider.forward != 0.0 || rider.strafe != 0.0;
        if rushing {
            self.rush_pace = (self.rush_pace + RUSH_ACCEL).min(1.0);
        } else {
            self.rush_pace = 0.0;
            self.pace = if moving {
                (self.pace + RIDE_ACCEL).min(1.0)
            } else {
                (self.pace - RIDE_SLOW).max(0.0)
            };
        }
        let speed = ride_speed(self.pace, self.rush_pace) * creature::stats::pace(m.id);
        let forward = if rushing {
            1.0
        } else {
            f64::from(rider.forward) * if rider.forward < 0.0 { BACKWARD } else { 1.0 }
        };
        let sideways = if rushing {
            0.0
        } else {
            f64::from(rider.strafe) * SIDEWAYS
        };
        let (sin, cos) = f64::from(m.yaw).to_radians().sin_cos();
        // Facing (-sin, cos); its left (cos, sin).
        m.velocity.x = (-sin * forward + cos * sideways) * speed;
        m.velocity.z = (cos * forward + sin * sideways) * speed;
        crate::step_up(m, cx, [m.velocity.x, m.velocity.z]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ridden_it_gets_up_to_speed_and_a_charge_to_its_own() {
        assert_eq!(ride_speed(0.0, 0.0), RIDE_SPEED * RIDE_START);
        assert_eq!(ride_speed(1.0, 0.0), RIDE_SPEED);
        assert_eq!(ride_speed(0.3, 1.0), RUSH_SPEED);
        assert!(ride_speed(0.5, 0.5) > ride_speed(0.5, 0.0));
    }

    #[test]
    fn its_gear_is_saved_and_read_back() {
        for gear in [
            Gear::default(),
            Gear {
                saddle: true,
                dye: Some(14),
                left: true,
                right: false,
            },
        ] {
            assert_eq!(decode(&encode(&gear).unwrap()).unwrap(), gear);
        }
    }
}
