//! The anvil mode: vanilla's `AnvilMenu.createResult` over the grid's slots 1 and 2, and the craft's cost.

use super::pay::{Funds, pay};
use super::slots::{self, Stack};
use mod_api::{Compound, Host, ItemStack, JavaString, Tag, Text};

pub(super) const BOOK: &str = "minecraft:enchanted_book";

/// Levels from which vanilla refuses a result ("Too Expensive!").
const TOO_EXPENSIVE: i32 = 40;

type Levels = Vec<(String, u32)>;

/// What `createResult` reads of a stack.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Piece {
    pub item: String,
    pub count: u32,
    pub damage: u32,
    pub max_damage: u32,
    pub damageable: bool,
    pub enchants: Levels,
    pub stored: Levels,
    pub has_stored: bool,
    pub repair_cost: i32,
    pub named: bool,
    pub shown_name: String,
}

impl Piece {
    fn is_book(&self) -> bool {
        self.item == BOOK
    }

    /// `EnchantmentHelper.getComponentType`: a book keeps its enchantments as stored ones.
    fn levels(&self) -> &Levels {
        if self.is_book() { &self.stored } else { &self.enchants }
    }
}

/// The world's enchantment rules.
pub(super) trait Rules {
    /// The enchantment's highest level and base anvil cost; None for an unknown one.
    fn info(&self, enchantment: &str) -> Option<(u32, i32)>;
    /// Whether the left item takes the enchantment.
    fn supports(&self, enchantment: &str) -> bool;
    fn compatible(&self, a: &str, b: &str) -> bool;
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Name {
    Keep,
    Set(String),
    Clear,
}

/// The result `createResult` makes: what changes on the left stack, and what it costs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Outcome {
    pub damage: u32,
    pub levels: Levels,
    pub repair_cost: i32,
    pub name: Name,
    /// Levels the craft costs.
    pub cost: i32,
    /// Items the craft takes from the right stack; 0 takes all of it.
    pub material: u32,
}

fn level_of(levels: &Levels, id: &str) -> u32 {
    levels.iter().find(|(e, _)| e == id).map_or(0, |(_, l)| *l)
}

fn set_level(levels: &mut Levels, id: &str, level: u32) {
    match levels.iter_mut().find(|(e, _)| e == id) {
        Some(entry) => entry.1 = level,
        None => levels.push((id.to_owned(), level)),
    }
}

