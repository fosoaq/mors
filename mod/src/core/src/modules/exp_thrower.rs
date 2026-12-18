//! EXP Thrower: throws bottles o' enchanting at your feet, to mend your gear (only while mending
//! gear is worn down, threshold, delay).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "exp_thrower";

pub fn info() -> Info {
    Info::new(ID, "EXP Thrower", Category::Player, "Throws experience bottles at your feet to mend your gear.")
        .setting(
            Setting::bool("only_repair", "Only to repair", true)
                .help("Only while a worn Mending item is below the threshold."),
        )
        .setting(Setting::int("threshold", "Repair below", 90, 10, 100).unit("%").shown_when("only_repair", &["on"]))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks"))
        .setting(Setting::bool("turn_off", "Off when repaired", false))
}
