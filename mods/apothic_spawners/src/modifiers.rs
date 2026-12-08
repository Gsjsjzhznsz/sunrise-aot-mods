//! Spawner modifiers (`SpawnerModifier`, `StatModifier`, the stat classes' `applyModifier`) and `ModifierTrigger`.
//! The recipes are the jar's own files under the recipe type `apothic_spawners:spawner_modifier`, read through the
//! game's recipe table (data packs can add, change or remove them) and parsed once per load. Everything here runs on
//! the server: the client's click only asks.

use crate::stats::{self, FLAGS, Stats, VANILLA};
use mod_api::serde_json::{self, Value};
use mod_api::*;
use std::sync::{Arc, Mutex};

pub(crate) const RECIPE_TYPE: &str = "apothic_spawners:spawner_modifier";
pub(crate) const TRIGGER: &str = "apothic_spawners:spawner_modifier";

#[derive(Clone, Debug)]
pub(crate) struct Change {
    /// The stat's path (`min_delay`).
    pub stat: String,
    pub value: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub set: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Modifier {
    pub id: String,
    /// The ingredients as their JSON text (what the game's ingredient reader takes).
    pub main: String,
    pub off: Option<String>,
    /// `consumes_offhand`, false by default as in the codec.
    pub consumes_off: bool,
    pub changes: Vec<Change>,
}

impl Modifier {
    pub fn consumes_offhand(&self) -> bool {
        self.off.is_some() && self.consumes_off
    }
}

fn parse(recipe: &Recipe) -> Option<Modifier> {
    let (id, j) = (&recipe.id, &*recipe.json);
    let changes = j["stat_changes"]
        .as_array()?
        .iter()
        .filter_map(|c| {
            Some(Change {
                stat: c["type"].as_str()?.trim_start_matches("apothic_spawners:").to_owned(),
                value: c["value"].clone(),
                min: c["min"].as_f64(),
                max: c["max"].as_f64(),
                set: c["mode"].as_str() == Some("set"),
            })
        })
        .collect();
    Some(Modifier {
        id: id.to_owned(),
        main: j.get("mainhand")?.to_string(),
        off: j.get("offhand").filter(|o| !o.is_null()).map(|o| o.to_string()),
        consumes_off: j["consumes_offhand"].as_bool().unwrap_or(false),
        changes,
    })
}

static RECIPE_GEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The recipes or tags changed (`tags_updated`, `recipes_received`): the modifiers are parsed again.
pub(crate) fn recipes_changed() {
    RECIPE_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// The modifiers in force, parsed again only when the data changed (a load or `/reload`), in `findMatch`'s order:
/// those that also need an off-hand item first. The host answers each `recipes_of_type` with a new copy, so the
/// key is the data load, not the table's address; an empty table (no world yet) is not kept.
pub(crate) fn all(host: &dyn Host) -> Arc<Vec<Modifier>> {
    static CACHE: Mutex<Option<(usize, Arc<Vec<Modifier>>)>> = Mutex::new(None);
    let key = RECIPE_GEN.load(std::sync::atomic::Ordering::Relaxed);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, list)) = cache.as_ref()
        && *k == key
    {
        return list.clone();
    }
    let table = host.recipes_of_type(RECIPE_TYPE);
    let mut list: Vec<Modifier> = table.iter().filter_map(parse).collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list.sort_by_key(|m| m.off.is_none());
    let list = Arc::new(list);
    if !table.is_empty() {
        *cache = Some((key, list.clone()));
    }
    list
}

/// `Ingredient.test`, through the game's own ingredient reader (an id, a `#tag`, a list, or an object form).
pub(crate) fn ingredient_test(host: &dyn Host, json: &str, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack else { return false };
    match host.recipe_ingredient(json) {
        Ok(Some(i)) => i.test(host, stack),
        _ => false,
    }
}

