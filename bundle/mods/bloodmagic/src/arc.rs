//! The Alchemical Reaction Chamber (BlockAlchemicalReactionChamber, TileAlchemicalReactionChamber,
//! ContainerAlchemicalReactionChamber, ScreenAlchemicalReactionChamber and RecipeARC, `bloodmagic:arc`).
//!
//! Nine slots: the ARC tool (0), five outputs (1..=5), the input (6), and two bucket slots (7 fills or empties the
//! input tank, 8 fills a container from the output tank). A recipe matches the input and the tool (and the input
//! tank's fluid where it names one); it crafts at 0.005 a tick times the tool's speed, taking `inputsize` of the input
//! (or leaving its crafting remainder when the recipe keeps it), its fluid, and a point of the tool's durability
//! (Unbreaking may spare it), and gives its output, each extra output at `mainchance + bonus * chance`, and its output
//! fluid. With no recipe, a furnace tool (`#bloodmagic:arc/furnace`) smelts the input as a furnace would. While it
//! works the block is `lit` and shows the tool's will `type`. Hoppers: the tool from above, the outputs out of the
//! bottom, the input and bucket slots from the sides; pipes fill the input tank and drain the output tank.
//!
//! Differences: the bucket slots move whole buckets of water, lava and life essence (Java's FluidUtil moves any
//! fluid container's contents; a held container does, through FluidUtil's port, filling before it empties); the Lava Crystal as a furnace tool works without asking its
//! owner's network for LP; the screen draws the tanks of the fluids it knows (`SCREEN_FLUIDS`) and only the amount of others.

use crate::util::*;
use crate::will::WillType;
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;
use std::sync::{Arc, Mutex, OnceLock};

pub const ARC: &str = "bloodmagic:alchemicalreactionchamber";
pub const MENU: &str = ARC;
pub const TOOL_SLOT: usize = 0;
pub const OUTPUT_SLOT: usize = 1;
pub const NUM_OUTPUTS: usize = 5;
pub const INPUT_SLOT: usize = 6;
pub const INPUT_BUCKET_SLOT: usize = 7;
pub const OUTPUT_BUCKET_SLOT: usize = 8;
pub const SLOTS: usize = 9;
/// FluidType.BUCKET_VOLUME * 20.
pub const CAPACITY: i32 = 20_000;
const DEFAULT_SPEED: f64 = 0.005;
const BUCKET: i32 = 1000;
/// The fluids the screen draws, by the index its data slots carry (0: none or another fluid).
pub const SCREEN_FLUIDS: [&str; 4] = ["", "minecraft:water", "minecraft:lava", "bloodmagic:life_essence_fluid"];
/// The buckets the bucket slots and a held bucket know: (filled bucket, fluid).
const BUCKETS: [(&str, &str); 3] = [
    ("minecraft:water_bucket", "minecraft:water"),
    ("minecraft:lava_bucket", "minecraft:lava"),
    ("bloodmagic:life_essence_fluid_bucket", "bloodmagic:life_essence_fluid"),
];

static FURNACE_TAG: OnceLock<TagKey<ItemKey>> = OnceLock::new();
static TOOL_TAG: OnceLock<TagKey<ItemKey>> = OnceLock::new();

pub fn register_tags(r: &mut dyn Registrar) {
    let _ = FURNACE_TAG.set(r.tag_key("bloodmagic:arc/furnace").typed::<ItemKey>());
    let _ = TOOL_TAG.set(r.tag_key("bloodmagic:arc/tool").typed::<ItemKey>());
}

fn in_tag(host: &dyn Host, stack: &ItemStack, tag: &OnceLock<TagKey<ItemKey>>) -> bool {
    tag.get().is_some_and(|&k| stack.item().is_in_tag(host.tags(), k) == Some(true))
}

// ---- The tools (ItemARCToolBase: maxDamage, craftingSpeed, additionalOutputChance, dominantWillType).

