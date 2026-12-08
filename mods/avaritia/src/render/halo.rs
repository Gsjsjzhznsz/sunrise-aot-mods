//! `FancyHaloRenderer.java` (`IHaloRenderItem`): draws the tinted halo behind items in GUI slots
//! and, when enabled (`pulse` && `Config.flashyAnimations`), a subtle pulsing overlay before the
//! item's own model. Outside GUI slots it submits the base item model unchanged.
//!
//! Draw order in GUI slots. Java paints halo, pulse, then the item with the depth test off
//! (`FancyHaloRenderer.java:69-112`), so the item is always on top. Sunrise's GUI path sorts an
//! item's faces back to front, but as soon as one quad carries an explicit render type it moves
//! every translucent face after every opaque one (`sunrise-client` `item_render/gui.rs`,
//! `ordered_gui_faces`). The halo is translucent and the item sprites (singularities, ingots) are
//! opaque, so a base submitted with the default render type was painted *under* the black halo:
//! the singularities came out at about a fifth of their brightness and looked alike. In GUI slots
//! every submission is therefore `ItemTranslucent`, so the faces stay in pure depth order, and the
//! three planes are placed halo < pulse < item ([`GUI_HALO_Z`], [`GUI_PULSE_DZ`]).

use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const SPECIAL_TYPE_ID: &str = "avaritia:halo_item";

/// Model-space depth of the halo quad (near is +Z in the GUI view): behind the item's back face.
pub(crate) const GUI_HALO_Z: f32 = 0.44;
/// Depth offset of the pulse copy: its front face (8.5/16 + this) lies between the halo plane
/// and the item's back face (7.5/16), so the real item is drawn over it as in Java.
pub(crate) const GUI_PULSE_DZ: f32 = -0.075;
/// `item/generated` layer faces: back (north) and front (south) planes.
#[cfg(test)]
const ITEM_BACK_Z: f32 = 7.5 / 16.0;
#[cfg(test)]
const ITEM_FRONT_Z: f32 = 8.5 / 16.0;

/// Cached `Config.flashyAnimations` flag read at registration (default: true).
static FLASHY_ANIMATIONS: AtomicBool = AtomicBool::new(true);

pub(crate) fn set_flashy_animations(enabled: bool) {
    FLASHY_ANIMATIONS.store(enabled, Ordering::Relaxed);
}

struct HaloConfig {
    model: String,
    halo_sprite: String,
    halo_size: f32,
    halo_color: u32,
    pulse: bool,
    tints: Option<Arc<[u32]>>,
}

impl HaloConfig {
    fn from_value(v: mod_api::serde_json::Value) -> Result<Self, String> {
        let obj = v.as_object().ok_or("halo_item config must be a JSON object")?;
        let model = obj
            .get("model")
            .and_then(|x| x.as_str())
            .ok_or("halo_item requires string `model`")?
            .to_string();
        let halo_sprite = obj
            .get("halo_sprite")
            .and_then(|x| x.as_str())
            .ok_or("halo_item requires string `halo_sprite`")?
            .to_string();
        let halo_size = obj
            .get("halo_size")
            .and_then(|x| x.as_f64())
            .ok_or("halo_item requires number `halo_size`")? as f32;
        let halo_color = obj
            .get("halo_color")
            .and_then(|x| x.as_u64())
            .ok_or("halo_item requires integer `halo_color`")? as u32;
        let pulse = obj.get("pulse").and_then(|x| x.as_bool()).unwrap_or(false);
        let tints = match obj.get("tints") {
            None => None,
            Some(arr) => {
                let list = arr.as_array().ok_or("`tints` must be an array")?;
                let mut out = Vec::with_capacity(list.len());
                for item in list {
                    let c = item.as_u64().ok_or("tint entry must be an integer")? as u32;
                    out.push(c);
                }
                Some(Arc::from(out))
            }
        };
        Ok(Self {
            model,
            halo_sprite,
            halo_size,
            halo_color,
            pulse,
            tints,
        })
    }
}

struct HaloItemRenderer {
    base: SpecialModelGeometry,
    halo: SpecialModelGeometry,
    halo_color: u32,
    pulse: bool,
    tints: Option<Arc<[u32]>>,
}

#[derive(Clone, Copy)]
struct HaloDrawArg {
    in_gui: bool,
    pulse_scale: Option<f32>,
}

