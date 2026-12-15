//! HUD: what Mors writes on the screen while playing. Its components, where they stand and how they
//! look are `hud_layout`'s.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "hud";

pub fn info() -> Info {
    Info::new(ID, "HUD", Category::Client, "Information on the screen. Open the chat to drag its elements.")
        .on()
        .safe()
        .setting(Setting::bool("watermark", "Watermark", true))
        .setting(Setting::bool("module_list", "Module list", true))
        .setting(Setting::bool("notices", "Notices", true))
        .setting(Setting::color("accent", "Accent", 0xff9a4dff))
}
