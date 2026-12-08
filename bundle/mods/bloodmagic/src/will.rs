//! Demon will (milestone 3), its first part: the five will types (EnumDemonWillType), monster souls (ItemMonsterSoul,
//! IDemonWill: one item a type, its will in `souls`), the tartaric gems (ItemSoulGem, IDemonWillGem: petty 64, lesser
//! 256, common 1024, greater 4096; one type at a time), picking souls up into the gems (WillHandler.onItemPickup with
//! PlayerDemonWillHandler), a gem's right click sharing a tenth of it with the other gems, and the Soul Snare (its
//! thrown entity marks a mob with Soul Snare for 15 seconds; a marked mob that dies drops raw will).
//!
//! The chunk will aura (WorldDemonWillHandler), the sentient tools, the crucible, crystallizer, pylon and crystals
//! come in later steps; until then the Hellfire Forge draws no will from the world (Java's does, up to 1 a tick).

use crate::util::*;
use mod_api::*;

/// EnumDemonWillType.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WillType {
    Default,
    Corrosive,
    Destructive,
    Vengeful,
    Steadfast,
}

pub const TYPES: [WillType; 5] = [WillType::Default, WillType::Corrosive, WillType::Destructive, WillType::Vengeful, WillType::Steadfast];

impl WillType {
    /// toString: the lower-case name.
    pub fn name(self) -> &'static str {
        match self {
            WillType::Default => "default",
            WillType::Corrosive => "corrosive",
            WillType::Destructive => "destructive",
            WillType::Vengeful => "vengeful",
            WillType::Steadfast => "steadfast",
        }
    }

    pub fn by_name(name: &str) -> Option<WillType> {
        TYPES.iter().copied().find(|t| t.name().eq_ignore_ascii_case(name))
    }
}

/// The monster souls by type.
pub const SOULS: [(&str, WillType); 5] = [
    ("bloodmagic:basemonstersoul", WillType::Default),
    ("bloodmagic:basemonstersoul_corrosive", WillType::Corrosive),
    ("bloodmagic:basemonstersoul_destructive", WillType::Destructive),
    ("bloodmagic:basemonstersoul_steadfast", WillType::Steadfast),
    ("bloodmagic:basemonstersoul_vengeful", WillType::Vengeful),
];

/// The tartaric gems: id, tooltip name, the most will they hold.
pub const GEMS: [(&str, &str, f64); 4] = [
    ("bloodmagic:soulgempetty", "petty", 64.0),
    ("bloodmagic:soulgemlesser", "lesser", 256.0),
    ("bloodmagic:soulgemcommon", "common", 1024.0),
    ("bloodmagic:soulgemgreater", "greater", 4096.0),
];

pub fn soul_type(id: &str) -> Option<WillType> {
    SOULS.iter().find(|(s, _)| *s == id).map(|(_, t)| *t)
}

pub fn gem_max(id: &str) -> Option<f64> {
    GEMS.iter().find(|(g, _, _)| *g == id).map(|(_, _, m)| *m)
}

fn soul_id(t: WillType) -> &'static str {
    SOULS.iter().find(|(_, s)| *s == t).map_or(SOULS[0].0, |(id, _)| id)
}

/// A gem's will as ItemSoulGem keeps it: its type (`demonWillType`, absent for raw) and amount (`souls`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gem {
    pub max: f64,
    pub kind: WillType,
    pub souls: f64,
}

impl Gem {
    pub fn read(max: f64, tag: &Compound) -> Gem {
        let kind = WillType::by_name(&get_s(tag, "demonWillType")).unwrap_or(WillType::Default);
        Gem { max, kind, souls: get_d(tag, "souls") }
    }

    /// setWill: the type (raw removes the key) and the amount.
    pub fn write(&self, tag: &mut Compound) {
        if self.kind == WillType::Default {
            tag.remove(&java("demonWillType"));
        } else {
            set_s(tag, "demonWillType", self.kind.name());
        }
        set_d(tag, "souls", self.souls);
    }

    /// getWill.
    pub fn will(&self, t: WillType) -> f64 {
        if t == self.kind { self.souls } else { 0.0 }
    }

    /// getMaxWill: a gem holding another type than raw holds none of this one.
    pub fn max_will(&self, t: WillType) -> f64 {
        if t != self.kind && self.kind != WillType::Default { 0.0 } else { self.max }
    }

