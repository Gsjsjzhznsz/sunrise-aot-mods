//! `ElevatorScreen`, `FacingControllerWrapper` and `FacingButton`: the options, drawn and clicked on the client; the
//! server acts on the button ids (`logic::menu_button`).

use crate::logic::{BUTTON_ARROW, BUTTON_DIRECTIONAL, BUTTON_FACING, BUTTON_RESET, FACINGS};
use mod_api::prelude::*;
use mod_api::*;

const FACING_ORIGIN: [f32; 2] = [120.0, 20.0];
const CHECK_DIRECTIONAL: [f32; 2] = [8.0, 25.0];
const CHECK_ARROW: [f32; 2] = [8.0, 50.0];
const RESET: [f32; 4] = [8.0, 75.0, 110.0, 20.0];
const CHECK_SIZE: f32 = 17.0;

/// The options screen for one opening: its layout, drawn and clicked with the pointer the window reports.
pub(crate) fn create(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    Some(
        MenuScreen::new(layout())
            .with_draw(|host, frame, ctx| draw(host, ctx, frame.origin, frame.at))
            .with_click(|host, frame, right| if right { None } else { click(host, frame.at) }),
    )
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: 200.0,
        height: 100.0,
        slots: vec![None],
        // ElevatorContainer has no player slots: Horizon's are put out of sight and out of reach.
        inventory_y: -100_000.0,
        inventory_x: -100_000.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn lang(host: &dyn ClientHost, key: &str, english: &str) -> String {
    host.translate(key).unwrap_or_else(|| english.to_owned())
}

/// The player's facing's place in `Collections.rotate(slots, playerFacing.get2DDataValue())`.
fn facing_rects(host: &dyn ClientHost) -> [[f32; 4]; 4] {
    let yaw = host.local_player().and_then(|p| p.entity().rotation(host)).map_or(0.0, |r| r[0]);
    let turn = ((yaw / 90.0 + 0.5).floor() as i32 & 3) as usize;
    let slots = [[20.0, 0.0], [40.0, 20.0], [20.0, 40.0], [0.0, 20.0]];
    std::array::from_fn(|i| {
        let [x, y]: [f32; 2] = slots[(i + 4 - turn) % 4];
        [FACING_ORIGIN[0] + x, FACING_ORIGIN[1] + y, 20.0, 20.0]
    })
}

fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

fn check_rect(at: [f32; 2], width: f32) -> [f32; 4] {
    // Checkbox.builder: its box and its message are one widget.
    [at[0], at[1], CHECK_SIZE + 4.0 + width, CHECK_SIZE]
}

pub(crate) struct Viewed {
    directional: bool,
    arrow: bool,
    facing: String,
    camo: bool,
}

fn viewed(host: &dyn ClientHost) -> Option<Viewed> {
    let pos = host.screen_pos()?;
    let level = host.level(host.dimension())?;
    let prop = |key: &str| level.block_property(host, pos, key);
    Some(Viewed {
        directional: prop("directional") == Some("true"),
        arrow: prop("show_arrow") != Some("false"),
        facing: prop("facing").unwrap_or("north").to_owned(),
        camo: prop("camo") == Some("true"),
    })
}

fn draw_check(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], label: &str, selected: bool, mouse: [f32; 2]) {
    let hover = inside(check_rect(at, draw.text_width(label)), mouse);
    let sprite = match (selected, hover) {
        (true, true) => "widget/checkbox_selected_highlighted",
        (true, false) => "widget/checkbox_selected",
        (false, true) => "widget/checkbox_highlighted",
        (false, false) => "widget/checkbox",
    };
    let (x, y) = (origin[0] + at[0], origin[1] + at[1]);
    draw.sprite(sprite, [0.0, 0.0, CHECK_SIZE, CHECK_SIZE], [x, y, CHECK_SIZE, CHECK_SIZE], None);
    draw.text(label, [x + CHECK_SIZE + 4.0, y + 4.0], 0xFFE0_E0E0, true);
}

fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, origin: [f32; 2], mouse: [f32; 2]) {
    let [ox, oy] = origin;
    draw.sprite("elevatorid:gui/elevator_gui", [0.0, 0.0, 200.0, 100.0], [ox, oy, 200.0, 100.0], None);
    draw.text(&lang(host, "screen.elevatorid.elevator", "Elevator Options"), [ox + 8.0, oy + 8.0], 0xFFE0_E0E0, true);
    let Some(v) = viewed(host) else { return };
    let directional = lang(host, "screen.elevatorid.elevator.directional", "Directional");
    draw_check(draw, origin, CHECK_DIRECTIONAL, &directional, v.directional, mouse);
    if v.directional {
        let hide = lang(host, "screen.elevatorid.elevator.hide_arrow", "Hide arrow");
        draw_check(draw, origin, CHECK_ARROW, &hide, !v.arrow, mouse);
        let english = ["S", "W", "N", "E"];
        for (i, rect) in facing_rects(host).into_iter().enumerate() {
            let active = FACINGS[i] != v.facing;
            let (x, y) = (ox + rect[0], oy + rect[1]);
            if active && inside(rect, mouse) {
                draw.fill([x, y, rect[2], rect[3]], 0x80FF_FFFF);
            }
            let label = lang(host, &format!("screen.elevatorid.elevator.directional_{}", FACINGS[i]), english[i]);
            let w = draw.text_width(&label);
            let colour = if active { 0xFFE0_E0E0 } else { 0xFF00_FF00 };
            draw.text(&label, [x + (rect[2] - w) / 2.0, y + (rect[3] - 8.0) / 2.0], colour, true);
        }
    }
    // The Remove camouflage button.
    let hover = inside(RESET, mouse);
    let sprite = match (v.camo, hover) {
        (false, _) => "widget/button_disabled",
        (true, true) => "widget/button_highlighted",
        (true, false) => "widget/button",
    };
    let (x, y) = (ox + RESET[0], oy + RESET[1]);
    draw.gui_nine_slice(sprite, [x, y, RESET[2], RESET[3]], 0xFFFF_FFFF);
    let label = lang(host, "screen.elevatorid.elevator.reset_camo", "Remove camouflage");
    let w = draw.text_width(&label);
    draw.text(&label, [x + (RESET[2] - w) / 2.0, y + 6.0], if v.camo { 0xFFFF_FFFF } else { 0xFFA0_A0A0 }, true);
}

fn click(host: &dyn ClientHost, at: [f32; 2]) -> Option<i32> {
    let v = viewed(host)?;
    let width = |label: String| host.text_width(&Text::literal(label)) as f32;
    let directional = width(lang(host, "screen.elevatorid.elevator.directional", "Directional"));
    let hide = width(lang(host, "screen.elevatorid.elevator.hide_arrow", "Hide arrow"));
    if inside(check_rect(CHECK_DIRECTIONAL, directional), at) {
        return Some(BUTTON_DIRECTIONAL);
    }
    if v.directional && inside(check_rect(CHECK_ARROW, hide), at) {
        return Some(BUTTON_ARROW);
    }
    if v.camo && inside(RESET, at) {
        return Some(BUTTON_RESET);
    }
    if v.directional {
        for (i, rect) in facing_rects(host).into_iter().enumerate() {
            if FACINGS[i] != v.facing && inside(rect, at) {
                return Some(BUTTON_FACING + i as i32);
            }
        }
    }
    None
}
