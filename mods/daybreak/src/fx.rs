//! View changes: clear fog, steady FOV and a clean view. Game hooks call these with the player's settings.
use crate::doc::Doc;
use crate::features::{CLEAN, FOG, FOV};
use mod_api::{ClientHost, ComputeFovModifierEvent, FogData, RenderFogEvent};

/// Less or no fog in water, lava, powder snow and darkness.
pub fn fog(_host: &dyn ClientHost, doc: &Doc, e: &mut RenderFogEvent<'_>) {
    fog_data(doc, e.fog);
}

/// Only the environmental distances change; the color and the rest of the fog stay as the game set them.
fn fog_data(doc: &Doc, fog: &mut FogData) {
    if !doc.on[FOG] {
        return;
    }
    let (start, end) = (fog.environmental_start, fog.environmental_end);
    // A request the game sent is finite; leave anything else alone rather than make it worse.
    if !start.is_finite() || !end.is_finite() || start.abs() > 1.0e30 || end.abs() > 1.0e30 {
        return;
    }
    if doc.get(FOG, "how") == 0 {
        // Light: push the fog out a little, with a gap an f32 can hold at any size.
        let new_start = start + 8.0;
        let gap = (new_start.abs() * f32::EPSILON * 4.0).max(1.0);
        let new_end = (end + 16.0).max(new_start + gap);
        if new_start.is_finite() && new_end.is_finite() && new_end > new_start {
            fog.environmental_start = new_start;
            fog.environmental_end = new_end;
        }
    } else {
        // Off: move it past the farthest render distance, keeping start and end distinct.
        let base = end.max(4096.0);
        let gap = (base.abs() * f32::EPSILON * 4.0).max(1.0);
        if (base + gap).is_finite() && base + gap > base {
            fog.environmental_start = base;
            fog.environmental_end = base + gap;
        }
    }
}

/// Keeps the field of view as the player asked for it.
pub fn fov(doc: &Doc, e: &mut ComputeFovModifierEvent) {
    e.modifier = fov_value(doc, e.modifier);
}

fn fov_value(doc: &Doc, modifier: f32) -> f32 {
    if doc.on[FOV] { 1.0 } else { modifier }
}

pub fn hide_hand(doc: &Doc) -> bool {
    doc.on[CLEAN] && doc.is(CLEAN, "hand")
}
pub fn hide_outline(doc: &Doc) -> bool {
    doc.on[CLEAN] && doc.is(CLEAN, "outline")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_fog() -> FogData {
        FogData {
            color: [0.1, 0.2, 0.3, 0.8],
            environmental_start: 10.0,
            environmental_end: 40.0,
            render_distance_start: 0.5,
            render_distance_end: 128.0,
            sky_end: 100.0,
            cloud_end: 150.0,
        }
    }

    fn all_finite(fog: &FogData) -> bool {
        fog.color.iter().all(|v| v.is_finite())
            && [
                fog.environmental_start,
                fog.environmental_end,
                fog.render_distance_start,
                fog.render_distance_end,
                fog.sky_end,
                fog.cloud_end,
            ]
            .iter()
            .all(|v| v.is_finite())
    }

    #[test]
    fn clear_fog_off_changes_nothing() {
        let mut doc = Doc::default();
        doc.val[FOG][0] = 1;
        let mut fog = sample_fog();
        let before = fog;
        fog_data(&doc, &mut fog);
        assert_eq!(fog, before);
    }

    #[test]
    fn light_fog_moves_out_a_little() {
        let mut doc = Doc::default();
        doc.on[FOG] = true;
        doc.val[FOG][0] = 0;
        let mut fog = sample_fog();
        fog_data(&doc, &mut fog);
        assert_eq!(fog.environmental_start, 18.0);
        assert_eq!(fog.environmental_end, 56.0);
        assert!(fog.environmental_end > fog.environmental_start);
        assert_eq!(fog.color, [0.1, 0.2, 0.3, 0.8]);
        assert_eq!(fog.render_distance_start, 0.5);
        assert_eq!(fog.render_distance_end, 128.0);
        assert_eq!(fog.sky_end, 100.0);
        assert_eq!(fog.cloud_end, 150.0);
        assert!(all_finite(&fog));
    }

    #[test]
    fn off_fog_moves_out_of_sight() {
        let mut doc = Doc::default();
        doc.on[FOG] = true;
        doc.val[FOG][0] = 1;
        let mut fog = sample_fog();
        fog_data(&doc, &mut fog);
        assert_eq!(fog.environmental_start, 4096.0);
        assert_eq!(fog.environmental_end, 4097.0);
        assert!(fog.environmental_start >= 4096.0 && fog.environmental_end > fog.environmental_start);
        assert_eq!(fog.color, [0.1, 0.2, 0.3, 0.8]);
        assert_eq!(fog.render_distance_start, 0.5);
        assert_eq!(fog.render_distance_end, 128.0);
        assert_eq!(fog.sky_end, 100.0);
        assert_eq!(fog.cloud_end, 150.0);
        assert!(all_finite(&fog));

        let mut far = FogData { environmental_start: 20.0, environmental_end: 5000.0, ..sample_fog() };
        fog_data(&doc, &mut far);
        assert_eq!(far.environmental_start, 5000.0);
        assert_eq!(far.environmental_end, 5001.0);
        assert!(far.environmental_end > far.environmental_start && all_finite(&far));
    }

    #[test]
    fn fog_stays_valid_at_large_or_bad_values() {
        let mut doc = Doc::default();
        doc.on[FOG] = true;
        for how in [0, 1] {
            doc.val[FOG][0] = how;
            for (s, e) in [(1.0e30_f32, 1.5e30_f32), (1.0e20, 1.0e20 + 1.0e15), (4096.0, 5000.0)] {
                let mut fog = FogData { environmental_start: s, environmental_end: e, ..sample_fog() };
                fog_data(&doc, &mut fog);
                assert!(all_finite(&fog), "how {how}");
                assert!(fog.environmental_start.is_finite() && fog.environmental_end > fog.environmental_start, "how {how}: {:?}", (fog.environmental_start, fog.environmental_end));
            }
            let mut bad = FogData { environmental_start: f32::NAN, environmental_end: 10.0, ..sample_fog() };
            fog_data(&doc, &mut bad);
            assert!(bad.environmental_start.is_nan(), "bad input is left alone");
        }
    }

    #[test]
    fn steady_fov_holds_it_at_one() {
        let mut doc = Doc::default();
        assert_eq!(fov_value(&doc, 1.25), 1.25);
        doc.on[FOV] = true;
        assert_eq!(fov_value(&doc, 1.25), 1.0);
        assert_eq!(fov_value(&doc, 0.85), 1.0);
    }

    #[test]
    fn clean_view_hides_hand_and_outline() {
        let mut doc = Doc::default();
        assert!(!hide_hand(&doc) && !hide_outline(&doc));
        doc.on[CLEAN] = true;
        assert!(hide_hand(&doc) && hide_outline(&doc));
        doc.val[CLEAN][0] = 0;
        assert!(!hide_hand(&doc) && hide_outline(&doc));
        doc.val[CLEAN][0] = 1;
        doc.val[CLEAN][1] = 0;
        assert!(hide_hand(&doc) && !hide_outline(&doc));
        doc.on[CLEAN] = false;
        assert!(!hide_hand(&doc) && !hide_outline(&doc));
    }
}
