//! Eggs and the incubator (SPECS §3.21): the incubator (`creature:incubator`), a machine hatching the eggs the series'
//! creatures lay (the library's laying, `growth`). Like the glass jar, it is active only when a mod lays eggs: a mod
//! registers its egg (`register`), and without one the creative tab leaves it out (`used`) and its recipe (conditional on
//! those mods) isn't there.
//!
//! - **Its block entity** (type `creature:incubator`, `Machine`) holds two slots, the egg (0) and the fuel (1), and saves
//!   its setting, its real temperature, the fuel burning, the egg's progress and its suffering (`nbt`). Its server tick
//!   (`tick`) burns the fuel while the setting is above the room's, moves the temperature a degree a second toward the
//!   setting (or the room's), hatches the egg at a rate set by how near the temperature is to the egg's own, and breaks
//!   one left too long at a wrong one. Broken, the block spills its slots (the game's own, for a container). The egg in
//!   it is drawn under its dome (`draw_egg`), its id sent to clients when it changes (`SHOWN`).
//! - **Its menu** (`creature:incubator`, `data/creature/sunrise/menu/incubator.json`) opens on a right-click: the egg's
//!   and the fuel's slots, the data slots below (`Data`) for the screen, and four buttons setting the temperature, heard
//!   by `menu_button`. Its screen (`Panel`) draws the fuel's and the hatching's bars, a gauge of marks from blue to red lit
//!   up to the real temperature, the setting marked on it, the buttons and the egg's state; never the egg's own warmth,
//!   for the player to find.
//! - **Slots**: an egg goes only into the egg's slot, one at a time; the fuel's slot takes anything else, burning what a
//!   furnace burns (the screen's part's `menu_slot_rules`).
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent, BlockPart, ClientHost, Compound, Host,
    InteractionResult, ItemStack, LevelSide, MenuButtonEvent, MenuContainer, MenuPart, MenuSlotRulesEvent,
    ModContainer, ParticleOptions, Registrar, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenSlot,
    ScreenTooltipEvent, ServerHost, SoundSource, Tag, UseWithoutItemEvent,
};

use crate::growth::Breeding;
use crate::sync::Locked;

/// The incubator's block and item.
pub const ITEM: &str = "creature:incubator";
/// Its menu type.
const MENU: &str = "creature:incubator";

/// An egg the incubator hatches: its item, its creature's breeding (the young one it hatches into), the temperature it
/// hatches best at (0 to 150), how long it takes there (ticks), and the bestiary fact the players near learn when it
/// hatches.
pub struct Egg {
    pub item: &'static str,
    pub breeding: &'static Breeding,
    pub warmth: i32,
    pub hatch: i32,
    pub fact: Option<&'static str>,
}

impl Egg {
    /// Its neutral values, for a mod's literal to end with (`..Egg::DEFAULT`).
    pub const DEFAULT: Egg = Egg {
        item: "",
        breeding: &Breeding::DEFAULT,
        warmth: 40,
        hatch: 12_000,
        fact: None,
    };
}

/// The eggs the mods registered.
static EGGS: Mutex<Vec<&'static Egg>> = Mutex::new(Vec::new());

/// From a mod's `register`: its creature lays `egg`, which the incubator hatches.
pub fn register(egg: &'static Egg) {
    let mut all = EGGS.locked();
    if !all.iter().any(|e| e.item == egg.item) {
        all.push(egg);
    }
}

/// Whether a mod lays eggs: the creative tab shows the incubator only then.
pub fn used() -> bool {
    !EGGS.locked().is_empty()
}

/// The egg of item `item`, if a mod registered it.
fn egg(item: &str) -> Option<&'static Egg> {
    EGGS.locked().iter().copied().find(|e| e.item == item)
}

/// The temperature of its surroundings, which it falls back to unheated.
const ROOM: f32 = 20.0;
/// The highest setting.
const MAX: i32 = 150;
/// How fast its temperature moves (degrees a tick: one a second).
const DRIFT: f32 = 1.0 / 20.0;
/// How far from its warmth an egg no longer grows (degrees), and suffers (degrees).
const COLD_BY: f32 = 25.0;
const SUFFERS_BY: f32 = 15.0;
/// How long an egg suffers before it breaks (ticks: 2 minutes).
const BREAKS_AFTER: i32 = 2_400;
/// The egg's and the fuel's slot.
const EGG_SLOT: usize = 0;
const FUEL_SLOT: usize = 1;