/// `FancyHaloRenderer.java:100`: `t.setColorRGBA_F(1.0f, 1.0f, 1.0f, 0.6f)`.
pub(crate) const PULSE_COLOR: u32 = 0x99_FFFFFF;
/// `FancyHaloRenderer.java:91`: `xs = rand.nextGaussian() * 0.15 + 0.95`.
pub(crate) const PULSE_MEAN: f64 = 0.95;
pub(crate) const PULSE_STDDEV: f64 = 0.15;
pub(crate) const PULSE_MIN_SCALE: f32 = 0.65;
pub(crate) const PULSE_MAX_SCALE: f32 = 1.25;

/// Deterministic Box-Muller Gaussian sample matching `FancyHaloRenderer.java:91`:
/// `xs = rand.nextGaussian() * 0.15 + 0.95`, stepped at 60 Hz so each frame draws an independent
/// jitter around 0.95 (with ~37% of frames exceeding 1.0 and visibly peeking past the 16 px icon),
/// clamped to `[0.65, 1.25]` so the pulse stays within the slot's halo bounds.
pub(crate) fn compute_pulse_scale(time_secs: f64) -> f32 {
    let step = (time_secs * 60.0).floor() as i64 as u64;
    let hash = |mut x: u64| -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    };
    let u1 = (((hash(step.wrapping_mul(2)) >> 11) as f64) + 0.5) / ((1u64 << 53) as f64);
    let u2 = ((hash(step.wrapping_mul(2).wrapping_add(1)) >> 11) as f64) / ((1u64 << 53) as f64);
    let z = (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos();
    ((PULSE_MEAN + z * PULSE_STDDEV) as f32).clamp(PULSE_MIN_SCALE, PULSE_MAX_SCALE)
}

/// The pulse copy's pose: scaled by `s` about the slot centre (`glTranslated(ox, ox, 1)`,
/// `glScaled(xs, xs, 1)`) and pushed back by [`GUI_PULSE_DZ`] so the item covers it.
#[rustfmt::skip]
pub(crate) fn pulse_pose(s: f32) -> [f32; 12] {
    let offset = (1.0 - s) * 0.5;
    [
        s, 0.0, 0.0, offset,
        0.0, s, 0.0, offset,
        0.0, 0.0, 1.0, GUI_PULSE_DZ,
    ]
}

impl SpecialModelRenderer for HaloItemRenderer {
    type Argument = HaloDrawArg;

    fn extract_argument(
        &self,
        _host: &dyn ClientHost,
        _stack: &SpecialModelStack<'_>,
        context: &SpecialModelContext,
    ) -> HaloDrawArg {
        let in_gui = context.display == ItemDisplayContext::Gui;
        let pulse_scale = if in_gui && self.pulse && FLASHY_ANIMATIONS.load(Ordering::Relaxed) {
            let secs = match context.game_time {
                Some(t) => (t as f64 + context.partial_tick as f64) / 20.0,
                None => SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0),
            };
            Some(compute_pulse_scale(secs))
        } else {
            None
        };
        HaloDrawArg {
            in_gui,
            pulse_scale,
        }
    }

    fn submit(
        &self,
        arg: &HaloDrawArg,
        _context: &SpecialModelContext,
        collector: &mut SpecialModelCollector<'_>,
    ) -> Result<(), String> {
        let base_tints = match &self.tints {
            Some(palette) => SpecialModelTints::Indexed(palette.clone()),
            None => SpecialModelTints::Untinted,
        };

        if !arg.in_gui {
            return collector.submit_model(&self.base, base_tints, SpecialModelSubmitOptions::default());
        }

        // See the module docs: one translucency class for all three, so depth decides the order.
        let overlay_opts = SpecialModelSubmitOptions::default()
            .with_render_type(SpecialModelRenderType::ItemTranslucent)
            .with_lighting(SpecialModelLighting::LightmapOnly);
        collector.submit_model(
            &self.halo,
            SpecialModelTints::Uniform(self.halo_color),
            overlay_opts,
        )?;

        if let Some(s) = arg.pulse_scale {
            let pose = pulse_pose(s);
            collector.with_pose(pose, |child| {
                child.submit_model(&self.base, SpecialModelTints::Uniform(PULSE_COLOR), overlay_opts)
            })?;
        }

        let base_opts =
            SpecialModelSubmitOptions::default().with_render_type(SpecialModelRenderType::ItemTranslucent);
        collector.submit_model(&self.base, base_tints, base_opts)
    }
}