/// `AnvilMenu.createResult` for a non-creative player, with `repairs` saying the right stack repairs the left one.
pub(super) fn compute(
    left: &Piece,
    right: Option<&Piece>,
    name: Option<&str>,
    repairs: bool,
    rules: &dyn Rules,
) -> Option<Outcome> {
    let mut damage = left.damage;
    let mut levels = left.levels().clone();
    let mut cost = 0i32;
    let tax = left.repair_cost.saturating_add(right.map_or(0, |r| r.repair_cost));
    let mut material = 0;
    if let Some(r) = right {
        if left.damageable && repairs {
            let quarter = left.max_damage / 4;
            let mut step = damage.min(quarter);
            if step == 0 {
                return None;
            }
            while step > 0 && material < r.count {
                damage -= step;
                cost += 1;
                step = damage.min(quarter);
                material += 1;
            }
        } else {
            if !r.has_stored && (left.item != r.item || !left.damageable) {
                return None;
            }
            if left.damageable && !r.has_stored {
                let left_left = left.max_damage.saturating_sub(left.damage);
                let right_left = r.max_damage.saturating_sub(r.damage);
                let combined = left_left + right_left + left.max_damage * 12 / 100;
                let merged = left.max_damage.saturating_sub(combined);
                if merged < damage {
                    damage = merged;
                    cost += 2;
                }
            }
            let (mut any, mut refused) = (false, false);
            for (id, theirs) in r.levels() {
                let ours = level_of(&levels, id);
                let mut level = if ours == *theirs { theirs + 1 } else { ours.max(*theirs) };
                let mut fits = left.is_book() || rules.supports(id);
                for (other, _) in levels.iter().filter(|(other, _)| other != id) {
                    if !rules.compatible(id, other) {
                        fits = false;
                        cost += 1;
                    }
                }
                let Some((max, base)) = rules.info(id).filter(|_| fits) else {
                    refused = true;
                    continue;
                };
                any = true;
                level = level.min(max);
                set_level(&mut levels, id, level);
                let per = if r.has_stored { (base / 2).max(1) } else { base };
                cost = cost.saturating_add(per.saturating_mul(i32::try_from(level).unwrap_or(i32::MAX)));
                if left.count > 1 {
                    cost = TOO_EXPENSIVE;
                }
            }
            if refused && !any {
                return None;
            }
        }
    }
    let mut renamed = 0;
    let name_edit = match name.filter(|n| !n.trim().is_empty()) {
        Some(n) if n != left.shown_name => {
            renamed = 1;
            Name::Set(n.to_owned())
        }
        Some(_) => Name::Keep,
        None if left.named => {
            renamed = 1;
            Name::Clear
        }
        None => Name::Keep,
    };
    cost += renamed;
    if cost <= 0 {
        return None;
    }
    let mut total = tax.saturating_add(cost);
    if renamed == cost && renamed > 0 && total >= TOO_EXPENSIVE {
        total = TOO_EXPENSIVE - 1;
    }
    if total >= TOO_EXPENSIVE {
        return None;
    }
    let mut repair_cost = right.map_or(left.repair_cost, |r| left.repair_cost.max(r.repair_cost));
    if renamed != cost {
        repair_cost = repair_cost.saturating_mul(2).saturating_add(1);
    }
    Some(Outcome { damage, levels, repair_cost, name: name_edit, cost: total, material })
}

/// Takes the craft: pays its cost and uses up the inputs. False, with the grid and the funds untouched, when it
/// cannot be paid.
pub(super) fn settle<S: Stack>(grid: &mut [Option<S>], cost: i32, material: u32, funds: &mut dyn Funds) -> bool {
    if cost <= 0 || !pay(funds, cost) {
        return false;
    }
    slots::clear(grid, 1);
    slots::take_up_to(grid, 2, material);
    true
}

// ---- The host side: stacks to pieces and back

const ENCHANTMENTS: &str = "minecraft:enchantments";
const STORED: &str = "minecraft:stored_enchantments";
const REPAIR_COST: &str = "minecraft:repair_cost";
const CUSTOM_NAME: &str = "minecraft:custom_name";

fn read_levels(host: &dyn Host, stack: &ItemStack, component: &str) -> Option<Levels> {
    let id = mod_api::ComponentId::new(component)?;
    let Some(Tag::Compound(map)) = mod_api::ItemResource::of(stack).value(host, &id) else { return None };
    Some(
        map.iter()
            .filter_map(|(k, v)| {
                let level = match v {
                    Tag::Int(l) => i64::from(*l),
                    Tag::Short(l) => i64::from(*l),
                    Tag::Byte(l) => i64::from(*l),
                    Tag::Long(l) => *l,
                    _ => return None,
                };
                Some((k.to_string_lossy(), u32::try_from(level).ok().filter(|l| *l > 0)?))
            })
            .collect(),
    )
}