/// What its menu shows (data slots, 16-bit on the wire): the setting, the real temperature (tenths of a degree), the
/// fuel left, the hatching progress and the egg's suffering (thousandths), the egg's warmth (-1 without an egg).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Data {
    setting: i32,
    heat: i32,
    fuel: i32,
    progress: i32,
    stress: i32,
    warmth: i32,
}

impl Data {
    fn to_slots(self) -> Vec<i32> {
        vec![
            self.setting,
            self.heat,
            self.fuel,
            self.progress,
            self.stress,
            self.warmth,
        ]
    }

    fn from_slots(data: &[i32]) -> Data {
        let at = |i: usize| data.get(i).copied().unwrap_or(0);
        Data {
            setting: at(0),
            heat: at(1),
            fuel: at(2),
            progress: at(3),
            stress: at(4),
            warmth: if data.len() > 5 { at(5) } else { -1 },
        }
    }
}

/// What it saves (its block entity's `nbt`).
#[derive(Clone, Debug, PartialEq)]
struct State {
    /// The temperature set (0 to 150).
    setting: i32,
    /// Its real temperature.
    heat: f32,
    /// What is left of the fuel burning and what it had, in hundredths of a furnace's ticks (it burns `setting` a tick).
    fuel: i32,
    fuel_max: i32,
    /// The egg's progress toward hatching (ticks at its warmth) and its suffering (ticks).
    progress: f32,
    stress: i32,
    /// The level it stands in and the player who last set it (from its buttons).
    dimension: Option<String>,
    keeper: Option<[i32; 4]>,
}

impl State {
    fn read(nbt: &Compound) -> State {
        let int = |k: &str| match nbt.get(&k.into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        };
        let float = |k: &str| match nbt.get(&k.into()) {
            Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
            _ => None,
        };
        State {
            setting: int("Setting").unwrap_or(0).clamp(0, MAX),
            heat: float("Heat").unwrap_or(ROOM),
            fuel: int("Fuel").unwrap_or(0).max(0),
            fuel_max: int("FuelMax").unwrap_or(0).max(0),
            progress: float("Progress").unwrap_or(0.0),
            stress: int("Stress").unwrap_or(0),
            dimension: match nbt.get(&"Dimension".into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            },
            keeper: match nbt.get(&"Keeper".into()) {
                Some(Tag::IntArray(a)) if a.len() == 4 => Some([a[0], a[1], a[2], a[3]]),
                _ => None,
            },
        }
    }

    fn write(&self, nbt: &mut Compound) {
        nbt.insert("Setting".into(), Tag::Int(self.setting));
        nbt.insert("Heat".into(), Tag::Float(self.heat.to_bits()));
        nbt.insert("Fuel".into(), Tag::Int(self.fuel));
        nbt.insert("FuelMax".into(), Tag::Int(self.fuel_max));
        nbt.insert("Progress".into(), Tag::Float(self.progress.to_bits()));
        nbt.insert("Stress".into(), Tag::Int(self.stress));
        if let Some(d) = &self.dimension {
            nbt.insert("Dimension".into(), Tag::String(d.as_str().into()));
        }
        if let Some(k) = self.keeper {
            nbt.insert("Keeper".into(), Tag::IntArray(k.to_vec()));
        }
    }

    /// Whether it burns fuel: set above the room's temperature.
    fn wants_fuel(&self) -> bool {
        self.setting as f32 > ROOM
    }

    /// One tick of heat: the fuel burning (`setting` hundredths a tick), the temperature toward the setting while it
    /// burns, toward the room's otherwise. A new fuel is asked of `refuel` (its furnace ticks) when the last is out.
    fn heat_tick(&mut self, refuel: impl FnOnce() -> Option<i32>) {
        if self.wants_fuel()
            && self.fuel <= 0
            && let Some(ticks) = refuel()
        {
            self.fuel = ticks.saturating_mul(100);
            self.fuel_max = self.fuel;
        }
        let lit = self.wants_fuel() && self.fuel > 0;
        if lit {
            self.fuel = (self.fuel - self.setting).max(0);
        }
        let target = if lit { self.setting as f32 } else { ROOM };
        self.heat += (target - self.heat).clamp(-DRIFT, DRIFT);
    }

