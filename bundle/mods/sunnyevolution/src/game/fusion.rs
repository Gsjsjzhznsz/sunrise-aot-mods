//! Fusion crafting in the world (05): the core, the injectors, recipes from data, the cycle. Rules: `logic::fusion`.

use super::util::*;
use super::{green, tr, with_state, INJECTORS};
use crate::logic::fusion::{self as rules, Cycle, Injector, Scan, Status};
use crate::logic::{Dir, Pos, Tier};
use mod_api::serde_json::Value;
use mod_api::*;
use std::sync::{Arc, Mutex};

pub(crate) const CORE: &str = "sunnyevolution:fusion_core";
pub(crate) const S_CATALYST: usize = 0;
pub(crate) const S_OUTPUT: usize = 1;

pub(crate) const B_CRAFT: i32 = 0;

// Menu data
pub(crate) const D_STATUS: usize = 0;
pub(crate) const D_PROGRESS: usize = 1; // per mille
pub(crate) const D_READY: usize = 2;
pub(crate) const D_INJECTORS: usize = 3;
pub(crate) const DATA: usize = 16;

pub(crate) struct Core;
pub(crate) struct InjectorPart;

pub(crate) fn register(r: &mut dyn Registrar) {
    let core = r.block_entity_type("fusion_core").blocks(&[CORE]).build();
    r.block_entity_part(&core, Core).expect("fusion_core block entity");
    let inj = r.block_entity_type("fusion_injector").blocks(&INJECTORS).build();
    r.block_entity_part(&inj, InjectorPart).expect("fusion_injector block entity");
    r.block_entity_capability_before_game(&ENERGY, &inj, |_, at, _, _, offer| offer.offer(|| Box::new(InjectorEnergy(at))));
    let core_block = r.block_key(CORE);
    r.block_container(&core_block, ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| vec![0, 1]),
        inputs: vec![0],
        outputs: vec![1],
        insert_rules: Vec::new(),
        menu: Some("sunnyevolution:fusion_core".to_owned()),
    });
    for id in INJECTORS {
        let k = r.block_key(id);
        r.block_container(&k, ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![0],
            insert_rules: Vec::new(),
            menu: None,
        });
    }
}

pub(crate) fn injector_tier(id: &str) -> Option<Tier> {
    Tier::from_name(id.strip_prefix("sunnyevolution:")?.strip_suffix("_fusion_injector")?)
}

// ---- Recipes ------------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub(crate) struct Ing(pub Ingredient);

type Recipes = Vec<rules::Recipe<Ing>>;

static RECIPES: Mutex<Option<Arc<Recipes>>> = Mutex::new(None);

pub(crate) fn forget() {
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn ingredient(host: &dyn Host, v: &Value) -> Option<Ing> {
    host.recipe_ingredient(&v.to_string()).ok().flatten().map(Ing)
}

pub(crate) fn recipes(host: &dyn Host) -> Arc<Recipes> {
    if let Some(r) = RECIPES.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return r.clone();
    }
    let mut out = Vec::new();
    for r in host.recipes_of_type("sunnyevolution:fusion_crafting").iter() {
        let j = &r.json;
        let Some(result) = j.get("result") else { continue };
        let result_id = result.get("id").and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let result_count = result.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        let Some(cat) = j.get("catalyst") else { continue };
        let Some(catalyst) = cat.get("ingredient").and_then(|v| ingredient(host, v)) else { continue };
        let catalyst_count = cat.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        let mut ingredients = Vec::new();
        let mut ok = true;
        for i in j.get("ingredients").and_then(|v| v.as_array()).into_iter().flatten() {
            let consume = i.get("consume").and_then(|v| v.as_bool()).unwrap_or(true);
            match i.get("ingredient").and_then(|v| ingredient(host, v)) {
                Some(g) => ingredients.push((g, consume)),
                None => ok = false,
            }
        }
        let tier = j.get("tier").and_then(|v| v.as_str()).and_then(Tier::from_name);
        let energy = j.get("energy").and_then(|v| v.as_i64()).unwrap_or(0);
        if !ok || tier.is_none() {
            continue;
        }
        out.push(rules::Recipe { id: r.id.clone(), result: result_id, result_count, catalyst, catalyst_count, ingredients, tier: tier.unwrap(), energy });
    }
    let arc = Arc::new(out);
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = Some(arc.clone());
    arc
}

// ---- Injector scan ------------------------------------------------------------------------------------------------

