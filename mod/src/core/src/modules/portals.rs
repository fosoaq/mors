//! Portals: screens (chat, inventory, containers) stay open while you stand in a nether portal.

use crate::module::{Category, Info};

pub const ID: &str = "portals";

pub fn info() -> Info {
    Info::new(ID, "Portals", Category::Player, "Keeps screens open inside nether portals.")
}
