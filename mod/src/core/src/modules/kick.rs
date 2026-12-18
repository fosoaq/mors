//! Kick: leaves the server the moment it is turned on, with a reason of your choice in the
//! disconnect screen (a quick, clean exit). It turns itself off.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "kick";

pub fn info() -> Info {
    Info::new(ID, "Kick", Category::Server, "Leaves the server at once.").setting(Setting::text(
        "reason",
        "Reason",
        "Disconnected",
    ))
}
