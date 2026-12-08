//! The M3 devices in the world (11-misc-items.md): the entity sensors, the energy and fluid flow gates, the rain
//! sensor, the signal dial and the charging station. Their rules are in `logic::devices`; their screens in
//! `devices_ui`; the sky controller in `sky`, the creative energy source in `machines`.

use super::util::*;
use super::tr_args;
use crate::logic::devices::{self as dv, HolderMode, Sensor, SensorSetting, SensorTier};
use crate::logic::grinder::{self as grind, EntityFacts, ItemFacts, ItemSample, Profile};
use crate::logic::{Dir, Pos};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) const SENSOR: &str = "sunnyevolution:entity_sensor";
pub(crate) const ADVANCED_SENSOR: &str = "sunnyevolution:advanced_entity_sensor";
pub(crate) const ENERGY_GATE: &str = "sunnyevolution:energy_flow_gate";
pub(crate) const FLUID_GATE: &str = "sunnyevolution:fluid_flow_gate";
pub(crate) const RAIN: &str = "sunnyevolution:rain_sensor";
pub(crate) const DIAL: &str = "sunnyevolution:signal_dial";
pub(crate) const CHARGER: &str = "sunnyevolution:charging_station";

/// The menus (declared in data/sunnyevolution/sunrise/menu; same ids as the blocks).
pub(crate) const SENSOR_MENU: &str = "sunnyevolution:entity_sensor";
pub(crate) const ADVANCED_SENSOR_MENU: &str = "sunnyevolution:advanced_entity_sensor";
pub(crate) const ENERGY_GATE_MENU: &str = "sunnyevolution:energy_flow_gate";
pub(crate) const FLUID_GATE_MENU: &str = "sunnyevolution:fluid_flow_gate";
pub(crate) const CHARGER_MENU: &str = "sunnyevolution:charging_station";

pub(crate) struct SensorPart;
pub(crate) struct GatePart;
pub(crate) struct RainPart;
pub(crate) struct DialPart;
pub(crate) struct ChargerPart;

pub(crate) fn register(r: &mut dyn Registrar) {
    let sensors = r.block_entity_type("entity_sensor").blocks(&[SENSOR, ADVANCED_SENSOR]).build();
    r.block_entity_part(&sensors, SensorPart).expect("entity sensor block entity");
    r.block_entity_capability_before_game(&ENERGY, &sensors, |_, at, _, _, offer| offer.offer(|| Box::new(SensorEnergy(at))));
    let gates = r.block_entity_type("flow_gate").blocks(&[ENERGY_GATE, FLUID_GATE]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&gates, GatePart).expect("flow gate block entity");
    r.block_entity_capability_before_game(&ENERGY, &gates, |level, at, state, _, offer| {
        if level.state_block(state) == Some(ENERGY_GATE) {
            offer.offer(|| Box::new(GateEnergy(at)));
        }
    });
    r.block_entity_capability_before_game(&FLUIDS, &gates, |level, at, state, _, offer| {
        if level.state_block(state) == Some(FLUID_GATE) {
            offer.offer(|| Box::new(GateFluid(at)));
        }
    });
    let rain = r.block_entity_type("rain_sensor").blocks(&[RAIN]).build();
    r.block_entity_part(&rain, RainPart).expect("rain sensor block entity");
    let dial = r.block_entity_type("signal_dial").blocks(&[DIAL]).build();
    r.block_entity_part(&dial, DialPart).expect("signal dial block entity");
    let charger = r.block_entity_type("charging_station").blocks(&[CHARGER]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&charger, ChargerPart).expect("charging station block entity");
    r.block_entity_capability_before_game(&ENERGY, &charger, |_, at, _, _, offer| {
        // Only the top and bottom faces connect to energy (11).
        if matches!(at.side, Some(Direction::Up | Direction::Down) | None) {
            offer.offer(|| Box::new(ChargerEnergy(at)));
        }
    });
    // N, E, S, W = slots 0..3; a side face reaches its own holder, the top and bottom all four.
    let k = r.block_key(CHARGER);
    r.block_container(&k, ModContainer {
        slots: 4,
        faces: [vec![0, 1, 2, 3], vec![0, 1, 2, 3], vec![0], vec![2], vec![3], vec![1]],
        inputs: vec![0, 1, 2, 3],
        outputs: vec![0, 1, 2, 3],
        insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty; 4],
        menu: Some(CHARGER_MENU.to_owned()),
    });
    for (block, menu) in [(SENSOR, SENSOR_MENU), (ADVANCED_SENSOR, ADVANCED_SENSOR_MENU), (ENERGY_GATE, ENERGY_GATE_MENU),
                          (FLUID_GATE, FLUID_GATE_MENU)] {
        let k = r.block_key(block);
        r.block_container(&k, ModContainer {
            slots: 0,
            faces: std::array::from_fn(|_| Vec::new()),
            inputs: Vec::new(),
            outputs: Vec::new(),
            insert_rules: Vec::new(),
            menu: Some(menu.to_owned()),
        });
    }
}

// ---- Shared helpers --------------------------------------------------------------------------------------------

/// `key=value` of a block state, from its text (`block[a=b,c=d]`).
pub(crate) fn state_value(text: &str, key: &str) -> Option<String> {
    let inner = text.split_once('[')?.1.trim_end_matches(']');
    inner.split(',').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v.to_owned()))
}

/// The `power` property of our signal blocks, cached per state (block_signal is asked very often).
static POWER: Mutex<Option<HashMap<BlockState, i32>>> = Mutex::new(None);

fn power_of(level: &dyn LevelHost, state: BlockState) -> i32 {
    let mut g = POWER.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(v) = map.get(&state) {
        return *v;
    }
    let text = level.state_string(state).unwrap_or_default();
    let v = if text.contains("active=true") { 15 } else { state_value(&text, "power").and_then(|p| p.parse().ok()).unwrap_or(0) };
    map.insert(state, v);
    v
}

/// Set property `key` at `p` in `level` and tell the neighbours and their neighbours (a strong signal on every
/// side reaches the blocks around the blocks it powers).
fn set_signal_prop(host: &mut dyn ServerHost, level: LevelRef, p: Pos, key: &str, value: &str) {
    if level.block_property(&*host, arr(p), key).as_deref() == Some(value) {
        return;
    }
    let _ = level.set_block_property(host, arr(p), key, value, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    if let Some(state) = level.block_state(&*host, arr(p)) {
        for d in Dir::ALL {
            let _ = level.update_neighbors(host, arr(p.offset(d)), state, NeighbourUpdate::Neighbours);
        }
    }
}

/// A UI block's use: the screen on the server, a plain success on the client so the held block is never placed.
fn ui_use(side: HostSide<'_>, player: u128, at: [i32; 3]) -> Option<InteractionResult> {
    let host = match side {
        HostSide::Server(h) => h,
        HostSide::Client(_) => return Some(InteractionResult::Success),
    };
    super::machines::open_at(host, player, pos(at)).or(Some(InteractionResult::SuccessServer))
}

fn entities_in(host: &dyn Host, level: LevelRef, min: [f64; 3], max: [f64; 3]) -> Vec<EntityRef> {
    let mut out = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        out.push(e);
        std::ops::ControlFlow::Continue(())
    });
    out
}

