// No Status Effects (Darkness): suppresses darkness fog while enabled.
fn mors_dark_fog() -> core::ops::ControlFlow<Option<f32>> {
    if ::mors::no_darkness() {
        return core::ops::ControlFlow::Break(None);
    }
    core::ops::ControlFlow::Continue(())
}
