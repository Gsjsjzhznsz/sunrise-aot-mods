//! `ModelArmorInfinity.java`, `ModelRendererWing.java`, and `RainbowHelper.java`:
//! Infinity armour posed player layer, animated masked cosmic overlay, pulsing gems, full-set
//! rainbow eyes, and flying wings.
//!
//! Because Sunrise at pin `814d486` does not yet support custom render pipelines on
//! `BlockEntityDrawContext` (see `docs/engine-checks.md` section 1 and
//! `docs/issues/render-pipeline-items.md`), the cosmic overlay on worn armour and wings is drawn
//! using 8 pre-generated masked entity texture frames (`infinity_armor_cosmic_{0..7}` and
//! `infinity_armor_wing_cosmic_{0..7}`) cycled by game time.

use mod_api::*;
use std::sync::{Arc, OnceLock};

pub(crate) const LAYER_OUTER: &str = "avaritia:infinity_armor#outer";
pub(crate) const LAYER_LEGS: &str = "avaritia:infinity_armor#legs";
pub(crate) const LAYER_OVERLAY_OUTER: &str = "avaritia:infinity_armor#overlay_outer";
pub(crate) const LAYER_OVERLAY_LEGS: &str = "avaritia:infinity_armor#overlay_legs";

const TEX_ARMOR: &str = "avaritia:entity/infinity_armor";
const TEX_EYES: &str = "avaritia:entity/infinity_armor_eyes";
const TEX_WING: &str = "avaritia:entity/infinity_armor_wing";
const TEX_WING_GLOW: &str = "avaritia:entity/infinity_armor_wingglow";

const TEX_ARMOR_COSMIC: [&str; 8] = [
    "avaritia:entity/infinity_armor_cosmic_0",
    "avaritia:entity/infinity_armor_cosmic_1",
    "avaritia:entity/infinity_armor_cosmic_2",
    "avaritia:entity/infinity_armor_cosmic_3",
    "avaritia:entity/infinity_armor_cosmic_4",
    "avaritia:entity/infinity_armor_cosmic_5",
    "avaritia:entity/infinity_armor_cosmic_6",
    "avaritia:entity/infinity_armor_cosmic_7",
];

const TEX_WING_COSMIC: [&str; 8] = [
    "avaritia:entity/infinity_armor_wing_cosmic_0",
    "avaritia:entity/infinity_armor_wing_cosmic_1",
    "avaritia:entity/infinity_armor_wing_cosmic_2",
    "avaritia:entity/infinity_armor_wing_cosmic_3",
    "avaritia:entity/infinity_armor_wing_cosmic_4",
    "avaritia:entity/infinity_armor_wing_cosmic_5",
    "avaritia:entity/infinity_armor_wing_cosmic_6",
    "avaritia:entity/infinity_armor_wing_cosmic_7",
];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InfinityArmorState {
    pub has_helm: bool,
    pub has_chest: bool,
    pub has_legs: bool,
    pub has_boots: bool,
    pub is_flying: bool,
}

impl InfinityArmorState {
    pub(crate) fn any(&self) -> bool {
        self.has_helm || self.has_chest || self.has_legs || self.has_boots
    }

    pub(crate) fn full_set(&self) -> bool {
        self.has_helm && self.has_chest && self.has_legs && self.has_boots
    }
}

static ARMOR_STATE_KEY: OnceLock<RenderDataKey<InfinityArmorState>> = OnceLock::new();

fn armor_state_key() -> &'static RenderDataKey<InfinityArmorState> {
    ARMOR_STATE_KEY.get_or_init(|| {
        RenderDataKey::new(Identifier::parse("avaritia:infinity_armor_state").unwrap())
    })
}

struct BakedArmorParts {
    head: ModelPart,
    headwear: ModelPart,
    body: ModelPart,
    right_arm: ModelPart,
    left_arm: ModelPart,
    right_leg: ModelPart,
    left_leg: ModelPart,
    left_wing: ModelPart,
    right_wing: ModelPart,
}

