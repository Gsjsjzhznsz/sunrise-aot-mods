//! The Sigil of Holding (milestone 3): ItemSigilHolding, ContainerHolding and ScreenHolding, the holding packet
//! (SigilHoldingPacket) and its keys.
//!
//! It carries up to five sigils (`Items`, ContainerHelper's list with a `Slot` byte, and `currentSigil`). Used, used
//! on a block or ticking in the inventory, it acts as the selected sigil does, when that one is bound; each of its
//! sigils ticks as if carried. The Open Sigil of Holding key (unbound by default, as Java's) opens its menu with the
//! main-hand one: five slots that take only sigils, the hand's slot locked. Sneak-scrolling, or the two cycle keys,
//! picks the next or previous sigil that is there (an empty slot is skipped), told to the server.
//!
//! The inner sigil runs over an owned copy of its stack: while it does, `orbs::held` and the place edits answer that
//! copy (`orbs::with_inner`), and what it became is written back. Its HUD (ElementHolding) is in `hud.rs`.

use crate::orbs::{self, Inner};
use crate::sigils::Sigil;
use crate::util::*;
use mod_api::*;
use std::sync::Mutex;

pub const HOLDING: &str = "bloodmagic:sigilofholding";
pub const MENU: &str = "bloodmagic:holding";
pub const CHANNEL: &str = "bloodmagic:holding";
const SIZE: usize = 5;
const GUI: &str = "bloodmagic:gui/sigilholding";
/// The keys (KeyBindings): id, label.
pub const KEYS: [(&str, &str); 3] = [
    ("open_holding", "bloodmagic.keybind.open_holding"),
    ("cycle_holding_pos", "bloodmagic.keybind.cycle_holding_pos"),
    ("cycle_holding_neg", "bloodmagic.keybind.cycle_holding_neg"),
];

/// getCurrentItemOrdinal: `currentSigil` clamped to 0..4 (5, the empty tag's, reads as 4).
pub fn current(tag: &Compound) -> usize {
    if !tag.contains_key(&java("currentSigil")) {
        return SIZE - 1;
    }
    usize::try_from(get_i(tag, "currentSigil").clamp(0, SIZE as i32 - 1)).unwrap_or(0)
}

/// getInternalInventory: the five stacks.
pub fn inventory(host: &dyn Host, tag: &Compound) -> [Option<ItemStack>; SIZE] {
    let mut out: [Option<ItemStack>; SIZE] = Default::default();
    if let Some(Tag::List(items)) = tag.get(&java("Items")) {
        for item in items {
            let Tag::Compound(c) = item else { continue };
            let Some(Tag::Byte(slot)) = c.get(&java("Slot")) else { continue };
            if let Some(cell) = usize::try_from(*slot).ok().and_then(|i| out.get_mut(i)) {
                *cell = ItemStack::from_nbt(host, c);
            }
        }
    }
    out
}

/// saveInventory (ContainerHelper.saveAllItems: the non-empty ones, with their slot).
pub fn write_inventory(host: &dyn Host, tag: &mut Compound, inv: &[Option<ItemStack>; SIZE]) {
    let mut list = Vec::new();
    for (i, stack) in inv.iter().enumerate() {
        let Some(mut c) = stack.as_ref().and_then(|s| s.to_nbt(host)) else { continue };
        c.insert(java("Slot"), Tag::Byte(i as i8));
        list.push(Tag::Compound(c));
    }
    tag.insert(java("Items"), Tag::List(list));
}

/// cycleToNextSigil(stack, ±120): the next (scrolling down) or previous sigil that is there.
pub fn cycle(tag: &mut Compound, filled: [bool; SIZE], down: bool) {
    let now = current(tag);
    if !filled[now] {
        return;
    }
    let mut i = now;
    loop {
        // next/prev; Java's prev wraps to 5, which getItemStackInSlot reads as slot 4.
        i = if down { (i + 1) % SIZE } else if i == 0 { SIZE - 1 } else { i - 1 };
        if filled[i] {
            break;
        }
    }
    set_i(tag, "currentSigil", i as i32);
}

