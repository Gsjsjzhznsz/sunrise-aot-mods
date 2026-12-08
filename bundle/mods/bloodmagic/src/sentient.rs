//! The sentient tools (milestone 3): ItemSentientSword, ItemSentientAxe, ItemSentientPickaxe, ItemSentientShovel and
//! ItemSentientScythe.
//!
//! A sentient tool draws on the will its holder carries (souls and gems). `recalculatePowers` picks the player's
//! largest will type (as Java has it, see `crystal::largest_type`) and the bracket of that will (16, 60, 200, 400,
//! 1000, 2000 and 4000), and writes into the stack what the tool then does: its attack damage and speed, the will
//! each hit drains, the will a kill drops and, for the vengeful, movement speed; the digging tools also dig faster.
//! It runs when the player attacks with it, hits with it and uses it. The stack's attribute modifiers come only from
//! those stored values (Java's getAttributeModifiers), so a tool never recalculated hits for nothing extra.
//!
//! A hit drains will of the tool's type (when the player has enough), and: corrosive withers the target, steadfast
//! turns a kill into absorption (5% of the target's max health, at most 10). A monster killed with one (anything
//! on Peaceful) drops will of the tool's type into the player's gems, the rest on the ground.
//!
//! The scythe also hits all around: a hit on a mob strikes everything in the mob's box stretched 2 blocks toward
//! +x, +y and +z (the mob too, which its hurt time mostly shields), and each swing everything within 2 blocks of the
//! point 2 blocks ahead of the eyes, with the player's attack damage scaled by the swing's charge (Java's copy of
//! Player.attack: sprint knockback, critical hits, sweep and hit sounds, 0.1 exhaustion; the type's effect on each
//! hit). A swing that strikes anything wears the scythe by 2.
//!
//! Not ported here: the will gauge.
//! Differences: looting is the weapon's own enchantment level (other mods' changes to it are missed), the dig speed is
//! applied on the server only (the client predicts the template's speed and the server corrects it), and the
//! template's wear is kept (Java's axe wears 1 a hit where an axe wears 2).

use crate::util::*;
use crate::will::WillType;
use mod_api::*;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Sword,
    Axe,
    Pickaxe,
    Shovel,
    Scythe,
}

pub const TOOLS: [(&str, Tool); 5] = [
    ("bloodmagic:soulsword", Tool::Sword),
    ("bloodmagic:soulaxe", Tool::Axe),
    ("bloodmagic:soulpickaxe", Tool::Pickaxe),
    ("bloodmagic:soulshovel", Tool::Shovel),
    ("bloodmagic:soulscythe", Tool::Scythe),
];

const BRACKET: [f64; 7] = [16.0, 60.0, 200.0, 400.0, 1000.0, 2000.0, 4000.0];
const DRAIN: [f64; 7] = [0.05, 0.1, 0.2, 0.4, 0.75, 1.0, 1.25];
const SOUL_DROP: [f64; 7] = [2.0, 4.0, 7.0, 10.0, 13.0, 15.0, 18.0];
const STATIC_DROP: [f64; 7] = [1.0, 1.0, 2.0, 3.0, 3.0, 4.0, 4.0];
const ABSORPTION_TIME: [i32; 7] = [200, 300, 400, 500, 600, 700, 800];
const MAX_ABSORPTION: f32 = 10.0;
const POISON_TIME: [i32; 7] = [25, 50, 60, 80, 100, 120, 150];
const POISON_LEVEL: [i32; 7] = [0, 0, 0, 1, 1, 1, 1];
const MOVEMENT_SPEED: [f64; 7] = [0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.4];
const DIG_SPEED: [f64; 7] = [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0];

/// One tool's numbers.
struct Spec {
    /// `5 + extra` for the sword, `baseAttackDamage + extra` for the others.
    base_damage: f64,
    /// The attack speed below the first bracket.
    inactive_speed: f64,
    /// getAttackSpeed for the types without a table.
    default_speed: f64,
    /// Extra damage: raw and corrosive, destructive, vengeful, steadfast.
    damage: [[f64; 7]; 4],
    vengeful_speed: [f64; 7],
    destructive_speed: [f64; 7],
    digs: bool,
    flavour: &'static str,
}

