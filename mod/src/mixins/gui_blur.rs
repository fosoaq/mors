// The menu blur's radius: the game's blur behind the click GUI.
fn mors_gui_blur(game: &Game<'_>, radius: &mut Option<f32>) {
    crate::game::mors_gui::blur(game, radius);
}
