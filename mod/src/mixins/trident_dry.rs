// Trident Boost: the player counts as wet for a riptide trident (this window's client only).
fn mors_trident_dry(wet: bool, game: &Game<'_>) -> bool {
    use ::mors::core::modules::trident_boost as tb;
    if wet || game.remote.is_none() {
        return wet;
    }
    ::mors::core::runtime::try_with(|rt| {
        rt.registry.is_on(tb::ID) && !rt.registry.panicked() && rt.registry.bool(tb::ID, "dry")
    }) == Some(true)
}
