//! Long Jump: jumps far (vanilla mode: a horizontal boost as the jump starts).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "long_jump";

pub fn info() -> Info {
    Info::new(ID, "Long Jump", Category::Movement, "Makes your jumps go much farther.")
        .setting(Setting::float("boost", "Boost", 3.0, 1.0, 8.0, 0.1).unit("×"))
        .setting(Setting::bool("once", "Turn off after a jump", false))
}
