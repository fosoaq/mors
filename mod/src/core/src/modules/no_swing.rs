//! No Swing: the server never hears your hand swing.

use crate::module::{Category, Info};

pub const ID: &str = "no_swing";

pub fn info() -> Info {
    Info::new(ID, "No Swing", Category::Player, "Others don't see your arm swing.")
}
