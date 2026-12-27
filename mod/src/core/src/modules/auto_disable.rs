//! Auto Disable: turns modules off when you die or the server sets you back (modules, on flag, on
//! death).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_disable";

pub fn info() -> Info {
    Info::new(ID, "Auto Disable", Category::Client, "Turns chosen modules off when you die or are set back.")
        .setting(
            Setting::list(
                "modules",
                "Modules",
                &["flight", "speed", "blink", "timer", "long_jump", "elytra_fly", "scaffold", "nuker"],
            )
            .of(crate::setting::Ids::Modules),
        )
        .setting(Setting::bool("death", "On death", true))
        .setting(Setting::bool("setback", "On setback", true).help("The server moved you back (a rubber band)."))
}
