//! GUI-layer rendering for live indicators.
//!
//! Sunrise's GUI text has no world-depth test, so this is a projected HUD
//! approximation of HologramAPI: it keeps per-span colors, scale, shadow,
//! distance culling, and the configured text background, but cannot reproduce
//! world occlusion when `render_in_front` is disabled.

use crate::runtime;
use crate::settings;
use crate::text::Rgb;
use mod_api::{
    ClientHost, DrawContext, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement,
    RegisterGuiLayersEvent, RegistrationContext,
};

/// Registers the mod's only GUI layer, above the normal in-world HUD layers.
pub fn register_layer(_context: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
    event.layers.push(GuiLayer {
        id: settings::GUI_LAYER.to_owned(),
        placement: GuiLayerPlacement::AboveAll,
    });
}

/// Draws all live indicators for this mod's layer.
pub fn draw_layer(host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
    if event.layer != settings::GUI_LAYER {
        return;
    }

    let indicators = runtime::with(|runtime| runtime.indicators()).unwrap_or_default();
    if indicators.is_empty() {
        return;
    }

    let [width, height] = event.draw.size();
    let draw: &mut dyn DrawContext = &mut *event.draw;

    for indicator in indicators {
        let visual = indicator.animation.visual();
        if !visual.alpha.is_finite() || visual.alpha <= 0.0 || !visual.scale.is_finite() {
            continue;
        }
        let scale = visual.scale.clamp(0.05, 20.0);
        let at = [visual.x, visual.y, visual.z];

        let Some([ndc_x, ndc_y, _depth]) = host.project(at) else {
            continue;
        };
        if !ndc_x.is_finite() || !ndc_y.is_finite() {
            continue;
        }

        let screen_x = (ndc_x + 1.0) * 0.5 * width;
        let screen_y = (1.0 - ndc_y) * 0.5 * height;

        if let Some(camera) = host.camera() {
            let dx = at[0] - camera.position[0];
            let dy = at[1] - camera.position[1];
            let dz = at[2] - camera.position[2];
            let distance_sq = dx * dx + dy * dy + dz * dz;
            let max_distance = indicator.render_distance.max(1) as f64;
            if distance_sq > max_distance * max_distance {
                continue;
            }
        }

        let alpha = (visual.alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
        let mut total_width = 0.0;
        for span in &indicator.spans {
            total_width += draw.text_width(&span.text) * scale;
        }
        if total_width <= 0.0 {
            continue;
        }

        let left = screen_x - total_width * 0.5;
        let top = screen_y - 5.0 * scale;
        if left + total_width < 0.0 || left > width || top + 10.0 * scale < 0.0 || top > height {
            continue;
        }

        if indicator.background {
            let background_alpha = (alpha / 2).clamp(0x20, 0x80);
            draw.fill(
                [left - 2.0, top - 2.0, total_width + 4.0, 10.0 * scale + 4.0],
                (background_alpha << 24) | 0x00_00_00,
            );
        }

        let mut cursor = left;
        for span in &indicator.spans {
            let Rgb(red, green, blue) = span.style.color.unwrap_or(Rgb(0xFF, 0xFF, 0xFF));
            let argb = (alpha << 24) | ((red as u32) << 16) | ((green as u32) << 8) | blue as u32;

            // Bold has no `text_scaled` flag; a half-pixel second pass is a close
            // HUD approximation and keeps the original's emphasis visible.
            if span.style.bold {
                draw.text_scaled(
                    &span.text,
                    [cursor + 0.5, top],
                    scale,
                    argb,
                    indicator.shadow,
                );
            }
            draw.text_scaled(&span.text, [cursor, top], scale, argb, indicator.shadow);
            cursor += draw.text_width(&span.text) * scale;
        }
    }
}