    /// One tick of an egg of warmth `warmth`: it grows by how near the temperature is, suffers far from it (and gets
    /// over it nearer).
    fn egg_tick(&mut self, warmth: i32) {
        let off = (self.heat - warmth as f32).abs();
        self.progress += (1.0 - off / COLD_BY).max(0.0);
        if off > SUFFERS_BY {
            self.stress += 1;
        } else {
            self.stress = (self.stress - 1).max(0);
        }
    }

    fn data(&self, egg: Option<&Egg>) -> Data {
        let thousandths = |part: f32, whole: f32| {
            if whole <= 0.0 {
                0
            } else {
                ((part / whole).clamp(0.0, 1.0) * 1000.0) as i32
            }
        };
        Data {
            setting: self.setting,
            heat: (self.heat * 10.0).round() as i32,
            fuel: thousandths(self.fuel as f32, self.fuel_max as f32),
            progress: egg.map_or(0, |e| thousandths(self.progress, e.hatch as f32)),
            stress: egg.map_or(0, |_| thousandths(self.stress as f32, BREAKS_AFTER as f32)),
            warmth: egg.map_or(-1, |e| e.warmth),
        }
    }
}

/// What a tick leaves to do with the world once the block entity is back.
enum Outcome {
    Hatched(&'static Egg, Option<[i32; 4]>),
    Broke,
}

/// The incubator's block entity: its tick, its buttons.
struct Machine;

#[mod_api::sunrise_part]
impl BlockPart for Machine {
    /// A right-click opens its menu: a container's menu doesn't open by itself (sunrise-org/sunrise#7853,
    /// docs/SUNRISE-ISSUES.md). Opened this way, it has the block entity's slots.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let opened = host
            .block_entity(level, click.pos)
            .is_some_and(|entity| player.open_menu(host, entity) == Ok(true));
        Some(if opened {
            InteractionResult::Success
        } else {
            InteractionResult::Fail
        })
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Machine {
    fn block_entity(&self, _: LevelSide, _: &mut mod_api::BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        // Always said, empty for none: a client merges what it gets into its copy, so a key left out would keep the
        // egg it was last told of (one hatched or taken out).
        let shown = event
            .entity
            .nbt
            .get(&SHOWN.into())
            .cloned()
            .unwrap_or_else(|| Tag::String("".into()));
        Some([(SHOWN.into(), shown)].into())
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        draw_egg(&event.entity.nbt, &mut *event.draw);
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tick(host, event);
    }

    /// A temperature button (`BUTTONS`, by `Panel`'s ids): the setting changes; the level and the player are remembered (where an
    /// egg hatches, whose friend a wild one's chick is).
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some(step) = BUTTONS.get(event.context.id as usize).map(|b| b.step) else {
            return;
        };
        let entity = &mut event.entity;
        let mut state = State::read(&entity.nbt);
        state.setting = (state.setting + step).clamp(0, MAX);
        let player = host.player(event.context.player);
        if let Some(dimension) = player.and_then(|p| p.dimension(&*host)) {
            state.dimension = Some(dimension.to_string());
        }
        state.keeper = Some(crate::friend::ints(event.context.player));
        state.write(&mut entity.nbt);
        let egg = egg_in(&*host, &entity.items);
        entity.data = state.data(egg).to_slots();
    }
}

/// The registered egg in slot `EGG_SLOT` of `items`, if there is one.
fn egg_in(host: &dyn Host, items: &[Option<ItemStack>]) -> Option<&'static Egg> {
    let stack = items.get(EGG_SLOT)?.as_ref()?;
    egg(&crate::hand::id(host, stack))
}

/// The owner an egg item carries (`minecraft:custom_data`: `creature: {friend}`, as a glass jar's).
fn owner_of(stack: &ItemStack) -> Option<[i32; 4]> {
    let Some(Tag::Compound(custom)) = stack.components()?.as_nbt().get(&"minecraft:custom_data".into()) else {
        return None;
    };
    let Some(Tag::Compound(data)) = custom.get(&crate::jar::DATA.into()) else {
        return None;
    };
    match data.get(&"friend".into()) {
        Some(Tag::IntArray(a)) if a.len() == 4 => Some([a[0], a[1], a[2], a[3]]),
        _ => None,
    }
}

