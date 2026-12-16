// No Status Effects (Darkness): suppresses darkness lightmap dimming while enabled.
fn mors_dark_light() -> core::ops::ControlFlow<(f32, f32)> {
    if ::mors::no_darkness() {
        return core::ops::ControlFlow::Break((0.0, 0.0));
    }
    core::ops::ControlFlow::Continue(())
}
