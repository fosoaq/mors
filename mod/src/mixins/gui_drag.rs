// The mouse moved with a button down: the click GUI's panel or slider follows, or the HUD editor's
// component (Shift in `modifiers`: no snapping).
fn mors_gui_drag(game: &Game<'_>, screen: &ScreenView<'_>, modifiers: u32, canceled: &mut bool) {
    crate::game::mors_gui::dragged(game, screen, modifiers, canceled);
}
