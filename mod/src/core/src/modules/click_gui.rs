//! Click GUI: the menu itself (`crate::gui`) is opened by this module's bind; it is never "on".

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "click_gui";

pub fn info() -> Info {
    Info::new(ID, "Click GUI", Category::Client, "The menu: every module and its settings. Right Shift opens it.")
        .safe()
        .bind("rshift")
        .setting(Setting::bool("blur", "Blur", true).help("The game's menu blur behind the menu."))
        .setting(Setting::float("blur_radius", "Blur radius", 6.0, 1.0, 16.0, 1.0))
}
