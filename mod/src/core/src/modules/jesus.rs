//! Jesus: walks on water and lava (bob mode: floats up to the surface and stays there; dips when
//! sneaking, when burning in water, after a long fall).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "jesus";

pub fn info() -> Info {
    Info::new(ID, "Jesus", Category::Movement, "Lets you walk on water and lava.")
        .setting(Setting::bool("water", "Water", true))
        .setting(Setting::bool("lava", "Lava", true))
        .setting(Setting::bool("dip_sneak", "Dip when sneaking", true))
        .setting(Setting::float("speed", "Float speed", 0.12, 0.02, 0.5, 0.01).unit("b/t"))
}
