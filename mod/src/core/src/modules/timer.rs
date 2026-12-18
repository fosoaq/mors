//! Timer: the game runs faster or slower (speed); servers see the speed, so keep it near 1.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "timer";

pub fn info() -> Info {
    Info::new(ID, "Timer", Category::World, "Speeds up or slows down the game's ticks.")
        .setting(Setting::float("speed", "Speed", 1.2, 0.1, 5.0, 0.05).unit("×"))
}
