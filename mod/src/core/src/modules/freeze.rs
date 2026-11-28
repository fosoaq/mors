//! Freeze: the server keeps you where you were: no position packets go while it is on. Unlike
//! Blink, nothing is held: when it ends the next position goes out as is (a vanilla server takes
//! a jump under 10 blocks, sets a longer one back).

use crate::module::{Category, Info};

pub const ID: &str = "freeze";

pub fn info() -> Info {
    Info::new(ID, "Freeze", Category::Movement, "The server keeps seeing you where you were.")
}