/// The data a broken block keeps on its item (11 "Kept on the item"), by block.
const KEPT: [(&str, &[&str]); 5] = [
    (SENSOR, &["range", "rate", "min", "max", "pulse", "filter", "E"]),
    (ADVANCED_SENSOR, &["range", "rate", "min", "max", "pulse", "filter", "E"]),
    (ENERGY_GATE, &["high", "low"]),
    (FLUID_GATE, &["high", "low"]),
    (CHARGER, &["modes", "balanced", "redstone", "held"]),
];

pub(crate) fn keeps_data(block: &str) -> bool {
    KEPT.iter().any(|(b, _)| *b == block) || block == super::sky::SKY
}

/// A broken device's drops: its kept data rides on the dropped item, under `se_device` in its custom data.
pub(crate) fn keep_on_drop(block: &str, at: [i32; 3], data: &Compound, drops: &mut [ItemDrop]) {
    let keys: &[&str] = if block == super::sky::SKY { &["E", "page", "rs_action"] } else {
        match KEPT.iter().find(|(b, _)| *b == block) {
            Some((_, k)) => k,
            None => return,
        }
    };
    let mut kept = Compound::new();
    for k in keys {
        if let Some(v) = data.get(&j(k)) {
            kept.insert(j(k), v.clone());
        }
    }
    if block == CHARGER {
        // The dropped station takes its holders' items: nothing is scattered for it.
        STASH.lock().unwrap_or_else(|e| e.into_inner()).retain(|(_, p, _)| *p != at);
    }
    if kept.is_empty() {
        return;
    }
    for d in drops.iter_mut() {
        if cached_item_key(block) == Some(d.stack.item()) {
            let mut c = custom_data(&d.stack);
            set_c(&mut c, "se_device", kept.clone());
            set_custom_data(&mut d.stack, c);
            break;
        }
    }
}

/// A placed device takes back what its item kept.
fn restore_kept(host: &mut dyn ServerHost, event: &SetPlacedByEvent<'_>) {
    let Some(stack) = event.stack else { return };
    let kept = get_c(&custom_data(stack), "se_device");
    if kept.is_empty() {
        return;
    }
    if let Some(e) = host.block_entity(event.level, event.pos) {
        let _ = e.merge_data(host, kept);
        let _ = e.sync(host);
    }
}

// ---- Entity sensors ----------------------------------------------------------------------------------------------

/// Sensor menu data slots.
pub(crate) const DS_E: usize = 0; // 4
pub(crate) const DS_RANGE: usize = 4;
pub(crate) const DS_RATE: usize = 5;
pub(crate) const DS_MIN: usize = 6;
pub(crate) const DS_MAX: usize = 7;
pub(crate) const DS_PULSE: usize = 8;
pub(crate) const DS_SIGNAL: usize = 9;

/// Sensor buttons: setting k (0 range, 1 min, 2 max, 3 rate) "-" = k, "+" = 4 + k, + `B_SHIFT` with Shift; 8 mode.
pub(crate) const B_SHIFT: i32 = 0x100;
pub(crate) const B_MODE: i32 = 8;

pub(crate) fn sensor_tier(block: &str) -> SensorTier {
    if block == ADVANCED_SENSOR { SensorTier::Advanced } else { SensorTier::Basic }
}

pub(crate) fn sensor_of(nbt: &Compound, tier: SensorTier) -> Sensor {
    let mut s = Sensor::new(tier);
    if nbt.contains_key(&j("range")) {
        s.range = get_i(nbt, "range", 10);
        s.rate = get_i(nbt, "rate", 30);
        s.min = get_i(nbt, "min", 1);
        s.max = get_i(nbt, "max", 1);
        s.pulse = get_b(nbt, "pulse");
        s.timer = get_i(nbt, "timer", s.rate);
        s.last = get_i(nbt, "last", 0);
        s.hold = get_i(nbt, "hold", 0);
    }
    s.clamp();
    s
}

fn write_sensor(nbt: &mut Compound, s: &Sensor) {
    set_i(nbt, "range", s.range);
    set_i(nbt, "rate", s.rate);
    set_i(nbt, "min", s.min);
    set_i(nbt, "max", s.max);
    set_b(nbt, "pulse", s.pulse);
    set_i(nbt, "timer", s.timer);
    set_i(nbt, "last", s.last);
    set_i(nbt, "hold", s.hold);
}

/// What the filter sees of an entity (11): living entities as for the grinder; other entities (advanced only) as not
/// hostile, not tamable and not ageable; dropped items carry their stack (server only: a client sees no stacks).
pub(crate) fn sensor_facts(host: &dyn Host, e: EntityRef, tags: &[String]) -> Option<EntityFacts> {
    let id = e.kind(host).and_then(|k| k.id(host)).map(|n| n.to_string()).unwrap_or_default();
    let mut f = EntityFacts { is_player: id == "minecraft:player", ..Default::default() };
    f.player_name = if f.is_player { e.name(host).map(|n| n.to_string()).unwrap_or_default() } else { String::new() };
    if let Some(l) = host.living(e) {
        let tamed = l.is_tamed(host);
        f.monster = e.classification(host) == Some(MobCategory::Monster);
        f.tamable = tamed.is_some();
        f.owned = tamed == Some(true) || l.owner(host).is_some();
        f.ageable = l.baby(host).is_some();
        f.baby = l.baby(host).unwrap_or(false);
    }
    if id == "minecraft:item"
        && let Some(stack) = host.item_entity(e).and_then(|ie| ie.with_stack(host, |v| v.project()).flatten())
    {
        let item_id = id_of(host, &stack);
        let in_tag = |t: &String| {
            Identifier::parse(t).ok().and_then(|tid| host.tags().key(&tid))
                .and_then(|k| host.tags().is_in_tag(stack.item(), k.typed::<ItemKey>())).unwrap_or(false)
        };
        f.item = Some(ItemFacts {
            components: components_text(&stack),
            count: stack.count(),
            is_block: host.block_key(&item_id).is_some(),
            tags: tags.iter().filter(|t| in_tag(t)).cloned().collect(),
            id: item_id,
        });
    }
    f.id = id;
    Some(f)
}

/// A stack's components as a comparable text.
pub(crate) fn components_text(stack: &ItemStack) -> String {
    stack.components().map(|c| format!("{:?}", c.as_nbt())).unwrap_or_default()
}

