//! The combustion generator, the mob grinder and the creative energy source in the world (06).

use super::util::*;
use super::with_state;
use crate::logic::generator::{self as gen_rules, Generator, Mode, Redstone};
use crate::logic::grinder::{self as grind, Edit, EntityFacts, Filter, Hit, ItemKind, ItemSample, NodeKind, Profile};
use crate::logic::{Dir, Pos};
use mod_api::*;

pub(crate) const GENERATOR: &str = "sunnyevolution:combustion_generator";
pub(crate) const GRINDER: &str = "sunnyevolution:mob_grinder";

pub(crate) struct GeneratorPart;
pub(crate) struct GrinderPart;
pub(crate) struct CreativeSource;

/// The creative energy source (11): accepts and destroys up to its rate R per call, gives up to R per call, reports
/// half of the maximum stored and the maximum as capacity (2^62 / 2^63 - 1, clamped at the 32-bit edge).
pub(crate) struct Infinite(pub BlockSide);

/// The source's rate R (saved with the block, not kept on the item).
fn creative_rate(host: &dyn Host, at: &BlockSide) -> i64 {
    host.block_entity(at.level, at.pos).and_then(|e| e.data(host)).map_or(crate::logic::devices::CREATIVE_DEFAULT, |d| get_l(&d, "rate", crate::logic::devices::CREATIVE_DEFAULT))
}

/// A rate as one 32-bit call's limit.
fn per_call(rate: i64) -> u32 {
    crate::logic::energy::clamp_edge(rate.max(0)) as u32
}

impl EnergyHandler for Infinite {
    fn amount(&self, _host: &mut dyn ServerHost) -> u32 {
        crate::logic::energy::report_edge(1i64 << 62) as u32
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        crate::logic::energy::report_edge(i64::MAX) as u32
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(amount.min(per_call(creative_rate(&*host, &self.0))))
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(amount.min(per_call(creative_rate(&*host, &self.0))))
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CreativeSource {
    /// A neighbour that may take energy came or went: a sleeping source looks again (`sleep`).
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        super::sleep::neighbor_changed(level, event);
    }
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        creative_use(side, event.click.player, event.click.pos)
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        creative_use(side, event.click.player, event.click.pos)
    }
}

/// Use: R x 10; sneak + use: R / 10 (Q54 steps, wrapping through "unlimited"). The new rate goes to the player on the
/// action bar (the chat line cannot be replaced; S79).
fn creative_use(side: HostSide<'_>, player: u128, at: [i32; 3]) -> Option<InteractionResult> {
    let host = match side {
        HostSide::Server(h) => h,
        HostSide::Client(_) => return Some(InteractionResult::Success),
    };
    let pl = host.player(player)?;
    let level = pl.level(&*host)?;
    let down = sneaking(&*host, pl);
    let e = host.block_entity(level, at)?;
    let now = e.data(&*host).map_or(crate::logic::devices::CREATIVE_DEFAULT, |d| get_l(&d, "rate", crate::logic::devices::CREATIVE_DEFAULT));
    let next = crate::logic::devices::creative_rate_step(now, down);
    let mut c = Compound::new();
    set_l(&mut c, "rate", next);
    let _ = e.merge_data(host, c);
    let text = if next == crate::logic::devices::UNLIMITED {
        super::tr("msg.sunnyevolution.creative_source.unlimited")
    } else {
        super::tr_args("msg.sunnyevolution.creative_source.rate", &[&crate::logic::devices::creative_rate_text(next)])
    };
    let _ = pl.action_bar(host, text);
    Some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CreativeSource {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }
    /// Pushes up to R into every neighbour, each side getting up to R. With no neighbour that has energy, nothing
    /// to do: it sleeps until a neighbour changes (`sleep`).
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // The rate is read in place: no copy of the fields per tick (perf budget).
        let Some((at, rate)) = event.subject.with_view(|v| (v.position(), get_l(v.nbt(), "rate", crate::logic::devices::CREATIVE_DEFAULT))) else {
            return;
        };
        let rate = per_call(rate);
        let host = event.subject.host();
        let Some(level) = host.level(host.dimension()) else { return };
        let p = pos(at);
        let mut any = false;
        for d in Dir::ALL {
            let q = p.offset(d);
            if let Some(other) = level.capability(host, &ENERGY, arr(q), Some(direction(d.opposite()))) {
                any = true;
                let _ = host.transaction(|host, tx| other.insert(host, tx, rate));
            }
        }
        if !any {
            super::sleep::doze(host, level, at);
        }
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let g = r.block_entity_type("combustion_generator").blocks(&[GENERATOR]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&g, GeneratorPart).expect("generator block entity");
    let k = r.block_key(GENERATOR);
    r.block_container(&k, ModContainer {
        slots: 4,
        faces: std::array::from_fn(|_| vec![0, 1, 2, 3]),
        inputs: vec![0, 1, 2, 3],
        outputs: vec![0, 1, 2, 3],
        insert_rules: Vec::new(),
        menu: Some("sunnyevolution:combustion_generator".to_owned()),
    });
    // It gives energy and takes none (06): answered here, not by a plain buffer.
    r.block_entity_capability_before_game(&ENERGY, &g, |_, at, _, _, offer| offer.offer(|| Box::new(GenEnergy(at))));
    let m = r.block_entity_type("mob_grinder").blocks(&[GRINDER]).build();
    r.block_entity_part(&m, GrinderPart).expect("grinder block entity");
    let k = r.block_key(GRINDER);
    r.block_container(&k, ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| vec![0, 1]),
        inputs: vec![0, 1],
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        menu: Some("sunnyevolution:mob_grinder".to_owned()),
    });
    r.block_entity_capability_before_game(&ENERGY, &m, |_, at, _, _, offer| offer.offer(|| Box::new(GrinderEnergy(at))));
}

