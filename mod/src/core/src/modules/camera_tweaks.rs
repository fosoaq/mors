//! Camera Tweaks: the third person camera's distance (the clip alone is Camera Clip).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "camera_tweaks";

pub fn info() -> Info {
    Info::new(ID, "Camera Tweaks", Category::Render, "Sets how far the third person camera stays.")
        .setting(Setting::float("distance", "Distance", 4.0, 1.0, 30.0, 0.5).unit(" blocks"))
        .setting(
            Setting::bool("clip", "Through blocks", false).help("The camera goes through walls instead of closing in."),
        )
}