/// The entities a sensor counts: in the box around the block grown by `range`, passing the filter; the basic sensor
/// counts living entities only.
pub(crate) fn matching_entities(host: &dyn Host, level: LevelRef, p: Pos, range: i32, tier: SensorTier, filter: &grind::Filter) -> Vec<EntityRef> {
    let r = range as f64;
    let min = [p.x as f64 - r, p.y as f64 - r, p.z as f64 - r];
    let max = [p.x as f64 + 1.0 + r, p.y as f64 + 1.0 + r, p.z as f64 + 1.0 + r];
    let tags = filter.item_tags();
    // The entity type table is built once, not scanned per sensor per tick (perf budget).
    let known = |id: &str| entity_key_by_id(host, id).is_some();
    entities_in(host, level, min, max)
        .into_iter()
        .filter(|e| {
            let living = host.living(*e);
            if tier == SensorTier::Basic && living.is_none() {
                return false;
            }
            if let Some(l) = living
                && !l.alive(host).unwrap_or(true)
            {
                return false;
            }
            sensor_facts(host, *e, &tags).is_some_and(|f| filter.passes(&f, &known))
        })
        .collect()
}

fn sensor_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, block: &str, f: &mut mod_api::item::containers::ModBlockEntityFields) {
    if f.data.len() < 16 {
        f.data.resize(16, 0);
    }
    let tier = sensor_tier(block);
    let mut s = sensor_of(&f.nbt, tier);
    let mut stored = get_l(&f.nbt, "E", 0).clamp(0, dv::SENSOR_STORE);
    let filter = super::machines::filter_of(&f.nbt);
    let signal = s.tick(&mut stored, |range| matching_entities(&*host, level, p, range, tier, &filter).len() as i64);
    write_sensor(&mut f.nbt, &s);
    set_l(&mut f.nbt, "E", stored);
    put_i64(&mut f.data, DS_E, stored);
    f.data[DS_RANGE] = s.range;
    f.data[DS_RATE] = s.rate;
    f.data[DS_MIN] = s.min;
    f.data[DS_MAX] = s.max;
    f.data[DS_PULSE] = s.pulse as i32;
    f.data[DS_SIGNAL] = signal;
    set_signal_prop(host, level, p, "power", &signal.to_string());
}

/// A sensor screen button (server; values clamped by the rules).
pub(crate) fn sensor_button(nbt: &mut Compound, block: &str, id: i32, carried: Option<ItemSample>) {
    let tier = sensor_tier(block);
    if id & super::machines::B_FILTER != 0 {
        let profile = if tier == SensorTier::Advanced { Profile::AdvancedSensor } else { Profile::BasicSensor };
        super::machines::filter_button_in(nbt, id & !super::machines::B_FILTER, profile, || carried);
        return;
    }
    let mut s = sensor_of(nbt, tier);
    let shift = id & B_SHIFT != 0;
    let b = id & 0xFF;
    match b {
        0..=7 => {
            let setting = [SensorSetting::Range, SensorSetting::Min, SensorSetting::Max, SensorSetting::Rate][(b % 4) as usize];
            s.step(setting, b >= 4, shift);
        }
        B_MODE => s.pulse = !s.pulse,
        _ => return,
    }
    write_sensor(nbt, &s);
}

/// The cursor stack as an Item node sample (none for an empty cursor).
pub(crate) fn sample_of(host: &dyn Host, carried: &Option<ItemStack>) -> Option<ItemSample> {
    let s = carried.as_ref()?;
    Some(ItemSample { id: id_of(host, s), components: components_text(s), count: s.count() })
}

struct SensorEnergy(BlockSide);

impl EnergyHandler for SensorEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| get_l(&d, "E", 0) as u32)
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        dv::SENSOR_STORE as u32
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(e) = host.block_entity(self.0.level, self.0.pos) else { return Ok(0) };
        let d = e.data(&*host).unwrap_or_default();
        let stored = get_l(&d, "E", 0);
        // Per tick at most 32,000 E in (a counter that resets each game tick).
        let now = self.0.level.game_time(&*host).unwrap_or(0);
        let used = if get_l(&d, "in_t", -1) == now { get_l(&d, "in_n", 0) } else { 0 };
        let n = (amount as i64).min(dv::SENSOR_ACCEPT - used).min(dv::SENSOR_STORE - stored).max(0);
        if n > 0 {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored + n);
            set_l(&mut c, "in_t", now);
            set_l(&mut c, "in_n", used + n);
            let _ = e.merge_data(host, c);
        }
        Ok(n as u32)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SensorPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        event.signal = power_of(level, event.state);
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        ui_use(side, event.click.player, event.click.pos)
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        ui_use(side, event.click.player, event.click.pos)
    }
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        restore_kept(host, event);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SensorPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            // Only the tier is read from the id: no copy of it per tick (perf budget).
            let advanced = level.block(&*host, arr(p)).and_then(|b| b.id(&*host)) == Some(ADVANCED_SENSOR);
            sensor_tick(host, level, p, if advanced { ADVANCED_SENSOR } else { "" }, f);
        });
    }
    /// The head and sparks need the filter and the range on the client.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        for k in ["filter", "range"] {
            if let Some(v) = event.entity.nbt().get(&j(k)) {
                c.insert(j(k), v.clone());
            }
        }
        Some(c)
    }
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::devices_fx::render_sensor(host, event);
    }
}

// ---- Flow gates ----------------------------------------------------------------------------------------------------

pub(crate) const DG_HIGH: usize = 0; // 4
pub(crate) const DG_LOW: usize = 4; // 4
pub(crate) const DG_FLOW: usize = 8; // 4

/// The gate's facing (its front, the output).
fn gate_facing(host: &dyn Host, level: LevelRef, p: [i32; 3]) -> Dir {
    level.block_property(host, p, "facing").and_then(|f| Dir::from_name(&f)).unwrap_or(Dir::North)
}

fn gate_max(block: &str) -> i64 {
    if block == FLUID_GATE { dv::FLUID_FLOW_MAX } else { dv::ENERGY_FLOW_MAX }
}

/// The gate's flow now: from its settings and the strongest signal around it (read on neighbour changes and load).
fn gate_flow(nbt: &Compound) -> i64 {
    dv::flow(get_l(nbt, "high", 0), get_l(nbt, "low", 0), get_i(nbt, "signal", 0))
}

/// What may still pass this tick, and the write that counts `n` more.
fn gate_room(host: &mut dyn ServerHost, at: &BlockSide) -> (i64, i64, i64) {
    let d = host.block_entity(at.level, at.pos).and_then(|e| e.data(&*host)).unwrap_or_default();
    let now = at.level.game_time(&*host).unwrap_or(0);
    let used = if get_l(&d, "used_t", -1) == now { get_l(&d, "used", 0) } else { 0 };
    (dv::room(gate_flow(&d), now, used, now), now, used)
}

fn gate_count(host: &mut dyn ServerHost, at: &BlockSide, now: i64, used: i64) {
    if let Some(e) = host.block_entity(at.level, at.pos) {
        let mut c = Compound::new();
        set_l(&mut c, "used_t", now);
        set_l(&mut c, "used", used);
        let _ = e.merge_data(host, c);
    }
}

