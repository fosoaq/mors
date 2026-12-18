//! Sneak: always sneaks (vanilla mode; a packet mode would only tell the server, which Horizon's
//! input packet does the same way as holding the key).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "sneak";

pub fn info() -> Info {
    Info::new(ID, "Sneak", Category::Movement, "Sneaks all the time.").setting(
        Setting::bool("only_ground", "Only on the ground", false).help("Lets go while in the air, swimming or flying."),
    )
}
