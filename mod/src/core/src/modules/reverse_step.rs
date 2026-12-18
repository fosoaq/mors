//! Reverse Step: steps down blocks at once instead of falling (fall speed, height).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "reverse_step";

pub fn info() -> Info {
    Info::new(ID, "Reverse Step", Category::Movement, "Drops you down steps instead of floating off them.")
        .setting(Setting::float("speed", "Fall speed", 1.0, 0.1, 3.0, 0.1).unit("b/t"))
        .setting(Setting::float("height", "Up to", 3.0, 0.5, 6.0, 0.5).unit(" m"))
}
