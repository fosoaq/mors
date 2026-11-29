// Silent Hotbar: the HUD draws your own slot as the selected one.
fn mors_silent_hotbar_draw(game: &mut Game<'_>) {
    crate::game::mors_bus::silent_hotbar_swap(game);
}
