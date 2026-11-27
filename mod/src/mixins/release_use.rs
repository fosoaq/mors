// The use button let go: a bite Auto Eat started goes on.
fn mors_release_use(game: &Game<'_>) -> std::ops::ControlFlow<()> {
    crate::game::remote::mors_combat::release(game)
}
