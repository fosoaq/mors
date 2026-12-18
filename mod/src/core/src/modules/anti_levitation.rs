//! Anti Levitation: Levitation (shulker bullets) does not lift you; jump still rises.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_levitation";

pub fn info() -> Info {
    Info::new(ID, "Anti Levitation", Category::Movement, "Stops Levitation from lifting you.")
        .setting(Setting::bool("fall", "Fall normally", true).help("Off: hover in place instead."))
}