const TOOL_DAMAGE: [[f64; 7]; 4] = [
    [1.0, 2.0, 3.0, 3.5, 4.0, 4.5, 5.0],
    [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
    [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0],
    [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0],
];
const TOOL_VENGEFUL_SPEED: [f64; 7] = [-3.0, -2.8, -2.7, -2.6, -2.5, -2.4, -2.3];
const TOOL_DESTRUCTIVE_SPEED: [f64; 7] = [-3.1, -3.1, -3.2, -3.3, -3.3, -3.3, -3.3];

fn spec(tool: Tool) -> Spec {
    let digger = |base_damage, inactive_speed, flavour| Spec {
        base_damage,
        inactive_speed,
        default_speed: -2.9,
        damage: TOOL_DAMAGE,
        vengeful_speed: TOOL_VENGEFUL_SPEED,
        destructive_speed: TOOL_DESTRUCTIVE_SPEED,
        digs: true,
        flavour,
    };
    match tool {
        Tool::Sword => Spec {
            base_damage: 5.0,
            inactive_speed: -2.4,
            default_speed: -2.4,
            damage: [
                [1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0],
                [1.5, 2.25, 3.0, 3.75, 4.5, 5.25, 6.0],
                [0.0, 0.5, 1.0, 1.5, 2.0, 2.25, 2.5],
                [0.0, 0.5, 1.0, 1.5, 2.0, 2.25, 2.5],
            ],
            vengeful_speed: [-2.1, -2.0, -1.8, -1.7, -1.6, -1.6, -1.5],
            destructive_speed: [-2.6, -2.7, -2.8, -2.9, -3.0, -3.0, -3.0],
            digs: false,
            flavour: "tooltip.bloodmagic.sentientSword.desc",
        },
        Tool::Axe => digger(8.0, -3.0, "tooltip.bloodmagic.sentientAxe.desc"),
        Tool::Pickaxe => digger(3.0, -2.8, "tooltip.bloodmagic.sentientPickaxe.desc"),
        Tool::Shovel => digger(3.0, -2.8, "tooltip.bloodmagic.sentientShovel.desc"),
        Tool::Scythe => digger(4.0, -3.0, "tooltip.bloodmagic.sentientScythe.desc"),
    }
}

/// getLevel: the highest bracket the will reaches, -1 below the first.
pub fn bracket(will: f64) -> i32 {
    BRACKET.iter().rposition(|&b| will >= b).map_or(-1, |i| i as i32)
}

fn extra_damage(s: &Spec, t: WillType, level: i32) -> f64 {
    if level < 0 {
        return 0.0;
    }
    let row = match t {
        WillType::Default | WillType::Corrosive => 0,
        WillType::Destructive => 1,
        WillType::Vengeful => 2,
        WillType::Steadfast => 3,
    };
    s.damage[row][level as usize]
}

/// recalculatePowers(stack, type, will): what it writes into the stack's tag (Java's keys).
pub fn powers(tool: Tool, t: WillType, will: f64, tag: &mut Compound) {
    let s = spec(tool);
    let shown = if will > 0.0 { t } else { WillType::Default };
    set_s(tag, "demonWillType", &shown.name().to_ascii_uppercase());
    let level = bracket(will);
    let at = |table: &[f64; 7], otherwise: f64| if level >= 0 { table[level as usize] } else { otherwise };
    if tool == Tool::Sword {
        set_b(tag, "activated", will > 16.0);
    }
    set_d(tag, "soulSwordActiveDrain", at(&DRAIN, 0.0));
    set_d(tag, "soulSwordDamage", s.base_damage + extra_damage(&s, t, level));
    set_d(tag, "soulSwordStaticDrop", at(&STATIC_DROP, 1.0));
    set_d(tag, "soulSwordDrop", at(&SOUL_DROP, 0.0));
    let speed = match t {
        WillType::Vengeful => at(&s.vengeful_speed, s.inactive_speed),
        WillType::Destructive => at(&s.destructive_speed, s.inactive_speed),
        _ if level >= 0 => s.default_speed,
        _ => s.inactive_speed,
    };
    set_d(tag, "soulSwordAttackSpeed", speed);
    // healthBonus is all zeros in Java (a TODO there).
    set_d(tag, "soulSwordHealth", 0.0);
    set_d(tag, "soulSwordSpeed", if t == WillType::Vengeful { at(&MOVEMENT_SPEED, 0.0) } else { 0.0 });
    if s.digs {
        set_d(tag, "soulSwordDigSpeed", at(&DIG_SPEED, 0.0));
    }
}

/// getCurrentType: the stored type, raw when there is none.
pub fn current_type(tag: &Compound) -> WillType {
    WillType::by_name(&get_s(tag, "demonWillType").to_ascii_lowercase()).unwrap_or(WillType::Default)
}

/// The tools' item keys, known from registration (the attribute hook has no host).
static KEYS: OnceLock<Vec<(ItemKey, Tool)>> = OnceLock::new();

struct Effects {
    wither: EffectKey,
    absorption: EffectKey,
}

static EFFECTS: OnceLock<Effects> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) -> Vec<(ItemKey, Tool)> {
    let keys: Vec<(ItemKey, Tool)> = TOOLS.iter().map(|&(id, tool)| (r.item_key(id), tool)).collect();
    let _ = KEYS.set(keys.clone());
    let _ = EFFECTS.set(Effects {
        wither: r.effect_key("minecraft:wither"),
        absorption: r.effect_key("minecraft:absorption"),
    });
    keys
}

