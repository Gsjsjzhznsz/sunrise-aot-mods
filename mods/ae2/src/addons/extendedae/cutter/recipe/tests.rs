use super::*;
use mod_api::serde_json;
use mod_api::{Ingredient, Recipe, RecipeJsonError};

/// Serves recipe files and the tags the shipped recipes name, each with an item only the tag can name.
struct Stub(Vec<(String, Value)>);

impl mod_api::prelude::RecipesHost for Stub {
    fn recipes_of_type(&self, kind: &str) -> Arc<[Recipe]> {
        assert_eq!(kind, crate::addons::extendedae::cutter::RECIPE_TYPE);
        self.0.iter().map(|(name, json)| Recipe::new(format!("extendedae:{name}"), kind, Arc::new(json.clone()))).collect()
    }

    fn recipe_ingredient(&self, json: &str) -> Result<Option<Ingredient>, RecipeJsonError> {
        let items: &[&str] = match json {
            r##""#c:certus_quartz_blocks""## => &["ae2:quartz_block", "test:quartz_block"],
            r##""#c:storage_blocks/gold""## => &["minecraft:gold_block"],
            r##""#c:storage_blocks/diamond""## => &["minecraft:diamond_block"],
            r##""#c:storage_blocks/silicon""## => &["extendedae:silicon_block"],
            _ => return Ok(None),
        };
        Ok(Some(Ingredient::of(items.iter().map(|i| (*i).to_owned()).collect())))
    }
}

impl Host for Stub {}
mod_api::impl_host_areas!(Stub, except(recipes));

fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("valid json")
}

fn host() -> Stub {
    Stub(Vec::new())
}

fn ids(items: &[&str]) -> HashSet<String> {
    items.iter().map(|i| (*i).to_owned()).collect()
}

fn shipped() -> Vec<(String, Value)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/extendedae/recipe/cutter");
    let mut files: Vec<_> = std::fs::read_dir(&dir).expect("cutter recipe dir").map(|e| e.expect("entry").path()).collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let name = path.file_stem().expect("stem").to_string_lossy().into_owned();
            (format!("cutter/{name}"), json(&std::fs::read_to_string(&path).expect("readable")))
        })
        .collect()
}

#[test]
fn every_shipped_cutter_recipe_parses() {
    let files = shipped();
    assert_eq!(files.len(), 4);
    let host = Stub(files);
    let parsed = load(&host);
    assert_eq!(parsed.len(), 4, "a recipe was skipped");
    let by = |name: &str| parsed.iter().find(|r| r.id == format!("extendedae:cutter/{name}")).expect(name);
    let water = Some(FluidInput { fluid: "minecraft:water".into(), amount: 100 });

    let calculation = by("calculation");
    assert_eq!(calculation.input, ItemInput { ids: ids(&["ae2:quartz_block", "test:quartz_block"]), amount: 1 });
    assert_eq!(calculation.fluid, water);
    assert_eq!(calculation.output, Output { id: "ae2:printed_calculation_processor".into(), count: 4 });

    let logic = by("logic");
    assert_eq!(logic.input, ItemInput { ids: ids(&["minecraft:gold_block"]), amount: 1 });
    assert_eq!(logic.fluid, water);
    assert_eq!(logic.output, Output { id: "ae2:printed_logic_processor".into(), count: 9 });

    let engineering = by("engineering");
    assert_eq!(engineering.input, ItemInput { ids: ids(&["minecraft:diamond_block"]), amount: 1 });
    assert_eq!(engineering.fluid, water);
    assert_eq!(engineering.output, Output { id: "ae2:printed_engineering_processor".into(), count: 9 });

    let silicon = by("silicon");
    assert_eq!(silicon.input, ItemInput { ids: ids(&["extendedae:silicon_block"]), amount: 1 });
    assert_eq!(silicon.fluid, water);
    assert_eq!(silicon.output, Output { id: "ae2:printed_silicon".into(), count: 9 });
}