// ---- Generator ---------------------------------------------------------------------------------------------------

pub(crate) const B_MODE_NEXT: i32 = 0;
pub(crate) const B_MODE_PREV: i32 = 1;
pub(crate) const B_REDSTONE: i32 = 2;

pub(crate) const D_STORED: usize = 0; // 4
pub(crate) const D_MODE: usize = 4;
pub(crate) const D_REDSTONE: usize = 5;
pub(crate) const D_PRODUCTION: usize = 6; // x100
pub(crate) const D_FUEL: usize = 7;
pub(crate) const D_FUEL_VALUE: usize = 8;

fn generator_of(nbt: &Compound) -> Generator {
    let mut g = Generator::default();
    g.stored = get_l(nbt, "E", 0);
    g.mode = Mode::from_index(get_i(nbt, "mode", 2));
    g.redstone = Redstone::from_index(get_i(nbt, "redstone", 0));
    g.fuel = get_f(nbt, "fuel", 0.0);
    g.fuel_value = get_f(nbt, "fuel_value", 0.0);
    g
}

fn write_generator(nbt: &mut Compound, g: &Generator) {
    set_l(nbt, "E", g.stored);
    set_i(nbt, "mode", g.mode as i32);
    set_i(nbt, "redstone", g.redstone.index());
    set_f(nbt, "fuel", g.fuel);
    set_f(nbt, "fuel_value", g.fuel_value);
}

struct Slots<'a> {
    host: &'a dyn Host,
    items: &'a mut Vec<Option<ItemStack>>,
}

impl gen_rules::Fuel for Slots<'_> {
    fn take_fuel(&mut self) -> Option<i32> {
        for i in 0..3 {
            let Some(s) = self.items[i].clone() else { continue };
            let burn = self.host.item_burn_time(s.item()).unwrap_or(0);
            if burn <= 0 {
                continue;
            }
            let remainder = self.host.item_crafting_remainder(&s);
            self.items[i] = if s.count() > 1 { with_count(&s, s.count() - 1) } else { remainder };
            return Some(burn as i32);
        }
        None
    }
}

fn generator_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, f: &mut mod_api::item::containers::ModBlockEntityFields) {
    if f.items.len() < 4 {
        f.items.resize(4, None);
    }
    if f.data.len() < 16 {
        f.data.resize(16, 0);
    }
    let mut g = generator_of(&f.nbt);
    let powered = level.has_neighbor_signal(&*host, arr(p));
    {
        let mut slots = Slots { host: &*host, items: &mut f.items };
        g.tick(powered, &mut slots);
    }
    // Push to the 6 neighbours, up to 32,000 in total.
    let mut budget = gen_rules::PUSH_RATE.min(g.stored);
    for d in Dir::ALL {
        if budget <= 0 {
            break;
        }
        let Some(other) = level.capability(host, &ENERGY, arr(p.offset(d)), Some(direction(d.opposite()))) else { continue };
        let offer = budget as u32;
        let took = host.transaction(|host, tx| other.insert(host, tx, offer)).unwrap_or(0).min(offer) as i64;
        g.stored -= took;
        budget -= took;
    }
    // The charge slot.
    if let Some(item) = f.items[3].clone() {
        let place = ItemPlace::BlockEntity { level, pos: arr(p), side: None, slot: 3 };
        let _ = item;
        if let Some(cap) = place.capability(host, &ITEM_ENERGY) {
            let offer = crate::logic::energy::clamp_edge(g.stored) as u32;
            let took = host.transaction(|host, tx| cap.insert(host, tx, offer)).unwrap_or(0).min(offer);
            g.stored -= took as i64;
            if let Some(now) = place.owned(host) {
                f.items[3] = Some(now);
            }
        }
    }
    let active = g.production > 0.0;
    if level.block_property(&*host, arr(p), "active").as_deref() != Some(if active { "true" } else { "false" }) {
        set_prop(host, arr(p), "active", if active { "true" } else { "false" });
    }
    write_generator(&mut f.nbt, &g);
    put_i64(&mut f.data, D_STORED, g.stored);
    f.data[D_MODE] = g.mode as i32;
    f.data[D_REDSTONE] = g.redstone.index();
    f.data[D_PRODUCTION] = (g.production * 100.0) as i32;
    f.data[D_FUEL] = g.fuel as i32;
    f.data[D_FUEL_VALUE] = g.fuel_value as i32;
}