/// (crafting speed, additional output chance, will type) of an ARC tool; anything else is 1, 1, raw.
pub fn tool_numbers(id: &str) -> (f64, f64, WillType) {
    match id {
        "bloodmagic:explosivepowder" => (1.0, 1.0, WillType::Destructive),
        "bloodmagic:primitive_explosive_cell" => (1.5, 1.0, WillType::Destructive),
        "bloodmagic:hellforged_explosive_cell" => (2.0, 1.0, WillType::Destructive),
        "bloodmagic:resonator" => (1.0, 1.0, WillType::Vengeful),
        "bloodmagic:primitive_crystalline_resonator" => (1.5, 1.0, WillType::Vengeful),
        "bloodmagic:hellforged_resonator" => (2.0, 2.0, WillType::Vengeful),
        "bloodmagic:basiccuttingfluid" => (1.0, 1.0, WillType::Corrosive),
        "bloodmagic:intermediatecuttingfluid" => (1.5, 1.0, WillType::Corrosive),
        "bloodmagic:advancedcuttingfluid" => (2.0, 2.0, WillType::Corrosive),
        "bloodmagic:furnacecell_primitive" => (3.0, 1.0, WillType::Default),
        "bloodmagic:primitive_hydration_cell" => (1.5, 1.0, WillType::Default),
        "bloodmagic:sanguinereverter" => (2.0, 1.0, WillType::Steadfast),
        _ => (1.0, 1.0, WillType::Default),
    }
}

/// Whether `id` is an ItemARCToolBase (its tooltip lines).
pub fn is_arc_tool(id: &str) -> bool {
    matches!(
        id,
        "bloodmagic:explosivepowder"
            | "bloodmagic:primitive_explosive_cell"
            | "bloodmagic:hellforged_explosive_cell"
            | "bloodmagic:resonator"
            | "bloodmagic:primitive_crystalline_resonator"
            | "bloodmagic:hellforged_resonator"
            | "bloodmagic:basiccuttingfluid"
            | "bloodmagic:intermediatecuttingfluid"
            | "bloodmagic:advancedcuttingfluid"
            | "bloodmagic:furnacecell_primitive"
            | "bloodmagic:primitive_hydration_cell"
            | "bloodmagic:sanguinereverter"
    )
}

/// ItemARCToolBase.appendHoverText: uses left, then the speed and the extra-output chance where they aren't 1.
pub fn tool_tooltip(host: &dyn Host, stack: &ItemStack) -> Vec<Text> {
    let id = id_of(host, stack.item());
    let (speed, bonus, _) = tool_numbers(&id);
    let max = host.max_damage(stack.item()).unwrap_or(0);
    let mut lines = vec![crate::sigils::gray(Text::translate(
        "tooltip.bloodmagic.arctool.uses",
        vec![Text::literal(max.saturating_sub(stack.damage()).to_string())],
    ))];
    if speed != 1.0 {
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.arctool.craftspeed", vec![Text::literal(decimal(speed))])));
    }
    if bonus != 1.0 {
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.arctool.additionaldrops", vec![Text::literal(decimal(bonus))])));
    }
    lines
}

