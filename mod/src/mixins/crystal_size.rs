// Crystal View: the scale of an end crystal (vanilla 2).
fn mors_crystal_size(scale: f32) -> f32 {
    ::mors::core::runtime::try_with(|rt| ::mors::core::modules::crystal_view::scale(&rt.registry, scale))
        .unwrap_or(scale)
}
