//! Blood orbs and binding: BloodOrb and its five registrations (BloodMagicItems.ORB_*), ItemBloodOrb (right click:
//! 200 LP into its owner's network at the cost of the user's health; kept in a crafting grid), IngredientBloodOrb
//! (`bloodmagic:bloodorb`: an orb of a tier or higher), and Binding / BindableHelper / GenericHandler.onInteract
//! (a bindable item is bound to the first player who right-clicks with it).
//!
//! A binding is kept where 1.20.1 kept it, in the stack's tag: `minecraft:custom_data` `{binding: {id: [I; ...],
//! name: "..."}}` (NbtUtils.createUUID's four ints).

use crate::network::{Ticket, with_networks};
use crate::util::*;
use mod_api::*;

/// A BloodOrb: id, tier, capacity (the most LP its owner's network fills to from it) and fill rate (LP a tick an
/// altar puts in).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orb {
    pub id: &'static str,
    pub tier: i32,
    pub capacity: i32,
    pub fill_rate: i32,
}

pub const ORBS: [Orb; 5] = [
    Orb { id: "bloodmagic:weakbloodorb", tier: 1, capacity: 5000, fill_rate: 2 },
    Orb { id: "bloodmagic:apprenticebloodorb", tier: 2, capacity: 25_000, fill_rate: 5 },
    Orb { id: "bloodmagic:magicianbloodorb", tier: 3, capacity: 150_000, fill_rate: 15 },
    Orb { id: "bloodmagic:masterbloodorb", tier: 4, capacity: 1_000_000, fill_rate: 25 },
    Orb { id: "bloodmagic:archmagebloodorb", tier: 5, capacity: 10_000_000, fill_rate: 50 },
];

pub fn orb(id: &str) -> Option<Orb> {
    ORBS.iter().copied().find(|o| o.id == id)
}

/// The items that take a binding (IBindable): the orbs, the sigils, the activation crystals and the teleposition foci.
pub fn is_bindable(id: &str) -> bool {
    orb(id).is_some()
        || crate::sigils::sigil(id).is_some()
        || crate::ritual::CRYSTALS.iter().any(|(c, _)| *c == id)
        || crate::teleposer::focus_range(id).is_some()
}

/// IngredientBloodOrb's items: OrbRegistry.getOrbsDownToTier, the highest tier first.
pub fn orbs_down_to(tier: i32) -> Vec<String> {
    let mut out: Vec<&Orb> = ORBS.iter().filter(|o| o.tier >= tier).collect();
    out.sort_by_key(|o| -o.tier);
    out.into_iter().map(|o| o.id.to_owned()).collect()
}

/// A Binding: the owner's UUID and name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub owner: u128,
    pub name: String,
}

pub fn uuid_ints(id: u128) -> Vec<i32> {
    let msb = (id >> 64) as u64;
    let lsb = id as u64;
    vec![(msb >> 32) as i32, msb as i32, (lsb >> 32) as i32, lsb as i32]
}

pub fn uuid_from_ints(ints: &[i32]) -> Option<u128> {
    let [a, b, c, d] = ints else { return None };
    let msb = (u64::from(*a as u32) << 32) | u64::from(*b as u32);
    let lsb = (u64::from(*c as u32) << 32) | u64::from(*d as u32);
    Some((u128::from(msb) << 64) | u128::from(lsb))
}

impl Binding {
    /// Binding.fromStack: the stack's `binding` compound.
    pub fn of(stack: &ItemStack) -> Option<Binding> {
        Self::from_tag(&custom_data(stack))
    }

    pub fn from_tag(tag: &Compound) -> Option<Binding> {
        let binding = get_c(tag, "binding")?;
        let owner = match binding.get(&java("id")) {
            Some(Tag::IntArray(ints)) => uuid_from_ints(ints)?,
            _ => return None,
        };
        Some(Binding { owner, name: get_s(&binding, "name") })
    }

    /// serializeNBT, into the stack's tag.
    pub fn write_into(&self, tag: &mut Compound) {
        let mut b = Compound::new();
        b.insert(java("id"), Tag::IntArray(uuid_ints(self.owner)));
        set_s(&mut b, "name", &self.name);
        tag.insert(java("binding"), Tag::Compound(b));
    }
}

