// The open screen has drawn itself: the click GUI over it when it is Mors' screen.
fn mors_gui_render(game: &Game<'_>, batch: &mut HudBatch, screen: &ScreenView<'_>) {
    crate::game::mors_gui::render(game, batch, screen);
}
