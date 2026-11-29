//! Multitask: you can attack while eating, drinking, blocking or drawing a bow. The game drops
//! the attack clicks while an item is in use; a new press of the attack key strikes all the same.

use crate::module::{Category, Info};

pub const ID: &str = "multitask";

pub fn info() -> Info {
    Info::new(ID, "Multitask", Category::Player, "Attack while eating, blocking or drawing a bow.")
}
