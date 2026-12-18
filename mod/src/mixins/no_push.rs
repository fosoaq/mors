// No Push: no pushes from the entities around the player.
fn mors_no_push() -> core::ops::ControlFlow<Vec3> {
    if ::mors::core::runtime::try_with(|rt| {
        rt.registry.is_on(::mors::core::modules::no_push::ID) && !rt.registry.panicked()
    }) == Some(true)
    {
        core::ops::ControlFlow::Break(Vec3::ZERO)
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
