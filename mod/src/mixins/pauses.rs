// Single player's pause menu: while Kill Aura hits in AFK mode, the world keeps running.
fn mors_pauses(game: &Game<'_>) -> std::ops::ControlFlow<bool> {
    crate::game::remote::mors_combat::pauses(game)
}
