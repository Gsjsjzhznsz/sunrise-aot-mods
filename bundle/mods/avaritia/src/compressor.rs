//! `TileEntityCompressor`, `ContainerCompressor` and `CompressorManager`: the Neutronium Compressor.
//!
//! - Slot 0 the input, slot 1 the output. The top face reaches the input, every other face the output; hoppers put
//!   into the input only (`isItemValidForSlot`: anything while idle, then only what makes the singularity in
//!   progress) and take from the output only, never through the top (`canExtractItem`).
//! - Each tick the input is poured into the recipe's count (`avaritia:compressor` recipes, the cost balanced by
//!   `Config::compressor_cost`); a full count makes one of the result in the output, if it fits.
//! - The singularity in progress, the count and the ingredient's name are saved (`Processing`, `Progress`,
//!   `Ingredient`); the count's target comes from the recipe on load, and progress whose recipe is gone is dropped,
//!   as `readCustomNBT` does.
//! - The menu (`avaritia:neutronium_compressor`) has four data slots, the count and its target in 15-bit halves
//!   (block menus send signed shorts); the ingredient's id goes to the client in the update tag for the screen's
//!   name line.

use mod_api::serde_json::Value;
use mod_api::*;
use std::ops::Range;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub(crate) const BLOCK: &str = "avaritia:neutronium_compressor";
pub(crate) const MENU: &str = "avaritia:neutronium_compressor";
pub(crate) const RECIPE_TYPE: &str = "avaritia:compressor";
pub(crate) const INPUT: usize = 0;
pub(crate) const OUTPUT: usize = 1;
pub(crate) const DATA_SLOTS: usize = 4;
pub(crate) const PROCESSING: &str = "Processing";
pub(crate) const PROGRESS: &str = "Progress";
pub(crate) const INGREDIENT: &str = "Ingredient";

// ---- The machine, without the game.

/// What the compressor is making (`processing`, `progress`, `target`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Work<K> {
    pub processing: Option<K>,
    pub progress: i32,
    pub target: i32,
}

/// A stack the tick sees: its item, its count, and the most its slot holds of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Held<K> {
    pub item: K,
    pub count: u32,
    pub max: u32,
}

/// What a tick did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tick<K> {
    /// How many of the input were used.
    pub used: u32,
    /// What went into the output, and how many.
    pub made: Option<(K, u32)>,
    /// The work started on this tick's input: its result, so the caller can name the ingredient.
    pub started: Option<K>,
    /// Anything changed (`markDirty`).
    pub changed: bool,
}

/// One `updateEntity`. `recipe` is the input's recipe: its result, how many the result stack holds, and the cost.
/// `result_count` is how many of `processing` one finished count makes.
pub(crate) fn step<K: Copy + PartialEq>(
    work: &mut Work<K>,
    input: Option<Held<K>>,
    output: Option<Held<K>>,
    recipe: Option<(K, i32)>,
    result_count: u32,
) -> Tick<K> {
    let mut out = Tick { used: 0, made: None, started: None, changed: false };
    let input_left = input.map_or(0, |i| i.count);
    if input_left > 0 && (work.processing.is_none() || work.progress < work.target) {
        if let Some((result, cost)) = recipe {
            if output.is_none_or(|o| o.item == result) {
                if work.processing.is_none() {
                    work.processing = Some(result);
                    work.target = cost;
                    out.started = Some(result);
                }
                if work.processing == Some(result) {
                    let needed = (work.target - work.progress).max(0) as u32;
                    if needed >= input_left {
                        work.progress += input_left as i32;
                        out.used = input_left;
                    } else {
                        work.progress = work.target;
                        out.used = needed;
                    }
                }
                out.changed = true;
            }
        }
    }
    if let Some(p) = work.processing {
        let fits = match output {
            None => true,
            Some(o) => o.item == p && o.count + result_count <= o.max,
        };
        if work.progress >= work.target && fits {
            out.made = Some((p, result_count));
            work.progress -= work.target;
            if work.progress == 0 {
                work.processing = None;
            }
            out.changed = true;
        }
    }
    out
}

