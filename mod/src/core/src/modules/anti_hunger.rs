//! Anti Hunger: saves food (sprint: the server never hears the sprint start, so sprinting and
//! sprint-jumping cost a walk's food).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_hunger";

pub fn info() -> Info {
    Info::new(ID, "Anti Hunger", Category::Player, "Makes sprinting cost less food.")
        .setting(Setting::bool("sprint", "Hide sprinting", true).help("The server is never told you sprint."))
}