pub fn tool_of(item: ItemKey) -> Option<Tool> {
    KEYS.get()?.iter().find(|(k, _)| *k == item).map(|(_, t)| *t)
}

fn id(text: &str) -> Option<Identifier> {
    Identifier::parse(text).ok()
}

/// getAttributeModifiers(MAINHAND): attack damage and speed, max health and movement speed from the stored values.
pub fn attribute_modifiers(stack: &ItemStackView<'_>, modifiers: &mut ItemAttributeModifiers) {
    if tool_of(stack.item()).is_none() {
        return;
    }
    let tag = stack.get(&CustomData).unwrap_or_default();
    let entries = [
        ("minecraft:attack_damage", "minecraft:base_attack_damage", get_d(&tag, "soulSwordDamage")),
        ("minecraft:attack_speed", "minecraft:base_attack_speed", get_d(&tag, "soulSwordAttackSpeed")),
        ("minecraft:max_health", "bloodmagic:sentient_health", get_d(&tag, "soulSwordHealth")),
        ("minecraft:movement_speed", "bloodmagic:sentient_speed", get_d(&tag, "soulSwordSpeed")),
    ];
    for (attribute, modifier, amount) in entries {
        let (Some(attribute), Some(modifier)) = (id(attribute), id(modifier)) else { continue };
        modifiers.replace(
            attribute,
            AttributeModifier::new(modifier, amount, AttributeOperation::AddValue),
            EquipmentSlotGroup::MainHand,
        );
    }
}