/// Whether `generator_tick` would change nothing (its `active` property apart, see `shows`): no energy stored (no
/// push), no fuel burning and no item in any slot (no fuel to take, nothing to charge), and every saved value and
/// screen number already as the tick writes it.
fn generator_idle(v: &BlockEntityView<'_>) -> bool {
    let (n, d) = (v.nbt(), v.data_slots());
    if v.item_slots() < 4 || (0..4).any(|i| v.item_slot(i).is_some()) || d.len() < 16 {
        return false;
    }
    let g = generator_of(n);
    is_long(n, "E", 0)
        && is_int(n, "mode", g.mode as i32)
        && is_int(n, "redstone", g.redstone.index())
        && matches!(n.get(&j("fuel")), Some(Tag::Double(b)) if f64::from_bits(*b) <= 0.0)
        && matches!(n.get(&j("fuel_value")), Some(Tag::Double(_)))
        && data_i64_is(d, D_STORED, 0)
        && d[D_MODE] == g.mode as i32
        && d[D_REDSTONE] == g.redstone.index()
        && d[D_PRODUCTION] == 0
        && d[D_FUEL] == g.fuel as i32
        && d[D_FUEL_VALUE] == g.fuel_value as i32
}

/// The block state `state` has property `key` = `value` (its text cached per state).
pub(crate) fn shows(host: &dyn Host, state: BlockState, key: &str, value: &str) -> bool {
    state_text(host, state).is_some_and(|t| super::devices::state_value(&t, key).as_deref() == Some(value))
}

pub(crate) fn generator_button(nbt: &mut Compound, id: i32) {
    let mut g = generator_of(nbt);
    match id {
        B_MODE_NEXT => g.mode = g.mode.next(),
        B_MODE_PREV => g.mode = g.mode.prev(),
        B_REDSTONE => g.redstone = g.redstone.next(),
        _ => return,
    }
    write_generator(nbt, &g);
}

struct GenEnergy(BlockSide);

impl EnergyHandler for GenEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| get_l(&d, "E", 0) as u32)
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        gen_rules::CAPACITY as u32
    }
    fn insert(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(e) = host.block_entity(self.0.level, self.0.pos) else { return Ok(0) };
        let stored = e.data(&*host).map_or(0, |d| get_l(&d, "E", 0));
        let n = (amount as i64).min(stored).min(gen_rules::PUSH_RATE).max(0);
        if n > 0 {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored - n);
            let _ = e.merge_data(host, c);
        }
        Ok(n as u32)
    }
}

/// The placer's yaw in degrees; a non-player placement (a dispenser's) counts as 0.
fn placer_yaw(context: &PlacementContext) -> f32 {
    match context.source {
        PlacementSource::Player { yaw, .. } => yaw,
        _ => 0.0,
    }
}

fn facing_for(yaw: f32) -> &'static str {
    ["north", "east", "south", "west"][((yaw / 90.0 + 0.5).floor() as i32 & 3) as usize]
}

#[mod_api::sunrise_part]
impl BlockPart for GeneratorPart {
    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        level.state_with_property(event.state, "facing", facing_for(placer_yaw(event.context))).map(Some)
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        open_at(host, event.click.player, pos(event.click.pos))
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        open_at(host, event.click.player, pos(event.click.pos))
    }
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }
}

pub(crate) fn open_at(host: &mut dyn ServerHost, player: u128, p: Pos) -> Option<InteractionResult> {
    let pl = host.player(player)?;
    let level = pl.level(&*host)?;
    let e = host.block_entity(level, arr(p))?;
    matches!(pl.open_menu(host, e), Ok(true)).then_some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for GeneratorPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): empty and unfuelled, so nothing burns, pushes or charges; it sleeps until an item, a
        // button or a load wakes it (`sleep`).
        if let Some((state, level, at, true)) = event.subject.with_view(|v| (v.state(), v.level(), v.position(), generator_idle(&v)))
            && shows(&*event.subject.host(), state, "active", "false")
        {
            super::sleep::doze(event.subject.host(), level, at);
            return;
        }
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            generator_tick(host, level, p, f);
        });
    }
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        // Fuel slots take only fuel (checked by the screen and automation through the slot rules too).
        let _ = event;
        None
    }
}

