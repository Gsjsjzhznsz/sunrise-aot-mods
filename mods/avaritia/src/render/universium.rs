//! World cosmic shader pipeline (`avaritia:universium`): ports GTNHLib's `UniversiumShader`
//! (LGPL-3.0 GLSL in `shaders/universium.{vsh,fsh}`) as a Sunrise core `RenderPipeline`.
//!
//! Because Sunrise at pin `814d486` does not yet honour `RenderSetup.pipeline` or custom
//! textures/uniforms on GUI/hand item draws or posed entity layers (see `docs/engine-checks.md`
//! section 1 and `docs/issues/render-pipeline-items.md`), GUI/hand items and worn armour use
//! animated masked sprites while this live GLSL pipeline runs on world draws — specifically
//! on dropped cosmic Avaritia items in `submit_custom_geometry`, positioned in the exact
//! vanilla 26.3 `ItemEntityRenderer` transform (bob, spin, ground display transform, and
//! multi-copy stack layout) with back-face culling and a small reversed-Z depth bias so the
//! mask sprite sits flush on the item's own front and back faces.

use mod_api::*;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const PIPELINE_ID: &str = "avaritia:universium";
const SHADER_ID: &str = "avaritia:core/universium";
const COSMIC_STARS_ID: &str = "avaritia:misc/cosmic_stars";
const ITEM_ENTITY_KIND: &str = "minecraft:item";

/// Reversed-Z polygon offset lifting the mask quads cleanly onto the coplanar item faces
/// without z-fighting while keeping world blocks in front of the item fully occluding.
const MASK_DEPTH_BIAS_CONSTANT: i32 = 4;
const MASK_DEPTH_BIAS_SLOPE: f32 = 1.0;

/// Extruded `builtin/generated` item layer thickness in `[0, 1]` block units
/// (`from.z = 7.5/16`, `to.z = 8.5/16` in `sunrise-assets/src/item_bake.rs:299-300`).
const GENERATED_Z_MIN: f32 = 7.5 / 16.0;
const GENERATED_Z_MAX: f32 = 8.5 / 16.0;

/// Vanilla `ItemEntityRenderer` ground offset added above `-lo.y` (`item_draw.rs:1334`).
const GROUND_BASE_OFFSET_Y: f32 = 0.0625;

/// `Mth.SIN` table scale (`65536 / (2 * PI)`), matching `sunrise-core/src/geometry/trig.rs:6`.
const MTH_SIN_SCALE: f64 = 10430.378350470453;

/// Pulse frame sequence shared by all 9-frame cosmic item masks (`*_mask.png.mcmeta`, frametime 1).
const PULSE_MASK_FRAMES: [u32; 30] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 5, 6, 7, 8, 7, 6, 5, 4, 4, 3, 3, 2, 2, 2, 1, 1, 1,
];

/// Cap on cached per-entity `bob_offset` entries to prevent unbounded growth across long sessions.
const MAX_CACHED_BOB_OFFSETS: usize = 512;

/// Debug switch: `AVARITIA_DISABLE_UNIVERSIUM=1` suppresses dropped-item universium draws so
/// in-game screenshot checks can diff shader-on vs shader-off frames at identical poses.
fn universium_disabled() -> bool {
    static DISABLED: OnceLock<bool> = OnceLock::new();
    *DISABLED.get_or_init(|| std::env::var_os("AVARITIA_DISABLE_UNIVERSIUM").is_some_and(|v| v == "1"))
}

/// Matches Sunrise's `SUNRISE_STILL=1` switch (`sunrise-sim/src/clock.rs:9`).
fn sunrise_still() -> bool {
    static STILL: OnceLock<bool> = OnceLock::new();
    *STILL.get_or_init(|| std::env::var_os("SUNRISE_STILL").is_some_and(|v| v == "1"))
}

/// Vanilla quantized float sine (`Mth.sin`), matching `sunrise-core/src/geometry/trig.rs:12-22`.
pub(crate) fn mth_sin(angle: f64) -> f32 {
    static TABLE: OnceLock<Box<[f32]>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        (0..65536)
            .map(|i| (f64::from(i) / MTH_SIN_SCALE).sin() as f32)
            .collect::<Vec<_>>()
            .into_boxed_slice()
    });
    table[((angle * MTH_SIN_SCALE) as i64 & 65535) as usize]
}

/// Java `LegacyRandomSource` (48-bit LCG), matching `sunrise-core/src/random.rs:151-200`.
#[derive(Clone, Debug)]
pub(crate) struct LegacyRandom {
    state: u64,
}

impl LegacyRandom {
    const MULTIPLIER: u64 = 0x5_deec_e66d;
    const MASK: u64 = (1 << 48) - 1;

