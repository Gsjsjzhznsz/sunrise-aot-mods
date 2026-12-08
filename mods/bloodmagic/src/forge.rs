//! The Hellfire Forge (milestone 3): BlockSoulForge, TileSoulForge, ContainerSoulForge, ScreenSoulForge and
//! RecipeTartaricForge (`bloodmagic:soulforge`). Four inputs, the will slot (a gem or a soul) and the output: a
//! shapeless recipe of the inputs crafts in 100 ticks when the forge's will (of the type it holds most of) reaches the
//! recipe's minimum, then the recipe's drain is taken; a gem crafted from gems takes their will with it.
//!
//! Hoppers: the will slot takes only gems and souls, nothing goes into the output, and from below only the output
//! comes out (TileSoulForge's WorldlyContainer). Each tick a gem in the will slot draws up to 1 of each type from the
//! chunk's aura (`aura.rs`).

use crate::util::*;
use crate::will::{self, WillType};
use mod_api::item::containers::ModBlockEntityFields;
use mod_api::*;
use std::sync::{Arc, Mutex};

pub const FORGE: &str = "bloodmagic:soulforge";
pub const MENU: &str = "bloodmagic:soulforge";
pub const SOUL_SLOT: usize = 4;
pub const OUTPUT_SLOT: usize = 5;
pub const SLOTS: usize = 6;
pub const TICKS_REQUIRED: i32 = 100;

/// RecipeTartaricForge's numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct ForgeRecipe<O = ItemStack> {
    pub output: O,
    pub minimum: f64,
    pub drain: f64,
}

/// What a tick of the forge came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Nothing to craft (no will holder, no recipe, no room): progress lost.
    Idle,
    /// A recipe it lacks the will for: progress lost, the warning shown.
    NoWill,
    Working,
    Done,
}

/// TileSoulForge.tick's crafting part.
pub fn step<O>(burn: &mut i32, has_will_holder: bool, recipe: Option<&ForgeRecipe<O>>, will: f64, can_craft: bool) -> Step {
    if !has_will_holder {
        *burn = 0;
        return Step::Idle;
    }
    let Some(r) = recipe else {
        *burn = 0;
        return Step::Idle;
    };
    if will < r.minimum {
        *burn = 0;
        return Step::NoWill;
    }
    if !can_craft {
        *burn = 0;
        return Step::Idle;
    }
    *burn += 1;
    if *burn == TICKS_REQUIRED {
        *burn = 0;
        return Step::Done;
    }
    if *burn > TICKS_REQUIRED + 10 {
        *burn = 0;
    }
    Step::Working
}

// ---- The recipes.

struct Recipe {
    inputs: Vec<Ingredient>,
    numbers: ForgeRecipe,
}

static RECIPES: Mutex<Option<Arc<Vec<Recipe>>>> = Mutex::new(None);

