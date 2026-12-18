//! Auto Bow: lets go of a drawn bow at full power (or sooner, Bow Spam, with its charge).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_bow";

pub fn info() -> Info {
    Info::new(ID, "Auto Bow", Category::Combat, "Shoots as soon as the bow is drawn.").setting(
        Setting::int("charge", "Draw for", 20, 3, 20).unit("ticks").help("20 is full power; less shoots faster."),
    )
}
