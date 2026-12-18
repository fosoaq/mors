//! Self Web: a cobweb at your own feet when a player comes close (mode always or smart, range,
//! doubles, turn off).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "self_web";
pub const MODES: &[&str] = &["smart", "always"];

pub fn info() -> Info {
    Info::new(ID, "Self Web", Category::Combat, "Puts a cobweb at your feet when an enemy comes close.")
        .setting(Setting::choice("mode", "Mode", MODES, "smart"))
        .setting(
            Setting::float("range", "Enemy range", 3.0, 1.0, 8.0, 0.5).unit("blocks").shown_when("mode", &["smart"]),
        )
        .setting(Setting::bool("doubles", "Head too", false))
        .setting(Setting::bool("turn_off", "Off when placed", true))
}
