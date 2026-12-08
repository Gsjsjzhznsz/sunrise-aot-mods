//! Living Armour (milestone 3), its core: ItemLivingArmor, LivingStats, LivingUpgrade, LivingUtil and the upgrade
//! definitions (LivingArmorRegistrar, from the Java mod's `living_armor/*.json`, generated into `living_data.rs`).
//!
//! The four pieces are iron armour with diamond durability. Worn as a full set, the chestplate keeps the stats
//! (`livingStats`: each upgrade's experience, `maxPoints`, `evolved`): what the player does trains upgrades, a
//! level is gained when its experience is reached and the points it costs fit under the maximum (100), and the
//! chestplate gives the attribute upgrades whatever else is worn (as Java's getAttributeModifiers).
//!
//! Ported upgrades: fire resistance (burning trains it; Fire Resistance, then a cooldown), poison resistance
//! (being poisoned; cures it, then a cooldown), repair (durability regained; mends a worn piece now and then),
//! sprint attack and melee damage (damage dealt trains them), crippled arm (no off-hand use), quenched (no
//! drinking), experienced (experience gained; more of it), battle hungry (exhaustion every second), self sacrifice (the
//! dagger's and the Feathered Knife's health given; more LP), health (healing trains it; +hp), speed (walking; +speed, Speed while sprinting), knockback
//! resistance (eating; +resistance and hp), physical, arrow and fall protection (the damage taken; less of that
//! damage), digging (breaking blocks; faster digging, Haste after a break), jump (jumping trains it);
//! the downgrades' attributes (melee decrease, swim and speed decrease), slow heal and dig slowdown; and diamond
//! protection and melee damage, whose attributes need only their level.
//!
//! Differences: experience from a heal, a jump or a hit is counted on the player's next tick (those hooks can't
//! edit the chestplate), and their effect uses the stats as of that tick; the chestplate's last point of
//! durability isn't checked for the full set; jump's bonuses (more jump, less fall distance) aren't applied (no
//! jump velocity or fall distance to set from the hooks); Java's sprint attack bonus is never added (its getAdditionalDamage
//! skips upgrades without an armour provider), so it isn't here either. Experienced counts any experience gained
//! between two ticks (no orb pickup hook), and its bonus is given as more points then.
//! Gilded (gold given to piglins; piglins stay neutral), storm trooper (shots go astray) and the upgrade tome (its
//! upgrades onto the armour, as far as the points allow) are ported too.
//! The rituals that evolve the armour, take its upgrades off into tomes and train its downgrades are in `ritual.rs`.
//! Not ported: elytra's glide and the trainer (so nothing blocks training). Grave digger, critical
//! strike and arrow shot are defined but never registered in Java (no effect, no stats kept), so they aren't here.

use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// One LivingUpgrade definition.
pub struct Def {
    pub id: &'static str,
    pub negative: bool,
    /// (experience needed, point cost) per level, from level 1.
    pub levels: &'static [(i32, i32)],
    pub bonuses: &'static [(&'static str, &'static [f64])],
}

impl Def {
    /// getLevel: the highest level whose experience is reached.
    pub fn level(&self, exp: i32) -> i32 {
        let mut level = 0;
        let mut best = i32::MIN;
        for (i, &(xp, _)) in self.levels.iter().enumerate() {
            if xp <= exp && xp >= best {
                best = xp;
                level = i as i32 + 1;
            }
        }
        level
    }

    /// getNextRequirement: the next level's experience, 0 at the top.
    pub fn next_requirement(&self, exp: i32) -> i32 {
        self.levels.iter().map(|&(xp, _)| xp).filter(|&xp| xp > exp).min().unwrap_or(0)
    }

    /// getLevelCost.
    pub fn cost(&self, level: i32) -> i32 {
        usize::try_from(level - 1).ok().and_then(|i| self.levels.get(i)).map_or(0, |l| l.1)
    }

    /// getBonusValue: 0 at level 0 or without the bonus.
    pub fn bonus(&self, key: &str, level: i32) -> f64 {
        let Some((_, values)) = self.bonuses.iter().find(|(k, _)| *k == key) else { return 0.0 };
        usize::try_from(level - 1).ok().and_then(|i| values.get(i)).copied().unwrap_or(0.0)
    }

    /// getLevelExp: the experience a level starts at (0 for none).
    pub fn level_exp(&self, level: i32) -> i32 {
        usize::try_from(level - 1).ok().and_then(|i| self.levels.get(i)).map_or(0, |l| l.0)
    }

    /// getTranslationKey: `living_upgrade.<namespace>.<path>`.
    pub fn translation_key(&self) -> String {
        format!("living_upgrade.{}", self.id.replace(':', "."))
    }
}

pub fn def(id: &str) -> Option<&'static Def> {
    crate::living_data::UPGRADES.iter().find(|d| d.id == id)
}

