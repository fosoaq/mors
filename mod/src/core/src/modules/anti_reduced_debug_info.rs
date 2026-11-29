//! Anti Reduced Debug Info: the debug screen keeps your coordinates and the rest when the server
//! turns reduced debug info on.

use crate::module::{Category, Info};

pub const ID: &str = "anti_reduced_debug_info";

pub fn info() -> Info {
    Info::new(ID, "Anti Reduced Debug Info", Category::Server, "Keeps the full debug screen on any server.")
}