/// recalculatePowers(stack, world, player) on the stack in `hand`; the tool, its type and the player's will of it.
pub fn recalculate(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<(Tool, WillType, f64)> {
    let stack = crate::orbs::held(host, player, hand)?;
    let tool = tool_of(stack.item())?;
    let t = crate::crystal::largest_type(host, player);
    let will = crate::crystal::player_will(host, player, t);
    crate::orbs::edit_held_tag(host, player, hand, |tag| powers(tool, t, will, tag));
    let shown = if will > 0.0 { t } else { WillType::Default };
    Some((tool, shown, crate::crystal::player_will(host, player, shown)))
}

fn acting_player(host: &mut dyn ServerHost) -> Option<u128> {
    let p = host.players().acting_player()?;
    p.entity().uuid(host)
}

/// onLeftClickEntity: recalculate, then drain the hit's will when the player has it (the attack goes on either way).
pub fn attack(host: &mut dyn ServerHost) {
    let Some(player) = acting_player(host) else { return };
    let Some((_, t, will)) = recalculate(host, player, Hand::Main) else { return };
    let Some(stack) = crate::orbs::held(host, player, Hand::Main) else { return };
    let drain = get_d(&custom_data(&stack), "soulSwordActiveDrain");
    if drain > 0.0 && drain <= will {
        crate::will::consume(host, player, t, drain);
    }
}

/// hurtEnemy: recalculate, then the type's effect on the target (applyEffectToEntity); the scythe strikes around
/// the target instead.
pub fn hurt_enemy(host: &mut dyn ServerHost, target: u32) {
    let Some(player) = acting_player(host) else { return };
    let Some((tool, t, will)) = recalculate(host, player, Hand::Main) else { return };
    let Some(target) = host.entity(target) else { return };
    let level = bracket(will);
    if tool == Tool::Scythe {
        area_attack(host, player, t, level, Some(target), 1.0);
    } else {
        apply_effect(host, player, t, level, target);
    }
}

/// ItemSentientScythe.onEntitySwing: recalculate, strike the area ahead, and wear by 2 when anything was struck.
pub fn swing(host: &mut dyn ServerHost, entity: i32) {
    let Some(e) = u32::try_from(entity).ok().and_then(|id| host.entity(id)) else { return };
    let Some(player) = e.uuid(host) else { return };
    let Some(stack) = crate::orbs::held(host, player, Hand::Main) else { return };
    if tool_of(stack.item()) != Some(Tool::Scythe) {
        return;
    }
    let Some((_, t, will)) = recalculate(host, player, Hand::Main) else { return };
    let Some(p) = host.player(player) else { return };
    let scale = p.attack_strength_scale(&*host, 0.5).unwrap_or(1.0);
    if area_attack(host, player, t, bracket(will), None, scale) > 0 {
        let _ = LivingRef::new(e).hurt_and_break(host, EquipmentSlot::MainHand, 2);
    }
}

/// attackEntitiesInAreaExcludingEntity: everything alive in the box (see the module doc) but the player, struck with
/// the player's attack damage; how many were struck.
fn area_attack(host: &mut dyn ServerHost, player: u128, t: WillType, level: i32, around: Option<EntityRef>, scale: f32) -> u32 {
    let Some(p) = host.player(player) else { return 0 };
    let me = p.entity();
    let Some(lvl) = me.level(&*host) else { return 0 };
    let (min, max) = match around {
        Some(target) => {
            let Some([lo, hi]) = target.bounding_box(&*host) else { return 0 };
            (lo, [hi[0] + 2.0, hi[1] + 2.0, hi[2] + 2.0])
        }
        None => {
            let (Some(eye), Some(look)) = (me.eye_position(&*host), me.view_vector(&*host)) else { return 0 };
            let c: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * 2.0);
            (c.map(|v| v - 2.0), c.map(|v| v + 2.0))
        }
    };
    let mut list = Vec::new();
    let _ = lvl.visit_entities_in(&*host, min, max, &mut |e| {
        list.push(e);
        std::ops::ControlFlow::Continue(())
    });
    let me_living = LivingRef::new(me);
    let base = me_living.attribute_value(&*host, "minecraft:attack_damage").unwrap_or(1.0) as f32;
    let mut damage = base * (0.2 + scale * scale * 0.8) * scale;
    let _ = p.set_attack_strength_ticker(host, 0);
    let strong = scale > 0.9;
    let sprinting = me.is_sprinting(&*host).unwrap_or(false);
    let at = me.position(&*host).unwrap_or([0.0; 3]);
    let sound = |host: &mut dyn ServerHost, id: &str| {
        let _ = lvl.play_sound(host, id, at, SoundSource::Players, 1.0, 1.0, None);
    };
    let mut knock = 0.0f32;
    if sprinting && strong {
        sound(host, "minecraft:entity.player.attack.knockback");
        knock = 1.0;
    }
    let crit = strong
        && !sprinting
        && me.fall_distance(&*host).unwrap_or(0.0) > 0.0
        && !me.on_ground(&*host).unwrap_or(true)
        && !me.is_in_water(&*host).unwrap_or(false)
        && !me.is_passenger(&*host).unwrap_or(false);
    let yaw = me.rotation(&*host).map_or(0.0, |r| r[0]).to_radians();
    let (mut count, mut hit, mut strong_hit, mut weak_hit, mut no_damage) = (0, false, false, false, false);
    for e in list {
        if e == me || !e.is_alive(&*host).unwrap_or(false) || e.spectator(&*host).unwrap_or(false) {
            continue;
        }
        let living = LivingRef::new(e);
        if living.health(&*host).is_none() {
            continue;
        }
        if crit {
            // As Java's: the critical multiplier compounds over the targets of one strike.
            damage *= 1.5;
        }
        count += 1;
        if e.hurt(host, "minecraft:player_attack", damage, Some(me), Some(me)).unwrap_or(false) {
            hit = true;
            if knock > 0.0 {
                let _ = living.knockback(host, f64::from(knock * 0.5), [f64::from(yaw.sin()), f64::from(-yaw.cos())]);
            }
            if !crit {
                if strong {
                    strong_hit = true;
                } else {
                    weak_hit = true;
                }
            }
            apply_effect(host, player, t, level, e);
        } else {
            no_damage = true;
        }
    }
    if hit {
        if knock > 0.0 {
            if let Some(v) = me.delta_movement(&*host) {
                let _ = crate::util::set_synced_delta_movement(host, me, [v[0] * 0.6, v[1], v[2] * 0.6]);
            }
            let _ = me.set_sprinting(host, false);
        }
        let _ = p.add_exhaustion(host, 0.1);
        sound(host, "minecraft:entity.player.attack.sweep");
    }
    if no_damage {
        sound(host, "minecraft:entity.player.attack.nodamage");
    }
    if strong_hit {
        sound(host, "minecraft:entity.player.attack.strong");
    }
    if weak_hit {
        sound(host, "minecraft:entity.player.attack.weak");
    }
    count
}