struct BakedLegParts {
    body: ModelPart,
    right_leg: ModelPart,
    left_leg: ModelPart,
}

struct AllBaked {
    outer: BakedArmorParts,
    legs: BakedLegParts,
    overlay_outer: BakedArmorParts,
    overlay_legs: BakedLegParts,
}

static BAKED: OnceLock<AllBaked> = OnceLock::new();

fn add_box_part(
    mesh: &mut MeshDefinition,
    parent: PartId,
    name: &str,
    uv: [i32; 2],
    origin: [f32; 3],
    size: [f32; 3],
    grow: f32,
    mirror: bool,
    pose: PartPose,
) {
    let mut builder = CubeListBuilder::create().tex_offs(uv[0], uv[1]);
    if mirror {
        builder = builder.mirror();
    }
    let cubes = builder.add_box_with(origin, size, CubeDeformation::new(grow));
    mesh.add_or_replace_child(parent, name, cubes, pose);
}

/// `ModelArmorInfinity(expand)` outer layer (64x64 texture, v_offset = 0) + `rebuildWings()`.
fn outer_layer_def(expand: f32) -> LayerDefinition {
    let mut m = MeshDefinition::new();
    let root = m.root();
    let zero = PartPose::ZERO;

    add_box_part(&mut m, root, "head", [0, 0], [-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], expand, false, zero);
    add_box_part(&mut m, root, "headwear", [32, 0], [-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], expand * 0.5, false, zero);
    add_box_part(&mut m, root, "body", [16, 16], [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], expand, false, zero);
    add_box_part(&mut m, root, "right_arm", [40, 16], [-3.0, -2.0, -2.0], [4.0, 12.0, 4.0], expand, false, zero);
    add_box_part(&mut m, root, "left_arm", [40, 16], [-1.0, -2.0, -2.0], [4.0, 12.0, 4.0], expand, true, zero);
    add_box_part(&mut m, root, "right_leg", [0, 16], [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], expand, false, zero);
    add_box_part(&mut m, root, "left_leg", [0, 16], [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], expand, true, zero);

    // ModelArmorInfinity.rebuildWings: thin 0x32x32 planes attached to the back of bipedBody.
    let wing_yaw = std::f32::consts::PI * 0.4;
    let wing_grow = (expand - 1.0).max(0.0);
    add_box_part(
        &mut m,
        root,
        "left_wing",
        [0, 0],
        [0.0, -11.6, 0.0],
        [0.01, 32.0, 32.0],
        wing_grow,
        true,
        PartPose::offset_and_rotation(-1.5, 0.0, 2.0, 0.0, wing_yaw, 0.0),
    );
    add_box_part(
        &mut m,
        root,
        "right_wing",
        [0, 0],
        [0.0, -11.6, 0.0],
        [0.01, 32.0, 32.0],
        wing_grow,
        false,
        PartPose::offset_and_rotation(1.5, 0.0, 2.0, 0.0, -wing_yaw, 0.0),
    );

    LayerDefinition::create(m, 64, 64)
}

/// `ModelArmorInfinity(0.5).setLegs(true)` (64x64 texture, legoffset = 32 in V).
fn legs_layer_def(expand: f32) -> LayerDefinition {
    let mut m = MeshDefinition::new();
    let root = m.root();
    let zero = PartPose::ZERO;

    add_box_part(&mut m, root, "body", [16, 48], [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], expand, false, zero);
    add_box_part(&mut m, root, "right_leg", [0, 48], [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], expand, false, zero);
    add_box_part(&mut m, root, "left_leg", [0, 48], [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], expand, true, zero);

    LayerDefinition::create(m, 64, 64)
}

pub(crate) fn register_layer_definitions(event: &mut RegisterLayerDefinitionsEvent<'_>) {
    event.register(LAYER_OUTER, || outer_layer_def(1.0));
    event.register(LAYER_LEGS, || legs_layer_def(0.5));
    event.register(LAYER_OVERLAY_OUTER, || outer_layer_def(1.08));
    event.register(LAYER_OVERLAY_LEGS, || legs_layer_def(0.58));
}

