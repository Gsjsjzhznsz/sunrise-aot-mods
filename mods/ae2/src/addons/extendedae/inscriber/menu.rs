//! The inscriber's menu on the server (`ContainerExInscriber`): slot rules and the toolbar's buttons.

use super::logic::{self, Part, Settings, Thread};
use super::{EX_INSCRIBER_MENU, host};
use crate::api::machines::{InscriberSlot, inscriber_accepts};
use crate::api::menu::rate_ok;
use mod_api::*;

pub(super) struct ExInscriber;

/// A slot's rule: whether the item may go there (`accepts` is AE2's filter for the slot's part; a card slot takes a
/// speed card), and the most of it the slot takes.
pub(super) fn slot_rule(slot: usize, item_is_speed_card: bool, settings: &Settings, accepts: impl FnOnce(Part) -> bool) -> (bool, Option<u32>) {
    match logic::part_of(slot) {
        Some((_, Part::Output)) => (false, None),
        Some((_, part)) => (accepts(part), Some(settings.stack_size)),
        None => (item_is_speed_card, Some(1)),
    }
}

#[mod_api::sunrise_part]
impl MenuPart for ExInscriber {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if matches!(event.id, logic::BTN_SEPARATE | logic::BTN_EXPORT | logic::BTN_STACK) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        if !rate_ok(event.context.player) {
            return;
        }
        let Some((nbt, handle)) = event.subject.with_view(|v| (v.nbt().clone(), v.handle())) else { return };
        let mut settings = Settings::from_nbt(&nbt);
        if !settings.press(event.context.id) {
            return;
        }
        let threads: [Thread; logic::THREADS] = std::array::from_fn(|t| Thread::from_nbt(&nbt, t));
        let data = logic::data_slots(&threads, &settings);
        event.subject.with_view(|mut v| {
            host::write_settings(&mut v, &settings);
            v.set_data_slots(&data);
        });
        let host = event.subject.host();
        let _ = handle.set_changed(host);
        let _ = handle.sync(host);
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.menu != EX_INSCRIBER_MENU {
            return;
        }
        let settings = event
            .context
            .pos
            .and_then(|pos| host.block_entity(host.level(host.dimension())?, pos)?.data(host))
            .map_or_else(Settings::default, |nbt| Settings::from_nbt(&nbt));
        let is_card = host::id_of(host, event.stack).as_deref() == Some(logic::SPEED_CARD);
        let accepts = |part: Part| {
            let Some((thread, _)) = logic::part_of(event.slot) else { return false };
            let kind = match part {
                Part::Top => InscriberSlot::Top,
                Part::Bottom => InscriberSlot::Bottom,
                Part::Middle => InscriberSlot::Middle,
                Part::Output => return false,
            };
            let held = |p: Part| event.context.slot(MenuContainer::Main, logic::slot(thread, p));
            let (top, middle, bottom) = (held(Part::Top), held(Part::Middle), held(Part::Bottom));
            inscriber_accepts(host, kind, event.stack, [top.as_ref(), middle.as_ref(), bottom.as_ref()])
        };
        let (place, most) = slot_rule(event.slot, is_card, &settings, accepts);
        event.may_place &= place;
        if let Some(most) = most {
            event.max_stack = event.max_stack.min(most);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_follow_the_filter_and_the_stack_size() {
        let big = Settings::default();
        let small = Settings { stack_size: 1, ..big };
        for slot in [0, 1, 2, 4, 9, 14] {
            assert_eq!(slot_rule(slot, false, &big, |_| true), (true, Some(64)), "slot {slot}");
            assert_eq!(slot_rule(slot, false, &small, |_| true), (true, Some(1)), "slot {slot}");
            assert_eq!(slot_rule(slot, true, &big, |_| false), (false, Some(64)), "slot {slot}");
        }
    }

    #[test]
    fn the_filter_is_asked_for_the_slots_own_part() {
        let asked = std::cell::RefCell::new(Vec::new());
        for slot in [0, 1, 2, 5, 10] {
            slot_rule(slot, false, &Settings::default(), |part| {
                asked.borrow_mut().push(part);
                true
            });
        }
        assert_eq!(*asked.borrow(), [Part::Top, Part::Bottom, Part::Middle, Part::Bottom, Part::Middle]);
    }

    #[test]
    fn outputs_take_nothing() {
        for slot in [3, 7, 11, 15] {
            assert_eq!(slot_rule(slot, true, &Settings::default(), |_| true), (false, None));
        }
    }

    #[test]
    fn cards_take_one_speed_card_a_slot() {
        for slot in 16..20 {
            assert_eq!(slot_rule(slot, true, &Settings::default(), |_| false), (true, Some(1)));
            assert_eq!(slot_rule(slot, false, &Settings::default(), |_| true), (false, Some(1)));
        }
    }
}