pub const PIECES: [&str; 4] = ["bloodmagic:livinghelmet", "bloodmagic:livingplate", "bloodmagic:livingleggings", "bloodmagic:livingboots"];
static PLATE_KEY: std::sync::OnceLock<ItemKey> = std::sync::OnceLock::new();

/// The four pieces' keys (the chestplate's kept for the attribute hook, which has no host).
pub fn register(r: &mut dyn Registrar) -> Vec<ItemKey> {
    let keys: Vec<ItemKey> = PIECES.iter().map(|id| r.item_key(id)).collect();
    let _ = PLATE_KEY.set(keys[1]);
    keys
}
const DEFAULT_POINTS: i32 = 100;
/// ConfigManager's `evolved_upgrade_points`.
pub const EVOLVED_POINTS: i32 = 300;
/// BloodMagicItems.LIVING_TOME and UPGRADE_SCRAPS.
pub const TOME: &str = "bloodmagic:upgradetome";
pub const SCRAPS: &str = "bloodmagic:upgradescraps";
/// ItemLivingTomeScrap's points (Constants.NBT.POINTS), in its custom data.
pub const SCRAP_POINTS: &str = "storedPoints";

/// LivingStats.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub upgrades: Vec<(&'static str, f64)>,
    pub max_points: i32,
    pub evolved: bool,
}

impl Default for Stats {
    fn default() -> Self {
        Self { upgrades: Vec::new(), max_points: DEFAULT_POINTS, evolved: false }
    }
}

impl Stats {
    /// deserialize (unknown upgrades are dropped, as Java's DUMMY).
    pub fn read(tag: &Compound) -> Stats {
        let mut stats = Stats { upgrades: Vec::new(), max_points: get_i(tag, "maxPoints"), evolved: get_b(tag, "evolved") };
        if let Some(Tag::List(list)) = tag.get(&java("upgrades")) {
            for entry in list {
                let Tag::Compound(c) = entry else { continue };
                if let Some(d) = def(&get_s(c, "key")) {
                    stats.upgrades.push((d.id, get_d(c, "exp")));
                }
            }
        }
        stats
    }

    /// serialize.
    pub fn write(&self) -> Compound {
        let mut tag = Compound::new();
        let list = self
            .upgrades
            .iter()
            .map(|(k, v)| {
                let mut c = Compound::new();
                set_s(&mut c, "key", k);
                set_d(&mut c, "exp", *v);
                Tag::Compound(c)
            })
            .collect();
        tag.insert(java("upgrades"), Tag::List(list));
        set_i(&mut tag, "maxPoints", self.max_points);
        set_b(&mut tag, "evolved", self.evolved);
        tag
    }

    pub fn exp(&self, id: &str) -> Option<f64> {
        self.upgrades.iter().find(|(k, _)| *k == id).map(|(_, v)| *v)
    }

    /// getLevel.
    pub fn level(&self, id: &str) -> i32 {
        def(id).map_or(0, |d| d.level(self.exp(id).unwrap_or(0.0) as i32))
    }

    /// getBonusValue at the stats' level.
    pub fn bonus(&self, id: &str, key: &str) -> f64 {
        def(id).map_or(0.0, |d| d.bonus(key, self.level(id)))
    }

    /// getUsedPoints.
    pub fn used_points(&self) -> i32 {
        self.upgrades.iter().filter_map(|(k, v)| def(k).map(|d| d.cost(d.level(*v as i32)))).sum()
    }

    /// setEvolved: the evolved maximum of points.
    pub fn set_evolved(&mut self) {
        self.evolved = true;
        self.max_points = EVOLVED_POINTS;
    }

    /// resetExperience: an upgrade the stats hold back to 0 experience.
    pub fn reset_experience(&mut self, id: &str) {
        if let Some((_, v)) = self.upgrades.iter_mut().find(|(k, _)| *k == id) {
            *v = 0.0;
        }
    }

    /// ItemLivingTome.getTotalUpgradePoints: a downgrade's experience, an upgrade's level cost.
    pub fn tome_points(&self) -> i32 {
        self.upgrades
            .iter()
            .filter_map(|(k, v)| def(k).map(|d| if d.negative { *v as i32 } else { d.cost(d.level(*v as i32)) }))
            .sum()
    }

