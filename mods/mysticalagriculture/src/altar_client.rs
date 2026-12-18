//! Altar and pedestal rendering, ghost pedestals and the recipe HUD, drawn from the update tag (`ma-3-rust-client`).
use std::f64::consts::TAU;
use std::sync::{OnceLock, RwLock};

use mod_api::{
    BlockEntityPart, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockKey,
    BlockPart, BlockState, ClientHost, Compound, CrosshairTarget, Host, Identifier,
    ItemDisplayContext, ItemStack, JavaString, ModelError, ModelRef, Registrar, RenderGuiPostEvent,
    Tag, TagKey, TerrainModelOptions,
};

use crate::altar_wire::{PEDESTAL_OFFSETS, TAG_DISPLAY, TAG_RESULT};
use crate::seam::{INFUSION_ALTAR, INFUSION_PEDESTAL};

/// Where the altar draws its stack, in blocks from its corner.
pub(crate) const ALTAR_ITEM_AT: [f32; 3] = [0.5, 1.1, 0.5];
/// Where a pedestal draws its stack, in blocks from its corner.
pub(crate) const PEDESTAL_ITEM_AT: [f32; 3] = [0.5, 1.2, 0.5];
/// The altar's draw bounds, covering the ghost ring: min x, y, z then max x, y, z.
pub(crate) const ALTAR_BOUNDS: [f32; 6] = [-3.0, 0.0, -3.0, 4.0, 2.0, 4.0];
/// Cucumber's ghost block: the model's own colours at half alpha, which puts every quad in the translucent pass.
pub(crate) const GHOST_COLOR: u32 = 0x80FF_FFFF;
/// The HUD's result name colour.
const NAME_ARGB: u32 = 0xFFFF_FFFF;
const UP: [f32; 3] = [0.0, 1.0, 0.0];
const MILLIS_PER_UNIT: f64 = 800.0;
const BOB_HEIGHT: f64 = 0.065;
const SPIN_DEGREES_PER_UNIT: f64 = 40.0;
const BLOCK_SCALE: f32 = 0.55;
const FLAT_SCALE: f32 = 0.35;
const PACKED_HORIZONTAL_MASK: i64 = (1 << 26) - 1;
const PACKED_Y_MASK: i64 = (1 << 12) - 1;

struct Keys {
    altar: BlockKey,
    pedestal: BlockKey,
    air: TagKey,
    crops: TagKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();
// The pedestal's default-state model, resolved on first draw and again once a resource reload makes it stale.
static GHOST: RwLock<Option<ModelRef>> = RwLock::new(None);

/// Register the block entity renderers.
pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = KEYS.set(Keys {
        altar: r.block_key(INFUSION_ALTAR),
        pedestal: r.block_key(INFUSION_PEDESTAL),
        air: r.tag_key("minecraft:air"),
        crops: r.tag_key("minecraft:crops"),
    });
    let altar = r.block_entity_type_key(INFUSION_ALTAR);
    let pedestal = r.block_entity_type_key(INFUSION_PEDESTAL);
    r.block_entity_part(&altar, AltarRender)
        .expect("the altar renderer attaches to the altar's own block entity type");
    r.block_entity_part(&pedestal, PedestalRender)
        .expect("the pedestal renderer attaches to the pedestal's own block entity type");
}

/// Draw the matched recipe's result while the crosshair is on an altar.
pub(crate) fn render_gui_post(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    let Some(keys) = KEYS.get() else {
        return;
    };
    let Some(CrosshairTarget::Block { pos, state, .. }) = host.crosshair_target() else {
        return;
    };
    if state.block() != keys.altar {
        return;
    }
    let Some(level) = host.local_player().and_then(|player| player.level(host)) else {
        return;
    };
    let pos = [pos.x, pos.y, pos.z];
    let Some(data) = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
    else {
        return;
    };
    let Some(result) = stack_at(host, &data, TAG_RESULT) else {
        return;
    };
    let Ok(name) = host.hover_name(&result) else {
        return;
    };
    let draw = &mut *event.draw;
    let (item_at, name_at) = hud_layout(draw.size());
    draw.gui_draw_item_with(&result, item_at, None);
    let font = Identifier::parse("minecraft:default").expect("the default font id is well formed");
    let _ = draw.text_with_font(&font, &name, name_at, NAME_ARGB, true);
}

/// The HUD's result icon and name corners for a GUI `size`: both hang off (w/2 − 11, h/2 − 8), in whole pixels.
pub(crate) fn hud_layout(size: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let x = size[0] as i32 / 2 - 11;
    let y = size[1] as i32 / 2 - 8;
    (
        [(x + 26) as f32, y as f32],
        [(x + 48) as f32, (y + 5) as f32],
    )
}