/// applyEffectToEntity: corrosive withers, a steadfast kill gives absorption.
fn apply_effect(host: &mut dyn ServerHost, player: u128, t: WillType, level: i32, target: EntityRef) {
    if level < 0 {
        return;
    }
    let Some(effects) = EFFECTS.get() else { return };
    let target = LivingRef::new(target);
    let l = level as usize;
    match t {
        WillType::Corrosive => {
            let _ = target.add_effect(host, &ActiveEffect::new(effects.wither, POISON_TIME[l], POISON_LEVEL[l], false, true, true));
        }
        WillType::Steadfast if !target.entity().is_alive(&*host).unwrap_or(true) => {
            let Some(attacker) = host.player(player) else { return };
            let attacker = LivingRef::new(attacker.entity());
            let absorption = attacker.absorption(&*host).unwrap_or(0.0);
            let max_health = target.max_health(&*host).unwrap_or(0.0);
            let _ = attacker.add_effect(host, &ActiveEffect::new(effects.absorption, ABSORPTION_TIME[l], 127, false, false, false));
            let _ = attacker.set_absorption(host, (absorption + max_health * 0.05).min(MAX_ABSORPTION));
        }
        _ => {}
    }
}

/// getRandomDemonWillDrop and WillHandler.onLivingDrops: a monster (anything on Peaceful) killed with a sentient
/// tool drops will of its type, `(drop * random + static) * maxHealth / 20` (two thirds for a slime), poured into the
/// player's gems; what doesn't fit drops where it died.
pub fn drops(host: &mut dyn ServerHost, player: u128, entity: u32, kind: &str, drops: &mut Vec<ItemDrop>) {
    let Some(stack) = crate::orbs::held(host, player, Hand::Main) else { return };
    if tool_of(stack.item()).is_none() {
        return;
    }
    let Some(e) = host.entity(entity) else { return };
    let peaceful = e.level(&*host).and_then(|l| l.difficulty(&*host)).is_some_and(|d| d == "peaceful");
    let enemy = e.classification(&*host) == Some(MobCategory::Monster);
    if !peaceful && !enemy {
        return;
    }
    let tag = custom_data(&stack);
    let t = current_type(&tag);
    let modifier = if kind == "minecraft:slime" { 0.67 } else { 1.0 };
    let max_health = f64::from(LivingRef::new(e).max_health(&*host).unwrap_or(0.0));
    // getRandomDemonWillDrop: one soul, and one more per looting level 40% of the time.
    for i in 0..=looting(&stack) {
        if i > 0 && next_double() >= 0.4 {
            continue;
        }
        let amount = modifier * (get_d(&tag, "soulSwordDrop") * next_double() + get_d(&tag, "soulSwordStaticDrop")) * max_health / 20.0;
        let left = crate::will::absorb_soul(host, player, t, amount);
        if left >= 0.0001
            && let (Some(soul), Some(at)) = (crate::will::make_soul(&*host, t, left), e.position(&*host))
        {
            let velocity = [next_double() * 0.2 - 0.1, 0.2, next_double() * 0.2 - 0.1];
            drops.push(ItemDrop::new(soul, at, velocity, 0));
        }
    }
}

