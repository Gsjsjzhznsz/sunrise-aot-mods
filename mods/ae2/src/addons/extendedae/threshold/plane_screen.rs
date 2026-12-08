//! Upstream `GuiActiveFormationPlane`: AE2's formation plane screen over `storagebus.png`; AE2 draws the priority tab.

use super::toolbar::{self, Button, TEXT, inside, square};
use crate::api::menu::{
    CONFIG_CELL, PART_CLEAR, PART_PARTITION, PART_PLACE, PartScreen, client_config, client_screen_data, draw_key, key_name,
    side_panel, translate,
};
use mod_api::*;

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 251.0;
const CELLS: usize = 63;
const BASE_CELLS: usize = 18;
const CARDS: usize = 5;

pub(super) const SCREEN: PartScreen = PartScreen { layout, draw, click, tooltip };

fn cell_at(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * (i % 9) as f32, 29.0 + 18.0 * (i / 9) as f32]
}

fn cell_under(at: [f32; 2]) -> Option<usize> {
    (0..CELLS).find(|&i| inside(at, square(cell_at(i))))
}

/// Menu data slot 0 is the open cells; the first two rows are open before the data arrives.
fn open_cells(data: &[i32]) -> usize {
    data.first().map_or(BASE_CELLS, |&n| (n.max(0) as usize).clamp(BASE_CELLS, CELLS))
}

/// Menu data slot 5 is the fuzzy mode, slot 6 whether blocks drop as items.
fn buttons(data: &[i32]) -> Vec<Button> {
    let drops = data.get(6).is_some_and(|&v| v != 0);
    let mut out = vec![
        Button { id: PART_CLEAR, icon: [96.0, 0.0], title: "Clear", value: "Clear Config/Settings" },
        Button {
            id: PART_PARTITION,
            icon: [32.0, 64.0],
            title: "Partition Storage",
            value: "Configures Partition based on currently stored items.",
        },
        Button {
            id: PART_PLACE,
            icon: if drops { [16.0, 224.0] } else { [0.0, 224.0] },
            title: "Block Placement",
            value: if drops { "Blocks will be dropped as item." } else { "Blocks will be placed as block." },
        },
    ];
    out.extend(data.get(5).and_then(|&mode| toolbar::fuzzy(mode)));
    out
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..CARDS).map(toolbar::card_slot).collect(),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    let data = client_screen_data();
    d.sprite("ae2:gui/storagebus", [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    let title = translate(host, "gui.expatternprovider.active_formation_plane", "ME Active Formation Plane");
    d.text(&title, point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    side_panel(d, o, WIDTH, CARDS);
    // The texture holds the first two rows; the capacity cards' rows are drawn.
    for i in BASE_CELLS..CELLS {
        let [x, y] = point(cell_at(i));
        d.fill([x - 1.0, y - 1.0, 18.0, 18.0], 0xFF37_3737);
        d.fill([x, y, 17.0, 17.0], 0xFFFF_FFFF);
        d.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
    }
    for i in open_cells(&data)..CELLS {
        let [x, y] = point(cell_at(i));
        d.fill([x, y, 16.0, 16.0], 0x8040_4040);
    }
    for i in 0..CELLS {
        if let Some((key, _)) = client_config(i) {
            draw_key(host, d, &key, point(cell_at(i)), None);
        }
    }
    toolbar::draw(d, o, &buttons(&data));
}

fn click(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    let data = client_screen_data();
    if let Some(id) = toolbar::click(&buttons(&data), at, right) {
        return Some(Some(id));
    }
    let cell = cell_under(at).filter(|&i| i < open_cells(&data));
    Some(cell.map(|i| CONFIG_CELL | (i as i32) << 3 | i32::from(right)))
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    if !toolbar::tooltip(&buttons(&client_screen_data()), at, lines)
        && let Some((key, _)) = cell_under(at).and_then(client_config)
    {
        lines.push(key_name(host, &key));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::menu::PART_FUZZY;

    #[test]
    fn toolbar_follows_the_planes_menu_data() {
        let ids = |data: &[i32]| buttons(data).iter().map(|b| b.id).collect::<Vec<_>>();
        assert_eq!(ids(&[18, -1, 0, 0, -1, -1, 0, 0, 0]), [PART_CLEAR, PART_PARTITION, PART_PLACE]);
        assert_eq!(ids(&[18, -1, 0, 0, -1, 0, 0, 0, 0]), [PART_CLEAR, PART_PARTITION, PART_PLACE, PART_FUZZY]);
        assert_eq!(buttons(&[18, -1, 0, 0, -1, -1, 0])[2].icon, [0.0, 224.0]);
        assert_eq!(buttons(&[18, -1, 0, 0, -1, -1, 1])[2].icon, [16.0, 224.0]);
    }

    #[test]
    fn grid_opens_with_the_capacity_cards() {
        assert_eq!(open_cells(&[]), 18);
        assert_eq!(open_cells(&[27]), 27);
        assert_eq!(open_cells(&[99]), 63);
        assert_eq!(cell_under([8.0, 29.0]), Some(0));
        assert_eq!(cell_under([152.0, 137.0]), Some(62));
        assert_eq!(cell_under([8.0, 153.0]), None);
        assert_eq!(layout().slots.len(), 5);
    }
}