pub(super) fn piece_of(host: &dyn Host, stack: &ItemStack) -> Option<Piece> {
    let item = stack.item().id(host)?.to_owned();
    let resource = mod_api::ItemResource::of(stack);
    let component = |id: &str| mod_api::ComponentId::new(id).and_then(|id| resource.value(host, &id));
    let stored = read_levels(host, stack, STORED);
    Some(Piece {
        count: stack.count(),
        damage: stack.damage(),
        max_damage: host.max_damage(stack.item()).unwrap_or(0),
        damageable: resource.damageable(host),
        enchants: read_levels(host, stack, ENCHANTMENTS).unwrap_or_default(),
        has_stored: stored.is_some(),
        stored: stored.unwrap_or_default(),
        repair_cost: match component(REPAIR_COST) {
            Some(Tag::Int(c)) => c,
            _ => 0,
        },
        named: component(CUSTOM_NAME).is_some(),
        shown_name: host.hover_name(stack).map(|t| host.text_string(&t)).unwrap_or_default(),
        item,
    })
}

struct HostRules<'a> {
    host: &'a dyn Host,
    item: mod_api::ItemKey,
    table: Vec<mod_api::EnchantmentInfo>,
}

impl Rules for HostRules<'_> {
    fn info(&self, enchantment: &str) -> Option<(u32, i32)> {
        self.table
            .iter()
            .find(|e| e.id == enchantment)
            .map(|e| (e.max_level, i32::try_from(e.anvil_cost).unwrap_or(i32::MAX)))
    }

    fn supports(&self, enchantment: &str) -> bool {
        self.host.enchantment_supports(enchantment, self.item)
    }

    fn compatible(&self, a: &str, b: &str) -> bool {
        self.host.enchantments_compatible(a, b)
    }
}

/// The craft the grid's slots 1 and 2 make, as vanilla's anvil works it out.
pub(super) struct Craft {
    pub left: ItemStack,
    pub right: Option<ItemStack>,
    pub output: ItemStack,
    pub outcome: Outcome,
}

fn level_tag(levels: &Levels) -> Tag {
    let mut map = Compound::new();
    for (id, level) in levels {
        map.insert(JavaString::from(id.as_str()), Tag::Int(i32::try_from(*level).unwrap_or(i32::MAX)));
    }
    Tag::Compound(map)
}

fn apply(host: &dyn Host, left: &ItemStack, o: &Outcome) -> Option<ItemStack> {
    let mut out = left.clone();
    // An unchanged value is not written: it would add a damage component to an item that has none.
    if o.damage != left.damage() {
        out.set_damage(o.damage);
    }
    let book = left.item().id(host) == Some(BOOK);
    let mut patch = Compound::new();
    if !o.levels.is_empty() || read_levels(host, left, if book { STORED } else { ENCHANTMENTS }).is_some() {
        patch.insert(JavaString::from(if book { STORED } else { ENCHANTMENTS }), level_tag(&o.levels));
    }
    patch.insert(JavaString::from(REPAIR_COST), Tag::Int(o.repair_cost));
    out.apply_components(&patch).ok()?;
    match &o.name {
        Name::Keep => {}
        Name::Set(n) => out.set_custom_name(host, Some(&Text::literal(n.clone()))).ok()?,
        Name::Clear => out.set_custom_name(host, None).ok()?,
    }
    Some(out)
}