/// `isItemValidForSlot(0, stack)`: anything while idle, then only what makes the singularity in progress.
pub(crate) fn accepts<K: PartialEq>(processing: Option<&K>, recipe_result: Option<&K>) -> bool {
    match processing {
        None => true,
        Some(p) => recipe_result == Some(p),
    }
}

/// The four menu data slots: progress and target, each as two 15-bit halves (the low half first).
pub(crate) fn data(progress: i32, target: i32) -> [i32; DATA_SLOTS] {
    let split = |v: i32| {
        let v = v.max(0);
        [v & 0x7FFF, (v >> 15) & 0x7FFF]
    };
    let [a, b] = split(progress);
    let [c, d] = split(target);
    [a, b, c, d]
}

/// The screen's side of [`data`].
pub(crate) fn undata(slots: &[i32]) -> Option<(i32, i32)> {
    let join = |lo: i32, hi: i32| (lo & 0x7FFF) | ((hi & 0x7FFF) << 15);
    match slots {
        [a, b, c, d, ..] => Some((join(*a, *b), join(*c, *d))),
        _ => None,
    }
}

/// `GUICompressor`'s arrow: `progress * 24 / target` pixels (it draws one more).
pub(crate) fn arrow(progress: i32, target: i32) -> i32 {
    if target <= 0 { 0 } else { (i64::from(progress) * 24 / i64::from(target)).clamp(0, 24) as i32 }
}