pub(crate) fn register(event: &mut RegisterSpecialModelRendererEvent<'_>) {
    let Ok(id) = Identifier::parse(SPECIAL_TYPE_ID) else { return };
    event.renderers.register(
        id,
        SpecialModelFactory::new(
            |fields| {
                let v = fields.decode::<mod_api::serde_json::Value>()?;
                HaloConfig::from_value(v)
            },
            |cfg, bake| {
                let base = bake.bake_model(&cfg.model)?;
                let spread = cfg.halo_size / 16.0;
                let lo = -spread;
                let hi = 1.0 + spread;
                let z = GUI_HALO_Z;
                let mut quad = SpecialModelQuad::new(
                    [[lo, hi, z], [lo, lo, z], [hi, lo, z], [hi, hi, z]],
                    [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
                    cfg.halo_sprite,
                );
                quad.force_translucent = true;
                quad.light_emission = 15;
                let halo = bake.bake_geometry(&[quad])?;
                Ok(HaloItemRenderer {
                    base,
                    halo,
                    halo_color: cfg.halo_color,
                    pulse: cfg.pulse,
                    tints: cfg.tints,
                })
            },
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ItemSingularity.types`, `colors` (pass 1, `singularity`) and `colors2` (pass 0,
    /// `singularity2`), in meta order, copied from the Java source.
    const JAVA_SINGULARITIES: [(&str, u32, u32); 12] = [
        ("iron", 0xBFBFBF, 0x7F7F7F),
        ("gold", 0xE8EF23, 0xdba213),
        ("lapis", 0x5a82e2, 0x224baf),
        ("redstone", 0xDF0000, 0x900000),
        ("quartz", 0xeeebe6, 0x94867d),
        ("copper", 0xE47200, 0x89511A),
        ("tin", 0xA5C7DE, 0x9BA9B2),
        ("lead", 0x444072, 0x3E3D4E),
        ("silver", 0xF9F9F9, 0xD5D5D5),
        ("nickel", 0xDEE187, 0xC4C698),
        ("enderium", 0x47736d, 0x1a3732),
        ("clay", 0x8890AD, 0x666B7F),
    ];

    const SINGULARITY_DEFINITIONS: [(&str, &str); 12] = [
        ("iron", include_str!("../../assets/avaritia/items/iron_singularity.json")),
        ("gold", include_str!("../../assets/avaritia/items/gold_singularity.json")),
        ("lapis", include_str!("../../assets/avaritia/items/lapis_singularity.json")),
        ("redstone", include_str!("../../assets/avaritia/items/redstone_singularity.json")),
        ("quartz", include_str!("../../assets/avaritia/items/quartz_singularity.json")),
        ("copper", include_str!("../../assets/avaritia/items/copper_singularity.json")),
        ("tin", include_str!("../../assets/avaritia/items/tin_singularity.json")),
        ("lead", include_str!("../../assets/avaritia/items/lead_singularity.json")),
        ("silver", include_str!("../../assets/avaritia/items/silver_singularity.json")),
        ("nickel", include_str!("../../assets/avaritia/items/nickel_singularity.json")),
        ("enderium", include_str!("../../assets/avaritia/items/enderium_singularity.json")),
        ("clay", include_str!("../../assets/avaritia/items/clay_singularity.json")),
    ];

    const SINGULARITY_MODELS: [(&str, &str); 12] = [
        ("iron", include_str!("../../assets/avaritia/models/item/iron_singularity.json")),
        ("gold", include_str!("../../assets/avaritia/models/item/gold_singularity.json")),
        ("lapis", include_str!("../../assets/avaritia/models/item/lapis_singularity.json")),
        ("redstone", include_str!("../../assets/avaritia/models/item/redstone_singularity.json")),
        ("quartz", include_str!("../../assets/avaritia/models/item/quartz_singularity.json")),
        ("copper", include_str!("../../assets/avaritia/models/item/copper_singularity.json")),
        ("tin", include_str!("../../assets/avaritia/models/item/tin_singularity.json")),
        ("lead", include_str!("../../assets/avaritia/models/item/lead_singularity.json")),
        ("silver", include_str!("../../assets/avaritia/models/item/silver_singularity.json")),
        ("nickel", include_str!("../../assets/avaritia/models/item/nickel_singularity.json")),
        ("enderium", include_str!("../../assets/avaritia/models/item/enderium_singularity.json")),
        ("clay", include_str!("../../assets/avaritia/models/item/clay_singularity.json")),
    ];

    /// Each generated singularity definition hands the halo renderer the Java pair as an opaque
    /// ARGB palette indexed by layer: tint index 0 (`singularity2`) = `colors2`, 1 = `colors`.
    #[test]
    fn singularity_tints_match_java_colour_table() {
        for (i, (name, fg, bg)) in JAVA_SINGULARITIES.iter().enumerate() {
            let (def_name, def) = SINGULARITY_DEFINITIONS[i];
            let (model_name, model) = SINGULARITY_MODELS[i];
            assert_eq!((def_name, model_name), (*name, *name));
            let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(def).unwrap();
            assert_eq!(v["model"]["type"], "minecraft:special", "{name}");
            let special = &v["model"]["model"];
            assert_eq!(special["type"], SPECIAL_TYPE_ID, "{name}");
            let cfg = HaloConfig::from_value(special.clone()).unwrap();
            let tints = cfg.tints.expect("singularity needs a tint palette");
            assert_eq!(&*tints, &[0xFF00_0000 | bg, 0xFF00_0000 | fg], "{name}");
            assert_eq!(cfg.halo_size, if *name == "enderium" { 8.0 } else { 4.0 }, "{name}");
            assert_eq!(cfg.halo_color, 0xFF00_0000, "{name}");
            assert!(!cfg.pulse, "{name}");

            let m: mod_api::serde_json::Value = mod_api::serde_json::from_str(model).unwrap();
            assert_eq!(m["parent"], "minecraft:item/generated", "{name}");
            assert_eq!(m["textures"]["layer0"], "avaritia:item/singularity2", "{name}");
            assert_eq!(m["textures"]["layer1"], "avaritia:item/singularity", "{name}");
        }
        // Twelve distinct pairs, so no two singularities can look the same.
        let mut pairs: Vec<_> = JAVA_SINGULARITIES.iter().map(|(_, f, b)| (*f, *b)).collect();
        pairs.sort_unstable();
        pairs.dedup();
        assert_eq!(pairs.len(), 12);
    }

    /// Java paints halo, pulse, item; Sunrise's GUI path sorts by depth (near is +Z), so the
    /// planes must be in that order: halo behind the pulse copy, the pulse copy behind the item.
    #[test]
    fn gui_planes_follow_java_paint_order() {
        let pose = pulse_pose(0.95);
        let pulse_front = ITEM_FRONT_Z + pose[11];
        assert!(GUI_HALO_Z < pulse_front, "halo must be behind the pulse");
        assert!(pulse_front < ITEM_BACK_Z, "pulse must be behind the item");
        assert!(GUI_HALO_Z < ITEM_BACK_Z, "halo must be behind the item");
    }

    #[test]
    fn pulse_scale_matches_java_gaussian_distribution_and_alpha() {
        // FancyHaloRenderer.java:100: alpha = 0.6f -> round(0.6 * 255) = 153 = 0x99.
        assert_eq!(PULSE_COLOR >> 24, (0.6_f64 * 255.0).round() as u32);
        assert_eq!(PULSE_COLOR & 0x00FF_FFFF, 0x00FF_FFFF);

        let n = 1000usize;
        let samples: Vec<f32> = (0..n).map(|i| compute_pulse_scale(i as f64 / 60.0)).collect();
        for &s in &samples {
            assert!(
                (PULSE_MIN_SCALE..=PULSE_MAX_SCALE).contains(&s),
                "out of bounds: {s}"
            );
        }
        let mean = samples.iter().map(|&s| f64::from(s)).sum::<f64>() / n as f64;
        let var = samples
            .iter()
            .map(|&s| (f64::from(s) - mean).powi(2))
            .sum::<f64>()
            / n as f64;
        let stddev = var.sqrt();
        let over_one = samples.iter().filter(|&&s| s > 1.0).count() as f64 / n as f64;
        let max_s = samples.iter().copied().fold(0.0f32, f32::max);
        assert!((mean - PULSE_MEAN).abs() < 0.03, "mean {mean}");
        assert!((stddev - PULSE_STDDEV).abs() < 0.03, "stddev {stddev}");
        assert!(
            (0.25..=0.50).contains(&over_one),
            "expected ~37% of frames > 1.0 so pulse peeks past icon, got {over_one}"
        );
        assert!(max_s > 1.15, "pulse must visibly exceed icon size, max was {max_s}");
    }
}
