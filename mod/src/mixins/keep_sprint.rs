// Keep Sprint: no slowdown or sprint stop after a hit.
fn mors_keep_sprint() -> core::ops::ControlFlow<()> {
    if ::mors::core::runtime::try_with(|rt| {
        rt.registry.is_on(::mors::core::modules::keep_sprint::ID) && !rt.registry.panicked()
    }) == Some(true)
    {
        core::ops::ControlFlow::Break(())
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