/// ChatUtil.DECIMAL_FORMAT ("#,##0.##").
fn decimal(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

// ---- The tanks (FluidTank: FluidName and Amount).

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tank {
    pub fluid: String,
    pub amount: i32,
}

impl Tank {
    pub fn read(nbt: &Compound, key: &str) -> Tank {
        let Some(c) = get_c(nbt, key) else { return Tank::default() };
        let amount = get_i(&c, "Amount");
        let fluid = get_s(&c, "FluidName");
        if amount <= 0 || fluid.is_empty() || fluid == "minecraft:empty" { Tank::default() } else { Tank { fluid, amount } }
    }

    pub fn write(&self, nbt: &mut Compound, key: &str) {
        let mut c = Compound::new();
        if self.amount > 0 {
            set_s(&mut c, "FluidName", &self.fluid);
            set_i(&mut c, "Amount", self.amount);
        } else {
            set_s(&mut c, "FluidName", "minecraft:empty");
        }
        nbt.insert(java(key), Tag::Compound(c));
    }

    /// FluidTank.fill: how much of `amount` of `fluid` goes in.
    pub fn fill(&mut self, fluid: &str, amount: i32, execute: bool) -> i32 {
        if amount <= 0 || (self.amount > 0 && self.fluid != fluid) {
            return 0;
        }
        let n = amount.min(CAPACITY - self.amount).max(0);
        if execute && n > 0 {
            self.fluid = fluid.to_owned();
            self.amount += n;
        }
        n
    }

    /// FluidTank.drain(maxDrain): how much comes out.
    pub fn drain(&mut self, amount: i32, execute: bool) -> i32 {
        let n = amount.min(self.amount).max(0);
        if execute && n > 0 {
            self.amount -= n;
            if self.amount == 0 {
                self.fluid.clear();
            }
        }
        n
    }

    fn index(&self) -> i32 {
        if self.amount <= 0 {
            return 0;
        }
        SCREEN_FLUIDS.iter().position(|&f| f == self.fluid).unwrap_or(0) as i32
    }
}

// ---- The recipes.

struct Recipe {
    input: Ingredient,
    size: u32,
    tool: Ingredient,
    fluid_in: Option<(String, i32)>,
    output: ItemStack,
    /// (stack, mainchance, chance)
    added: Vec<(ItemStack, f64, f64)>,
    fluid_out: Option<(String, i32)>,
    consume: bool,
}

struct Smelt {
    input: Ingredient,
    output: ItemStack,
}

static RECIPES: Mutex<Option<Arc<Vec<Recipe>>>> = Mutex::new(None);
static SMELTING: Mutex<Option<Arc<Vec<Smelt>>>> = Mutex::new(None);

pub fn forget_recipes() {
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SMELTING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn stack_of(host: &dyn Host, v: &serde_json::Value) -> Option<ItemStack> {
    let id = v.get("id")?.as_str()?;
    let count = v.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
    ItemStack::new(item_key(host, id)?, count)
}

fn fluid_of(v: Option<&serde_json::Value>) -> Option<(String, i32)> {
    let v = v?;
    Some((v.get("fluid")?.as_str()?.to_owned(), v.get("amount")?.as_i64()? as i32))
}

fn recipes(host: &dyn Host) -> Arc<Vec<Recipe>> {
    let mut guard = RECIPES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let mut list = Vec::new();
    for r in host.recipes_of_type("bloodmagic:arc").iter() {
        let j = &r.json;
        let ingredient = |key: &str| j.get(key).and_then(|v| host.recipe_ingredient(&v.to_string()).ok().flatten());
        let (Some(input), Some(tool), Some(output)) = (ingredient("input"), ingredient("tool"), j.get("output").and_then(|o| stack_of(host, o)))
        else {
            continue;
        };
        let added = j
            .get("addedoutput")
            .and_then(|a| a.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        let stack = stack_of(host, e.get("output")?)?;
                        let main = e.get("mainchance").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let chance = e.get("chance").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        Some((stack, main, chance))
                    })
                    .collect()
            })
            .unwrap_or_default();
        list.push(Recipe {
            input,
            size: j.get("inputsize").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as u32,
            tool,
            fluid_in: fluid_of(j.get("inputFluid")),
            output,
            added,
            fluid_out: fluid_of(j.get("outputFluid")),
            consume: j.get("consumeingredient").and_then(|v| v.as_bool()).unwrap_or(false),
        });
    }
    let list = Arc::new(list);
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

fn smelting(host: &dyn Host) -> Arc<Vec<Smelt>> {
    let mut guard = SMELTING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let mut list = Vec::new();
    for r in host.recipes_of_type("minecraft:smelting").iter() {
        let j = &r.json;
        let Some(input) = j.get("ingredient").and_then(|v| host.recipe_ingredient(&v.to_string()).ok().flatten()) else { continue };
        let Some(output) = j.get("result").and_then(|o| stack_of(host, o)) else { continue };
        list.push(Smelt { input, output });
    }
    let list = Arc::new(list);
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

/// The smelting result of `stack` (a furnace's recipe for it), for the Smelting anointment.
pub fn smelt_result(host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    smelting(host).iter().find(|s| s.input.test(host, stack)).map(|s| s.output.clone())
}

/// FluidStackIngredient.test: the tank holds the fluid, at least the amount.
fn fluid_ok(want: &Option<(String, i32)>, tank: &Tank) -> bool {
    want.as_ref().is_none_or(|(f, n)| tank.fluid == *f && tank.amount >= *n)
}

/// BloodMagicRecipeRegistrar.getARC: the first recipe of the input and the tool whose fluid (if any) the tank holds.
fn recipe_for<'a>(host: &dyn Host, list: &'a [Recipe], input: Option<&ItemStack>, tool: Option<&ItemStack>, tank: &Tank) -> Option<&'a Recipe> {
    let (input, tool) = (input?, tool?);
    list.iter().find(|r| r.input.test(host, input) && r.tool.test(host, tool) && fluid_ok(&r.fluid_in, tank))
}

