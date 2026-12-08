//! `TileEntityIronChestRenderer`: 1.7's `ModelChest` (the base, the lid and the knob on a 64x64 texture) in the tier's
//! texture, turned to the chest's facing, the lid swinging open as long as someone has the chest open, eased as Java
//! eases it; the crystal chest's eight biggest stacks turning inside it.
//!
//! The chest's item draws the same model closed (a `minecraft:special` item model of type `ironchest:chest`, baked
//! from the same parts), as the Java mod's item renderer drew the closed chest.

use crate::tiers::{TIERS, tier_of};
use mod_api::prelude::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// `ModelChest`'s boxes: (texOffs, box origin, box size, rotation point), all in texels.
const BOTTOM: ([i32; 2], [f32; 3], [f32; 3], [f32; 3]) = ([0, 19], [0.0, 0.0, 0.0], [14.0, 10.0, 14.0], [1.0, 6.0, 1.0]);
const LID: ([i32; 2], [f32; 3], [f32; 3], [f32; 3]) = ([0, 0], [0.0, -5.0, -14.0], [14.0, 5.0, 14.0], [1.0, 7.0, 15.0]);
const KNOB: ([i32; 2], [f32; 3], [f32; 3], [f32; 3]) = ([0, 0], [-1.0, -2.0, -15.0], [2.0, 4.0, 1.0], [8.0, 7.0, 15.0]);

fn one_box(b: ([i32; 2], [f32; 3], [f32; 3], [f32; 3])) -> ModelPart {
    let (tex, origin, size, pivot) = b;
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(
        root,
        "part",
        CubeListBuilder::create().tex_offs(tex[0], tex[1]).add_box(origin, size),
        PartPose::offset(pivot[0], pivot[1], pivot[2]),
    );
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

struct Model {
    bottom: ModelPart,
    lid: ModelPart,
    knob: ModelPart,
}

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| Model { bottom: one_box(BOTTOM), lid: one_box(LID), knob: one_box(KNOB) })
}

/// The renderer's turn for each facing: 2 (north) 180, 3 (south) 0, 4 (west) 90, 5 (east) -90.
fn turn(facing: &str) -> f32 {
    match facing {
        "north" => 180.0,
        "west" => 90.0,
        "east" => -90.0,
        _ => 0.0,
    }
}

/// Each chest's lid on this client: how far open (0 to 1), the time that was at, and where it was going.
static LIDS: Mutex<Option<HashMap<(String, [i32; 3]), (f32, f64, bool)>>> = Mutex::new(None);

/// `lidAngle` moves a tenth a tick towards open or shut.
pub(crate) fn lid_step(was: f32, open: bool, ticks: f64) -> f32 {
    let dt = ticks.clamp(0.0, 20.0) as f32;
    if open { (was + 0.1 * dt).min(1.0) } else { (was - 0.1 * dt).max(0.0) }
}

/// `lidangle = 1 - (1 - lid)^3`, as the renderer eases it.
pub(crate) fn eased(lid: f32) -> f32 {
    1.0 - (1.0 - lid).powi(3)
}

/// `shifts`: where the crystal chest's stacks turn (block units).
const SHIFTS: [[f32; 3]; 9] = [
    [0.3, 0.45, 0.3],
    [0.7, 0.45, 0.3],
    [0.3, 0.45, 0.7],
    [0.7, 0.45, 0.7],
    [0.3, 0.1, 0.3],
    [0.7, 0.1, 0.3],
    [0.3, 0.1, 0.7],
    [0.7, 0.1, 0.7],
    [0.5, 0.32, 0.5],
];

/// `timeD`: one turn every 0x3FFF ms, in degrees a tick.
const ITEM_SPIN: f32 = 360.0 / (16383.0 / 50.0);

