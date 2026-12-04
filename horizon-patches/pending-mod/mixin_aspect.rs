// Aspect: the width over height the world is drawn with.
fn mors_aspect(aspect: f32) -> f32 {
    ::mors::core::runtime::try_with(|rt| ::mors::core::modules::aspect::ratio(&rt.registry, aspect)).unwrap_or(aspect)
}
