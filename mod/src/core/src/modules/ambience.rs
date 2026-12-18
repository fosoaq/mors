//! Ambience: your own time of day and weather.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "ambience";
pub const WEATHER: &[&str] = &["unchanged", "clear", "rain", "thunder"];

pub fn info() -> Info {
    Info::new(ID, "Ambience", Category::Render, "Sets the time of day and the weather you see.")
        .safe()
        .setting(Setting::bool("time", "Change time", true))
        .setting(
            Setting::int("time_of_day", "Time", 6000, 0, 23999)
                .shown_when("time", &["on"])
                .help("0 sunrise, 6000 noon, 18000 midnight."),
        )
        .setting(Setting::choice("weather", "Weather", WEATHER, "unchanged"))
}
