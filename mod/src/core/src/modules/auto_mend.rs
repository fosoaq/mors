//! Auto Mend: puts damaged Mending items in the off hand so experience repairs them, one after
//! another (blacklist, force over the off hand's item, turn off when done).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_mend";

pub fn info() -> Info {
    Info::new(
        ID,
        "Auto Mend",
        Category::Player,
        "Repairs your Mending items with experience, one by one in the off hand.",
    )
    .setting(
        Setting::bool("force", "Force", false)
            .help("Also takes the off hand's place when it holds something else (Offhand waits)."),
    )
    .setting(Setting::bool("auto_off", "Turn off when done", true))
    .setting(Setting::list("skip", "Leave items", &[]).of(crate::setting::Ids::Items).help("Item ids never moved."))
}
