//! Twerk: sneaks up and down (speed).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "twerk";

pub fn info() -> Info {
    Info::new(ID, "Twerk", Category::Player, "Sneaks up and down.")
        .setting(Setting::int("every", "Every", 2, 1, 10).unit("ticks"))
}

/// Whether to sneak on tick `t`.
pub fn down(t: u64, every: u64) -> bool {
    (t / every.max(1)).is_multiple_of(2)
}