fn find_injectors(host: &dyn Host, level: LevelRef, core: Pos) -> Scan {
    let c = super::config();
    let r = c.fusion_range;
    let mut cand = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for axis in 0..3 {
        for k in -r..=r {
            for a in -1..=1 {
                for b in -1..=1 {
                    let off = match axis {
                        0 => Pos::new(k, a, b),
                        1 => Pos::new(a, k, b),
                        _ => Pos::new(a, b, k),
                    };
                    let p = core + off;
                    if p == core || !seen.insert(p) {
                        continue;
                    }
                    let Some(id) = super::vault::block_id(host, level, p) else { continue };
                    if injector_tier(&id).is_none() {
                        continue;
                    }
                    let facing = level.block_property(host, arr(p), "facing").and_then(|f| Dir::from_name(&f)).unwrap_or(Dir::Up);
                    cand.push((p, facing));
                }
            }
        }
    }
    let clear = |p: Pos| {
        let Some(id) = super::vault::block_id(host, level, p) else { return false };
        if injector_tier(&id).is_some() {
            return false;
        }
        if id == "minecraft:air" || id == "minecraft:cave_air" {
            return true;
        }
        let state = level.block_state(host, arr(p));
        !state.and_then(|s| host.block_states().is_solid_render(s)).unwrap_or(true)
    };
    rules::scan(core, &cand, r, c.fusion_min_distance, &clear)
}

fn injectors(host: &dyn Host, level: LevelRef, list: &[Pos]) -> Vec<Injector<ItemStack>> {
    list.iter().filter_map(|&p| {
        let id = super::vault::block_id(host, level, p)?;
        let tier = injector_tier(&id)?;
        let e = host.block_entity(level, arr(p))?;
        let item = e.item_slot(host, 0).ok().flatten();
        let energy = e.data(host).map(|d| get_l(&d, "E", 0)).unwrap_or(0);
        Some(Injector { pos: p, tier, item, energy })
    }).collect()
}

/// The recipe the core and its injectors match now, with the injector index per ingredient.
fn matching(host: &dyn Host, catalyst: &Option<ItemStack>, inj: &[Injector<ItemStack>]) -> Option<(rules::Recipe<Ing>, Vec<usize>)> {
    let cat = catalyst.as_ref()?;
    let all = recipes(host);
    for r in all.iter() {
        if !r.catalyst.0.test(host, cat) || cat.count() < r.catalyst_count {
            continue;
        }
        let m = |g: &Ing, s: &ItemStack| g.0.test(host, s);
        if let Some(pairs) = rules::match_injectors(&r.ingredients, inj, &m) {
            return Some((r.clone(), pairs));
        }
    }
    None
}

fn output_fits(host: &dyn Host, output: &Option<ItemStack>, result: &ItemStack) -> bool {
    match output {
        None => true,
        Some(o) => {
            o.is_stackable_with(result) && o.count() + result.count() <= host.max_stack_size(o.item()).unwrap_or(64).min(64)
        }
    }
}

fn status_code(s: &Status) -> i32 {
    match s {
        Status::NoRecipe => 0,
        Status::TooClose => 1,
        Status::TierTooLow => 2,
        Status::OutputObstructed => 3,
        Status::Ready => 4,
        Status::Charging(_) => 5,
        Status::Crafting(_) => 6,
        Status::Cancelled => 7,
    }
}

pub(crate) fn status_key(code: i32) -> &'static str {
    ["no_recipe", "too_close", "tier_too_low", "output_obstructed", "ready", "charging", "crafting", "cancelled"]
        .get(code as usize).copied().unwrap_or("no_recipe")
}

fn cycle_of(nbt: &Compound) -> Cycle {
    match get_i(nbt, "state", 0) {
        1 => Cycle::Charging { energy: get_l(nbt, "energy", 0), recipe: get_s(nbt, "recipe") },
        2 => Cycle::Crafting { energy: get_l(nbt, "energy", 0), recipe: get_s(nbt, "recipe"), counter: get_i(nbt, "counter", 0), time: get_i(nbt, "time", 1) },
        3 => Cycle::Cancelled,
        _ => Cycle::Idle,
    }
}

fn set_cycle(nbt: &mut Compound, c: &Cycle) {
    match c {
        Cycle::Idle => set_i(nbt, "state", 0),
        Cycle::Charging { energy, recipe } => {
            set_i(nbt, "state", 1);
            set_l(nbt, "energy", *energy);
            set_s(nbt, "recipe", recipe);
        }
        Cycle::Crafting { energy, recipe, counter, time } => {
            set_i(nbt, "state", 2);
            set_l(nbt, "energy", *energy);
            set_s(nbt, "recipe", recipe);
            set_i(nbt, "counter", *counter);
            set_i(nbt, "time", *time);
        }
        Cycle::Cancelled => set_i(nbt, "state", 3),
    }
}

fn set_injector(host: &mut dyn ServerHost, level: LevelRef, p: Pos, target: i64, rate: i64, core: Option<Pos>) {
    if let Some(e) = host.block_entity(level, arr(p)) {
        let mut c = Compound::new();
        set_l(&mut c, "target", target);
        set_l(&mut c, "rate", rate);
        if let Some(core) = core {
            set_pos(&mut c, "core", Some(core));
        }
        let _ = e.merge_data(host, c);
    }
}

