//! Auto Jump: keeps jumping while you walk (bunny hop): always, or only when moving; sprint jumps.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_jump";
pub const WHEN: &[&str] = &["moving", "always"];

pub fn info() -> Info {
    Info::new(ID, "Auto Jump", Category::Movement, "Jumps for you whenever you are on the ground.")
        .setting(Setting::choice("when", "When", WHEN, "moving"))
}
