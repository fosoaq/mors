// No Bob: the walk's bob amount as the view's bob matrix reads it (none while No Bob is on).
fn mors_no_bob(bob: f32) -> f32 {
    if ::mors::core::runtime::try_with(|rt| rt.registry.is_on(::mors::core::modules::no_bob::ID) && !rt.registry.panicked()) == Some(true) { 0.0 } else { bob }
}
