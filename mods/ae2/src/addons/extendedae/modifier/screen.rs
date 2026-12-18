//! Upstream `GuiPatternModifier` over `pattern_modifier.json`: three pages with their own backgrounds and buttons.

use super::actions::Action;
use super::menu::set_client;
use super::{BLANKS, Button, CLONE, CLONE_PAGE, MENU, MULTIPLY_PAGE, PAGES, PATTERNS, REPLACE, REPLACE_PAGE, SLOTS, TARGET, WITH, inventory};
use crate::api::menu::{state_button, translate};
use mod_api::*;

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 192.0;
const INVENTORY_Y: f32 = HEIGHT - 82.0;
const TEXT: u32 = 0xFF40_4040;
const LABEL: u32 = 0xFFFF_FFFF;
/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const BACKGROUNDS: [&str; 3] = ["extendedae:gui/pattern_editor_1", "extendedae:gui/pattern_editor_3", "extendedae:gui/pattern_editor_2"];
/// AE2's `Icon.SCHEDULING_DEFAULT` in states.png.
const CHANGE_ICON: [f32; 2] = [0.0, 240.0];
const CHANGE: [f32; 4] = [-20.0, 8.0, 16.0, 16.0];
const CLONE_ARROW: [f32; 4] = [79.0, 35.0, 16.0, 16.0];

#[derive(Clone, Copy)]
struct TextButton {
    page: u8,
    rect: [f32; 4],
    action: Action,
}

const TEXT_BUTTONS: [TextButton; 6] = [
    TextButton { page: MULTIPLY_PAGE, rect: [7.0, 19.0, 23.0, 18.0], action: Action::Multiply(2) },
    TextButton { page: MULTIPLY_PAGE, rect: [37.0, 19.0, 23.0, 18.0], action: Action::Multiply(10) },
    TextButton { page: MULTIPLY_PAGE, rect: [67.0, 19.0, 23.0, 18.0], action: Action::Divide(2) },
    TextButton { page: MULTIPLY_PAGE, rect: [97.0, 19.0, 23.0, 18.0], action: Action::Divide(10) },
    TextButton { page: MULTIPLY_PAGE, rect: [130.0, 19.0, 36.0, 18.0], action: Action::Clear },
    TextButton { page: REPLACE_PAGE, rect: [120.0, 19.0, 46.0, 18.0], action: Action::Replace },
];

fn page_of(data: &[i32]) -> u8 {
    data.first().and_then(|&p| u8::try_from(p).ok()).filter(|&p| p < PAGES).unwrap_or(MULTIPLY_PAGE)
}

fn position(slot: usize) -> [f32; 2] {
    if PATTERNS.contains(&slot) {
        [8.0 + 18.0 * (slot % 9) as f32, 39.0 + 18.0 * (slot / 9) as f32]
    } else if BLANKS.contains(&slot) {
        [53.0 + 18.0 * (slot - BLANKS.start) as f32, 67.0]
    } else {
        match slot {
            TARGET => [58.0, 35.0],
            CLONE => [101.0, 35.0],
            REPLACE => [8.0, 16.0],
            WITH => [62.0, 16.0],
            _ => [0.0, 0.0],
        }
    }
}

