//! Displacers, the displacer portal and the pedestal (10, second pass 2026-11-27): the basic displacer (bound once,
//! Q23; 31 uses, 2 health), the advanced displacer (a list of named, lockable places, fuel from ender pearls, the
//! blink counter of Q37, every screen action checked on the server, Q26), the paired and player displacers (where a
//! paired displacer was last seen and how its partner is found), the portal's frame scan and build order, the blink
//! landing and the particle maths of the blink trail and the portal. The game gives the user's state and the target
//! as plain data and carries out the returned outcome (messages, teleports, health, item damage, cooldown).
//! The inhibitor does not block displacers (10): it only stops item magnets (11).

use super::{Axis, Dir, Pos, Rng};
use std::collections::{HashMap, HashSet, VecDeque};

// ---------------------------------------------------------------------------------------------------------------
// Config (12-config.md "Displacers and portals")
// ---------------------------------------------------------------------------------------------------------------

/// Displacer options (12), part of `config::Config`.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplacerConfig {
    /// `blinkRange`
    pub blink_range: f64,
    /// `blinksPerPearl`
    pub blinks_per_pearl: u32,
    /// `displacerMaxFuel`
    pub max_fuel: u32,
    /// `blinkCooldownTicks`
    pub blink_cooldown: u32,
    /// `portalMaxArea`
    pub portal_max_area: usize,
    /// `portalMaxDistance` (compared squared)
    pub portal_max_distance: i32,
    /// `displacerMaxPlaces`
    pub max_places: usize,
    /// `displacerNameMaxLength` (characters)
    pub name_max_length: usize,
    /// `pedestalLabelsInverted` (client): pedestal labels only while sneaking instead of when looked at.
    pub pedestal_labels_inverted: bool,
}

impl Default for DisplacerConfig {
    fn default() -> Self {
        DisplacerConfig {
            blink_range: 32.0,
            blinks_per_pearl: 4,
            max_fuel: 1024,
            blink_cooldown: 5,
            portal_max_area: 65_536,
            portal_max_distance: 256,
            max_places: 256,
            name_max_length: 64,
            pedestal_labels_inverted: false,
        }
    }
}

/// The basic displacer's uses (its durability).
pub const MAX_USES: u32 = 31;
/// Health a basic displacer self-teleport costs (needs more than this unless creative).
pub const TELEPORT_HEALTH_COST: f32 = 2.0;
/// The basic displacer's cooldown after a teleport (self or entity).
pub const TELEPORT_COOLDOWN: u32 = 20;
/// Screen and key actions a player may send per second (Q26).
pub const ACTIONS_PER_SECOND: u32 = 20;
/// Portal scan and build steps per tick (10 "Speed", at 20 TPS; S64: no per-dimension tick time in the API).
pub const SCAN_STEPS_PER_TICK: usize = 384;
pub const BUILD_STEPS_PER_TICK: usize = 125;
/// How often a paired displacer's whereabouts are refreshed (carried, on the ground).
pub const PAIRED_REFRESH_TICKS: i64 = 20;
/// The vanilla portal cooldown set on entities a displacer portal moves (`Entity.setPortalCooldown`, 300 ticks).
pub const PORTAL_COOLDOWN: i32 = 300;

/// A stored place: position, facing (yaw, pitch; none for places that have none) and dimension id.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// (yaw, pitch) in degrees; the entity takes it when there is one, else keeps its own.
    pub facing: Option<(f32, f32)>,
    pub dimension: String,
}

impl Location {
    pub fn new(x: f64, y: f64, z: f64, yaw: f32, pitch: f32, dimension: &str) -> Self {
        Location { x, y, z, facing: Some((yaw, pitch)), dimension: dimension.to_string() }
    }
    /// A place with no facing (a dropped item, a pedestal, a portal).
    pub fn at(x: f64, y: f64, z: f64, dimension: &str) -> Self {
        Location { x, y, z, facing: None, dimension: dimension.to_string() }
    }
    /// The block centre at height + 0.25 (pedestal and receptacle destinations).
    pub fn block(p: Pos, dimension: &str) -> Self {
        Location::at(p.x as f64 + 0.5, p.y as f64 + 0.25, p.z as f64 + 0.5, dimension)
    }
}

/// The "readable place" text (10): "X: x, Y: y, Z: z, overworld", whole numbers (floored); the dimension's path, or
/// its full id with advanced tooltips.
pub fn place_text(l: &Location, full_id: bool) -> String {
    let dim = if full_id { l.dimension.as_str() } else { l.dimension.split_once(':').map_or(l.dimension.as_str(), |(_, p)| p) };
    format!("X: {}, Y: {}, Z: {}, {dim}", l.x.floor() as i64, l.y.floor() as i64, l.z.floor() as i64)
}

/// A new advanced displacer place's default name: the whole-number coordinates "x y z".
pub fn default_name(l: &Location) -> String {
    format!("{} {} {}", l.x.floor() as i64, l.y.floor() as i64, l.z.floor() as i64)
}

/// A name as the server keeps it: control characters removed, cut to `max` characters.
pub fn clean_name(name: &str, max: usize) -> String {
    name.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// Messages: the colour and where they go are the game's (`Msg::colour`, `Msg::chat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Green "bound to {place}".
    Bound,
    AlreadyBound,
    NotSet,
    PlayersNeedAdvanced,
    /// Health <= 2 for the 2-health cost.
    HealthTooLow,
    NoFuel,
    /// Green "entity sent to {place}".
    EntitySent,
    /// White "the player must agree by sneaking".
    MustAgree,
    ListFull,
    /// Red chat: a paired displacer's partner cannot be found.
    PartnerLost,
    /// Red chat: the player displacer's player is not online.
    PlayerOffline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Green,
    Red,
    White,
}

impl Msg {
    pub fn key(self) -> &'static str {
        match self {
            Msg::Bound => "msg.sunnyevolution.displacer.bound",
            Msg::AlreadyBound => "msg.sunnyevolution.displacer.already_bound",
            Msg::NotSet => "msg.sunnyevolution.displacer.not_set",
            Msg::PlayersNeedAdvanced => "msg.sunnyevolution.displacer.players_need_advanced",
            Msg::HealthTooLow => "msg.sunnyevolution.displacer.health_too_low",
            Msg::NoFuel => "msg.sunnyevolution.displacer.no_fuel",
            Msg::EntitySent => "msg.sunnyevolution.displacer.entity_sent",
            Msg::MustAgree => "msg.sunnyevolution.displacer.must_agree",
            Msg::ListFull => "msg.sunnyevolution.displacer.list_full",
            Msg::PartnerLost => "msg.sunnyevolution.displacer.partner_lost",
            Msg::PlayerOffline => "msg.sunnyevolution.displacer.player_offline",
        }
    }
    pub fn colour(self) -> Colour {
        match self {
            Msg::Bound | Msg::EntitySent => Colour::Green,
            Msg::MustAgree => Colour::White,
            _ => Colour::Red,
        }
    }
    /// Sent as a chat line (the rest go to the action bar).
    pub fn chat(self) -> bool {
        matches!(self, Msg::PartnerLost | Msg::PlayerOffline)
    }
    /// The message names the place (`{place}` argument).
    pub fn names_place(self) -> bool {
        matches!(self, Msg::Bound | Msg::EntitySent)
    }
}