fn child_part(root: &ModelPart, name: &str) -> Option<ModelPart> {
    root.children()
        .find(|(n, _)| *n == name)
        .map(|(_, p)| p.clone())
}

fn extract_outer(root: ModelPart) -> Option<BakedArmorParts> {
    Some(BakedArmorParts {
        head: child_part(&root, "head")?,
        headwear: child_part(&root, "headwear")?,
        body: child_part(&root, "body")?,
        right_arm: child_part(&root, "right_arm")?,
        left_arm: child_part(&root, "left_arm")?,
        right_leg: child_part(&root, "right_leg")?,
        left_leg: child_part(&root, "left_leg")?,
        left_wing: child_part(&root, "left_wing")?,
        right_wing: child_part(&root, "right_wing")?,
    })
}

fn extract_legs(root: ModelPart) -> Option<BakedLegParts> {
    Some(BakedLegParts {
        body: child_part(&root, "body")?,
        right_leg: child_part(&root, "right_leg")?,
        left_leg: child_part(&root, "left_leg")?,
    })
}

pub(crate) fn bake_layers(host: &dyn ClientHost) {
    let _ = BAKED.get_or_init(|| {
        let outer = host
            .bake_layer(LAYER_OUTER)
            .and_then(extract_outer)
            .expect("avaritia:infinity_armor#outer baked");
        let legs = host
            .bake_layer(LAYER_LEGS)
            .and_then(extract_legs)
            .expect("avaritia:infinity_armor#legs baked");
        let overlay_outer = host
            .bake_layer(LAYER_OVERLAY_OUTER)
            .and_then(extract_outer)
            .expect("avaritia:infinity_armor#overlay_outer baked");
        let overlay_legs = host
            .bake_layer(LAYER_OVERLAY_LEGS)
            .and_then(extract_legs)
            .expect("avaritia:infinity_armor#overlay_legs baked");
        AllBaked {
            outer,
            legs,
            overlay_outer,
            overlay_legs,
        }
    });
}

/// `RainbowHelper.HSVtoRGB`: H in `[0, 6]`, S and V in `[0, 1]`. Returns packed `0xRRGGBB`.
pub(crate) fn hsv_to_rgb(h: f32, s: f32, v: f32) -> u32 {
    let (r, g, b) = if h < 0.0 {
        (v, v, v)
    } else {
        let i = h.floor() as i32;
        let mut f = h - i as f32;
        if i % 2 == 0 {
            f = 1.0 - f;
        }
        let m = v * (1.0 - s);
        let n = v * (1.0 - s * f);
        match i {
            0 | 6 => (v, n, m),
            1 => (n, v, m),
            2 => (m, v, n),
            3 => (m, n, v),
            4 => (n, m, v),
            5 => (v, m, n),
            _ => (v, n, m),
        }
    };
    let to_u8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
    (to_u8(r) << 16) | (to_u8(g) << 8) | to_u8(b)
}

/// Rainbow eye colour cycling every 3 ticks (matching `ModelArmorInfinity.java:169-174`).
pub(crate) fn rainbow_eye_rgb(game_time: i64) -> u32 {
    let frame = (game_time.max(0) as u64) / 3;
    // Deterministic hash of frame * 1723609L to pick a hue in [0, 6).
    let mut x = frame.wrapping_mul(1_723_609).wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    let h = ((x & 0xFFFF) as f32 / 65536.0) * 6.0;
    hsv_to_rgb(h, 1.0, 1.0)
}

pub(crate) fn cosmic_frame_index(game_time: i64) -> usize {
    (((game_time.max(0) as u64) / 2) % 8) as usize
}