fn sigil_of(host: &dyn Host, stack: &ItemStack) -> Option<(Sigil, i32)> {
    let id = id_of(host, stack.item());
    crate::sigils::SIGILS.iter().find(|(s, _, _)| *s == id).map(|&(_, kind, cost)| (kind, cost))
}

/// The `Items` list for `inv`.
fn items_tag(host: &dyn Host, inv: &[Option<ItemStack>; SIZE]) -> Tag {
    let mut tag = Compound::new();
    write_inventory(host, &mut tag, inv);
    tag.remove(&java("Items")).unwrap_or(Tag::List(Vec::new()))
}

/// ItemSigilHolding.use.
pub fn use_holding(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if p.is_fake(&*host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    with_selected_saved(host, player, hand, |host, kind, cost| crate::sigils::use_sigil(host, player, hand, kind, cost))
}

/// ItemSigilHolding.useOn: the selected sigil's own (the Green Grove's bone meal, the Teleposition Sigil's link).
pub fn use_on(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if p.is_fake(&*host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    with_selected_saved(host, player, hand, |host, kind, _| match kind {
        Sigil::GreenGrove => crate::sigils::green_grove_use_on(host, player, hand, pos),
        Sigil::Teleposition => crate::teleposer::link_use_on(host, player, hand, pos, true),
        _ => None,
    })
}

fn with_selected_saved<R>(host: &mut dyn ServerHost, player: u128, hand: Hand, act: impl FnOnce(&mut dyn ServerHost, Sigil, i32) -> Option<R>) -> Option<R> {
    let holding = orbs::held(host, player, hand)?;
    let tag = custom_data(&holding);
    let mut inv = inventory(&*host, &tag);
    let slot = current(&tag);
    let inner = inv[slot].clone()?;
    orbs::Binding::of(&inner)?;
    let (kind, cost) = sigil_of(&*host, &inner)?;
    let (result, after) = orbs::with_inner(Inner::Hand(player, hand), inner, || act(host, kind, cost));
    inv[slot] = Some(after);
    let items = items_tag(&*host, &inv);
    orbs::edit_held_tag(host, player, hand, |t| {
        t.insert(java("Items"), items);
    });
    result
}

/// tickInternalInventory: each bound sigil inside ticks as if carried where the holding sigil is.
pub fn inventory_tick(host: &mut dyn ServerHost, place: &ItemPlace) {
    let Some(holding) = place.with_stack(host, |s| s.project()).flatten() else { return };
    let tag = custom_data(&holding);
    if !tag.contains_key(&java("Items")) {
        return;
    }
    let Some(player) = host.players().acting_player().and_then(|p| p.entity().uuid(host)) else { return };
    let mut inv = inventory(&*host, &tag);
    let mut changed = false;
    for cell in inv.iter_mut() {
        let Some(inner) = cell.clone() else { continue };
        if orbs::Binding::of(&inner).is_none() {
            continue;
        }
        let Some((kind, _)) = sigil_of(&*host, &inner) else { continue };
        let before = inner.clone();
        let ((), after) = orbs::with_inner(Inner::Place(place as *const ItemPlace), inner, || {
            crate::sigils::inner_tick(host, player, place, kind);
        });
        if after != before {
            *cell = Some(after);
            changed = true;
        }
    }
    if changed {
        let items = items_tag(&*host, &inv);
        orbs::edit_place_tag(host, place, |t| {
            t.insert(java("Items"), items);
        });
    }
}

/// The holding sigil's tooltip lines after the sigil's own (ItemSigilHolding.appendHoverText).
pub fn tooltip(host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<Text>) {
    let key = Text::translate("key.bloodmagic.open_holding", Vec::new());
    lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.sigil.holding.press", vec![key])));
    let Some(tag) = stack.get(&CustomData) else { return };
    let inv = inventory(host, &tag);
    let now = current(&tag);
    for (i, s) in inv.iter().enumerate() {
        let Some(s) = s else { continue };
        let mut name = Text::translate(format!("item.{}", id_of(host, s.item()).replace(':', ".")), Vec::new());
        if i == now {
            name.style.italic = Some(true);
            name.style.underlined = Some(true);
        }
        lines.push(Text::translate("tooltip.bloodmagic.sigil.holding.sigilInSlot", vec![Text::literal((i + 1).to_string()), name]));
    }
}

// ---- The menu.

/// onKeyPressed(OPEN_HOLDING): the menu of the main-hand holding sigil.
fn open(host: &mut dyn ServerHost, player: u128) {
    let Some(p) = host.player(player) else { return };
    let Some(stack) = orbs::held(host, player, Hand::Main) else { return };
    if id_of(&*host, stack.item()) != HOLDING {
        return;
    }
    let Some(menu) = host.menu_keys().into_iter().find(|&k| k.id(&*host).is_some_and(|id| id == MENU)) else { return };
    let mut request = ModMenuOpen::new(menu, Text::literal("Sigil of Holding"));
    request.opening_hand = Some(Hand::Main);
    let _ = p.open_mod_menu(host, request);
}

/// player_container_open for the holding menu: its slots filled from the hand's sigil.
pub fn opened(host: &mut dyn ServerHost, player: u128, menu: MenuRef) {
    let Some(stack) = orbs::held(host, player, Hand::Main) else { return };
    let inv = inventory(&*host, &custom_data(&stack));
    let _ = host.transaction(|host, tx| {
        for (slot, s) in inv.iter().enumerate() {
            if let Some(s) = s {
                let _ = ItemPlace::MenuSlot { menu, slot }.insert(host, tx, &ItemResource::of(s), s.count());
            }
        }
        Ok::<(), ()>(())
    });
}

/// menu_removed: what the five slots hold goes back into the hand's sigil.
pub fn closed(host: &mut dyn ServerHost, player: u128, hand: Hand, slots: &[Option<ItemStack>]) {
    let Some(stack) = orbs::held(host, player, hand) else { return };
    if id_of(&*host, stack.item()) != HOLDING {
        return;
    }
    let mut inv: [Option<ItemStack>; SIZE] = Default::default();
    for (cell, s) in inv.iter_mut().zip(slots) {
        *cell = s.clone();
    }
    let items = items_tag(&*host, &inv);
    orbs::edit_held_tag(host, player, hand, |t| {
        t.insert(java("Items"), items);
    });
}

/// SlotHolding.mayPlace: a sigil, not a holding one; the locked hand slot (SlotDisabled) takes no click.
pub fn may_place(host: &dyn Host, stack: &ItemStack) -> bool {
    let id = id_of(host, stack.item());
    id != HOLDING && crate::sigils::SIGILS.iter().any(|(s, _, _)| *s == id)
}

/// ScreenHolding: 176 x 121, the five slots from (8, 17) 36 apart, the inventory from (8, 41), the selected slot's
/// frame from the texture's (0, 123).
pub fn screen(host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    let selected = host
        .local_player()
        .and_then(|p| {
            let slot = p.selected_slot(host)? as u32;
            p.with_inventory(host, |view| view.get(slot).and_then(|s| s.project()))
        })
        .flatten()
        .map_or(0, |s| current(&custom_data(&s)));
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 121.0,
        slots: (0..SIZE).map(|i| Some(ScreenSlot { position: [8.0 + 36.0 * i as f32, 17.0], no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: 41.0,
        title_label: Some([53.0, 4.0]),
        inventory_label: None,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(MenuScreen::new(layout).with_draw(move |_host, frame, draw| {
        let o = frame.origin;
        draw.sprite(GUI, [0.0, 0.0, 176.0, 121.0], [o[0], o[1], 176.0, 121.0], None);
        draw.sprite(GUI, [0.0, 123.0, 24.0, 24.0], [o[0] + 4.0 + 36.0 * selected as f32, o[1] + 13.0, 24.0, 24.0], None);
    }))
}

// ---- The keys and the scroll wheel (client), applied on the server.

static INBOX: Mutex<Vec<(u128, u8)>> = Mutex::new(Vec::new());

/// The payload: 0 open, 1 next (scroll down / cycle -), 2 previous (scroll up / cycle +).
pub fn from_client(player: u128, data: &[u8]) {
    let [b] = data else { return };
    if *b > 2 {
        return;
    }
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    if inbox.iter().filter(|(p, _)| *p == player).count() < 16 {
        inbox.push((player, *b));
    }
}

/// The player's tick: the waiting key presses and scrolls (a payload handler can't edit the hand).
pub fn player_tick(host: &mut dyn ServerHost, player: u128) {
    let mine: Vec<u8> = {
        let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine = Vec::new();
        inbox.retain(|(p, b)| {
            if *p == player {
                mine.push(*b);
                false
            } else {
                true
            }
        });
        mine
    };
    for b in mine {
        if b == 0 {
            open(host, player);
            continue;
        }
        let Some(stack) = orbs::held(host, player, Hand::Main) else { continue };
        if id_of(&*host, stack.item()) != HOLDING {
            continue;
        }
        let inv = inventory(&*host, &custom_data(&stack));
        let filled = std::array::from_fn(|i| inv[i].is_some());
        orbs::edit_held_tag(host, player, Hand::Main, |t| cycle(t, filled, b == 1));
    }
}

fn holding_in_main(host: &dyn ClientHost) -> bool {
    host.local_player()
        .and_then(|p| {
            let slot = p.selected_slot(host)? as u32;
            p.with_inventory(host, |view| view.get(slot).is_some_and(|s| id_of(host, s.item()) == HOLDING))
        })
        .unwrap_or(false)
}

fn send(host: &mut dyn ClientHost, b: u8) {
    let _ = host.send_payload_to_server(&PayloadId(CHANNEL.to_owned()), PayloadBytes(vec![b]));
}

/// The client tick: the three keys.
pub fn client_tick(host: &mut dyn ClientHost) {
    for (i, (id, _)) in KEYS.iter().enumerate() {
        let clicked = host.mod_key_mapping("bloodmagic", id).is_ok_and(|m| m.consume_click(host).unwrap_or(false));
        if clicked && holding_in_main(&*host) {
            // open, cycle + (previous), cycle - (next).
            send(host, [0, 2, 1][i]);
        }
    }
}

/// ClientEvents.onMouseEvent: a sneaking scroll with the holding sigil in hand cycles it instead.
pub fn scrolled(host: &mut dyn ClientHost, delta: f64) -> bool {
    let sneaking = host.local_player().is_some_and(|p| p.entity().is_shift_key_down(&*host).unwrap_or(false));
    if delta == 0.0 || !sneaking || !holding_in_main(&*host) {
        return false;
    }
    send(host, if delta > 0.0 { 2 } else { 1 });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_defaults_to_the_last() {
        let mut tag = Compound::new();
        assert_eq!(current(&tag), 4);
        set_i(&mut tag, "currentSigil", 7);
        assert_eq!(current(&tag), 4);
        set_i(&mut tag, "currentSigil", 1);
        assert_eq!(current(&tag), 1);
    }

    #[test]
    fn cycling_skips_empty_slots() {
        let inv = [true, false, true, false, false];
        let mut tag = Compound::new();
        set_i(&mut tag, "currentSigil", 0);
        cycle(&mut tag, inv, true);
        assert_eq!(current(&tag), 2);
        cycle(&mut tag, inv, true);
        assert_eq!(current(&tag), 0);
        cycle(&mut tag, inv, false);
        assert_eq!(current(&tag), 2);
    }
}