/// A server tick of an incubator (SPECS §3.21).
fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let pos = event.pos;
    let entity = &mut event.entity;
    let mut state = State::read(&entity.nbt);
    if entity.items.len() <= FUEL_SLOT {
        entity.items.resize(FUEL_SLOT + 1, None);
    }
    let fuel_stack = entity.items[FUEL_SLOT].clone();
    let mut used_fuel = None;
    state.heat_tick(|| {
        let stack = fuel_stack?;
        let ticks = host.item_burn_time(stack.item()).filter(|t| *t > 0)?;
        used_fuel = Some(stack);
        Some(ticks)
    });
    if let Some(stack) = used_fuel {
        entity.items[FUEL_SLOT] = burnt(&*host, stack);
    }
    let egg = egg_in(&*host, &entity.items);
    let mut outcome = None;
    match egg {
        Some(e) => {
            state.egg_tick(e.warmth);
            if state.stress >= BREAKS_AFTER {
                outcome = Some(Outcome::Broke);
            } else if state.progress >= e.hatch as f32 {
                let owner = entity.items[EGG_SLOT].as_ref().and_then(owner_of);
                outcome = Some(Outcome::Hatched(e, owner.or(state.keeper)));
            }
        }
        None => {
            state.progress = 0.0;
            state.stress = 0;
        }
    }
    // A hatching waits for its level to be known (a button pressed, or a player near).
    let dimension = state.dimension.clone().or_else(|| dimension_of(&*host, pos));
    if outcome.is_some() && dimension.is_none() {
        outcome = None;
    }
    if outcome.is_some() {
        entity.items[EGG_SLOT] = None;
        state.progress = 0.0;
        state.stress = 0;
    }
    state.write(&mut entity.nbt);
    entity.data = state.data(egg_in(&*host, &entity.items)).to_slots();
    // The egg shown under the dome: its clients are told when it changes.
    let shown = entity.items[EGG_SLOT].as_ref().map(|s| crate::hand::id(&*host, s));
    let was = match entity.nbt.get(&SHOWN.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    if shown != was {
        match &shown {
            Some(id) => entity.nbt.insert(SHOWN.into(), Tag::String(id.as_str().into())),
            None => entity.nbt.remove(&SHOWN.into()),
        };
        host.block_entity_sync(pos);
    }
    if let (Some(outcome), Some(dimension)) = (outcome, dimension) {
        finish(host, &dimension, pos, outcome);
    }
}

/// The key of the egg shown under its dome, in its saved data and in what its clients get.
const SHOWN: &str = "Shown";

/// The egg under the dome, standing on the hay: a small rounded egg of stacked boxes, widest a little under its middle
/// (block texels, `EGG_SHAPE`), coloured with the middle of its item's picture (`<mod>:item/<egg>`, its shell and spots).
fn draw_egg(nbt: &Compound, draw: &mut dyn mod_api::BlockEntityDrawContext) {
    let Some(Tag::String(id)) = nbt.get(&SHOWN.into()) else {
        return;
    };
    let id = id.to_string_lossy();
    if id.is_empty() {
        return;
    }
    let Some((namespace, path)) = id.split_once(':') else {
        return;
    };
    let texture = format!("{namespace}:item/{path}");
    let face = Some(mod_api::CubeFace::new(&texture).with_uv(EGG_UV));
    for [from, to] in EGG_SHAPE {
        draw.cube(from, to, [face; 6], crate::model::WHITE);
    }
}

/// The egg's boxes, from its base up (block texels: the hay's top is at 10, the dome's narrowest tier 5 to 11 across).
const EGG_SHAPE: [[[f32; 3]; 2]; 4] = [
    [[6.6, 10.0, 6.6], [9.4, 10.6, 9.4]],
    [[6.0, 10.6, 6.0], [10.0, 13.0, 10.0]],
    [[6.5, 13.0, 6.5], [9.5, 14.2, 9.5]],
    [[7.2, 14.2, 7.2], [8.8, 14.8, 8.8]],
];
/// The part of an egg item's picture its boxes show: the middle of the egg drawn there.
const EGG_UV: [f32; 4] = [5.0, 6.0, 11.0, 12.0];

/// What is left of fuel `stack` once one burns: one fewer, or the empty bucket of a lava bucket.
fn burnt(host: &dyn Host, stack: ItemStack) -> Option<ItemStack> {
    if crate::hand::is(host, &stack, "minecraft:lava_bucket") {
        return host.item_from_snbt("{id:\"minecraft:bucket\",count:1}");
    }
    stack.shrink(1)
}

