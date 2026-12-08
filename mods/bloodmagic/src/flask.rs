//! Alchemy flasks (ItemAlchemyFlask, ItemAlchemyFlaskThrowable, ItemAlchemyFlaskLingering, EffectHolder) and their
//! Alchemy Table recipes (RecipePotionFlaskBase and the seven kinds: effect, length, potency, transform, fill, cycle
//! and flask transform, `bloodmagic:flask_potion*`).
//!
//! A flask holds up to eight drinks (its durability) and a list of effects, each with its base duration, amplifier
//! and two duration factors (`effectholder`); what a drink gives is the list as effect instances (duration = base x
//! potency factor x length factor), kept on the flask as its potion contents. Drinking takes 32 ticks and a drink
//! (not in creative); a splash or lingering flask throws a potion of its effects instead (velocity 0.5, -20 degrees),
//! a throw a drink. In the Alchemy Table a flask with the other inputs of a flask recipe that can change it (the
//! highest priority wins, as Java's getPotionFlaskRecipe) becomes the changed flask in the empty output slot, every
//! input used up.
//!
//! Differences: an effect is kept by its id (`Id` as a string; Java's numeric registry id isn't stable across
//! versions); the thrown flask is the game's splash or lingering potion (Java's EntityPotionFlask does the same
//! splash); the effects Blood Magic adds (bounce, flight, gravity and the others) are left out of the recipes until
//! they're ported.

use crate::util::*;
use mod_api::*;
use std::sync::{Arc, Mutex};

pub const FLASK: &str = "bloodmagic:alchemy_flask";
pub const THROWABLE: &str = "bloodmagic:alchemy_flask_throwable";
pub const LINGERING: &str = "bloodmagic:alchemy_flask_lingering";
pub const FLASKS: [&str; 3] = [FLASK, THROWABLE, LINGERING];
pub const USES: u32 = 8;

pub fn is_flask(id: &str) -> bool {
    FLASKS.contains(&id)
}

/// EffectHolder.
#[derive(Clone, Debug, PartialEq)]
pub struct Holder {
    pub effect: String,
    pub duration: i32,
    pub amplifier: i32,
    pub amp_mod: f64,
    pub length_mod: f64,
}

impl Holder {
    fn new(effect: &str, duration: i32, amplifier: i32, amp_mod: f64, length_mod: f64) -> Holder {
        Holder { effect: effect.to_owned(), duration, amplifier, amp_mod, length_mod }
    }

    /// getEffectInstance: its duration.
    pub fn instance_duration(&self) -> i32 {
        (f64::from(self.duration) * self.amp_mod * self.length_mod) as i32
    }
}

pub fn holders(tag: &Compound) -> Vec<Holder> {
    let Some(Tag::List(list)) = tag.get(&java("effectholder")) else { return Vec::new() };
    list.iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => {
                let effect = get_s(c, "Id");
                (!effect.is_empty()).then(|| Holder {
                    effect,
                    duration: get_i(c, "Duration"),
                    amplifier: get_i(c, "Amplifier"),
                    amp_mod: get_d(c, "AmpDurationMod"),
                    length_mod: get_d(c, "LengthDurationMod"),
                })
            }
            _ => None,
        })
        .collect()
}

pub fn write_holders(tag: &mut Compound, list: &[Holder]) {
    let out = list
        .iter()
        .map(|h| {
            let mut c = Compound::new();
            set_s(&mut c, "Id", &h.effect);
            c.insert(java("Amplifier"), Tag::Byte(h.amplifier as i8));
            set_i(&mut c, "Duration", h.duration);
            set_d(&mut c, "AmpDurationMod", h.amp_mod);
            set_d(&mut c, "LengthDurationMod", h.length_mod);
            Tag::Compound(c)
        })
        .collect();
    tag.insert(java("effectholder"), Tag::List(out));
}

