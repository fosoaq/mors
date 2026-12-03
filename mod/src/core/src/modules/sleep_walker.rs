//! Sleep Walker: in a bed you get up on your side while the server still has you asleep, so you
//! can look around and move a little (a vanilla server pulls you back past a block) with a
//! sleeper's small box: each tick a sleeping player stands and forgets the bed, and the bed
//! screen closes.

use crate::module::{Category, Info};

pub const ID: &str = "sleep_walker";

pub fn info() -> Info {
    Info::new(ID, "Sleep Walker", Category::Player, "Stand up in a bed while the server still has you asleep.")
}