    /// fillWill: none while it holds another type; else up to its room, the gem taking the type.
    pub fn fill(&mut self, t: WillType, amount: f64) -> f64 {
        if t != self.kind && self.will(self.kind) > 0.0 {
            return 0.0;
        }
        let current = self.will(t);
        let filled = amount.min(self.max_will(t) - current);
        self.kind = t;
        self.souls = filled + current;
        filled
    }

    /// drainWill (done).
    pub fn drain(&mut self, t: WillType, amount: f64) -> f64 {
        if t != self.kind {
            return 0.0;
        }
        let drained = amount.min(self.souls);
        self.souls -= drained;
        drained
    }

    /// fillDemonWillGem: a soul of the gem's type poured in up to its room; the soul's will left.
    pub fn fill_from_soul(&mut self, t: WillType, soul: f64) -> f64 {
        if t != self.kind {
            return soul;
        }
        let left = self.will(t);
        if left < self.max_will(t) {
            let new_left = (left + soul).min(self.max_will(t));
            self.souls = new_left;
            return soul - (new_left - left);
        }
        soul
    }
}

/// Mth.hsvToRgb.
pub fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> u32 {
    let h = ((hue * 6.0) as i32).rem_euclid(6);
    let f = hue * 6.0 - (hue * 6.0).floor();
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - f * saturation);
    let t = value * (1.0 - (1.0 - f) * saturation);
    let (r, g, b) = match h {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    let c = |v: f32| ((v * 255.0) as i32).clamp(0, 255) as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

/// ItemSoulGem's bar: always shown, as long as it is full (out of 13), green when full to red when empty.
pub fn gem_bar(gem: &Gem) -> (i32, u32) {
    let max = gem.max_will(gem.kind);
    if max <= 0.0 {
        return (0, 1);
    }
    let width = (gem.will(gem.kind) * 13.0 / max) as i32;
    let color = hsv_to_rgb((gem.will(gem.kind) as f32 / max as f32).max(0.0) / 3.0, 1.0, 1.0);
    (width, color)
}

// ---- Stacks.

/// A stack's will: a soul's (`souls` of its type) or a gem's.
pub fn stack_will(host: &dyn Host, stack: &ItemStack) -> Option<(WillType, f64)> {
    let id = id_of(host, stack.item());
    let tag = custom_data(stack);
    if let Some(t) = soul_type(&id) {
        return Some((t, get_d(&tag, "souls")));
    }
    let gem = Gem::read(gem_max(&id)?, &tag);
    Some((gem.kind, gem.souls))
}

pub fn gem_of(host: &dyn Host, stack: &ItemStack) -> Option<Gem> {
    Some(Gem::read(gem_max(&id_of(host, stack.item()))?, &custom_data(stack)))
}

fn set_tag(stack: &mut ItemStack, edit: impl FnOnce(&mut Compound)) {
    let mut tag = stack.get(&CustomData).unwrap_or_default();
    edit(&mut tag);
    let _ = stack.set(&CustomData, tag);
}

pub fn with_gem(stack: &mut ItemStack, gem: &Gem) {
    set_tag(stack, |t| gem.write(t));
}

/// IDemonWill.createWill: a soul of type `t` holding `amount`.
pub fn make_soul(host: &dyn Host, t: WillType, amount: f64) -> Option<ItemStack> {
    let mut stack = ItemStack::new(item_key(host, soul_id(t))?, 1)?;
    set_tag(&mut stack, |tag| set_d(tag, "souls", amount));
    Some(stack)
}

/// A soul stack with `amount` left.
pub fn with_souls(stack: &mut ItemStack, amount: f64) {
    set_tag(stack, |tag| set_d(tag, "souls", amount));
}

/// The item keys of the souls and gems, looked up once with a Host (can_place_item gets none).
static WILL_ITEMS: std::sync::OnceLock<Vec<ItemKey>> = std::sync::OnceLock::new();

pub fn remember_items(host: &dyn Host) {
    let _ = WILL_ITEMS.set(SOULS.iter().map(|(id, _)| *id).chain(GEMS.iter().map(|(id, _, _)| *id)).filter_map(|id| item_key(host, id)).collect());
}

/// A gem, by its item (the crucible's hopper rule).
pub fn gem_by_id(stack: &ItemStack) -> bool {
    WILL_ITEMS.get().is_some_and(|keys| keys[SOULS.len()..].contains(&stack.item()))
}

/// A soul or a gem, by its item (for the forge's hopper rule).
pub fn stack_will_by_id(stack: &ItemStack) -> bool {
    WILL_ITEMS.get().is_some_and(|keys| keys.contains(&stack.item()))
}

// ---- The player's gems (InventoryHelper.getAllInventories: the main inventory, armour and off hand).

/// PlayerDemonWillHandler.getTotalDemonWill: the player's souls of `t` and every gem's will of `t`, on either side
/// (a client knows only its own player). None when the player can't be read.
pub fn carried(host: &dyn Host, player: PlayerRef, t: WillType) -> Option<f64> {
    player.with_inventory(host, |view| {
        let mut souls = 0.0;
        for (slot, s) in view.iter() {
            if slot >= 41 {
                break;
            }
            let Some(stack) = s.project() else { continue };
            if let Some(kind) = soul_type(&id_of(host, stack.item())) {
                if kind == t {
                    souls += get_d(&custom_data(&stack), "souls");
                }
            } else if let Some(gem) = gem_of(host, &stack) {
                souls += gem.will(t);
            }
        }
        souls
    })
}

fn player_slots(player: u128) -> impl Iterator<Item = ItemPlace> {
    (0..41).map(move |slot| ItemPlace::PlayerSlot { player, slot })
}

fn edit_place(host: &mut dyn ServerHost, place: ItemPlace, stack: ItemStack) {
    let _ = host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let tag = stack.get(&CustomData).unwrap_or_default();
                let _ = editor.set(&CustomData, tag);
            })
            .map_err(|_| ())
    });
}

