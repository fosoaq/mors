//! Anti Void: never falls into the void: jump out, fly, or a push up once the player drops below
//! the world.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_void";
pub const MODES: &[&str] = &["jump", "hover"];

pub fn info() -> Info {
    Info::new(ID, "Anti Void", Category::Movement, "Stops you falling into the void.")
        .setting(
            Setting::choice("mode", "Mode", MODES, "jump").help("Jump: pushed back up. Hover: held where you are."),
        )
        .setting(
            Setting::int("margin", "Below the bottom", 5, 0, 60)
                .unit(" m")
                .help("Acts this far under the world's lowest block."),
        )
}
