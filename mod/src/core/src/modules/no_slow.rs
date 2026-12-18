//! No Slow: no slowdown while eating, drinking, blocking or drawing a bow, and optionally while
//! sneaking.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_slow";
/// The game's `sneaking_speed` default.
pub const SNEAK_SPEED: f64 = 0.3;

pub fn info() -> Info {
    Info::new(ID, "No Slow", Category::Movement, "Walks at full speed while using items.")
        .setting(Setting::bool("items", "Using items", true).help("Eating, drinking, blocking, drawing a bow."))
        .setting(Setting::bool("sprint", "Keep sprinting", true).help("Using an item no longer stops a sprint."))
        .setting(Setting::bool("sneaking", "Sneaking", false).help("Sneaks at walking speed."))
}