// ---- The outputs (MultiSlotItemHandler.canTransferAllItemsToSlots, limit 64).

/// Every stack into the five output slots (merging first, then empty slots); false, with `slots` untouched, when any
/// doesn't fit.
fn transfer_all(host: &dyn Host, slots: &mut [Option<ItemStack>], stacks: &[ItemStack]) -> bool {
    let mut work = slots.to_vec();
    for stack in stacks {
        let mut left = stack.count();
        let max = host.max_stack_size(stack.item()).unwrap_or(64).min(64);
        for slot in work.iter_mut().flatten() {
            if left == 0 {
                break;
            }
            if slot.item() == stack.item() && slot.components() == stack.components() && slot.count() < max {
                let n = left.min(max - slot.count());
                let _ = slot.set_count(slot.count() + n);
                left -= n;
            }
        }
        for slot in work.iter_mut() {
            if left == 0 {
                break;
            }
            if slot.is_none() {
                let n = left.min(max);
                let mut s = stack.clone();
                let _ = s.set_count(n);
                *slot = Some(s);
                left -= n;
            }
        }
        if left > 0 {
            return false;
        }
    }
    slots.clone_from_slice(&work);
    true
}

fn fits(host: &dyn Host, slots: &[Option<ItemStack>], stacks: &[ItemStack]) -> bool {
    let mut copy = slots.to_vec();
    transfer_all(host, &mut copy, stacks)
}

// ---- The tick.

/// The block state with `lit` and `type` (setIsCrafting, setDisplayedType).
fn show(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, lit: bool, kind: WillType) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    // Most ticks change nothing: the two properties are compared before a state is looked up by name.
    let lit_now = level.block_property(&*host, pos, "lit");
    if lit_now == Some(if lit { "true" } else { "false" }) && level.block_property(&*host, pos, "type") == Some(kind.name()) {
        return;
    }
    let facing = level.block_property(&*host, pos, "facing").unwrap_or("north");
    let want = format!("{ARC}[facing={facing},lit={lit},type={}]", kind.name());
    if let Some(new) = host.block_state_id(&want)
        && new != state
    {
        let _ = level.set_block(host, pos, new, BlockUpdateFlags::from_bits_retain(2));
    }
}

fn unbreaking(stack: &ItemStack) -> i32 {
    let Some(Tag::Compound(c)) = stack.components().and_then(|p| p.as_nbt().get(&java("minecraft:enchantments")).cloned()) else {
        return 0;
    };
    match c.get(&java("levels")) {
        Some(Tag::Compound(levels)) => get_i(levels, "minecraft:unbreaking"),
        _ => get_i(&c, "minecraft:unbreaking"),
    }
}

/// consumeInventory: the input (its crafting remainder when the recipe keeps it), a point of the tool (Unbreaking
/// may spare it; a worn-out tool breaks when `break_tool`), or one of a tool that isn't damageable.
fn consume(host: &dyn Host, items: &mut [Option<ItemStack>], count: u32, consume_input: bool, break_tool: bool) {
    if let Some(input) = items[INPUT_SLOT].as_mut() {
        match host.item_crafting_remainder(input) {
            Some(rest) if !consume_input => items[INPUT_SLOT] = Some(rest),
            _ => {
                if input.count() > count {
                    let _ = input.set_count(input.count() - count);
                } else {
                    items[INPUT_SLOT] = None;
                }
            }
        }
    }
    let Some(tool) = items[TOOL_SLOT].as_mut() else { return };
    let max = host.max_damage(tool.item()).unwrap_or(0);
    if max > 0 {
        let level = unbreaking(tool);
        if level == 0 || next_int(level + 1) == 0 {
            tool.set_damage(tool.damage() + 1);
            if tool.damage() >= max && break_tool {
                items[TOOL_SLOT] = None;
            }
        }
    } else if let Some(rest) = host.item_crafting_remainder(tool) {
        items[TOOL_SLOT] = Some(rest);
    } else if tool.count() > 1 {
        let _ = tool.set_count(tool.count() - 1);
    } else {
        items[TOOL_SLOT] = None;
    }
}