/// The stack in `player`'s `hand` as it is now (after an earlier hook changed it).
pub fn held(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<ItemStack> {
    if let Some(inner) = inner_stack(&Inner::Hand(player, hand)) {
        return Some(inner);
    }
    ItemPlace::PlayerHand { player, hand }.with_stack(host, |s| s.project()).flatten()
}

/// Where the Sigil of Holding's selected sigil stands in for the holding one while it runs (`holding.rs`).
pub enum Inner {
    /// The hand holding it.
    Hand(u128, Hand),
    /// The place it ticks in (matched by the address of the `ItemPlace` handed down the tick).
    Place(*const ItemPlace),
}

impl Inner {
    fn same(&self, other: &Inner) -> bool {
        match (self, other) {
            (Inner::Hand(a, h), Inner::Hand(b, k)) => a == b && h == k,
            (Inner::Place(a), Inner::Place(b)) => std::ptr::eq(*a, *b),
            _ => false,
        }
    }
}

thread_local! {
    static INNER: std::cell::RefCell<Option<(Inner, ItemStack)>> = const { std::cell::RefCell::new(None) };
}

/// Runs `act` with `stack` answering `held` and the tag edits at `at`; what the stack became.
pub fn with_inner<R>(at: Inner, stack: ItemStack, act: impl FnOnce() -> R) -> (R, ItemStack) {
    let previous = INNER.with(|cell| cell.borrow_mut().replace((at, stack)));
    let result = act();
    let after = INNER.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), previous)).map(|(_, s)| s);
    (result, after.unwrap_or_else(|| unreachable!("the inner stack is set for the call")))
}

fn inner_stack(at: &Inner) -> Option<ItemStack> {
    INNER.with(|cell| cell.borrow().as_ref().filter(|(k, _)| k.same(at)).map(|(_, s)| s.clone()))
}

/// Edits the inner stack's custom data when `at` is the one standing in; false otherwise.
fn edit_inner(at: &Inner, edit: impl FnOnce(&mut Compound)) -> bool {
    INNER.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some((k, stack)) = slot.as_mut().filter(|(k, _)| k.same(at)) else { return false };
        let _ = k;
        let mut tag = stack.get(&CustomData).unwrap_or_default();
        edit(&mut tag);
        let _ = stack.set(&CustomData, tag);
        true
    })
}

/// The stack at `place`, or the inner one standing in for it.
pub fn place_stack(host: &mut dyn ServerHost, place: &ItemPlace) -> Option<ItemStack> {
    if let Some(inner) = inner_stack(&Inner::Place(place)) {
        return Some(inner);
    }
    place.with_stack(host, |s| s.project()).flatten()
}

/// Writes `edit` into the custom data of the stack at `place` (or the inner one standing in for it).
pub fn edit_place_tag(host: &mut dyn ServerHost, place: &ItemPlace, edit: impl FnOnce(&mut Compound)) {
    let mut edit = Some(edit);
    if edit_inner(&Inner::Place(place), |t| (edit.take().expect("edit once"))(t)) {
        return;
    }
    let Some(edit) = edit else { return };
    let _ = host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let mut tag = editor.get(&CustomData).unwrap_or_default();
                edit(&mut tag);
                let _ = editor.set(&CustomData, tag);
            })
            .map_err(|_| ())
    });
}

/// Writes `edit` into the custom data of the stack in `player`'s `hand`.
pub fn edit_held_tag(host: &mut dyn ServerHost, player: u128, hand: Hand, edit: impl FnOnce(&mut Compound)) {
    let mut edit = Some(edit);
    if edit_inner(&Inner::Hand(player, hand), |t| (edit.take().expect("edit once"))(t)) {
        return;
    }
    let Some(edit) = edit else { return };
    let place = ItemPlace::PlayerHand { player, hand };
    let _ = host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let mut tag = editor.get(&CustomData).unwrap_or_default();
                edit(&mut tag);
                let _ = editor.set(&CustomData, tag);
            })
            .map_err(|_| ())
    });
}