/// The weapon's own looting level, from its `minecraft:enchantments` component (Java's LootingLevelEvent also
/// counts other mods' changes, which this misses).
fn looting(stack: &ItemStack) -> i32 {
    let Some(Tag::Compound(c)) = stack.components().and_then(|p| p.as_nbt().get(&java("minecraft:enchantments")).cloned()) else {
        return 0;
    };
    match c.get(&java("levels")) {
        Some(Tag::Compound(levels)) => get_i(levels, "minecraft:looting"),
        _ => get_i(&c, "minecraft:looting"),
    }
}

/// getDestroySpeed: the stored dig speed added to a tool speed above 1, on the server (see the module doc).
pub fn break_speed(host: &mut dyn ServerHost, entity: u32, pos: Pos, original: f32, speed: &mut f32) {
    let Some(e) = host.entity(entity) else { return };
    let Some(player) = e.uuid(host) else { return };
    let Some(stack) = crate::orbs::held(host, player, Hand::Main) else { return };
    if tool_of(stack.item()).is_none_or(|t| t == Tool::Sword) {
        return;
    }
    let Some(level) = e.level(&*host) else { return };
    let Some(base) = level.block_break_speed(&*host, pos, Some(&stack)) else { return };
    let dig = get_d(&custom_data(&stack), "soulSwordDigSpeed") as f32;
    if base > 1.0 && dig > 0.0 {
        // The player's own multipliers (efficiency, haste, water, ground) carried over to the larger speed.
        *speed += original * dig / base;
    }
}

fn color(t: WillType) -> &'static str {
    match t {
        WillType::Corrosive => "green",
        WillType::Destructive => "gold",
        WillType::Vengeful => "red",
        WillType::Steadfast => "light_purple",
        WillType::Default => "dark_aqua",
    }
}

fn styled(mut text: Text, color: &str) -> Text {
    text.style.color = Some(color.into());
    text
}

