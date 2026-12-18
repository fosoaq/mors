//! Terrain Speed: soul sand and honey no longer slow you.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "terrain_speed";

pub fn info() -> Info {
    Info::new(ID, "Terrain Speed", Category::Movement, "Walk on soul sand and honey at full speed.")
        .setting(Setting::bool("soul_sand", "Soul sand", true))
        .setting(Setting::bool("honey", "Honey", true))
}

/// The slowdown a block under the feet gives (`Block.speedFactor`), if Terrain Speed takes it off.
pub fn factor(block: &str, soul_sand: bool, honey: bool) -> Option<f64> {
    match block {
        "minecraft:soul_sand" if soul_sand => Some(0.4),
        "minecraft:honey_block" if honey => Some(0.4),
        _ => None,
    }
}