/// The items an ingredient names, in order (for the guide's cards).
pub(crate) fn ingredient_items(host: &dyn Host, json: &str) -> Vec<String> {
    match host.recipe_ingredient(json) {
        Ok(Some(i)) => i.order.clone(),
        _ => Vec::new(),
    }
}

/// The spawner's six vanilla values, as `VanillaStat` reads them (`req_player_range` is the stats' own range).
pub(crate) fn vanilla_values(data: &Compound, stats: &Stats) -> [i32; 6] {
    std::array::from_fn(|i| {
        let (stat, field) = VANILLA[i];
        if stat == "req_player_range" { stats.range } else { stats::field(data, field).unwrap_or(0) }
    })
}

fn clamp_f(v: f64, min: Option<f64>, max: Option<f64>) -> f64 {
    let v = min.map_or(v, |m| v.max(m));
    max.map_or(v, |m| v.min(m))
}

/// `StatModifier.apply`: true when the stat changed.
fn apply(values: &mut [i32; 6], stats: &mut Stats, c: &Change) -> bool {
    if let Some(i) = VANILLA.iter().position(|(s, _)| *s == c.stat) {
        let Some(v) = c.value.as_f64() else { return false };
        let old = values[i];
        let new = if c.set { v as i64 } else { clamp_f(f64::from(old) + v, c.min, c.max) as i64 };
        // VanillaStat's codec holds a short.
        let new = new.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i32;
        values[i] = new;
        return new != old;
    }
    match c.stat.as_str() {
        "initial_health" => {
            let Some(v) = c.value.as_f64() else { return false };
            let old = stats.initial_health;
            if c.set {
                stats.initial_health = v as f32;
                return old != stats.initial_health;
            }
            stats.initial_health = clamp_f(f64::from(old) + v, c.min, c.max) as f32;
            (old - stats.initial_health).abs() > 1.0e-4
        }
        "echoing" => {
            let Some(v) = c.value.as_f64() else { return false };
            let old = stats.echoing;
            stats.echoing = if c.set { v as i32 } else { clamp_f(f64::from(old) + v, c.min, c.max) as i32 };
            old != stats.echoing
        }
        b => {
            let Some(v) = c.value.as_bool() else { return false };
            let Some(slot) = stats.flag_mut(b) else { return false };
            // BooleanStat: add and set both put the value.
            let old = *slot;
            *slot = v;
            old != v
        }
    }
}

/// The client's side of `useItemOn`: SUCCESS when the clicking stack is a modifier's main-hand item (the client
/// doesn't know the spawner's own stats, so it can't tell whether the modifier changes anything; the server does).
pub(crate) fn client_claims(host: &dyn Host, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let stack = click.stack?;
    if stack.item().id(host).and_then(crate::spawner::egg_kind).is_some() {
        return None;
    }
    all(host).iter().any(|m| ingredient_test(host, &m.main, Some(stack))).then_some(InteractionResult::Success)
}