/// The player's gems, with where they are.
fn player_gems(host: &mut dyn ServerHost, player: u128) -> Vec<(ItemPlace, ItemStack, Gem)> {
    let mut out = Vec::new();
    for place in player_slots(player) {
        let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else { continue };
        if let Some(gem) = gem_of(&*host, &stack) {
            out.push((place, stack, gem));
        }
    }
    out
}

/// PlayerDemonWillHandler.addDemonWill(player, willStack): the soul poured into the player's gems, in order; the
/// will left in it.
pub fn absorb_soul(host: &mut dyn ServerHost, player: u128, t: WillType, mut soul: f64) -> f64 {
    for (place, mut stack, mut gem) in player_gems(host, player) {
        let left = gem.fill_from_soul(t, soul);
        if left != soul {
            with_gem(&mut stack, &gem);
            edit_place(host, place, stack);
        }
        soul = left;
        if soul <= 0.0 {
            return 0.0;
        }
    }
    soul
}

/// PlayerDemonWillHandler.consumeDemonWill: `amount` of `t` taken from the player's souls of `t` (a soul emptied is
/// gone) and gems, in inventory order; what was taken.
pub fn consume(host: &mut dyn ServerHost, player: u128, t: WillType, amount: f64) -> f64 {
    let mut consumed = 0.0;
    for place in player_slots(player) {
        if consumed >= amount {
            break;
        }
        let Some(mut stack) = place.with_stack(host, |s| s.project()).flatten() else { continue };
        if soul_type(&id_of(&*host, stack.item())) == Some(t) {
            let souls = get_d(&custom_data(&stack), "souls");
            let taken = souls.min(amount - consumed);
            consumed += taken;
            if souls - taken <= 0.0 {
                let resource = ItemResource::of(&stack);
                let count = stack.count();
                let _ = host.transaction(|host, tx| if place.extract(host, tx, &resource, count) == Ok(count) { Ok(()) } else { Err(()) });
            } else {
                with_souls(&mut stack, souls - taken);
                edit_place(host, place, stack);
            }
        } else if let Some(mut gem) = gem_of(&*host, &stack) {
            let taken = gem.drain(t, amount - consumed);
            if taken > 0.0 {
                consumed += taken;
                with_gem(&mut stack, &gem);
                edit_place(host, place, stack);
            }
        }
    }
    consumed
}

