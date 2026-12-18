//! Super Knockback: every blow lands as a sprinting one, knocking the target further: the server
//! is told the sprint stopped and started again just before it (packet mode, only moving).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "super_knockback";

pub fn info() -> Info {
    Info::new(ID, "Super Knockback", Category::Combat, "Your hits knock further.").setting(Setting::bool(
        "moving",
        "Only while moving",
        false,
    ))
}
