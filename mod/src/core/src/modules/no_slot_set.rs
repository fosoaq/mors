//! No Slot Set: the server can't change your selected hotbar slot.

use crate::module::{Category, Info};

pub const ID: &str = "no_slot_set";

pub fn info() -> Info {
    Info::new(ID, "No Slot Set", Category::Player, "The server can't switch your hotbar slot.")
}
