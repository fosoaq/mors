//! Auto Break: the block under your crosshair is broken as if you held the attack button.
//! Entities under the crosshair are left alone.

use crate::module::{Category, Info};

pub const ID: &str = "auto_break";

pub fn info() -> Info {
    Info::new(ID, "Auto Break", Category::World, "Breaks the block you look at.")
}
