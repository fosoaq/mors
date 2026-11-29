// A key over the open screen: the click GUI's fields, search, bind being chosen; the title screen's.
fn mors_gui_key(game: &Game<'_>, screen: &ScreenView<'_>, key: &str, repeat: bool, canceled: &mut bool) {
    crate::game::mors_gui::key(game, screen, key, repeat, canceled);
}
