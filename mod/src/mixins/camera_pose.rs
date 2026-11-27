// Each frame's camera: Freecam's, or turned by Free Look.
fn mors_camera_pose(game: &Game<'_>, position: &mut [f64; 3], yaw: &mut f32, pitch: &mut f32) {
    crate::game::mors_camera::pose(game, position, yaw, pitch);
}
