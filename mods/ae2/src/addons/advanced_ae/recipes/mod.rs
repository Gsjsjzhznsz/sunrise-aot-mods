//! `advanced_ae:reaction`: the Reaction Chamber's data recipes in upstream 1.20.1's JSON shape (ReactionChamberRecipes).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use mod_api::serde_json::Value;
use mod_api::{Host, Registrar, RegistrationContext};

use crate::addons::advanced_ae::wire::REACTION;

#[cfg(test)]
mod tests;

/// One item input: any of `ids`, `amount` of it.
#[derive(Clone, Debug)]
pub(crate) struct ItemInput {
    pub(crate) ids: HashSet<String>,
    pub(crate) amount: u32,
}

/// The input tank's fluid, in mB.
#[derive(Clone, Debug)]
pub(crate) struct FluidInput {
    pub(crate) fluid: String,
    pub(crate) amount: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Output {
    Item { id: String, count: u32 },
    Fluid { id: String, amount: i32 },
}

#[derive(Clone, Debug)]
pub(crate) struct Reaction {
    pub(crate) id: String,
    pub(crate) inputs: Vec<ItemInput>,
    pub(crate) fluid: FluidInput,
    pub(crate) output: Output,
    pub(crate) energy: i64,
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    r.register_recipe_type(REACTION);
    r.register_raw_recipe_serializer(REACTION, REACTION);
}

static CACHE: Mutex<Option<(Instant, Arc<Vec<Reaction>>)>> = Mutex::new(None);

/// The recipes sorted by id, read again every ten seconds.
pub(crate) fn all(host: &dyn Host) -> Arc<Vec<Reaction>> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, recipes)) = cache.as_ref()
        && at.elapsed().as_secs() < 10
    {
        return recipes.clone();
    }
    let fresh = Arc::new(load(host));
    // A host without them (a client) keeps no empty list for the server.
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

/// The first recipe whose every item input sits in one slot and whose fluid the input tank holds.
pub(crate) fn find<'a>(all: &'a [Reaction], items: &[Option<(&str, u32)>], fluid: Option<(&str, i32)>) -> Option<&'a Reaction> {
    let (fluid, mb) = fluid?;
    all.iter().find(|r| {
        r.fluid.fluid == fluid
            && mb >= r.fluid.amount
            && r.inputs.iter().all(|want| items.iter().flatten().any(|&(id, count)| count >= want.amount && want.ids.contains(id)))
    })
}

/// Takes what `r` uses: each item input from the matching slots in order, then the fluid.
pub(crate) fn consume(r: &Reaction, items: &mut [Option<(String, u32)>], fluid: &mut Option<(String, i32)>) {
    for want in &r.inputs {
        let mut left = want.amount;
        for slot in items.iter_mut() {
            let Some((id, count)) = slot else { continue };
            if !want.ids.contains(id.as_str()) {
                continue;
            }
            let taken = left.min(*count);
            *count -= taken;
            left -= taken;
            if *count == 0 {
                *slot = None;
            }
        }
    }
    if let Some((_, mb)) = fluid {
        *mb -= r.fluid.amount;
        if *mb <= 0 {
            *fluid = None;
        }
    }
}

pub(crate) fn is_ingredient(all: &[Reaction], item: &str) -> bool {
    all.iter().any(|r| r.inputs.iter().any(|input| input.ids.contains(item)))
}

fn load(host: &dyn Host) -> Vec<Reaction> {
    let mut recipes: Vec<Reaction> = host
        .recipes_of_type(REACTION)
        .iter()
        .filter_map(|r| {
            parse(host, &r.id, &r.json)
                .inspect_err(|field| eprintln!("[advanced_ae] Skipped reaction recipe {}: bad `{field}`", r.id))
                .ok()
        })
        .collect();
    recipes.sort_by(|a, b| a.id.cmp(&b.id));
    recipes
}

/// One recipe file; the error names the field that is missing or bad.
fn parse(host: &dyn Host, id: &str, json: &Value) -> Result<Reaction, &'static str> {
    let inputs = json
        .get("input_items")
        .and_then(Value::as_array)
        .ok_or("input_items")?
        .iter()
        .map(|input| {
            Ok(ItemInput {
                ids: input.get("ingredient").and_then(|v| ingredient_ids(host, v)).ok_or("input_items.ingredient")?,
                amount: positive(input.get("amount")).ok_or("input_items.amount")?,
            })
        })
        .collect::<Result<_, &'static str>>()?;

    let fluid = json.get("fluid").and_then(|v| v.get("fluidStack")).ok_or("fluid.fluidStack")?;
    let fluid = FluidInput {
        fluid: resource_id(fluid.get("FluidName")).ok_or("fluid.fluidStack.FluidName")?,
        amount: positive(fluid.get("Amount")).ok_or("fluid.fluidStack.Amount")?,
    };

    let output = json.get("output").ok_or("output")?;
    let made = resource_id(output.get("id")).ok_or("output.id")?;
    let output = match output.get("#c").and_then(Value::as_str) {
        Some("ae2:i") => Output::Item { id: made, count: positive(output.get("#")).ok_or("output.#")? },
        Some("ae2:f") => Output::Fluid { id: made, amount: positive(output.get("#")).ok_or("output.#")? },
        _ => return Err("output.#c"),
    };

    let energy = json.get("energy").and_then(Value::as_i64).filter(|e| *e >= 0).ok_or("energy")?;
    Ok(Reaction { id: id.to_owned(), inputs, fluid, output, energy })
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
