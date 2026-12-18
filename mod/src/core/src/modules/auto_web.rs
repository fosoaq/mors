//! Auto Web: puts cobwebs on the nearest player's feet (range, doubles = the head too, rotate).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_web";

pub fn info() -> Info {
    Info::new(ID, "Auto Web", Category::Combat, "Places cobwebs on the nearest player.")
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::bool("doubles", "Head too", false))
        .setting(Setting::bool("friends", "Skip friends", true))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks"))
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
}
