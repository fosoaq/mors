//! Vehicle One Hit: a hit on a boat or a minecart sent many times over, so it breaks at once (19
//! blows for a modern server).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "vehicle_one_hit";

pub fn info() -> Info {
    Info::new(ID, "Vehicle One Hit", Category::Combat, "Breaks boats and minecarts with one hit.")
        .setting(Setting::int("hits", "Hits", 19, 2, 40).help("Blows sent for each of yours."))
}
