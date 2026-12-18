//! Zoom: the game's own zoom (as a spyglass's), held on a key; the wheel zooms further in or out
//! while it is on.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "zoom";

pub fn info() -> Info {
    Info::new(ID, "Zoom", Category::Render, "Zooms in while its key is held.")
        .bind("c")
        .safe()
        .setting(Setting::float("factor", "Factor", 4.0, 1.5, 10.0, 0.5).unit("×"))
        .setting(Setting::bool("smooth", "Smooth", true).help("Eases into the zoom."))
        .setting(Setting::bool("wheel", "Wheel zooms", true).help("The mouse wheel changes the factor while zoomed."))
        .setting(
            Setting::float("turn", "Mouse speed", 0.5, 0.05, 1.0, 0.05).help("How fast the view turns while zoomed."),
        )
}

/// The game's zoom request: factor, smooth, turn scale.
pub fn request(factor: f64, smooth: bool, turn: f64) -> (f32, bool, f32) {
    (factor.clamp(1.0, 10.0) as f32, smooth, turn.clamp(0.05, 1.0) as f32)
}
