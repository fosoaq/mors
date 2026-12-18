// Portals: a screen open in a nether portal stays.
fn mors_portals(allowed: bool) -> bool {
    allowed
        || ::mors::core::runtime::try_with(|rt| {
            rt.registry.is_on(::mors::core::modules::portals::ID) && !rt.registry.panicked()
        }) == Some(true)
}
