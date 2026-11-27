// The wheel while Freecam flies: its speed.
fn mors_camera_wheel(scroll: [f64; 2], canceled: &mut bool) {
    crate::game::mors_camera::wheel(scroll, canceled);
}
