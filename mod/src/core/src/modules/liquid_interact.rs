//! Liquid Interact: your crosshair stops at water and lava, so blocks go on top of them. Blocks
//! under a liquid can't be mined while it is on.

use crate::module::{Category, Info};

pub const ID: &str = "liquid_interact";

pub fn info() -> Info {
    Info::new(ID, "Liquid Interact", Category::Player, "Lets you place blocks on water and lava.")
}
