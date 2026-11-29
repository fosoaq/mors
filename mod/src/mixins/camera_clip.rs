// Camera Clip (and Camera Tweaks' clip): the blocks the camera's rays meet have no shape.
fn mors_camera_clip() -> core::ops::ControlFlow<io::Result<VoxelShape>> {
    use ::mors::core::modules::{camera_clip as cc, camera_tweaks as ct};
    let through = ::mors::core::runtime::try_with(|rt| {
        let r = &rt.registry;
        !r.panicked() && (r.is_on(cc::ID) || (r.is_on(ct::ID) && r.bool(ct::ID, "clip")))
    });
    if through == Some(true) {
        core::ops::ControlFlow::Break(Ok(VoxelShape::empty()))
    } else {
        core::ops::ControlFlow::Continue(())
    }
}
