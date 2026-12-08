//! The chamber's contents in the world (`ReactionChamberRenderer`): the input fluid in a box and the inputs
//! circling in it. The client option `enableEffects` (`config/advanced_ae-client.toml`, section `reaction chamber`).

use super::host::{self, js};
use crate::addons::advanced_ae::wire::TANK_IN;
use mod_api::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static EFFECTS: AtomicBool = AtomicBool::new(true);

const FILE: &str = "advanced_ae-client.toml";
const DEFAULT: &str = "[\"reaction chamber\"]\n# Draw the fluid and the items inside the Reaction Chamber.\nenableEffects = true\n";
const ITEM_SCALE: f32 = 0.4;
/// Upstream's fluid box (L, R, T, B, FR, BA) in blocks.
const BOX: [f32; 6] = [2.0 / 16.0, 2.0 / 16.0, 2.0 / 16.0, 14.0 / 16.0, 11.0 / 16.0, 14.0 / 16.0];
const TOP: f32 = 11.0 / 16.0;
/// The items' turn (ms) and their bob.
const PERIOD: f32 = 10_000.0;

pub(super) fn register(r: &mut dyn Registrar) {
    let listener: Arc<ConfigListener> = Arc::new(|_, snapshot| {
        EFFECTS.store(effects_in(&snapshot.text), Ordering::Relaxed);
        Ok(())
    });
    let spec = ConfigSpec::new(ConfigKind::Client, DEFAULT).file(FILE);
    if let Err(e) = r.register_config(spec, Some(listener)) {
        panic!("advanced_ae: reaction chamber client config: {e:?}");
    }
}

/// `enableEffects` in the file's text (true unless it says `false`).
pub(super) fn effects_in(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("enableEffects").map(|v| v.trim_start().trim_start_matches('=').trim().trim_end_matches(['#']).trim()))
        .is_none_or(|v| !v.starts_with("false"))
}

/// The item a rotating input is drawn at: its angle (degrees) and height by time.
pub(super) fn spin(slot: usize, millis: u64) -> (f32, f32) {
    let t = (millis % PERIOD as u64) as f32;
    let angle = t / (PERIOD / 360.0) + slot as f32 * 120.0 + (slot / 3) as f32 * 40.0;
    let bob = (t * 2.0 * std::f32::consts::PI / PERIOD).cos() / 12.0;
    (angle, bob)
}

pub(super) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    if !EFFECTS.load(Ordering::Relaxed) {
        return;
    }
    let nbt = event.entity.nbt();
    let tanks = host::read_tanks(nbt);
    let Some((fluid, amount)) = tanks[TANK_IN].clone() else { return };
    let draw = &mut *event.draw;
    if let Some(key) = host.fluid_key(&fluid) {
        draw.fluid_box(&FluidStack::new(key, amount.max(1) as u32), BOX, FluidBoxOptions::new(true, 0.0));
    }
    let Some(Tag::List(view)) = nbt.get(&js(host::VIEW)) else { return };
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    for (slot, tag) in view.iter().enumerate() {
        let Tag::String(id) = tag else { continue };
        let id = id.to_string_lossy();
        let Some(stack) = (!id.is_empty()).then(|| host::item_key(host, &id)).flatten().and_then(|k| ItemStack::new(k, 1)) else { continue };
        let (angle, bob) = spin(slot, millis);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], angle, [0.5, 0.0, 0.5]);
        draw.translate([0.25, TOP - 0.1 + bob, 0.5]);
        draw.scale([ITEM_SCALE, ITEM_SCALE, ITEM_SCALE]);
        draw.item(&stack, ItemDisplayContext::Ground, None, 0);
        draw.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_follow_the_file() {
        assert!(effects_in(DEFAULT));
        assert!(effects_in(""));
        assert!(!effects_in("[\"reaction chamber\"]\nenableEffects = false\n"));
        assert!(!effects_in("enableEffects=false # no\n"));
        assert!(effects_in("enableEffects = true\n"));
    }

    #[test]
    fn inputs_circle_and_bob() {
        assert_eq!(spin(0, 0), (0.0, 1.0 / 12.0));
        let (angle, _) = spin(4, 0);
        assert_eq!(angle, 4.0 * 120.0 + 40.0);
        let (turned, _) = spin(0, 2_500);
        assert!((turned - 90.0).abs() < 1e-3);
        let (_, bob) = spin(0, 5_000);
        assert!((bob + 1.0 / 12.0).abs() < 1e-5);
    }
}