/// Who a teleport moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    User,
    /// The entity that was left-clicked.
    Target,
}

/// What the game does after a displacer action. Default = nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub message: Option<Msg>,
    /// The place a message names (bound, sent).
    pub place: Option<Location>,
    pub teleport: Option<(Who, Location)>,
    /// Health to take from the user.
    pub health_cost: f32,
    /// Item cooldown to start (ticks).
    pub cooldown: u32,
    /// The item broke (uses ran out): remove it.
    pub broken: bool,
    /// Open the advanced displacer screen.
    pub open_screen: bool,
    /// Blink along the look direction.
    pub blink: bool,
}

impl Outcome {
    fn msg(m: Msg) -> Self {
        Outcome { message: Some(m), ..Default::default() }
    }
    fn msg_at(m: Msg, place: &Location) -> Self {
        Outcome { message: Some(m), place: Some(place.clone()), ..Default::default() }
    }
}

/// The user's state as the rules see it.
#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub here: Location,
    pub health: f32,
    pub creative: bool,
    pub sneaking: bool,
    /// The item's cooldown is running.
    pub on_cooldown: bool,
}

/// A left-clicked entity (the attack itself is always cancelled: a displacer never damages, 10).
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Player { dimension: String, sneaking: bool },
    Living { dimension: String, can_change_dimension: bool },
    /// Not a living entity (item frame, boat ...): ignored.
    Other,
}