/// GenericHandler.onInteract (PlayerInteractEvent.RightClickItem), on the server: binds an unbound bindable item
/// to the player (or brings the owner's name up to date), and raises the player's network's orb tier to a held
/// orb's.
pub fn on_right_click(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let Some(p) = host.player(player) else { return };
    if p.is_fake(host).unwrap_or(false) {
        return;
    }
    let Some(stack) = held(host, player, hand) else { return };
    let id = id_of(host, stack.item());
    if is_bindable(&id) {
        let name = p.name(host).unwrap_or_default().to_owned();
        match Binding::of(&stack) {
            // IBindable.onBind is true for these items; ItemBindEvent is not cancelled by anything here.
            None => edit_held_tag(host, player, hand, |tag| Binding { owner: player, name }.write_into(tag)),
            Some(b) if b.owner == player && b.name != name => {
                edit_held_tag(host, player, hand, |tag| Binding { owner: player, name }.write_into(tag))
            }
            Some(_) => {}
        }
    }
    if let Some(orb) = orb(&id) {
        with_networks(|n| {
            let network = n.get(player);
            if orb.tier > network.orb_tier {
                network.orb_tier = orb.tier;
            }
        });
    }
}

/// SoulTicket.item(stack, world, entity, amount): `item|<id>|<dimension>|<entity uuid>`.
pub fn item_ticket(host: &dyn Host, item: ItemKey, player: u128, amount: i32) -> Ticket {
    let dimension = host.dimension().to_owned();
    Ticket::new(format!("item|{}|{dimension}|{}", id_of(host, item), crate::network::uuid_string(player)), amount)
}

/// SoulNetwork.hurtPlayer: `hits` hits of 1 `bloodmagic:sacrifice` damage, none in creative.
pub fn hurt_player(host: &mut dyn ServerHost, player: PlayerRef, hits: i32) {
    if hits <= 0 || player.is_creative(host).unwrap_or(false) {
        return;
    }
    let entity = player.entity();
    for _ in 0..hits {
        let _ = entity.set_invulnerable_time(host, 0);
        let _ = entity.hurt(host, "bloodmagic:sacrifice", 1.0, None, None);
    }
}

/// The pitch Java gives the fire-extinguish sound: 2.6 + (nextFloat - nextFloat) * 0.8.
pub fn hiss_pitch() -> f32 {
    2.6 + (next_float() - next_float()) * 0.8
}

/// ItemBloodOrb.use, on the server.
pub fn use_orb(host: &mut dyn ServerHost, player: u128, hand: Hand, orb: Orb) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(host)?;
    let at = p.entity().position(host)?;
    level.play_sound(host, "minecraft:block.fire.extinguish", at, SoundSource::Blocks, 0.5, hiss_pitch(), None);
    if p.is_fake(host).unwrap_or(false) {
        return None;
    }
    let stack = held(host, player, hand)?;
    let binding = Binding::of(&stack)?;
    let ticket = item_ticket(host, stack.item(), player, 200);
    with_networks(|n| {
        let network = n.get(binding.owner);
        if binding.owner == player {
            network.orb_tier = orb.tier;
        }
        network.add(ticket, orb.capacity);
    });
    let _ = p.entity().set_invulnerable_time(host, 0);
    // ownerNetwork.hurtPlayer(player, 200): whoever uses it pays, whatever the network holds.
    hurt_player(host, p, crate::network::hurt_hits(200.0));
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orb_numbers_are_javas() {
        assert_eq!(orb("bloodmagic:weakbloodorb").map(|o| (o.capacity, o.fill_rate)), Some((5000, 2)));
        assert_eq!(orb("bloodmagic:archmagebloodorb").map(|o| o.tier), Some(5));
    }

    #[test]
    fn ingredient_tiers() {
        assert_eq!(orbs_down_to(4), vec!["bloodmagic:archmagebloodorb", "bloodmagic:masterbloodorb"]);
        assert_eq!(orbs_down_to(1).len(), 5);
    }

    #[test]
    fn bindings_round_trip() {
        let b = Binding { owner: 0xdead_beef_0000_0001_8000_0000_0000_0002, name: "Alex".into() };
        let mut tag = Compound::new();
        b.write_into(&mut tag);
        assert_eq!(Binding::from_tag(&tag), Some(b));
        assert_eq!(Binding::from_tag(&Compound::new()), None);
    }
}