pub(crate) fn container() -> ModContainer {
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| vec![OUTPUT]);
    faces[1] = vec![INPUT]; // Up: `getAccessibleSlotsFromSide(1)` is the top slot.
    ModContainer {
        slots: 2,
        faces,
        inputs: vec![INPUT],
        outputs: vec![OUTPUT],
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum QuickMove {
    Input,
    Player(Range<usize>, bool),
}

/// ContainerCompressor.java:51-70. Player inventory indices are hotbar first.
fn quick_move_route(slot: usize, has_recipe: bool) -> Option<QuickMove> {
    match slot {
        INPUT => Some(QuickMove::Player(0..36, false)),
        OUTPUT => Some(QuickMove::Player(0..36, true)),
        2..38 if has_recipe => Some(QuickMove::Input),
        2..29 => Some(QuickMove::Player(0..9, false)),
        29..38 => Some(QuickMove::Player(9..36, false)),
        _ => None,
    }
}

pub(crate) fn quick_move(event: &mut MenuQuickMoveEvent<'_>) -> Flow {
    if event.container_slots != 2 {
        return Flow::Continue;
    }
    let Some(stack) = event.stack.clone() else { return Flow::Cancel };
    let host = event.subject.host();
    let Some(player) = host.players().acting_player() else { return Flow::Cancel };
    let has_recipe = event.slot >= 2 && table(host).for_input(stack.item()).is_some();
    let Some(route) = quick_move_route(event.slot, has_recipe) else { return Flow::Cancel };
    let max = crate::cluster::stack_limit(host, &stack);
    let moved = event.subject.transaction(|scope, _| -> Result<u32, ()> {
        match route {
            QuickMove::Input => scope.with_view(|mut view| {
                let input = view.item_slot(INPUT as u32);
                let mut slots = [input.as_ref().and_then(|s| s.to_owned())];
                if input.is_some() && slots[0].is_none() {
                    return Err(());
                }
                let left = crate::crafting::merge(&mut slots, &[0], &stack, stack.count(), max);
                if left < stack.count() {
                    let [input] = slots;
                    view.set_item_slot(INPUT as u32, input).map_err(|_| ())?;
                }
                Ok(left)
            }).ok_or(())?,
            QuickMove::Player(range, backwards) => {
                // Java's forward menu order is main inventory then hotbar.
                let mut order: Vec<usize> = (9..36).chain(0..9).filter(|s| range.contains(s)).collect();
                if backwards {
                    order.reverse();
                }
                let host = scope.host();
                let (inventory, blocked) = crate::dire::read_inventory(host, player).ok_or(())?;
                order.retain(|&slot| !blocked[slot]);
                let mut after = inventory.clone();
                let left = crate::crafting::merge(&mut after, &order, &stack, stack.count(), max);
                crate::dire::write_inventory(host, player, &inventory, &after)?;
                Ok(left)
            }
        }
    });
    if let Ok(left) = moved {
        let transferred = stack.count() - left;
        *event.stack = stack.shrink(transferred);
    }
    Flow::Cancel
}

// ---- The recipes, resolved against the game once per load of the recipe table.

struct Compiled {
    result: ItemStack,
    cost: i32,
    /// The ingredient's first item: the name the screen shows (`getIngredientName`).
    shown: Option<ItemKey>,
}

pub(crate) struct Table {
    source: Arc<[Recipe]>,
    recipes: Vec<Compiled>,
    /// Each input item's recipe, the first one listing it (`CompressorManager` takes the first match).
    by_input: HashMap<ItemKey, usize>,
    /// Each result's cost (`getPrice`).
    by_result: HashMap<ItemKey, usize>,
    /// The results by their saved id.
    result_ids: HashMap<String, ItemKey>,
}

/// The table, shared with `can_place_item` (which has no Host to build it).
static TABLE: Mutex<Option<Arc<Table>>> = Mutex::new(None);

/// `{"ingredient": <ingredient>, "cost": <count>, "result": <stack>}`.
pub(crate) fn parse(json: &Value) -> Option<(&Value, i32, &Value)> {
    let cost = i32::try_from(json.get("cost")?.as_i64()?).ok()?;
    Some((json.get("ingredient")?, cost, json.get("result")?))
}

fn compile(host: &dyn Host, recipe: &Recipe) -> Option<(Compiled, Vec<ItemKey>)> {
    let (ingredient, cost, result) = parse(recipe.json.as_ref())?;
    let ingredient = host.recipe_ingredient(&ingredient.to_string()).ok().flatten()?;
    let result = host.recipe_result(&result.to_string()).ok().flatten()?;
    let items = ingredient.item_keys(host).ok()?;
    let cost = crate::config::current().compressor_cost(cost);
    Some((Compiled { result, cost, shown: items.first().copied() }, items.to_vec()))
}

/// The table for the current recipes, rebuilt after a load or `/reload`.
pub(crate) fn table(host: &dyn Host) -> Arc<Table> {
    let source = host.recipes_of_type(RECIPE_TYPE);
    let mut t = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = t.as_ref().filter(|t| Arc::ptr_eq(&t.source, &source)) {
        return t.clone();
    }
    let mut recipes = Vec::new();
    let mut by_input = HashMap::new();
    let mut by_result = HashMap::new();
    let mut result_ids = HashMap::new();
    for r in source.iter() {
        let Some((c, items)) = compile(host, r) else { continue };
        let i = recipes.len();
        for item in items {
            by_input.entry(item).or_insert(i);
        }
        by_result.entry(c.result.item()).or_insert(i);
        if let Some(id) = c.result.item().id(host) {
            result_ids.entry(id.to_owned()).or_insert(c.result.item());
        }
        recipes.push(c);
    }
    let built = Arc::new(Table { source: source.clone(), recipes, by_input, by_result, result_ids });
    *t = Some(built.clone());
    built
}

impl Table {
    fn for_input(&self, item: ItemKey) -> Option<&Compiled> {
        self.by_input.get(&item).map(|&i| &self.recipes[i])
    }

    fn for_result(&self, item: ItemKey) -> Option<&Compiled> {
        self.by_result.get(&item).map(|&i| &self.recipes[i])
    }
}

// ---- The block entity.

fn get_int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

fn get_string(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn key_of(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

/// `updateEntity`.
pub(crate) fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((input, output, processing, progress, ingredient, handle)) = event.subject.with_view(|view| {
        let nbt = view.nbt();
        (
            view.item_slot(INPUT as u32).and_then(|s| s.to_owned()),
            view.item_slot(OUTPUT as u32).and_then(|s| s.to_owned()),
            get_string(nbt, PROCESSING),
            get_int(nbt, PROGRESS),
            get_string(nbt, INGREDIENT),
            view.handle(),
        )
    }) else {
        return;
    };
    let host = event.subject.host();
    let table = table(&*host);
    // The live stack's own limit (its `max_stack_size` component), as Java's `getMaxStackSize` on the stack.
    let held = |s: &ItemStack| Held { item: s.item(), count: s.count(), max: crate::cluster::stack_limit(&*host, s) };
    // `readCustomNBT`: the target is the price of what's in progress; with no recipe left for it, it's dropped.
    let processing_key = processing.as_deref().and_then(|id| key_of(&*host, id));
    let recipe_of_processing = processing_key.and_then(|k| table.for_result(k));
    let mut work = match (processing_key, recipe_of_processing) {
        (Some(k), Some(r)) => Work { processing: Some(k), progress, target: r.cost },
        _ => Work { processing: None, progress: 0, target: 0 },
    };
    let dropped = processing.is_some() && work.processing.is_none();
    let recipe = input.as_ref().and_then(|s| table.for_input(s.item()));
    let result_count = recipe_of_processing.or(recipe).map_or(1, |r| r.result.count());
    let step = step(
        &mut work,
        input.as_ref().map(held),
        output.as_ref().map(held),
        recipe.map(|r| (r.result.item(), r.cost)),
        result_count,
    );
    let ingredient = match (step.started, work.processing) {
        (Some(_), _) => recipe.and_then(|r| r.shown).and_then(|k| k.id(&*host)).map(str::to_owned),
        (None, None) => None,
        (None, Some(_)) => ingredient,
    };
    let processing_id = work.processing.and_then(|k| k.id(&*host)).map(str::to_owned);
    let made = match step.made {
        None => None,
        Some((item, n)) => {
            let stack = match &output {
                Some(o) => {
                    let mut o = o.clone();
                    o.grow(n).ok().map(|_| o)
                }
                None => recipe_of_processing.or(recipe).map(|r| r.result.clone()).or_else(|| ItemStack::new(item, n)),
            };
            // A result that can't be made leaves the tick undone: no progress is spent on it.
            let Some(stack) = stack else { return };
            Some(stack)
        }
    };
    let used = input.filter(|_| step.used > 0).map(|i| i.shrink(step.used));
    let slots = data(work.progress, work.target);
    // The slots and the saved progress change together or not at all (Java's fields can't refuse a stack; 26.3
    // slots can).
    let synced = event.subject.transaction(|scope, _| -> Result<bool, ()> {
        scope
            .with_view(|mut view| -> Result<bool, ()> {
                let old = (get_string(view.nbt(), PROCESSING), get_string(view.nbt(), INGREDIENT));
                if let Some(rest) = used {
                    view.set_item_slot(INPUT as u32, rest).map_err(|_| ())?;
                }
                if let Some(made) = made {
                    view.set_item_slot(OUTPUT as u32, Some(made)).map_err(|_| ())?;
                }
                let string = |s: &Option<String>| s.as_ref().map(|s| Tag::String(s.as_str().into()));
                view.set_nbt(PROCESSING.into(), string(&processing_id));
                view.set_nbt(PROGRESS.into(), work.processing.map(|_| Tag::Int(work.progress)));
                view.set_nbt(INGREDIENT.into(), work.processing.and(string(&ingredient)));
                view.set_data_slots(&slots);
                Ok(old != (processing_id.clone(), work.processing.and(ingredient.clone())))
            })
            .ok_or(())?
    });
    let Ok(synced) = synced else { return };
    if step.changed || dropped {
        let host = event.subject.host();
        let _ = handle.set_changed(host);
        // `VanillaPacketDispatcher.dispatchTEToNearbyPlayers`: the screen's ingredient name.
        if synced {
            let _ = handle.sync(host);
        }
    }
}

/// `getDescriptionPacket`: what the screen shows beside the data slots.
pub(crate) fn update_tag(event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
    let nbt = event.entity.nbt();
    let mut tag = Compound::new();
    for k in [PROCESSING, INGREDIENT] {
        if let Some(v) = nbt.get(&k.into()) {
            tag.insert(k.into(), v.clone());
        }
    }
    Some(tag)
}

/// `isItemValidForSlot` for hoppers and pipes.
pub(crate) fn can_place(event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
    if event.slot != INPUT {
        return Some(false);
    }
    let Some(processing) = get_string(&event.entity.nbt, PROCESSING) else {
        return Some(true);
    };
    let t = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.as_ref()?;
    let result = t.for_input(event.stack.item()).map(|r| r.result.item());
    let processing = t.for_result_id(&processing);
    Some(processing.is_some() && accepts(processing.as_ref(), result.as_ref()))
}

impl Table {
    /// The result item whose saved id is `id`, among the recipes' results (no Host here to look ids up).
    fn for_result_id(&self, id: &str) -> Option<ItemKey> {
        self.result_ids.get(id).copied()
    }
}

/// `BlockCompressor.breakBlock`: slots 0 and 1 scatter (the container's two slots).
pub(crate) fn before_removal(level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
    let stacks = [0, 1].map(|slot| event.entity.copy_item_slot(slot));
    crate::scatter::scatter(level, event.effects, event.pos, stacks);
}

#[cfg(test)]
mod tests {
    use super::*;

    const IRON: u8 = 1;
    const SING: u8 = 2;
    const GOLD_SING: u8 = 3;

    fn h(item: u8, count: u32) -> Option<Held<u8>> {
        Some(Held { item, count, max: 64 })
    }

    fn idle() -> Work<u8> {
        Work { processing: None, progress: 0, target: 0 }
    }

    /// Finished: nothing in progress (Java leaves `target` as it was).
    fn done(w: &Work<u8>) -> bool {
        w.processing.is_none() && w.progress == 0
    }

    #[test]
    fn a_whole_stack_goes_into_the_count() {
        let mut w = idle();
        let t = step(&mut w, h(IRON, 64), None, Some((SING, 400)), 1);
        assert_eq!(t.used, 64);
        assert_eq!(t.started, Some(SING));
        assert_eq!(t.made, None);
        assert!(t.changed);
        assert_eq!(w, Work { processing: Some(SING), progress: 64, target: 400 });
    }

    #[test]
    fn the_last_blocks_finish_it_and_the_rest_stay() {
        let mut w = Work { processing: Some(SING), progress: 394, target: 400 };
        let t = step(&mut w, h(IRON, 10), None, Some((SING, 400)), 1);
        assert_eq!(t.used, 6);
        assert_eq!(t.made, Some((SING, 1)));
        assert_eq!(t.started, None);
        assert!(done(&w));
        // Next tick the four left start the next one.
        let t = step(&mut w, h(IRON, 4), Some(Held { item: SING, count: 1, max: 64 }), Some((SING, 400)), 1);
        assert_eq!((t.used, t.made), (4, None));
        assert_eq!(w.progress, 4);
    }

    #[test]
    fn a_full_output_holds_the_finished_count() {
        let mut w = Work { processing: Some(SING), progress: 200, target: 200 };
        let t = step(&mut w, None, Some(Held { item: SING, count: 64, max: 64 }), None, 1);
        assert_eq!(t.made, None);
        assert!(!t.changed);
        assert_eq!(w.progress, 200);
        // Input waits too: the count is already full.
        let t = step(&mut w, h(IRON, 5), Some(Held { item: SING, count: 64, max: 64 }), Some((SING, 200)), 1);
        assert_eq!((t.used, t.made), (0, None));
        // Room again: it's made.
        let t = step(&mut w, None, Some(Held { item: SING, count: 63, max: 64 }), None, 1);
        assert_eq!(t.made, Some((SING, 1)));
        assert!(done(&w));
    }

    /// A world saved with the GTNH counts (iron 7296), part-way through, loads with the standalone target of 400.
    /// The tick restores `progress` and takes the target from the current recipe (`readCustomNBT`), so the progress
    /// is above the target. It completes: one singularity a tick while the output has room, each spending one target
    /// of the saved count, the remainder kept; then the input feeds again. Blocks already counted are not lost.
    #[test]
    fn saved_progress_above_a_lowered_target_completes() {
        let mut w = Work { processing: Some(SING), progress: 5000, target: 400 };
        // No input is taken while the count is already full.
        let t = step(&mut w, h(IRON, 64), None, Some((SING, 400)), 1);
        assert_eq!((t.used, t.made, t.changed), (0, Some((SING, 1)), true));
        assert_eq!(w.progress, 4600);
        let mut made = 1;
        let mut out = 1;
        while w.progress >= w.target {
            let t = step(&mut w, None, Some(Held { item: SING, count: out, max: 64 }), None, 1);
            assert_eq!(t.made, Some((SING, 1)));
            made += 1;
            out += 1;
        }
        assert_eq!((made, w.progress, w.processing), (12, 200, Some(SING)));
        // Then the input feeds the rest of the next one.
        let t = step(&mut w, h(IRON, 64), Some(Held { item: SING, count: out, max: 64 }), Some((SING, 400)), 1);
        assert_eq!((t.used, t.made, w.progress), (64, None, 264));
        // Exactly the target: one singularity, nothing left in progress.
        let mut w = Work { processing: Some(SING), progress: 400, target: 400 };
        let t = step(&mut w, None, None, None, 1);
        assert_eq!(t.made, Some((SING, 1)));
        assert!(done(&w));
        // With the output full it waits (not stuck): room again and it carries on.
        let mut w = Work { processing: Some(SING), progress: 7000, target: 400 };
        let full = Some(Held { item: SING, count: 64, max: 64 });
        let t = step(&mut w, h(IRON, 64), full, Some((SING, 400)), 1);
        assert_eq!((t.used, t.made, w.progress), (0, None, 7000));
        let t = step(&mut w, None, Some(Held { item: SING, count: 63, max: 64 }), None, 1);
        assert_eq!((t.made, w.progress), (Some((SING, 1)), 6600));
    }

    #[test]
    fn the_output_stacks_own_limit_decides_the_room() {
        // An output stack whose component caps it at 16 (not the item's 64) is full at 16.
        let mut w = Work { processing: Some(SING), progress: 10, target: 10 };
        let t = step(&mut w, None, Some(Held { item: SING, count: 16, max: 16 }), None, 1);
        assert_eq!(t.made, None);
        assert_eq!(w.progress, 10);
        let t = step(&mut w, None, Some(Held { item: SING, count: 15, max: 16 }), None, 1);
        assert_eq!(t.made, Some((SING, 1)));
    }

    #[test]
    fn a_cheap_recipe_starts_and_finishes_in_one_tick() {
        let mut w = idle();
        let t = step(&mut w, h(IRON, 64), None, Some((SING, 10)), 1);
        assert_eq!(t.used, 10);
        assert_eq!(t.started, Some(SING));
        assert_eq!(t.made, Some((SING, 1)));
        assert!(done(&w));
    }

    #[test]
    fn recipe_json_reads() {
        let j = mod_api::serde_json::json!({"type": "avaritia:compressor", "ingredient": "minecraft:iron_block",
            "cost": 400, "result": {"id": "avaritia:iron_singularity"}});
        let (i, c, r) = parse(&j).unwrap();
        assert_eq!((i.as_str(), c), (Some("minecraft:iron_block"), 400));
        assert_eq!(r["id"], "avaritia:iron_singularity");
        assert!(parse(&mod_api::serde_json::json!({"ingredient": "x", "result": {}})).is_none());
    }

    #[test]
    fn another_material_waits_while_one_is_in_progress() {
        let mut w = Work { processing: Some(SING), progress: 10, target: 400 };
        let t = step(&mut w, h(4, 64), None, Some((GOLD_SING, 200)), 1);
        assert_eq!(t.used, 0);
        // `markDirty` still runs in Java when the input has a recipe and the output is free.
        assert!(t.changed);
        assert_eq!(w.progress, 10);
    }

    #[test]
    fn nothing_starts_when_the_output_holds_something_else() {
        let mut w = idle();
        let t = step(&mut w, h(4, 64), Some(Held { item: SING, count: 1, max: 64 }), Some((GOLD_SING, 200)), 1);
        assert_eq!(t, Tick { used: 0, made: None, started: None, changed: false });
        assert_eq!(w, idle());
    }

    #[test]
    fn an_input_without_a_recipe_sits_there() {
        let mut w = idle();
        let t = step(&mut w, h(9, 64), None, None, 1);
        assert_eq!(t, Tick { used: 0, made: None, started: None, changed: false });
    }

    #[test]
    fn hoppers_feed_only_the_material_in_progress() {
        assert!(accepts::<u8>(None, None));
        assert!(accepts(None, Some(&SING)));
        assert!(accepts(Some(&SING), Some(&SING)));
        assert!(!accepts(Some(&SING), Some(&GOLD_SING)));
        assert!(!accepts(Some(&SING), None));
    }

    #[test]
    fn quick_move_routes_recipes_exclusively_to_input_and_other_items_across_inventory() {
        assert_eq!(quick_move_route(INPUT, true), Some(QuickMove::Player(0..36, false)));
        assert_eq!(quick_move_route(OUTPUT, false), Some(QuickMove::Player(0..36, true)));
        for slot in 2..38 {
            assert_eq!(quick_move_route(slot, true), Some(QuickMove::Input));
            let range = if slot < 29 { 0..9 } else { 9..36 };
            assert_eq!(quick_move_route(slot, false), Some(QuickMove::Player(range, false)));
        }
        assert_eq!(quick_move_route(38, true), None);
    }

    #[test]
    fn the_top_feeds_and_the_rest_drain() {
        let c = container();
        assert_eq!(c.faces[1], vec![INPUT]);
        for f in [0, 2, 3, 4, 5] {
            assert_eq!(c.faces[f], vec![OUTPUT]);
        }
        assert_eq!(c.inputs, vec![INPUT]);
        assert_eq!(c.outputs, vec![OUTPUT]);
    }

    #[test]
    fn data_slots_carry_counts_past_a_short() {
        for (p, t) in [(0, 0), (64, 400), (32767, 32768), (1 << 29, (1 << 30) - 1)] {
            let d = data(p, t);
            assert!(d.iter().all(|v| (0..=0x7FFF).contains(v)));
            assert_eq!(undata(&d), Some((p, t)));
        }
        assert_eq!(undata(&[1, 2]), None);
    }

    #[test]
    fn the_arrow_fills_24_pixels() {
        assert_eq!(arrow(0, 400), 0);
        assert_eq!(arrow(200, 400), 12);
        assert_eq!(arrow(400, 400), 24);
        // Saved progress above a lowered target draws a full arrow, not past it.
        assert_eq!(arrow(7000, 400), 24);
        assert_eq!(arrow(5, 0), 0);
    }
}