    /// LivingUtil.applyNewExperience (no trainer): the level reached when one was gained, Some(0) when only the
    /// experience changed, None when nothing did.
    pub fn apply_experience(&mut self, id: &str, experience: f64) -> Option<i32> {
        let d = def(id)?;
        let current = self.exp(id).unwrap_or(0.0);
        let required = f64::from(d.next_requirement(current as i32)) - current;
        if required <= experience {
            let points = self.used_points();
            if points >= self.max_points {
                return None;
            }
            let now_cost = d.cost(d.level(current as i32));
            let next_cost = d.cost(d.level((current + experience) as i32));
            if next_cost == -1 {
                return None;
            }
            let diff = next_cost - now_cost;
            if (diff < 0 && !d.negative) || points + diff > self.max_points {
                return None;
            }
        }
        let new_level = d.level((current + experience) as i32);
        let levelled = d.level(current as i32) != new_level;
        // addExperience: nothing more once the top is reached.
        if experience > 0.0 && d.next_requirement(current as i32) == 0 {
            return levelled.then_some(new_level);
        }
        match self.upgrades.iter_mut().find(|(k, _)| *k == d.id) {
            Some((_, v)) => *v = current + experience,
            None => self.upgrades.push((d.id, current + experience)),
        }
        Some(if levelled { new_level } else { 0 })
    }
}

impl Stats {
    /// LivingUtil.applyExperienceToUpgradeCap (no trainer, no events): as much of `experience` as fits under the
    /// points cap (a level that would go over is given up, keeping the experience just short of it), nothing if it
    /// can't reach level 1. The experience used, and the level reached if one was gained.
    pub fn apply_capped(&mut self, id: &str, experience: f64) -> (f64, Option<i32>) {
        let Some(d) = def(id) else { return (0.0, None) };
        let mut experience = experience;
        if experience <= 0.0 {
            return (0.0, None);
        }
        let current = self.exp(id).unwrap_or(0.0);
        let current_level = d.level(current as i32);
        let required = f64::from(d.next_requirement(current as i32)) - current;
        let mut potential = d.level((current + experience) as i32);
        if required <= experience {
            let points = self.used_points();
            if points >= self.max_points {
                return (0.0, None);
            }
            let current_cost = d.cost(current_level);
            while potential > current_level {
                let next_cost = d.cost(potential);
                let diff = next_cost - current_cost;
                if diff < 0 && !d.negative {
                    return (0.0, None);
                }
                if points + diff > self.max_points {
                    experience = f64::from(d.level_exp(potential)) - current - 1.0;
                    potential -= 1;
                    if experience <= 0.0 {
                        return (0.0, None);
                    }
                } else {
                    break;
                }
            }
            if experience < 0.0 {
                return (0.0, None);
            }
        }
        if potential == 0 {
            return (0.0, None);
        }
        let new_level = d.level((current + experience) as i32);
        match self.upgrades.iter_mut().find(|(k, _)| *k == d.id) {
            Some((_, v)) => *v = current + experience,
            None => self.upgrades.push((d.id, current + experience)),
        }
        (experience, (new_level != current_level).then_some(new_level))
    }
}

/// ItemLivingTome.use on the server: the tome's upgrades onto the worn Living Armour (one level each, or all it
/// holds when sneaking), as far as the points allow; what was used comes off the tome, and an emptied tome (no level
/// left in it) is used up, but not in creative.
pub fn tome_use(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let tome = crate::orbs::held(host, player, hand)?;
    let (chest_tag, _) = full_set(&*host, p)?;
    let mut armour = get_c(&chest_tag, "livingStats").map(|t| Stats::read(&t)).unwrap_or_default();
    let tome_tag = custom_data(&tome);
    let mut stats = get_c(&tome_tag, "livingStats").map(|t| Stats::read(&t))?;
    let one_level = !p.entity().is_shift_key_down(&*host).unwrap_or(false);
    let mut used_any = false;
    let mut levelled = Vec::new();
    for (id, exp) in stats.upgrades.clone() {
        let mut amount = exp;
        if one_level {
            let have = armour.exp(id).unwrap_or(0.0);
            let to_next = def(id).map_or(0.0, |d| f64::from(d.next_requirement(have as i32)) - have);
            amount = amount.min(to_next);
        }
        let (used, level) = armour.apply_capped(id, amount);
        if used > 0.0 {
            used_any = true;
            if let Some((_, v)) = stats.upgrades.iter_mut().find(|(k, _)| *k == id) {
                *v -= used;
            }
        }
        if let Some(level) = level {
            levelled.push((id, level));
        }
    }
    if !used_any {
        return None;
    }
    write_chest(host, player, &armour);
    for (id, level) in levelled {
        if let Some(d) = def(id) {
            let line = Text::translate(
                "chat.bloodmagic.living_upgrade_level_increase",
                vec![Text::translate(d.translation_key(), Vec::new()), Text::literal(level.to_string())],
            );
            let _ = p.action_bar(host, line);
        }
    }
    let empty = stats.upgrades.iter().all(|(id, exp)| def(id).is_none_or(|d| d.level(*exp as i32) <= 0));
    let tome_stats = stats.write();
    crate::orbs::edit_held_tag(host, player, hand, |t| {
        t.insert(java("livingStats"), Tag::Compound(tome_stats));
    });
    if empty && !p.has_infinite_materials(&*host).unwrap_or(false) {
        let place = ItemPlace::PlayerHand { player, hand };
        let resource = ItemResource::of(&tome);
        let _ = host.transaction(|host, tx| if place.extract(host, tx, &resource, 1) == Ok(1) { Ok(()) } else { Err(()) });
    }
    Some(InteractionResult::Success)
}

