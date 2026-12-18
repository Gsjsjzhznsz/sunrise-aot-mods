//! `extendedae:circuit_cutter`: the cutter's data recipes in upstream's JSON shape (`CircuitCutterRecipeSerializer`).

use mod_api::serde_json::Value;
use mod_api::{Host, Registrar};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(test)]
mod tests;

/// The item input: any of `ids`, `amount` of it from the one input slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ItemInput {
    pub(crate) ids: HashSet<String>,
    pub(crate) amount: u32,
}

/// The tank's fluid, in mB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FluidInput {
    pub(crate) fluid: String,
    pub(crate) amount: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Output {
    pub(crate) id: String,
    pub(crate) count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cut {
    pub(crate) id: String,
    pub(crate) input: ItemInput,
    pub(crate) fluid: Option<FluidInput>,
    pub(crate) output: Output,
}

pub(crate) fn register(r: &mut dyn Registrar) {
    r.register_recipe_type(super::RECIPE_TYPE);
    r.register_raw_recipe_serializer(super::RECIPE_TYPE, super::RECIPE_TYPE);
}

static CACHE: Mutex<Option<(Instant, Arc<Vec<Cut>>)>> = Mutex::new(None);

/// The recipes sorted by id, read again every ten seconds.
pub(crate) fn all(host: &dyn Host) -> Arc<Vec<Cut>> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, recipes)) = cache.as_ref()
        && at.elapsed().as_secs() < 10
    {
        return recipes.clone();
    }
    let fresh = Arc::new(load(host));
    // A host without them (a client before the sync) keeps no empty list over a good one.
    if !fresh.is_empty() {
        *cache = Some((Instant::now(), fresh.clone()));
    } else if let Some((_, recipes)) = cache.as_ref() {
        return recipes.clone();
    }
    fresh
}

pub(crate) fn forget_all() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The first recipe the input slot and the tank satisfy.
pub(crate) fn find<'a>(all: &'a [Cut], item: Option<(&str, u32)>, fluid: Option<(&str, i32)>) -> Option<&'a Cut> {
    let (id, count) = item?;
    all.iter().find(|r| {
        r.input.ids.contains(id)
            && count >= r.input.amount
            && r.fluid.as_ref().is_none_or(|want| fluid.is_some_and(|(held, mb)| held == want.fluid && mb >= want.amount))
    })
}

/// Takes what `r` uses from the input slot and the tank.
pub(crate) fn consume(r: &Cut, item: &mut Option<(String, u32)>, fluid: &mut Option<(String, i32)>) {
    if let Some((_, count)) = item {
        *count = count.saturating_sub(r.input.amount);
        if *count == 0 {
            *item = None;
        }
    }
    if let (Some(want), Some((_, mb))) = (&r.fluid, fluid.as_mut()) {
        *mb -= want.amount;
        if *mb <= 0 {
            *fluid = None;
        }
    }
}

pub(crate) fn is_ingredient(all: &[Cut], item: &str) -> bool {
    all.iter().any(|r| r.input.ids.contains(item))
}

fn load(host: &dyn Host) -> Vec<Cut> {
    let mut recipes: Vec<Cut> = host
        .recipes_of_type(super::RECIPE_TYPE)
        .iter()
        .filter_map(|r| {
            parse(host, &r.id, &r.json)
                .inspect_err(|field| eprintln!("[extendedae] Skipped circuit cutter recipe {}: bad `{field}`", r.id))
                .ok()
        })
        .collect();
    recipes.sort_by(|a, b| a.id.cmp(&b.id));
    recipes
}

/// One recipe file; the error names the field that is missing or bad.
pub(crate) fn parse(host: &dyn Host, id: &str, json: &Value) -> Result<Cut, &'static str> {
    let input = json.get("item_input").ok_or("item_input")?;
    let input = ItemInput {
        ids: input.get("ingredient").and_then(|v| ingredient_ids(host, v)).ok_or("item_input.ingredient")?,
        amount: positive(input.get("amount")).ok_or("item_input.amount")?,
    };
    let fluid = match json.get("fluid_input") {
        None => None,
        Some(fluid) => Some(FluidInput {
            fluid: resource_id(fluid.get("fluid")).ok_or("fluid_input.fluid")?,
            amount: positive(fluid.get("amount")).ok_or("fluid_input.amount")?,
        }),
    };
    let output = json.get("output").ok_or("output")?;
    let output = Output {
        id: resource_id(output.get("item")).ok_or("output.item")?,
        count: positive(output.get("count")).ok_or("output.count")?,
    };
    Ok(Cut { id: id.to_owned(), input, fluid, output })
}

fn positive<T: TryFrom<i64>>(v: Option<&Value>) -> Option<T> {
    v?.as_i64().filter(|n| *n > 0).and_then(|n| T::try_from(n).ok())
}

fn namespaced(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

fn resource_id(v: Option<&Value>) -> Option<String> {
    v?.as_str().filter(|s| !s.is_empty()).map(namespaced)
}

/// The items an ingredient names; None when it is malformed or names no item.
fn ingredient_ids(host: &dyn Host, v: &Value) -> Option<HashSet<String>> {
    let mut ids = HashSet::new();
    collect_ids(host, v, &mut ids)?;
    (!ids.is_empty()).then_some(ids)
}

fn collect_ids(host: &dyn Host, v: &Value, out: &mut HashSet<String>) -> Option<()> {
    if let Some(list) = v.as_array() {
        return list.iter().try_for_each(|e| collect_ids(host, e, out));
    }
    let (name, is_tag) = match v {
        Value::String(s) => s.strip_prefix('#').map_or((s.as_str(), false), |tag| (tag, true)),
        _ => match (v.get("item"), v.get("tag")) {
            (Some(item), None) => (item.as_str()?, false),
            (None, Some(tag)) => (tag.as_str()?, true),
            _ => return None,
        },
    };
    if name.is_empty() {
        return None;
    }
    if !is_tag {
        out.insert(namespaced(name));
    } else if let Some(tag) = host.recipe_ingredient(&Value::from(format!("#{}", namespaced(name))).to_string()).ok()? {
        out.extend(tag.items.iter().cloned());
        out.extend(tag.order.iter().cloned());
    }
    Some(())
}
