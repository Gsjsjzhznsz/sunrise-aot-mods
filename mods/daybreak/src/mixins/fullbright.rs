fn fullbright(game: &mut crate::game::ClientGame<'_>) {
    if let Some(renderer) = game.client.renderer.0.as_mut() {
        renderer.gamma = mod_daybreak::lightmap_brightness(renderer.gamma);
    }
}
