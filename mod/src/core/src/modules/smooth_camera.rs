//! Smooth Camera: the cinematic camera while on, without its key.

use crate::module::{Category, Info};

pub const ID: &str = "smooth_camera";

pub fn info() -> Info {
    Info::new(ID, "Smooth Camera", Category::Render, "Turns the view smoothly, as the cinematic camera.").safe()
}