fn bucket_fluid(id: &str) -> Option<&'static str> {
    BUCKETS.iter().find(|(b, _)| *b == id).map(|(_, f)| *f)
}

fn fluid_bucket(fluid: &str) -> Option<&'static str> {
    BUCKETS.iter().find(|(_, f)| *f == fluid).map(|(b, _)| *b)
}

fn one_less(slot: &mut Option<ItemStack>) {
    if let Some(s) = slot.as_mut() {
        if s.count() > 1 {
            let _ = s.set_count(s.count() - 1);
        } else {
            *slot = None;
        }
    }
}

/// The bucket slots: a filled bucket in slot 7 empties into the input tank (or an empty one fills from it), an
/// empty bucket in slot 8 fills from the output tank; what comes back goes to the outputs. True when anything moved.
fn buckets(host: &dyn Host, items: &mut [Option<ItemStack>], input: &mut Tank, output: &mut Tank) -> bool {
    let mut moved = false;
    if let Some(stack) = items[INPUT_BUCKET_SLOT].clone() {
        let id = id_of(host, stack.item());
        if let Some(fluid) = bucket_fluid(&id) {
            if input.fill(fluid, BUCKET, false) == BUCKET
                && let Some(empty) = item_key(host, "minecraft:bucket").and_then(|k| ItemStack::new(k, 1))
                && transfer_all(host, &mut items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], &[empty])
            {
                input.fill(fluid, BUCKET, true);
                one_less(&mut items[INPUT_BUCKET_SLOT]);
                moved = true;
            }
        } else if id == "minecraft:bucket"
            && input.amount >= BUCKET
            && let Some(filled) = fluid_bucket(&input.fluid).and_then(|b| item_key(host, b)).and_then(|k| ItemStack::new(k, 1))
            && transfer_all(host, &mut items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], &[filled])
        {
            input.drain(BUCKET, true);
            one_less(&mut items[INPUT_BUCKET_SLOT]);
            moved = true;
        }
    }
    if let Some(stack) = items[OUTPUT_BUCKET_SLOT].clone()
        && id_of(host, stack.item()) == "minecraft:bucket"
        && output.amount >= BUCKET
        && let Some(filled) = fluid_bucket(&output.fluid).and_then(|b| item_key(host, b)).and_then(|k| ItemStack::new(k, 1))
        && transfer_all(host, &mut items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], &[filled])
    {
        output.drain(BUCKET, true);
        one_less(&mut items[OUTPUT_BUCKET_SLOT]);
        moved = true;
    }
    moved
}

