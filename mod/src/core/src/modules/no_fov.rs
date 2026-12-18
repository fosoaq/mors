//! No FOV: the view no longer widens and narrows with speed, sprinting, bows and effects.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_fov";

pub fn info() -> Info {
    Info::new(ID, "No FOV", Category::Render, "Keeps your field of view steady.")
        .setting(Setting::float("modifier", "Modifier", 1.0, 0.5, 1.5, 0.05).help("1 = the plain field of view."))
}
