// Server tick hook: publishes the integrated server's singleplayer seed for Seed Cracker and Enchant Reveal.
fn mors_server_tick(game: &mut Game<'_>) {
    crate::game::remote::mors_seed::server_tick(game);
    crate::game::mors_enchant::server_tick(game);
}
