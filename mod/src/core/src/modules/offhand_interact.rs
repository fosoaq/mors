//! Offhand Interact: every use of the main hand on a block is also made with the off hand, at the
//! same spot (optionally cancelling the main hand's).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "offhand_interact";

pub fn info() -> Info {
    Info::new(ID, "Offhand Interact", Category::Player, "Uses the off hand on blocks along with the main hand.")
        .setting(Setting::bool("cancel_main", "Cancel the main hand's", false))
}