    pub(crate) fn new(seed: i64) -> Self {
        Self {
            state: (seed as u64 ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    fn bits(&mut self, count: u32) -> i32 {
        self.state = self.state.wrapping_mul(Self::MULTIPLIER).wrapping_add(11) & Self::MASK;
        (self.state >> (48 - count)) as i32
    }

    pub(crate) fn next_int(&mut self) -> i32 {
        self.bits(32)
    }

    pub(crate) fn next_float(&mut self) -> f32 {
        self.bits(24) as f32 * (1.0 / (1u32 << 24) as f32)
    }
}

/// Client `ItemEntity` RNG seed (`sunrise-sim/src/motion.rs:70-78`).
pub(crate) fn entity_random(id: u32, position: [f64; 3]) -> LegacyRandom {
    let mut random = LegacyRandom::new(
        i64::from(id).wrapping_mul(0x5DEE_CE66D)
            ^ (position[0].to_bits() as i64)
            ^ (position[2].to_bits() as i64).rotate_left(17),
    );
    let _ = random.next_int();
    random
}

/// Client `ItemEntity.bobOffs` (`sunrise-client-gameplay/src/game/items/item_entities_client.rs:7-14`).
/// Under `SUNRISE_STILL=1` Sunrise seeds from position alone (id 0); otherwise from `(id, spawn_pos)`.
pub(crate) fn item_bob_offset(id: u32, spawn_pos: [f64; 3], still: bool) -> f32 {
    let drawn = if still {
        entity_random(0, spawn_pos).next_float()
    } else {
        entity_random(id, spawn_pos).next_float()
    };
    drawn * std::f32::consts::PI * 2.0
}

/// `ItemEntityRenderer` vertical bob (`item_render.rs:2403-2408`).
pub(crate) fn item_bob(age_in_ticks: f32, bob_offset: f32) -> f32 {
    mth_sin(f64::from(age_in_ticks / 10.0 + bob_offset)) * 0.1 + 0.1
}

/// `ItemEntity.getSpin` in radians (`item_render.rs:2398-2400`).
pub(crate) fn item_spin(age_in_ticks: f32, bob_offset: f32) -> f32 {
    age_in_ticks / 20.0 + bob_offset
}

/// `ItemClusterRenderState.getRenderedAmount` (`item_render.rs:2411-2419`).
pub(crate) fn rendered_amount(count: u32) -> u32 {
    match count {
        0..=1 => 1,
        2..=16 => 2,
        17..=32 => 3,
        33..=48 => 4,
        _ => 5,
    }
}

/// Model `display.ground` transform in block units (`translation` already divided by 16).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroundTransform {
    pub translation: [f32; 3],
    pub scale: [f32; 3],
}

impl GroundTransform {
    /// `minecraft:item/generated` (inherited by `minecraft:item/handheld` and `minecraft:item/bow`):
    /// `rotation: [0, 0, 0]`, `translation: [0, 2, 0]` (= 0.125 blocks), `scale: [0.5, 0.5, 0.5]`.
    pub(crate) const GENERATED: Self = Self {
        translation: [0.0, 2.0 / 16.0, 0.0],
        scale: [0.5, 0.5, 0.5],
    };

    /// Apply `ItemTransform.apply` (`Translate(t) * Scale(s) * Translate(-0.5, -0.5, -0.5)`)
    /// to a model-space point in `[0, 1]^3` (`sunrise-assets/src/item_bake.rs:104-123`).
    pub(crate) fn apply_point(self, p: [f32; 3]) -> [f32; 3] {
        [
            (p[0] - 0.5) * self.scale[0] + self.translation[0],
            (p[1] - 0.5) * self.scale[1] + self.translation[1],
            (p[2] - 0.5) * self.scale[2] + self.translation[2],
        ]
    }

    /// Bounding box `(lo, hi)` of a `builtin/generated` extruded sprite (`x,y in 0..1`, `z in 7.5/16..8.5/16`).
    pub(crate) fn generated_bounds(self) -> ([f32; 3], [f32; 3]) {
        let lo = self.apply_point([0.0, 0.0, GENERATED_Z_MIN]);
        let hi = self.apply_point([1.0, 1.0, GENERATED_Z_MAX]);
        (lo, hi)
    }
}

/// Multi-copy local offsets in spun item space (`ItemEntityRenderer.submitMultipleFromCount`,
/// `item_render.rs:2454-2487`) for a model of Z thickness `depth`.
pub(crate) fn cluster_copy_offsets(amount: u32, seed: i64, depth: f32) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(amount as usize);
    if amount == 0 {
        return out;
    }
    let mut random = LegacyRandom::new(seed);
    let mut next = || random.next_float() * 2.0 - 1.0;
    if depth > 0.0625 {
        out.push([0.0, 0.0, 0.0]);
        for _ in 1..amount {
            out.push([next() * 0.15, next() * 0.15, next() * 0.15]);
        }
    } else {
        let step = depth * 1.5;
        let z0 = -(step * (amount - 1) as f32 / 2.0);
        out.push([0.0, 0.0, z0]);
        for i in 1..amount {
            let x = next() * 0.15 * 0.5;
            let y = next() * 0.15 * 0.5;
            out.push([x, y, z0 + i as f32 * step]);
        }
    }
    out
}

/// One front (`+Z`, South) and back (`-Z`, North) quad pair for a single copy of a dropped
/// `builtin/generated` item, transformed into camera-relative world coordinates.
///
/// Vertex order for each quad is CCW from its outward normal:
/// - `front` (`+Z`): top-left, bottom-left, bottom-right, top-right (`uv`: `(0,v0), (0,v1), (1,v1), (1,v0)`).
/// - `back`  (`-Z`): top-right, bottom-right, bottom-left, top-left (`uv`: `(1,v0), (1,v1), (0,v1), (0,v0)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DroppedMaskCopyQuads {
    pub front: [[f32; 3]; 4],
    pub back: [[f32; 3]; 4],
}