fn stop_charging(host: &mut dyn ServerHost, level: LevelRef, list: &[Pos]) {
    for &p in list {
        set_injector(host, level, p, 0, 0, None);
    }
}

/// The core's tick.
pub(crate) fn core_tick(host: &mut dyn ServerHost, level: LevelRef, core: Pos, fields: &mut mod_api::item::containers::ModBlockEntityFields) {
    if fields.data.len() < DATA {
        fields.data.resize(DATA, 0);
    }
    if fields.items.len() < 2 {
        fields.items.resize(2, None);
    }
    let nbt = &mut fields.nbt;
    let t = level.game_time(&*host).unwrap_or(0);
    let mut cycle = cycle_of(nbt);
    // The injector list: refreshed while idle (every 10 ticks), never while crafting.
    let mut list = get_positions(nbt, "inj");
    let mut too_close = get_b(nbt, "too_close");
    if !cycle.running() && (t % 10 == 0 || !nbt.contains_key(&j("inj"))) {
        match find_injectors(&*host, level, core) {
            Scan::Found(l) => {
                list = l;
                too_close = false;
            }
            Scan::TooClose => {
                list = Vec::new();
                too_close = true;
            }
        }
        set_positions(nbt, "inj", &list);
        set_b(nbt, "too_close", too_close);
    }
    let inj = injectors(&*host, level, &list);
    let catalyst = fields.items[S_CATALYST].clone();
    let output = fields.items[S_OUTPUT].clone();
    let found = if too_close { None } else { matching(&*host, &catalyst, &inj) };
    let start_status = match &found {
        None if too_close => Status::TooClose,
        None => Status::NoRecipe,
        Some((r, _)) => {
            let result = stack_of(&*host, &r.result, r.result_count);
            let fits = result.as_ref().is_some_and(|res| output_fits(&*host, &output, res));
            rules::can_start(r.tier, &inj, fits)
        }
    };
    // Craft button pressed?
    if with_state(|s| s.craft_requests.remove(&(level, core))) && !cycle.running() && start_status == Status::Ready
        && let Some((r, _)) = &found
    {
        let lowest = rules::lowest_tier(&inj).unwrap_or(Tier::Solarium);
        let cfg = super::config();
        for i in &inj {
            if i.item.is_some() {
                let (e, rate) = rules::targets(r.energy, r.ingredients.len(), inj.len(), cfg.fusion_charge_ticks[i.tier.index()]);
                set_injector(host, level, i.pos, e, rate, Some(core));
            }
        }
        let _ = lowest;
        cycle = Cycle::Charging { energy: r.energy, recipe: r.id.clone() };
    }
    let total: i64 = inj.iter().map(|i| i.energy).sum();
    let mut status = start_status.clone();
    match cycle.clone() {
        Cycle::Charging { energy, recipe } => {
            if found.as_ref().is_none_or(|(r, _)| r.id != recipe) || start_status != Status::Ready {
                stop_charging(host, level, &list);
                cycle = Cycle::Cancelled;
                status = Status::Cancelled;
            } else if total >= energy {
                let lowest = rules::lowest_tier(&inj).unwrap_or(Tier::Solarium);
                let time = super::config().fusion_craft_ticks[lowest.index()];
                stop_charging(host, level, &list);
                cycle = Cycle::Crafting { energy, recipe, counter: 0, time };
                status = Status::Crafting(0);
            } else {
                status = Status::Charging((rules::charge_progress(total, energy) * 1000.0) as u32);
            }
        }
        Cycle::Crafting { energy, recipe, counter, time } => {
            if found.as_ref().is_none_or(|(r, _)| r.id != recipe) || start_status != Status::Ready {
                cycle = Cycle::Cancelled;
                status = Status::Cancelled;
            } else if counter + 1 >= time {
                if let Some((r, pairs)) = &found {
                    complete(host, level, core, r, pairs, &inj, &mut fields.items);
                }
                cycle = Cycle::Idle;
                status = Status::NoRecipe;
            } else {
                cycle = Cycle::Crafting { energy, recipe, counter: counter + 1, time };
                status = Status::Crafting(((counter + 1) as f64 / time as f64 * 1000.0) as u32);
            }
        }
        Cycle::Cancelled => {
            // Stays "cancelled" until something changes enough to show a new status.
            if start_status != Status::Ready {
                cycle = Cycle::Idle;
            } else {
                status = Status::Cancelled;
            }
        }
        Cycle::Idle => {}
    }
    let nbt = &mut fields.nbt;
    set_cycle(nbt, &cycle);
    let progress = match status {
        Status::Charging(p) | Status::Crafting(p) => p as i32,
        _ => 0,
    };
    let code = status_code(&status);
    fields.data[D_STATUS] = code;
    fields.data[D_PROGRESS] = progress;
    fields.data[D_READY] = (start_status == Status::Ready && !cycle.running()) as i32;
    fields.data[D_INJECTORS] = list.len() as i32;
    let cmp = cycle.comparator(fields.items[S_OUTPUT].is_some(), start_status == Status::Ready) as i32;
    if get_i(nbt, "cmp", 0) != cmp {
        set_i(nbt, "cmp", cmp);
        with_state(|s| s.comparator.insert((level, core), cmp));
        if let Some(state) = level.block_state(&*host, arr(core)) {
            let _ = level.update_neighbors(host, arr(core), state, NeighbourUpdate::Neighbours);
        }
    }
    if get_i(nbt, "status", -1) != code {
        set_i(nbt, "status", code);
        sync_at(host, arr(core));
    }
}

