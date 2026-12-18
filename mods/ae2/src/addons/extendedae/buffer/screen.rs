//! Upstream `GuiIngredientBuffer` over `ingredient_buffer.json`: the 36 stored stacks, read from the block's synced data.

use super::handler::item_stack;
use super::menu::Press;
use super::slots::{self, Kind, SLOTS, Stored};
use crate::api::menu::{draw_key, key_name, translate};
use crate::api::storage::key_of_stack;
use crate::api::{AeKey, AmountFormat, Pos};
use mod_api::*;

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 192.0;
const TEXT: u32 = 0xFF40_4040;
const FIRST: [f32; 2] = [8.0, 21.0];

fn position(slot: usize) -> [f32; 2] {
    [FIRST[0] + 18.0 * (slot % 9) as f32, FIRST[1] + 18.0 * (slot / 9) as f32]
}

fn under(at: [f32; 2]) -> Option<usize> {
    (0..SLOTS).find(|&slot| {
        let [x, y] = position(slot);
        at[0] >= x && at[0] < x + 16.0 && at[1] >= y && at[1] < y + 16.0
    })
}

fn contents(host: &dyn ClientHost, pos: Pos) -> Option<slots::Slots> {
    let level = host.level(host.dimension())?;
    Some(slots::read(&host.block_entity(level, pos)?.data(host)?))
}

fn key(host: &dyn ClientHost, stored: &Stored) -> Option<AeKey> {
    match stored.what.kind {
        Kind::Item => item_stack(&stored.what, 1).map(|s| key_of_stack(host, &s)),
        Kind::Fluid => Some(AeKey::fluid(&stored.what.id, "")),
    }
}

fn label(key: &AeKey, stored: &Stored) -> Option<String> {
    let shown = stored.what.kind == Kind::Fluid || stored.amount > 1;
    shown.then(|| key.format_amount(i64::from(stored.amount), AmountFormat::SlotLargeFont))
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, pos: Pos, o: [f32; 2]) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("extendedae:gui/ingredient_buffer", [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    d.text(&translate(host, "gui.expatternprovider.ingredient_buffer", "ME Ingredient Buffer"), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    let Some(all) = contents(host, pos) else { return };
    for (slot, stored) in all.iter().enumerate() {
        let Some(stored) = stored else { continue };
        let Some(key) = key(host, stored) else { continue };
        draw_key(host, d, &key, point(position(slot)), label(&key, stored).as_deref());
    }
}

fn tooltip(host: &dyn ClientHost, pos: Pos, at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let Some(stored) = under(at).and_then(|slot| contents(host, pos)?[slot].clone()) else { return };
    let Some(key) = key(host, &stored) else { return };
    lines.push((Text::literal(key_name(host, &key)), 0xFFFF_FFFF));
    let amount = key.format_amount(i64::from(stored.amount), AmountFormat::Full);
    lines.push((Text::literal(amount), 0xFFAA_AAAA));
}

fn shift_down(host: &dyn ClientHost) -> bool {
    host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift")
}

pub(super) fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let pos = open.pos?;
    Some(
        MenuScreen::new(layout())
            .with_draw(move |host, frame, d| draw(host, d, pos, frame.origin))
            .with_click(|host, frame, right| under(frame.at).map(|slot| Press { slot, right, shift: shift_down(host) }.id()))
            .with_tooltip(move |host, frame, slot, lines| {
                if slot.is_none() {
                    tooltip(host, pos, frame.at, lines);
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_36_slots_sit_in_four_rows_of_nine_from_8_21() {
        assert_eq!(position(0), [8.0, 21.0]);
        assert_eq!(position(8), [152.0, 21.0]);
        assert_eq!(position(35), [152.0, 75.0]);
        assert_eq!(under([8.0, 21.0]), Some(0));
        assert_eq!(under([167.0, 90.0]), Some(35));
        assert_eq!(under([25.0, 21.0]), None);
        assert_eq!(under([8.0, 110.0]), None);
    }
}
