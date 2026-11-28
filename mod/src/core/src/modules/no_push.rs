//! No Push: other entities don't push you.

use crate::module::{Category, Info};

pub const ID: &str = "no_push";

pub fn info() -> Info {
    Info::new(ID, "No Push", Category::Movement, "Other mobs and players don't push you.")
}