/// PlayerDemonWillHandler.isDemonWillFull: the player has a gem, and none has room for `t`.
fn gems_full(host: &mut dyn ServerHost, player: u128, t: WillType) -> bool {
    let gems = player_gems(host, player);
    !gems.is_empty() && gems.iter().all(|(_, _, g)| g.will(t) >= g.max_will(t))
}

/// WillHandler.onItemPickup: a soul picked up goes into the player's gems; what is left is picked up as usual,
/// unless nearly nothing is left or the gems are full, when the soul is gone.
pub fn on_pickup(host: &mut dyn ServerHost, player: u128, item: ItemEntityRef, can_pickup: &mut TriState) {
    let Some(mut stack) = item.with_stack(&*host, |s| s.project()).flatten() else { return };
    let Some(t) = soul_type(&id_of(&*host, stack.item())) else { return };
    let souls = get_d(&custom_data(&stack), "souls");
    let left = absorb_soul(host, player, t, souls);
    if left < 0.0001 || gems_full(host, player, t) {
        let _ = item.entity().discard(host);
        *can_pickup = TriState::False;
    } else if left != souls {
        with_souls(&mut stack, left);
        let _ = item.set_stack(host, Some(stack));
    }
}

/// ItemSoulGem.use: a tenth of the gem (at most what it holds) shared out to the player's other gems.
pub fn gem_use(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let Some(stack) = crate::orbs::held(host, player, hand) else { return };
    let Some(mut gem) = gem_of(&*host, &stack) else { return };
    let t = gem.kind;
    let drain = gem.will(t).min(gem.max_will(t) / 10.0);
    let mut remaining = drain;
    let held_place = ItemPlace::PlayerHand { player, hand };
    let held_slot = match hand {
        Hand::Main => host.player(player).and_then(|p| p.selected_slot(&*host)).map(|s| s as i32),
        Hand::Off => Some(40),
    };
    for (place, mut other, mut og) in player_gems(host, player) {
        if matches!(place, ItemPlace::PlayerSlot { slot, .. } if Some(slot) == held_slot) {
            continue;
        }
        let filled = og.fill(t, remaining);
        if filled > 0.0 {
            with_gem(&mut other, &og);
            edit_place(host, place, other);
        }
        remaining -= filled;
        if remaining <= 0.0 {
            break;
        }
    }
    let filled = drain - remaining;
    if filled > 0.0 {
        let mut stack = stack;
        gem.drain(t, filled);
        with_gem(&mut stack, &gem);
        edit_place(host, held_place, stack);
    }
}

/// The will lines of a soul's or a gem's tooltip.
pub fn tooltip(host: &dyn Host, stack: &ItemStack, lines: &mut Vec<Text>) {
    if stack.components().is_none() {
        return;
    }
    let id = id_of(host, stack.item());
    let tag = custom_data(stack);
    let gray = crate::sigils::gray;
    if let Some(t) = soul_type(&id) {
        lines.push(gray(Text::translate("tooltip.bloodmagic.will", vec![Text::literal(decimal(get_d(&tag, "souls")))])));
        let _ = t;
        return;
    }
    let Some((_, name, max)) = GEMS.iter().find(|(g, _, _)| *g == id) else { return };
    let gem = Gem::read(*max, &tag);
    lines.push(gray(Text::translate(format!("tooltip.bloodmagic.soulGem.{name}"), Vec::new())));
    lines.push(gray(Text::translate("tooltip.bloodmagic.will", vec![Text::literal(decimal(gem.will(gem.kind)))])));
    lines.push(gray(Text::translate(format!("tooltip.bloodmagic.currentType.{}", gem.kind.name()), Vec::new())));
}