/// The level an incubator at `pos` stands in, for one without a button pressed yet: that of a player whose level has an
/// incubator there.
fn dimension_of(host: &dyn ServerHost, pos: [i32; 3]) -> Option<String> {
    host.players().server_players().into_iter().find_map(|p| {
        let dimension = p.dimension(host)?.to_string();
        let level = host.level(&dimension)?;
        let here = level.block(host, pos).is_some_and(|b| b.id(host) == ITEM);
        here.then_some(dimension)
    })
}

/// How far the players who learn a hatching are, and whose friend a chick of an egg with no owner is (blocks).
const NEAR: f64 = 16.0;

/// A hatching or a breaking, with the block entity back in the world: the chick beside it, befriended (to the egg's
/// owner, else the player who last set it, else the nearest player), the players near learning it; or a crack and shell.
fn finish(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], outcome: Outcome) {
    let Some(level) = host.level(dimension) else {
        return;
    };
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 1.0,
        f64::from(pos[2]) + 0.5,
    ];
    match outcome {
        Outcome::Hatched(egg, owner) => {
            let players = crate::bestiary::players_near(&*host, dimension, at);
            let owner = owner
                .map(crate::friend::uuid)
                .or_else(|| nearest_player(&*host, dimension, at));
            if crate::growth::born(host, dimension, egg.breeding, at, owner).is_none() {
                return;
            }
            level.play_sound(
                host,
                "minecraft:entity.turtle.egg_hatch",
                at,
                SoundSource::Blocks,
                0.8,
                1.2,
                None,
            );
            crate::particles::puff(host, level, "minecraft:happy_villager", at, 0.3, 6);
            if let Some(fact) = egg.fact {
                for player in players {
                    crate::bestiary::learn(host, player, egg.breeding.kind, fact);
                }
            }
        }
        Outcome::Broke => {
            level.play_sound(
                host,
                "minecraft:entity.turtle.egg_break",
                at,
                SoundSource::Blocks,
                0.8,
                1.0,
                None,
            );
            if let Some(k) = crate::particles::key("minecraft:poof") {
                level.send_particles(host, &ParticleOptions::simple(k), None, at, [0.15; 3], 0.02, 8);
            }
        }
    }
}

/// The nearest player within `NEAR` blocks of `at` in level `dimension`.
fn nearest_player(host: &dyn ServerHost, dimension: &str, at: [f64; 3]) -> Option<u128> {
    host.players()
        .server_players()
        .into_iter()
        .filter(|p| p.dimension(host).is_some_and(|d| d.to_string() == dimension))
        .filter_map(|p| Some((p.uuid(), crate::body::distance(p.entity().position(host)?, at))))
        .filter(|(_, d)| *d <= NEAR)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(uuid, _)| uuid)
}

/// From the library's `register`: the block entity type and its part, the container and its menu, the screen.
pub fn declare(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("incubator").blocks(&["incubator"]).build();
    let _ = r.block_entity_part(&kind, Machine);
    let block = r.block_key(ITEM);
    r.block_container(
        &block,
        ModContainer {
            slots: 2,
            menu: Some(MENU.to_owned()),
            ..ModContainer::default()
        },
    );
    r.menu_part(MENU, Panel);
}

// The screen: GUI pixels from its top left. Wider and taller than a furnace's, for room between its parts: the slots in
// a column on the left, the hatching, the temperature and its buttons on the right, the inventory under them.

const WIDTH: f32 = 196.0;
const HEIGHT: f32 = 186.0;
/// The player inventory's first row and left column (centred: 9 slots of 18).
const INVENTORY: [f32; 2] = [17.0, 104.0];
/// The egg's and the fuel's slots.
const EGG_AT: [f32; 2] = [24.0, 24.0];
const FUEL_AT: [f32; 2] = [24.0, 66.0];
/// The fuel's bar beside its slot and the hatching's right of the egg's (x, y, w, h).
const FUEL_BAR: [f32; 4] = [45.0, 65.0, 5.0, 18.0];
const HATCH_BAR: [f32; 4] = [60.0, 28.0, 96.0, 8.0];
/// The middle of the right part, where the temperature's reading and the setting are centred.
const MIDDLE: f32 = 124.0;
/// The reading's line.
const READING_Y: f32 = 44.0;
/// The gauge: its marks, each `MARK` wide with a pixel between, `MARKS` of them over 0 to 150 degrees.
const GAUGE_AT: [f32; 2] = [74.0, 56.0];
const GAUGE_HEIGHT: f32 = 10.0;
const MARKS: i32 = 25;
const MARK: f32 = 3.0;
/// A temperature's button: its place (x, y, w, h), its label and its step.
struct Button {
    rect: [f32; 4],
    label: &'static str,
    step: i32,
}

