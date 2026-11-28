// A mouse button up over the open screen: the click GUI's drag or slider ends.
fn mors_gui_release(game: &Game<'_>, canceled: &mut bool) {
    crate::game::mors_gui::released(game, canceled);
}
