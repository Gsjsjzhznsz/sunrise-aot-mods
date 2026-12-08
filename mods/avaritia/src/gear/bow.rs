//! `ItemBowInfinity` (Longbow of the Heavens) without Draconic Evolution: rapid fire. Drawing it fires an arrow
//! every 13 ticks for as long as use is held, needing no arrows; letting go fires nothing.
//!
//! Each shot is an `EntityHeavenArrow` (`crate::heaven`): 60 damage, Power, Punch and Flame from the bow, sword
//! rain on (without Draconic Evolution `isBowSwordRainEnabled` is always true), creative-only pickup.

use mod_api::*;

pub(crate) struct InfinityBow;

/// `RAPID_FIRE_USE_DURATION`.
const RAPID_FIRE: i32 = 13;

/// `getDrawProgress(stack, useRemaining)` with rapid fire on.
pub(crate) fn draw_progress(use_remaining: i32) -> i32 {
    (RAPID_FIRE - use_remaining).clamp(0, RAPID_FIRE)
}

/// `fire`'s arguments for `heaven::fire`: the draw so far (`getDrawProgress`), sword rain (always on without
/// Draconic Evolution) and the bow's Power, Punch and Flame levels. Whether it is drawn far enough (`f < 0.1`) and
/// the damage (`60 + power + 1`) are `heaven::fire`'s.
pub(crate) fn shot(use_remaining: i32, power: i32, punch: i32, flame: i32) -> crate::heaven::Shot {
    let level = |l: i32| l.clamp(0, i32::from(u8::MAX)) as u8;
    crate::heaven::Shot {
        draw_ticks: draw_progress(use_remaining) as u32,
        sword_rain: true,
        power: level(power),
        punch: level(punch),
        flame: flame > 0,
    }
}

#[mod_api::sunrise_part]
impl ItemPart for InfinityBow {
    // No `use_item` override: returning `None` lets Sunrise's `start_mod_use` run on both client and
    // server (since `use_duration` > 0), so the client sets `using_item`, animates `UseAnimation::Bow`,
    // drives `minecraft:use_duration` through all 3 pulling frames, and sends `ReleaseUseItem` on release.

    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = RAPID_FIRE;
    }

    fn use_animation(&self, _host: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Bow;
    }

    /// `onUsingTick`: on the last tick of a 13-tick draw (`remaining == 1`), fire a heaven arrow.
    /// Both client and server finish the 13-tick use together on the next tick; if right-click is
    /// still held the client immediately starts the next rapid-fire draw.
    fn on_use_tick(&self, host: HostSide, event: &mut OnUseTickEvent<'_>) {
        let HostSide::Server(h) = host else { return };
        let Some(id) = event.entity else { return };
        let Some(e) = h.entity(id as u32) else { return };
        if event.remaining != 1 {
            return;
        }
        fire(h, e, event.stack, event.remaining);
    }
}

/// The vanilla bow's own release (`BowItem.releaseUsing`) must not fire as well: Java's `onPlayerStoppedUsing`
/// fires only with rapid fire off.
pub(crate) fn use_item_stop(event: &mut LivingEntityUseItemStopEvent<'_>) -> Flow {
    match super::keys() {
        Some(k) if event.stack.item() == k.bow => Flow::Cancel,
        _ => Flow::Continue,
    }
}

/// `fire`: one heaven arrow (which plays the bow sound itself).
fn fire(host: &mut dyn ServerHost, shooter: EntityRef, stack: &ItemStack, use_remaining: i32) {
    let level = |id| super::enchantment_level(stack, id);
    let shot = shot(use_remaining, level("minecraft:power"), level("minecraft:punch"), level("minecraft:flame"));
    let _ = crate::heaven::fire(host, LivingRef::new(shooter), shot);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_fire_shot_maps_the_bow_onto_heaven_arrows() {
        // Fired at `count == 1`: 12 of 13 drawn, never a full (critical) draw.
        let s = shot(1, 0, 0, 0);
        assert_eq!(s.draw_ticks, 12);
        assert!(s.sword_rain);
        assert_eq!((s.power, s.punch, s.flame), (0, 0, false));
        let f = crate::heaven::draw_strength(s.draw_ticks).unwrap();
        assert!((f - 0.8994).abs() < 1e-3, "{f}");
        assert_eq!(shot(13, 0, 0, 0).draw_ticks, 0, "not drawn");
        assert_eq!(crate::heaven::draw_strength(shot(13, 0, 0, 0).draw_ticks), None);
        assert_eq!(shot(0, 0, 0, 0).draw_ticks, 13);
    }

    /// Java `ItemBowInfinity.getIcon` / `getDrawFrame` frame selection for elapsed ticks `0..=13`.
    fn java_bow_model(elapsed: i32) -> &'static str {
        let pull = elapsed.clamp(0, RAPID_FIRE) as f64;
        if pull >= (RAPID_FIRE as f64 * 2.0) / 3.0 {
            "avaritia:item/infinity_bow_pulling_2"
        } else if pull > (RAPID_FIRE as f64) / 3.0 {
            "avaritia:item/infinity_bow_pulling_1"
        } else if pull > 0.0 {
            "avaritia:item/infinity_bow_pulling_0"
        } else {
            "avaritia:item/infinity_bow"
        }
    }

    #[test]
    fn bow_item_model_thresholds_match_java_get_icon_and_draw_frame() {
        let def: mod_api::serde_json::Value =
            mod_api::serde_json::from_str(include_str!("../../assets/avaritia/items/infinity_bow.json"))
                .unwrap();
        let on_true = &def["model"]["on_true"];
        assert_eq!(on_true["type"], "minecraft:range_dispatch");
        assert_eq!(on_true["property"], "minecraft:use_duration");
        let entries = on_true["entries"].as_array().unwrap();
        let fallback = on_true["fallback"]["model"].as_str().unwrap();

        for elapsed in 0..=RAPID_FIRE {
            let mut chosen = fallback;
            for entry in entries {
                if (elapsed as f64) >= entry["threshold"].as_f64().unwrap() {
                    chosen = entry["model"]["model"].as_str().unwrap();
                }
            }
            assert_eq!(chosen, java_bow_model(elapsed), "mismatch at elapsed={elapsed}");
        }
    }

    #[test]
    fn enchantments_carry_over() {
        let s = shot(1, 5, 2, 1);
        assert_eq!((s.power, s.punch, s.flame), (5, 2, true));
        assert_eq!(crate::heaven::arrow_damage(s.power), 66.0);
        assert_eq!(crate::heaven::arrow_damage(0), 60.0);
        let s = shot(1, 1000, -3, 0);
        assert_eq!((s.power, s.punch, s.flame), (255, 0, false));
    }
}