/// SentientTooltipHelper.formatNumber.
pub fn number(v: f64) -> String {
    if v == v.floor() && v.is_finite() {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn signed(v: f64) -> String {
    format!("{}{}", if v >= 0.0 { "+" } else { "" }, number(v))
}

/// appendHoverText (SentientTooltipHelper.appendSentientTooltip): the level and pool from the will the local player
/// carries now.
pub fn tooltip(host: &dyn ClientHost, tool: Tool, stack: &ItemStack, lines: &mut Vec<Text>) {
    let Some(tag) = stack.get(&CustomData) else { return };
    let shift = host.modifiers().shift();
    let s = spec(tool);
    let t = current_type(&tag);
    // appendHoverText: the level from the will the local player carries now.
    let will = host.local_player().and_then(|p| crate::will::carried(host, p, t));
    let level = will.map_or(-1, bracket);
    let mut flavour = Text::translate(s.flavour, Vec::new());
    flavour.style.italic = Some(true);
    lines.push(crate::sigils::gray(flavour));
    let name = styled(Text::translate(format!("tooltip.bloodmagic.currentBaseType.{}", t.name()), Vec::new()), color(t));
    lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.sentient.attuned", vec![name])));
    if !shift {
        lines.push(styled(Text::translate("tooltip.bloodmagic.extraInfo", Vec::new()), "dark_gray"));
        return;
    }
    if level < 0 || t == WillType::Default {
        lines.push(styled(Text::translate("tooltip.bloodmagic.sentient.inactive", Vec::new()), "dark_gray"));
        return;
    }
    let l = level as usize;
    let pool = Text::literal(number(will.unwrap_or(0.0)));
    lines.push(styled(Text::translate("tooltip.bloodmagic.sentient.levelPool", vec![Text::literal((level + 1).to_string()), pool]), color(t)));
    let bonus = extra_damage(&s, t, level);
    if bonus > 0.0 {
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.sentient.bonusDamage", vec![Text::literal(signed(bonus))])));
    }
    if tool == Tool::Scythe {
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.sentient.aoe", vec![Text::literal(number(2.0))])));
    }
    match t {
        WillType::Corrosive => lines.push(styled(
            Text::translate(
                "tooltip.bloodmagic.sentient.rider.corrosive",
                vec![Text::literal(number(f64::from(POISON_TIME[l]) / 20.0)), Text::literal((POISON_LEVEL[l] + 1).to_string())],
            ),
            color(t),
        )),
        WillType::Steadfast => lines.push(styled(
            Text::translate("tooltip.bloodmagic.sentient.rider.steadfast", vec![Text::literal(number(f64::from(ABSORPTION_TIME[l]) / 20.0))]),
            color(t),
        )),
        WillType::Vengeful => lines.push(styled(
            Text::translate("tooltip.bloodmagic.sentient.rider.vengeful", vec![Text::literal(signed(MOVEMENT_SPEED[l]))]),
            color(t),
        )),
        _ => {}
    }
    if s.digs {
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.sentient.rider.digspeed", vec![Text::literal(signed(DIG_SPEED[l]))])));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets() {
        assert_eq!(bracket(0.0), -1);
        assert_eq!(bracket(15.9), -1);
        assert_eq!(bracket(16.0), 0);
        assert_eq!(bracket(399.0), 2);
        assert_eq!(bracket(5000.0), 6);
    }

    #[test]
    fn sword_powers() {
        let mut tag = Compound::new();
        powers(Tool::Sword, WillType::Destructive, 250.0, &mut tag);
        assert_eq!(get_s(&tag, "demonWillType"), "DESTRUCTIVE");
        assert_eq!(get_d(&tag, "soulSwordDamage"), 8.0);
        assert_eq!(get_d(&tag, "soulSwordAttackSpeed"), -2.8);
        assert_eq!(get_d(&tag, "soulSwordActiveDrain"), 0.2);
        assert!(get_b(&tag, "activated"));
        assert_eq!(current_type(&tag), WillType::Destructive);
        // No will: raw, base damage, the inactive speed.
        let mut tag = Compound::new();
        powers(Tool::Sword, WillType::Vengeful, 0.0, &mut tag);
        assert_eq!(current_type(&tag), WillType::Default);
        assert_eq!(get_d(&tag, "soulSwordDamage"), 5.0);
        assert_eq!(get_d(&tag, "soulSwordAttackSpeed"), -2.4);
        assert_eq!(get_d(&tag, "soulSwordStaticDrop"), 1.0);
    }

    #[test]
    fn tool_powers() {
        let mut tag = Compound::new();
        powers(Tool::Axe, WillType::Vengeful, 1000.0, &mut tag);
        assert_eq!(get_d(&tag, "soulSwordDamage"), 10.0);
        assert_eq!(get_d(&tag, "soulSwordAttackSpeed"), -2.5);
        assert_eq!(get_d(&tag, "soulSwordSpeed"), 0.25);
        assert_eq!(get_d(&tag, "soulSwordDigSpeed"), 4.0);
        let mut tag = Compound::new();
        powers(Tool::Pickaxe, WillType::Default, 100.0, &mut tag);
        assert_eq!(get_d(&tag, "soulSwordAttackSpeed"), -2.9);
        assert_eq!(get_d(&tag, "soulSwordDamage"), 5.0);
        assert!(!tag.contains_key(&java("activated")));
    }

    #[test]
    fn numbers() {
        assert_eq!(number(2.0), "2");
        assert_eq!(number(1.25), "1.25");
        assert_eq!(number(0.5), "0.5");
        assert_eq!(signed(0.05), "+0.05");
    }
}