pub(crate) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(tier) = tier_of(event.block) else { return };
    let t = &TIERS[tier];
    let open = crate::chest::is_open(event.entity.nbt());
    let now = event.draw.game_time() as f64 + f64::from(event.draw.partial());
    let dim = host.dimension().to_owned();
    let lid = {
        let mut g = LIDS.lock().unwrap_or_else(|e| e.into_inner());
        let map = g.get_or_insert_with(HashMap::new);
        let key = (dim, event.pos);
        let (was, then, going) = map.get(&key).copied().unwrap_or((if open { 1.0 } else { 0.0 }, now, open));
        // A lid that was at rest starts moving now, not from when it was last drawn.
        let then = if going != open { now } else { then };
        let v = lid_step(was, open, now - then);
        map.insert(key, (v, now, open));
        if map.len() > 4096 {
            map.retain(|_, (_, t, _)| now - *t < 200.0);
        }
        v
    };
    let facing = Some(host.block_states())
        .and_then(|m| event.state.property(&m, "facing").ok().flatten().map(str::to_owned))
        .unwrap_or_else(|| "south".to_owned());
    let m = model();
    let draw = &mut *event.draw;
    draw.push();
    // glTranslatef(x, y + 1, z + 1); glScalef(1, -1, -1); then the turn about the block's centre.
    draw.translate([0.0, 1.0, 1.0]);
    draw.scale([1.0, -1.0, -1.0]);
    draw.rotate_about([0.0, 1.0, 0.0], turn(&facing), [0.5, 0.5, 0.5]);
    draw.model_part(&m.bottom, t.sprite, 0xFF_FFFF);
    // chestLid.rotateAngleX = -(lidangle * PI / 2), the knob with it, about the lid's hinge.
    draw.rotate_about([1.0, 0.0, 0.0], -90.0 * eased(lid), [0.0, 7.0 / 16.0, 15.0 / 16.0]);
    draw.model_part(&m.lid, t.sprite, 0xFF_FFFF);
    draw.model_part(&m.knob, t.sprite, 0xFF_FFFF);
    draw.pop();
    if t.transparent() && crate::config::load(host).transparent_render_inside {
        draw_contents(host, draw, event.entity.nbt());
    }
    // At rest, the draw is kept until the chest changes (its open count or its shown stacks).
    if lid == 0.0 || lid == 1.0 {
        draw.keep();
    }
}

/// The crystal chest's top stacks (`getTopItemStacks`), each turning at its place; one alone sits in the middle,
/// bigger.
fn draw_contents(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, nbt: &Compound) {
    let stacks = crate::chest::top_stacks(host, nbt);
    if stacks.iter().all(Option::is_none) {
        return;
    }
    // Turning every shown stack costs ~12 µs a stack a frame (the engine re-poses each spun part); still, a stack
    // costs ~2 µs. So they stand still unless `transparentRenderSpin` asks for Java's turning.
    let spin = crate::config::load(host).transparent_render_spin;
    let (mut shift, scale) = if stacks.get(1).is_none_or(Option::is_none) { (8usize, 0.85f32) } else { (0, 0.70) };
    for (i, stack) in stacks.iter().enumerate() {
        if shift >= SHIFTS.len() {
            break;
        }
        let Some(stack) = stack else {
            shift += 1;
            continue;
        };
        let at = SHIFTS[shift];
        shift += 1;
        draw.push();
        draw.translate(at);
        if spin {
            draw.spin([0.0, 1.0, 0.0], at, ITEM_SPIN, 0.0);
        } else {
            // A fixed turn per place, so the stacks don't all face the same way.
            draw.rotate_about([0.0, 1.0, 0.0], 25.0 + 40.0 * shift as f32, [0.0; 3]);
        }
        draw.scale([scale, scale, scale]);
        draw.item(stack, ItemDisplayContext::Ground, None, i as i32);
        if spin {
            draw.still();
        }
        draw.pop();
    }
}

// ---- The chest's item: the same model, closed, facing south

/// A row-major 3x4 affine.
type Affine = [f32; 12];

fn mul(a: &Affine, b: &Affine) -> Affine {
    let mut o = [0.0; 12];
    for r in 0..3 {
        for c in 0..4 {
            let mut v = a[r * 4] * b[c] + a[r * 4 + 1] * b[4 + c] + a[r * 4 + 2] * b[8 + c];
            if c == 3 {
                v += a[r * 4 + 3];
            }
            o[r * 4 + c] = v;
        }
    }
    o
}

fn apply(a: &Affine, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| a[r * 4] * p[0] + a[r * 4 + 1] * p[1] + a[r * 4 + 2] * p[2] + a[r * 4 + 3])
}

fn translate(v: [f32; 3]) -> Affine {
    [1.0, 0.0, 0.0, v[0], 0.0, 1.0, 0.0, v[1], 0.0, 0.0, 1.0, v[2]]
}

fn scale(v: [f32; 3]) -> Affine {
    [v[0], 0.0, 0.0, 0.0, 0.0, v[1], 0.0, 0.0, 0.0, 0.0, v[2], 0.0]
}