/// Which face of the gate `at` names: Some(true) the front (output), Some(false) the back (input), None another.
fn gate_face(host: &dyn Host, at: &BlockSide) -> Option<bool> {
    let facing = gate_facing(host, at.level, at.pos);
    let side = dir_of(at.side?);
    if side == facing {
        Some(true)
    } else if side == facing.opposite() {
        Some(false)
    } else {
        None
    }
}

struct GateEnergy(BlockSide);

impl GateEnergy {
    /// The block in front (`front` true) or behind, seen from the gate.
    fn neighbour(&self, host: &mut dyn ServerHost, front: bool) -> Option<Capability<dyn EnergyHandler>> {
        let facing = gate_facing(&*host, self.0.level, self.0.pos);
        let d = if front { facing } else { facing.opposite() };
        let q = pos(self.0.pos).offset(d);
        self.0.level.capability(host, &ENERGY, arr(q), Some(direction(d.opposite())))
    }
}

impl EnergyHandler for GateEnergy {
    /// The back face reports 0 / 0; the front face the stored / capacity of the block in front (11).
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        match gate_face(&*host, &self.0) {
            Some(true) => self.neighbour(host, true).map_or(0, |c| c.amount(host)),
            _ => 0,
        }
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        match gate_face(&*host, &self.0) {
            Some(true) => self.neighbour(host, true).map_or(0, |c| c.capacity(host)),
            _ => 0,
        }
    }
    /// Offered at the back: passed into the block in front, up to the room left this tick.
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if gate_face(&*host, &self.0) != Some(false) {
            return Ok(0);
        }
        let (room, now, used) = gate_room(host, &self.0);
        let want = (amount as i64).min(room).max(0) as u32;
        if want == 0 {
            return Ok(0);
        }
        let Some(front) = self.neighbour(host, true) else { return Ok(0) };
        let n = front.insert(host, tx, want)?.min(want);
        if n > 0 {
            gate_count(host, &self.0, now, used + n as i64);
        }
        Ok(n)
    }
    /// Asked for at the front: pulled from the block behind, up to the room left this tick.
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if gate_face(&*host, &self.0) != Some(true) {
            return Ok(0);
        }
        let (room, now, used) = gate_room(host, &self.0);
        let want = (amount as i64).min(room).max(0) as u32;
        if want == 0 {
            return Ok(0);
        }
        let Some(back) = self.neighbour(host, false) else { return Ok(0) };
        let n = back.extract(host, tx, want)?.min(want);
        if n > 0 {
            gate_count(host, &self.0, now, used + n as i64);
        }
        Ok(n)
    }
}

struct GateFluid(BlockSide);

impl GateFluid {
    fn neighbour(&self, host: &mut dyn ServerHost, front: bool) -> Option<Capability<dyn ResourceHandler<FluidResource>>> {
        let facing = gate_facing(&*host, self.0.level, self.0.pos);
        let d = if front { facing } else { facing.opposite() };
        let q = pos(self.0.pos).offset(d);
        self.0.level.capability(host, &FLUIDS, arr(q), Some(direction(d.opposite())))
    }
    /// The tanks this face shows: the front shows the block behind, the back the block in front (11).
    fn shown(&self, host: &mut dyn ServerHost) -> Option<Capability<dyn ResourceHandler<FluidResource>>> {
        let face = gate_face(&*host, &self.0)?;
        self.neighbour(host, !face)
    }
}

impl ResourceHandler<FluidResource> for GateFluid {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.shown(host).map_or(0, |c| c.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.shown(host)?.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.shown(host).map_or(0, |c| c.amount(host, index))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&FluidResource>) -> u32 {
        self.shown(host).map_or(0, |c| c.capacity(host, index, resource))
    }
    /// Fluid offered at the back goes into the block in front, at most the room left this tick (Q50).
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if gate_face(&*host, &self.0) != Some(false) {
            return Ok(0);
        }
        let (room, now, used) = gate_room(host, &self.0);
        let want = (amount as i64).min(room).max(0) as u32;
        if want == 0 {
            return Ok(0);
        }
        let Some(front) = self.neighbour(host, true) else { return Ok(0) };
        let n = front.insert_at(host, tx, index, resource, want)?.min(want);
        if n > 0 {
            gate_count(host, &self.0, now, used + n as i64);
        }
        Ok(n)
    }
    /// Fluid drained at the front is taken from the block behind, at most the room left this tick.
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if gate_face(&*host, &self.0) != Some(true) {
            return Ok(0);
        }
        let (room, now, used) = gate_room(host, &self.0);
        let want = (amount as i64).min(room).max(0) as u32;
        if want == 0 {
            return Ok(0);
        }
        let Some(back) = self.neighbour(host, false) else { return Ok(0) };
        let n = back.extract_at(host, tx, index, resource, want)?.min(want);
        if n > 0 {
            gate_count(host, &self.0, now, used + n as i64);
        }
        Ok(n)
    }
}

/// A gate's value from the screen (the `device_value` payload): 0 high, 1 low; clamped to the gate's range.
pub(crate) fn gate_set(nbt: &mut Compound, block: &str, which: i32, value: i128) {
    let v = dv::clamp_setting(value, gate_max(block));
    set_l(nbt, if which == 0 { "high" } else { "low" }, v);
}

fn gate_signal_update(host: &mut dyn ServerHost, level: LevelRef, p: [i32; 3]) {
    let s = level.best_neighbor_signal(&*host, p).unwrap_or(0).clamp(0, 15);
    if let Some(e) = host.block_entity(level, p)
        && e.data(&*host).is_none_or(|d| get_i(&d, "signal", -1) != s)
    {
        let mut c = Compound::new();
        set_i(&mut c, "signal", s);
        let _ = e.merge_data(host, c);
    }
}

/// The direction a placing player is looking, or a dispenser's.
fn look_dir(context: &PlacementContext) -> Dir {
    match context.source {
        PlacementSource::Player { yaw, pitch, .. } => {
            let (y, p) = (yaw.to_radians() as f64, pitch.to_radians() as f64);
            Dir::nearest((-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()))
        }
        PlacementSource::Directional { direction } => dir_of(direction),
        _ => Dir::North,
    }
}

