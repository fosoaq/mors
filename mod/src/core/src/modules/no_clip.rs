//! NoClip: you fly through blocks (no collisions at all), steered by the movement keys, jump
//! up, sneak down (speed, disable on setback; no "only in vehicle": a ridden vehicle's moves are
//! not the player's). Servers check moves: expect to be set back outside singleplayer.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_clip";

pub fn info() -> Info {
    Info::new(ID, "NoClip", Category::Movement, "Flies through blocks.")
        .setting(Setting::float("speed", "Speed", 0.32, 0.05, 2.0, 0.01).unit(" b/t"))
        .setting(Setting::bool("setback_off", "Off on setback", true).help("Turns off when the server moves you back."))
}
