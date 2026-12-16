// Silent Sneak: renders the local player model crouching when Visual Crouch is enabled.
fn mors_silent_visual_crouch(crouching: bool) -> bool {
    crouching || ::mors::visual_crouch()
}
