//! A mob's model drawn from cubes (SPECS §3.1).
//!
//! `cargo creature model <mod>` converts a Blockbench model into a tree of `Part`s in the mod's own crate; the mod's
//! `EntityRenderer` draws it with `draw`, giving each group's animation for the frame.
use mod_api::{BlockEntityDrawContext, CubeFace, EntityRenderState, LivingRenderState};

/// No tint.
pub const WHITE: u32 = 0xFFFFFF;
/// Vanilla's red hurt flash (`OverlayTexture`'s red, about 30 % over the texture), as a tint.
const HURT: u32 = 0xFF6464;

/// Two tints applied together (0xRRGGBB, channel by channel): a creature's colour and the hurt flash.
pub fn multiply(a: u32, b: u32) -> u32 {
    let channel = |shift: u32| ((a >> shift & 0xFF) * (b >> shift & 0xFF) / 255) << shift;
    channel(16) | channel(8) | channel(0)
}

/// The tint for a mob this frame: red while hurt or dying, as vanilla's `LivingEntityRenderState.hasRedOverlay`.
pub fn tint(mob: Option<&LivingRenderState>) -> u32 {
    if mob.is_some_and(|m| m.has_red_overlay) {
        HURT
    } else {
        WHITE
    }
}

/// Turns the pose the way a living mob faces and scales it by its `minecraft:scale`, as vanilla's
/// `LivingEntityRenderer.setupRotations` does before the model (our models face the other way): Sunrise hands a mod's renderer the pose at the mob's
/// feet, not turned. Then a dying mob tips over onto its side in its first second. Call before drawing it.
/// A mob drawn without its living state faces the viewer. In a screen (`IN_A_SCREEN`) its faces are not lit as in the
/// world: the screen lights them itself, and lit twice an underside comes out black. A spin of nothing does that
/// (a spinning part keeps its colour, the shader lights it).
pub fn living_pose(draw: &mut dyn BlockEntityDrawContext, entity: &EntityRenderState) {
    living_pose_upright(draw, entity);
    if let Some(mob) = entity.living.as_ref()
        && mob.death_time > 0.0
    {
        let f = ((mob.death_time - 1.0) / 20.0 * 1.6).max(0.0).sqrt().min(1.0);
        draw.rotate_about([0.0, 0.0, 1.0], f * 90.0, [0.0, 0.0, 0.0]);
    }
}

/// `living_pose` without the tip onto its side as it dies: for a creature with a death pose of its own (the Magma
/// Golem kneels and slumps).
pub fn living_pose_upright(draw: &mut dyn BlockEntityDrawContext, entity: &EntityRenderState) {
    if entity.id == IN_A_SCREEN {
        draw.spin([0.0, 1.0, 0.0], [0.0; 3], 0.0, 0.0);
    }
    let Some(mob) = entity.living.as_ref() else {
        return;
    };
    // Our models face +z (south) at rest, as Blockbench builds them: turned by the body's yaw alone (vanilla's
    // `180 - bodyRot` is for its own models, which face north).
    draw.rotate_about([0.0, 1.0, 0.0], -mob.body_rot, [0.0, 0.0, 0.0]);
    if mob.scale != 1.0 {
        draw.scale([mob.scale; 3]);
    }
}

/// The id Sunrise gives a creature it draws in a screen (`DrawContext::entity`), made for drawing only.
pub const IN_A_SCREEN: u32 = u32::MAX;

/// A group of the model: its pivot (texels), its rest rotation (degrees, x then y then z), its cubes and its child
/// groups.
pub struct Part {
    pub name: &'static str,
    pub pivot: [f32; 3],
    pub rotation: [f32; 3],
    pub cubes: &'static [Cube],
    pub children: &'static [Part],
}

/// A pose eased in and out by entity (its charge, its sit: a share from 0 to 1 the drawing reads): eased in over `ticks`
/// of the creature's age while it is on, out as long after, smoothly. Single player: the renderer's own state, kept by
/// entity id (`crate::state`).
pub struct Ease {
    since: crate::state::EntityMap<(f32, bool)>,
    ticks: f32,
}

impl Ease {
    pub const fn new(ticks: f32) -> Self {
        Ease {
            since: crate::state::EntityMap::new(),
            ticks,
        }
    }

    /// How far into the pose creature `id` is at `age` (ticks), the pose `on` now.
    pub fn at(&'static self, id: u32, age: f32, on: bool) -> f32 {
        let mut all = self.since.locked();
        let since = all.entry(id).or_insert((age - self.ticks, on));
        if since.1 != on || age < since.0 {
            *since = (age, on);
        }
        let t = ((age - since.0) / self.ticks).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        if on { t } else { 1.0 - t }
    }

    /// How far into its sitting pose creature `id` is at `age`: on while its friend has it sit (`friend::sits`).
    pub fn sit(&'static self, id: u32, age: f32) -> f32 {
        self.at(id, age, crate::friend::sits(id))
    }
}

