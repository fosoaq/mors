// A look from the mouse or a controller: Freecam's camera or Free Look's head takes it, not the player.
fn mors_camera_turn(game: &mut Game<'_>, x: f64, y: f64) -> core::ops::ControlFlow<()> {
    if crate::game::mors_camera::turn(game, x, y) || crate::game::mors_camera::unlimited_turn(game, x, y) {
        core::ops::ControlFlow::Break(())
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
