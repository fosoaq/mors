// Attack, use and pick block: none while Freecam flies (except Freecam loot peek on Use).
fn mors_camera_interaction(
    game: &mut Game<'_>,
    key: mod_api::InteractionKey,
    swing_hand: &mut bool,
    canceled: &mut bool,
) {
    crate::game::mors_camera::interaction(game, key, swing_hand, canceled);
}
