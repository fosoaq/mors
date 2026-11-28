//! Enderman Look: never looks an enderman in the eyes.

use crate::{module::{Category, Info}};

pub const ID: &str = "enderman_look";

pub fn info() -> Info {
    Info::new(ID, "Enderman Look", Category::World, "Looks away when an enderman's eyes come under the crosshair.")
}
