//! NoFall: no fall damage (packet mode: the server is told the player stands on the ground while
//! falling, so it never counts a fall; no ground spoof while a mace is held, so its smash still
//! counts).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_fall";

pub fn info() -> Info {
    Info::new(ID, "NoFall", Category::Player, "Takes no fall damage.")
        .setting(Setting::float("min", "From a fall of", 2.0, 1.0, 10.0, 0.5).unit("blocks"))
        .setting(Setting::bool("mace", "Pause with a mace", true).help("A mace's smash needs the fall."))
        .setting(Setting::bool("elytra", "Also gliding", false))
}