// ---- Grinder -------------------------------------------------------------------------------------------------------

pub(crate) const B_AOE_UP: i32 = 0;
pub(crate) const B_AOE_DOWN: i32 = 1;
pub(crate) const B_SHOW_AOE: i32 = 2;
pub(crate) const B_COLLECT_ITEMS: i32 = 3;
pub(crate) const B_COLLECT_XP: i32 = 4;
pub(crate) const B_CLAIM_ALL: i32 = 5;
pub(crate) const B_CLAIM_1: i32 = 6;
pub(crate) const B_CLAIM_5: i32 = 7;
pub(crate) const B_CLAIM_10: i32 = 8;
pub(crate) const B_REDSTONE_G: i32 = 9;
/// Filter edits: B_FILTER | op << 20 | node id << 8 | value.
pub(crate) const B_FILTER: i32 = 0x1000_0000;

pub(crate) const DG_STORED: usize = 0; // 4
pub(crate) const DG_AOE: usize = 4;
pub(crate) const DG_FLAGS: usize = 5;
pub(crate) const DG_XP: usize = 6;
pub(crate) const DG_REDSTONE: usize = 7;

/// The grinder's filter, stored as a compound list.
pub(crate) fn filter_of(nbt: &Compound) -> Filter {
    let c = get_c(nbt, "filter");
    let mut f = Filter::default();
    let ints = get_ints(&c, "tree");
    let texts = match c.get(&j("texts")) {
        Some(Tag::List(l)) => l.iter().filter_map(|t| match t { Tag::String(s) => Some(s.to_string_lossy()), _ => None }).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    if ints.is_empty() {
        return f;
    }
    // [next_id, count, (id, kind, a, b, parent)...]
    f.next_id = ints[0] as u32;
    f.nodes.clear();
    let n = ints[1] as usize;
    let mut parents = Vec::new();
    for k in 0..n {
        let base = 2 + k * 5;
        if base + 4 >= ints.len() + 0 && base + 4 > ints.len() - 1 {
            break;
        }
        let (id, kind, a, braw, parent) = (ints[base] as u32, ints[base + 1], ints[base + 2] != 0, ints[base + 3], ints[base + 4]);
        let b = braw != 0;
        let text = texts.get(k).cloned().unwrap_or_default();
        let node = match kind {
            6 => {
                let sc = get_c(&get_c(&c, "samples"), &id.to_string());
                let sample = (!get_s(&sc, "id").is_empty()).then(|| ItemSample {
                    id: get_s(&sc, "id"),
                    components: get_s(&sc, "comps"),
                    count: get_i(&sc, "count", 1).max(1) as u32,
                });
                grind::Node::Item {
                    include: a,
                    sample,
                    tag: text,
                    tag_mode: braw & 1 != 0,
                    ignore_components: braw & 2 != 0,
                    match_count: braw & 4 != 0,
                    which: ItemKind::from_index((braw >> 3) & 3),
                }
            }
            0 => grind::Node::Group { match_all: a, children: Vec::new() },
            1 => grind::Node::Hostility { hostile: a },
            2 => grind::Node::Tamed { tamed_only: a, include_tamable: b },
            3 => grind::Node::Adults { adults_only: a, include_non_ageable: b },
            4 => grind::Node::EntityType { include: a, id: text },
            _ => grind::Node::Player { include: a, name: text, uuid: None },
        };
        f.nodes.push((id, Some(node)));
        parents.push((id, parent));
    }
    for (id, parent) in parents {
        if parent >= 0 {
            for (pid, n) in &mut f.nodes {
                if *pid == parent as u32 && let Some(grind::Node::Group { children, .. }) = n {
                    children.push(id);
                }
            }
        }
    }
    if f.get(0).is_none() {
        return Filter::default();
    }
    f
}

pub(crate) fn write_filter(nbt: &mut Compound, f: &Filter) {
    let mut ints = vec![f.next_id as i32, 0];
    let mut texts = Vec::new();
    let parent = |id: u32| -> i32 {
        f.nodes.iter().find_map(|(pid, n)| match n {
            Some(grind::Node::Group { children, .. }) if children.contains(&id) => Some(*pid as i32),
            _ => None,
        }).unwrap_or(-1)
    };
    let mut count = 0;
    let mut samples = Compound::new();
    for (id, n) in &f.nodes {
        let Some(n) = n else { continue };
        if let grind::Node::Item { include, sample, tag, tag_mode, ignore_components, match_count, which } = n {
            let bits = *tag_mode as i32 | (*ignore_components as i32) << 1 | (*match_count as i32) << 2 | (*which as i32) << 3;
            ints.extend_from_slice(&[*id as i32, 6, i32::from(*include), bits, parent(*id)]);
            texts.push(Tag::String(j(tag)));
            if let Some(sm) = sample {
                let mut sc = Compound::new();
                set_s(&mut sc, "id", &sm.id);
                set_s(&mut sc, "comps", &sm.components);
                set_i(&mut sc, "count", sm.count as i32);
                set_c(&mut samples, &id.to_string(), sc);
            }
            count += 1;
            continue;
        }
        let (kind, a, b, text) = match n {
            grind::Node::Group { match_all, .. } => (0, *match_all, false, String::new()),
            grind::Node::Hostility { hostile } => (1, *hostile, false, String::new()),
            grind::Node::Tamed { tamed_only, include_tamable } => (2, *tamed_only, *include_tamable, String::new()),
            grind::Node::Adults { adults_only, include_non_ageable } => (3, *adults_only, *include_non_ageable, String::new()),
            grind::Node::EntityType { include, id } => (4, *include, false, id.clone()),
            grind::Node::Player { include, name, .. } => (5, *include, false, name.clone()),
            grind::Node::Item { .. } => continue,
        };
        ints.extend_from_slice(&[*id as i32, kind, a as i32, b as i32, parent(*id)]);
        texts.push(Tag::String(j(&text)));
        count += 1;
    }
    ints[1] = count;
    let mut c = Compound::new();
    set_ints(&mut c, "tree", &ints);
    c.insert(j("texts"), Tag::List(texts.into()));
    if !samples.is_empty() {
        set_c(&mut c, "samples", samples);
    }
    set_c(nbt, "filter", c);
}

/// A filter edit from the screen (button id carries the op; texts come by payload, `screens::FilterText`).
pub(crate) fn filter_button(nbt: &mut Compound, id: i32, players_allowed: bool) -> bool {
    filter_button_in(nbt, id, Profile::Grinder { players: players_allowed }, || None)
}

/// A filter edit for a machine's profile. Ops 7 (an Item node's toggles, value bits: include, tag mode, ignore
/// components, match count, kind << 4) and 8 (its sample: the stack on the player's cursor, from `carried`, or none).
pub(crate) fn filter_button_in(nbt: &mut Compound, id: i32, profile: Profile, carried: impl FnOnce() -> Option<ItemSample>) -> bool {
    let op = (id >> 20) & 0xFF;
    let node = ((id >> 8) & 0xFFF) as u32;
    let v = id & 0xFF;
    let mut f = filter_of(nbt);
    let kind = |v: i32| match v {
        0 => NodeKind::Group,
        1 => NodeKind::Hostility,
        2 => NodeKind::Tamed,
        3 => NodeKind::Adults,
        4 => NodeKind::EntityType,
        6 => NodeKind::Item,
        _ => NodeKind::Player,
    };
    let edit = match op {
        0 => Edit::Add { parent: node, kind: kind(v) },
        1 => Edit::Remove { id: node },
        2 => Edit::Clear,
        3 => Edit::SetGroup { id: node, match_all: v != 0 },
        4 => Edit::SetHostility { id: node, hostile: v != 0 },
        5 => Edit::SetTamed { id: node, tamed_only: v & 1 != 0, include_tamable: v & 2 != 0 },
        6 => Edit::SetAdults { id: node, adults_only: v & 1 != 0, include_non_ageable: v & 2 != 0 },
        7 => Edit::SetItemFlags {
            id: node,
            include: v & 1 != 0,
            tag_mode: v & 2 != 0,
            ignore_components: v & 4 != 0,
            match_count: v & 8 != 0,
            which: ItemKind::from_index((v >> 4) & 3),
        },
        8 => Edit::SetItemSample { id: node, sample: carried() },
        _ => return false,
    };
    let ok = f.apply_in(&edit, profile);
    if ok {
        write_filter(nbt, &f);
    }
    ok
}

fn entity_id(host: &dyn Host, e: EntityRef) -> String {
    e.kind(host).and_then(|k| k.id(host)).map(|n| n.to_string()).unwrap_or_default()
}

fn facts(host: &dyn Host, e: EntityRef) -> Option<EntityFacts> {
    let id = entity_id(host, e);
    let living = host.living(e)?;
    let tamed = living.is_tamed(host);
    Some(EntityFacts {
        is_player: id == "minecraft:player",
        player_name: e.name(host).map(|n| n.to_string()).unwrap_or_default(),
        player_uuid: None,
        monster: e.classification(host) == Some(MobCategory::Monster),
        tamable: tamed.is_some(),
        owned: tamed == Some(true) || living.owner(host).is_some(),
        ageable: living.baby(host).is_some(),
        baby: living.baby(host).unwrap_or(false),
        id,
        item: None,
    })
}

fn entities_in(host: &dyn Host, level: LevelRef, min: [f64; 3], max: [f64; 3]) -> Vec<EntityRef> {
    let mut out = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        out.push(e);
        std::ops::ControlFlow::Continue(())
    });
    out
}