/// LivingStats.toPlayer: the stats into the worn chestplate's `livingStats`.
pub fn write_chest(host: &mut dyn ServerHost, player: u128, stats: &Stats) {
    let tag = stats.write();
    crate::orbs::edit_place_tag(host, &ItemPlace::PlayerSlot { player, slot: CHEST_SLOT }, |t| {
        t.insert(java("livingStats"), Tag::Compound(tag));
    });
}

/// LivingStats.fromPlayer: the full-set player's stats, None without a full set; the inner None when the chestplate
/// has none yet (`createNew` makes those the defaults).
pub fn chest_stats(host: &dyn Host, p: PlayerRef) -> Option<Option<Stats>> {
    let (tag, _) = full_set(host, p)?;
    Some(get_c(&tag, "livingStats").map(|t| Stats::read(&t)))
}

// ---- The player.

/// The chestplate's slot by inventory_tick's numbers (armour 100..=103, feet to head).
pub const CHEST_SLOT: i32 = 102;

/// What a full-set player's hooks read between ticks.
#[derive(Clone)]
struct Snapshot {
    entity: u32,
    stats: Stats,
    /// GenericHandler's food and position maps.
    food: i32,
    pos: Option<[f64; 2]>,
    /// The player's total experience last tick (the experienced upgrade).
    xp: i32,
    sprinting: bool,
}

/// Battle hungry's delay set by a hit the player dealt, for their next tick.
static BATTLE_DELAY: Mutex<Vec<u32>> = Mutex::new(Vec::new());

