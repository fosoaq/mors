// Crystal View: the crystal's vertex colour.
fn mors_crystal_tint(color: u32) -> u32 {
    ::mors::core::runtime::try_with(|rt| ::mors::core::modules::crystal_view::color(&rt.registry, color))
        .unwrap_or(color)
}