/// Transform a local point by `Translate(rel_pos + [0, bob + min_offset_y, 0]) * RotateY(spin) * Translate(copy_offset)`.
fn transform_item_point(
    rel_pos: [f32; 3],
    y_lift: f32,
    sin_spin: f32,
    cos_spin: f32,
    copy_offset: [f32; 3],
    local: [f32; 3],
) -> [f32; 3] {
    let lx = local[0] + copy_offset[0];
    let ly = local[1] + copy_offset[1];
    let lz = local[2] + copy_offset[2];
    // Right-handed Y rotation (`glam::Mat4::from_rotation_y(spin)`):
    // x' = x * cos + z * sin, z' = -x * sin + z * cos.
    let rx = lx * cos_spin + lz * sin_spin;
    let rz = -lx * sin_spin + lz * cos_spin;
    [rel_pos[0] + rx, rel_pos[1] + y_lift + ly, rel_pos[2] + rz]
}

/// Compute camera-relative front and back mask quads for every copy of a dropped cosmic item,
/// reproducing `ItemEntityRenderer` (`item_draw.rs:1332-1362`).
pub(crate) fn dropped_item_mask_quads(
    entity_pos: [f64; 3],
    cam_pos: [f64; 3],
    age_in_ticks: f32,
    bob_offset: f32,
    count: u32,
    seed: i64,
    ground: GroundTransform,
) -> Vec<DroppedMaskCopyQuads> {
    let (lo, hi) = ground.generated_bounds();
    let min_offset_y = -lo[1] + GROUND_BASE_OFFSET_Y;
    let bob = item_bob(age_in_ticks, bob_offset);
    let spin = item_spin(age_in_ticks, bob_offset);
    let (sin_spin, cos_spin) = spin.sin_cos();
    let rel_pos = [
        (entity_pos[0] - cam_pos[0]) as f32,
        (entity_pos[1] - cam_pos[1]) as f32,
        (entity_pos[2] - cam_pos[2]) as f32,
    ];
    let y_lift = bob + min_offset_y;
    let depth = hi[2] - lo[2];
    let amount = rendered_amount(count);
    let copy_offsets = cluster_copy_offsets(amount, seed, depth);

    // Model-space front (+Z, South) and back (-Z, North) quad corners after GroundTransform.
    let front_local = [
        [lo[0], hi[1], hi[2]], // top-left
        [lo[0], lo[1], hi[2]], // bottom-left
        [hi[0], lo[1], hi[2]], // bottom-right
        [hi[0], hi[1], hi[2]], // top-right
    ];
    let back_local = [
        [hi[0], hi[1], lo[2]], // top-right
        [hi[0], lo[1], lo[2]], // bottom-right
        [lo[0], lo[1], lo[2]], // bottom-left
        [lo[0], hi[1], lo[2]], // top-left
    ];

    copy_offsets
        .into_iter()
        .map(|copy_offset| DroppedMaskCopyQuads {
            front: front_local
                .map(|p| transform_item_point(rel_pos, y_lift, sin_spin, cos_spin, copy_offset, p)),
            back: back_local
                .map(|p| transform_item_point(rel_pos, y_lift, sin_spin, cos_spin, copy_offset, p)),
        })
        .collect()
}

/// Select the mask texture frame index from the client animation clock (ticks), matching the
/// 30-entry pulse sequence in `*_mask.png.mcmeta` for 9-frame masks.
pub(crate) fn mask_frame_index(frame_count: u32, animation_time_ticks: f64) -> u32 {
    if frame_count <= 1 {
        return 0;
    }
    let tick = animation_time_ticks.floor().max(0.0) as usize;
    if frame_count == 9 {
        PULSE_MASK_FRAMES[tick % PULSE_MASK_FRAMES.len()]
    } else {
        (tick as u32) % frame_count
    }
}

/// Std140 uniform block matching `UniversiumParams` in `shaders/universium.fsh` (5 x vec4 = 80 bytes).
#[derive(Clone, Copy, Debug)]
pub(crate) struct UniversiumParams {
    pub light_level: [f32; 3],
    pub time: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub external_scale: f32,
    pub lightmix: f32,
    pub star_color_mul: [f32; 3],
    pub opacity: f32,
    pub star_color_base: [f32; 3],
    pub bg_color: [f32; 3],
}

impl UniversiumParams {
    pub(crate) const BYTE_LEN: u32 = 80;

    /// Build frame parameters matching `UniversiumShader.java:112-164`.
    pub(crate) fn for_world_frame(sys_ms: u128, yaw_deg: f32, pitch_deg: f32) -> Self {
        let time = ((sys_ms % 600_000) as f32) / 50.0;
        let pulse = ((sys_ms % 20_000) as f32) / 20_000.0;
        let angle = pulse * std::f32::consts::TAU;
        Self {
            light_level: [1.0, 1.0, 1.0],
            time,
            yaw: yaw_deg.to_radians(),
            pitch: -pitch_deg.to_radians(),
            external_scale: 1.0,
            lightmix: 0.2,
            star_color_mul: [0.3, 0.4, 0.3],
            opacity: 1.0,
            star_color_base: [0.4, 0.6, 0.7],
            bg_color: [
                0.1,
                angle.sin() * 0.075 + 0.225,
                angle.cos() * 0.05 + 0.3,
            ],
        }
    }

