//! Reach: hits and builds farther (extra block reach, extra entity reach) through the game's own
//! interaction range attributes; a vanilla server allows about 3 blocks over its own range before
//! it refuses.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "reach";

pub fn info() -> Info {
    Info::new(ID, "Reach", Category::Player, "Lets you reach blocks and entities farther away.")
        .setting(Setting::float("entity", "Extra entity reach", 1.0, 0.0, 3.0, 0.1).unit(" m"))
        .setting(Setting::float("block", "Extra block reach", 1.0, 0.0, 3.0, 0.1).unit(" m"))
}
