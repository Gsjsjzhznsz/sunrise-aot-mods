//! `GUINeutron`, `GUICompressor` and the cluster opener's ModularUI panel: the machines' screens.
//!
//! The two Java screens are 176 by 166, drawn from their textures' corner, with the title centred at y 6 and the
//! inventory label at (8, 72) in `0x404040`. The opener's panel (178 by 152, ModularUI) is drawn as a vanilla panel
//! with its slots where ModularUI's layout puts them.

use crate::{collector, compressor, opener};
use mod_api::*;

const LABEL: u32 = 0xFF_404040;
const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 166.0;
const COLLECTOR_GUI: &str = "avaritia:gui/neutron_collector_gui";
const COMPRESSOR_GUI: &str = "avaritia:gui/compressor";
const CLUSTER_SLOT: &str = "avaritia:gui/slot/cluster_background";

fn slot(x: f32, y: f32) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: [x, y], no_item_icon: None })
}

/// `ContainerNeutron`: the output at (80, 35), the inventory from (8, 84).
pub(crate) fn collector_layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: vec![slot(80.0, 35.0)],
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

/// `ContainerCompressor`: the input at (56, 27), the output at (116, 27), the inventory from (8, 84).
pub(crate) fn compressor_layout() -> MenuScreenLayout {
    MenuScreenLayout { slots: vec![slot(56.0, 27.0), slot(116.0, 27.0)], ..collector_layout() }
}

/// The opener's ModularUI panel: 178 by 152 with 8 of padding, a 16-high title row, the slot row filling what the
/// 76-high inventory leaves (44), the cluster slot 18 left of centre and the output 18 right of it. ModularUI's
/// positions are slot frames; a menu slot's is its item, one pixel in.
pub(crate) fn opener_layout() -> MenuScreenLayout {
    let row_y = 8.0 + 16.0 + (44.0 - 18.0) / 2.0;
    let centre = 8.0 + 162.0 / 2.0 - 9.0;
    MenuScreenLayout {
        width: 178.0,
        height: 152.0,
        slots: vec![
            Some(ScreenSlot { position: [centre - 18.0 + 1.0, row_y + 1.0], no_item_icon: Some(CLUSTER_SLOT.to_owned()) }),
            slot(centre + 18.0 + 1.0, row_y + 1.0),
        ],
        inventory_x: 9.0,
        inventory_y: 8.0 + 16.0 + 44.0 + 1.0,
        own_labels: true,
        ..MenuScreenLayout::default()
    }
}

fn label(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

/// `drawString(s, xSize / 2 - width(s) / 2, 6, 4210752)`.
fn centred(host: &dyn ClientHost, draw: &mut dyn DrawContext, origin: [f32; 2], width: f32, y: f32, s: &str) {
    let w = host.text_width(&Text::literal(s));
    let x = (width / 2.0).floor() - (w / 2) as f32;
    draw.text(s, [origin[0] + x, origin[1] + y], LABEL, false);
}

fn background(draw: &mut dyn DrawContext, gui: &str, origin: [f32; 2]) {
    draw.sprite(gui, [0.0, 0.0, WIDTH, HEIGHT], [origin[0], origin[1], WIDTH, HEIGHT], None);
}

/// The ingredient's name for the compressor's screen: the id the block entity's update tag carries, named in this
/// client's language.
fn ingredient_name(host: &dyn ClientHost, pos: [i32; 3]) -> Option<String> {
    let level = host.level(host.dimension())?;
    let data = host.block_entity(level, pos)?.data(host)?;
    let Some(Tag::String(id)) = data.get(&compressor::INGREDIENT.into()) else { return None };
    let key = host.item_key(&Identifier::parse(&id.to_string_lossy()).ok()?)?;
    let name = host.hover_name(&ItemStack::of(key)).ok()?;
    Some(host.text_string(&name))
}

pub(crate) fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    match open.menu {
        collector::MENU => Some(MenuScreen::new(collector_layout()).with_draw(|host, frame, draw| {
            background(draw, COLLECTOR_GUI, frame.origin);
            centred(host, draw, frame.origin, WIDTH, 6.0, &label(host, "container.neutron_collector"));
            draw.text(&label(host, "container.inventory"), [frame.origin[0] + 8.0, frame.origin[1] + 72.0], LABEL, false);
        })),
        compressor::MENU => {
            let pos = open.pos;
            Some(MenuScreen::new(compressor_layout()).with_draw(move |host, frame, draw| {
                let [x, y] = frame.origin;
                background(draw, COMPRESSOR_GUI, frame.origin);
                let (progress, target) = compressor::undata(frame.data).unwrap_or((0, 0));
                if progress > 0 {
                    let w = compressor::arrow(progress, target) as f32 + 1.0;
                    draw.sprite(COMPRESSOR_GUI, [176.0, 14.0, w, 16.0], [x + 79.0, y + 26.0, w, 16.0], None);
                }
                centred(host, draw, frame.origin, WIDTH, 6.0, &label(host, "container.neutronium_compressor"));
                if progress > 0 {
                    draw.text(&format!("{progress} / {target}"), [x + 41.0, y + 49.0], LABEL, false);
                    if let Some(name) = pos.and_then(|p| ingredient_name(host, p)) {
                        draw.text(&name, [x + 41.0, y + 60.0], LABEL, false);
                    }
                }
                draw.text(&label(host, "container.inventory"), [x + 8.0, y + 72.0], LABEL, false);
            }))
        }
        opener::MENU => Some(MenuScreen::new(opener_layout()).with_draw(|host, frame, draw| {
            // `TextWidget` centred in its 16-high row.
            centred(host, draw, frame.origin, 178.0, 8.0 + 4.0, &label(host, "block.avaritia.cluster_opener"));
        })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_sit_where_the_java_containers_put_them() {
        let c = collector_layout();
        assert_eq!(c.slots.len(), 1);
        assert_eq!(c.slots[0].as_ref().unwrap().position, [80.0, 35.0]);
        let p = compressor_layout();
        assert_eq!(p.slots[0].as_ref().unwrap().position, [56.0, 27.0]);
        assert_eq!(p.slots[1].as_ref().unwrap().position, [116.0, 27.0]);
        assert_eq!((p.inventory_x, p.inventory_y), (8.0, 84.0));
        let o = opener_layout();
        assert_eq!(o.slots[0].as_ref().unwrap().position, [63.0, 38.0]);
        assert_eq!(o.slots[1].as_ref().unwrap().position, [99.0, 38.0]);
        assert_eq!(o.inventory_y, 69.0);
    }
}