static PLAYERS: Mutex<Option<HashMap<u128, Snapshot>>> = Mutex::new(None);
/// Experience waiting for the player's tick: (entity id, upgrade, amount).
static QUEUE: Mutex<Vec<(u32, &'static str, f64)>> = Mutex::new(Vec::new());

fn with_players<T>(f: impl FnOnce(&mut HashMap<u128, Snapshot>) -> T) -> T {
    let mut guard = PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

pub fn forget_world() {
    *PLAYERS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The stats of the full-set player whose entity is `entity`, as of their last tick.
fn stats_of_entity(entity: u32) -> Option<Stats> {
    with_players(|m| m.values().find(|s| s.entity == entity).map(|s| s.stats.clone()))
}

fn queue(entity: u32, id: &'static str, amount: f64) {
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 4096 {
        q.push((entity, id, amount));
    }
}

/// LivingUtil.hasFullSet (but the chestplate's last durability point): the four pieces worn.
pub fn full_set(host: &dyn Host, p: PlayerRef) -> Option<(Compound, u32)> {
    p.with_inventory(host, |view| {
        let mut chest = None;
        for slot in 36..40u32 {
            let s = view.get(slot)?;
            let id = id_of(host, s.item());
            if !PIECES.contains(&id.as_str()) {
                return None;
            }
            if slot == 38 {
                chest = Some((s.get(&CustomData).unwrap_or_default(), s.damage()));
            }
        }
        chest
    })
    .flatten()
}

/// The player's tick: the queued experience, eating (knockback resistance), walking (speed) and sprinting (Speed).
pub fn player_tick(host: &mut dyn ServerHost, player: u128) {
    let Some(p) = host.player(player) else { return };
    let e = p.entity();
    let Some((chest_tag, chest_damage)) = full_set(&*host, p) else {
        with_players(|m| m.remove(&player));
        return;
    };
    let entity = e.id();
    let mut stats = get_c(&chest_tag, "livingStats").map(|t| Stats::read(&t)).unwrap_or_default();
    let had = chest_tag.contains_key(&java("livingStats"));
    let before = stats.clone();
    let previous = with_players(|m| m.get(&player).cloned());
    let mut gained = Vec::new();
    let waiting: Vec<(&'static str, f64)> = {
        let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine = Vec::new();
        q.retain(|&(id, up, amount)| {
            if id == entity {
                mine.push((up, amount));
                false
            } else {
                true
            }
        });
        mine
    };
    for (up, amount) in waiting {
        gained.push((up, stats.apply_experience(up, amount)));
    }
    // Eating: the food gained trains knockback resistance.
    let food = p.food(&*host).map_or(19, |f| f.level);
    let last_food = previous.as_ref().map_or(19, |s| s.food);
    if last_food < food {
        gained.push(("bloodmagic:knockback_resist", stats.apply_experience("bloodmagic:knockback_resist", f64::from(food - last_food))));
    }
    // PlayerXpEvent.PickupXp: the experience gained since the last tick, raised by `exp`, trains experienced.
    let mut xp = p.experience(&*host).map_or(0, |x| x.total);
    if let Some(last) = previous.as_ref().map(|s| s.xp)
        && xp > last
    {
        let gained_xp = f64::from(xp - last);
        let raised = gained_xp * (1.0 + stats.bonus("bloodmagic:experienced", "exp"));
        let extra = raised.floor() as i32 + i32::from(next_double() < raised % 1.0) - (xp - last);
        if extra > 0 && p.give_experience_points(host, extra) {
            xp += extra;
        }
        gained.push(("bloodmagic:experienced", stats.apply_experience("bloodmagic:experienced", gained_xp + f64::from(extra.max(0)))));
    }
    let at = e.position(&*host).unwrap_or([0.0; 3]);
    let sprinting = e.is_sprinting(&*host).unwrap_or(false);
    if sprinting {
        let time = stats.bonus("bloodmagic:speed", "speed_time") as i32;
        if time > 0
            && let Some(speed) = crate::keys().map(|k| k.speed)
        {
            let level = stats.bonus("bloodmagic:speed", "speed_level") as i32;
            let _ = LivingRef::new(e).add_effect(host, &ActiveEffect::new(speed, time, level, true, false, false));
        }
    }
    // Fire resistance, poison resistance and battle hungry, with their cooldowns in the chestplate's tag.
    let mut cooldowns: Vec<(&str, i32)> = Vec::new();
    let living = LivingRef::new(e);
    let fire_level = stats.level("bloodmagic:fire_resist");
    let mut fire_cooldown = get_i(&chest_tag, "fire_cooldown");
    if fire_level > 0 && fire_cooldown > 0 {
        fire_cooldown -= 1;
        cooldowns.push(("fire_cooldown", fire_cooldown));
    }
    if e.fire_ticks(&*host).unwrap_or(0) > 0 {
        gained.push(("bloodmagic:fire_resist", stats.apply_experience("bloodmagic:fire_resist", 1.0)));
        if fire_level > 0
            && fire_cooldown <= 0
            && let Some(resist) = crate::keys().map(|k| k.fire_resistance)
        {
            let duration = stats.bonus("bloodmagic:fire_resist", "resist_duration") as i32;
            let _ = living.add_effect(host, &ActiveEffect::new(resist, duration, 0, true, false, false));
            cooldowns.push(("fire_cooldown", stats.bonus("bloodmagic:fire_resist", "cooldown_time") as i32));
        }
    }
    let poison = crate::keys().map(|k| k.poison).and_then(|k| living.effect(&*host, k).map(|a| (k, a)));
    if poison.is_some() {
        gained.push(("bloodmagic:poison_resist", stats.apply_experience("bloodmagic:poison_resist", 1.0)));
    }
    let poison_level = stats.level("bloodmagic:poison_resist");
    if poison_level > 0 {
        let mut cooldown = get_i(&chest_tag, "poison_cooldown");
        let start = cooldown;
        if cooldown > 0 {
            cooldown -= 1;
        }
        if let Some((key, active)) = poison
            && cooldown <= 0
            && stats.bonus("bloodmagic:poison_resist", "max_cure") as i32 >= active.amplifier
        {
            cooldown = stats.bonus("bloodmagic:poison_resist", "cooldown") as i32;
            let _ = living.remove_effect(host, key);
        }
        if cooldown != start {
            cooldowns.push(("poison_cooldown", cooldown));
        }
    }
    let struck = {
        let mut d = BATTLE_DELAY.lock().unwrap_or_else(|e| e.into_inner());
        let hit = d.contains(&entity);
        d.retain(|&id| id != entity);
        hit
    };
    if stats.level("bloodmagic:battle_hungry") > 0 {
        // onLivingDamage: a hit dealt puts the hunger off by `delay`.
        let mut cooldown = if struck { stats.bonus("bloodmagic:battle_hungry", "delay") as i32 } else { get_i(&chest_tag, "battle_cooldown") };
        if cooldown > 0 {
            cooldown -= 1;
        }
        if cooldown <= 0 {
            cooldown = 20;
            let _ = p.add_exhaustion(host, stats.bonus("bloodmagic:battle_hungry", "exhaustion") as f32);
        }
        cooldowns.push(("battle_cooldown", cooldown));
    }
    // Repair: the chestplate's durability regained trains it (`past_damage`); then, every `interval` ticks, a
    // random armour slot's piece is mended by up to `max`.
    let past = get_i(&chest_tag, "past_damage");
    let current = i32::try_from(chest_damage).unwrap_or(i32::MAX);
    if past > current {
        gained.push(("bloodmagic:repair", stats.apply_experience("bloodmagic:repair", f64::from(past - current))));
    }
    if current != past {
        cooldowns.push(("past_damage", current));
    }
    if stats.level("bloodmagic:repair") > 0 {
        let mut cooldown = get_i(&chest_tag, "repair_cooldown");
        if cooldown > 0 {
            cooldown -= 1;
        }
        if cooldown <= 0 {
            cooldown = stats.bonus("bloodmagic:repair", "interval") as i32;
            let slot = 100 + (next_double() * 4.0) as i32;
            let place = ItemPlace::PlayerSlot { player, slot };
            let most = stats.bonus("bloodmagic:repair", "max") as u32;
            if let Some(damage) = place.with_stack(host, |s| s.damage())
                && damage > 0
                && most > 0
            {
                let _ = host.transaction(|host, tx| {
                    place.edit(host, tx, |editor| editor.set_damage(damage - most.min(damage))).map_err(|_| ())
                });
            }
        }
        cooldowns.push(("repair_cooldown", cooldown));
    }
    if let Some([x, z]) = previous.as_ref().and_then(|s| s.pos) {
        let distance = ((at[0] - x).powi(2) + (at[2] - z).powi(2)).sqrt();
        if e.on_ground(&*host).unwrap_or(false) && distance > 0.0 && distance < 50.0 {
            gained.push(("bloodmagic:speed", stats.apply_experience("bloodmagic:speed", distance)));
        }
    }
    for (up, result) in &gained {
        if let (Some(level), Some(d)) = (result.filter(|&l| l > 0), def(up)) {
            let line = Text::translate(
                "chat.bloodmagic.living_upgrade_level_increase",
                vec![Text::translate(d.translation_key(), Vec::new()), Text::literal(level.to_string())],
            );
            let _ = p.action_bar(host, line);
        }
    }
    let write_stats = stats != before || (!had && gained.iter().any(|(_, r)| r.is_some()));
    if write_stats || !cooldowns.is_empty() {
        let tag = write_stats.then(|| stats.write());
        crate::orbs::edit_place_tag(host, &ItemPlace::PlayerSlot { player, slot: CHEST_SLOT }, |t| {
            if let Some(tag) = tag {
                t.insert(java("livingStats"), Tag::Compound(tag));
            }
            for (key, value) in cooldowns {
                set_i(t, key, value);
            }
        });
    }
    with_players(|m| m.insert(player, Snapshot { entity, stats, food, pos: Some([at[0], at[2]]), xp, sprinting }));
}

/// GenericHandler.onEntityInteract: a gold ingot offered to a piglin trains gilded.
pub fn piglin_gift(entity: u32) {
    if stats_of_entity(entity).is_some() {
        queue(entity, "bloodmagic:gilded", 1.0);
    }
}

/// ItemLivingArmor.makesPiglinsNeutral: a full set with gilded.
pub fn gilded(entity: u32) -> bool {
    stats_of_entity(entity).is_some_and(|s| s.level("bloodmagic:gilded") > 0)
}

/// GenericHandler.onEntityJoin: storm trooper's inaccuracy (`inaccuracy` times the speed, either way on each axis)
/// on a projectile the full-set player shoots or throws.
pub fn storm_trooper(host: &mut dyn ServerHost, projectile: EntityRef, owner: u32) {
    let Some(stats) = stats_of_entity(owner) else { return };
    let jiggle = stats.bonus("bloodmagic:storm_trooper", "inaccuracy");
    if jiggle <= 0.0 {
        return;
    }
    let Some(v) = projectile.delta_movement(&*host) else { return };
    let m = jiggle * (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let r = |c: f64| c + 2.0 * (next_double() - 0.5) * m;
    let _ = crate::util::set_synced_delta_movement(host, projectile, [r(v[0]), r(v[1]), r(v[2])]);
}

/// The damage types of DamageTypeTags.IS_PROJECTILE.
const PROJECTILES: [&str; 9] = [
    "minecraft:arrow", "minecraft:trident", "minecraft:mob_projectile", "minecraft:fireball", "minecraft:unattributed_fireball",
    "minecraft:wither_skull", "minecraft:thrown", "minecraft:fireworks", "minecraft:wind_charge",
];

/// LivingHurtEvent for a full-set player: the protections' share taken off, and the damage left trains them.
pub fn hurt(entity: u32, damage_type: &str, damage: f32) -> Option<f32> {
    let stats = stats_of_entity(entity)?;
    let projectile = PROJECTILES.contains(&damage_type);
    let melee = !projectile && matches!(damage_type, "minecraft:mob_attack" | "minecraft:mob_attack_no_aggro" | "minecraft:player_attack");
    let fall = damage_type == "minecraft:fall";
    let mut amount = f64::from(damage);
    // getDamageReceivedForArmour: each armour provider's protection.
    for (up, applies) in [("bloodmagic:arrow_protect", projectile), ("bloodmagic:fall_protect", fall), ("bloodmagic:physical_protect", melee)] {
        if applies {
            amount *= 1.0 - stats.bonus(up, "protection");
        }
    }
    let factor = 1.6;
    if projectile {
        queue(entity, "bloodmagic:arrow_protect", amount / factor);
    } else if melee {
        queue(entity, "bloodmagic:physical_protect", amount / factor);
    }
    if fall {
        queue(entity, "bloodmagic:fall_protect", amount / factor);
    }
    Some(amount as f32)
}

/// LivingDamageEvent for damage a full-set player dealt: sprint attack (while sprinting) and melee damage (not a
/// projectile) train by the damage, and battle hungry's hunger is put off.
pub fn dealt(causing: u32, damage_type: &str, damage: f32) {
    let Some(sprinting) = with_players(|m| m.values().find(|s| s.entity == causing).map(|s| s.sprinting)) else { return };
    if sprinting {
        queue(causing, "bloodmagic:sprint_attack", f64::from(damage));
    }
    if !PROJECTILES.contains(&damage_type) {
        queue(causing, "bloodmagic:melee_damage", f64::from(damage));
    }
    BATTLE_DELAY.lock().unwrap_or_else(|e| e.into_inner()).push(causing);
}

/// The drinks (UseAnim.DRINK), for quenched.
const DRINKS: [&str; 4] = ["minecraft:potion", "minecraft:honey_bottle", "minecraft:milk_bucket", "minecraft:ominous_bottle"];

/// PlayerInteractEvent for a full-set player: crippled arm refuses the off hand, quenched any drink but a splash
/// potion.
pub fn refuses(entity: u32, hand: Hand, item: &str) -> bool {
    let Some(stats) = stats_of_entity(entity) else { return false };
    (hand == Hand::Off && stats.level("bloodmagic:crippled_arm") > 0) || (DRINKS.contains(&item) && stats.level("bloodmagic:quenched") > 0)
}

/// LivingHealEvent for a full-set player: slow heal's share, and the heal trains health.
pub fn heal(entity: u32, amount: f32) -> Option<f32> {
    let stats = stats_of_entity(entity)?;
    let healed = amount * (1.0 + stats.bonus("bloodmagic:slow_heal", "heal_modifier") as f32);
    queue(entity, "bloodmagic:health", f64::from(healed));
    Some(healed)
}

/// LivingJumpEvent for a full-set player: the jump trains jump.
pub fn jumped(entity: u32) {
    if stats_of_entity(entity).is_some() {
        queue(entity, "bloodmagic:jump", 1.0);
    }
}

/// BlockEvent.BreakEvent for a full-set player: digging trains, and Haste after the break.
pub fn broke(host: &mut dyn ServerHost, player: u128) {
    let Some(p) = host.player(player) else { return };
    let entity = p.entity().id();
    let Some(stats) = stats_of_entity(entity) else { return };
    queue(entity, "bloodmagic:digging", 1.0);
    let time = stats.bonus("bloodmagic:digging", "speed_time") as i32;
    if time > 0
        && let Some(haste) = crate::keys().map(|k| k.haste)
    {
        let level = stats.bonus("bloodmagic:digging", "speed_level") as i32;
        let _ = LivingRef::new(p.entity()).add_effect(host, &ActiveEffect::new(haste, time, level, true, false, false));
    }
}

/// GenericHandler.onSelfSacrifice and the Feathered Knife's share: self sacrifice's bonus on the LP (`1 +
/// self_mod`), and the health given trains it. None without a full set.
pub fn self_sacrifice(entity: u32, health: f64) -> Option<f64> {
    let stats = stats_of_entity(entity)?;
    queue(entity, "bloodmagic:self_sacrifice", health);
    Some(1.0 + stats.bonus("bloodmagic:self_sacrifice", "self_mod"))
}

/// PlayerEvent.BreakSpeed: digging and dig slowdown.
pub fn break_speed(entity: u32, speed: &mut f32) {
    let Some(stats) = stats_of_entity(entity) else { return };
    let modifier = (1.0 + stats.bonus("bloodmagic:digging", "speed_modifier")) * (1.0 + stats.bonus("bloodmagic:dig_slowdown", "speed_modifier"));
    *speed *= modifier as f32;
}

// ---- The chestplate's attributes and the tooltip.

/// ItemLivingArmor.getAttributeModifiers(CHEST): each attribute provider at its level.
pub fn attribute_modifiers(stack: &ItemStackView<'_>, modifiers: &mut ItemAttributeModifiers) {
    if PLATE_KEY.get() != Some(&stack.item()) {
        return;
    }
    let Some(tag) = stack.get(&CustomData).and_then(|t| get_c(&t, "livingStats")) else { return };
    let stats = Stats::read(&tag);
    use AttributeOperation::{AddMultipliedBase as Base, AddValue as Add};
    let rows: [(&str, &str, &str, AttributeOperation, bool); 10] = [
        ("bloodmagic:health", "hp", "minecraft:max_health", Add, true),
        ("bloodmagic:speed", "speed_modifier", "minecraft:movement_speed", Base, false),
        ("bloodmagic:knockback_resist", "kb", "minecraft:knockback_resistance", Add, false),
        ("bloodmagic:knockback_resist", "hp", "minecraft:max_health", Add, true),
        ("bloodmagic:diamond_protect", "armor", "minecraft:armor", Add, true),
        ("bloodmagic:diamond_protect", "toughness", "minecraft:armor_toughness", Add, true),
        ("bloodmagic:melee_damage", "damage", "minecraft:attack_damage", Add, false),
        ("bloodmagic:melee_decrease", "damage", "minecraft:attack_damage", Base, false),
        ("bloodmagic:swim_decrease", "speed_modifier", "neoforge:swim_speed", Base, false),
        ("bloodmagic:speed_decrease", "speed_modifier", "minecraft:movement_speed", Base, false),
    ];
    for (up, bonus, attribute, op, int) in rows {
        if stats.exp(up).is_none() {
            continue;
        }
        let mut amount = stats.bonus(up, bonus);
        if int {
            amount = amount.trunc();
        }
        let name = format!("bloodmagic:living/{}/{bonus}", up.trim_start_matches("bloodmagic:"));
        let (Ok(attr), Ok(id)) = (Identifier::parse(attribute), Identifier::parse(&name)) else { continue };
        modifiers.replace(attr, AttributeModifier::new(id, amount, op), EquipmentSlotGroup::Chest);
    }
}

/// ILivingContainer.appendLivingTooltip (trainable, the zero levels hidden).
pub fn tooltip(stack: &ItemStack, shift: bool, lines: &mut Vec<Text>) {
    let Some(tag) = stack.get(&CustomData).and_then(|t| get_c(&t, "livingStats")) else { return };
    let stats = Stats::read(&tag);
    let mut points = Text::translate(
        "tooltip.bloodmagic.livingarmour.upgrade.points",
        vec![Text::literal(stats.used_points().to_string()), Text::literal(stats.max_points.to_string())],
    );
    points.style.color = Some("gold".into());
    lines.push(points);
    for (id, exp) in &stats.upgrades {
        let Some(d) = def(id) else { continue };
        let level = d.level(*exp as i32);
        if level <= 0 {
            continue;
        }
        let name = Text::translate(d.translation_key(), Vec::new());
        let next = d.next_requirement(*exp as i32);
        let line = if !shift || next == 0 {
            Text::translate("%s %s", vec![name, Text::translate(format!("enchantment.level.{level}"), Vec::new())])
        } else {
            Text::translate("%s %s", vec![name, Text::literal(format!(": {}/{next}", *exp as i32))])
        };
        lines.push(crate::sigils::gray(line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_levels_and_points() {
        let d = def("bloodmagic:health").unwrap();
        assert_eq!(d.level(0), 0);
        assert_eq!(d.level(80), 1);
        assert_eq!(d.level(199), 1);
        assert_eq!(d.next_requirement(80), 200);
        assert_eq!(d.cost(1), 5);
        assert_eq!(d.bonus("hp", 1), 4.0);
        let mut s = Stats::default();
        assert_eq!(s.apply_experience("bloodmagic:health", 50.0), Some(0));
        assert_eq!(s.apply_experience("bloodmagic:health", 40.0), Some(1));
        assert_eq!(s.used_points(), 5);
        let back = Stats::read(&s.write());
        assert_eq!(back, s);
    }

    #[test]
    fn a_tome_fills_up_to_the_cap() {
        // Health level 1 costs 5 points: with 4 left it stops just short of level 1, and gives nothing.
        let mut s = Stats { max_points: 4, ..Stats::default() };
        assert_eq!(s.apply_capped("bloodmagic:health", 100.0), (0.0, None));
        let mut s = Stats::default();
        let (used, level) = s.apply_capped("bloodmagic:health", 100.0);
        assert_eq!((used, level), (100.0, Some(1)));
        assert_eq!(s.apply_capped("bloodmagic:health", 0.0), (0.0, None));
    }

    #[test]
    fn points_cap_stops_a_level() {
        let mut s = Stats { max_points: 4, ..Stats::default() };
        assert_eq!(s.apply_experience("bloodmagic:health", 100.0), None);
        assert_eq!(s.level("bloodmagic:health"), 0);
    }

    #[test]
    fn evolving_resetting_and_tome_points() {
        let mut s = Stats::default();
        s.set_evolved();
        assert_eq!((s.evolved, s.max_points), (true, 300));
        s.upgrades = vec![("bloodmagic:health", 100.0), ("bloodmagic:battle_hungry", 25.0)];
        // Health level 1 costs 5; a downgrade counts its experience.
        assert_eq!(s.tome_points(), 30);
        s.reset_experience("bloodmagic:health");
        s.reset_experience("bloodmagic:speed");
        assert_eq!(s.upgrades, vec![("bloodmagic:health", 0.0), ("bloodmagic:battle_hungry", 25.0)]);
    }
}