/// TileAlchemicalReactionChamber.tick on the server.
pub fn server_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut ModBlockEntityFields) {
    fields.items.resize(SLOTS, None);
    let mut input_tank = Tank::read(&fields.nbt, "inputtank");
    let mut output_tank = Tank::read(&fields.nbt, "outputtank");
    let mut progress = get_d(&fields.nbt, "progress");
    buckets(&*host, &mut fields.items, &mut input_tank, &mut output_tank);

    let tool = fields.items[TOOL_SLOT].clone();
    let input = fields.items[INPUT_SLOT].clone();
    let tool_id = tool.as_ref().map(|t| id_of(&*host, t.item())).unwrap_or_default();
    let (speed, bonus, kind) = if is_arc_tool(&tool_id) { tool_numbers(&tool_id) } else { (1.0, 1.0, WillType::Default) };
    let list = recipes(&*host);
    let recipe = recipe_for(&*host, &list, input.as_ref(), tool.as_ref(), &input_tank);
    let can = recipe.is_some_and(|r| {
        let input_ok = input.as_ref().is_some_and(|i| i.count() >= r.size);
        let tool_ok = tool.as_ref().is_none_or(|t| {
            let max = host.max_damage(t.item()).unwrap_or(0);
            max == 0 || t.damage() < max
        });
        let mut listed = vec![r.output.clone()];
        listed.extend(r.added.iter().map(|(s, _, _)| s.clone()));
        let room = fits(&*host, &fields.items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], &listed);
        let fluid_room = r.fluid_out.as_ref().is_none_or(|(f, n)| output_tank.clone().fill(f, *n, false) >= *n);
        input_ok && tool_ok && fluid_ok(&r.fluid_in, &input_tank) && room && fluid_room
    });
    if let (true, Some(r)) = (can, recipe) {
        show(host, level, pos, true, kind);
        progress += speed * DEFAULT_SPEED;
        if progress >= 1.0 {
            if let Some((_, n)) = &r.fluid_in {
                input_tank.drain(*n, true);
            }
            let mut outputs = vec![r.output.clone()];
            for (stack, main, chance) in &r.added {
                if next_double() < main + bonus * chance {
                    outputs.push(stack.clone());
                }
            }
            transfer_all(&*host, &mut fields.items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], &outputs);
            if let Some((f, n)) = &r.fluid_out {
                output_tank.fill(f, *n, true);
            }
            consume(&*host, &mut fields.items, r.size, r.consume, true);
            progress = 0.0;
        }
    } else if tool.as_ref().is_some_and(|t| in_tag(&*host, t, &FURNACE_TAG)) {
        let smelt = input.as_ref().and_then(|i| smelting(&*host).iter().find(|s| s.input.test(&*host, i)).map(|s| s.output.clone()));
        match smelt {
            Some(out) if fits(&*host, &fields.items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], std::slice::from_ref(&out)) => {
                show(host, level, pos, true, kind);
                progress += speed * DEFAULT_SPEED;
                if progress >= 1.0 {
                    transfer_all(&*host, &mut fields.items[OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS], &[out]);
                    consume(&*host, &mut fields.items, 1, false, true);
                    progress = 0.0;
                }
            }
            Some(_) => {}
            None => {
                progress = 0.0;
                show(host, level, pos, false, kind);
            }
        }
    } else {
        progress = 0.0;
        show(host, level, pos, false, kind);
    }
    set_d(&mut fields.nbt, "progress", progress);
    input_tank.write(&mut fields.nbt, "inputtank");
    output_tank.write(&mut fields.nbt, "outputtank");
    fields.data = vec![(progress * 1000.0) as i32, input_tank.amount, output_tank.amount, input_tank.index(), output_tank.index()];
}

// ---- Hoppers and the menu.

/// canPlaceItemThroughFace: the bucket slots take fluid containers, the outputs nothing, the tool slot ARC tools.
pub fn may_place(host: &dyn Host, slot: usize, stack: &ItemStack) -> bool {
    match slot {
        INPUT_BUCKET_SLOT | OUTPUT_BUCKET_SLOT => {
            let id = id_of(host, stack.item());
            id == "minecraft:bucket" || bucket_fluid(&id).is_some()
        }
        s if (OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS).contains(&s) => false,
        TOOL_SLOT => in_tag(host, stack, &TOOL_TAG),
        _ => true,
    }
}

/// getSlotsForFace: the tool from above, the outputs below, the input and buckets on the sides.
pub fn face_slots(face: Direction) -> Vec<usize> {
    match face {
        Direction::Up => vec![TOOL_SLOT],
        Direction::Down => (OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS).collect(),
        _ => vec![INPUT_SLOT, INPUT_BUCKET_SLOT, OUTPUT_BUCKET_SLOT],
    }
}

/// canTakeItemThroughFace: the outputs only.
pub fn may_take(slot: usize) -> bool {
    (OUTPUT_SLOT..OUTPUT_SLOT + NUM_OUTPUTS).contains(&slot)
}

/// getStateForPlacement: facing the placer.
pub fn placement_state(host: &dyn LevelHost, yaw: f32) -> Option<BlockState> {
    // getHorizontalDirection().getOpposite(): yaw's 2D index is south, west, north, east.
    let facing = ["north", "east", "south", "west"][crate::array::rotation_from_yaw(yaw) as usize];
    host.block_state_id(&format!("{ARC}[facing={facing},lit=false,type=default]"))
}

/// BlockAlchemicalReactionChamber.use with a fluid container in hand (FluidUtil against the tanks); true when
/// something moved.
pub fn use_bucket(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, level: LevelRef, pos: Pos) -> bool {
    fluid_util::interact_with_fluid_handler(host, player, hand, level, pos, None)
}

/// The ARC's IFluidHandler: two tanks; fill goes into the input tank, drain comes out of the output tank.
pub struct ArcFluids(pub BlockSide);

