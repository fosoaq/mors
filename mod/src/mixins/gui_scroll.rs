// The wheel over the open screen: the click GUI's panels scroll, sliders step.
fn mors_gui_scroll(game: &Game<'_>, screen: &ScreenView<'_>, scroll: [f64; 2], canceled: &mut bool) {
    crate::game::mors_gui::scrolled(game, screen, scroll, canceled);
}