/// The temperature's buttons, by their id.
const BUTTONS: [Button; 4] = [
    Button {
        rect: [60.0, 74.0, 24.0, 14.0],
        label: "-10",
        step: -10,
    },
    Button {
        rect: [88.0, 74.0, 20.0, 14.0],
        label: "-1",
        step: -1,
    },
    Button {
        rect: [140.0, 74.0, 20.0, 14.0],
        label: "+1",
        step: 1,
    },
    Button {
        rect: [164.0, 74.0, 24.0, 14.0],
        label: "+10",
        step: 10,
    },
];

/// The left of the mark a temperature falls in.
fn mark_x(degrees: f32) -> f32 {
    let step = MAX as f32 / MARKS as f32;
    let i = ((degrees / step).floor() as i32).clamp(0, MARKS - 1);
    GAUGE_AT[0] + i as f32 * (MARK + 1.0)
}

/// Mark `i`'s colour, from blue (cold) through green and yellow to red (hot), darkened when unlit.
fn mark_colour(i: i32, lit: bool) -> u32 {
    let t = i as f32 / (MARKS - 1) as f32;
    let (r, g, b) = if t < 0.5 {
        let u = t / 0.5;
        (0.2 * u, 0.4 + 0.5 * u, 1.0 - 0.8 * u)
    } else {
        let u = (t - 0.5) / 0.5;
        (0.2 + 0.8 * u, 0.9 - 0.75 * u, 0.2 - 0.1 * u)
    };
    let shade = if lit { 1.0 } else { 0.3 };
    let channel = |c: f32| ((c * shade).clamp(0.0, 1.0) * 255.0) as u32;
    0xFF00_0000 | channel(r) << 16 | channel(g) << 8 | channel(b)
}

fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

/// What the egg's state says, by its suffering and where the temperature is against its warmth.
fn state_key(d: &Data) -> &'static str {
    if d.warmth < 0 {
        return "incubator.creature.no_egg";
    }
    let heat = d.heat as f32 / 10.0;
    let off = heat - d.warmth as f32;
    if d.stress > 750 {
        "incubator.creature.breaking"
    } else if off < -SUFFERS_BY {
        "incubator.creature.too_cold"
    } else if off > SUFFERS_BY {
        "incubator.creature.too_hot"
    } else if off.abs() >= 3.0 {
        "incubator.creature.slow"
    } else {
        "incubator.creature.right"
    }
}

fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

/// The incubator's screen.
struct Panel;