/// One durability per hit, never the last one.
fn wear_weapon(host: &dyn Host, w: &mut ItemStack) {
    let comps = w.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let max = match comps.get(&j("minecraft:max_damage")) {
        Some(Tag::Int(v)) => *v,
        _ => host.max_damage(w.item()).unwrap_or(0) as i32,
    };
    if max <= 0 {
        return;
    }
    // Damage is the stack's own field (`damage` / `set_damage`), not an entry of its component patch.
    let d = w.damage().min(i32::MAX as u32) as i32;
    let next = grind::wear(d, max);
    if next != d {
        w.set_damage(next.max(0) as u32);
    }
}

fn grinder_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, f: &mut mod_api::item::containers::ModBlockEntityFields) {
    if f.items.len() < 2 {
        f.items.resize(2, None);
    }
    if f.data.len() < 16 {
        f.data.resize(16, 0);
    }
    let cfg = super::config();
    let nbt = &mut f.nbt;
    let mut stored = get_l(nbt, "E", 0).clamp(0, grind::CAPACITY);
    let a = get_i(nbt, "aoe", 4).clamp(1, 4);
    let red = Redstone::from_index(get_i(nbt, "redstone", 0));
    let powered = level.has_neighbor_signal(&*host, arr(p));
    let facing = level.block_property(&*host, arr(p), "facing").and_then(|f| Dir::from_name(&f)).unwrap_or(Dir::North);
    let (lo, hi) = grind::zone(p, facing, a);
    let t = level.game_time(&*host).unwrap_or(0);
    // The charge slot drains energy items into the grinder.
    if f.items[0].is_some() {
        let place = ItemPlace::BlockEntity { level, pos: arr(p), side: None, slot: 0 };
        if let Some(cap) = place.capability(host, &ITEM_ENERGY) {
            let want = crate::logic::energy::clamp_edge((grind::CAPACITY - stored).min(grind::MAX_IN)) as u32;
            let got = host.transaction(|host, tx| cap.extract(host, tx, want)).unwrap_or(0).min(want);
            stored += got as i64;
        }
    }
    let active = grind::active(stored, red.enabled(powered), cfg.grinder_energy_per_health);
    let mut wait = get_i(nbt, "wait", 0);
    if active {
        if wait > 0 {
            wait -= 1;
        } else {
            let filter = filter_of(nbt);
            let mut candidates = Vec::new();
            let mut only_invulnerable = false;
            let min = [lo.x as f64, lo.y as f64, lo.z as f64];
            let max = [hi.x as f64 + 1.0, hi.y as f64 + 1.0, hi.z as f64 + 1.0];
            for e in entities_in(&*host, level, min, max) {
                let Some(fx) = facts(&*host, e) else { continue };
                if fx.is_player && !cfg.grinder_hits_players {
                    continue;
                }
                if cfg.grinder_blocklist.iter().any(|b| *b == fx.id) {
                    continue;
                }
                let Some(l) = host.living(e) else { continue };
                if !l.alive(&*host).unwrap_or(false) {
                    continue;
                }
                // The entity type table is built once, not scanned per entity (perf budget).
                let known = |id: &str| entity_key_by_id(&*host, id).is_some();
                if !filter.passes(&fx, &known) {
                    continue;
                }
                if e.permanently_invulnerable(&*host).unwrap_or(false) {
                    only_invulnerable = true;
                    continue;
                }
                candidates.push((e, l));
            }
            if candidates.is_empty() {
                wait = grind::next_delay(false, only_invulnerable) as i32;
            } else {
                let pick = (t as usize).wrapping_mul(2654435761) % candidates.len();
                let (e, l) = candidates[pick];
                let health = l.health(&*host).unwrap_or(1.0);
                let weapon = f.items[1].clone();
                // The grinder's fake player holds the weapon, so its enchantments and the player kill apply.
                let fake = host.fake_player(level, 0x5E00_0000_0000_0000_0000_0000_0000_0001, "[SunnyGrinder]");
                let causing = fake.map(|fp| fp.entity());
                if let Some(fp) = fake
                    && let Some(fl) = host.living(fp.entity())
                {
                    let _ = fl.set_hand_item(host, Hand::Main, weapon.clone());
                }
                let damage = match grind::hit(stored, health, cfg.grinder_energy_per_health) {
                    Hit::Kill { cost } => {
                        stored -= cost;
                        health + 1000.0
                    }
                    Hit::Partial { spent, damage } => {
                        stored -= spent;
                        damage
                    }
                };
                let _ = e.hurt(host, "minecraft:player_attack", damage, causing, causing);
                // The weapon wears but never breaks (it stops at 1 left).
                if let Some(w) = f.items[1].as_mut() {
                    wear_weapon(&*host, w);
                }
                wait = grind::next_delay(true, false) as i32;
            }
        }
    }
    set_i(nbt, "wait", wait);
    // XP and items every 20 ticks.
    if t % 20 == 0 {
        let mut xp = get_i(nbt, "xp", 0);
        if get_b(nbt, "collect_xp") || !nbt.contains_key(&j("collect_xp")) {
            let grow = [lo.x as f64 - 4.0, lo.y as f64 - 4.0, lo.z as f64 - 4.0, hi.x as f64 + 5.0, hi.y as f64 + 5.0, hi.z as f64 + 5.0];
            for orb in entities_in(&*host, level, [grow[0], grow[1], grow[2]], [grow[3], grow[4], grow[5]]) {
                if entity_id(&*host, orb) != "minecraft:experience_orb" {
                    continue;
                }
                let onbt = orb.nbt(host).unwrap_or_default();
                let num = |k: &str| match onbt.get(&j(k)) {
                    Some(Tag::Short(v)) => *v as i32,
                    Some(Tag::Int(v)) => *v,
                    _ => 0,
                };
                let (v, age) = (num("Value"), num("Age"));
                if xp + v <= grind::XP_MAX {
                    xp += v;
                    let _ = orb.discard(host);
                } else if age < 5400 {
                    let mut c = Compound::new();
                    c.insert(j("Age"), Tag::Short(5700));
                    let _ = orb.merge_nbt(host, c);
                }
            }
        }
        set_i(nbt, "xp", xp);
        if get_b(nbt, "collect_items") {
            let grow = [lo.x as f64 - 1.0, lo.y as f64 - 1.0, lo.z as f64 - 1.0, hi.x as f64 + 2.0, hi.y as f64 + 2.0, hi.z as f64 + 2.0];
            for item in entities_in(&*host, level, [grow[0], grow[1], grow[2]], [grow[3], grow[4], grow[5]]) {
                if entity_id(&*host, item) != "minecraft:item" {
                    continue;
                }
                for d in Dir::ALL {
                    let Some(stack) = ItemPlace::ItemEntity { id: item.id() }.owned(host) else { break };
                    let Some(inv) = level.capability(host, &ITEMS, arr(p.offset(d)), Some(direction(d.opposite()))) else { continue };
                    let res = ItemResource::of(&stack);
                    let n = stack.count();
                    let _ = host.transaction(|host, tx| {
                        let put = inv.insert(host, tx, &res, n).unwrap_or(0);
                        if put == 0 {
                            return Err(());
                        }
                        let took = ItemPlace::ItemEntity { id: item.id() }.extract(host, tx, &res, put);
                        if took == Ok(put) { Ok(()) } else { Err(()) }
                    });
                }
            }
        }
    }
    let nbt = &mut f.nbt;
    set_l(nbt, "E", stored);
    put_i64(&mut f.data, DG_STORED, stored);
    f.data[DG_AOE] = a;
    f.data[DG_FLAGS] = get_b(nbt, "show") as i32 | (get_b(nbt, "collect_items") as i32) << 1
        | ((get_b(nbt, "collect_xp") || !nbt.contains_key(&j("collect_xp"))) as i32) << 2;
    f.data[DG_XP] = get_i(nbt, "xp", 0);
    f.data[DG_REDSTONE] = red.index();
    let on = active;
    if level.block_property(&*host, arr(p), "active").as_deref() != Some(if on { "true" } else { "false" }) {
        set_prop(host, arr(p), "active", if on { "true" } else { "false" });
    }
    let _ = with_state(|_| ());
}

