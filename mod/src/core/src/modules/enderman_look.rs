//! Enderman Look: never looks an enderman in the eyes.

use crate::{module::{Category, Info}};

pub const ID: &str = "enderman_look";

pub fn info() -> Info {
    Info::new(ID, "Enderman Look", Category::World, "Looks away before an enderman sees you staring at it.")
}
