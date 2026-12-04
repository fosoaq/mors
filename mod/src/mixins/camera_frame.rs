// Each frame: Freecam's flight starts and ends; Anti AFK's turn drawn a frame's worth; the click GUI closed
// by its own bind.
fn mors_camera_frame(game: &mut Game<'_>, elapsed: std::time::Duration) {
    crate::game::mors_camera::frame(game);
    crate::game::mors_afk::frame(game, elapsed);
    crate::game::mors_gui::frame(game);
    crate::game::mors_world::true_sight_frame(game);
    crate::game::mors_world::combine_mobs_frame(game);
}