/// Whether `grinder_tick` on a tick that is not a multiple of 20 would change nothing (its `active` property apart):
/// no item in the charge slot, too little energy to attack whatever the redstone says, and every saved value and
/// screen number already as the tick writes it.
fn grinder_idle(v: &BlockEntityView<'_>) -> bool {
    let (n, d) = (v.nbt(), v.data_slots());
    if v.item_slots() < 2 || v.item_slot(0).is_some() || d.len() < 16 {
        return false;
    }
    let Some(stored) = long_in(n, "E", 0, grind::CAPACITY) else { return false };
    if grind::active(stored, true, super::config().grinder_energy_per_health) {
        return false;
    }
    let flags = get_b(n, "show") as i32 | (get_b(n, "collect_items") as i32) << 1
        | ((get_b(n, "collect_xp") || !n.contains_key(&j("collect_xp"))) as i32) << 2;
    matches!(n.get(&j("wait")), Some(Tag::Int(_)))
        && data_i64_is(d, DG_STORED, stored)
        && d[DG_AOE] == get_i(n, "aoe", 4).clamp(1, 4)
        && d[DG_FLAGS] == flags
        && d[DG_XP] == get_i(n, "xp", 0)
        && d[DG_REDSTONE] == Redstone::from_index(get_i(n, "redstone", 0)).index()
}