impl Hit {
    /// Whether the entity may go to `to` (a mob that cannot change dimension stays out of other dimensions).
    fn may_go(&self, to: &Location) -> bool {
        match self {
            Hit::Living { dimension, can_change_dimension } => *can_change_dimension || *dimension == to.dimension,
            Hit::Player { .. } => true,
            Hit::Other => false,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Basic displacer
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Displacer {
    pub target: Option<Location>,
    /// Uses spent (item damage, 0..31).
    pub damage: u32,
}

impl Displacer {
    /// The item glows when set.
    pub fn glows(&self) -> bool {
        self.target.is_some()
    }

    /// Uses remaining for the tooltip (10 open point 8: 31 - damage).
    pub fn uses_left(&self) -> u32 {
        MAX_USES.saturating_sub(self.damage)
    }

    /// One use (creative too, 10); true when it was the last.
    fn spend(&mut self) -> bool {
        self.damage += 1;
        self.damage >= MAX_USES
    }

    /// Right-click (sneaking or not).
    pub fn use_item(&mut self, u: &User) -> Outcome {
        if u.sneaking {
            return match self.target {
                None => {
                    self.target = Some(u.here.clone());
                    Outcome::msg_at(Msg::Bound, &u.here)
                }
                Some(_) => Outcome::msg(Msg::AlreadyBound),
            };
        }
        let Some(t) = self.target.clone() else { return Outcome::msg(Msg::NotSet) };
        if u.on_cooldown {
            return Outcome::default();
        }
        if !u.creative && u.health <= TELEPORT_HEALTH_COST {
            return Outcome::msg(Msg::HealthTooLow);
        }
        let broken = self.spend();
        Outcome {
            teleport: Some((Who::User, t)),
            health_cost: if u.creative { 0.0 } else { TELEPORT_HEALTH_COST },
            cooldown: TELEPORT_COOLDOWN,
            broken,
            ..Default::default()
        }
    }

    /// Left-click on an entity.
    pub fn hit_entity(&mut self, u: &User, hit: &Hit) -> Outcome {
        match hit {
            Hit::Other => return Outcome::default(),
            Hit::Player { .. } => return Outcome::msg(Msg::PlayersNeedAdvanced),
            Hit::Living { .. } => {}
        }
        let Some(t) = self.target.clone() else { return Outcome::msg(Msg::NotSet) };
        if u.on_cooldown || !hit.may_go(&t) {
            return Outcome::default();
        }
        let broken = self.spend();
        Outcome { teleport: Some((Who::Target, t.clone())), cooldown: TELEPORT_COOLDOWN, broken, ..Outcome::msg_at(Msg::EntitySent, &t) }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Advanced displacer
// ---------------------------------------------------------------------------------------------------------------

/// One entry of the advanced displacer's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub location: Location,
    /// Locked entries cannot be renamed, deleted or "set here".
    pub locked: bool,
}

/// Where "Add new" puts the player's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddAt {
    Top,
    Bottom,
    /// Directly below the selected entry (the end of an empty list).
    BelowSelected,
}

/// One screen or key action, as the client sends it (10 "Network and server validation").
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Add(AddAt),
    Delete(usize),
    Rename(usize, String),
    ToggleLock(usize),
    SetHere(usize),
    Select(usize),
    SetBlink(bool),
    /// Move entry `from` to the gap `gap` (0..=len: before entry `gap`, counted before removal).
    Move { from: usize, gap: usize },
    /// Teleport to entry `i` (the selection does not change).
    TeleportTo(usize),
}

/// A refused action: `Ignored` changes nothing and says nothing; `Full` shows "list full".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    Ignored,
    Full,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AdvancedDisplacer {
    pub places: Vec<Place>,
    /// Index of the selected place (0 when the list is empty).
    pub selected: usize,
    pub fuel: u32,
    /// Use mode: blink (true) or teleport.
    pub blink: bool,
    /// Blinks left from the pearl already spent on blinking (Q37).
    pub blink_counter: u32,
}

impl AdvancedDisplacer {
    pub fn selected_place(&self) -> Option<&Place> {
        self.places.get(self.selected)
    }

    /// The item glows while a place is selected.
    pub fn glows(&self) -> bool {
        self.selected_place().is_some()
    }

    /// Bring a saved selection into range (0 for an empty list).
    pub fn normalise(&mut self) {
        if self.selected >= self.places.len() {
            self.selected = 0;
        }
    }

    /// Add up to `pearls` fuel from the screen: returns how many pearls are taken (never above the cap).
    pub fn add_fuel(&mut self, pearls: u32, cfg: &DisplacerConfig) -> u32 {
        let take = pearls.min(cfg.max_fuel.saturating_sub(self.fuel));
        self.fuel += take;
        take
    }

    /// How many pearls the +1 / +16 / All buttons want (All fills to the cap).
    pub fn fuel_wanted(&self, button: u32, cfg: &DisplacerConfig) -> u32 {
        let room = cfg.max_fuel.saturating_sub(self.fuel);
        if button == 0 { room } else { button.min(room) }
    }

    /// "Fuel: n", or "Fuel: n (+c blinks)" while blinks are left from a spent pearl.
    pub fn fuel_numbers(&self) -> (u32, Option<u32>) {
        (self.fuel, (self.blink_counter > 0).then_some(self.blink_counter))
    }

    fn pay_teleport(&mut self, creative: bool) -> bool {
        if creative {
            return true;
        }
        if self.fuel == 0 {
            return false;
        }
        self.fuel -= 1;
        true
    }

    /// Q37: a blink with the counter at 0 takes one fuel and refills it to `blinksPerPearl`, then uses one.
    fn pay_blink(&mut self, creative: bool, cfg: &DisplacerConfig) -> bool {
        if creative {
            return true;
        }
        if self.blink_counter == 0 {
            if self.fuel == 0 {
                return false;
            }
            self.fuel -= 1;
            self.blink_counter = cfg.blinks_per_pearl.max(1);
        }
        self.blink_counter -= 1;
        true
    }

    /// Right-click.
    pub fn use_item(&mut self, u: &User, cfg: &DisplacerConfig) -> Outcome {
        if u.sneaking {
            return Outcome { open_screen: true, ..Default::default() };
        }
        if self.blink {
            return self.blink_now(u, cfg);
        }
        if self.selected_place().is_none() {
            return Outcome { open_screen: true, ..Default::default() };
        }
        self.teleport_now(u)
    }

    /// One blink (blink mode's right-click, or the blink key in any mode).
    pub fn blink_now(&mut self, u: &User, cfg: &DisplacerConfig) -> Outcome {
        if u.creative {
            return Outcome { blink: true, ..Default::default() };
        }
        if u.on_cooldown {
            return Outcome::default();
        }
        if !self.pay_blink(false, cfg) {
            return Outcome::msg(Msg::NoFuel);
        }
        Outcome { blink: true, cooldown: cfg.blink_cooldown, ..Default::default() }
    }

    /// Teleport the user to the selected place: 1 fuel, no cooldown, no health cost.
    pub fn teleport_now(&mut self, u: &User) -> Outcome {
        let Some(t) = self.selected_place().map(|p| p.location.clone()) else { return Outcome::msg(Msg::NotSet) };
        self.teleport_to(u, t)
    }

    fn teleport_to(&mut self, u: &User, t: Location) -> Outcome {
        if !self.pay_teleport(u.creative) {
            return Outcome::msg(Msg::NoFuel);
        }
        Outcome { teleport: Some((Who::User, t)), ..Default::default() }
    }

    /// Left-click on an entity: mobs, and players who agree by sneaking; 1 fuel.
    pub fn hit_entity(&mut self, u: &User, hit: &Hit) -> Outcome {
        if *hit == Hit::Other {
            return Outcome::default();
        }
        let Some(t) = self.selected_place().map(|p| p.location.clone()) else { return Outcome::msg(Msg::NotSet) };
        if let Hit::Player { sneaking: false, .. } = hit {
            return Outcome::msg(Msg::MustAgree);
        }
        if !hit.may_go(&t) {
            return Outcome::default();
        }
        if !self.pay_teleport(u.creative) {
            return Outcome::msg(Msg::NoFuel);
        }
        let base = if matches!(hit, Hit::Living { .. }) { Outcome::msg_at(Msg::EntitySent, &t) } else { Outcome::default() };
        Outcome { teleport: Some((Who::Target, t)), ..base }
    }

    /// Select up / down keys: the previous / next entry, wrapping around.
    pub fn step_wrapping(&mut self, down: bool) {
        let n = self.places.len();
        if n > 0 {
            self.selected = if down { (self.selected + 1) % n } else { (self.selected + n - 1) % n };
        }
    }

    /// Sneak + mouse wheel: one entry up or down, stopping at the ends.
    pub fn step_clamped(&mut self, down: bool) {
        let n = self.places.len();
        if n > 0 {
            self.selected = if down { (self.selected + 1).min(n - 1) } else { self.selected.saturating_sub(1) };
        }
    }

    /// The selection readout: previous, selected and next names (neighbours wrap; blank with fewer than 2 entries).
    pub fn readout(&self) -> Option<(String, String, String)> {
        let n = self.places.len();
        let me = self.selected_place()?.name.clone();
        if n < 2 {
            return Some((String::new(), me, String::new()));
        }
        let prev = self.places[(self.selected + n - 1) % n].name.clone();
        let next = self.places[(self.selected + 1) % n].name.clone();
        Some((prev, me, next))
    }

    /// One screen / network action, checked as the server checks it (Q26): indices must exist (insert gaps
    /// 0..=len), locked entries refuse rename / delete / set here, names are cleaned and cut, adds stop at the size
    /// limit. `here` is the sender's place. A teleport's outcome is returned for the game to carry out.
    pub fn apply(&mut self, action: &Action, u: &User, cfg: &DisplacerConfig) -> Result<Outcome, ActionError> {
        let n = self.places.len();
        let ok = Ok(Outcome::default());
        match action {
            Action::Add(at) => {
                if n >= cfg.max_places {
                    return Err(ActionError::Full);
                }
                let i = match at {
                    AddAt::Top => 0,
                    AddAt::Bottom => n,
                    AddAt::BelowSelected => if n == 0 { 0 } else { self.selected.min(n - 1) + 1 },
                };
                let name = clean_name(&default_name(&u.here), cfg.name_max_length);
                self.places.insert(i, Place { name, location: u.here.clone(), locked: false });
                self.selected = i;
                ok
            }
            Action::Delete(i) => {
                let i = *i;
                if i >= n || self.places[i].locked {
                    return Err(ActionError::Ignored);
                }
                self.places.remove(i);
                if self.selected > i || (self.selected == i && i > 0) {
                    self.selected -= 1;
                }
                self.normalise();
                ok
            }
            Action::Rename(i, name) => {
                let p = self.places.get_mut(*i).filter(|p| !p.locked).ok_or(ActionError::Ignored)?;
                p.name = clean_name(name, cfg.name_max_length);
                ok
            }
            Action::ToggleLock(i) => {
                let p = self.places.get_mut(*i).ok_or(ActionError::Ignored)?;
                p.locked = !p.locked;
                ok
            }
            Action::SetHere(i) => {
                let p = self.places.get_mut(*i).filter(|p| !p.locked).ok_or(ActionError::Ignored)?;
                p.location = u.here.clone();
                ok
            }
            Action::Select(i) => {
                if *i >= n {
                    return Err(ActionError::Ignored);
                }
                self.selected = *i;
                ok
            }
            Action::SetBlink(on) => {
                self.blink = *on;
                ok
            }
            Action::Move { from, gap } => {
                let (from, gap) = (*from, *gap);
                if from >= n || gap > n {
                    return Err(ActionError::Ignored);
                }
                let was_selected = self.selected == from;
                let sel_name_index = self.selected;
                let entry = self.places.remove(from);
                let to = if gap > from { gap - 1 } else { gap };
                self.places.insert(to, entry);
                if was_selected {
                    self.selected = to;
                } else {
                    // Keep the same entry selected.
                    let mut s = sel_name_index;
                    if from < s {
                        s -= 1;
                    }
                    if to <= s {
                        s += 1;
                    }
                    self.selected = s.min(self.places.len() - 1);
                }
                ok
            }
            Action::TeleportTo(i) => {
                let t = self.places.get(*i).map(|p| p.location.clone()).ok_or(ActionError::Ignored)?;
                Ok(self.teleport_to(u, t))
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Blink
// ---------------------------------------------------------------------------------------------------------------

/// Where a blink's ray stopped: the block hit and the face it hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlinkHit {
    pub block: Pos,
    pub face: Dir,
}

/// The block cell a blink lands in for a hit: the cell next to the hit face.
pub fn blink_cell(hit: BlinkHit) -> Pos {
    hit.block.offset(hit.face)
}

/// Where a blink puts the player's feet. Nothing hit: the ray's end (eye + range x look). A block hit: the cell next to
/// the hit face, centred, at its bottom; for a side face with an open cell below, one block lower.
pub fn blink_destination(eye: [f64; 3], look: [f64; 3], range: f64, hit: Option<BlinkHit>, below_open: bool) -> [f64; 3] {
    match hit {
        None => [eye[0] + look[0] * range, eye[1] + look[1] * range, eye[2] + look[2] * range],
        Some(h) => {
            let c = blink_cell(h);
            let drop = h.face.axis() != Axis::Y && below_open;
            [c.x as f64 + 0.5, c.y as f64 - if drop { 1.0 } else { 0.0 }, c.z as f64 + 0.5]
        }
    }
}

/// One particle of the blink trail (10 "Visuals - blink trail").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailParticle {
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    /// Size at birth (it shrinks linearly to a third).
    pub size: f32,
    /// (r, g, b) 0..1.
    pub colour: [f32; 3],
    pub life: i32,
}

/// The 100 trail particles from the start eye position along the look direction.
pub fn blink_trail(eye: [f64; 3], look: [f64; 3], rng: &mut Rng) -> Vec<TrailParticle> {
    let gauss = |rng: &mut Rng| {
        // Box-Muller.
        let u1 = rng.f64().max(1e-12);
        let u2 = rng.f64();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    };
    (0..100)
        .map(|_| {
            let o = rng.f64();
            let s = (1.0 - o) * (1.0 - o);
            let mut pos = [0.0; 3];
            for k in 0..3 {
                pos[k] = eye[k] + look[k] * 10.0 * s + (gauss(rng) - 0.5) * o;
            }
            let f = 0.4 + 0.6 * rng.f64() as f32;
            TrailParticle {
                pos,
                velocity: [look[0] * s, look[1] * s, look[2] * s],
                size: 0.075 + 0.03 * rng.f64() as f32,
                colour: [0.9 * f, 0.3 * f, f],
                life: 30 + (rng.f64() * 2.0) as i32,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Portal
// ---------------------------------------------------------------------------------------------------------------

/// What a position holds, as the portal scan sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortalProbe {
    /// An empty block (air, cave or void air) or a portal block of this receptacle.
    Air,
    /// Charged obsidian or this receptacle.
    Frame,
    /// Anything else (water, grass, torches, other receptacles ...): breaks the frame.
    Other,
    /// In an unloaded chunk: the pass fails.
    Unloaded,
    /// Outside the world height: skipped (treated as closed).
    OutOfWorld,
}

/// A found portal: the plane's normal axis and the portal blocks (sorted).
#[derive(Clone, Debug, PartialEq)]
pub struct PortalShape {
    pub normal: Axis,
    pub blocks: Vec<Pos>,
}

/// The planes in scan order: vertical facing east-west (normal X), vertical facing north-south (normal Z),
/// horizontal (normal Y).
pub const PLANES: [Axis; 3] = [Axis::X, Axis::Z, Axis::Y];

/// The 8 start candidates around the receptacle in a plane, in a fixed order (S65).
pub fn plane_candidates(receptacle: Pos, normal: Axis) -> [Pos; 8] {
    let (a, b) = normal.plane();
    let mut out = [receptacle; 8];
    let mut k = 0;
    for j in [-1, 0, 1] {
        for i in [-1, 0, 1] {
            if i == 0 && j == 0 {
                continue;
            }
            out[k] = receptacle + a * i + b * j;
            k += 1;
        }
    }
    out
}

fn plane_steps(normal: Axis) -> [Pos; 4] {
    let (a, b) = normal.plane();
    [a, a * -1, b, b * -1]
}

/// One plane of the scan.
#[derive(Clone, Debug)]
struct PlaneScan {
    normal: Axis,
    candidates: VecDeque<Pos>,
    failed: HashSet<Pos>,
    queue: VecDeque<Pos>,
    seen: HashSet<Pos>,
    active: bool,
    exhausted: bool,
}

/// The receptacle's frame scan, run a number of steps per tick (10 "Activation" 1). Each step pops one block per
/// plane; the first plane whose pass runs out of blocks without failing wins.
#[derive(Clone, Debug)]
pub struct PortalScan {
    receptacle: Pos,
    planes: Vec<PlaneScan>,
}

/// What a scan step found.
#[derive(Clone, Debug, PartialEq)]
pub enum ScanState {
    Running,
    Found(PortalShape),
    /// Every candidate of every plane failed: the activation ends silently.
    Failed,
}

impl PortalScan {
    /// Start a scan; `probe` is asked for the candidates (only air ones start a pass).
    pub fn new(receptacle: Pos, probe: &dyn Fn(Pos) -> PortalProbe) -> Self {
        let planes = PLANES
            .iter()
            .map(|&normal| PlaneScan {
                normal,
                candidates: plane_candidates(receptacle, normal).into_iter().filter(|&c| probe(c) == PortalProbe::Air).collect(),
                failed: HashSet::new(),
                queue: VecDeque::new(),
                seen: HashSet::new(),
                active: false,
                exhausted: false,
            })
            .collect();
        PortalScan { receptacle, planes }
    }

    /// Run up to `steps` steps.
    pub fn run(&mut self, steps: usize, probe: &dyn Fn(Pos) -> PortalProbe, cfg: &DisplacerConfig) -> ScanState {
        let max_d2 = cfg.portal_max_distance as i64 * cfg.portal_max_distance as i64;
        for _ in 0..steps {
            let mut all_done = true;
            for k in 0..self.planes.len() {
                let rec = self.receptacle;
                let pl = &mut self.planes[k];
                if pl.exhausted {
                    continue;
                }
                all_done = false;
                if !pl.active {
                    let Some(c) = pl.candidates.pop_front() else {
                        pl.exhausted = true;
                        continue;
                    };
                    pl.queue = VecDeque::from([c]);
                    pl.seen = HashSet::from([c]);
                    pl.active = true;
                    if pl.failed.contains(&c) || c.dist_sq(rec) > max_d2 {
                        Self::fail(pl);
                        continue;
                    }
                }
                let Some(p) = pl.queue.pop_front() else {
                    let mut blocks: Vec<Pos> = pl.seen.iter().copied().collect();
                    blocks.sort();
                    return ScanState::Found(PortalShape { normal: pl.normal, blocks });
                };
                let mut failed = false;
                for step in plane_steps(pl.normal) {
                    let q = p + step;
                    match probe(q) {
                        PortalProbe::Frame | PortalProbe::OutOfWorld => {}
                        PortalProbe::Other | PortalProbe::Unloaded => {
                            failed = true;
                            break;
                        }
                        PortalProbe::Air => {
                            if pl.seen.contains(&q) {
                                continue;
                            }
                            if pl.failed.contains(&q) || q.dist_sq(rec) > max_d2 {
                                failed = true;
                                break;
                            }
                            pl.seen.insert(q);
                            pl.queue.push_back(q);
                            if pl.seen.len() > cfg.portal_max_area {
                                failed = true;
                                break;
                            }
                        }
                    }
                }
                if failed {
                    Self::fail(pl);
                } else if pl.queue.is_empty() {
                    let mut blocks: Vec<Pos> = pl.seen.iter().copied().collect();
                    blocks.sort();
                    return ScanState::Found(PortalShape { normal: pl.normal, blocks });
                }
            }
            if all_done {
                return ScanState::Failed;
            }
        }
        ScanState::Running
    }

    fn fail(pl: &mut PlaneScan) {
        let seen = std::mem::take(&mut pl.seen);
        pl.failed.extend(seen);
        pl.queue.clear();
        pl.active = false;
    }
}

/// Scan to the end at once (tests, and a world with nothing pending).
pub fn find_portal(receptacle: Pos, probe: &dyn Fn(Pos) -> PortalProbe, cfg: &DisplacerConfig) -> Option<PortalShape> {
    let mut s = PortalScan::new(receptacle, probe);
    loop {
        match s.run(4096, probe, cfg) {
            ScanState::Running => {}
            ScanState::Found(shape) => return Some(shape),
            ScanState::Failed => return None,
        }
    }
}

/// The build order: farthest from the middle of the area's bounding box first (edges inwards).
pub fn build_order(blocks: &[Pos]) -> Vec<Pos> {
    if blocks.is_empty() {
        return Vec::new();
    }
    let (mut lo, mut hi) = (blocks[0], blocks[0]);
    for b in blocks {
        lo = Pos::new(lo.x.min(b.x), lo.y.min(b.y), lo.z.min(b.z));
        hi = Pos::new(hi.x.max(b.x), hi.y.max(b.y), hi.z.max(b.z));
    }
    // Twice the middle, to stay in whole numbers.
    let mid2 = lo + hi;
    let d = |p: &Pos| {
        let q = *p * 2 - mid2;
        q.x as i64 * q.x as i64 + q.y as i64 * q.y as i64 + q.z as i64 * q.z as i64
    };
    let mut out = blocks.to_vec();
    out.sort_by(|a, b| d(b).cmp(&d(a)).then(a.cmp(b)));
    out
}

/// The arrival point: the lowest row with a portal block that has air or portal above it; of that row's such
/// blocks, the one closest to their middle.
pub fn arrival_point(blocks: &[Pos], open_above: &dyn Fn(Pos) -> bool) -> Option<Pos> {
    let mut rows: Vec<i32> = blocks.iter().map(|b| b.y).collect();
    rows.sort();
    rows.dedup();
    for y in rows {
        let row: Vec<Pos> = blocks.iter().copied().filter(|b| b.y == y && open_above(*b)).collect();
        if row.is_empty() {
            continue;
        }
        let n = row.len() as f64;
        let m = row.iter().fold((0.0, 0.0), |a, b| (a.0 + b.x as f64 / n, a.1 + b.z as f64 / n));
        let d = |p: &Pos| (p.x as f64 - m.0).powi(2) + (p.z as f64 - m.1).powi(2);
        return row.into_iter().min_by(|a, b| d(a).total_cmp(&d(b)).then(a.cmp(b)));
    }
    None
}

/// Whether a portal block stays: its receptacle is open (or building) and each of its four in-plane neighbours is a
/// frame block (charged obsidian, a receptacle) or another portal block.
pub fn portal_block_stays(open_or_building: bool, in_plane_neighbours_ok: [bool; 4]) -> bool {
    open_or_building && in_plane_neighbours_ok.iter().all(|&b| b)
}

/// The portal particle's spawn chance for a viewer `d` blocks from the block centre: 1 / max(1, floor(d^2 / 5)).
pub fn portal_particle_chance(d: f64) -> f64 {
    1.0 / ((d * d / 5.0).floor()).max(1.0)
}

/// The portal particle's base size at spawn: b = 0.05 + 0.007 x distance; its scale is (b + random 0..2b) x 0.1.
pub fn portal_particle_scale(d: f64, r: f64) -> f64 {
    let b = 0.05 + 0.007 * d;
    (b + r * 2.0 * b) * 0.1
}

// ---------------------------------------------------------------------------------------------------------------
// Paired and player displacers
// ---------------------------------------------------------------------------------------------------------------

/// Where a paired displacer was last seen (10 "Where a paired displacer is").
#[derive(Clone, Debug, PartialEq)]
pub enum Whereabouts {
    Carried { player: u128 },
    Ground { entity: u128, dimension: String, pos: Pos },
    Pedestal { dimension: String, pos: Pos },
    Receptacle { dimension: String, pos: Pos },
}

/// The world-wide record: own id -> (link id, last whereabouts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairedRecord {
    pub entries: HashMap<u128, (u128, Whereabouts)>,
}

impl PairedRecord {
    /// Note a sighting; true when the record changed.
    pub fn note(&mut self, own: u128, link: u128, at: Whereabouts) -> bool {
        let new = (link, at);
        if self.entries.get(&own) == Some(&new) {
            return false;
        }
        self.entries.insert(own, new);
        true
    }

    /// The partner's last whereabouts: same link id, another own id.
    pub fn partner(&self, link: u128, own: u128) -> Option<&Whereabouts> {
        let mut best: Option<(u128, &Whereabouts)> = None;
        for (id, (l, w)) in &self.entries {
            if *l == link && *id != own && best.is_none_or(|(b, _)| *id < b) {
                best = Some((*id, w));
            }
        }
        best.map(|(_, w)| w)
    }
}

/// A paired displacer's identity on the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairedId {
    pub link: u128,
    pub own: u128,
}

/// The two items an unbound pair turns into: a shared new link id and an own id each.
pub fn new_pair(rng: &mut Rng) -> (PairedId, PairedId) {
    let mut id = || (rng.next_u64() as u128) << 64 | rng.next_u64() as u128;
    let link = id();
    let a = id();
    let mut b = id();
    if b == a {
        b ^= 1;
    }
    (PairedId { link, own: a }, PairedId { link, own: b })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> Location {
        Location::new(10.5, 64.0, -3.5, 90.0, 10.0, "minecraft:overworld")
    }

    fn user() -> User {
        User { here: here(), health: 20.0, creative: false, sneaking: false, on_cooldown: false }
    }

    fn sneaking() -> User {
        User { sneaking: true, ..user() }
    }

    fn cow() -> Hit {
        Hit::Living { dimension: "minecraft:overworld".into(), can_change_dimension: true }
    }

    fn player(sneaking: bool) -> Hit {
        Hit::Player { dimension: "minecraft:overworld".into(), sneaking }
    }

    /// T-DSP-1 (Q23): a set displacer stays bound; sneak + use only says "already bound".
    #[test]
    fn t_dsp_1_no_reset() {
        let mut d = Displacer::default();
        assert!(!d.glows());
        let o = d.use_item(&sneaking());
        assert_eq!((o.message, o.place), (Some(Msg::Bound), Some(here())));
        assert_eq!(Msg::Bound.colour(), Colour::Green);
        assert!(d.glows());
        let first = d.target.clone();
        let mut elsewhere = sneaking();
        elsewhere.here = Location::new(0.0, 100.0, 0.0, 0.0, 0.0, "minecraft:the_nether");
        let o = d.use_item(&elsewhere);
        assert_eq!(o, Outcome::msg(Msg::AlreadyBound));
        assert_eq!(Msg::AlreadyBound.colour(), Colour::Red);
        assert_eq!(d.target, first);
    }

    /// T-DSP-2 (Q23): an unset displacer left-clicking a cow: "not set", the cow stays.
    #[test]
    fn t_dsp_2_unset_hit() {
        let mut d = Displacer::default();
        let o = d.hit_entity(&user(), &cow());
        assert_eq!(o.message, Some(Msg::NotSet));
        assert_eq!(o.teleport, None);
        assert_eq!(d.damage, 0);
    }

    #[test]
    fn readable_place() {
        let l = Location::new(-0.5, 64.9, 12.2, 0.0, 0.0, "minecraft:overworld");
        assert_eq!(place_text(&l, false), "X: -1, Y: 64, Z: 12, overworld");
        assert_eq!(place_text(&l, true), "X: -1, Y: 64, Z: 12, minecraft:overworld");
        assert_eq!(default_name(&l), "-1 64 12");
        assert_eq!(clean_name("a\u{7}b", 64), "ab");
        assert_eq!(clean_name(&"x".repeat(70), 64).len(), 64);
    }

    #[test]
    fn basic_teleports() {
        let mut d = Displacer { target: Some(here()), damage: 0 };
        let o = d.use_item(&user());
        assert_eq!(o.teleport, Some((Who::User, here())));
        assert_eq!((o.health_cost, o.cooldown, o.broken, d.damage), (2.0, 20, false, 1));
        // Cooldown: nothing.
        assert_eq!(d.use_item(&User { on_cooldown: true, ..user() }), Outcome::default());
        // Health must be above 2 (survival); creative pays no health but still uses a charge.
        assert_eq!(d.use_item(&User { health: 2.0, ..user() }).message, Some(Msg::HealthTooLow));
        let o = d.use_item(&User { health: 1.0, creative: true, ..user() });
        assert_eq!((o.health_cost, d.damage), (0.0, 2));
        assert!(o.teleport.is_some());
        // Entities: mobs move with a green "sent" line, players get the advanced-displacer message, others nothing.
        let o = d.hit_entity(&user(), &cow());
        assert_eq!(o.teleport, Some((Who::Target, here())));
        assert_eq!((o.message, o.cooldown, d.damage), (Some(Msg::EntitySent), 20, 3));
        let o = d.hit_entity(&user(), &player(true));
        assert_eq!((o.message, o.teleport), (Some(Msg::PlayersNeedAdvanced), None));
        assert_eq!(d.hit_entity(&user(), &Hit::Other), Outcome::default());
        // A mob that cannot change dimension is not moved to another one; nothing during the cooldown.
        let stuck = Hit::Living { dimension: "minecraft:the_end".into(), can_change_dimension: false };
        assert_eq!(d.hit_entity(&user(), &stuck).teleport, None);
        assert_eq!(d.hit_entity(&User { on_cooldown: true, ..user() }, &cow()), Outcome::default());
        assert_eq!(d.damage, 3);
        // The 31st use breaks it; the tooltip counts 31 - damage.
        d.damage = 30;
        assert_eq!(d.uses_left(), 1);
        assert!(d.use_item(&user()).broken);
        // Unset right-click: "not set".
        assert_eq!(Displacer::default().use_item(&user()).message, Some(Msg::NotSet));
    }

    fn adv_with(names: &[&str]) -> AdvancedDisplacer {
        let mut a = AdvancedDisplacer::default();
        for (i, n) in names.iter().enumerate() {
            a.places.push(Place { name: n.to_string(), location: Location::at(i as f64, 64.0, 0.0, "minecraft:overworld"), locked: false });
        }
        a
    }

    #[test]
    fn advanced_actions() {
        let c = DisplacerConfig::default();
        let mut a = AdvancedDisplacer::default();
        // No place selected, blink off: right-click opens the screen; sneak always does.
        assert!(a.use_item(&user(), &c).open_screen);
        assert!(a.use_item(&sneaking(), &c).open_screen);
        assert!(!a.glows());
        // Add below selected on an empty list; the new entry is selected and named "x y z".
        a.apply(&Action::Add(AddAt::BelowSelected), &user(), &c).unwrap();
        assert_eq!((a.selected, a.places[0].name.as_str(), a.places[0].locked), (0, "10 64 -4", false));
        assert!(a.glows());
        a.apply(&Action::Add(AddAt::Top), &user(), &c).unwrap();
        assert_eq!(a.selected, 0);
        a.apply(&Action::Add(AddAt::Bottom), &user(), &c).unwrap();
        assert_eq!(a.selected, 2);
        a.apply(&Action::Select(0), &user(), &c).unwrap();
        a.apply(&Action::Add(AddAt::BelowSelected), &user(), &c).unwrap();
        assert_eq!((a.selected, a.places.len()), (1, 4));
        // Bad indices are ignored.
        assert_eq!(a.apply(&Action::Select(4), &user(), &c), Err(ActionError::Ignored));
        assert_eq!(a.apply(&Action::Move { from: 0, gap: 5 }, &user(), &c), Err(ActionError::Ignored));
        // Rename cleans and cuts; locked entries refuse rename, delete and set here.
        a.apply(&Action::Rename(1, "Home\n".into()), &user(), &c).unwrap();
        assert_eq!(a.places[1].name, "Home");
        a.apply(&Action::ToggleLock(1), &user(), &c).unwrap();
        for act in [Action::Rename(1, "x".into()), Action::Delete(1), Action::SetHere(1)] {
            assert_eq!(a.apply(&act, &user(), &c), Err(ActionError::Ignored));
        }
        a.apply(&Action::ToggleLock(1), &user(), &c).unwrap();
        // Set here moves the entry to the sender's place.
        a.places[1].location = Location::at(0.0, 0.0, 0.0, "minecraft:the_end");
        a.apply(&Action::SetHere(1), &user(), &c).unwrap();
        assert_eq!(a.places[1].location, here());
        // The list limit.
        let small = DisplacerConfig { max_places: 4, ..c.clone() };
        assert_eq!(a.apply(&Action::Add(AddAt::Top), &user(), &small), Err(ActionError::Full));
        assert_eq!(a.places.len(), 4);
    }

    #[test]
    fn delete_and_move_keep_the_selection() {
        let c = DisplacerConfig::default();
        let mut a = adv_with(&["a", "b", "c", "d"]);
        a.selected = 2;
        // Deleting one above: the selected entry stays selected (index shifts).
        a.apply(&Action::Delete(0), &user(), &c).unwrap();
        assert_eq!((a.selected, a.places[a.selected].name.as_str()), (1, "c"));
        // Deleting the selected one: the entry above becomes selected.
        a.apply(&Action::Delete(1), &user(), &c).unwrap();
        assert_eq!((a.selected, a.places[a.selected].name.as_str()), (0, "b"));
        a.apply(&Action::Delete(0), &user(), &c).unwrap();
        assert_eq!((a.selected, a.places[0].name.as_str()), (0, "d"));
        // Move: a gap below the old place counts one less after removal.
        let mut a = adv_with(&["a", "b", "c", "d"]);
        a.selected = 0;
        a.apply(&Action::Move { from: 0, gap: 3 }, &user(), &c).unwrap();
        let names: Vec<&str> = a.places.iter().map(|p| p.name.as_str()).collect();
        assert_eq!((names, a.selected), (vec!["b", "c", "a", "d"], 2));
        a.apply(&Action::Move { from: 2, gap: 0 }, &user(), &c).unwrap();
        let names: Vec<&str> = a.places.iter().map(|p| p.name.as_str()).collect();
        assert_eq!((names, a.selected), (vec!["a", "b", "c", "d"], 0));
        // Selection steps: keys wrap, the wheel stops at the ends.
        a.step_wrapping(false);
        assert_eq!(a.selected, 3);
        a.step_clamped(true);
        assert_eq!(a.selected, 3);
        a.step_clamped(false);
        assert_eq!(a.selected, 2);
        assert_eq!(a.readout(), Some(("b".into(), "c".into(), "d".into())));
    }

    #[test]
    fn advanced_teleports_and_sends() {
        let c = DisplacerConfig::default();
        let mut a = adv_with(&["a", "b"]);
        assert_eq!(a.add_fuel(1000, &c), 1000);
        assert_eq!(a.add_fuel(64, &c), 24);
        assert_eq!((a.fuel, a.fuel_wanted(0, &c), a.fuel_wanted(16, &c)), (1024, 0, 0));
        a.fuel = 1000;
        assert_eq!((a.fuel_wanted(0, &c), a.fuel_wanted(16, &c), a.fuel_wanted(1, &c)), (24, 16, 1));
        a.fuel = 3;
        // Right-click teleport: 1 fuel, no cooldown, no health cost.
        let o = a.use_item(&user(), &c);
        assert_eq!(o.teleport, Some((Who::User, a.places[0].location.clone())));
        assert_eq!((a.fuel, o.cooldown, o.health_cost), (2, 0, 0.0));
        // Teleport to an entry from the screen: the selection does not change.
        let o = a.apply(&Action::TeleportTo(1), &user(), &c).unwrap();
        assert_eq!((o.teleport.map(|t| t.1.x), a.selected, a.fuel), (Some(1.0), 0, 1));
        // Players must agree by sneaking; mobs get the green line; others nothing (no fuel used).
        assert_eq!(a.hit_entity(&user(), &player(false)).message, Some(Msg::MustAgree));
        assert_eq!(Msg::MustAgree.colour(), Colour::White);
        assert_eq!(a.hit_entity(&user(), &Hit::Other), Outcome::default());
        let stuck = Hit::Living { dimension: "minecraft:the_end".into(), can_change_dimension: false };
        assert_eq!(a.hit_entity(&user(), &stuck), Outcome::default());
        assert_eq!(a.fuel, 1);
        let o = a.hit_entity(&user(), &player(true));
        assert_eq!((o.message, o.teleport.is_some(), a.fuel), (None, true, 0));
        assert_eq!(a.hit_entity(&user(), &cow()).message, Some(Msg::NoFuel));
        // Creative pays nothing.
        assert!(a.hit_entity(&User { creative: true, ..user() }, &cow()).teleport.is_some());
        // No place selected: "not set".
        let mut empty = AdvancedDisplacer::default();
        assert_eq!(empty.hit_entity(&user(), &cow()).message, Some(Msg::NotSet));
        assert_eq!(empty.teleport_now(&user()).message, Some(Msg::NotSet));
    }

    /// Q37: a pearl buys `blinksPerPearl` blinks, the counter is kept on the item.
    #[test]
    fn blink_counter() {
        let c = DisplacerConfig::default();
        let mut a = AdvancedDisplacer { fuel: 2, blink: true, ..Default::default() };
        let o = a.use_item(&user(), &c);
        assert!(o.blink);
        assert_eq!((o.cooldown, a.fuel, a.blink_counter, a.fuel_numbers()), (5, 1, 3, (1, Some(3))));
        for _ in 0..3 {
            assert!(a.use_item(&user(), &c).blink);
        }
        assert_eq!((a.fuel, a.blink_counter, a.fuel_numbers()), (1, 0, (1, None)));
        for _ in 0..4 {
            assert!(a.blink_now(&user(), &c).blink);
        }
        assert_eq!(a.fuel, 0);
        assert_eq!(a.use_item(&user(), &c).message, Some(Msg::NoFuel));
        // Creative: free and no cooldown; the cooldown blocks a survival blink.
        let o = a.blink_now(&User { creative: true, ..user() }, &c);
        assert_eq!((o.blink, o.cooldown, a.fuel), (true, 0, 0));
        a.fuel = 5;
        assert_eq!(a.blink_now(&User { on_cooldown: true, ..user() }, &c), Outcome::default());
        // One blink per pearl when set to 1.
        let one = DisplacerConfig { blinks_per_pearl: 1, ..c.clone() };
        a.blink_now(&user(), &one);
        assert_eq!((a.fuel, a.blink_counter), (4, 0));
    }

    #[test]
    fn blink_landing() {
        let c = DisplacerConfig::default();
        // Nothing hit: the feet go to the ray's end.
        assert_eq!(blink_destination([0.0, 65.5, 0.0], [1.0, 0.0, 0.0], c.blink_range, None, false), [32.0, 65.5, 0.0]);
        // A wall hit at head height with an open cell below: one block lower, centred.
        let wall = BlinkHit { block: Pos::new(10, 65, 0), face: Dir::West };
        assert_eq!(blink_cell(wall), Pos::new(9, 65, 0));
        assert_eq!(blink_destination([0.0, 65.5, 0.0], [1.0, 0.0, 0.0], 32.0, Some(wall), true), [9.5, 64.0, 0.5]);
        assert_eq!(blink_destination([0.0, 65.5, 0.0], [1.0, 0.0, 0.0], 32.0, Some(wall), false), [9.5, 65.0, 0.5]);
        // A floor hit: on top of it, no drop.
        let floor = BlinkHit { block: Pos::new(3, 60, 3), face: Dir::Up };
        assert_eq!(blink_destination([0.0, 65.5, 0.0], [0.5, -0.8, 0.5], 32.0, Some(floor), true), [3.5, 61.0, 3.5]);
        // The trail: 100 violet particles living 30-31 ticks.
        let t = blink_trail([0.0, 65.0, 0.0], [1.0, 0.0, 0.0], &mut Rng(7));
        assert_eq!(t.len(), 100);
        assert!(t.iter().all(|p| (30..=31).contains(&p.life) && p.size >= 0.075 && p.size <= 0.105 && p.colour[2] >= p.colour[0]));
    }

    fn frame_world(frame: HashSet<Pos>, receptacle: Pos, open_box: (Pos, Pos)) -> impl Fn(Pos) -> PortalProbe {
        move |p: Pos| {
            if p == receptacle || frame.contains(&p) {
                PortalProbe::Frame
            } else if p.x >= open_box.0.x && p.x <= open_box.1.x && p.y >= open_box.0.y && p.y <= open_box.1.y && p.z >= open_box.0.z && p.z <= open_box.1.z {
                PortalProbe::Air
            } else {
                PortalProbe::Other
            }
        }
    }

    fn rect_frame() -> (HashSet<Pos>, Pos) {
        // A 3 wide x 4 tall opening in the X-Y plane (z = 0), framed by charged obsidian, receptacle in the bottom.
        let mut frame = HashSet::new();
        for x in -1..=3 {
            frame.insert(Pos::new(x, -1, 0));
            frame.insert(Pos::new(x, 4, 0));
        }
        for y in -1..=4 {
            frame.insert(Pos::new(-1, y, 0));
            frame.insert(Pos::new(3, y, 0));
        }
        let rec = Pos::new(1, -1, 0);
        frame.remove(&rec);
        (frame, rec)
    }

    #[test]
    fn portal_frame() {
        let c = DisplacerConfig::default();
        let (frame, rec) = rect_frame();
        // Air everywhere around (the scan must stay in the plane).
        let world = frame_world(frame.clone(), rec, (Pos::new(-50, -50, -50), Pos::new(50, 50, 50)));
        let s = find_portal(rec, &world, &c).expect("portal");
        assert_eq!(s.normal, Axis::Z);
        assert_eq!(s.blocks.len(), 12);
        assert!(s.blocks.iter().all(|p| p.z == 0 && (0..=2).contains(&p.x) && (0..=3).contains(&p.y)));
        // A gap in the frame: the fill runs into the open world and hits non-frame blocks at the box edge.
        let mut broken = frame.clone();
        broken.remove(&Pos::new(3, 2, 0));
        let world = frame_world(broken, rec, (Pos::new(-50, -50, -50), Pos::new(50, 50, 50)));
        assert_eq!(find_portal(rec, &world, &c), None);
        // Too large for the area limit; too far from the receptacle.
        let small = DisplacerConfig { portal_max_area: 11, ..c.clone() };
        let world = frame_world(frame.clone(), rec, (Pos::new(-50, -50, -50), Pos::new(50, 50, 50)));
        assert_eq!(find_portal(rec, &world, &small), None);
        let near = DisplacerConfig { portal_max_distance: 3, ..c.clone() };
        assert_eq!(find_portal(rec, &world, &near), None);
        // An unloaded block on the way fails the pass.
        let unloaded = |p: Pos| if p == Pos::new(1, 3, 0) { PortalProbe::Unloaded } else { world(p) };
        assert_eq!(find_portal(rec, &unloaded, &c), None);
        // Run a few steps a tick: still running, then found.
        let mut scan = PortalScan::new(rec, &world);
        assert_eq!(scan.run(2, &world, &c), ScanState::Running);
        // Later ticks finish it (a pass may span several ticks).
        let mut state = ScanState::Running;
        for _ in 0..1000 {
            state = scan.run(SCAN_STEPS_PER_TICK, &world, &c);
            if state != ScanState::Running {
                break;
            }
        }
        assert!(matches!(state, ScanState::Found(_)), "{state:?}");
    }

    #[test]
    fn portal_any_shape_and_horizontal() {
        let c = DisplacerConfig::default();
        // An L-shaped floor portal (normal Y) at y = 0, framed by charged obsidian; solid below and above.
        let open: HashSet<Pos> = [(0, 0), (1, 0), (2, 0), (0, 1), (0, 2)].iter().map(|&(x, z)| Pos::new(x, 0, z)).collect();
        let rec = Pos::new(-1, 0, 0);
        let world = move |p: Pos| {
            if open.contains(&p) {
                PortalProbe::Air
            } else if p.y == 0 {
                PortalProbe::Frame
            } else {
                PortalProbe::Other
            }
        };
        let s = find_portal(rec, &world, &c).expect("floor portal");
        assert_eq!((s.normal, s.blocks.len()), (Axis::Y, 5));
        // Build order: farthest from the bounding box middle first.
        let order = build_order(&s.blocks);
        assert_eq!(order.len(), 5);
        assert!(order[3..].contains(&Pos::new(1, 0, 0)) && order[3..].contains(&Pos::new(0, 0, 1)));
        // Arrival: the lowest row with an open block above, closest to their middle.
        let (frame, rec) = rect_frame();
        let world = frame_world(frame, rec, (Pos::new(-50, -50, -50), Pos::new(50, 50, 50)));
        let s = find_portal(rec, &world, &c).unwrap();
        let set: HashSet<Pos> = s.blocks.iter().copied().collect();
        let a = arrival_point(&s.blocks, &|b| set.contains(&b.offset(Dir::Up)) || world(b.offset(Dir::Up)) == PortalProbe::Air);
        assert_eq!(a, Some(Pos::new(1, 0, 0)));
        assert_eq!(Location::block(Pos::new(1, 0, 0), "minecraft:overworld"), Location::at(1.5, 0.25, 0.5, "minecraft:overworld"));
        assert!(portal_block_stays(true, [true; 4]));
        assert!(!portal_block_stays(true, [true, false, true, true]));
        assert!(!portal_block_stays(false, [true; 4]));
        assert_eq!(portal_particle_chance(2.0), 1.0);
        assert_eq!(portal_particle_chance(10.0), 1.0 / 20.0);
        assert!((portal_particle_scale(0.0, 0.0) - 0.005).abs() < 1e-12);
    }

    #[test]
    fn paired_partner() {
        let (a, b) = new_pair(&mut Rng(42));
        assert_eq!(a.link, b.link);
        assert_ne!(a.own, b.own);
        let mut r = PairedRecord::default();
        assert!(r.note(a.own, a.link, Whereabouts::Carried { player: 7 }));
        assert!(!r.note(a.own, a.link, Whereabouts::Carried { player: 7 }));
        // Alone: no partner.
        assert_eq!(r.partner(a.link, a.own), None);
        let ped = Whereabouts::Pedestal { dimension: "minecraft:overworld".into(), pos: Pos::new(1, 2, 3) };
        r.note(b.own, b.link, ped.clone());
        assert_eq!(r.partner(a.link, a.own), Some(&ped));
        assert_eq!(r.partner(b.link, b.own), Some(&Whereabouts::Carried { player: 7 }));
        // Another pair's entries never match.
        let (c, _) = new_pair(&mut Rng(43));
        assert_eq!(r.partner(c.link, c.own), None);
    }
}
