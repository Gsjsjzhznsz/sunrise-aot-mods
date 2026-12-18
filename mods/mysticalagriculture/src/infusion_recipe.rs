//! The `mysticalagriculture:infusion` recipe type: registration, the reload cache and matching (`ma-3-rust-recipe`).
use crate::altar_wire::Cells;
use crate::infusion_rules::{perfect_match, validate_shape};
use crate::item_rules::{self, Remainder};
use crate::seam::INFUSION_RECIPE_TYPE;
use crate::support::next_f64;
use mod_api::{
    Component, Host, Ingredient, ItemKey, ItemStack, Recipe, Registrar, ReloadContext, Tag,
};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

const INFUSION_CRYSTAL: &str = "mysticalagriculture:infusion_crystal";
const MASTER_INFUSION_CRYSTAL: &str = "mysticalagriculture:master_infusion_crystal";
const UNBREAKING: &str = "minecraft:unbreaking";

/// A matched recipe: its id, the assembled result and each cell's remainder.
#[allow(dead_code, reason = "ma-3-rust-altar reads it at the MA-3 fan-in")]
pub(crate) struct Matched {
    pub id: String,
    pub result: ItemStack,
    pub remainders: [Option<ItemStack>; 9],
}

/// One decoded recipe; generic so the decoder is tested without a game.
#[derive(Debug, PartialEq)]
struct Def<I, R> {
    id: String,
    input: I,
    ingredients: Vec<I>,
    result: R,
    transfer: bool,
}

type Loaded = Def<Ingredient, ItemStack>;

/// MA's own crystals, whose remainder is the stack-aware `BaseReusableItem.getCraftingRemainder` (D-MA3-D).
struct Crystals {
    crystal: ItemKey,
    master: ItemKey,
}

static CRYSTALS: OnceLock<Crystals> = OnceLock::new();
static RECIPES: RwLock<Option<Arc<[Loaded]>>> = RwLock::new(None);
/// Cucumber's `CachedRecipe`: the last matched id is tried first.
static LAST: Mutex<Option<String>> = Mutex::new(None);

/// Register the recipe type and its raw serializer.
pub(crate) fn register(r: &mut dyn Registrar) {
    r.register_recipe_type(INFUSION_RECIPE_TYPE);
    r.register_raw_recipe_serializer(INFUSION_RECIPE_TYPE, INFUSION_RECIPE_TYPE);
    let crystals = Crystals {
        crystal: r.item_key(INFUSION_CRYSTAL),
        master: r.item_key(MASTER_INFUSION_CRYSTAL),
    };
    let _ = CRYSTALS.set(crystals);
}

/// Rebuild the recipe cache from the loaded recipes; the caller passes only a server data load.
pub(crate) fn on_tags_updated(context: &dyn ReloadContext) {
    let next: Arc<[Loaded]> = context
        .recipes_of_type(INFUSION_RECIPE_TYPE)
        .iter()
        .filter_map(|recipe| {
            let decoded = decode(
                recipe,
                |json| context.recipe_ingredient(json).ok().flatten(),
                |json| context.recipe_result(json).ok().flatten(),
            );
            decoded
                .map_err(|why| eprintln!("Skipping infusion recipe {}: {why}", recipe.id))
                .ok()
        })
        .collect();
    publish(Some(next));
}

/// Drop the recipe cache (server start and stop).
pub(crate) fn clear() {
    publish(None);
}

fn publish(recipes: Option<Arc<[Loaded]>>) {
    if let Ok(mut current) = RECIPES.write() {
        *current = recipes;
    }
    if let Ok(mut last) = LAST.lock() {
        *last = None;
    }
}

/// The first cached recipe the cells match.
#[allow(dead_code, reason = "ma-3-rust-altar calls it at the MA-3 fan-in")]
pub(crate) fn find(host: &dyn Host, cells: &Cells<ItemStack>) -> Option<Matched> {
    let crystals = CRYSTALS.get()?;
    let recipes = RECIPES.read().ok()?.clone()?;
    let input = cells[0].as_ref()?;
    let stacks: Vec<&ItemStack> = cells[1..].iter().flatten().collect();
    let mut last = LAST.lock().ok()?;
    let first = last
        .as_deref()
        .and_then(|id| recipes.iter().position(|def| def.id == id));
    let def = first
        .into_iter()
        .chain((0..recipes.len()).filter(|&index| Some(index) != first))
        .map(|index| &recipes[index])
        .find(|def| matches(host, def, input, &stacks))?;
    if last.as_deref() != Some(def.id.as_str()) {
        *last = Some(def.id.clone());
    }
    Some(Matched {
        id: def.id.clone(),
        result: assemble(def, input),
        remainders: std::array::from_fn(|cell| {
            cells[cell]
                .as_ref()
                .and_then(|stack| remainder(host, crystals, stack))
        }),
    })
}