pub(crate) fn grinder_button(host: &mut dyn ServerHost, uuid: u128, nbt: &mut Compound, id: i32) {
    let toggle = |nbt: &mut Compound, k: &str, default: bool| {
        let v = if nbt.contains_key(&j(k)) { get_b(nbt, k) } else { default };
        set_b(nbt, k, !v);
    };
    match id {
        B_AOE_UP => set_i(nbt, "aoe", get_i(nbt, "aoe", 4) % 4 + 1),
        B_AOE_DOWN => set_i(nbt, "aoe", (get_i(nbt, "aoe", 4) + 2) % 4 + 1),
        B_SHOW_AOE => toggle(nbt, "show", false),
        B_COLLECT_ITEMS => toggle(nbt, "collect_items", false),
        B_COLLECT_XP => toggle(nbt, "collect_xp", true),
        B_REDSTONE_G => set_i(nbt, "redstone", Redstone::from_index(get_i(nbt, "redstone", 0)).next().index()),
        B_CLAIM_ALL | B_CLAIM_1 | B_CLAIM_5 | B_CLAIM_10 => {
            let Some(player) = host.player(uuid) else { return };
            let stored = get_i(nbt, "xp", 0);
            let give = match id {
                B_CLAIM_ALL => stored,
                _ => {
                    let n = match id { B_CLAIM_1 => 1, B_CLAIM_5 => 5, _ => 10 };
                    let info = player.experience(&*host);
                    let level = info.as_ref().map_or(0, |x| x.level);
                    let need = player.xp_needed_for_next_level(&*host).unwrap_or(7);
                    let progress = info.as_ref().map_or(0, |x| (x.progress * need as f32) as i32);
                    grind::claim_levels(stored, level, progress, n)
                }
            };
            if give > 0 {
                let _ = player.give_experience_points(host, give);
                set_i(nbt, "xp", stored - give);
            }
        }
        _ if id & B_FILTER != 0 => {
            filter_button(nbt, id & !B_FILTER, super::config().grinder_hits_players);
        }
        _ => {}
    }
}