#[test]
fn the_recipes_are_sorted_by_id() {
    let host = Stub(shipped());
    let order: Vec<_> = load(&host).into_iter().map(|r| r.id).collect();
    assert_eq!(order, ["extendedae:cutter/calculation", "extendedae:cutter/engineering", "extendedae:cutter/logic", "extendedae:cutter/silicon"]);
}

#[test]
fn an_ingredient_may_be_an_item_a_tag_or_a_list_in_any_spelling() {
    let host = host();
    let parse_one = |ingredient: &str| {
        let text = format!(r#"{{"item_input":{{"ingredient":{ingredient},"amount":2}},"output":{{"item":"ae2:x","count":1}}}}"#);
        parse(&host, "extendedae:t", &json(&text))
    };
    assert_eq!(parse_one(r#""minecraft:gold_ingot""#).unwrap().input.ids, ids(&["minecraft:gold_ingot"]));
    assert_eq!(parse_one(r#""gold_ingot""#).unwrap().input.ids, ids(&["minecraft:gold_ingot"]));
    assert_eq!(parse_one(r#"{"item":"minecraft:iron_ingot"}"#).unwrap().input.ids, ids(&["minecraft:iron_ingot"]));
    assert_eq!(parse_one(r#"["minecraft:a","b:c"]"#).unwrap().input.ids, ids(&["minecraft:a", "b:c"]));
    assert_eq!(parse_one(r##""#unknown:tag""##), Err("item_input.ingredient"));
    assert_eq!(parse_one(r#"{"item":"a:b","tag":"c:d"}"#), Err("item_input.ingredient"));
    assert_eq!(parse_one(r#""""#), Err("item_input.ingredient"));
    assert_eq!(parse_one("[]"), Err("item_input.ingredient"));
}

#[test]
fn the_fluid_is_optional_and_a_bad_one_is_refused() {
    let host = host();
    let base = |extra: &str| format!(r#"{{"item_input":{{"ingredient":"a:b","amount":1}},{extra}"output":{{"item":"c:d","count":3}}}}"#);
    let none = parse(&host, "extendedae:t", &json(&base(""))).unwrap();
    assert_eq!(none.fluid, None);
    let some = parse(&host, "extendedae:t", &json(&base(r#""fluid_input":{"fluid":"water","amount":250},"#))).unwrap();
    assert_eq!(some.fluid, Some(FluidInput { fluid: "minecraft:water".into(), amount: 250 }));
    let bad_amount = base(r#""fluid_input":{"fluid":"water","amount":0},"#);
    assert_eq!(parse(&host, "extendedae:t", &json(&bad_amount)), Err("fluid_input.amount"));
    let no_fluid = base(r#""fluid_input":{"amount":5},"#);
    assert_eq!(parse(&host, "extendedae:t", &json(&no_fluid)), Err("fluid_input.fluid"));
}

#[test]
fn a_missing_or_bad_field_names_itself() {
    let host = host();
    let check = |text: &str, field: &'static str| assert_eq!(parse(&host, "extendedae:t", &json(text)), Err(field), "{text}");
    check(r#"{"output":{"item":"a:b","count":1}}"#, "item_input");
    check(r#"{"item_input":{"ingredient":"a:b"},"output":{"item":"a:b","count":1}}"#, "item_input.amount");
    check(r#"{"item_input":{"ingredient":"a:b","amount":-1},"output":{"item":"a:b","count":1}}"#, "item_input.amount");
    check(r#"{"item_input":{"ingredient":"a:b","amount":1}}"#, "output");
    check(r#"{"item_input":{"ingredient":"a:b","amount":1},"output":{"count":1}}"#, "output.item");
    check(r#"{"item_input":{"ingredient":"a:b","amount":1},"output":{"item":"a:b","count":0}}"#, "output.count");
}

fn cut(item: &str, amount: u32, fluid: Option<(&str, i32)>, out: (&str, u32)) -> Cut {
    Cut {
        id: "extendedae:t".into(),
        input: ItemInput { ids: ids(&[item]), amount },
        fluid: fluid.map(|(fluid, amount)| FluidInput { fluid: fluid.into(), amount }),
        output: Output { id: out.0.into(), count: out.1 },
    }
}

#[test]
fn find_needs_the_item_count_and_the_fluid() {
    let all = vec![cut("a:gold", 2, Some(("minecraft:water", 100)), ("ae2:logic", 9))];
    let water = Some(("minecraft:water", 100));
    assert!(find(&all, Some(("a:gold", 2)), water).is_some());
    assert!(find(&all, Some(("a:gold", 64)), Some(("minecraft:water", 16_000))).is_some());
    assert!(find(&all, Some(("a:gold", 1)), water).is_none(), "too few items");
    assert!(find(&all, Some(("a:gold", 2)), Some(("minecraft:water", 99))).is_none(), "too little fluid");
    assert!(find(&all, Some(("a:gold", 2)), Some(("minecraft:lava", 1000))).is_none(), "wrong fluid");
    assert!(find(&all, Some(("a:gold", 2)), None).is_none(), "no fluid");
    assert!(find(&all, Some(("a:iron", 2)), water).is_none(), "wrong item");
    assert!(find(&all, None, water).is_none(), "empty input");
}

#[test]
fn a_recipe_without_a_fluid_needs_none() {
    let all = vec![cut("a:gold", 1, None, ("ae2:x", 1))];
    assert!(find(&all, Some(("a:gold", 1)), None).is_some());
    assert!(find(&all, Some(("a:gold", 1)), Some(("minecraft:lava", 5))).is_some());
}

#[test]
fn the_first_matching_recipe_wins() {
    let all = vec![cut("a:gold", 1, None, ("ae2:first", 1)), cut("a:gold", 1, None, ("ae2:second", 1))];
    assert_eq!(find(&all, Some(("a:gold", 1)), None).map(|r| r.output.id.as_str()), Some("ae2:first"));
}

#[test]
fn consume_takes_the_amount_and_the_fluid_and_empties_what_runs_out() {
    let recipe = cut("a:gold", 2, Some(("minecraft:water", 100)), ("ae2:logic", 9));
    let (mut item, mut fluid) = (Some(("a:gold".to_owned(), 5)), Some(("minecraft:water".to_owned(), 250)));
    consume(&recipe, &mut item, &mut fluid);
    assert_eq!((item.clone(), fluid.clone()), (Some(("a:gold".to_owned(), 3)), Some(("minecraft:water".to_owned(), 150))));
    consume(&recipe, &mut item, &mut fluid);
    assert_eq!((item.clone(), fluid.clone()), (Some(("a:gold".to_owned(), 1)), Some(("minecraft:water".to_owned(), 50))));
    let mut item = Some(("a:gold".to_owned(), 2));
    let mut fluid = Some(("minecraft:water".to_owned(), 100));
    consume(&recipe, &mut item, &mut fluid);
    assert_eq!((item, fluid), (None, None));
}

#[test]
fn consume_leaves_the_tank_alone_for_a_fluidless_recipe() {
    let recipe = cut("a:gold", 1, None, ("ae2:x", 1));
    let (mut item, mut fluid) = (Some(("a:gold".to_owned(), 1)), Some(("minecraft:lava".to_owned(), 700)));
    consume(&recipe, &mut item, &mut fluid);
    assert_eq!((item, fluid), (None, Some(("minecraft:lava".to_owned(), 700))));
}

#[test]
fn only_an_input_item_is_an_ingredient() {
    let all = vec![cut("a:gold", 1, None, ("ae2:x", 1))];
    assert!(is_ingredient(&all, "a:gold"));
    assert!(!is_ingredient(&all, "ae2:x"));
    assert!(!is_ingredient(&[], "a:gold"));
}