/// resyncEffectInstances: the holders as the stack's potion contents (custom effects), which drinking and the thrown
/// potion apply.
pub fn sync(stack: &mut ItemStack) {
    let list = holders(&custom_data(stack));
    let effects: Vec<Tag> = list
        .iter()
        .map(|h| {
            let mut c = Compound::new();
            set_s(&mut c, "id", &h.effect);
            c.insert(java("amplifier"), Tag::Byte(h.amplifier as i8));
            set_i(&mut c, "duration", h.instance_duration());
            set_b(&mut c, "ambient", false);
            set_b(&mut c, "show_particles", true);
            set_b(&mut c, "show_icon", true);
            Tag::Compound(c)
        })
        .collect();
    let mut contents = Compound::new();
    contents.insert(java("custom_effects"), Tag::List(effects));
    let mut patch = Compound::new();
    patch.insert(java("minecraft:potion_contents"), Tag::Compound(contents));
    let _ = stack.set_components(patch);
}

fn with_holders(stack: &ItemStack, list: &[Holder]) -> ItemStack {
    let mut out = stack.clone();
    let mut tag = custom_data(&out);
    write_holders(&mut tag, list);
    let _ = out.set(&CustomData, tag);
    sync(&mut out);
    out
}

// ---- The recipes.

#[derive(Clone, Debug)]
enum Kind {
    /// RecipePotionEffect: the effect added at its base duration.
    Effect { effect: String, duration: i32 },
    /// RecipePotionIncreaseLength.
    Length { effect: String, length: f64 },
    /// RecipePotionIncreasePotency.
    Potency { effect: String, amplifier: i32, amp_mod: f64 },
    /// RecipePotionTransform: the input effects become the output ones.
    Transform { inputs: Vec<String>, outputs: Vec<(String, i32)> },
    /// RecipePotionFill: the uses back, up to `max` effects kept.
    Fill { max: usize },
    /// RecipePotionCycle: the first effect to the end, `count` times.
    Cycle { count: usize },
    /// RecipePotionFlaskTransform: the flask turned into another (splash, lingering).
    Flask { output: ItemKey },
}

struct Recipe {
    inputs: Vec<Ingredient>,
    kind: Kind,
    syphon: i32,
    ticks: i32,
    tier: i32,
}

pub const TYPES: [&str; 7] = [
    "bloodmagic:flask_potioneffect",
    "bloodmagic:flask_potionlength",
    "bloodmagic:flask_potionpotency",
    "bloodmagic:flask_potiontransform",
    "bloodmagic:flask_potionfill",
    "bloodmagic:flask_potioncycle",
    "bloodmagic:flask_potionflasktransform",
];

static RECIPES: Mutex<Option<Arc<Vec<Recipe>>>> = Mutex::new(None);

