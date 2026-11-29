//! No Pitch Limit: look up and down past straight, turning the view over. The server is still
//! told a pitch within ±90°.

use crate::module::{Category, Info};

pub const ID: &str = "no_pitch_limit";

pub fn info() -> Info {
    Info::new(ID, "No Pitch Limit", Category::Render, "Lets the view turn past straight up and down.")
}