/// `InfusionRecipe.matches`: the input tests slot 0 and the pedestal stacks match the ingredients shapelessly.
fn matches(host: &dyn Host, def: &Loaded, input: &ItemStack, stacks: &[&ItemStack]) -> bool {
    if stacks.len() != def.ingredients.len() || !def.input.test(host, input) {
        return false;
    }
    let fits: Vec<Vec<bool>> = stacks
        .iter()
        .map(|stack| {
            def.ingredients
                .iter()
                .map(|ingredient| ingredient.test(host, stack))
                .collect()
        })
        .collect();
    perfect_match(&fits).is_some()
}

/// `InfusionRecipe.assemble`: a fresh result, with the input's component patch over it when `transfer_components`.
fn assemble(def: &Loaded, input: &ItemStack) -> ItemStack {
    let mut result = def.result.clone();
    if def.transfer {
        if let Some(patch) = input.components() {
            let _ = result.apply_components(patch.as_nbt());
        }
        if let Some(damage) = input.damage_component() {
            result.set_damage(damage);
        }
    }
    result
}

/// `getCraftingRemainder` per cell: MA's crystals by their own rule, anything else by the item's plain remainder.
fn remainder(host: &dyn Host, crystals: &Crystals, stack: &ItemStack) -> Option<ItemStack> {
    let unbreakable = if stack.item() == crystals.crystal {
        false
    } else if stack.item() == crystals.master {
        true
    } else {
        return host.item_crafting_remainder(stack);
    };
    let max = if unbreakable {
        0
    } else {
        item_rules::INFUSION_CRYSTAL_USES - 1
    };
    let unbreaking = stack
        .get(&Enchantments)
        .and_then(|levels| match levels.get(UNBREAKING) {
            Some(Tag::Int(level)) => u32::try_from(*level).ok(),
            _ => None,
        })
        .unwrap_or(0);
    let remainder =
        item_rules::crystal_remainder(stack.damage(), max, unbreaking, unbreakable, next_f64)?;
    let mut crystal = ItemStack::of(stack.item());
    if let Remainder::Damaged(damage) = remainder {
        crystal.set_damage(damage);
    }
    Some(crystal)
}

/// The stack's own `minecraft:enchantments` levels, read whole.
struct Enchantments;

impl Component for Enchantments {
    type Value = Tag;

