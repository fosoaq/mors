//! No Ghost Blocks: the client doesn't guess a block broken before the server says so, so a
//! refused dig never leaves a ghost behind (breaking only; placing can't be had here: Horizon
//! shows the server's placed block through the client's own guess).

use crate::module::{Category, Info};

pub const ID: &str = "no_ghost_blocks";

pub fn info() -> Info {
    Info::new(ID, "No Ghost Blocks", Category::World, "Waits for the server before showing a block broken.")
}