/// `ApothSpawnerBlock.useItemOn` with a modifier: the server finds the match for the clicking hand's stack and the
/// other hand's, applies it, uses the items up (not in creative), fires the advancement trigger and updates the
/// block. Some when it took the click.
pub(crate) fn use_on_spawner(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let player = host.player(click.player)?;
    let living = LivingRef::new(player.entity());
    let level = player.level(host)?;
    let pos = click.pos;
    let be = stats::spawner_at(host, level, pos)?;
    let stack = living.with_hand_item(host, click.hand, |stack| stack.project()).flatten();
    let other_hand = if click.hand == Hand::Main { Hand::Off } else { Hand::Main };
    let other = living.with_hand_item(host, other_hand, |stack| stack.project()).flatten();
    let list = all(host);
    let m = list
        .iter()
        .find(|m| ingredient_test(host, &m.main, stack.as_ref()) && m.off.as_deref().is_none_or(|o| ingredient_test(host, o, other.as_ref())))?;
    let data = be.data(host)?;
    let mut stats = stats::get(host, pos).unwrap_or_else(|| Stats::for_range(stats::field(&data, "RequiredPlayerRange").unwrap_or(16)));
    let mut values = vanilla_values(&data, &stats);
    let before = values;
    let mut changed = false;
    for c in &m.changes {
        changed |= apply(&mut values, &mut stats, c);
    }
    if !changed {
        return None;
    }
    if !player.is_creative(host).unwrap_or(false) {
        if let Some(s) = stack {
            let _ = living.set_hand_item(host, click.hand, s.shrink(1));
        }
        if m.consumes_offhand()
            && let Some(s) = other
        {
            let _ = living.set_hand_item(host, other_hand, s.shrink(1));
        }
    }
    stats.range = values[4];
    stats.modified = true;
    // The vanilla fields that changed (the range goes through the activation rule).
    let fields: Vec<(&str, i32)> =
        (0..6).filter(|i| *i != 4 && values[*i] != before[*i]).map(|i| (VANILLA[i].1, values[i])).collect();
    if !fields.is_empty() {
        stats::write_fields(host, be, &fields);
    }
    stats.applied = i32::MIN;
    stats::sync_range(host, level, be, pos, &mut stats);
    let dim = level.dimension().id(host).unwrap_or_default().to_owned();
    stats::set(host, &dim, pos, Some(stats.clone()));
    // ModifierTrigger.trigger, for every criterion of the trigger the player hasn't been granted.
    let mut test = TriggerTest { values, stats };
    if let Ok(id) = Identifier::parse(TRIGGER) {
        let _ = player.trigger_criterion(host, &id, &mut test);
    }
    Some(InteractionResult::Success)
}

/// `ModifierTrigger.TriggerInstance.test` over the spawner as the modifier left it.
pub(crate) struct TriggerTest {
    values: [i32; 6],
    stats: Stats,
}

impl CriterionTest for TriggerTest {
    fn test(&mut self, criterion: &dyn CriterionContext) -> Result<bool, CriterionTestError> {
        Ok(matches(criterion.conditions(), &self.values, &self.stats))
    }
}

/// `MinMaxBounds.Ints` (a number, or `min` and/or `max`) for the six vanilla stats and an optional boolean for seven
/// flags (Burning has none in the codec).
pub(crate) fn matches(c: &Value, values: &[i32; 6], stats: &Stats) -> bool {
    let ints = |c: &Value, v: i32| match c {
        Value::Null => true,
        Value::Number(n) => n.as_i64() == Some(i64::from(v)),
        o => o["min"].as_i64().is_none_or(|m| i64::from(v) >= m) && o["max"].as_i64().is_none_or(|m| i64::from(v) <= m),
    };
    VANILLA.iter().enumerate().all(|(i, (stat, _))| ints(&c[*stat], values[i]))
        && FLAGS[..7].iter().all(|f| c[*f].as_bool().is_none_or(|want| want == stats.flag(f)))
}

/// The translations the stat lines use, read once from a client host (the lines are also built where only a
/// `&dyn Host` is lent: JEI's recipe function).
#[derive(Clone, Default)]
pub(crate) struct Lang(pub(crate) std::collections::HashMap<String, String>);

impl Lang {
    pub(crate) fn of(host: &dyn ClientHost) -> Lang {
        let mut keys: Vec<String> = Vec::new();
        for (s, _) in VANILLA.iter() {
            keys.push(format!("stat.apothic_spawners.{s}"));
            keys.push(format!("stat.apothic_spawners.{s}.desc"));
        }
        for s in FLAGS.iter().chain(["initial_health", "echoing"].iter()) {
            keys.push(format!("stat.apothic_spawners.{s}"));
            keys.push(format!("stat.apothic_spawners.{s}.desc"));
        }
        for m in ["concat", "value_concat", "on", "off", "min_value", "max_value", "mainhand", "offhand", "not_consumed", "rclick_spawner", "ctrl_stats", "shift_stats", "banned"] {
            keys.push(format!("misc.apothic_spawners.{m}"));
        }
        for n in 0..=10 {
            keys.push(format!("enchantment.level.{n}"));
        }
        keys.push("item.apothic_spawners.spawner".to_owned());
        keys.push("title.apothic_spawners.spawner".to_owned());
        Lang(keys.into_iter().filter_map(|k| host.translate(&k).map(|v| (k, v))).collect())
    }
    pub(crate) fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
}

