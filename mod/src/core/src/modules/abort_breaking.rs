//! Abort Breaking: letting go of a block you are digging keeps the dig. The client never stops
//! the break (`stopDestroyBlock`), so it sends no abort, the crack stays, and digging the same
//! block again carries on from where it was while the server's clock kept running since the start.

use crate::module::{Category, Info};

pub const ID: &str = "abort_breaking";

pub fn info() -> Info {
    Info::new(ID, "Abort Breaking", Category::World, "Letting go of a block keeps how far you dug it.")
}
