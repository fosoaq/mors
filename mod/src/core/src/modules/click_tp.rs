//! Click TP: the use key with an empty hand takes you onto the block you look at (max distance).
//! Servers refuse moves over about 10 blocks at once.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "click_tp";

pub fn info() -> Info {
    Info::new(ID, "Click TP", Category::Movement, "Teleports you onto the block you right-click with an empty hand.")
        .setting(Setting::float("distance", "Max distance", 8.0, 2.0, 10.0, 0.5).unit("blocks"))
}
