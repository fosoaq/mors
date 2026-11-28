//! Chest Swap: swaps the worn chestplate and an elytra in one press, then turns itself off (best
//! chestplate, stay on).

use crate::module::{Category, Info};

pub const ID: &str = "chest_swap";

pub fn info() -> Info {
    Info::new(ID, "Chest Swap", Category::Player, "Swaps your chestplate for an elytra, or back; bind it to a key.")
}
