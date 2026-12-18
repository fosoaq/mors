// Camera Tweaks: the third person camera's distance, after the mods' hooks.
fn mors_camera_distance(_done: (), distance: &mut f32) {
    use ::mors::core::modules::camera_tweaks as ct;
    if let Some(Some(d)) = ::mors::core::runtime::try_with(|rt| {
        (rt.registry.is_on(ct::ID) && !rt.registry.panicked()).then(|| rt.registry.float(ct::ID, "distance") as f32)
    }) {
        *distance = d;
    }
}