/// The item's rise above its rest height at `millis`: `sin(t mod 2π) · 0.065` with `t = millis / 800`.
pub(crate) fn bob(millis: u64) -> f32 {
    let t = millis as f64 / MILLIS_PER_UNIT;
    ((t % TAU).sin() * BOB_HEIGHT) as f32
}

/// The item's turn about Y at `millis`, in degrees: `(t · 40) mod 360` with `t = millis / 800`.
pub(crate) fn spin_deg(millis: u64) -> f32 {
    let t = millis as f64 / MILLIS_PER_UNIT;
    ((t * SPIN_DEGREES_PER_UNIT) % 360.0) as f32
}

/// The drawn item's scale: a block item whose block is not a crop draws larger.
pub(crate) fn item_scale(is_block_item: bool, is_crop: bool) -> f32 {
    if is_block_item && !is_crop {
        BLOCK_SCALE
    } else {
        FLAT_SCALE
    }
}

/// The item seed: fastutil's `long2int` of `BlockPos.asLong`.
pub(crate) fn pos_seed([x, y, z]: [i32; 3]) -> i32 {
    let packed = ((i64::from(x) & PACKED_HORIZONTAL_MASK) << 38)
        | (i64::from(y) & PACKED_Y_MASK)
        | ((i64::from(z) & PACKED_HORIZONTAL_MASK) << 12);
    (packed ^ ((packed as u64) >> 32) as i64) as i32
}

/// The positions of the pedestal ring around the altar at `pos`, in offset order.
pub(crate) fn ring(pos: [i32; 3]) -> [[i32; 3]; 8] {
    PEDESTAL_OFFSETS.map(|[dx, dy, dz]| [pos[0] + dx, pos[1] + dy, pos[2] + dz])
}

fn stack_at(host: &dyn Host, data: &Compound, key: &str) -> Option<ItemStack> {
    match data.get(&JavaString::from(key))? {
        Tag::Compound(stack) => ItemStack::from_nbt(host, stack),
        _ => None,
    }
}

/// `#minecraft:crops` stands in for upstream's `instanceof CropBlock` (row 3K1).
fn scale_of(host: &dyn Host, keys: &Keys, stack: &ItemStack) -> f32 {
    let Some(block) = host.item_block(stack.item()) else {
        return item_scale(false, false);
    };
    let is_crop = host
        .block_state_default(block)
        .and_then(|state| state.is_in_tag(host.tags(), keys.crops.typed()))
        == Some(true);
    item_scale(true, is_crop)
}

fn draw_display(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>, at: [f32; 3]) {
    let Some(keys) = KEYS.get() else {
        return;
    };
    let Some(stack) = stack_at(host, event.entity.nbt(), TAG_DISPLAY) else {
        return;
    };
    let scale = scale_of(host, keys, &stack);
    let millis = host.millis();
    let draw = &mut *event.draw;
    draw.push();
    draw.translate([at[0], at[1] + bob(millis), at[2]]);
    draw.scale([scale; 3]);
    draw.rotate_about(UP, spin_deg(millis), [0.0; 3]);
    let _ = draw.item(&stack, ItemDisplayContext::Fixed, None, pos_seed(event.pos));
    draw.pop();
}

fn ghost_model(host: &dyn ClientHost, pedestal: BlockKey) -> Option<ModelRef> {
    if let Some(model) = GHOST.read().ok().and_then(|ghost| *ghost) {
        return Some(model);
    }
    let state = host.block_state_default(pedestal)?;
    let model = host.render_assets().block_state_model(state).ok()?;
    if let Ok(mut ghost) = GHOST.write() {
        *ghost = Some(model);
    }
    Some(model)
}

fn forget_ghost_model() {
    if let Ok(mut ghost) = GHOST.write() {
        *ghost = None;
    }
}

fn air_offsets(host: &dyn ClientHost, keys: &Keys, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let Some(level) = host.local_player().and_then(|player| player.level(host)) else {
        return Vec::new();
    };
    let is_air = |state: BlockState| state.is_in_tag(host.tags(), keys.air.typed()) == Some(true);
    ring(pos)
        .into_iter()
        .zip(PEDESTAL_OFFSETS)
        .filter(|(at, _)| level.block_state(host, *at).is_some_and(is_air))
        .map(|(_, offset)| offset)
        .collect()
}

fn draw_ghosts(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(keys) = KEYS.get() else {
        return;
    };
    let offsets = air_offsets(host, keys, event.pos);
    if offsets.is_empty() {
        return;
    }
    let Some(mut model) = ghost_model(host, keys.pedestal) else {
        return;
    };
    let draw = &mut *event.draw;
    let options = || TerrainModelOptions::default().with_color(GHOST_COLOR);
    for [dx, dy, dz] in offsets {
        draw.push();
        draw.translate([dx as f32, dy as f32, dz as f32]);
        if draw.terrain_model(model, options()) == Err(ModelError::StaleModel) {
            forget_ghost_model();
            if let Some(fresh) = ghost_model(host, keys.pedestal) {
                model = fresh;
                let _ = draw.terrain_model(model, options());
            }
        }
        draw.pop();
    }
}

