//! Hide: nothing of Mors shows on the screen (the HUD, notices, ESP and every drawing in the
//! world) while its modules keep working, for streams and screen shares. The click GUI still
//! opens.

use crate::module::{Category, Info};

pub const ID: &str = "hide";

pub fn info() -> Info {
    Info::new(ID, "Hide", Category::Client, "Hides everything Mors draws; the modules keep working.")
}
