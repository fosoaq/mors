//! Build Height: a block used from above at the top of the world is used from below instead, so
//! the server takes the click (a click on the top face up there is refused as "too high").

use crate::module::{Category, Info};

pub const ID: &str = "build_height";

pub fn info() -> Info {
    Info::new(ID, "Build Height", Category::World, "Lets you use blocks at the top of the world.")
}
