// The mouse moved with a button down: the click GUI's panel or slider follows.
fn mors_gui_drag(game: &Game<'_>, screen: &ScreenView<'_>, canceled: &mut bool) {
    crate::game::mors_gui::dragged(game, screen, canceled);
}
