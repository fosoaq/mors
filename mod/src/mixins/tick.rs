// The client's tick, for every module.
fn mors_tick(game: &mut Game<'_>) {
    crate::game::mors_bus::tick(game);
}