#[mod_api::sunrise_part]
impl BlockPart for GatePart {
    /// The front (output) faces the placing player: opposite to where they look, nearest of 6 (11).
    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        level.state_with_property(event.state, "facing", look_dir(event.context).opposite().name()).map(Some)
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        ui_use(side, event.click.player, event.click.pos)
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // The node linker turns it to the next facing (04 wrench rotate); anything else opens the screen.
        let linker = event.click.stack.is_some_and(|s| {
            let h: &dyn Host = match &side { HostSide::Server(h) => &**h, HostSide::Client(h) => &**h };
            id_of(h, s) == "sunnyevolution:node_linker"
        });
        if linker {
            return match side {
                HostSide::Client(_) => Some(InteractionResult::Success),
                HostSide::Server(host) => {
                    let level = host.player(event.click.player)?.level(&*host)?;
                    let next = Dir::ALL[(gate_facing(&*host, level, event.click.pos) as usize + 1) % 6];
                    let _ = level.set_block_property(host, event.click.pos, "facing", next.name(), BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                    super::sleep::wake(host, level, event.click.pos);
                    Some(InteractionResult::SuccessServer)
                }
            };
        }
        ui_use(side, event.click.player, event.click.pos)
    }
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        GATE_DIRTY.lock().unwrap_or_else(|e| e.into_inner()).push([event.pos.x, event.pos.y, event.pos.z]);
        // A sleeping gate reads the new signal on its next tick (`sleep`).
        super::sleep::neighbor_changed(level, event);
    }
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        restore_kept(host, event);
        gate_signal_update(host, event.level, event.pos);
    }
}

/// Gates whose neighbours changed: their signal is read again on their next tick.
static GATE_DIRTY: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());

#[mod_api::sunrise_part]
impl BlockEntityPart for GatePart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((at, level)) = event.subject.with_view(|v| (v.position(), v.level())) else { return };
        let dirty = {
            let mut g = GATE_DIRTY.lock().unwrap_or_else(|e| e.into_inner());
            let hit = g.contains(&at);
            g.retain(|p| *p != at);
            hit
        };
        // Idle (perf budget): no neighbour change, the signal read, the screen's numbers as the tick writes them.
        let idle = !dirty
            && event.subject.with_view(|v| {
                let (n, d) = (v.nbt(), v.data_slots());
                d.len() >= 16
                    && n.contains_key(&j("signal"))
                    && data_i64_is(d, DG_HIGH, get_l(n, "high", 0))
                    && data_i64_is(d, DG_LOW, get_l(n, "low", 0))
                    && data_i64_is(d, DG_FLOW, gate_flow(n))
            }) == Some(true);
        if idle {
            // Nothing to do until a neighbour, its settings or a load change that (`sleep`).
            super::sleep::doze(event.subject.host(), level, at);
            return;
        }
        tick_on_fields(&mut event.subject, |host, p, f| {
            if f.data.len() < 16 {
                f.data.resize(16, 0);
            }
            let Some(level) = host.level(host.dimension()) else { return };
            // Read once on load (no saved signal yet) and on every neighbour change.
            if dirty || !f.nbt.contains_key(&j("signal")) {
                let s = level.best_neighbor_signal(&*host, arr(p)).unwrap_or(0).clamp(0, 15);
                set_i(&mut f.nbt, "signal", s);
            }
            put_i64(&mut f.data, DG_HIGH, get_l(&f.nbt, "high", 0));
            put_i64(&mut f.data, DG_LOW, get_l(&f.nbt, "low", 0));
            put_i64(&mut f.data, DG_FLOW, gate_flow(&f.nbt));
        });
    }
}

// ---- Rain sensor -------------------------------------------------------------------------------------------------

#[mod_api::sunrise_part]
impl BlockPart for RainPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        event.signal = power_of(level, event.state);
    }
    /// While active: redstone dust at one of the four plate corners, drifting up (11).
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        super::devices_fx::rain_dust(host, event);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for RainPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    /// Every 20 game ticks: active = rain or thunder in the world and the sensor's block sees the sky.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(at) = event.subject.with_view(|v| v.position()) else { return };
        let host = event.subject.host();
        let Some(level) = host.level(host.dimension()) else { return };
        if level.game_time(&*host).unwrap_or(0) % 20 != 0 {
            return;
        }
        let rain = level.is_raining(&*host).unwrap_or(false);
        let thunder = level.is_thundering(&*host).unwrap_or(false);
        let sky = level.can_see_sky(&*host, at).unwrap_or(false);
        let on = dv::rain_active(rain, thunder, sky);
        set_signal_prop(host, level, pos(at), "active", if on { "true" } else { "false" });
    }
}

// ---- Signal dial ---------------------------------------------------------------------------------------------------

/// The support block's face the dial sits on is sturdy at its centre.
fn dial_supported(level: &dyn LevelHost, at: [i32; 3], facing: Dir) -> bool {
    let support = pos(at).offset(facing.opposite());
    let face = [BlockFace::Down, BlockFace::Up, BlockFace::North, BlockFace::South, BlockFace::West, BlockFace::East][facing as usize];
    level.block_face_sturdy(arr(support), face, SupportType::Center).unwrap_or(false)
}

#[mod_api::sunrise_part]
impl BlockPart for DialPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        event.signal = power_of(level, event.state);
    }
    /// Attaches to the clicked face when it is sturdy; otherwise hangs from the block above (11).
    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = dir_of(event.context.face);
        let p = [event.context.pos.x, event.context.pos.y, event.context.pos.z];
        let facing = if dial_supported(level, p, face) { face } else { Dir::Down };
        if !dial_supported(level, p, facing) {
            return Some(None);
        }
        level.state_with_property(event.state, "facing", facing.name()).map(Some)
    }
    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let text = level.state_string(event.state).unwrap_or_default();
        let facing = state_value(&text, "facing").and_then(|f| Dir::from_name(&f)).unwrap_or(Dir::Up);
        Some(dial_supported(level, [event.pos.x, event.pos.y, event.pos.z], facing))
    }
    /// The support gone or no longer sturdy: the dial breaks and drops.
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let text = level.state_string(event.state).unwrap_or_default();
        let facing = state_value(&text, "facing").and_then(|f| Dir::from_name(&f)).unwrap_or(Dir::Up);
        if dir_of(event.direction) != facing.opposite() {
            return None;
        }
        if dial_supported(&*level, [event.pos.x, event.pos.y, event.pos.z], facing) {
            return None;
        }
        level.block_state_id("minecraft:air")
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        dial_use(side, event.click.player, event.click.pos)
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        dial_use(side, event.click.player, event.click.pos)
    }
}

/// Use: strength + 1; sneak + use: - 1 (wrapping). The number goes to the player (action bar, S79), a stone button
/// click plays, and the neighbours and the support block update.
fn dial_use(side: HostSide<'_>, player: u128, at: [i32; 3]) -> Option<InteractionResult> {
    let host = match side {
        HostSide::Server(h) => h,
        HostSide::Client(_) => return Some(InteractionResult::Success),
    };
    let pl = host.player(player)?;
    let level = pl.level(&*host)?;
    let down = sneaking(&*host, pl);
    let now = level.block_property(&*host, at, "power").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let next = dv::dial_step(now, down);
    set_signal_prop(host, level, pos(at), "power", &next.to_string());
    let _ = level.play_sound(host, "minecraft:block.stone_button.click_on", centre(pos(at)), SoundSource::Blocks, 0.3, dv::dial_pitch(next), None);
    let _ = pl.action_bar(host, tr_args("msg.sunnyevolution.signal_dial.strength", &[&next.to_string()]));
    Some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DialPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    // No `block_entity_submit`: the knob is baked into the block model per facing and strength (tools/m3_devices.py
    // `dial_knob`), so the type does not listen for it and costs no render call per frame (perf budget).
}

