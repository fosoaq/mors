// After the game set the renderer's fullbright: Fullbright holds it on.
fn mors_fullbright(_done: (), game: &mut Game<'_>) {
    crate::game::mors_render::fullbright(game);
}