/// Whether `core_tick` on a tick with no injector scan (not a multiple of 10, the list saved) and no Craft press
/// would change nothing: idle, no catalyst (no recipe can match, whatever the injectors hold), no output (comparator
/// 0), and the status, the comparator and the screen's numbers already as the tick writes them.
fn core_idle(v: &BlockEntityView<'_>) -> bool {
    let (n, d) = (v.nbt(), v.data_slots());
    if v.item_slots() < 2 || v.item_slot(S_CATALYST as u32).is_some() || v.item_slot(S_OUTPUT as u32).is_some() || d.len() < DATA {
        return false;
    }
    let status = if get_b(n, "too_close") { Status::TooClose } else { Status::NoRecipe };
    let code = status_code(&status);
    n.contains_key(&j("inj"))
        && is_int(n, "state", 0)
        && get_i(n, "cmp", 0) == 0
        && get_i(n, "status", -1) == code
        && d[D_STATUS] == code
        && d[D_PROGRESS] == 0
        && d[D_READY] == 0
        && d[D_INJECTORS] == get_positions(n, "inj").len() as i32
}

fn complete(host: &mut dyn ServerHost, level: LevelRef, core: Pos, r: &rules::Recipe<Ing>, pairs: &[usize],
            inj: &[Injector<ItemStack>], items: &mut [Option<ItemStack>]) {
    // Each consumed ingredient takes one item from its injector (a crafting remainder stays) and empties its charge.
    for (gi, &ii) in pairs.iter().enumerate() {
        let injector = &inj[ii];
        let consume = r.ingredients[gi].1;
        if let Some(e) = host.block_entity(level, arr(injector.pos)) {
            if consume && let Some(item) = &injector.item {
                let remainder = host.item_crafting_remainder(item);
                let next = if item.count() > 1 { with_count(item, item.count() - 1) } else { remainder };
                let _ = host.transaction(|host, tx| e.set_item_slot(host, tx, 0, next.clone()).map(|_| ()).map_err(|_| ()));
            }
            let mut c = Compound::new();
            set_l(&mut c, "E", 0);
            let _ = e.merge_data(host, c);
        }
    }
    let Some(catalyst) = items[S_CATALYST].clone() else { return };
    let Some(mut result) = stack_of(&*host, &r.result, r.result_count) else { return };
    // Modular item upgrades keep enchantments, modules (same cells) and energy.
    super::items::upgrade_transfer(&*host, &catalyst, &mut result);
    items[S_CATALYST] = if catalyst.count() > r.catalyst_count { with_count(&catalyst, catalyst.count() - r.catalyst_count) } else { None };
    items[S_OUTPUT] = match items[S_OUTPUT].take() {
        None => Some(result),
        Some(o) => with_count(&o, o.count() + result.count()),
    };
    let at = centre(core);
    let _ = level.play_sound(host, "sunnyevolution:fusion_complete", at, SoundSource::Blocks, 2.0, 1.0, None);
    if let Some(k) = super::PARTICLES.get().map(|p| p.end_rod) {
        let _ = level.send_particles(host, &ParticleOptions::simple(k), None, at, [0.6, 0.6, 0.6], 0.15, 80);
    }
}

// ---- Injectors ---------------------------------------------------------------------------------------------------

/// The injector's ENERGY: accepts only while its core charges it, at most `rate` per tick up to `target`.
pub(crate) struct InjectorEnergy(pub BlockSide);