/// Apply one local pose `[x, y, z, x_rot, y_rot, z_rot, x_scale, y_scale, z_scale]` onto `draw`.
fn apply_pose(draw: &mut dyn BlockEntityDrawContext, p: &[f32; 9]) {
    let [x, y, z, xr, yr, zr, sx, sy, sz] = *p;
    if x != 0.0 || y != 0.0 || z != 0.0 {
        draw.translate([x / 16.0, y / 16.0, z / 16.0]);
    }
    if zr != 0.0 {
        draw.rotate_about([0.0, 0.0, 1.0], zr.to_degrees(), [0.0; 3]);
    }
    if yr != 0.0 {
        draw.rotate_about([0.0, 1.0, 0.0], yr.to_degrees(), [0.0; 3]);
    }
    if xr != 0.0 {
        draw.rotate_about([1.0, 0.0, 0.0], xr.to_degrees(), [0.0; 3]);
    }
    if sx != 1.0 || sy != 1.0 || sz != 1.0 {
        draw.scale([sx, sy, sz]);
    }
}

/// Enter a named player model part's local frame (matching `LivingEntityRenderer` + part chain).
fn enter_part(draw: &mut dyn BlockEntityDrawContext, model: &dyn FrameModel, name: &str) -> bool {
    let Some(part) = model.part(name) else { return false };
    if !part.visible {
        return false;
    }
    let mut chain = [0usize; 16];
    let mut n = 0;
    let mut at = Some(part.index);
    while let Some(i) = at {
        if n == chain.len() {
            return false;
        }
        chain[n] = i;
        n += 1;
        at = model.part_at(i).and_then(|p| p.parent);
    }
    draw.scale([1.0, -1.0, -1.0]);
    draw.scale([0.9375, 0.9375, 0.9375]);
    draw.translate([0.0, -1.501, 0.0]);
    for &i in chain[..n].iter().rev() {
        if let Some(p) = model.part_at(i) {
            apply_pose(draw, p.local_pose);
        }
    }
    true
}

fn draw_on_part(
    draw: &mut dyn BlockEntityDrawContext,
    model: &dyn FrameModel,
    body_part_name: &str,
    model_part: &ModelPart,
    sprite: &str,
    tint: u32,
) {
    draw.push();
    if enter_part(draw, model, body_part_name) {
        draw.model_part(model_part, sprite, tint);
    }
    draw.pop();
}

struct InfinityArmorModifier;

impl EntityRenderStateModifier for InfinityArmorModifier {
    fn modify(
        &self,
        host: &dyn ClientHost,
        entity: Option<EntityRef>,
        state: &mut EntityRenderState,
    ) {
        let is_id = |stack: Option<&ItemStack>, target: &str| {
            stack.and_then(|s| s.item().id(host)) == Some(target)
        };
        let has_helm = is_id(state.head_equipment(), "avaritia:infinity_helm");
        let has_chest = is_id(state.chest_equipment(), "avaritia:infinity_chest");
        let has_legs = is_id(state.legs_equipment(), "avaritia:infinity_pants");
        let has_boots = is_id(state.feet_equipment(), "avaritia:infinity_shoes");

        // Wings only show while flying airborne in world (not in inventory preview where entity is None).
        let is_flying = entity.is_some_and(|e| {
            let airborne = !e.on_ground(host).unwrap_or(true);
            // The local player is matched by entity: `LivingRef::player` gives no player for its own entity on the
            // client, so its abilities were never read and the wings never showed. Another player's flight comes
            // from the server's synced list of the level's flying players.
            let flying = match host.local_player().filter(|me| me.entity() == e) {
                Some(me) => me.abilities(host).is_some_and(|a| a.flying),
                None => crate::gear::armor::remote_flying(e.id()),
            };
            flying && airborne
        });

        let data = InfinityArmorState {
            has_helm,
            has_chest,
            has_legs,
            has_boots,
            is_flying,
        };
        if data.any() {
            bake_layers(host);
            state.set_render_data(armor_state_key(), data);
        }
    }
}

struct InfinityArmorLayer;