// ---- Charging station ----------------------------------------------------------------------------------------------

/// Charging station data: per holder its item's energy and capacity (4 + 4 slots each, from 0), then the modes,
/// balance, redstone and which holders hold an energy item.
pub(crate) const DC_MODES: usize = 32; // 4
pub(crate) const DC_BALANCED: usize = 36;
pub(crate) const DC_REDSTONE: usize = 37;
pub(crate) const DC_ENERGY_ITEMS: usize = 38;
pub(crate) const DC_DATA: usize = 48;

/// Buttons: next mode of holder k = k, previous = 4 + k; 8 balance; 9 redstone.
pub(crate) const BC_BALANCE: i32 = 8;
pub(crate) const BC_REDSTONE: i32 = 9;

pub(crate) fn modes_of(nbt: &Compound) -> [HolderMode; 4] {
    let v = get_ints(nbt, "modes");
    std::array::from_fn(|i| HolderMode::from_index(v.get(i).copied().unwrap_or(0)))
}

fn write_modes(nbt: &mut Compound, m: [HolderMode; 4]) {
    set_ints(nbt, "modes", &m.map(|x| x.index()));
}

pub(crate) fn charger_button(nbt: &mut Compound, id: i32) {
    let mut m = modes_of(nbt);
    match id {
        0..=3 => m[id as usize] = m[id as usize].next(),
        4..=7 => m[(id - 4) as usize] = m[(id - 4) as usize].prev(),
        BC_BALANCE => set_b(nbt, "balanced", !get_b(nbt, "balanced")),
        BC_REDSTONE => {
            let r = crate::logic::generator::Redstone::from_index(get_i(nbt, "redstone", 0)).next();
            set_i(nbt, "redstone", r.index());
        }
        _ => return,
    }
    write_modes(nbt, m);
}

fn charger_active(host: &dyn Host, level: LevelRef, p: [i32; 3], nbt: &Compound) -> bool {
    let r = crate::logic::generator::Redstone::from_index(get_i(nbt, "redstone", 0));
    r.enabled(level.has_neighbor_signal(host, p))
}

/// Our own energy items (and others learned on the server): what holders and the screen admit.
static ENERGY_KEYS: Mutex<Option<HashMap<ItemKey, bool>>> = Mutex::new(None);

pub(crate) fn known_energy_item(key: ItemKey) -> Option<bool> {
    if super::items::is_host_key(key) {
        return Some(true);
    }
    ENERGY_KEYS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).copied())
}

fn learn_energy_item(key: ItemKey, energy: bool) {
    ENERGY_KEYS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, energy);
}

fn holder(level: LevelRef, p: [i32; 3], slot: usize) -> ItemPlace {
    ItemPlace::BlockEntity { level, pos: p, side: None, slot }
}

/// A charging station's holders' items' energy handlers (None for an empty holder or a non-energy item).
fn holder_cap(host: &mut dyn ServerHost, level: LevelRef, p: [i32; 3], slot: usize) -> Option<Capability<dyn EnergyHandler>> {
    holder(level, p, slot).capability(host, &ITEM_ENERGY)
}

/// Move up to `want` from `from` into `to`, exactly what both agree to (probed first, then done).
fn move_energy(host: &mut dyn ServerHost, from: &Capability<dyn EnergyHandler>, to: &Capability<dyn EnergyHandler>, want: u32) -> u32 {
    if want == 0 {
        return 0;
    }
    let probe = host.transaction(|h, tx| -> Result<(), u32> {
        let got = from.extract(h, tx, want).unwrap_or(0).min(want);
        let put = to.insert(h, tx, got).unwrap_or(0).min(got);
        Err(put)
    });
    let n = match probe {
        Err(TransactionError::Aborted(n)) => n,
        _ => 0,
    };
    if n == 0 {
        return 0;
    }
    host.transaction(|h, tx| -> Result<u32, ()> {
        let got = from.extract(h, tx, n).unwrap_or(0);
        let put = to.insert(h, tx, got).unwrap_or(0);
        if got == n && put == n { Ok(n) } else { Err(()) }
    })
    .unwrap_or(0)
}

/// What an item would give in one go (its own extract limit), probed.
fn item_offer(host: &mut dyn ServerHost, cap: &Capability<dyn EnergyHandler>) -> u32 {
    match host.transaction(|h, tx| -> Result<(), u32> { Err(cap.extract(h, tx, u32::MAX).unwrap_or(0)) }) {
        Err(TransactionError::Aborted(n)) => n,
        _ => 0,
    }
}

fn charger_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, f: &mut mod_api::item::containers::ModBlockEntityFields) {
    if f.items.len() < 4 {
        f.items.resize(4, None);
    }
    if f.data.len() < DC_DATA {
        f.data.resize(DC_DATA, 0);
    }
    let at = arr(p);
    // Items kept on a placed station's item come back into their holders.
    if let Some(Tag::List(list)) = f.nbt.get(&j("pending")).cloned() {
        for (i, t) in list.iter().enumerate().take(4) {
            if let Tag::Compound(c) = t
                && f.items[i].is_none()
            {
                f.items[i] = stack_from_kept(&*host, c);
            }
        }
        remove(&mut f.nbt, "pending");
        // The restored items reach the slots when this tick's fields are written; work starts next tick.
        return;
    }
    remember_level(host, level, p);
    let modes = modes_of(&f.nbt);
    // Write the items back first so the item energy handlers see the slots as the tick left them.
    let mut energy_flags = 0;
    for i in 0..4 {
        let Some(s) = f.items[i].clone() else { continue };
        let place = holder(level, at, i);
        let is_energy = place.capability(host, &ITEM_ENERGY).is_some();
        learn_energy_item(s.item(), is_energy);
        if !is_energy {
            // Not an energy item (it came in before the server knew it): it goes back out on top.
            f.items[i] = None;
            let _ = level.pop_resource(host, [at[0], at[1] + 1, at[2]], s);
            continue;
        }
        energy_flags |= 1 << i;
    }
    let active = charger_active(&*host, level, at, &f.nbt);
    if active {
        for i in 0..4 {
            if !matches!(modes[i], HolderMode::Discharge | HolderMode::Buffer) || energy_flags & (1 << i) == 0 {
                continue;
            }
            let Some(src) = holder_cap(host, level, at, i) else { continue };
            let mut left = item_offer(host, &src);
            // Below, then above, then the other holders (Charge always, Buffer only from a Discharge holder).
            for d in [Dir::Down, Dir::Up] {
                if left == 0 {
                    break;
                }
                let Some(dst) = level.capability(host, &ENERGY, arr(p.offset(d)), Some(direction(d.opposite()))) else { continue };
                left -= move_energy(host, &src, &dst, left).min(left);
            }
            for k in 0..4 {
                if left == 0 {
                    break;
                }
                if k == i || energy_flags & (1 << k) == 0 || !dv::feeds(modes[i], modes[k]) {
                    continue;
                }
                let Some(dst) = holder_cap(host, level, at, k) else { continue };
                left -= move_energy(host, &src, &dst, left).min(left);
            }
        }
    }
    // The items as the handlers left them.
    for i in 0..4 {
        if f.items[i].is_some() {
            f.items[i] = holder(level, at, i).owned(host);
        }
    }
    let mut full_empty = Vec::with_capacity(4);
    for i in 0..4 {
        let (mut e, mut c) = (0i64, 0i64);
        if energy_flags & (1 << i) != 0
            && let Some(cap) = holder_cap(host, level, at, i)
        {
            e = cap.amount(host) as i64;
            c = cap.capacity(host) as i64;
        }
        put_i64(&mut f.data, i * 8, e);
        put_i64(&mut f.data, i * 8 + 4, c);
        full_empty.push((c > 0 && e >= c) as i32 | ((e <= 0) as i32) << 1);
    }
    set_ints(&mut f.nbt, "fe", &full_empty);
    for i in 0..4 {
        f.data[DC_MODES + i] = modes[i].index();
    }
    f.data[DC_BALANCED] = get_b(&f.nbt, "balanced") as i32;
    f.data[DC_REDSTONE] = get_i(&f.nbt, "redstone", 0);
    f.data[DC_ENERGY_ITEMS] = energy_flags;
    // The items as plain data, so a broken station keeps them on its item and clients can draw them.
    let held: Vec<Tag> = f.items.iter().map(|s| Tag::Compound(s.as_ref().map(stack_to_kept).unwrap_or_default())).collect();
    let list = Tag::List(held.into());
    if f.nbt.get(&j("held")) != Some(&list) {
        f.nbt.insert(j("held"), list);
    }
}

