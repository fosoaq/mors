//! `MORS_LAUNCHER_SHOT=<file.png>`: a picture of the window, rendered off screen from its last frame,
//! then the launcher quits. For development only (the `shot` feature: GPUI's test support).

use std::path::Path;

#[cfg(feature = "shot")]
pub fn capture(window: &mut gpui::Window, cx: &mut gpui::App, path: &Path) -> Result<(), String> {
    // A sleeping display sends no frames: draw this one now.
    window.refresh();
    let _ = window.draw(cx);
    window.render_to_image().map_err(|e| e.to_string())?.save(path).map_err(|e| e.to_string())
}

#[cfg(not(feature = "shot"))]
pub fn capture(_: &mut gpui::Window, _: &mut gpui::App, _: &Path) -> Result<(), String> {
    Err("Build with --features shot for pictures of the window.".into())
}
