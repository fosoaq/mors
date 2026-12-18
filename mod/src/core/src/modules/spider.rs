//! Spider: climbs walls (climb speed, vanilla mode).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "spider";

pub fn info() -> Info {
    Info::new(ID, "Spider", Category::Movement, "Climbs up walls you walk into.")
        .setting(Setting::float("speed", "Climb speed", 0.2, 0.05, 1.0, 0.05).unit("b/t"))
        .setting(Setting::bool("sneak_hold", "Sneak holds", true).help("Sneaking keeps you in place on the wall."))
}