/// The pivot of part `name` in `model` (texels, from the model's origin), if it has one: where a pose turns it about.
pub fn pivot_of(model: &Part, name: &str) -> Option<[f32; 3]> {
    if model.name == name {
        return Some(model.pivot);
    }
    model.children.iter().find_map(|c| pivot_of(c, name))
}

/// A cube (texels, 16 per block) and its faces' UVs in `draw_cube`'s order.
pub struct Cube {
    /// To find your way around a generated model.
    pub name: &'static str,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub uv: [[f32; 4]; 6],
}

/// Draws `part` and its children with `texture` (`<mod>:entity/...`). `pose` gives a group's rotation for this frame,
/// in degrees (x, y, z), on top of its rest rotation.
pub fn draw(
    draw: &mut dyn BlockEntityDrawContext,
    part: &Part,
    texture: &'static str,
    pose: &dyn Fn(&str) -> [f32; 3],
) {
    draw_shown(draw, part, texture, pose, &|_| true, WHITE);
}

/// `draw`, leaving out the groups (and their children) `shown` refuses (gear drawn only when worn: a harness, chests),
/// tinted by `tint` (0xRRGGBB, `WHITE` for none; `tint(mob)` for the hurt flash).
pub fn draw_shown(
    draw: &mut dyn BlockEntityDrawContext,
    part: &Part,
    texture: &'static str,
    pose: &dyn Fn(&str) -> [f32; 3],
    shown: &dyn Fn(&str) -> bool,
    tint: u32,
) {
    draw_layer(draw, part, texture, pose, shown, tint, 0.0);
}

/// `draw_shown` with every cube grown by `inflate` texels on each side: a layer drawn over the model (a pattern, common
/// SPECS §5) is grown a little so it shows over the faces below instead of fighting them, as vanilla's
/// `CubeDeformation` for the tropical fish's pattern.
#[allow(clippy::too_many_arguments)]
pub fn draw_layer(
    draw: &mut dyn BlockEntityDrawContext,
    part: &Part,
    texture: &'static str,
    pose: &dyn Fn(&str) -> [f32; 3],
    shown: &dyn Fn(&str) -> bool,
    tint: u32,
    inflate: f32,
) {
    walk(draw, part, texture, pose, shown, tint, inflate, &mut |_, _| {});
}

/// `draw`, then `attach` called after each group's cubes with that group's name, in its posed space (blocks, from the
/// model's origin): what a creature holds follows its hand (`attach` draws it on `"fist_left"`).
pub fn draw_attached(
    draw: &mut dyn BlockEntityDrawContext,
    part: &Part,
    texture: &'static str,
    pose: &dyn Fn(&str) -> [f32; 3],
    tint: u32,
    attach: &mut dyn FnMut(&str, &mut dyn BlockEntityDrawContext),
) {
    walk(draw, part, texture, pose, &|_| true, tint, 0.0, attach);
}

#[allow(clippy::too_many_arguments)]
fn walk(
    draw: &mut dyn BlockEntityDrawContext,
    part: &Part,
    texture: &'static str,
    pose: &dyn Fn(&str) -> [f32; 3],
    shown: &dyn Fn(&str) -> bool,
    tint: u32,
    inflate: f32,
    attach: &mut dyn FnMut(&str, &mut dyn BlockEntityDrawContext),
) {
    if !shown(part.name) {
        return;
    }
    let animated = pose(part.name);
    let pivot = part.pivot.map(|v| v / 16.0);
    draw.push();
    for (k, axis) in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        .into_iter()
        .enumerate()
    {
        let degrees = part.rotation[k] + animated[k];
        if degrees != 0.0 {
            draw.rotate_about(axis, degrees, pivot);
        }
    }
    for cube in part.cubes {
        let faces = cube.uv.map(|uv| Some(CubeFace::new(texture).with_uv(uv)));
        let from = cube.from.map(|v| v - inflate);
        let to = cube.to.map(|v| v + inflate);
        draw.cube(from, to, faces, tint);
    }
    attach(part.name, draw);
    for child in part.children {
        walk(draw, child, texture, pose, shown, tint, inflate, attach);
    }
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_eased_pose_starts_at_once_and_ends_after_its_ticks() {
        static EASE: Ease = Ease::new(10.0);
        let id = 7_000_001;
        assert_eq!(EASE.at(id, 0.0, false), 0.0);
        assert_eq!(EASE.at(id, 5.0, true), 0.0, "it just started");
        let mid = EASE.at(id, 10.0, true);
        assert!(mid > 0.4 && mid < 0.6, "halfway: {mid}");
        assert_eq!(EASE.at(id, 15.0, true), 1.0);
        assert_eq!(EASE.at(id, 16.0, false), 1.0, "letting go starts from it");
        assert_eq!(EASE.at(id, 26.0, false), 0.0);
    }
}
