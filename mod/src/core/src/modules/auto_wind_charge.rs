//! Auto Wind Charge: a wind charge thrown at your feet as you jump sends you higher. Only the
//! packet looks down; the view stays.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_wind_charge";

pub fn info() -> Info {
    Info::new(ID, "Auto Wind Charge", Category::Movement, "Throws a wind charge under you when you jump.")
        .setting(Setting::bool("sneak", "Not while sneaking", true))
}