impl EntityRenderLayer for InfinityArmorLayer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        model: Option<&dyn FrameModel>,
        draw: &mut dyn BlockEntityDrawContext,
        stock: &mut dyn StockLayerDraw,
    ) -> Result<(), String> {
        let state = entity.render_data(armor_state_key()).copied().unwrap_or_default();

        // Redraw vanilla stock armour for any slot NOT wearing Infinity armour.
        let slots = [
            (ArmorLayerSlot::Head, state.has_helm),
            (ArmorLayerSlot::Chest, state.has_chest),
            (ArmorLayerSlot::Legs, state.has_legs),
            (ArmorLayerSlot::Feet, state.has_boots),
        ];
        for (slot, is_infinity) in slots {
            if !is_infinity {
                for pass in [ArmorLayerPass::Base, ArmorLayerPass::Glint, ArmorLayerPass::Trim] {
                    let _ = stock.draw_stock_layer(StockLayer::Armor(slot, pass));
                }
            }
        }

        if !state.any() {
            return Ok(());
        }
        let (Some(model), Some(baked)) = (model, BAKED.get()) else {
            return Ok(());
        };

        let time = draw.game_time();
        let frame = cosmic_frame_index(time);
        let cosmic_tex = TEX_ARMOR_COSMIC[frame];

        // 1. Base armour + 2. Animated cosmic overlay.
        if state.has_helm {
            draw_on_part(draw, model, "head", &baked.outer.head, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "head", &baked.outer.headwear, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "head", &baked.overlay_outer.head, cosmic_tex, 0xFF_FFFF);
            draw_on_part(draw, model, "head", &baked.overlay_outer.headwear, cosmic_tex, 0xFF_FFFF);
        }
        if state.has_chest {
            draw_on_part(draw, model, "body", &baked.outer.body, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "right_arm", &baked.outer.right_arm, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "left_arm", &baked.outer.left_arm, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "body", &baked.overlay_outer.body, cosmic_tex, 0xFF_FFFF);
            draw_on_part(draw, model, "right_arm", &baked.overlay_outer.right_arm, cosmic_tex, 0xFF_FFFF);
            draw_on_part(draw, model, "left_arm", &baked.overlay_outer.left_arm, cosmic_tex, 0xFF_FFFF);
        }
        if state.has_legs {
            draw_on_part(draw, model, "body", &baked.legs.body, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "right_leg", &baked.legs.right_leg, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "left_leg", &baked.legs.left_leg, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "body", &baked.overlay_legs.body, cosmic_tex, 0xFF_FFFF);
            draw_on_part(draw, model, "right_leg", &baked.overlay_legs.right_leg, cosmic_tex, 0xFF_FFFF);
            draw_on_part(draw, model, "left_leg", &baked.overlay_legs.left_leg, cosmic_tex, 0xFF_FFFF);
        }
        if state.has_boots {
            draw_on_part(draw, model, "right_leg", &baked.outer.right_leg, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "left_leg", &baked.outer.left_leg, TEX_ARMOR, 0xFF_FFFF);
            draw_on_part(draw, model, "right_leg", &baked.overlay_outer.right_leg, cosmic_tex, 0xFF_FFFF);
            draw_on_part(draw, model, "left_leg", &baked.overlay_outer.left_leg, cosmic_tex, 0xFF_FFFF);
        }

        // 3. Pulsing gem glow (unlit, ModelArmorInfinity.java:156-163).
        let pulse = ((time as f64 / 10.0).sin() * 0.5 + 0.5).powi(6) as f32;
        if pulse > 0.05 {
            let gem_tint = {
                let r = (0.84 * (0.4 + 0.6 * pulse) * 255.0) as u32;
                let g = ((0.4 + 0.6 * pulse) * 255.0) as u32;
                let b = (0.95 * (0.4 + 0.6 * pulse) * 255.0) as u32;
                (r << 16) | (g << 8) | b
            };
            draw.unlit(true);
            if state.has_chest {
                draw_on_part(draw, model, "body", &baked.overlay_outer.body, TEX_EYES, gem_tint);
                draw_on_part(draw, model, "right_arm", &baked.overlay_outer.right_arm, TEX_EYES, gem_tint);
                draw_on_part(draw, model, "left_arm", &baked.overlay_outer.left_arm, TEX_EYES, gem_tint);
            }
            if state.has_legs {
                draw_on_part(draw, model, "right_leg", &baked.overlay_legs.right_leg, TEX_EYES, gem_tint);
                draw_on_part(draw, model, "left_leg", &baked.overlay_legs.left_leg, TEX_EYES, gem_tint);
            }
            draw.unlit(false);
        }

        // 4. Full-set rainbow eyes on headwear (ModelArmorInfinity.java:169-178).
        if state.full_set() {
            let eye_rgb = rainbow_eye_rgb(time);
            draw.unlit(true);
            draw_on_part(draw, model, "head", &baked.overlay_outer.headwear, TEX_EYES, eye_rgb);
            draw.unlit(false);
        }

        // 5. Flying wings attached to posed body (ModelArmorInfinity.java:186-220).
        if state.has_chest && state.is_flying {
            let wing_cosmic = TEX_WING_COSMIC[frame];
            draw_on_part(draw, model, "body", &baked.outer.left_wing, TEX_WING, 0xFF_FFFF);
            draw_on_part(draw, model, "body", &baked.outer.right_wing, TEX_WING, 0xFF_FFFF);
            draw_on_part(draw, model, "body", &baked.overlay_outer.left_wing, wing_cosmic, 0xFF_FFFF);
            draw_on_part(draw, model, "body", &baked.overlay_outer.right_wing, wing_cosmic, 0xFF_FFFF);

            if pulse > 0.05 {
                draw.unlit(true);
                draw_on_part(draw, model, "body", &baked.overlay_outer.left_wing, TEX_WING_GLOW, 0xD6_FFF2);
                draw_on_part(draw, model, "body", &baked.overlay_outer.right_wing, TEX_WING_GLOW, 0xD6_FFF2);
                draw.unlit(false);
            }
        }

        Ok(())
    }
}

