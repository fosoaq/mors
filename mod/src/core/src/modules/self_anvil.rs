//! Self Anvil: an anvil placed over your head that falls into your hole and fills it with you.
//! Auto Anvil drops anvils on the nearest enemy (range, height, delay, friends).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "self_anvil";
pub const AUTO: &str = "auto_anvil";

pub const ANVILS: &[&str] = &["anvil", "chipped_anvil", "damaged_anvil"];

pub fn info() -> Info {
    Info::new(ID, "Self Anvil", Category::Combat, "Drops an anvil into your own hole.")
}

pub fn auto_info() -> Info {
    Info::new(AUTO, "Auto Anvil", Category::Combat, "Drops anvils on the nearest enemy.")
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.1).unit(" m"))
        .setting(Setting::int("height", "Height", 3, 2, 5).unit(" blocks").help("How far over the head."))
        .setting(Setting::int("delay", "Delay", 10, 0, 40).unit(" ticks"))
        .setting(Setting::bool("friends", "Not friends", true))
}
