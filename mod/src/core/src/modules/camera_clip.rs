//! Camera Clip: the third person camera passes through blocks instead of closing in on you.

use crate::module::{Category, Info};

pub const ID: &str = "camera_clip";

pub fn info() -> Info {
    Info::new(ID, "Camera Clip", Category::Render, "The third person camera goes through walls.")
}