pub fn forget_recipes() {
    *RECIPES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn parse(host: &dyn Host, kind: &str, j: &serde_json::Value) -> Option<Recipe> {
    let s = |k: &str| j.get(k).and_then(|v| v.as_str()).map(str::to_owned);
    let i = |k: &str| j.get(k).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let f = |k: &str| j.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let mut inputs = Vec::new();
    for v in j.get("input")?.as_array()? {
        inputs.push(host.recipe_ingredient(&v.to_string()).ok().flatten()?);
    }
    let kind = match kind {
        "bloodmagic:flask_potioneffect" => Kind::Effect { effect: s("effect")?, duration: i("baseDuration") },
        "bloodmagic:flask_potionlength" => Kind::Length { effect: s("effect")?, length: f("lengthDurMod") },
        "bloodmagic:flask_potionpotency" => Kind::Potency { effect: s("effect")?, amplifier: i("amplifier"), amp_mod: f("ampDurMod") },
        "bloodmagic:flask_potiontransform" => Kind::Transform {
            inputs: j.get("inputEffect")?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect(),
            outputs: j
                .get("outputEffect")?
                .as_array()?
                .iter()
                .filter_map(|o| Some((o.get("effect")?.as_str()?.to_owned(), o.get("baseDuration")?.as_i64()? as i32)))
                .collect(),
        },
        "bloodmagic:flask_potionfill" => Kind::Fill { max: i("max").max(0) as usize },
        "bloodmagic:flask_potioncycle" => Kind::Cycle { count: i("count").max(0) as usize },
        "bloodmagic:flask_potionflasktransform" => Kind::Flask { output: item_key(host, j.get("output")?.get("id")?.as_str()?)? },
        _ => return None,
    };
    Some(Recipe { inputs, kind, syphon: i("syphon"), ticks: i("ticks"), tier: i("upgradeLevel") })
}

fn recipes(host: &dyn Host) -> Arc<Vec<Recipe>> {
    let mut guard = RECIPES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = guard.as_ref() {
        return list.clone();
    }
    let mut list = Vec::new();
    for t in TYPES {
        for r in host.recipes_of_type(t).iter() {
            if let Some(recipe) = parse(host, t, &r.json) {
                list.push(recipe);
            }
        }
    }
    let list = Arc::new(list);
    if !list.is_empty() {
        *guard = Some(list.clone());
    }
    list
}

fn position(list: &[Holder], effect: &str) -> Option<usize> {
    list.iter().position(|h| h.effect == effect)
}

impl Kind {
    /// canModifyFlask.
    fn can_modify(&self, flask_item: Option<ItemKey>, list: &[Holder]) -> bool {
        match self {
            Kind::Effect { effect, .. } => position(list, effect).is_none(),
            Kind::Length { effect, length } => position(list, effect).is_some_and(|p| list[p].length_mod < *length),
            Kind::Potency { effect, amplifier, amp_mod } => position(list, effect)
                .is_some_and(|p| list[p].amplifier < *amplifier || (list[p].amplifier == *amplifier && list[p].amp_mod < *amp_mod)),
            Kind::Transform { inputs, outputs } => {
                if list.len() < inputs.len() {
                    return false;
                }
                // getDuplicateEffects: outputs already there at least as long.
                let mut left = outputs.clone();
                let mut duplicates = 0;
                for h in list {
                    if let Some(at) = left.iter().position(|(e, d)| *e == h.effect && *d <= h.duration) {
                        left.remove(at);
                        duplicates += 1;
                    }
                }
                if duplicates >= outputs.len() {
                    return false;
                }
                let mut wanted = inputs.clone();
                for h in list {
                    if let Some(at) = wanted.iter().position(|e| *e == h.effect) {
                        wanted.remove(at);
                    }
                }
                wanted.is_empty()
            }
            Kind::Fill { .. } => !list.is_empty(),
            Kind::Cycle { .. } => list.len() >= 2,
            Kind::Flask { output } => flask_item != Some(*output),
        }
    }

    /// getPriority.
    fn priority(&self, list: &[Holder]) -> i32 {
        match self {
            Kind::Effect { .. } | Kind::Fill { .. } | Kind::Cycle { .. } => 1,
            Kind::Length { effect, .. } | Kind::Potency { effect, .. } => position(list, effect).map_or(0, |p| p as i32 + 1),
            Kind::Transform { inputs, .. } => list
                .iter()
                .enumerate()
                .map(|(i, h)| inputs.iter().filter(|e| **e == h.effect).count() as i32 * (i as i32 + 1))
                .sum(),
            Kind::Flask { .. } => 0,
        }
    }

    /// getOutput.
    fn output(&self, flask: &ItemStack, list: &[Holder]) -> ItemStack {
        let mut list = list.to_vec();
        match self {
            Kind::Effect { effect, duration } => list.push(Holder::new(effect, *duration, 0, 1.0, 1.0)),
            Kind::Length { effect, length } => {
                for h in list.iter_mut().filter(|h| h.effect == *effect) {
                    h.length_mod = *length;
                }
            }
            Kind::Potency { effect, amplifier, amp_mod } => {
                for h in list.iter_mut().filter(|h| h.effect == *effect) {
                    h.amplifier = *amplifier;
                    h.amp_mod = *amp_mod;
                }
            }
            Kind::Transform { inputs, outputs } => {
                let keep = outputs.len() == 1 && inputs.len() == 1;
                let (mut amplifier, mut amp_mod, mut length_mod) = (0, 1.0, 1.0);
                for input in inputs {
                    if let Some(at) = position(&list, input) {
                        if keep {
                            (amplifier, amp_mod, length_mod) = (list[at].amplifier, list[at].amp_mod, list[at].length_mod);
                        }
                        list.remove(at);
                    }
                }
                for (effect, duration) in outputs {
                    if let Some(h) = list.iter_mut().find(|h| h.effect == *effect)
                        && h.duration < *duration
                    {
                        h.duration = *duration;
                    }
                }
                for (effect, duration) in outputs {
                    list.push(Holder::new(effect, *duration, amplifier, amp_mod, length_mod));
                }
            }
            Kind::Fill { max } => {
                list.truncate(*max);
                let mut out = with_holders(flask, &list);
                out.set_damage(0);
                return out;
            }
            Kind::Cycle { count } => {
                for _ in 0..*count {
                    if !list.is_empty() {
                        let first = list.remove(0);
                        list.push(first);
                    }
                }
            }
            Kind::Flask { output } => {
                let mut out = flask.clone();
                if let Some(mut changed) = ItemStack::new(*output, 1) {
                    if let Some(tag) = flask.get(&CustomData) {
                        let _ = changed.set(&CustomData, tag);
                    }
                    changed.set_damage(flask.damage());
                    sync(&mut changed);
                    out = changed;
                }
                return out;
            }
        }
        with_holders(flask, &list)
    }
}

/// What the table makes of a flask and the other inputs: (output, syphon, ticks, minimum tier).
pub struct FlaskCraft {
    pub output: ItemStack,
    pub syphon: i32,
    pub ticks: i32,
    pub tier: i32,
}

/// BloodMagicRecipeRegistrar.getPotionFlaskRecipe: among the recipes whose ingredients the other inputs match, the
/// highest-priority one that can change the flask.
pub fn craft_for(host: &dyn Host, flask: &ItemStack, others: &[&ItemStack]) -> Option<FlaskCraft> {
    if others.is_empty() {
        return None;
    }
    let list = holders(&custom_data(flask));
    let mut best: Option<(i32, FlaskCraft)> = None;
    for r in recipes(host).iter() {
        if !crate::table::matches(r.inputs.len(), others.len(), |i, j| r.inputs[i].test(host, others[j])) {
            continue;
        }
        if !r.kind.can_modify(Some(flask.item()), &list) {
            continue;
        }
        let p = r.kind.priority(&list);
        if best.as_ref().is_none_or(|(bp, _)| p > *bp) {
            best = Some((p, FlaskCraft { output: r.kind.output(flask, &list), syphon: r.syphon, ticks: r.ticks, tier: r.tier }));
        }
    }
    best.map(|(_, c)| c)
}

// ---- Using a flask.

/// use: no drinks left, no use (a drinkable flask starts drinking through its potion template).
pub fn spent(host: &dyn Host, stack: &ItemStack) -> bool {
    host.max_damage(stack.item()).is_some_and(|max| stack.damage() >= max)
}

/// finishUsingItem: the flask kept with a drink taken (not in creative); the effects were applied by its contents.
pub fn drunk(stack: &ItemStack, creative: bool) -> ItemStack {
    let mut out = stack.clone();
    if !creative {
        out.set_damage(out.damage() + 1);
    }
    out
}

/// ItemAlchemyFlaskThrowable.use (and the lingering one's): a splash (or lingering) potion of the flask's effects
/// thrown from the player, and a drink taken.
pub fn throw(host: &mut dyn ServerHost, player: u128, hand: Hand, lingering: bool) -> Option<InteractionResult> {
    let stack = crate::orbs::held(host, player, hand)?;
    if spent(&*host, &stack) || holders(&custom_data(&stack)).is_empty() {
        return Some(InteractionResult::Pass);
    }
    let p = host.player(player)?;
    let e = p.entity();
    let level = p.level(&*host)?;
    let eye = e.eye_position(&*host)?;
    let rot = e.rotation(&*host).unwrap_or([0.0, 0.0]);
    let pitch = rot[1] + -20.0;
    let (yr, pr) = (f64::from(rot[0]).to_radians(), f64::from(pitch).to_radians());
    // shootFromRotation(..., -20, 0.5, 1): the direction, times 0.5, with the thrower's motion added.
    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
    let own = e.delta_movement(&*host).unwrap_or([0.0, 0.0, 0.0]);
    let speed = 0.5;
    let spread = |v: f64| v + 0.0172275 * (next_double() * 2.0 - 1.0);
    let motion = [spread(dir[0]) * speed + own[0], spread(dir[1]) * speed + if e.on_ground(&*host).unwrap_or(false) { 0.0 } else { own[1] }, spread(dir[2]) * speed + own[2]];
    let kind = if lingering { "minecraft:lingering_potion" } else { "minecraft:splash_potion" };
    let mut potion = stack.clone();
    sync(&mut potion);
    let mut nbt = Compound::new();
    if let Some(mut item) = potion.to_nbt(&*host) {
        set_s(&mut item, "id", kind);
        nbt.insert(java("Item"), Tag::Compound(item));
    }
    nbt.insert(java("Motion"), Tag::List(motion.iter().map(|&m| Tag::Double(m.to_bits())).collect()));
    if let Some(uuid) = e.uuid(host) {
        nbt.insert(java("Owner"), Tag::IntArray(crate::orbs::uuid_ints(uuid)));
    }
    let at = [eye[0], eye[1] - 0.1, eye[2]];
    let _ = level.play_sound(host, "minecraft:entity.splash_potion.throw", at, SoundSource::Players, 0.5, 0.4 / (next_float() * 0.4 + 0.8), None);
    let _ = level.summon(host, kind, at, nbt);
    if !p.has_infinite_materials(&*host).unwrap_or(false) {
        let place = ItemPlace::PlayerHand { player, hand };
        let damage = stack.damage() + 1;
        let _ = host.transaction(|host, tx| place.edit(host, tx, |editor| editor.set_damage(damage)).map_err(|_| ()));
    }
    Some(InteractionResult::Success)
}

/// The flask's tooltip line: drinks left (its potion contents list the effects).
pub fn tooltip(host: &dyn Host, stack: &ItemStack) -> Text {
    let max = host.max_damage(stack.item()).unwrap_or(USES);
    let mut t = Text::translate("tooltip.bloodmagic.arctool.uses", vec![Text::literal(max.saturating_sub(stack.damage()).to_string())]);
    t.style.color = Some("gold".into());
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(e: &str, d: i32) -> Holder {
        Holder::new(e, d, 0, 1.0, 1.0)
    }

    #[test]
    fn effect_length_potency_rules() {
        let list = vec![h("minecraft:speed", 3600)];
        let add = Kind::Effect { effect: "minecraft:speed".into(), duration: 3600 };
        assert!(!add.can_modify(None, &list));
        let len = Kind::Length { effect: "minecraft:speed".into(), length: 2.6667 };
        assert!(len.can_modify(None, &list));
        assert_eq!(len.priority(&list), 1);
        let pot = Kind::Potency { effect: "minecraft:speed".into(), amplifier: 1, amp_mod: 0.5 };
        assert!(pot.can_modify(None, &list));
        assert!(!pot.can_modify(None, &[Holder::new("minecraft:speed", 3600, 1, 0.5, 1.0)]));
        assert_eq!(Holder::new("minecraft:speed", 3600, 1, 0.5, 2.0).instance_duration(), 3600);
    }

    #[test]
    fn transform_needs_its_inputs() {
        let t = Kind::Transform { inputs: vec!["minecraft:slow_falling".into()], outputs: vec![("minecraft:levitation".into(), 3600)] };
        assert!(t.can_modify(None, &[h("minecraft:slow_falling", 3600)]));
        assert!(!t.can_modify(None, &[h("minecraft:speed", 3600)]));
        assert!(!t.can_modify(None, &[h("minecraft:slow_falling", 3600), h("minecraft:levitation", 3600)]));
    }

    #[test]
    fn holders_round_trip() {
        let list = vec![Holder::new("minecraft:speed", 3600, 2, 0.25, 7.1112)];
        let mut tag = Compound::new();
        write_holders(&mut tag, &list);
        assert_eq!(holders(&tag), list);
    }
}