    pub(crate) fn to_bytes(&self) -> [u8; 80] {
        let floats: [f32; 20] = [
            self.light_level[0],
            self.light_level[1],
            self.light_level[2],
            self.time,
            self.yaw,
            self.pitch,
            self.external_scale,
            self.lightmix,
            self.star_color_mul[0],
            self.star_color_mul[1],
            self.star_color_mul[2],
            self.opacity,
            self.star_color_base[0],
            self.star_color_base[1],
            self.star_color_base[2],
            0.0,
            self.bg_color[0],
            self.bg_color[1],
            self.bg_color[2],
            0.0,
        ];
        let mut out = [0u8; 80];
        for (i, f) in floats.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&f.to_le_bytes());
        }
        out
    }
}

/// Mask standalone texture id and frame count for dropped cosmic items.
pub(crate) fn cosmic_world_mask(item_id: &str, cluster_total: i32) -> Option<(&'static str, u32)> {
    match item_id {
        "avaritia:infinity_sword" => Some(("avaritia:item/infinity_sword_mask", 9)),
        "avaritia:infinity_bow" => Some(("avaritia:item/infinity_bow_standby_mask", 9)),
        "avaritia:infinity_helm" => Some(("avaritia:item/infinity_armor_0_mask", 1)),
        "avaritia:infinity_chest" => Some(("avaritia:item/infinity_armor_1_mask", 9)),
        "avaritia:infinity_pants" => Some(("avaritia:item/infinity_armor_2_mask", 9)),
        "avaritia:infinity_shoes" => Some(("avaritia:item/infinity_armor_3_mask", 1)),
        crate::cluster::ITEM if cluster_total >= crate::cluster::MAX_NORMAL_CAPACITY => {
            Some(("avaritia:item/mattercluster_full_mask", 1))
        }
        crate::cluster::ITEM => Some(("avaritia:item/mattercluster_mask", 1)),
        _ => None,
    }
}

/// Parsed fields of a client-side `minecraft:item` entity's NBT compound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DroppedItemNbt {
    pub item_id: String,
    pub count: u32,
    pub damage: i32,
    pub age: i32,
    pub cluster_total: i32,
}

/// Extracts item metadata and client `Age` from a `minecraft:item` entity's NBT compound.
///
/// Sunrise at pin `814d486` returns `None` from `ClientHost::item_entity(entity)` (`client_item_entity`),
/// whereas `EntityRef::client_nbt(host)` encodes `Target::Item` via `item_entity_to_nbt`, exposing
/// `Age`, `Item.id`, `Item.count`, `Item.components["minecraft:damage"]`, and
/// `Item.components["minecraft:custom_data"].clusteritems.total`.
pub(crate) fn parse_dropped_item_nbt(entity_nbt: &Compound) -> Option<DroppedItemNbt> {
    let Tag::Compound(item) = entity_nbt.get(&JavaString::from("Item"))? else {
        return None;
    };
    let Tag::String(id_raw) = item.get(&JavaString::from("id"))? else {
        return None;
    };
    let item_id = id_raw.to_string().ok()?;
    let count = match item.get(&JavaString::from("count")) {
        Some(Tag::Int(n)) if *n > 0 => *n as u32,
        Some(Tag::Byte(n)) if *n > 0 => *n as u32,
        _ => 1,
    };
    let age = match entity_nbt.get(&JavaString::from("Age")) {
        Some(Tag::Short(a)) => i32::from(*a),
        Some(Tag::Int(a)) => *a,
        _ => 0,
    };
    let components = match item.get(&JavaString::from("components")) {
        Some(Tag::Compound(c)) => Some(c),
        _ => None,
    };
    let damage = components
        .and_then(|c| c.get(&JavaString::from("minecraft:damage")))
        .and_then(|t| match t {
            Tag::Int(n) => Some(*n),
            _ => None,
        })
        .unwrap_or(0);
    let cluster_total = if item_id == crate::cluster::ITEM {
        components
            .and_then(|c| c.get(&JavaString::from(crate::cluster::CUSTOM_DATA)))
            .and_then(|t| match t {
                Tag::Compound(c) => c.get(&JavaString::from(crate::cluster::MAINTAG)),
                _ => None,
            })
            .and_then(|t| match t {
                Tag::Compound(c) => c.get(&JavaString::from(crate::cluster::MAINCOUNTTAG)),
                _ => None,
            })
            .and_then(|t| match t {
                Tag::Int(n) => Some(*n),
                _ => None,
            })
            .unwrap_or(0)
    } else {
        0
    };
    Some(DroppedItemNbt {
        item_id,
        count,
        damage,
        age,
        cluster_total,
    })
}

/// Per-frame extracted pose captured from Sunrise's `minecraft:item` render-state modifier.
#[derive(Clone, Copy, Debug)]
struct FrameDrop {
    position: [f64; 3],
    age: f32,
}

