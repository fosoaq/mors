// A mouse button down over the open screen: the click GUI's.
fn mors_gui_press(game: &Game<'_>, screen: &ScreenView<'_>, button: i32, canceled: &mut bool) {
    crate::game::mors_gui::pressed(game, screen, button, canceled);
}
