//! E-Chest Farmer: ender chests placed and mined, one after another, on the block you look at
//! when it starts, for their obsidian (amount, self toggle).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "echest_farmer";

pub fn info() -> Info {
    Info::new(ID, "E-Chest Farmer", Category::World, "Places and mines ender chests for obsidian.")
        .setting(Setting::int("amount", "Obsidian wanted", 64, 8, 2304))
}

/// What the farmer remembers.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    /// The spot the chests go (above the block looked at when it started).
    pub spot: Option<[i32; 3]>,
    /// The dig under way: progress so far.
    pub dig: Option<f32>,
    /// Ticks to wait before the next step.
    pub wait: u32,
}
