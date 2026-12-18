//! Auto F5: the third person view while gliding with an elytra or riding, first person again
//! after.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_f5";

pub fn info() -> Info {
    Info::new(ID, "Auto F5", Category::Render, "Third person while gliding or riding.")
        .safe()
        .setting(Setting::bool("elytra", "Gliding", true))
        .setting(Setting::bool("riding", "Riding", false))
        .setting(Setting::choice("view", "View", &["back", "front"], "back"))
}