impl EnergyHandler for InjectorEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| crate::logic::energy::report_edge(get_l(&d, "E", 0)) as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.0.level, self.0.pos).and_then(|e| e.data(&*host)).map_or(0, |d| crate::logic::energy::report_edge(get_l(&d, "target", 0).max(get_l(&d, "E", 0))) as u32)
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(e) = host.block_entity(self.0.level, self.0.pos) else { return Ok(0) };
        let Some(d) = e.data(&*host) else { return Ok(0) };
        let t = self.0.level.game_time(&*host).unwrap_or(0) as i64;
        let taken_now = if get_l(&d, "tick", -1) == t { get_l(&d, "taken", 0) } else { 0 };
        let stored = get_l(&d, "E", 0);
        let rate = get_l(&d, "rate", 0) - taken_now;
        let n = rules::accept(stored, get_l(&d, "target", 0), rate.max(0), amount as i64);
        if n > 0 {
            let mut c = Compound::new();
            set_l(&mut c, "E", stored + n);
            set_l(&mut c, "tick", t);
            set_l(&mut c, "taken", taken_now + n);
            let _ = e.merge_data(host, c);
        }
        Ok(n as u32)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for InjectorPart {
    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        // Placed facing away from the face clicked (pointing at the core).
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = event.context.face;
        level.state_with_property(event.state, "facing", dir_of(face).name()).map(Some)
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        injector_use(host, event.click.player, event.click.hand, pos(event.click.pos), None)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        let held = event.click.stack.cloned();
        injector_use(host, event.click.player, event.click.hand, pos(event.click.pos), held)
    }
}

fn injector_use(host: &mut dyn ServerHost, player: u128, hand: Hand, p: Pos, held: Option<ItemStack>) -> Option<InteractionResult> {
    let pl = host.player(player)?;
    let level = pl.level(&*host)?;
    let e = host.block_entity(level, arr(p))?;
    let mut nbt = e.data(&*host)?;
    if sneaking(&*host, pl) {
        let single = !get_b(&nbt, "single");
        set_b(&mut nbt, "single", single);
        let _ = e.replace_data(host, nbt);
        let _ = pl.tell(host, green(tr(if single { "msg.sunnyevolution.injector.single" } else { "msg.sunnyevolution.injector.multi" })));
        return Some(InteractionResult::SuccessServer);
    }
    let inside = e.item_slot(&*host, 0).ok().flatten();
    let hand_place = ItemPlace::PlayerHand { player, hand };
    match (inside, held) {
        (None, Some(h)) => {
            let n = if get_b(&nbt, "single") { 1 } else { h.count().min(64) };
            let one = with_count(&h, n)?;
            let res = ItemResource::of(&h);
            let _ = host.transaction(|host, tx| {
                if hand_place.extract(host, tx, &res, n) != Ok(n) {
                    return Err(());
                }
                e.set_item_slot(host, tx, 0, Some(one.clone())).map(|_| ()).map_err(|_| ())
            });
        }
        (Some(item), None) => {
            let _ = host.transaction(|host, tx| {
                e.set_item_slot(host, tx, 0, None).map_err(|_| ())?;
                if hand_place.insert(host, tx, &ItemResource::of(&item), item.count()) != Ok(item.count()) {
                    return Err(());
                }
                Ok(())
            });
        }
        (Some(item), Some(_)) => {
            let _ = host.transaction(|host, tx| e.set_item_slot(host, tx, 0, None).map(|_| ()).map_err(|_| ()));
            let at = pl.entity().position(&*host).unwrap_or(centre(p));
            let _ = level.spawn_item(host, at[0], at[1], at[2], item, 0);
        }
        (None, None) => return None,
    }
    sync_at(host, arr(p));
    Some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for InjectorPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        for k in ["E", "target", "core"] {
            if let Some(v) = event.entity.nbt().get(&j(k)) {
                c.insert(j(k), v.clone());
            }
        }
        Some(c)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        super::screens::render_injector(host, event);
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Core {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        open(host, event.click.player, pos(event.click.pos))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        // Server-only, as before the hook fired on both sides.
        let HostSide::Server(host) = side else { return None };
        open(host, event.click.player, pos(event.click.pos))
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let key = [event.pos.x, event.pos.y, event.pos.z];
        event.output = with_state(|s| s.comparator.iter().find(|((_, p), _)| arr(*p) == key).map(|(_, v)| *v)).unwrap_or(0);
    }
}