struct AltarRender;

#[mod_api::sunrise_part]
impl BlockPart for AltarRender {}

#[mod_api::sunrise_part]
impl BlockEntityPart for AltarRender {
    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        *event.bounds = ALTAR_BOUNDS;
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw_display(host, event, ALTAR_ITEM_AT);
        draw_ghosts(host, event);
    }
}

struct PedestalRender;

#[mod_api::sunrise_part]
impl BlockPart for PedestalRender {}

#[mod_api::sunrise_part]
impl BlockEntityPart for PedestalRender {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw_display(host, event, PEDESTAL_ITEM_AT);
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    const EPS: f32 = 1e-3;

    #[test]
    fn the_item_rests_unturned_at_zero() {
        assert_eq!(bob(0), 0.0);
        assert_eq!(spin_deg(0), 0.0);
    }

    #[test]
    fn a_quarter_period_tops_the_bob() {
        let quarter = (800.0 * PI / 2.0).round() as u64;
        assert!((bob(quarter) - 0.065).abs() < EPS, "{}", bob(quarter));
        assert!(
            (spin_deg(quarter) - 62.83).abs() < 0.05,
            "{}",
            spin_deg(quarter)
        );
    }

    #[test]
    fn a_full_period_returns_the_bob_and_nine_units_a_full_turn() {
        let period = (800.0 * TAU).round() as u64;
        assert!(bob(period).abs() < EPS, "{}", bob(period));
        assert!(spin_deg(7_200).abs() < EPS, "{}", spin_deg(7_200));
        assert!((spin_deg(7_200 + 800) - 40.0).abs() < EPS);
        for millis in [1, 999, 123_456, 9_876_543_210] {
            assert!((-0.065..=0.065).contains(&bob(millis)));
            assert!((0.0..360.0).contains(&spin_deg(millis)));
        }
    }

    #[test]
    fn only_a_non_crop_block_item_draws_large() {
        assert_eq!(item_scale(true, false), 0.55);
        assert_eq!(item_scale(true, true), 0.35);
        assert_eq!(item_scale(false, false), 0.35);
        assert_eq!(item_scale(false, true), 0.35);
    }

    #[test]
    fn the_seed_is_long2int_of_the_packed_position() {
        assert_eq!(pos_seed([0, 0, 0]), 0);
        assert_eq!(pos_seed([0, 1, 0]), 1);
        assert_eq!(pos_seed([0, 0, 1]), 4096);
        assert_eq!(pos_seed([1, 0, 0]), 64);
        assert_eq!(pos_seed([-1, 0, 0]), -64);
        assert_eq!(pos_seed([0, -1, 0]), 4095);
        assert_eq!(pos_seed([5, 70, -3]), -11_975);
        assert_eq!(pos_seed([-100, -64, 250]), -1_029_952);
    }

    #[test]
    fn the_ring_follows_the_offsets_and_fits_the_bounds() {
        let at = [10, 64, -20];
        let ring = ring(at);
        assert_eq!(ring[0], [13, 64, -20]);
        assert_eq!(ring[7], [8, 64, -22]);
        for [x, y, z] in ring.map(|p| [p[0] - at[0], p[1] - at[1], p[2] - at[2]]) {
            let [min_x, min_y, min_z, max_x, max_y, max_z] = ALTAR_BOUNDS;
            assert!(min_x <= x as f32 && x as f32 + 1.0 <= max_x);
            assert!(min_y <= y as f32 && y as f32 + 1.0 <= max_y);
            assert!(min_z <= z as f32 && z as f32 + 1.0 <= max_z);
        }
    }

    #[test]
    fn the_items_float_above_their_blocks() {
        assert_eq!(ALTAR_ITEM_AT, [0.5, 1.1, 0.5]);
        assert_eq!(PEDESTAL_ITEM_AT, [0.5, 1.2, 0.5]);
        let top = ALTAR_ITEM_AT[1]
            + bob((800.0 * PI / 2.0).round() as u64)
            + item_scale(true, false) / 2.0;
        assert!(top <= ALTAR_BOUNDS[4], "{top}");
        assert_eq!(GHOST_COLOR >> 24, 0x80);
        assert_eq!(GHOST_COLOR & 0xFF_FFFF, 0xFF_FFFF);
    }

    #[test]
    fn the_hud_sits_right_of_the_crosshair() {
        let (item, name) = hud_layout([427.0, 240.0]);
        assert_eq!(item, [228.0, 112.0]);
        assert_eq!(name, [250.0, 117.0]);
        let (item, name) = hud_layout([320.5, 241.0]);
        assert_eq!(item, [175.0, 112.0]);
        assert_eq!(name, [197.0, 117.0]);
        assert!(name[0] >= item[0] + 16.0);
    }
}
