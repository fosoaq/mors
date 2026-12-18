//! Parkour: jumps at the very edge of a block (edge distance).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "parkour";

pub fn info() -> Info {
    Info::new(ID, "Parkour", Category::Movement, "Jumps when you are about to walk off an edge.")
        .setting(
            Setting::float("edge", "Edge distance", 0.001, 0.0, 0.3, 0.001).help("How far before the edge it jumps."),
        )
        .setting(Setting::bool("sprint_only", "Only sprinting", false))
}