/// Whether `charger_tick` would change nothing: no kept items waiting, no item in any holder (so no energy moves
/// and every holder reads 0 of 0), the full/empty flags, the `held` list and the screen's numbers already as the tick
/// writes them.
fn charger_idle(v: &BlockEntityView<'_>) -> bool {
    let (n, d) = (v.nbt(), v.data_slots());
    if v.item_slots() < 4 || (0..4).any(|i| v.item_slot(i).is_some()) || d.len() < DC_DATA || n.contains_key(&j("pending")) {
        return false;
    }
    let modes = modes_of(n);
    d[..32].iter().all(|x| *x == 0)
        && (0..4).all(|i| d[DC_MODES + i] == modes[i].index())
        && d[DC_BALANCED] == get_b(n, "balanced") as i32
        && d[DC_REDSTONE] == get_i(n, "redstone", 0)
        && d[DC_ENERGY_ITEMS] == 0
        && matches!(n.get(&j("fe")), Some(Tag::IntArray(a)) if a[..] == [2, 2, 2, 2])
        && matches!(n.get(&j("held")), Some(Tag::List(l)) if l.len() == 4 && l.iter().all(|t| matches!(t, Tag::Compound(c) if c.is_empty())))
}

/// A stack as plain data with no host: id, count and components.
pub(crate) fn stack_to_kept(s: &ItemStack) -> Compound {
    let mut c = Compound::new();
    if let Some(id) = cached_item_id(s.item()) {
        set_s(&mut c, "id", id);
    }
    set_i(&mut c, "count", s.count() as i32);
    if let Some(comps) = s.components() {
        set_c(&mut c, "comps", Compound::from(comps));
    }
    c
}

pub(crate) fn stack_from_kept(host: &dyn Host, c: &Compound) -> Option<ItemStack> {
    let id = get_s(c, "id");
    if id.is_empty() {
        return None;
    }
    let mut s = stack_of(host, &id, get_i(c, "count", 1).max(1) as u32)?;
    let comps = get_c(c, "comps");
    if !comps.is_empty() {
        let _ = s.set_components(comps);
    }
    Some(s)
}

/// Which level each charging station is in (removal hooks name no level).
static LEVELS: Mutex<Option<HashMap<[i32; 3], String>>> = Mutex::new(None);
/// Holders' items of removed stations, waiting for the block drops: (dimension, position, `held` list). Whatever no
/// dropped item took by the next server tick is scattered at the position (a station broken without a drop).
static STASH: Mutex<Vec<(String, [i32; 3], Compound)>> = Mutex::new(Vec::new());

fn remember_level(host: &dyn ServerHost, level: LevelRef, p: Pos) {
    let _ = level;
    let dim = host.dimension().to_owned();
    let mut g = LEVELS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if m.get(&arr(p)) != Some(&dim) {
        m.insert(arr(p), dim);
    }
}

/// Next server tick: scatter the items of stations removed without a drop that kept them.
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let left = std::mem::take(&mut *STASH.lock().unwrap_or_else(|e| e.into_inner()));
    for (dim, p, held) in left {
        let Some(level) = host.level(&dim) else { continue };
        if let Some(Tag::List(list)) = held.get(&j("held")).cloned() {
            for t in list.iter() {
                if let Tag::Compound(c) = t
                    && let Some(s) = stack_from_kept(&*host, c)
                {
                    let _ = level.pop_resource(host, p, s);
                }
            }
        }
    }
}

struct ChargerEnergy(BlockSide);

impl EnergyHandler for ChargerEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let mut sum = 0u64;
        for i in 0..4 {
            if let Some(c) = holder_cap(host, self.0.level, self.0.pos, i) {
                sum += c.amount(host) as u64;
            }
        }
        sum.min(i32::MAX as u64) as u32
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        let mut sum = 0u64;
        for i in 0..4 {
            if let Some(c) = holder_cap(host, self.0.level, self.0.pos, i) {
                sum += c.capacity(host) as u64;
            }
        }
        sum.min(i32::MAX as u64) as u32
    }
    /// Pushed in: to the Charge and Buffer holders N, E, S, W; Sequential or Balanced (a quarter each).
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let nbt = host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).unwrap_or_default();
        if !charger_active(&*host, self.0.level, self.0.pos, &nbt) {
            return Ok(0);
        }
        let modes = modes_of(&nbt);
        let cap_each = if get_b(&nbt, "balanced") { amount / 4 } else { amount };
        let mut left = amount;
        for i in 0..4 {
            if left == 0 {
                break;
            }
            if !modes[i].takes_input() {
                continue;
            }
            let Some(c) = holder_cap(host, self.0.level, self.0.pos, i) else { continue };
            let offer = left.min(cap_each);
            let n = c.insert(host, tx, offer)?.min(offer);
            left -= n;
        }
        Ok(amount - left)
    }
    /// Pulled out: from the Discharge and Buffer holders in the same order.
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let nbt = host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).unwrap_or_default();
        if !charger_active(&*host, self.0.level, self.0.pos, &nbt) {
            return Ok(0);
        }
        let modes = modes_of(&nbt);
        let mut left = amount;
        for i in 0..4 {
            if left == 0 {
                break;
            }
            if !modes[i].gives_output() {
                continue;
            }
            let Some(c) = holder_cap(host, self.0.level, self.0.pos, i) else { continue };
            let n = c.extract(host, tx, left)?.min(left);
            left -= n;
        }
        Ok(amount - left)
    }
}