#[mod_api::sunrise_part]
impl MenuPart for Panel {
    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let slot = |position: [f32; 2]| {
            Some(ScreenSlot {
                position,
                no_item_icon: None,
            })
        };
        Some(Screen {
            width: WIDTH,
            height: HEIGHT,
            slots: vec![slot(EGG_AT), slot(FUEL_AT)],
            inventory_x: INVENTORY[0],
            inventory_y: INVENTORY[1],
            inventory_label: Some([INVENTORY[0] + 1.0, INVENTORY[1] - 11.0]),
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let d = Data::from_slots(event.data);
        let o = event.origin;
        let draw = &mut *event.draw;
        let at = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
        // The fuel left, a bar beside its slot filling from the bottom; the hatching, a bar beside the egg's, and its
        // share.
        let fuel = at([FUEL_BAR[0], FUEL_BAR[1]]);
        draw.fill([fuel[0], fuel[1], FUEL_BAR[2], FUEL_BAR[3]], 0xFF37_3737);
        let h = (FUEL_BAR[3] - 2.0) * d.fuel as f32 / 1000.0;
        if h > 0.0 {
            let bottom = fuel[1] + FUEL_BAR[3] - 1.0;
            draw.fill([fuel[0] + 1.0, bottom - h, FUEL_BAR[2] - 2.0, h], 0xFFE0_8020);
        }
        let bar = at([HATCH_BAR[0], HATCH_BAR[1]]);
        draw.fill([bar[0], bar[1], HATCH_BAR[2], HATCH_BAR[3]], 0xFF37_3737);
        let w = (HATCH_BAR[2] - 2.0) * d.progress as f32 / 1000.0;
        if w > 0.0 {
            draw.fill([bar[0] + 1.0, bar[1] + 1.0, w, HATCH_BAR[3] - 2.0], 0xFF7F_D35A);
        }
        if d.warmth >= 0 {
            let share = format!("{}%", d.progress / 10);
            draw.text(&share, [bar[0] + HATCH_BAR[2] + 4.0, bar[1]], 0xFF40_4040, false);
        }
        // The temperature, then the gauge's marks lit up to it.
        let heat = d.heat as f32 / 10.0;
        let reading = format!("{}° / {}°", heat.round() as i32, d.setting);
        let w = draw.text_width(&reading);
        draw.text(&reading, at([MIDDLE - w / 2.0, READING_Y]), 0xFF40_4040, false);
        let lit_to = (heat / (MAX as f32 / MARKS as f32)).round() as i32;
        let gauge = at(GAUGE_AT);
        for i in 0..MARKS {
            let x = gauge[0] + i as f32 * (MARK + 1.0);
            draw.fill([x, gauge[1], MARK, GAUGE_HEIGHT], mark_colour(i, i < lit_to));
        }
        // The setting, a white line through the gauge.
        let set = o[0] + mark_x(d.setting as f32);
        draw.fill([set + 1.0, gauge[1] - 2.0, 1.0, GAUGE_HEIGHT + 4.0], 0xFFFF_FFFF);
        // The buttons, the setting between them.
        let pointer = [event.pointer[0] as f32, event.pointer[1] as f32];
        for b in &BUTTONS {
            let rect = [o[0] + b.rect[0], o[1] + b.rect[1], b.rect[2], b.rect[3]];
            let _ = draw.widget_button(
                rect,
                &mod_api::text::Text::literal(b.label),
                true,
                inside(rect, pointer),
            );
        }
        let setting = format!("{}°", d.setting);
        let w = draw.text_width(&setting);
        let button = BUTTONS[0].rect;
        let y = button[1] + (button[3] - 8.0) / 2.0;
        draw.text(&setting, at([MIDDLE - w / 2.0, y]), 0xFF40_4040, false);
        // The egg's state, at the top right.
        let line = tr(host, state_key(&d));
        let colour = match state_key(&d) {
            "incubator.creature.breaking" | "incubator.creature.too_cold" | "incubator.creature.too_hot" => 0xFFB0_2020,
            "incubator.creature.right" => 0xFF20_8020,
            _ => 0xFF40_4040,
        };
        let w = draw.text_width(&line);
        draw.text(&line, at([WIDTH - 8.0 - w, 6.0]), colour, false);
    }

    /// The egg's slot takes one registered egg, the fuel's anything but an egg.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        let is_egg = egg(&crate::hand::id(host, event.stack)).is_some();
        match event.slot {
            EGG_SLOT => {
                event.may_place &= is_egg;
                event.max_stack = 1;
            }
            FUEL_SLOT => event.may_place &= !is_egg,
            _ => {}
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if event.right {
            return None;
        }
        BUTTONS.iter().position(|b| inside(b.rect, event.at)).map(|i| i as i32)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        use mod_api::text::Text;
        let d = Data::from_slots(event.data);
        let at = event.at;
        let gauge = [
            GAUGE_AT[0],
            GAUGE_AT[1] - 2.0,
            MARKS as f32 * (MARK + 1.0),
            GAUGE_HEIGHT + 5.0,
        ];
        let number = |n: i32| Text::literal(n.to_string());
        if inside(gauge, at) {
            let heat = (d.heat as f32 / 10.0).round() as i32;
            event.lines.push((
                Text::translate("incubator.creature.heat", vec![number(heat), number(d.setting)]),
                0xFFFF_FFFF,
            ));
        } else if inside(FUEL_BAR, at) {
            event.lines.push((
                Text::translate("incubator.creature.fuel", vec![number(d.fuel / 10)]),
                0xFFFF_FFFF,
            ));
        } else if inside(HATCH_BAR, at) && d.warmth >= 0 {
            event.lines.push((
                Text::translate("incubator.creature.hatching", vec![number(d.progress / 10)]),
                0xFFFF_FFFF,
            ));
            event.lines.push((Text::literal(tr(host, state_key(&d))), 0xFFAA_AAAA));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_EGG: Egg = Egg {
        item: "test:test_egg",
        warmth: 30,
        hatch: 100,
        ..Egg::DEFAULT
    };

    fn state() -> State {
        State::read(&Compound::new())
    }

    #[test]
    fn an_egg_registered_makes_it_used_once() {
        register(&TEST_EGG);
        register(&TEST_EGG);
        assert!(used());
        assert_eq!(EGGS.locked().iter().filter(|e| e.item == "test:test_egg").count(), 1);
    }

    #[test]
    fn a_new_one_is_off_at_room_temperature() {
        let s = state();
        assert_eq!(s.setting, 0);
        assert_eq!(s.heat, ROOM);
        assert!(!s.wants_fuel());
    }

    #[test]
    fn it_saves_what_it_reads() {
        let mut s = state();
        s.setting = 60;
        s.heat = 42.5;
        s.fuel = 900;
        s.fuel_max = 1600;
        s.progress = 12.5;
        s.stress = 7;
        s.dimension = Some("minecraft:overworld".into());
        s.keeper = Some([1, 2, 3, 4]);
        let mut nbt = Compound::new();
        s.write(&mut nbt);
        assert_eq!(State::read(&nbt), s);
    }

    #[test]
    fn fuel_burns_faster_hotter_and_heat_climbs_a_degree_a_second() {
        let mut s = state();
        s.setting = 100;
        s.heat_tick(|| Some(200));
        // A furnace's 200 ticks last 200 ticks at 100.
        assert_eq!(s.fuel_max, 20_000);
        assert_eq!(s.fuel, 20_000 - 100);
        assert!((s.heat - (ROOM + DRIFT)).abs() < 1e-5);
        let mut hot = state();
        hot.setting = 150;
        hot.heat_tick(|| Some(200));
        assert_eq!(hot.fuel, 20_000 - 150);
    }

    #[test]
    fn without_fuel_or_set_low_it_cools_to_the_room() {
        let mut s = state();
        s.setting = 100;
        s.heat = 60.0;
        s.heat_tick(|| None);
        assert!(s.heat < 60.0);
        let mut low = state();
        low.setting = 10;
        low.heat = 30.0;
        let mut asked = false;
        low.heat_tick(|| {
            asked = true;
            Some(100)
        });
        assert!(!asked);
        assert!(low.heat < 30.0);
    }

    #[test]
    fn an_egg_grows_fastest_at_its_warmth_and_suffers_far_from_it() {
        let mut s = state();
        s.heat = 30.0;
        s.egg_tick(30);
        assert!((s.progress - 1.0).abs() < 1e-5);
        assert_eq!(s.stress, 0);
        s.heat = 30.0 + COLD_BY / 2.0;
        s.egg_tick(30);
        assert!((s.progress - 1.5).abs() < 1e-5);
        s.heat = 30.0 + COLD_BY + 5.0;
        s.egg_tick(30);
        assert!((s.progress - 1.5).abs() < 1e-5);
        assert_eq!(s.stress, 1);
        s.heat = 30.0;
        s.egg_tick(30);
        assert_eq!(s.stress, 0);
    }

    #[test]
    fn its_data_survives_the_menu() {
        let mut s = state();
        s.setting = 45;
        s.progress = 50.0;
        let d = s.data(Some(&TEST_EGG));
        assert_eq!(d.progress, 500);
        assert_eq!(d.warmth, 30);
        assert_eq!(Data::from_slots(&d.to_slots()), d);
        assert_eq!(Data::from_slots(&[]).warmth, -1);
    }

    #[test]
    fn the_gauge_runs_from_blue_to_red() {
        let cold = mark_colour(0, true);
        let hot = mark_colour(MARKS - 1, true);
        assert!(cold & 0xFF > (cold >> 16) & 0xFF);
        assert!((hot >> 16) & 0xFF > hot & 0xFF);
        assert!(mark_colour(0, false) & 0xFF < cold & 0xFF);
        assert_eq!(mark_x(0.0), GAUGE_AT[0]);
        assert_eq!(mark_x(150.0), mark_x(149.0));
    }
}
