fn before_visual_tick(game: &mut Game<'_>) {
    if let Some(renderer) = game.renderer.as_mut() {
        // The player's own brightness slider is the base; the mod scales it.
        let vanilla = game.settings.gamma as f32;
        renderer.gamma = vanilla * mod_gamma_utils_sunrise::render_scale();
    }
}