/// The side face (and its holder) a click lands on, when inside that face's 3/16..13/16 click zone.
fn click_holder(at: [i32; 3], hit: &BlockHit) -> Option<usize> {
    let face = face_dir(hit.face)?;
    let slot = match face {
        Dir::North => 0,
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
        _ => return None,
    };
    let l = [hit.point[0] - at[0] as f64, hit.point[1] - at[1] as f64, hit.point[2] - at[2] as f64];
    let u = if matches!(face, Dir::North | Dir::South) { l[0] } else { l[2] };
    let inside = |v: f64| (3.0 / 16.0..=13.0 / 16.0).contains(&v);
    (inside(u) && inside(l[1])).then_some(slot)
}

/// Use on a holder's click zone: an empty hand takes its item; a valid item goes in (one); else the screen.
fn charger_use(side: HostSide<'_>, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let slot = click_holder(click.pos, &click.hit);
    let host = match side {
        HostSide::Server(h) => h,
        HostSide::Client(_) => return Some(InteractionResult::Success),
    };
    let pl = host.player(click.player)?;
    let level = pl.level(&*host)?;
    if let Some(i) = slot {
        let place = holder(level, click.pos, i);
        let current = place.owned(host);
        let uuid = click.player;
        let hand_slot = pl.selected_slot(&*host).map(|s| s as i32);
        match (click.stack, current) {
            (None, Some(item)) => {
                let (res, n) = (ItemResource::of(&item), item.count());
                if host.transaction(|h, tx| if place.extract(h, tx, &res, n) == Ok(n) { Ok(()) } else { Err(()) }).is_ok() {
                    let hand = match click.hand {
                        Hand::Main => hand_slot.map(|s| ItemPlace::PlayerSlot { player: uuid, slot: s }),
                        Hand::Off => Some(ItemPlace::PlayerSlot { player: uuid, slot: -106 }),
                    };
                    let given = hand.is_some_and(|hp| host.transaction(|h, tx| if hp.insert(h, tx, &res, n) == Ok(n) { Ok(()) } else { Err(()) }).is_ok());
                    if !given && let Some(pl) = host.player(uuid) {
                        let _ = pl.give_stack(host, item);
                    }
                }
                return Some(InteractionResult::SuccessServer);
            }
            (Some(held), None) => {
                let modes = host.block_entity(level, click.pos).and_then(|e| e.data(&*host)).map(|d| modes_of(&d)).unwrap_or([HolderMode::Charge; 4]);
                let probe = with_count(held, 1);
                let energy = probe.as_ref().is_some_and(|s| {
                    known_energy_item(s.item()).unwrap_or_else(|| {
                        // Ask the item itself: in a scratch transaction on the holder, then rolled back.
                        let s = s.clone();
                        matches!(host.transaction(|h, tx| -> Result<(), bool> {
                            let res = ItemResource::of(&s);
                            if place.insert(h, tx, &res, 1) != Ok(1) {
                                return Err(false);
                            }
                            Err(place.capability(h, &ITEM_ENERGY).is_some())
                        }), Err(TransactionError::Aborted(true)))
                    })
                });
                if energy && modes[i] != HolderMode::Disabled {
                    let hand = match click.hand {
                        Hand::Main => hand_slot.map(|s| ItemPlace::PlayerSlot { player: uuid, slot: s }),
                        Hand::Off => Some(ItemPlace::PlayerSlot { player: uuid, slot: -106 }),
                    };
                    if let Some(hp) = hand {
                        let res = ItemResource::of(held);
                        let _ = host.transaction(|h, tx| {
                            if hp.extract(h, tx, &res, 1) != Ok(1) || place.insert(h, tx, &res, 1) != Ok(1) {
                                return Err(());
                            }
                            Ok(())
                        });
                    }
                    return Some(InteractionResult::SuccessServer);
                }
            }
            _ => {}
        }
    }
    let _ = level;
    super::machines::open_at(host, click.player, pos(click.pos)).or(Some(InteractionResult::SuccessServer))
}

#[mod_api::sunrise_part]
impl BlockPart for ChargerPart {
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        charger_use(side, event.click)
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        charger_use(side, event.click)
    }
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        // The kept holders' items come back on the first tick (`pending`).
        let Some(stack) = event.stack else { return };
        let mut kept = get_c(&custom_data(stack), "se_device");
        if kept.is_empty() {
            return;
        }
        if let Some(h) = kept.remove(&j("held")) {
            kept.insert(j("pending"), h);
        }
        if let Some(e) = host.block_entity(event.level, event.pos) {
            let _ = e.merge_data(host, kept);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ChargerPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): four empty holders and everything already as the tick writes it; only the level note
        // the tick keeps is refreshed, then it sleeps until an item, a button or a load wakes it (`sleep`).
        if let Some((at, true)) = event.subject.with_view(|v| (v.position(), charger_idle(&v))) {
            let host = event.subject.host();
            if let Some(level) = host.level(host.dimension()) {
                remember_level(host, level, pos(at));
                super::sleep::doze(host, level, at);
            }
            return;
        }
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            charger_tick(host, level, p, f);
        });
    }
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        if let Some(v) = event.entity.nbt().get(&j("held")) {
            c.insert(j("held"), v.clone());
        }
        Some(c)
    }
    /// Automation inserts: an energy item into an empty holder that is not Disabled.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let modes = modes_of(&event.entity.nbt);
        let ok = event.slot < 4 && modes[event.slot].may_insert() && known_energy_item(event.stack.item()).unwrap_or(true);
        Some(ok)
    }
    /// Automation removes: Charge when the item is full, Discharge when empty, never Buffer or Disabled.
    fn can_take_item_through_face(&self, _host: &dyn Host, event: &mut CanTakeItemThroughFaceEvent<'_>) -> Option<bool> {
        let modes = modes_of(&event.entity.nbt);
        let fe = get_ints(&event.entity.nbt, "fe");
        let flags = fe.get(event.slot).copied().unwrap_or(0);
        Some(event.slot < 4 && modes[event.slot].may_remove(flags & 1 != 0, flags & 2 != 0))
    }
    /// The holders keep their items on the dropped station; they are scattered only when nothing drops (S80).
    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        event.effects.set_keep_contents(true);
        let at = [event.pos.x, event.pos.y, event.pos.z];
        let dim = LEVELS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&at).cloned());
        let mut held = Compound::new();
        if let Some(h) = event.entity.nbt().get(&j("held")) {
            held.insert(j("held"), h.clone());
        }
        if let Some(dim) = dim {
            STASH.lock().unwrap_or_else(|e| e.into_inner()).push((dim, at, held));
        }
    }
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::devices_fx::render_charger(host, event);
    }
}
