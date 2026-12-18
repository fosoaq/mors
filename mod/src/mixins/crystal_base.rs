// Crystal View: whether the crystal's base shows.
fn mors_crystal_base(shown: bool) -> bool {
    ::mors::core::runtime::try_with(|rt| ::mors::core::modules::crystal_view::show_base(&rt.registry, shown))
        .unwrap_or(shown)
}
