// Portals: a screen open in a nether portal stays.
fn mors_portals(game: &mut Game<'_>) -> core::ops::ControlFlow<bool> {
    if ::mors::core::runtime::try_with(|rt| {
        rt.registry.is_on(::mors::core::modules::portals::ID) && !rt.registry.panicked()
    }) != Some(true)
    {
        return core::ops::ControlFlow::Continue(());
    }
    let inside = std::mem::take(&mut game.portals.client_inside);
    game.portals.client_was_inside = inside;
    if !inside {
        return core::ops::ControlFlow::Break(false);
    }
    if game.screen_fx.portal == 0.0 {
        let pitch = game.world.random.next_float() * 0.4 + 0.8;
        game.audio.play("minecraft:block.portal.trigger", None, 0.25, pitch);
    }
    core::ops::ControlFlow::Break(true)
}
