//! No Bob: the view stops bobbing as you walk, without changing your View Bobbing option.

use crate::module::{Category, Info};

pub const ID: &str = "no_bob";

pub fn info() -> Info {
    Info::new(ID, "No Bob", Category::Render, "The view stops bobbing as you walk.").safe()
}