struct GrinderEnergy(BlockSide);

impl EnergyHandler for GrinderEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| get_l(&d, "E", 0) as u32)
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        grind::CAPACITY as u32
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(e) = host.block_entity(self.0.level, self.0.pos) else { return Ok(0) };
        let stored = e.data(&*host).map_or(0, |d| get_l(&d, "E", 0));
        let n = (amount as i64).min(grind::MAX_IN).min(grind::CAPACITY - stored).max(0);
        if n > 0 {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored + n);
            let _ = e.merge_data(host, c);
        }
        Ok(n as u32)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for GrinderPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let filter = get_c(&custom_data(stack), "filter");
        if filter.is_empty() {
            return;
        }
        if let Some(e) = host.block_entity(event.level, event.pos) {
            let mut c = Compound::new();
            set_c(&mut c, "filter", filter);
            let _ = e.merge_data(host, c);
        }
    }

    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        level.state_with_property(event.state, "facing", facing_for(placer_yaw(event.context))).map(Some)
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        open_at(host, event.click.player, pos(event.click.pos))
    }
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        open_at(host, event.click.player, pos(event.click.pos))
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for GrinderPart {
    /// The kill zone outline while "show area" is on.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::grinder_ui::render_zone(host, event);
    }

    fn block_entity_render_bounding_box(&self, host: &dyn ClientHost, event: &mut BlockEntityRenderBoundingBoxEvent<'_>) {
        super::grinder_ui::zone_bounds(host, event);
    }

    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): too little energy to attack, nothing to charge from, not an XP/item collection tick.
        if let Some((state, true)) = event.subject.with_view(|v| (v.state(), grinder_idle(&v))) {
            let host = event.subject.host();
            let collect = host.level(host.dimension()).is_none_or(|l| l.game_time(&*host).unwrap_or(0) % 20 == 0);
            if !collect && shows(&*host, state, "active", "false") {
                return;
            }
        }
        tick_on_fields(&mut event.subject, |host, p, f| {
            let Some(level) = host.level(host.dimension()) else { return };
            grinder_tick(host, level, p, f);
        });
    }
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        for k in ["filter", "show", "aoe"] {
            if let Some(v) = event.entity.nbt().get(&j(k)) {
                c.insert(j(k), v.clone());
            }
        }
        Some(c)
    }
}

/// A broken grinder's drops (`data`, its saved compound): the filter stays on the dropped grinder item (Q14).
pub(crate) fn keep_filter_on_drop(data: &Compound, drops: &mut [ItemDrop]) {
    let filter = get_c(data, "filter");
    if filter.is_empty() {
        return;
    }
    for d in drops.iter_mut() {
        if cached_item_key(GRINDER) == Some(d.stack.item()) {
            let mut c = custom_data(&d.stack);
            set_c(&mut c, "filter", filter.clone());
            set_custom_data(&mut d.stack, c);
        }
    }
}