    fn id(&self) -> &str {
        "minecraft:enchantments"
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        matches!(value, Tag::Compound(_)).then(|| value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The `InfusionRecipe` codec over one recipe file; `Err` names why the recipe is skipped.
fn decode<I, R>(
    recipe: &Recipe,
    ingredient: impl Fn(&str) -> Option<I>,
    result: impl Fn(&str) -> Option<R>,
) -> Result<Def<I, R>, String> {
    let json = &recipe.json;
    let input = json
        .get("input")
        .and_then(|value| ingredient(&value.to_string()))
        .ok_or("the input is missing or not an ingredient")?;
    let listed = json
        .get("ingredients")
        .and_then(|value| value.as_array())
        .ok_or("the ingredients are missing or not a list")?;
    validate_shape(listed.len())?;
    let ingredients = listed
        .iter()
        .map(|value| ingredient(&value.to_string()))
        .collect::<Option<Vec<_>>>()
        .ok_or("an ingredient does not parse")?;
    let result = json
        .get("result")
        .and_then(|value| result(&value.to_string()))
        .ok_or("the result is missing or not an item stack")?;
    let transfer = match json.get("transfer_components") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or("transfer_components is not a boolean")?,
    };
    Ok(Def {
        id: recipe.id.clone(),
        input,
        ingredients,
        result,
        transfer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(json: &str) -> Recipe {
        Recipe::new(
            "mysticalagriculture:test",
            INFUSION_RECIPE_TYPE,
            Arc::new(json.parse().expect("test JSON parses")),
        )
    }

    /// Parse an ingredient or result as its JSON text; `"bad"` stands for one the game refuses.
    fn text(json: &str) -> Option<String> {
        (json != "\"bad\"").then(|| json.to_owned())
    }

    fn decoded(json: &str) -> Result<Def<String, String>, String> {
        decode(&recipe(json), text, text)
    }

    #[test]
    fn a_full_recipe_decodes_in_file_order() {
        let def = decoded(
            r##"{"type":"mysticalagriculture:infusion","input":"minecraft:dirt",
            "ingredients":["#c:gems","minecraft:stone"],"result":{"id":"minecraft:diamond"},
            "transfer_components":true}"##,
        )
        .expect("decodes");
        assert_eq!(
            def,
            Def {
                id: "mysticalagriculture:test".to_owned(),
                input: "\"minecraft:dirt\"".to_owned(),
                ingredients: vec!["\"#c:gems\"".to_owned(), "\"minecraft:stone\"".to_owned()],
                result: r#"{"id":"minecraft:diamond"}"#.to_owned(),
                transfer: true,
            }
        );
    }

    #[test]
    fn transfer_components_defaults_to_false() {
        let def = decoded(r#"{"input":"a:b","ingredients":["a:c"],"result":{"id":"a:d"}}"#)
            .expect("decodes");
        assert!(!def.transfer);
    }

    #[test]
    fn a_list_ingredient_is_handed_over_whole() {
        let def = decoded(
            r#"{"input":["a:b","a:c"],"ingredients":[["a:d","a:e"]],"result":{"id":"a:f"}}"#,
        )
        .expect("decodes");
        assert_eq!(def.input, r#"["a:b","a:c"]"#);
        assert_eq!(def.ingredients, vec![r#"["a:d","a:e"]"#.to_owned()]);
    }

    #[test]
    fn zero_or_nine_ingredients_are_refused_with_upstream_messages() {
        assert_eq!(
            decoded(r#"{"input":"a:b","ingredients":[],"result":{"id":"a:d"}}"#),
            Err("No ingredients for infusion recipe".to_owned())
        );
        let nine = ["\"a:c\""; 9].join(",");
        assert_eq!(
            decoded(&format!(
                r#"{{"input":"a:b","ingredients":[{nine}],"result":{{"id":"a:d"}}}}"#
            )),
            Err("Too many ingredients for infusion recipe. The maximum is: 8".to_owned())
        );
        let eight = ["\"a:c\""; 8].join(",");
        assert!(
            decoded(&format!(
                r#"{{"input":"a:b","ingredients":[{eight}],"result":{{"id":"a:d"}}}}"#
            ))
            .is_ok()
        );
    }

    #[test]
    fn a_recipe_with_a_bad_or_missing_part_is_skipped() {
        for json in [
            r#"{"ingredients":["a:c"],"result":{"id":"a:d"}}"#,
            r#"{"input":"bad","ingredients":["a:c"],"result":{"id":"a:d"}}"#,
            r#"{"input":"a:b","result":{"id":"a:d"}}"#,
            r#"{"input":"a:b","ingredients":"a:c","result":{"id":"a:d"}}"#,
            r#"{"input":"a:b","ingredients":["a:c","bad"],"result":{"id":"a:d"}}"#,
            r#"{"input":"a:b","ingredients":["a:c"]}"#,
            r#"{"input":"a:b","ingredients":["a:c"],"result":"bad"}"#,
            r#"{"input":"a:b","ingredients":["a:c"],"result":{"id":"a:d"},"transfer_components":1}"#,
        ] {
            assert!(decoded(json).is_err(), "{json}");
        }
    }

    #[test]
    fn the_crystal_ids_are_ma_items() {
        for id in [INFUSION_CRYSTAL, MASTER_INFUSION_CRYSTAL] {
            assert!(
                id.starts_with(&format!("{}:", crate::seam::NAMESPACE)),
                "{id}"
            );
        }
    }

    #[test]
    fn the_enchantments_descriptor_takes_only_a_compound() {
        let levels = Tag::compound([(UNBREAKING, Tag::Int(2))]);
        assert_eq!(Enchantments.decode(&levels), Some(levels.clone()));
        assert_eq!(Enchantments.decode(&Tag::Int(2)), None);
    }
}