#[derive(Default)]
struct DropTracker {
    /// Interpolated `(position, age)` captured during this frame's `item_entity_geometry`.
    frame_drops: HashMap<u32, FrameDrop>,
    /// Cached `bobOffs` per entity id, computed from `(id, first_seen_position)` matching
    /// `mod_client.rs:1198-1203`.
    bob_offsets: HashMap<u32, f32>,
}

impl DropTracker {
    fn bob_offset_for(&mut self, id: u32, pos: [f64; 3]) -> f32 {
        if let Some(&bob) = self.bob_offsets.get(&id) {
            return bob;
        }
        if self.bob_offsets.len() >= MAX_CACHED_BOB_OFFSETS {
            self.bob_offsets.clear();
        }
        let bob = item_bob_offset(id, pos, sunrise_still());
        self.bob_offsets.insert(id, bob);
        bob
    }
}

struct ItemDropStateModifier {
    tracker: Arc<Mutex<DropTracker>>,
}

impl EntityRenderStateModifier for ItemDropStateModifier {
    fn modify(
        &self,
        _host: &dyn ClientHost,
        _entity: Option<EntityRef>,
        state: &mut EntityRenderState,
    ) {
        if let Ok(mut tracker) = self.tracker.lock() {
            tracker.bob_offset_for(state.id, state.position);
            tracker.frame_drops.insert(
                state.id,
                FrameDrop {
                    position: state.position,
                    age: state.age,
                },
            );
        }
    }
}

pub(crate) struct UniversiumState {
    pipeline: Mutex<Option<RenderPipelineRef>>,
    tracker: Arc<Mutex<DropTracker>>,
    warned_draw_err: AtomicBool,
}

impl Default for UniversiumState {
    fn default() -> Self {
        Self {
            pipeline: Mutex::new(None),
            tracker: Arc::new(Mutex::new(DropTracker::default())),
            warned_draw_err: AtomicBool::new(false),
        }
    }
}

impl UniversiumState {
    pub(crate) fn register_state_modifiers(&self, event: &mut RegisterRenderStateModifiersEvent<'_>) {
        let _ = event.modifiers.register(
            LayerTarget::Entity(ITEM_ENTITY_KIND.to_owned()),
            Arc::new(ItemDropStateModifier {
                tracker: Arc::clone(&self.tracker),
            }),
        );
    }

    pub(crate) fn register_pipeline(&self, event: &mut RegisterRenderPipelinesEvent<'_>) {
        let Ok(id) = Identifier::parse(PIPELINE_ID) else { return };
        let Ok(shader) = Identifier::parse(SHADER_ID) else { return };
        let Ok(vertex_fmt) = VertexFormat::builder(VertexStepMode::Vertex)
            .attribute("Position", VertexAttributeFormat::Float32x3)
            .attribute("UV0", VertexAttributeFormat::Float32x2)
            .attribute("Color", VertexAttributeFormat::Float32x4)
            .build()
        else {
            return;
        };

        let mask_sampler = Sampler::new(SamplerFilter::Nearest, SamplerAddress::ClampToEdge);
        let star_sampler = Sampler::new(SamplerFilter::Nearest, SamplerAddress::Repeat);

        event.register(
            RenderPipeline::new(id, shader, PipelineBlend::Translucent, WorldDepth::Tested)
                .cull(true)
                .depth_bias(MASK_DEPTH_BIAS_CONSTANT, MASK_DEPTH_BIAS_SLOPE)
                .topology(PrimitiveTopology::Triangles)
                .vertex_binding(0, vertex_fmt)
                .uniform_buffer("UniversiumParams", UniversiumParams::BYTE_LEN)
                .sampler("maskTexture", mask_sampler)
                .sampler("cosmicTexture", star_sampler),
        );
    }

    pub(crate) fn resolve(&self, assets: &dyn RenderAssets) {
        let Ok(id) = Identifier::parse(PIPELINE_ID) else { return };
        let handle = assets.render_pipeline(&id).ok();
        if let Ok(mut guard) = self.pipeline.lock() {
            *guard = handle;
        }
    }