pub fn forget_recipes() {
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn recipes(host: &dyn Host) -> Arc<Vec<Recipe>> {
    let mut guard = RECIPES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let mut list = Vec::new();
    'recipes: for r in host.recipes_of_type("bloodmagic:soulforge").iter() {
        let mut inputs = Vec::new();
        for i in 0..4 {
            let Some(json) = r.json.get(format!("input{i}").as_str()) else { continue };
            let Ok(Some(ingredient)) = host.recipe_ingredient(&json.to_string()) else { continue 'recipes };
            inputs.push(ingredient);
        }
        let Some(output) = r.json.get("output").and_then(|o| {
            let id = o.get("id")?.as_str()?;
            let count = o.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
            ItemStack::new(item_key(host, id)?, count)
        }) else {
            continue;
        };
        let number = |key: &str| r.json.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0);
        list.push(Recipe { inputs, numbers: ForgeRecipe { output, minimum: number("minimumDrain"), drain: number("drain") } });
    }
    let list = Arc::new(list);
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

fn recipe_for(host: &dyn Host, inputs: &[&ItemStack]) -> Option<ForgeRecipe> {
    recipes(host)
        .iter()
        .find(|r| crate::table::matches(r.inputs.len(), inputs.len(), |i, j| r.inputs[i].test(host, inputs[j])))
        .map(|r| r.numbers.clone())
}

// ---- The tick.

/// getWill: a type's will in the inputs and the will slot (souls of the type, gems).
fn will_of(host: &dyn Host, items: &[Option<ItemStack>], t: WillType) -> f64 {
    items.iter().take(5).flatten().filter_map(|s| will::stack_will(host, s)).filter(|(k, _)| *k == t).map(|(_, w)| w).sum()
}

/// consumeSouls: the will taken from the inputs and the will slot in order (an emptied soul goes).
fn consume_will(host: &dyn Host, items: &mut [Option<ItemStack>], t: WillType, requested: f64) {
    let mut consumed = 0.0;
    for slot in items.iter_mut().take(5) {
        let Some(stack) = slot.as_mut() else { continue };
        let id = id_of(host, stack.item());
        if will::soul_type(&id) == Some(t) {
            let souls = get_d(&custom_data(stack), "souls");
            let drained = (requested - consumed).min(souls);
            if souls - drained <= 0.0 {
                *slot = None;
            } else {
                will::with_souls(stack, souls - drained);
            }
            consumed += drained;
        } else if let Some(mut gem) = will::gem_of(host, stack) {
            consumed += gem.drain(t, requested - consumed);
            will::with_gem(stack, &gem);
        }
        if consumed >= requested {
            return;
        }
    }
}

/// TileSoulForge.tick on the server.
pub fn server_tick(host: &mut dyn ServerHost, _level: LevelRef, pos: Pos, fields: &mut ModBlockEntityFields) {
    will::remember_items(&*host);
    fields.items.resize(SLOTS, None);
    let mut burn = get_i(&fields.nbt, "burnTime");
    let has_holder = fields.items[..5].iter().flatten().any(|s| will::stack_will(&*host, s).is_some());
    if has_holder {
        // Will from the chunk's aura into the gem in the will slot (worldWillTransferRate 1).
        crate::aura::forge_draw(host, pos, &mut fields.items[SOUL_SLOT]);
    }
    let inputs: Vec<&ItemStack> = fields.items[..4].iter().flatten().collect();
    let recipe = if has_holder { recipe_for(&*host, &inputs) } else { None };
    // The type it holds most of (the first of the most, raw first).
    let (mut kind, mut most) = (WillType::Default, 0.0);
    for t in will::TYPES {
        let w = will_of(&*host, &fields.items, t);
        if w > most {
            (kind, most) = (t, w);
        }
    }
    let room = recipe.as_ref().is_some_and(|r| can_craft(&*host, fields.items[OUTPUT_SLOT].as_ref(), &r.output));
    let mut flag = false;
    match step(&mut burn, has_holder, recipe.as_ref(), most, room) {
        Step::NoWill => flag = true,
        Step::Idle | Step::Working => {}
        Step::Done => {
            let r = recipe.expect("Done comes with a recipe");
            if r.drain > 0.0 {
                consume_will(&*host, &mut fields.items, kind, r.drain);
            }
            craft(&*host, &mut fields.items, &r.output);
        }
    }
    set_i(&mut fields.nbt, "burnTime", burn);
    fields.data = vec![burn, TICKS_REQUIRED, i32::from(flag)];
}

fn can_craft(host: &dyn Host, current: Option<&ItemStack>, output: &ItemStack) -> bool {
    let Some(current) = current else { return true };
    if current.item() != output.item() {
        return false;
    }
    let max = host.max_stack_size(current.item()).unwrap_or(64).min(64);
    current.count() + output.count() <= max
}

/// craftItem: the output in, the gems' will moved into a crafted gem (moveRemainingWillInConsumedInv), one of each
/// input used up (a bucket gives its bucket back).
fn craft(host: &dyn Host, items: &mut [Option<ItemStack>], output: &ItemStack) {
    match items[OUTPUT_SLOT].as_mut() {
        Some(out) => {
            let _ = out.set_count(out.count() + output.count());
        }
        None => items[OUTPUT_SLOT] = Some(output.clone()),
    }
    if let Some(out) = items[OUTPUT_SLOT].clone()
        && let Some(mut filled) = will::gem_of(host, &out)
    {
        for slot in items.iter().take(4).flatten() {
            if let Some(from) = will::gem_of(host, slot) {
                for t in will::TYPES {
                    let w = from.will(t);
                    if w > 0.0 {
                        filled.fill(t, w);
                    }
                }
            }
        }
        let mut out = out;
        will::with_gem(&mut out, &filled);
        items[OUTPUT_SLOT] = Some(out);
    }
    for slot in items.iter_mut().take(4) {
        let Some(stack) = slot.as_mut() else { continue };
        if let Some(rest) = host.item_crafting_remainder(stack) {
            *slot = Some(rest);
            continue;
        }
        if stack.count() > 1 {
            let _ = stack.set_count(stack.count() - 1);
        } else {
            *slot = None;
        }
    }
}

// ---- The menu and hoppers.

/// SlotSoul and SlotOutput, and canPlaceItemThroughFace: the will slot takes gems and souls, the output nothing.
pub fn may_place(host: &dyn Host, slot: usize, stack: &ItemStack) -> bool {
    match slot {
        OUTPUT_SLOT => false,
        SOUL_SLOT => will::stack_will(host, stack).is_some(),
        _ => true,
    }
}

/// canTakeItemThroughFace: from below only the output.
pub fn may_take(slot: usize, face: Direction) -> bool {
    face != Direction::Down || slot == OUTPUT_SLOT
}

// ---- The screen (ScreenSoulForge).

const GUI: &str = "bloodmagic:gui/soulforge";
/// ContainerSoulForge's slot positions.
const SLOT_AT: [[f32; 2]; SLOTS] = [[8.0, 15.0], [80.0, 15.0], [8.0, 87.0], [80.0, 87.0], [152.0, 51.0], [44.0, 51.0]];

pub fn screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.block != Some(FORGE) {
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
                let blit = |draw: &mut dyn DrawContext, x: f32, y: f32, u: f32, v: f32, w: f32, h: f32| {
                    if w > 0.0 && h > 0.0 {
                        draw.sprite(GUI, [u, v, w, h], [o[0] + x, o[1] + y, w, h], None);
                    }
                };
                blit(draw, 0.0, 0.0, 0.0, 0.0, 176.0, 205.0);
                let burn = frame.data.first().copied().unwrap_or(0);
                let required = frame.data.get(1).copied().unwrap_or(TICKS_REQUIRED).max(1);
                let l = (f64::from(burn) / f64::from(required) * 90.0) as i32 as f32;
                blit(draw, 115.0, 14.0 + 90.0 - l, 176.0, 90.0 - l, 18.0, l);
                if frame.data.get(2).copied().unwrap_or(0) != 0 {
                    blit(draw, 116.0, 51.0, 194.0, 0.0, 16.0, 16.0);
                }
            })
            .with_tooltip(|_host, frame, _slot, lines| {
                let at = frame.at;
                if frame.data.get(2).copied().unwrap_or(0) == 0 || !(at[0] >= 116.0 && at[0] < 132.0 && at[1] >= 51.0 && at[1] < 67.0) {
                    return;
                }
                let mut title = Text::translate("tooltip.bloodmagic.soulforge.willerror.title", Vec::new());
                title.style.color = Some("red".into());
                lines.push((title, u32::MAX));
                lines.push((crate::sigils::gray(Text::translate("tooltip.bloodmagic.soulforge.willerror.text", Vec::new())), u32::MAX));
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gem() -> ForgeRecipe<()> {
        ForgeRecipe { output: (), minimum: 1.0, drain: 1.0 }
    }

    #[test]
    fn a_craft_takes_a_hundred_ticks() {
        let mut burn = 0;
        let mut working = 0;
        loop {
            match step(&mut burn, true, Some(&gem()), 5.0, true) {
                Step::Working => working += 1,
                Step::Done => break,
                s => panic!("{s:?}"),
            }
        }
        assert_eq!((working, burn), (99, 0));
    }

    #[test]
    fn too_little_will_shows_the_warning() {
        let mut burn = 40;
        assert_eq!(step(&mut burn, true, Some(&gem()), 0.5, true), Step::NoWill);
        assert_eq!(burn, 0);
        let mut burn = 40;
        assert_eq!(step(&mut burn, false, Some(&gem()), 5.0, true), Step::Idle);
        assert_eq!(step(&mut burn, true, None::<&ForgeRecipe<()>>, 5.0, true), Step::Idle);
        assert_eq!(burn, 0);
    }

    #[test]
    fn hopper_rules() {
        assert!(may_take(OUTPUT_SLOT, Direction::Down));
        assert!(!may_take(0, Direction::Down));
        assert!(may_take(0, Direction::North));
    }
}
