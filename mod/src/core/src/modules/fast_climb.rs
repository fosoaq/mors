//! Fast Climb: climbs ladders and vines faster (speed).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "fast_climb";

pub fn info() -> Info {
    Info::new(ID, "Fast Climb", Category::Movement, "Climbs ladders and vines faster.")
        .setting(Setting::float("speed", "Speed", 0.3, 0.12, 1.0, 0.02).unit("b/t"))
}