fn rot_x(a: f32) -> Affine {
    let (s, c) = a.sin_cos();
    [1.0, 0.0, 0.0, 0.0, 0.0, c, -s, 0.0, 0.0, s, c, 0.0]
}

fn rot_y(a: f32) -> Affine {
    let (s, c) = a.sin_cos();
    [c, 0.0, s, 0.0, 0.0, 1.0, 0.0, 0.0, -s, 0.0, c, 0.0]
}

fn rot_z(a: f32) -> Affine {
    let (s, c) = a.sin_cos();
    [c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
}

/// `ModelPart.render`'s transform: moved to its place (texels), turned z, y, x, scaled; vertices in texels.
fn part_quads(part: &ModelPart, outer: &Affine, sprite: &str, out: &mut Vec<SpecialModelQuad>) {
    let mut m = mul(outer, &translate([part.x / 16.0, part.y / 16.0, part.z / 16.0]));
    m = mul(&m, &rot_z(part.z_rot));
    m = mul(&m, &rot_y(part.y_rot));
    m = mul(&m, &rot_x(part.x_rot));
    m = mul(&m, &scale([part.x_scale, part.y_scale, part.z_scale]));
    for poly in &part.polygons {
        let positions = poly.vertices.map(|v| apply(&m, [v.pos[0] / 16.0, v.pos[1] / 16.0, v.pos[2] / 16.0]));
        let uv = poly.vertices.map(|v| [v.u, v.v]);
        out.push(SpecialModelQuad::new(positions, uv, sprite));
    }
    for (_, child) in part.children() {
        part_quads(child, &m, sprite, out);
    }
}

/// The closed chest as quads in block units, facing south (the renderer's facing 3, no turn).
pub(crate) fn item_quads(sprite: &str) -> Vec<SpecialModelQuad> {
    let outer = mul(&translate([0.0, 1.0, 1.0]), &scale([1.0, -1.0, -1.0]));
    let m = model();
    let mut out = Vec::new();
    for part in [&m.bottom, &m.lid, &m.knob] {
        part_quads(part, &outer, sprite, &mut out);
    }
    out
}

struct ChestItem {
    geometry: SpecialModelGeometry,
}

impl SpecialModelRenderer for ChestItem {
    type Argument = ();

    fn extract_argument(
        &self,
        _host: &dyn ClientHost,
        _stack: &SpecialModelStack<'_>,
        _context: &SpecialModelContext,
    ) {}

    fn submit(&self, _: &(), _context: &SpecialModelContext, collector: &mut SpecialModelCollector<'_>) -> Result<(), String> {
        collector.submit_model(&self.geometry, SpecialModelTints::Untinted, SpecialModelSubmitOptions::default())
    }
}

/// `ironchest:chest` item models: `{"type": "ironchest:chest", "texture": "<block atlas sprite>"}`.
pub(crate) fn register_item_model(event: &mut RegisterSpecialModelRendererEvent<'_>) {
    let Ok(kind) = Identifier::parse("ironchest:chest") else { return };
    let factory = SpecialModelFactory::new(
        |config: SpecialModelConfig<'_>| config.decode::<HashMap<String, String>>(),
        |config: HashMap<String, String>, bake: &dyn SpecialModelBakeContext| {
            let sprite = config.get("texture").cloned().ok_or("no texture")?;
            Ok(ChestItem { geometry: bake.bake_geometry(&item_quads(&sprite))? })
        },
    );
    event.renderers.register(kind, factory);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lid_moves_a_tenth_a_tick_and_eases() {
        assert_eq!(lid_step(0.0, true, 1.0), 0.1);
        assert_eq!(lid_step(0.0, true, 30.0), 1.0);
        assert_eq!(lid_step(1.0, false, 5.0), 0.5);
        assert_eq!(eased(0.0), 0.0);
        assert_eq!(eased(1.0), 1.0);
    }

    #[test]
    fn the_item_model_is_the_chest_box() {
        let quads = item_quads("ironchest:block/chest/ironchest");
        assert_eq!(quads.len(), 18);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for q in &quads {
            for p in q.positions {
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
        }
        // 1/16 in from each side, 14 high; the knob reaches the south face.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(near(lo[0], 1.0 / 16.0) && near(hi[0], 15.0 / 16.0), "{lo:?} {hi:?}");
        assert!(near(lo[1], 0.0) && near(hi[1], 14.0 / 16.0), "{lo:?} {hi:?}");
        assert!(near(lo[2], 1.0 / 16.0) && near(hi[2], 1.0), "{lo:?} {hi:?}");
    }
}