pub(crate) fn register_state_modifiers(event: &mut RegisterRenderStateModifiersEvent<'_>) {
    let modifier: Arc<dyn EntityRenderStateModifier> = Arc::new(InfinityArmorModifier);
    for target in [
        LayerTarget::Player(PlayerModel::Wide),
        LayerTarget::Player(PlayerModel::Slim),
    ] {
        let _ = event.modifiers.register(target, modifier.clone());
    }
}

pub(crate) fn register_entity_layers(event: &mut RegisterEntityLayersEvent<'_>) {
    let layer: Arc<dyn EntityRenderLayer> = Arc::new(InfinityArmorLayer);
    for target in [
        LayerTarget::Player(PlayerModel::Wide),
        LayerTarget::Player(PlayerModel::Slim),
    ] {
        for slot in [
            ArmorLayerSlot::Head,
            ArmorLayerSlot::Chest,
            ArmorLayerSlot::Legs,
            ArmorLayerSlot::Feet,
        ] {
            for pass in [ArmorLayerPass::Base, ArmorLayerPass::Glint, ArmorLayerPass::Trim] {
                let stock_layer = StockLayer::Armor(slot, pass);
                if event.layers.stock_layers(&target).contains(&stock_layer) {
                    let _ = event.layers.hide(target.clone(), stock_layer);
                }
            }
        }
        let _ = event.layers.add(target, layer.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_to_rgb_matches_primary_rainbow_points() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), 0xFF_0000);
        assert_eq!(hsv_to_rgb(2.0, 1.0, 1.0), 0x00_FF00);
        assert_eq!(hsv_to_rgb(4.0, 1.0, 1.0), 0x00_00FF);
        assert_eq!(hsv_to_rgb(-1.0, 1.0, 0.5), 0x80_8080);
    }

    #[test]
    fn cosmic_frame_wraps_over_8_frames() {
        assert_eq!(cosmic_frame_index(0), 0);
        assert_eq!(cosmic_frame_index(2), 1);
        assert_eq!(cosmic_frame_index(16), 0);
        assert_eq!(cosmic_frame_index(18), 1);
    }
}