impl ArcFluids {
    fn read(&self, host: &dyn Host) -> Option<(BlockEntityRef, Tank, Tank)> {
        if block_id(host, self.0.level, self.0.pos).as_deref() != Some(ARC) {
            return None;
        }
        let entity = host.block_entity(self.0.level, self.0.pos)?;
        let nbt = entity.data(host)?;
        Some((entity, Tank::read(&nbt, "inputtank"), Tank::read(&nbt, "outputtank")))
    }

    fn write(host: &mut dyn ServerHost, entity: BlockEntityRef, key: &str, tank: &Tank) -> bool {
        let mut tag = Compound::new();
        tank.write(&mut tag, key);
        matches!(entity.merge_data(host, tag), Ok(true))
    }

    fn tank(&self, host: &dyn Host, index: usize) -> Option<Tank> {
        let (_, input, output) = self.read(host)?;
        match index {
            0 => Some(input),
            1 => Some(output),
            _ => None,
        }
    }
}

fn fluid_id(host: &dyn Host, resource: &FluidResource) -> Option<String> {
    resource.fluid().key().and_then(|k| k.id(host)).map(str::to_owned)
}

impl ResourceHandler<FluidResource> for ArcFluids {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        2
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let t = self.tank(&*host, index)?;
        let key = host.fluid_key(&t.fluid)?;
        (t.amount > 0).then(|| FluidResource::of(&FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.tank(&*host, index).map_or(0, |t| t.amount.max(0) as u32)
    }

    fn capacity(&self, _host: &mut dyn ServerHost, index: usize, _resource: Option<&FluidResource>) -> u32 {
        if index < 2 { CAPACITY as u32 } else { 0 }
    }

    fn is_valid(&self, _host: &mut dyn ServerHost, index: usize, _resource: &FluidResource) -> bool {
        index < 2
    }

    /// fill: into the input tank.
    fn insert_at(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index != 0 || amount == 0 {
            return Ok(0);
        }
        let Some(fluid) = fluid_id(&*host, resource) else { return Ok(0) };
        let Some((entity, mut input, _)) = self.read(&*host) else { return Ok(0) };
        let n = input.fill(&fluid, amount.min(i32::MAX as u32) as i32, true);
        Ok(if n > 0 && Self::write(host, entity, "inputtank", &input) { n as u32 } else { 0 })
    }

    /// drain: from the output tank.
    fn extract_at(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, index: usize, resource: &FluidResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index != 1 || amount == 0 {
            return Ok(0);
        }
        let Some(fluid) = fluid_id(&*host, resource) else { return Ok(0) };
        let Some((entity, _, mut output)) = self.read(&*host) else { return Ok(0) };
        if output.fluid != fluid {
            return Ok(0);
        }
        let n = output.drain(amount.min(i32::MAX as u32) as i32, true);
        Ok(if n > 0 && Self::write(host, entity, "outputtank", &output) { n as u32 } else { 0 })
    }
}

// ---- The screen (ScreenAlchemicalReactionChamber).

const GUI: &str = "bloodmagic:gui/arc_gui";
/// ContainerAlchemicalReactionChamber's slot positions.
const SLOT_AT: [[f32; 2]; SLOTS] =
    [[35.0, 51.0], [116.0, 15.0], [116.0, 33.0], [116.0, 51.0], [116.0, 69.0], [116.0, 87.0], [71.0, 15.0], [8.0, 15.0], [152.0, 87.0]];

/// ClientHandler.handleGuiTank: the fluid filling the tank from the bottom (16 wide, 63 tall), the gauge over it.
fn tank(draw: &mut dyn DrawContext, o: [f32; 2], x: f32, y: f32, amount: i32, fluid: i32) {
    let h = ((amount.max(0) as f32 / CAPACITY as f32) * 63.0).round();
    if let Some(&id) = SCREEN_FLUIDS.get(fluid as usize)
        && !id.is_empty()
        && h > 0.0
    {
        // 16-pixel squares from the bottom up; the last one is laid with its top at the fluid's surface (it overlaps
        // the one below). Below 16 pixels that square reaches under the tank, and the panel is drawn back there.
        let bottom = y + 63.0;
        let mut drawn = 0.0;
        while drawn + 16.0 <= h {
            draw.fluid(id, [o[0] + x, o[1] + bottom - drawn - 16.0], 16.0);
            drawn += 16.0;
        }
        if drawn < h {
            draw.fluid(id, [o[0] + x, o[1] + bottom - h], 16.0);
            if h < 16.0 {
                draw.sprite(GUI, [x, bottom, 16.0, 16.0 - h], [o[0] + x, o[1] + bottom, 16.0, 16.0 - h], None);
            }
        }
    }
    draw.sprite(GUI, [194.0, 1.0, 16.0, 63.0], [o[0] + x, o[1] + y, 16.0, 63.0], None);
}

pub fn screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.block != Some(ARC) {
        return None;
    }
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 205.0,
        slots: SLOT_AT.iter().map(|&position| Some(ScreenSlot { position, no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: 123.0,
        title_label: Some([8.0, 5.0]),
        inventory_label: Some([8.0, 111.0]),
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(
        MenuScreen::new(layout)
            .with_draw(|_host, frame, draw| {
                let o = frame.origin;
                draw.sprite(GUI, [0.0, 0.0, 176.0, 205.0], [o[0], o[1], 176.0, 205.0], None);
                let d = |i: usize| frame.data.get(i).copied().unwrap_or(0);
                tank(draw, o, 8.0, 40.0, d(1), d(3));
                tank(draw, o, 152.0, 15.0, d(2), d(4));
                let w = (f64::from(d(0)) / 1000.0 * 38.0) as i32 as f32;
                if w > 0.0 {
                    draw.sprite(GUI, [176.0, 90.0, w, 23.0], [o[0] + 63.0, o[1] + 44.0, w, 23.0], None);
                }
            })
            .with_tooltip(|_host, frame, _slot, lines| {
                let at = frame.at;
                let d = |i: usize| frame.data.get(i).copied().unwrap_or(0);
                let over = |x: f32, y: f32| at[0] >= x && at[0] < x + 16.0 && at[1] >= y && at[1] < y + 63.0;
                let (amount, fluid) = if over(8.0, 40.0) {
                    (d(1), d(3))
                } else if over(152.0, 15.0) {
                    (d(2), d(4))
                } else {
                    return;
                };
                if amount <= 0 {
                    return;
                }
                if let Some(&id) = SCREEN_FLUIDS.get(fluid as usize).filter(|id| !id.is_empty()) {
                    let key = format!("block.{}", id.replace(':', "."));
                    lines.push((Text::translate(&key, Vec::new()), u32::MAX));
                }
                lines.push((crate::sigils::gray(Text::literal(format!("{amount}/{CAPACITY} mB"))), u32::MAX));
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tank_takes_one_fluid_up_to_its_capacity() {
        let mut t = Tank::default();
        assert_eq!(t.fill("minecraft:water", 15_000, true), 15_000);
        assert_eq!(t.fill("minecraft:lava", 100, true), 0);
        assert_eq!(t.fill("minecraft:water", 9_000, true), 5_000);
        assert_eq!(t.drain(20_500, true), 20_000);
        assert_eq!(t, Tank::default());
        assert_eq!(t.fill("minecraft:lava", 1, false), 1);
        assert_eq!(t.amount, 0);
    }

    #[test]
    fn tank_nbt_round_trip() {
        let mut nbt = Compound::new();
        let t = Tank { fluid: "minecraft:lava".into(), amount: 1234 };
        t.write(&mut nbt, "inputtank");
        assert_eq!(Tank::read(&nbt, "inputtank"), t);
        Tank::default().write(&mut nbt, "outputtank");
        assert_eq!(Tank::read(&nbt, "outputtank"), Tank::default());
        assert_eq!(t.index(), 2);
    }

    #[test]
    fn tools_and_faces() {
        assert_eq!(tool_numbers("bloodmagic:hellforged_resonator"), (2.0, 2.0, WillType::Vengeful));
        assert_eq!(tool_numbers("minecraft:stick"), (1.0, 1.0, WillType::Default));
        assert_eq!(face_slots(Direction::Up), vec![TOOL_SLOT]);
        assert_eq!(face_slots(Direction::Down), vec![1, 2, 3, 4, 5]);
        assert!(may_take(3) && !may_take(INPUT_SLOT));
        assert_eq!(decimal(1.5), "1.5");
        assert_eq!(decimal(2.0), "2");
    }
}
