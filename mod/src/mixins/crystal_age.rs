// Crystal View: the age the crystal's spin and bob run on.
fn mors_crystal_age(age: f32) -> f32 {
    ::mors::core::runtime::try_with(|rt| ::mors::core::modules::crystal_view::age(&rt.registry, age)).unwrap_or(age)
}
