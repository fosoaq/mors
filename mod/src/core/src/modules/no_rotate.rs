//! No Rotate: the server's teleports don't turn your view.

use crate::module::{Category, Info};

pub const ID: &str = "no_rotate";

pub fn info() -> Info {
    Info::new(ID, "No Rotate", Category::Player, "Server teleports don't turn your view.")
}
