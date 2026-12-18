//! Dank Bobbing: the view bobs far more as you walk (intensity).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "dank_bobbing";

pub fn info() -> Info {
    Info::new(ID, "Dank Bobbing", Category::Render, "Makes the walking bob much bigger.").setting(Setting::float(
        "intensity",
        "Intensity",
        4.0,
        1.0,
        20.0,
        0.5,
    ))
}
