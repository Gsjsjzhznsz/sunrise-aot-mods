//! The farmland and infusion crystal tint sources, with Cucumber's `ColorHelper` HSB math ported bit for bit in `f32`.
use crate::seam;
use mod_api::{
    BlockTintSources, ClientHost, ComponentId, Host, Identifier, ItemResource, ItemTintInput,
    RegisterBlockTintSourcesEvent, RegisterItemTintSourcesEvent, Registrar, RegistrationContext,
    Tag, VanillaTint,
};

/// The colour of a crystal with every use left; one with none left is its grey.
pub(crate) const INFUSION_CRYSTAL_COLOR: u32 = 0x00_D9_D9;
/// The item tint source the crystal's item model names.
pub(crate) const INFUSION_CRYSTAL_TINT: &str = "mysticalagriculture:infusion_crystal";

const OPAQUE: u32 = 0xFF00_0000;

/// No registry content of its own: the tints are client hooks and the creative tab is data.
pub(crate) fn register(_: &mut dyn Registrar) {}

/// Each shipped tier farmland's single tint layer, the tier colour.
pub(crate) fn register_block_tint_sources(
    _: &RegistrationContext,
    event: &mut RegisterBlockTintSourcesEvent<'_>,
) {
    farmland_tints(event.sources);
}

/// The crystal tint source; its codec is a unit, so every entry decodes to the same callback.
pub(crate) fn register_item_tint_sources(
    _: &RegistrationContext,
    event: &mut RegisterItemTintSourcesEvent<'_>,
) {
    let id = Identifier::parse(INFUSION_CRYSTAL_TINT).expect("the crystal tint id is well formed");
    event.register(id, |_: &Tag| {
        let max_damage = component("minecraft:max_damage")?;
        let damage = component("minecraft:damage")?;
        Ok(move |host: &dyn ClientHost, input: &ItemTintInput<'_>| {
            let host: &dyn Host = host;
            let stack = ItemResource::of(input.stack);
            let read = |id| stack.value(host, id).as_ref().and_then(int_value);
            infusion_crystal_tint(read(&damage).unwrap_or(0), read(&max_damage).unwrap_or(0))
        })
    });
}

fn farmland_tints(sources: &mut dyn BlockTintSources) {
    for tier in seam::shipped_tiers() {
        sources.register(
            vec![VanillaTint::Constant(farmland_tint(tier)).into()],
            vec![tier.farmland.to_owned()],
        );
    }
}

/// The opaque ARGB tint of a tier's farmland block and item.
fn farmland_tint(tier: seam::Tier) -> u32 {
    OPAQUE | tier.color
}

fn component(id: &str) -> Result<ComponentId, String> {
    ComponentId::new(id).ok_or_else(|| format!("{id} is not a component id"))
}

/// A number component as Java's `Number.intValue` reads it.
fn int_value(tag: &Tag) -> Option<i32> {
    Some(match *tag {
        Tag::Byte(n) => i32::from(n),
        Tag::Short(n) => i32::from(n),
        Tag::Int(n) => n,
        Tag::Long(n) => n as i32,
        Tag::Float(bits) => f32::from_bits(bits) as i32,
        Tag::Double(bits) => f64::from_bits(bits) as i32,
        _ => return None,
    })
}

/// `InfusionCrystalTintSource.calculate` (absent components read 0, so no maximum gives upstream's NaN colour).
pub(crate) fn infusion_crystal_tint(damage: i32, max_damage: i32) -> u32 {
    let damage = damage.min(max_damage).max(0);
    let left = (max_damage - damage) as f32 / max_damage as f32;
    saturate(INFUSION_CRYSTAL_COLOR, left)
}

