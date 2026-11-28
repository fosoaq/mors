//! Keep Sprint: a hit no longer stops your sprint or cuts your speed. The server still slows its
//! copy of you for that hit.

use crate::module::{Category, Info};

pub const ID: &str = "keep_sprint";

pub fn info() -> Info {
    Info::new(ID, "Keep Sprint", Category::Combat, "Hitting no longer stops your sprint.")
}