    pub(crate) fn submit_world_drops(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        if universium_disabled() {
            if let Ok(mut tracker) = self.tracker.lock() {
                tracker.frame_drops.clear();
            }
            return;
        }
        let Some(pipeline) = self.pipeline.lock().ok().and_then(|g| *g) else { return };
        let Some(camera) = host.camera() else { return };
        let Some(player) = host.local_player() else { return };
        let Some(level) = player.entity().level(host) else { return };
        let Ok(stars_id) = Identifier::parse(COSMIC_STARS_ID) else { return };

        let cam_pos = event.view.camera_position();
        let partial_tick = event.view.partial_tick;
        let radius = 32.0;
        let min = [cam_pos[0] - radius, cam_pos[1] - radius, cam_pos[2] - radius];
        let max = [cam_pos[0] + radius, cam_pos[1] + radius, cam_pos[2] + radius];

        struct DropDraw {
            quads: Vec<DroppedMaskCopyQuads>,
            mask_id: &'static str,
            frame_count: u32,
            opacity: f32,
        }

        let mut drops = Vec::new();
        let _ = level.visit_entities_in(host, min, max, &mut |entity| {
            let is_item = entity
                .kind(host)
                .and_then(|k| k.id(host))
                .is_some_and(|id| id == ITEM_ENTITY_KIND);
            if !is_item {
                return ControlFlow::Continue(());
            }
            let Some(nbt) = entity.client_nbt(host) else {
                return ControlFlow::Continue(());
            };
            let Some(parsed) = parse_dropped_item_nbt(&nbt) else {
                return ControlFlow::Continue(());
            };
            let opacity = if parsed.item_id == crate::cluster::ITEM {
                crate::cluster::mask_opacity(parsed.cluster_total)
            } else {
                1.0
            };
            let Some((mask_id, frame_count)) = cosmic_world_mask(&parsed.item_id, parsed.cluster_total)
            else {
                return ControlFlow::Continue(());
            };
            if opacity <= 0.0 {
                return ControlFlow::Continue(());
            }

            let entity_id = entity.id();
            let (pos, age, bob_offset) = {
                let mut tracker = match self.tracker.lock() {
                    Ok(g) => g,
                    Err(_) => return ControlFlow::Continue(()),
                };
                let (pos, age) = if let Some(frame) = tracker.frame_drops.get(&entity_id).copied() {
                    (frame.position, frame.age)
                } else if let Some(p) = entity.position(host) {
                    (p, parsed.age as f32 + partial_tick)
                } else {
                    return ControlFlow::Continue(());
                };
                let bob = tracker.bob_offset_for(entity_id, pos);
                (pos, age, bob)
            };

            let quads = dropped_item_mask_quads(
                pos,
                cam_pos,
                age,
                bob_offset,
                parsed.count,
                i64::from(parsed.damage),
                GroundTransform::GENERATED,
            );
            drops.push(DropDraw {
                quads,
                mask_id,
                frame_count,
                opacity,
            });
            ControlFlow::Continue(())
        });

        if let Ok(mut tracker) = self.tracker.lock() {
            tracker.frame_drops.clear();
        }

        if drops.is_empty() {
            return;
        }

        let sys_ms = if sunrise_still() {
            (event.view.animation_time.max(0.0) * 50.0) as u128
        } else {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        };
        let base_params = UniversiumParams::for_world_frame(sys_ms, camera.yaw, camera.pitch);

        for drop in drops {
            let Ok(mask_id) = Identifier::parse(drop.mask_id) else { continue };
            let f = mask_frame_index(drop.frame_count, event.view.animation_time);
            let v0 = f as f32 / drop.frame_count as f32;
            let v1 = (f + 1) as f32 / drop.frame_count as f32;

            let mut params = base_params;
            params.opacity = drop.opacity;
            let uniform_bytes = params.to_bytes();

            let front_uvs = [[0.0f32, v0], [0.0, v1], [1.0, v1], [1.0, v0]];
            let back_uvs = [[1.0f32, v0], [1.0, v1], [0.0, v1], [0.0, v0]];

            let mut vbytes = Vec::with_capacity(drop.quads.len() * 8 * 36);
            let mut ibytes = Vec::with_capacity(drop.quads.len() * 12 * 2);
            for (ci, copy) in drop.quads.iter().enumerate() {
                let base_vertex = (ci * 8) as u16;
                for (p, uv) in copy.front.iter().zip(front_uvs.iter()) {
                    push_vertex(&mut vbytes, *p, *uv);
                }
                for (p, uv) in copy.back.iter().zip(back_uvs.iter()) {
                    push_vertex(&mut vbytes, *p, *uv);
                }
                for idx in [0u16, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7] {
                    ibytes.extend_from_slice(&(base_vertex + idx).to_le_bytes());
                }
            }

            let index_count = (drop.quads.len() * 12) as u32;
            let bindings = DrawBindings::new()
                .inline_uniform("UniversiumParams", &uniform_bytes)
                .texture("maskTexture", TextureSource::StandaloneTexture(&mask_id))
                .texture("cosmicTexture", TextureSource::StandaloneTexture(&stars_id));

            if let Err(err) = event.draw.draw_vertices(
                pipeline,
                &[&vbytes],
                Some((IndexFormat::Uint16, &ibytes)),
                MeshDraw::indexed(0..index_count, 0),
                &bindings,
            ) && !self.warned_draw_err.swap(true, Ordering::Relaxed)
            {
                eprintln!("[avaritia] universium draw_vertices failed: {err:?}");
            }
        }
    }
}

