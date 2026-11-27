// While X-Ray hides the terrain, the entity culler stays off (it runs only with vanilla's models).
fn mors_xray_occlusion(game: &Game<'_>) -> core::ops::ControlFlow<bool> {
    let _ = game;
    if crate::game::mors_render::xray_asked() {
        core::ops::ControlFlow::Break(false)
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
