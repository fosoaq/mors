//! No Jump Delay: no wait between jumps while jump is held.

use crate::module::{Category, Info};

pub const ID: &str = "no_jump_delay";

pub fn info() -> Info {
    Info::new(ID, "No Jump Delay", Category::Movement, "Jumps again the moment you land.")
}