fn open(host: &mut dyn ServerHost, player: u128, p: Pos) -> Option<InteractionResult> {
    let pl = host.player(player)?;
    let level = pl.level(&*host)?;
    let e = host.block_entity(level, arr(p))?;
    // The injector list is refreshed when the screen opens.
    if let Some(mut nbt) = e.data(&*host) {
        remove(&mut nbt, "inj");
        let _ = e.replace_data(host, nbt);
    }
    matches!(pl.open_menu(host, e), Ok(true)).then_some(InteractionResult::SuccessServer)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Core {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): between the 10-tick injector scans an empty, idle core with no Craft press waiting
        // shows the same status every tick.
        if let Some((at, true)) = event.subject.with_view(|v| (v.position(), core_idle(&v))) {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else { return };
            let p = pos(at);
            if level.game_time(&*host).unwrap_or(0) % 10 != 0 && !with_state(|s| s.craft_requests.contains(&(level, p))) {
                return;
            }
        }
        tick_on_fields(&mut event.subject, |host, p, fields| {
            let Some(level) = host.level(host.dimension()) else { return };
            core_tick(host, level, p, fields);
        });
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render_core(host, event);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut c = Compound::new();
        for k in ["inj", "state", "status"] {
            if let Some(v) = event.entity.nbt().get(&j(k)) {
                c.insert(j(k), v.clone());
            }
        }
        Some(c)
    }
}

/// The Craft button (server): checked in the core's next tick.
pub(crate) fn menu_button(host: &mut dyn ServerHost, uuid: u128, level: LevelRef, core: Pos, id: i32) {
    if id != B_CRAFT {
        return;
    }
    let Some(player) = host.player(uuid) else { return };
    let at = player.entity().position(&*host).unwrap_or([0.0; 3]);
    let c = centre(core);
    let d2 = (at[0] - c[0]).powi(2) + (at[1] - c[1]).powi(2) + (at[2] - c[2]).powi(2);
    if d2 > 64.0 || player.level(&*host) != Some(level) {
        return;
    }
    with_state(|s| s.craft_requests.insert((level, core)));
}

// ---- Field guide scene (GuideME) ----------------------------------------------------------------------------------
//
// A guide scene has no level and no item slots: the core and the injectors read their items from the scene SNBT
// (`guide:1`; the core's `catalyst` and `result`, each injector's `item` and `core`, the core's scene position) and
// play one craft on a loop on the animation clock, in step on every block: the items rest, the injectors charge (a
// glow grows on each pedestal), the craft runs (the ingredients spiral into the core while sparks circle it), a burst,
// then the result turns in the core until the loop starts again.

/// One loop of the guide's craft, in ticks, and when its phases start.
pub(crate) const GUIDE_LOOP: f64 = 240.0;
pub(crate) const GUIDE_CHARGE: f64 = 20.0;
pub(crate) const GUIDE_CRAFT: f64 = 100.0;
pub(crate) const GUIDE_DONE: f64 = 170.0;
/// How long one ingredient takes to fly to the core.
const GUIDE_FLIGHT: f64 = 55.0;

const GLOW_SPRITE: &str = "sunnyevolution:block/energy_core/stabilizer_sphere";
const SPARK_SPRITE: &str = "sunnyevolution:block/crafting/fusion_particle";

type V3 = [f64; 3];

/// Where `t` (the animation clock) is in the guide's loop.
pub(crate) fn guide_time(t: f64) -> f64 {
    t.rem_euclid(GUIDE_LOOP)
}

/// How far `x` is from `a` to `b`, 0..1.
fn ramp(x: f64, a: f64, b: f64) -> f64 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// Smooth start and stop.
fn ease(k: f64) -> f64 {
    k * k * (3.0 - 2.0 * k)
}

fn f3(v: V3) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

/// `p + r (a cos ang + b sin ang)`: a point on the circle of radius `r` around `p` in the plane of `a` and `b`.
fn around(p: V3, a: V3, b: V3, r: f64, ang: f64) -> V3 {
    let (c, s) = (ang.cos(), ang.sin());
    [p[0] + r * (a[0] * c + b[0] * s), p[1] + r * (a[1] * c + b[1] * s), p[2] + r * (a[2] * c + b[2] * s)]
}

