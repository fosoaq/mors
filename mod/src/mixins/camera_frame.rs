// Each frame: Freecam's flight starts and ends.
fn mors_camera_frame(game: &mut Game<'_>) {
    crate::game::mors_camera::frame(game);
}
