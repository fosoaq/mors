//! Trident Boost: a riptide trident launches you further (multiplier, allow out of water). Out of
//! water the server usually refuses the spin, so that option is for servers that don't check.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "trident_boost";

pub fn info() -> Info {
    Info::new(ID, "Trident Boost", Category::Movement, "Riptide tridents launch you further.")
        .setting(Setting::float("multiplier", "Multiplier", 2.0, 1.0, 5.0, 0.1))
        .setting(
            Setting::bool("dry", "Out of water", false).help("Riptide without water or rain (most servers refuse it)."),
        )
}
