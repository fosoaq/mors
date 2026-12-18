//! Auto Shearer: shears the woolly sheep (and bogged, snow golems, mooshrooms if asked) around you
//! (distance, anti break, rotate).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_shearer";

pub fn info() -> Info {
    Info::new(ID, "Auto Shearer", Category::World, "Shears nearby sheep.")
        .setting(Setting::float("range", "Range", 4.0, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::bool("anti_break", "Anti break", true).help("Leaves shears with little durability alone."))
        .setting(Setting::int("delay", "Delay", 4, 0, 20).unit("ticks"))
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
    pub sheared: Vec<(u32, u64)>,
}