/// Two unit vectors at right angles to `n` and to each other.
fn perp(n: V3) -> (V3, V3) {
    let unit = |v: V3| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let n = unit(n);
    let up = if n[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let a = unit(cross(n, up));
    (a, cross(n, a))
}

/// A stack named in a guide scene's SNBT: an item id string (count from `<key>_count`, default 1) or a stack compound
/// (`{id:"...",count:1}`).
pub(crate) fn guide_stack(host: &dyn ClientHost, nbt: &Compound, key: &str) -> Option<ItemStack> {
    match nbt.get(&j(key))? {
        Tag::String(s) => stack_of(host, &s.to_string_lossy(), get_i(nbt, &format!("{key}_count"), 1).max(1) as u32),
        Tag::Compound(c) => ItemStack::from_nbt(host, c),
        _ => None,
    }
}

/// A small ball of `sprite` at `c` (blocks, in the block's frame), radius `r`.
fn ball(draw: &mut dyn BlockEntityDrawContext, sprite: &str, c: [f32; 3], r: f32, tint: u32) {
    use std::f32::consts::PI;
    if r <= 0.001 {
        return;
    }
    let (rings, segs) = (6usize, 10usize);
    let pt = |i: usize, k: usize| {
        let th = PI * i as f32 / rings as f32;
        let ph = 2.0 * PI * k as f32 / segs as f32;
        [c[0] + r * th.sin() * ph.cos(), c[1] + r * th.cos(), c[2] + r * th.sin() * ph.sin()]
    };
    for i in 0..rings {
        for k in 0..segs {
            let uv = [k as f32 / segs as f32 * 16.0, i as f32 / rings as f32 * 16.0, (k + 1) as f32 / segs as f32 * 16.0, (i + 1) as f32 / rings as f32 * 16.0];
            draw.quad(sprite, [pt(i, k), pt(i + 1, k), pt(i + 1, k + 1), pt(i, k + 1)], uv, tint);
        }
    }
}

/// `stack` standing at `at`, turned `deg` about the vertical, scaled by `size` (its Fixed display).
fn guide_item(draw: &mut dyn BlockEntityDrawContext, stack: &ItemStack, at: [f32; 3], deg: f32, size: f32) {
    if size <= 0.001 {
        return;
    }
    draw.push();
    draw.translate(at);
    draw.rotate_about([0.0, 1.0, 0.0], deg, [0.0, 0.0, 0.0]);
    draw.scale([size, size, size]);
    draw.item(stack, ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}

/// The fusion core's look. Only a guide scene draws it: in the world the core is its block model, and the end of a
/// craft shows as particles (`complete`).
pub(crate) fn render_core(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let nbt = event.entity.nbt();
    if !get_b(nbt, "guide") {
        // Nothing to draw in the world: the empty draw is kept, so the engine stops calling here (perf budget).
        keep_world(event);
        return;
    }
    let catalyst = guide_stack(host, nbt, "catalyst");
    let result = guide_stack(host, nbt, "result");
    let draw = &mut *event.draw;
    let t = draw.animation_time();
    let g = guide_time(t);
    let c = [0.5f32, 0.5, 0.5];
    let turn = (t * 2.0).rem_euclid(360.0) as f32;
    // The catalyst until the craft completes (shrinking a little as the ingredients pour in), then the result popping
    // in; it fades out at the loop's end so the catalyst can come back.
    if g < GUIDE_DONE {
        let size = 0.7 * ramp(g, 0.0, 10.0) * (1.0 - 0.3 * ramp(g, GUIDE_CRAFT, GUIDE_DONE));
        if let Some(s) = &catalyst {
            guide_item(draw, s, c, turn, size as f32);
        }
    } else if let Some(s) = &result {
        let k = ramp(g, GUIDE_DONE, GUIDE_DONE + 10.0);
        let size = 0.8 * (k + 0.25 * (std::f64::consts::PI * k).sin()) * (1.0 - ramp(g, GUIDE_LOOP - 10.0, GUIDE_LOOP));
        guide_item(draw, s, c, turn, size as f32);
    }
    draw.unlit(true);
    draw.set_light(0xF000F0);
    // While crafting: sparks circling the core on two tilted rings, faster and bigger as the ingredients arrive.
    if (GUIDE_CRAFT..GUIDE_DONE).contains(&g) {
        let k = ramp(g, GUIDE_CRAFT, GUIDE_DONE);
        let spin = (g - GUIDE_CRAFT) * (0.08 + 0.12 * k);
        for i in 0..8 {
            let a = spin + i as f64 * std::f64::consts::FRAC_PI_4;
            let r = 0.72 - 0.12 * k;
            let tilt = if i % 2 == 0 { 0.35 } else { -0.35 };
            let p = [0.5 + r * a.cos(), 0.5 + tilt * r * a.sin(), 0.5 + r * a.sin()];
            ball(draw, GLOW_SPRITE, f3(p), (0.03 + 0.035 * k) as f32, 0xFFC860);
        }
    }
    // Completion: a flash in the core and sparks thrown out in 14 directions, shrinking as they go.
    if (GUIDE_DONE..GUIDE_DONE + 20.0).contains(&g) {
        let k = ramp(g, GUIDE_DONE, GUIDE_DONE + 20.0);
        ball(draw, GLOW_SPRITE, c, (0.5 * (1.0 - k)) as f32, 0xFFF0C0);
        let r = 0.3 + 1.5 * ease(k);
        for i in 0..14 {
            // The 6 faces, then the 8 corners.
            let d: V3 = if i < 6 {
                let o = Dir::ALL[i].offset();
                [o.x as f64, o.y as f64, o.z as f64]
            } else {
                let s = |bit: usize| if (i - 6) & bit != 0 { 0.577 } else { -0.577 };
                [s(1), s(2), s(4)]
            };
            let p = [0.5 + d[0] * r, 0.5 + d[1] * r, 0.5 + d[2] * r];
            ball(draw, SPARK_SPRITE, f3(p), (0.08 * (1.0 - k)) as f32, 0xFFFFFF);
        }
    }
    draw.unlit(false);
}

/// Where an injector shows its item, in its block's frame: just in front of the pedestal, toward `facing` (the core).
pub(crate) fn injector_item_spot(facing: Dir) -> [f32; 3] {
    let f = facing.offset();
    [0.5 + 0.3 * f.x as f32, 0.5 + 0.3 * f.y as f32, 0.5 + 0.3 * f.z as f32]
}

/// An injector in a guide scene: its ingredient resting in front of the pedestal, the charge glow growing, then the
/// ingredient spiralling into the core with a short trail. `facing` points at the core; `pos` is the scene position
/// and the SNBT's `core` the core's.
pub(crate) fn render_injector_guide(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, nbt: &Compound, pos: [i32; 3], facing: Dir) {
    let item = guide_stack(host, nbt, "item");
    let core = super::reactor_fx::guide_ints(nbt, "core");
    let t = draw.animation_time();
    let g = guide_time(t);
    let f = facing.offset();
    let fv = [f.x as f64, f.y as f64, f.z as f64];
    let spot = injector_item_spot(facing);
    let rest = [spot[0] as f64, spot[1] as f64, spot[2] as f64];
    // The glow sits on the pedestal's top (7/16 from its back).
    let pad = [0.5 + 0.05 * fv[0], 0.5 + 0.05 * fv[1], 0.5 + 0.05 * fv[2]];
    let target = if core.len() == 3 {
        [(core[0] - pos[0]) as f64 + 0.5, (core[1] - pos[1]) as f64 + 0.5, (core[2] - pos[2]) as f64 + 0.5]
    } else {
        [rest[0] + 3.0 * fv[0], rest[1] + 3.0 * fv[1], rest[2] + 3.0 * fv[2]]
    };
    let turn = (t * 3.0).rem_euclid(360.0) as f32;
    // Charging: a glow on the pedestal that grows with the charge and fades once the craft starts, and three sparks
    // circling the ingredient, closing in as it fills.
    if (GUIDE_CHARGE..GUIDE_CRAFT + 10.0).contains(&g) {
        let k = ramp(g, GUIDE_CHARGE, GUIDE_CRAFT);
        let fade = 1.0 - ramp(g, GUIDE_CRAFT, GUIDE_CRAFT + 10.0);
        let pulse = 1.0 + 0.12 * (t * 0.6).sin();
        draw.unlit(true);
        draw.set_light(0xF000F0);
        ball(draw, GLOW_SPRITE, f3(pad), ((0.03 + 0.11 * k) * fade * pulse) as f32, 0xFFAA33);
        let (a, b) = perp(fv);
        for i in 0..3 {
            let ang = t * 0.25 + i as f64 * 2.0 * std::f64::consts::FRAC_PI_3;
            ball(draw, SPARK_SPRITE, f3(around(rest, a, b, 0.32 - 0.12 * k, ang)), (0.035 * fade) as f32, 0xFFFFFF);
        }
        draw.unlit(false);
    }
    let Some(stack) = item else { return };
    // Each injector lets go a few ticks after another (by its position).
    let delay = ((pos[0].abs() + 3 * pos[1].abs() + 7 * pos[2].abs()) % 4) as f64 * 5.0;
    let start = GUIDE_CRAFT + delay;
    if g < start {
        guide_item(draw, &stack, spot, turn, (0.4 * ramp(g, 0.0, 10.0)) as f32);
        return;
    }
    let k = ramp(g, start, start + GUIDE_FLIGHT);
    if k >= 1.0 {
        return;
    }
    // Flying: along the line to the core, swinging out on a spiral around it, shrinking as it nears.
    let dir = [target[0] - rest[0], target[1] - rest[1], target[2] - rest[2]];
    let (a, b) = perp(dir);
    let swirl = (pos[0] + pos[2]) as f64;
    let at = |k: f64| {
        let e = ease(k);
        let line = [rest[0] + dir[0] * e, rest[1] + dir[1] * e, rest[2] + dir[2] * e];
        around(line, a, b, 0.6 * (std::f64::consts::PI * k).sin(), k * 3.0 * std::f64::consts::PI + swirl)
    };
    guide_item(draw, &stack, f3(at(k)), turn * 2.0, (0.4 * (1.0 - 0.65 * k)) as f32);
    draw.unlit(true);
    draw.set_light(0xF000F0);
    for i in 1..=4 {
        let kk = k - i as f64 * 0.035;
        if kk > 0.0 {
            ball(draw, SPARK_SPRITE, f3(at(kk)), (0.05 - 0.009 * i as f64) as f32, 0xFFFFFF);
        }
    }
    draw.unlit(false);
}
