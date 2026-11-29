// Anti Reduced Debug Info: the debug screen is never reduced.
fn mors_anti_reduced_debug() -> core::ops::ControlFlow<bool> {
    use ::mors::core::modules::anti_reduced_debug_info as ard;
    if ::mors::core::runtime::try_with(|rt| rt.registry.is_on(ard::ID) && !rt.registry.panicked()) == Some(true) {
        core::ops::ControlFlow::Break(false)
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
