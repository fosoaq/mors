// Portals: the player counts as out of a portal's transition (screens may open).
fn mors_portals_keys() -> core::ops::ControlFlow<bool> {
    if ::mors::core::runtime::try_with(|rt| {
        rt.registry.is_on(::mors::core::modules::portals::ID) && !rt.registry.panicked()
    }) == Some(true)
    {
        core::ops::ControlFlow::Break(false)
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