/// ChatUtil.DECIMAL_FORMAT: up to two decimals.
pub fn decimal(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

// ---- The Soul Snare.

/// EntitySoulSnare.onHitEntity: a living thing hit (not the thrower, not in the throw's first ticks) gets Soul Snare
/// for 15 seconds and a hit of no damage.
pub fn snare_hit(host: &mut dyn ServerHost, projectile: u32, owner: u32, target: u32) {
    let Some(effect) = crate::keys().map(|k| k.soul_snare) else { return };
    if target == owner || host.entity(projectile).and_then(|p| p.tick_count(&*host)).unwrap_or(0) < 2 {
        return;
    }
    let Some(e) = host.entity(target) else { return };
    let living = LivingRef::new(e);
    if living.health(&*host).is_none() {
        return;
    }
    let _ = living.add_effect(host, &ActiveEffect::new(effect, 300, 0, false, true, true));
    let thrower = host.entity(owner);
    let thrown = host.entity(projectile);
    let _ = e.hurt(host, "minecraft:thrown", 0.0, thrown, thrower);
}

/// WillHandler.onLivingDrops: a mob under Soul Snare drops raw will, 1 to 5 (more for a stronger snare).
pub fn snare_drops(host: &mut dyn ServerHost, entity: u32, drops: &mut Vec<ItemDrop>) {
    let Some(effect) = crate::keys().map(|k| k.soul_snare) else { return };
    let Some(e) = host.entity(entity) else { return };
    let Some(active) = LivingRef::new(e).effect(&*host, effect) else { return };
    // `instanceof Mob`, or any living thing on Peaceful: a player only on Peaceful.
    let is_player = e.uuid(host).is_some_and(|u| host.player(u).is_some());
    let peaceful = e.level(&*host).and_then(|l| l.difficulty(&*host)).is_some_and(|d| d == "peaceful");
    if is_player && !peaceful {
        return;
    }
    let lvl = f64::from(active.amplifier);
    let amount = next_double() * (lvl + 1.0) * (lvl + 1.0) * 4.0 + 1.0;
    let (Some(stack), Some(at)) = (make_soul(&*host, WillType::Default, amount), e.position(&*host)) else { return };
    let velocity = [next_double() * 0.2 - 0.1, 0.2, next_double() * 0.2 - 0.1];
    // new ItemEntity(...): no pickup delay.
    drops.push(ItemDrop::new(stack, at, velocity, 0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gem_fill_and_drain() {
        let mut g = Gem { max: 64.0, kind: WillType::Default, souls: 0.0 };
        assert_eq!(g.fill(WillType::Corrosive, 10.0), 10.0);
        assert_eq!((g.kind, g.souls), (WillType::Corrosive, 10.0));
        // Holding corrosive: no raw goes in, and a raw drain takes nothing.
        assert_eq!(g.fill(WillType::Default, 5.0), 0.0);
        assert_eq!(g.drain(WillType::Default, 5.0), 0.0);
        assert_eq!(g.fill(WillType::Corrosive, 100.0), 54.0);
        assert_eq!(g.drain(WillType::Corrosive, 70.0), 64.0);
        // Empty but still typed corrosive: raw has no room (getMaxWill), as in Java.
        assert_eq!(g.fill(WillType::Default, 5.0), 0.0);
        assert_eq!(g.fill(WillType::Corrosive, 5.0), 5.0);
    }

    #[test]
    fn souls_into_a_gem() {
        let mut g = Gem { max: 64.0, kind: WillType::Default, souls: 60.0 };
        assert_eq!(g.fill_from_soul(WillType::Default, 10.0), 6.0);
        assert_eq!(g.souls, 64.0);
        assert_eq!(g.fill_from_soul(WillType::Default, 3.0), 3.0);
        // Another type never goes in.
        let mut g = Gem { max: 64.0, kind: WillType::Default, souls: 0.0 };
        assert_eq!(g.fill_from_soul(WillType::Vengeful, 3.0), 3.0);
    }

    #[test]
    fn gem_tags() {
        let g = Gem { max: 256.0, kind: WillType::Steadfast, souls: 12.5 };
        let mut tag = Compound::new();
        g.write(&mut tag);
        assert_eq!(get_s(&tag, "demonWillType"), "steadfast");
        assert_eq!(Gem::read(256.0, &tag), g);
        let mut tag = Compound::new();
        Gem { max: 64.0, kind: WillType::Default, souls: 1.0 }.write(&mut tag);
        assert!(!tag.contains_key(&java("demonWillType")));
    }

    #[test]
    fn bars_and_numbers() {
        assert_eq!(gem_bar(&Gem { max: 64.0, kind: WillType::Default, souls: 64.0 }), (13, 0x00FF00));
        assert_eq!(gem_bar(&Gem { max: 64.0, kind: WillType::Default, souls: 0.0 }).0, 0);
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), 0xFF0000);
        assert_eq!(decimal(1.23456), "1.23");
        assert_eq!(decimal(2.0), "2");
    }
}