// ---- What the stats look like (SpawnerStat names and formats; SpawnerCategory's lines for the guide).

/// `SpawnerStat.name`.
pub(crate) fn stat_name(lang: &Lang, stat: &str) -> String {
    lang.get(&format!("stat.apothic_spawners.{stat}")).unwrap_or_else(|| stat.to_owned())
}

pub(crate) fn misc(lang: &Lang, key: &str, a: &str, b: &str) -> String {
    let english = match key {
        "value_concat" => "%s: %s",
        "on" => "%s: On",
        "off" => "%s: Off",
        "min_value" => "Min Value: %s",
        "max_value" => "Max Value: %s",
        _ => "%s %s",
    };
    lang.get(&format!("misc.apothic_spawners.{key}"))
        .unwrap_or_else(|| english.to_owned())
        .replacen("%s", a, 1)
        .replacen("%s", b, 1)
}

/// PercentageStat.formatValue: `#.##` of the value in percent.
pub(crate) fn percent_text(v: f32) -> String {
    let s = format!("{:.2}", f64::from(v) * 100.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}%", if s == "-0" { "0" } else { s })
}

/// LevelStat.formatValue: the enchantment numeral, "-" before it below 0.
pub(crate) fn level_text(lang: &Lang, v: i32) -> String {
    let key = format!("enchantment.level.{}", v.unsigned_abs());
    let numeral = lang.get(&key).unwrap_or_else(|| v.unsigned_abs().to_string());
    if v < 0 { format!("-{numeral}") } else { numeral }
}

/// `SpawnerStats.generateTooltip`: the vanilla six always, the custom ones off their defaults (§ colours as Java's).
pub(crate) fn stat_lines(lang: &Lang, values: &[i32; 6], stats: &Stats) -> Vec<String> {
    let line = |stat: &str, v: String| format!("§a{}", misc(lang, "value_concat", &stat_name(lang, stat), &format!("§7{v}")));
    let mut out: Vec<String> = VANILLA.iter().enumerate().map(|(i, (s, _))| line(s, values[i].to_string())).collect();
    if stats.initial_health != 1.0 {
        out.push(line("initial_health", percent_text(stats.initial_health)));
    }
    for (i, f) in FLAGS.iter().enumerate() {
        if stats.flags[i] {
            out.push(format!("§2{}", stat_name(lang, f)));
        }
    }
    if stats.echoing != 0 {
        out.push(line("echoing", level_text(lang, stats.echoing)));
    }
    out
}

fn format_value(lang: &Lang, stat: &str, v: &str) -> String {
    let v: Value = serde_json::from_str(v).unwrap_or(Value::Null);
    match (stat, &v) {
        (_, Value::Bool(b)) => b.to_string(),
        ("initial_health", v) => percent_text(v.as_f64().unwrap_or(0.0) as f32),
        ("echoing", v) => level_text(lang, v.as_f64().unwrap_or(0.0) as i32),
        (_, Value::Number(n)) => n.as_i64().map_or_else(|| n.to_string(), |i| i.to_string()),
        (_, other) => other.to_string(),
    }
}

/// `SpawnerCategory.getStatMessage`.
#[cfg_attr(not(feature = "jei"), allow(dead_code))]
pub(crate) fn stat_message(lang: &Lang, c: &Change) -> String {
    let name = stat_name(lang, &c.stat);
    let value = format_value(lang, &c.stat, &c.value.to_string());
    if !c.set {
        let shown = match value.as_str() {
            "true" => "+".to_owned(),
            "false" => "-".to_owned(),
            v if c.value.as_f64().is_some_and(|n| n > 0.0) => format!("+{v}"),
            v => v.to_owned(),
        };
        misc(lang, "concat", &shown, &name)
    } else if c.value.is_number() {
        misc(lang, "value_concat", &name, &value)
    } else if value == "true" {
        misc(lang, "on", &name, "")
    } else {
        misc(lang, "off", &name, "")
    }
}

