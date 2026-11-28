// A character typed over the open screen: into the click GUI's field or search.
fn mors_gui_char(game: &Game<'_>, c: char, canceled: &mut bool) {
    crate::game::mors_gui::typed(game, c, canceled);
}