/// `ColorHelper.saturate`: scale the colour's HSB saturation, as opaque ARGB.
fn saturate(rgb: u32, saturation: f32) -> u32 {
    let [hue, own, brightness] = rgb_to_hsb((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
    hsb_to_rgb(hue, own * saturation, brightness)
}

fn rgb_to_hsb(r: u32, g: u32, b: u32) -> [f32; 3] {
    let cmax = r.max(g).max(b);
    let cmin = r.min(g).min(b);
    let brightness = cmax as f32 / 255.0;
    let saturation = if cmax == 0 {
        0.0
    } else {
        (cmax - cmin) as f32 / cmax as f32
    };
    if saturation == 0.0 {
        return [0.0, saturation, brightness];
    }
    let span = (cmax - cmin) as f32;
    let redc = (cmax - r) as f32 / span;
    let greenc = (cmax - g) as f32 / span;
    let bluec = (cmax - b) as f32 / span;
    let sextant = if r == cmax {
        bluec - greenc
    } else if g == cmax {
        2.0 + redc - bluec
    } else {
        4.0 + greenc - redc
    };
    let hue = sextant / 6.0;
    let hue = if hue < 0.0 { hue + 1.0 } else { hue };
    [hue, saturation, brightness]
}

fn hsb_to_rgb(hue: f32, saturation: f32, brightness: f32) -> u32 {
    let channel = |value: f32| (value * 255.0 + 0.5) as i32;
    let (r, g, b): (i32, i32, i32) = if saturation == 0.0 {
        let v = channel(brightness);
        (v, v, v)
    } else {
        let h = (hue - hue.floor()) * 6.0;
        let f = h - h.floor();
        let p = brightness * (1.0 - saturation);
        let q = brightness * (1.0 - saturation * f);
        let t = brightness * (1.0 - (saturation * (1.0 - f)));
        match h as i32 {
            0 => (channel(brightness), channel(t), channel(p)),
            1 => (channel(q), channel(brightness), channel(p)),
            2 => (channel(p), channel(brightness), channel(t)),
            3 => (channel(p), channel(q), channel(brightness)),
            4 => (channel(t), channel(p), channel(brightness)),
            5 => (channel(brightness), channel(p), channel(q)),
            _ => (0, 0, 0),
        }
    };
    OPAQUE | ((r << 16) | (g << 8) | b) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::TintLayer;

    #[derive(Default)]
    struct Recorded(Vec<(Vec<TintLayer>, Vec<String>)>);

    impl BlockTintSources for Recorded {
        fn register(&mut self, layers: Vec<TintLayer>, blocks: Vec<String>) {
            self.0.push((layers, blocks));
        }
    }

    #[test]
    fn each_shipped_farmland_has_one_constant_layer_of_its_tier_colour() {
        let mut sources = Recorded::default();
        farmland_tints(&mut sources);
        let want = [
            ("mysticalagriculture:inferium_farmland", 0xFF74_8E00),
            ("mysticalagriculture:prudentium_farmland", 0xFF00_8C23),
            ("mysticalagriculture:tertium_farmland", 0xFFB7_4900),
        ];
        assert_eq!(sources.0.len(), want.len());
        for ((layers, blocks), (block, color)) in sources.0.iter().zip(want) {
            assert_eq!(blocks, &[block]);
            assert_eq!(layers.len(), 1);
            assert!(
                matches!(layers[0], TintLayer::Vanilla(VanillaTint::Constant(c)) if c == color),
                "{block}"
            );
        }
    }

    #[test]
    fn the_farmland_tint_is_the_opaque_tier_colour() {
        let tint = |level| farmland_tint(seam::Tier::by_level(level).unwrap());
        assert_eq!(tint(1), 0xFF74_8E00);
        assert_eq!(tint(2), 0xFF00_8C23);
        assert_eq!(tint(3), 0xFFB7_4900);
    }

    #[test]
    fn a_crystal_with_every_use_left_is_cyan() {
        assert_eq!(INFUSION_CRYSTAL_COLOR, 0x00D9D9);
        assert_eq!(infusion_crystal_tint(0, 999), 0xFF00_D9D9);
        assert_eq!(infusion_crystal_tint(1, 999), 0xFF00_D9D9);
    }

    #[test]
    fn a_crystal_with_no_use_left_is_grey() {
        assert_eq!(infusion_crystal_tint(999, 999), 0xFFD9_D9D9);
        assert_eq!(infusion_crystal_tint(998, 999), 0xFFD9_D9D9);
    }

    #[test]
    fn a_used_crystal_fades_between_cyan_and_grey() {
        assert_eq!(infusion_crystal_tint(500, 999), 0xFF6D_D9D9);
        assert_eq!(infusion_crystal_tint(900, 999), 0xFFC3_D9D9);
        let mut red = 0;
        for damage in 0..=999 {
            let tint = infusion_crystal_tint(damage, 999);
            assert_eq!(tint & 0xFF00_FFFF, 0xFF00_D9D9, "damage {damage}");
            let next = (tint >> 16) & 0xFF;
            assert!(next >= red, "damage {damage}: red {next} < {red}");
            red = next;
        }
    }

    #[test]
    fn out_of_range_damage_clamps_and_no_maximum_matches_upstreams_nan() {
        assert_eq!(infusion_crystal_tint(2000, 999), 0xFFD9_D9D9);
        assert_eq!(infusion_crystal_tint(-5, 999), 0xFF00_D9D9);
        assert_eq!(infusion_crystal_tint(0, 0), 0xFF00_00D9);
    }

    #[test]
    fn saturate_matches_color_helper_in_every_hue_sextant() {
        let cases = [
            (0xFF0000, 0.5, 0xFFFF_8080),
            (0xF0A020, 0.7, 0xFFF0_B85E),
            (0x80F020, 0.6, 0xFFAD_F073),
            (0x20F0A0, 0.42, 0xFF99_F0CE),
            (0x123456, 0.3, 0xFF42_4C56),
            (0xA020F0, 0.9, 0xFFA8_35F0),
            (0xF020A0, 0.25, 0xFFF0_BCDC),
            (0xABCDEF, 1.0, 0xFFAB_CDEF),
            (0x000000, 1.0, 0xFF00_0000),
        ];
        for (rgb, saturation, want) in cases {
            assert_eq!(saturate(rgb, saturation), want, "{rgb:06X} × {saturation}");
        }
    }

    #[test]
    fn the_tint_ids_are_well_formed() {
        let id = Identifier::parse(INFUSION_CRYSTAL_TINT).unwrap();
        assert_eq!(
            id.to_string(),
            format!("{}:infusion_crystal", seam::NAMESPACE)
        );
        assert!(component("minecraft:max_damage").is_ok());
        assert!(component("minecraft:damage").is_ok());
        assert!(component("Damage").is_err());
    }

    #[test]
    fn numbers_read_as_java_int_value() {
        assert_eq!(int_value(&Tag::Int(999)), Some(999));
        assert_eq!(int_value(&Tag::Long(1000)), Some(1000));
        assert_eq!(int_value(&Tag::Short(7)), Some(7));
        assert_eq!(int_value(&Tag::Double(998.9_f64.to_bits())), Some(998));
        assert_eq!(int_value(&Tag::Float(3.5_f32.to_bits())), Some(3));
        assert_eq!(int_value(&Tag::compound([("a", Tag::Int(1))])), None);
    }
}