fn push_vertex(out: &mut Vec<u8>, pos: [f32; 3], uv: [f32; 2]) {
    let vals: [f32; 9] = [pos[0], pos[1], pos[2], uv[0], uv[1], 1.0, 1.0, 1.0, 1.0];
    for val in vals {
        out.extend_from_slice(&val.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) {
        assert!((a - b).abs() <= eps, "expected {a} ~= {b} (eps {eps})");
    }

    fn approx3(a: [f32; 3], b: [f32; 3], eps: f32) {
        for i in 0..3 {
            assert!(
                (a[i] - b[i]).abs() <= eps,
                "axis {i}: expected {:?} ~= {:?} (eps {eps})",
                a,
                b
            );
        }
    }

    #[test]
    fn universium_params_pack_to_80_std140_bytes() {
        let mut p = UniversiumParams::for_world_frame(5_000, 90.0, 45.0);
        p.opacity = 0.65;
        let bytes = p.to_bytes();
        assert_eq!(bytes.len(), UniversiumParams::BYTE_LEN as usize);
        let f = |slot: usize| f32::from_le_bytes(bytes[slot * 4..(slot + 1) * 4].try_into().unwrap());
        // vec4 lightAndTime (0..16)
        assert_eq!([f(0), f(1), f(2)], [1.0, 1.0, 1.0]);
        approx(f(3), 100.0, 1e-4);
        // vec4 cameraAndScale (16..32)
        approx(f(4), std::f32::consts::FRAC_PI_2, 1e-4);
        approx(f(5), -std::f32::consts::FRAC_PI_4, 1e-4);
        approx(f(6), 1.0, 1e-6);
        approx(f(7), 0.2, 1e-6);
        // vec4 starColorMulAndOp (32..48)
        approx(f(8), 0.3, 1e-6);
        approx(f(9), 0.4, 1e-6);
        approx(f(10), 0.3, 1e-6);
        approx(f(11), 0.65, 1e-6);
        // vec4 starColorBase (48..64)
        approx(f(12), 0.4, 1e-6);
        approx(f(13), 0.6, 1e-6);
        approx(f(14), 0.7, 1e-6);
        assert_eq!(f(15), 0.0);
        // vec4 bgColor (64..80): at sys_ms = 5_000, pulse = 0.25 -> sin(pi/2) = 1, cos(pi/2) = 0
        approx(f(16), 0.1, 1e-6);
        approx(f(17), 0.3, 1e-5);
        approx(f(18), 0.3, 1e-5);
        assert_eq!(f(19), 0.0);
    }

    #[test]
    fn parse_dropped_item_nbt_reads_cosmic_items_age_count_and_cluster_totals() {
        let sword = Compound::from([
            ("Age".into(), Tag::Short(42)),
            (
                "Item".into(),
                Tag::Compound(Compound::from([
                    ("id".into(), Tag::String("avaritia:infinity_sword".into())),
                    ("count".into(), Tag::Int(1)),
                ])),
            ),
        ]);
        assert_eq!(
            parse_dropped_item_nbt(&sword),
            Some(DroppedItemNbt {
                item_id: "avaritia:infinity_sword".into(),
                count: 1,
                damage: 0,
                age: 42,
                cluster_total: 0,
            })
        );

        let cluster = Compound::from([
            ("Age".into(), Tag::Short(7)),
            (
                "Item".into(),
                Tag::Compound(Compound::from([
                    ("id".into(), Tag::String(crate::cluster::ITEM.into())),
                    ("count".into(), Tag::Int(3)),
                    (
                        "components".into(),
                        Tag::Compound(Compound::from([
                            ("minecraft:damage".into(), Tag::Int(5)),
                            (
                                crate::cluster::CUSTOM_DATA.into(),
                                Tag::Compound(Compound::from([(
                                    crate::cluster::MAINTAG.into(),
                                    Tag::Compound(Compound::from([(
                                        crate::cluster::MAINCOUNTTAG.into(),
                                        Tag::Int(4096),
                                    )])),
                                )])),
                            ),
                        ])),
                    ),
                ])),
            ),
        ]);
        assert_eq!(
            parse_dropped_item_nbt(&cluster),
            Some(DroppedItemNbt {
                item_id: crate::cluster::ITEM.into(),
                count: 3,
                damage: 5,
                age: 7,
                cluster_total: 4096,
            })
        );

        assert_eq!(parse_dropped_item_nbt(&Compound::new()), None);
    }

    #[test]
    fn item_bob_and_spin_match_vanilla_26_3_formulas() {
        // Matches `sunrise-client/src/item_render.rs:3076-3078` test cases.
        approx(item_bob(15.0, 0.070_796_37), 0.2, 1e-6);
        approx(item_bob(0.0, 0.000_09), 0.1, 1e-6);
        approx(item_spin(20.0, 0.5), 1.5, 1e-6);
        approx(item_spin(0.0, 0.0), 0.0, 1e-6);
    }

    #[test]
    fn item_bob_offset_is_position_only_when_still_and_id_dependent_otherwise() {
        let at = [0.5, 64.0, 2.5];
        let s1 = item_bob_offset(17, at, true);
        let s2 = item_bob_offset(22, at, true);
        assert_eq!(s1, s2);
        assert!((0.0..std::f32::consts::TAU).contains(&s1));
        let n1 = item_bob_offset(17, at, false);
        let n2 = item_bob_offset(22, at, false);
        assert_ne!(n1, n2);
        assert!((0.0..std::f32::consts::TAU).contains(&n1));
    }

    #[test]
    fn quad_corners_at_zero_spin_and_bob_match_generated_ground_transform() {
        // At age=0, partial=0, bob_offset=0:
        //   bob = sin(0)*0.1 + 0.1 = 0.1
        //   spin = 0
        //   lo = (-0.25, -0.125, -0.015625), hi = (0.25, 0.375, 0.015625)
        //   min_offset_y = 0.125 + 0.0625 = 0.1875
        //   y_lift = 0.2875 -> y spans [0.1625, 0.6625], x spans [-0.25, 0.25], z = +/-0.015625.
        let quads = dropped_item_mask_quads(
            [10.0, 64.0, -5.0],
            [10.0, 64.0, -5.0],
            0.0,
            0.0,
            1,
            0,
            GroundTransform::GENERATED,
        );
        assert_eq!(quads.len(), 1);
        let q = quads[0];
        approx3(q.front[0], [-0.25, 0.6625, 0.015625], 1e-6);
        approx3(q.front[1], [-0.25, 0.1625, 0.015625], 1e-6);
        approx3(q.front[2], [0.25, 0.1625, 0.015625], 1e-6);
        approx3(q.front[3], [0.25, 0.6625, 0.015625], 1e-6);

        approx3(q.back[0], [0.25, 0.6625, -0.015625], 1e-6);
        approx3(q.back[1], [0.25, 0.1625, -0.015625], 1e-6);
        approx3(q.back[2], [-0.25, 0.1625, -0.015625], 1e-6);
        approx3(q.back[3], [-0.25, 0.6625, -0.015625], 1e-6);
    }

    #[test]
    fn quad_corners_rotate_by_quarter_turn_around_y_and_bob_with_age_and_partial() {
        // age + partial = 10*PI -> spin = PI/2 (90 deg CCW around +Y), bob = sin(PI)*0.1 + 0.1 = 0.1.
        // Under RotateY(PI/2): (x, y, z) -> (z, y, -x).
        // Front top-left (-0.25, +0.375, +0.015625) -> (+0.015625, y_lift + 0.375, +0.25).
        let age = 10.0 * std::f32::consts::PI;
        let quads = dropped_item_mask_quads(
            [1.0, 2.0, 3.0],
            [0.0, 2.0, 0.0],
            age,
            0.0,
            1,
            0,
            GroundTransform::GENERATED,
        );
        assert_eq!(quads.len(), 1);
        let q = quads[0];
        let y_top = item_bob(age, 0.0) + 0.1875 + 0.375;
        let y_bot = item_bob(age, 0.0) + 0.1875 - 0.125;
        approx3(q.front[0], [1.0 + 0.015625, y_top, 3.0 + 0.25], 1e-5);
        approx3(q.front[1], [1.0 + 0.015625, y_bot, 3.0 + 0.25], 1e-5);
        approx3(q.front[2], [1.0 + 0.015625, y_bot, 3.0 - 0.25], 1e-5);
        approx3(q.front[3], [1.0 + 0.015625, y_top, 3.0 - 0.25], 1e-5);
    }

    #[test]
    fn multi_copy_stack_emits_vanilla_rendered_amount_and_z_spacing() {
        assert_eq!(rendered_amount(1), 1);
        assert_eq!(rendered_amount(2), 2);
        assert_eq!(rendered_amount(16), 2);
        assert_eq!(rendered_amount(17), 3);
        assert_eq!(rendered_amount(33), 4);
        assert_eq!(rendered_amount(64), 5);

        // 32-item stack -> 3 copies spaced by depth * 1.5 = 0.03125 * 1.5 = 0.046875 along local Z,
        // centred around 0: z offsets -0.046875, 0.0, +0.046875.
        let quads = dropped_item_mask_quads(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0.0,
            0.0,
            32,
            1234,
            GroundTransform::GENERATED,
        );
        assert_eq!(quads.len(), 3);
        let step = 0.03125 * 1.5;
        approx(quads[0].front[0][2], 0.015625 - step, 1e-6);
        approx(quads[1].front[0][2], 0.015625, 1e-6);
        approx(quads[2].front[0][2], 0.015625 + step, 1e-6);
    }

    #[test]
    fn mask_frame_index_follows_mcmeta_pulse_sequence() {
        assert_eq!(mask_frame_index(1, 15.0), 0);
        assert_eq!(mask_frame_index(9, 0.0), 0);
        assert_eq!(mask_frame_index(9, 3.0), 1);
        assert_eq!(mask_frame_index(9, 16.0), 8);
        assert_eq!(mask_frame_index(9, 30.0), 0);
    }

    #[test]
    fn cosmic_world_masks_cover_all_cosmic_items() {
        assert_eq!(
            cosmic_world_mask("avaritia:infinity_sword", 0),
            Some(("avaritia:item/infinity_sword_mask", 9))
        );
        assert_eq!(
            cosmic_world_mask("avaritia:infinity_bow", 0),
            Some(("avaritia:item/infinity_bow_standby_mask", 9))
        );
        assert_eq!(
            cosmic_world_mask("avaritia:infinity_helm", 0),
            Some(("avaritia:item/infinity_armor_0_mask", 1))
        );
        let cap = crate::cluster::MAX_NORMAL_CAPACITY;
        assert_eq!(
            cosmic_world_mask(crate::cluster::ITEM, cap - 1),
            Some(("avaritia:item/mattercluster_mask", 1))
        );
        assert_eq!(
            cosmic_world_mask(crate::cluster::ITEM, cap),
            Some(("avaritia:item/mattercluster_full_mask", 1))
        );
        assert_eq!(cosmic_world_mask("avaritia:diamond_lattice", 0), None);
    }
}