fn placed(slot: usize, page: u8) -> Option<[f32; 2]> {
    inventory::shown(slot, page).then(|| position(slot))
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn under(page: u8, at: [f32; 2]) -> Option<Button> {
    if inside(at, CHANGE) {
        return Some(Button::Page);
    }
    if page == CLONE_PAGE && inside(at, CLONE_ARROW) {
        return Some(Button::Act(Action::Clone));
    }
    TEXT_BUTTONS.iter().find(|b| b.page == page && inside(at, b.rect)).map(|b| Button::Act(b.action))
}

fn label(host: &dyn ClientHost, action: Action) -> String {
    match action {
        Action::Multiply(n) => format!("x{n}"),
        Action::Divide(n) => format!("÷{n}"),
        Action::Clear => translate(host, "gui.expatternprovider.pattern_modifier.clear", "Clear"),
        Action::Replace => translate(host, "gui.expatternprovider.pattern_modifier.replace_button", "Replace"),
        Action::Clone => String::new(),
    }
}

/// Upstream gives the replace button no tooltip.
fn hint(host: &dyn ClientHost, button: Button) -> Option<String> {
    let text = |key: &str, fallback: &str| translate(host, &format!("gui.expatternprovider.pattern_modifier.{key}"), fallback);
    Some(match button {
        Button::Page => text("change", "Change Mode"),
        Button::Act(Action::Multiply(n)) => text("multi.desc", "Multiply the input and output amount by %s").replace("%s", &n.to_string()),
        Button::Act(Action::Divide(n)) => text("div.desc", "Divide the input and output amount by %s").replace("%s", &n.to_string()),
        Button::Act(Action::Clear) => text("clear.desc", "Clear all patterns' contents, turn them into blank patterns"),
        Button::Act(Action::Clone) => text("clone.desc", "Clone target pattern"),
        Button::Act(Action::Replace) => return None,
    })
}

fn title(host: &dyn ClientHost, page: u8) -> String {
    let (key, fallback) = match page {
        REPLACE_PAGE => ("replace", "Replace Mode"),
        CLONE_PAGE => ("clone", "Clone Mode"),
        _ => ("multiply", "Multiply Mode"),
    };
    let mode = translate(host, &format!("gui.expatternprovider.pattern_modifier.{key}"), fallback);
    translate(host, "gui.expatternprovider.pattern_modifier", "Pattern Modifier (%s)").replace("%s", &mode)
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, frame: &MenuScreenFrame<'_>, locked: Option<usize>) {
    let page = page_of(frame.data);
    set_client(locked, page);
    for slot in 0..SLOTS {
        if host.set_screen_slot(MENU, slot, placed(slot, page)).is_err() {
            break;
        }
    }
    let o = frame.origin;
    let place = |r: [f32; 4]| [o[0] + r[0], o[1] + r[1], r[2], r[3]];
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite(BACKGROUNDS[usize::from(page)], [0.0, 0.0, WIDTH, HEIGHT], place([0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&title(host, page), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    if page == CLONE_PAGE {
        d.text(&translate(host, "gui.expatternprovider.pattern_modifier.target", "Target Pattern"), point([52.0, 25.0]), TEXT, false);
        d.text(&translate(host, "gui.expatternprovider.pattern_modifier.blank", "Blank Patterns"), point([52.0, 57.0]), TEXT, false);
        d.sprite("ae2:gui/states", [240.0, 240.0, 16.0, 16.0], place(CLONE_ARROW), None);
        d.sprite("extendedae:gui/nicons", [48.0, 0.0, 16.0, 16.0], place(CLONE_ARROW), None);
    }
    for button in TEXT_BUTTONS.iter().filter(|b| b.page == page) {
        let sprite = if inside(frame.at, button.rect) { "widget/button_highlighted" } else { "widget/button" };
        d.gui_nine_slice(sprite, place(button.rect), 0xFFFF_FFFF);
        let text = label(host, button.action);
        let [x, y, w, h] = button.rect;
        let at = point([x + ((w - d.text_width(&text)) / 2.0).floor(), y + (h - 8.0) / 2.0]);
        d.text(&text, at, LABEL, true);
    }
    state_button(d, o, [CHANGE[0], CHANGE[1]], CHANGE_ICON);
    if let Some(i) = locked.filter(|&i| i < 36) {
        let at = if i < 9 { [8.0 + 18.0 * i as f32, INVENTORY_Y + 58.0] } else { [8.0 + 18.0 * (i % 9) as f32, INVENTORY_Y + 18.0 * (i / 9 - 1) as f32] };
        d.fill([o[0] + at[0], o[1] + at[1], 16.0, 16.0], 0x8020_2020);
    }
}

fn click(data: &[i32], at: [f32; 2], right: bool) -> Option<i32> {
    let button = under(page_of(data), at)?;
    if right { Some(CLIENT_ONLY) } else { button.id() }
}

fn layout(page: u8) -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..SLOTS).map(|slot| placed(slot, page).map(|position| ScreenSlot { position, no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: INVENTORY_Y,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

pub(super) fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let locked = <[u8; 4]>::try_from(open.extra).ok().map(|b| u32::from_le_bytes(b) as usize);
    set_client(locked, MULTIPLY_PAGE);
    Some(
        MenuScreen::new(layout(MULTIPLY_PAGE))
            .with_draw(move |host, frame, d| draw(host, d, &frame, locked))
            .with_click(|_host, frame, right| click(frame.data, frame.at, right))
            .with_tooltip(|host, frame, _slot, lines| {
                if lines.is_empty()
                    && let Some(text) = under(page_of(frame.data), frame.at).and_then(|b| hint(host, b))
                {
                    lines.push((Text::literal(text), u32::MAX));
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(r: [f32; 4]) -> [f32; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    #[test]
    fn slots_sit_on_upstreams_positions() {
        assert_eq!(position(0), [8.0, 39.0]);
        assert_eq!(position(26), [152.0, 75.0]);
        assert_eq!(position(TARGET), [58.0, 35.0]);
        assert_eq!(position(31), [107.0, 67.0]);
        assert_eq!(position(CLONE), [101.0, 35.0]);
        assert_eq!([position(REPLACE), position(WITH)], [[8.0, 16.0], [62.0, 16.0]]);
        assert_eq!(layout(2).slots.iter().filter(|s| s.is_some()).count(), 6);
        assert_eq!(layout(0).slots.len(), SLOTS);
    }

    #[test]
    fn buttons_answer_only_on_their_page() {
        let at = centre(TEXT_BUTTONS[0].rect);
        assert_eq!(under(0, at), Some(Button::Act(Action::Multiply(2))));
        assert_eq!(under(2, at), None);
        assert_eq!(under(1, centre(TEXT_BUTTONS[5].rect)), Some(Button::Act(Action::Replace)));
        assert_eq!(under(2, centre(CLONE_ARROW)), Some(Button::Act(Action::Clone)));
        for page in 0..PAGES {
            assert_eq!(under(page, centre(CHANGE)), Some(Button::Page));
        }
        assert_eq!(click(&[0], centre(CHANGE), false), Button::Page.id());
        assert_eq!(click(&[0], centre(CHANGE), true), Some(CLIENT_ONLY));
        assert_eq!(click(&[0], [4.0, 100.0], false), None);
    }

    #[test]
    fn page_comes_from_menu_data() {
        assert_eq!([page_of(&[]), page_of(&[1]), page_of(&[2]), page_of(&[7]), page_of(&[-1])], [0, 1, 2, 0, 0]);
    }
}
