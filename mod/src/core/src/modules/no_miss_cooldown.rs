//! No Miss Cooldown: a swing at nothing doesn't block the next one.

use crate::module::{Category, Info};

pub const ID: &str = "no_miss_cooldown";

pub fn info() -> Info {
    Info::new(ID, "No Miss Cooldown", Category::Combat, "Missing a swing doesn't stop the next one.")
}
