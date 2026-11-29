//! HUD: the watermark, the module list and notices (drawn by the game side's bus).

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "hud";

pub fn info() -> Info {
    Info::new(ID, "HUD", Category::Client, "The watermark, the module list and notices.")
        .on()
        .safe()
        .setting(Setting::bool("watermark", "Watermark", true))
        .setting(Setting::bool("module_list", "Module list", true))
        .setting(Setting::bool("notices", "Notices", true))
        .setting(Setting::color("accent", "Accent", 0xff9a4dff))
}
