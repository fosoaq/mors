//! Boat Fly: a boat you ride goes where you steer it, at your speed, up with jump and down with
//! sprint, hovering otherwise (horizontal and vertical speed).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "boat_fly";

pub fn info() -> Info {
    Info::new(ID, "Boat Fly", Category::Movement, "Fly and speed in the boat you ride.")
        .setting(Setting::float("speed", "Speed", 1.0, 0.1, 5.0, 0.1).unit("b/t"))
        .setting(Setting::float("vertical", "Vertical speed", 0.4, 0.0, 2.0, 0.05).unit("b/t"))
        .setting(
            Setting::float("fall", "Fall", 0.0, 0.0, 0.5, 0.01).unit("b/t").help("How fast it sinks with no key held."),
        )
}