/// `SpawnerCategory.getTooltip` over a stat line: its name, what it does, and the bounds an added number keeps to.
#[cfg_attr(not(feature = "jei"), allow(dead_code))]
pub(crate) fn stat_tip(lang: &Lang, c: &Change) -> Vec<String> {
    let mut tip = vec![
        format!("§a§n{}", stat_name(lang, &c.stat)),
        format!("§7{}", lang.get(&format!("stat.apothic_spawners.{}.desc", c.stat)).unwrap_or_default()),
    ];
    if c.value.is_number() && !c.set {
        if c.min.is_some() || c.max.is_some() {
            tip.push(" ".to_owned());
        }
        for (bound, key) in [(c.min, "min_value"), (c.max, "max_value")] {
            if let Some(b) = bound {
                let v = format_value(lang, &c.stat, &serde_json::json!(b).to_string());
                tip.push(format!("§7{}", misc(lang, key, &v, "")));
            }
        }
    }
    tip
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn change(stat: &str, value: Value, min: Option<f64>, max: Option<f64>) -> Change {
        Change { stat: stat.to_owned(), value, min, max, set: false }
    }

    #[test]
    fn adds_stop_at_the_limit_and_report_no_change_there() {
        // Sugar: min delay -10, down to 20.
        let sugar = change("min_delay", json!(-10), Some(20.0), None);
        let mut stats = Stats::default();
        let mut values = [200, 800, 4, 6, 16, 4];
        assert!(apply(&mut values, &mut stats, &sugar));
        assert_eq!(values[0], 190);
        values[0] = 25;
        assert!(apply(&mut values, &mut stats, &sugar));
        assert_eq!(values[0], 20);
        assert!(!apply(&mut values, &mut stats, &sugar), "at the limit nothing changes, so the modifier is refused");
        // Spawn count +2 up to 16 (a short field).
        let eye = change("spawn_count", json!(2), None, Some(16.0));
        values[2] = 15;
        assert!(apply(&mut values, &mut stats, &eye));
        assert_eq!(values[2], 16);
    }

    #[test]
    fn flags_and_echoing() {
        let mut stats = Stats::default();
        let mut values = [200, 800, 4, 6, 16, 4];
        let chorus = Change { stat: "no_ai".into(), value: json!(true), min: None, max: None, set: true };
        assert!(apply(&mut values, &mut stats, &chorus));
        assert!(stats.flag("no_ai"));
        assert!(!apply(&mut values, &mut stats, &chorus));
        let shard = change("echoing", json!(1), None, Some(3.0));
        for _ in 0..3 {
            assert!(apply(&mut values, &mut stats, &shard));
        }
        assert_eq!(stats.echoing, 3);
        assert!(!apply(&mut values, &mut stats, &shard));
        let drip = change("initial_health", json!(-0.05), Some(0.2), None);
        assert!(apply(&mut values, &mut stats, &drip));
        assert!((stats.initial_health - 0.95).abs() < 1e-4);
    }

    #[test]
    fn advancement_conditions() {
        let mut stats = Stats::default();
        let values = [20, 800, 16, 6, 16, 4];
        assert!(matches(&json!({}), &values, &stats));
        assert!(matches(&json!({"min_delay": {"max": 20}}), &values, &stats));
        assert!(!matches(&json!({"min_delay": {"max": 19}}), &values, &stats));
        assert!(matches(&json!({"spawn_count": 16}), &values, &stats));
        assert!(!matches(&json!({"ignore_players": true}), &values, &stats));
        stats.flags[0] = true;
        assert!(matches(&json!({"ignore_players": true}), &values, &stats));
    }
}
