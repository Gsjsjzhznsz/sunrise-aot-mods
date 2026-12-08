//! fast_totem
//!
//! - Shift + left click a Totem of Undying in an open inventory screen: it goes to the
//!   offhand (swapping with what is there).
//! - While a totem is in the offhand, nothing else can be put there with the mouse:
//!   every click on the offhand slot is cancelled, except shift + left click, which
//!   lets vanilla quick-move the totem back into the inventory.
//!
//! How it works:
//! `screen_mouse_button_pressed_pre` only gets a read-only host, so it can't send the
//! swap itself: it finds the slot under the mouse, remembers it and cancels vanilla's
//! click. `client_tick_pre` gets a mutable host and sends the swap-with-offhand click.
use std::sync::Mutex;

use mod_api::item::menu::{MenuClick, SwapWith};
#[allow(unused_imports)]
use mod_api::prelude::*;
use mod_api::{
    self, ClientHost, ClientTickPreEvent, Flow, Hooks, Identifier, ItemStack,
    ScreenMouseButtonPressedPreEvent,
};

/// GLFW modifier bits: shift 1, control 2, alt 4, super 8.
const SHIFT: u32 = 1;
const ALL_MODIFIERS: u32 = 0b1111;
/// Slot numbering of the player inventory menu: the offhand is slot 45.
const OFFHAND_SLOT: usize = 45;

#[derive(Default)]
struct Mod {
    /// The menu slot of the totem to move, set by the click, taken by the next tick.
    pending: Mutex<Option<usize>>,
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let Some(menu) = host.local_player().and_then(|p| p.container_menu(host)) else {
            return Flow::Continue;
        };
        let Some(boxes) = menu.slot_boxes(host) else {
            return Flow::Continue;
        };
        let Some(slot) = slot_at(&boxes, event.screen.mouse) else {
            return Flow::Continue;
        };

        // Left button (0) with shift and no other modifier.
        let shift_left = event.button == 0 && event.modifiers & ALL_MODIFIERS == SHIFT;
        let has_offhand_slot = boxes.len() > OFFHAND_SLOT;
        let offhand_has_totem = has_offhand_slot
            && menu
                .slot(host, OFFHAND_SLOT)
                .flatten()
                .is_some_and(|s| is_totem(host, &s));

        // Click on the offhand slot while it holds a totem: only shift + left click
        // (vanilla quick move out of the offhand) gets through.
        if has_offhand_slot && slot == OFFHAND_SLOT {
            if offhand_has_totem && !shift_left {
                event.cancelled = true;
            }
            return Flow::Continue;
        }

        // Offhand already holds a totem, or it is not a shift + left click: vanilla.
        if !shift_left || offhand_has_totem {
            return Flow::Continue;
        }

        let totem_here = menu
            .slot(host, slot)
            .flatten()
            .is_some_and(|s| is_totem(host, &s));
        if totem_here {
            if let Ok(mut pending) = self.pending.lock() {
                *pending = Some(slot);
            }
            // Stop vanilla's shift-click (quick move) from also running.
            event.cancelled = true;
        }
        Flow::Continue
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let Some(slot) = self.pending.lock().ok().and_then(|mut p| p.take()) else {
            return;
        };
        let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host)) else {
            return;
        };
        let _ = menu.click(
            host,
            &[MenuClick::Swap {
                slot,
                with: SwapWith::Offhand,
            }],
        );
    }
}

/// Whether the stack is a Totem of Undying. The item's identity is asked of the game.
fn is_totem(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    let Ok(id) = Identifier::from_parts("minecraft", "totem_of_undying") else {
        return false;
    };
    host.item_key(&id).is_some_and(|key| stack.item() == key)
}

/// Index of the slot rectangle (`[x, y, width, height]`, GUI pixels) holding the point.
fn slot_at(boxes: &[Option<[f32; 4]>], mouse: [f32; 2]) -> Option<usize> {
    boxes.iter().position(|b| {
        b.is_some_and(|[x, y, w, h]| {
            mouse[0] >= x && mouse[0] < x + w && mouse[1] >= y && mouse[1] < y + h
        })
    })
}

// `cargo test` runs this without the game.
#[cfg(test)]
mod tests {
    use super::slot_at;

    #[test]
    fn finds_the_slot_under_the_mouse() {
        let boxes = [None, Some([10.0, 10.0, 16.0, 16.0]), Some([30.0, 10.0, 16.0, 16.0])];
        assert_eq!(slot_at(&boxes, [12.0, 12.0]), Some(1));
        assert_eq!(slot_at(&boxes, [31.0, 25.0]), Some(2));
        assert_eq!(slot_at(&boxes, [26.0, 12.0]), None);
        assert_eq!(slot_at(&boxes, [0.0, 0.0]), None);
    }
}
