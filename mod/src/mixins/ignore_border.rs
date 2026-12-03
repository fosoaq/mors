// Collisions ignore border: the player's own moves are given no world border.
fn mors_ignore_border(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    if !::mors::core::live::ignore_border() {
        return ::core::ops::ControlFlow::Continue(());
    }
    if let Some(p) = game.player.as_mut() {
        p.border = None;
    }
    ::core::ops::ControlFlow::Break(())
}
