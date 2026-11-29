// Silent Hotbar: the HUD drawn, the slot really held is back.
fn mors_silent_hotbar_drawn(_done: (), game: &mut Game<'_>) {
    crate::game::mors_bus::silent_hotbar_restore(game);
}
