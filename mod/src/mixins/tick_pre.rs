// The start of the client's tick, before the player moves.
fn mors_tick_pre(game: &mut Game<'_>) {
    crate::game::remote::mors_net::tick_pre(game);
    crate::game::mors_player::sleep_walker(game);
}
