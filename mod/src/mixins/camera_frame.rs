// Each frame: Freecam's flight starts and ends; Anti AFK's turn drawn a frame's worth.
fn mors_camera_frame(game: &mut Game<'_>, elapsed: std::time::Duration) {
    crate::game::mors_camera::frame(game);
    crate::game::mors_afk::frame(game, elapsed);
}