pub(super) fn craft(host: &dyn Host, grid: &[Option<ItemStack>], name: Option<&str>) -> Option<Craft> {
    let left = slots::at(grid, 1)?.clone();
    let right = slots::at(grid, 2).cloned();
    let (lp, rp) = (piece_of(host, &left)?, right.as_ref().and_then(|r| piece_of(host, r)));
    let repairs = right
        .as_ref()
        .is_some_and(|r| mod_api::ItemResource::of(&left).repairable(host, &mod_api::ItemResource::of(r)));
    let rules = HostRules { host, item: left.item(), table: host.enchantments() };
    let outcome = compute(&lp, rp.as_ref(), name, repairs, &rules)?;
    let output = apply(host, &left, &outcome)?;
    Some(Craft { left, right, output, outcome })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::extendedae::terminal::pay::tests::Wallet;
    use crate::addons::extendedae::terminal::slots::tests::{Fake, grid};

    struct World;

    impl Rules for World {
        fn info(&self, e: &str) -> Option<(u32, i32)> {
            match e {
                "minecraft:sharpness" => Some((5, 1)),
                "minecraft:smite" => Some((5, 1)),
                "minecraft:unbreaking" => Some((3, 2)),
                "minecraft:protection" => Some((4, 1)),
                _ => None,
            }
        }

        fn supports(&self, e: &str) -> bool {
            e != "minecraft:protection"
        }

        fn compatible(&self, a: &str, b: &str) -> bool {
            let melee = ["minecraft:sharpness", "minecraft:smite"];
            !(melee.contains(&a) && melee.contains(&b))
        }
    }

    fn sword(damage: u32) -> Piece {
        Piece {
            item: "minecraft:iron_sword".into(),
            count: 1,
            damage,
            max_damage: 250,
            damageable: true,
            shown_name: "Iron Sword".into(),
            ..Piece::default()
        }
    }

    fn book(levels: &[(&str, u32)]) -> Piece {
        let stored: Levels = levels.iter().map(|(e, l)| ((*e).to_owned(), *l)).collect();
        Piece {
            item: BOOK.into(),
            count: 1,
            has_stored: true,
            stored,
            shown_name: "Enchanted Book".into(),
            ..Piece::default()
        }
    }

    #[test]
    fn repairing_with_material_takes_a_quarter_per_item() {
        let mut left = sword(100);
        left.repair_cost = 0;
        let ingot = Piece { item: "minecraft:iron_ingot".into(), count: 4, ..Piece::default() };
        let o = compute(&left, Some(&ingot), None, true, &World).unwrap();
        assert_eq!((o.damage, o.cost, o.material, o.repair_cost), (0, 2, 2, 1));
    }

    #[test]
    fn repairing_needs_damage() {
        let ingot = Piece { item: "minecraft:iron_ingot".into(), count: 4, ..Piece::default() };
        assert_eq!(compute(&sword(0), Some(&ingot), None, true, &World), None);
    }

    #[test]
    fn a_book_enchants_and_a_second_of_the_same_level_raises_it() {
        let sharp = book(&[("minecraft:sharpness", 2)]);
        let o = compute(&sword(0), Some(&sharp), None, false, &World).unwrap();
        assert_eq!(o.levels, [("minecraft:sharpness".to_owned(), 2)]);
        assert_eq!((o.cost, o.material), (2, 0));
        let mut sharp_sword = sword(0);
        sharp_sword.enchants = o.levels;
        let again = compute(&sharp_sword, Some(&sharp), None, false, &World).unwrap();
        assert_eq!(again.levels, [("minecraft:sharpness".to_owned(), 3)]);
        assert_eq!(again.cost, 3);
    }

    #[test]
    fn levels_stop_at_the_enchantments_maximum() {
        let mut five = sword(0);
        five.enchants = vec![("minecraft:sharpness".into(), 5)];
        let o = compute(&five, Some(&book(&[("minecraft:sharpness", 5)])), None, false, &World).unwrap();
        assert_eq!(o.levels, [("minecraft:sharpness".to_owned(), 5)]);
    }

    #[test]
    fn an_incompatible_enchantment_adds_a_level_and_no_result_when_nothing_fits() {
        let mut sharp = sword(0);
        sharp.enchants = vec![("minecraft:sharpness".into(), 1)];
        assert_eq!(compute(&sharp, Some(&book(&[("minecraft:smite", 1)])), None, false, &World), None);
        let both = book(&[("minecraft:smite", 1), ("minecraft:unbreaking", 2)]);
        let o = compute(&sharp, Some(&both), None, false, &World).unwrap();
        assert_eq!(o.levels.len(), 2);
        assert_eq!(o.cost, 1 + 2);
        assert_eq!(compute(&sword(0), Some(&book(&[("minecraft:protection", 1)])), None, false, &World), None);
    }

    #[test]
    fn two_items_of_one_kind_merge_their_durability() {
        let o = compute(&sword(100), Some(&sword(200)), None, false, &World).unwrap();
        assert_eq!(o.damage, 20);
        assert_eq!(o.cost, 2);
        let wood = Piece { item: "minecraft:stick".into(), count: 1, ..Piece::default() };
        assert_eq!(compute(&sword(0), Some(&wood), None, false, &World), None);
    }

    #[test]
    fn renaming_costs_a_level_and_clearing_a_name_too() {
        let o = compute(&sword(0), None, Some("Excalibur"), false, &World).unwrap();
        assert_eq!((o.cost, o.name.clone(), o.repair_cost), (1, Name::Set("Excalibur".into()), 0));
        assert_eq!(compute(&sword(0), None, Some("Iron Sword"), false, &World), None);
        assert_eq!(compute(&sword(0), None, Some("  "), false, &World), None);
        let mut named = sword(0);
        named.named = true;
        assert_eq!(compute(&named, None, Some(""), false, &World).unwrap().name, Name::Clear);
    }

    #[test]
    fn the_accumulated_repair_cost_doubles_and_too_expensive_refuses() {
        let mut worn = sword(0);
        worn.repair_cost = 38;
        let sharp = book(&[("minecraft:sharpness", 2)]);
        assert_eq!(compute(&worn, Some(&sharp), None, false, &World), None);
        worn.repair_cost = 3;
        let o = compute(&worn, Some(&sharp), None, false, &World).unwrap();
        assert_eq!((o.cost, o.repair_cost), (3 + 2, 7));
    }

    #[test]
    fn a_rename_alone_is_capped_at_39() {
        let mut worn = sword(0);
        worn.repair_cost = 60;
        assert_eq!(compute(&worn, None, Some("Name"), false, &World).unwrap().cost, 39);
    }

    #[test]
    fn a_stack_of_more_than_one_cannot_take_an_enchantment() {
        let mut two = sword(0);
        two.count = 2;
        assert_eq!(compute(&two, Some(&book(&[("minecraft:sharpness", 1)])), None, false, &World), None);
    }

    #[test]
    fn taking_pays_the_fluid_first_and_uses_the_inputs_up() {
        let mut g = grid(&[(1, Fake("sword", 1)), (2, Fake("ingot", 5))]);
        let mut w = Wallet { fluid: 10_000, level: 20, ..Wallet::default() };
        assert!(settle(&mut g, 2, 2, &mut w));
        assert_eq!(g, grid(&[(2, Fake("ingot", 3))]));
        assert_eq!((w.drawn, w.level), (16 * 20, 20));
        let mut g = grid(&[(1, Fake("sword", 1)), (2, Fake("book", 1))]);
        assert!(settle(&mut g, 3, 0, &mut w));
        assert_eq!(g, grid(&[]));
    }

    #[test]
    fn taking_pays_levels_when_the_network_has_no_fluid() {
        let mut g = grid(&[(1, Fake("sword", 1)), (2, Fake("ingot", 5))]);
        let mut w = Wallet { level: 5, ..Wallet::default() };
        assert!(settle(&mut g, 3, 1, &mut w));
        assert_eq!((w.drawn, w.level), (0, 2));
        assert_eq!(g, grid(&[(2, Fake("ingot", 4))]));
    }

    #[test]
    fn a_craft_without_the_xp_leaves_the_grid_and_the_funds_unchanged() {
        let before = grid(&[(1, Fake("sword", 1)), (2, Fake("ingot", 5)), (5, Fake("other", 3))]);
        let mut g = before.clone();
        let mut w = Wallet { fluid: 100, level: 2, ..Wallet::default() };
        assert!(!settle(&mut g, 3, 2, &mut w));
        assert_eq!(g, before);
        assert_eq!((w.drawn, w.fluid, w.level), (0, 100, 2));
        assert!(!settle(&mut g, 0, 0, &mut w));
        assert_eq!(g, before);
    }
}
