//! Title screen: Mors' own main menu over the game's (`crate::title`).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "title_screen";

pub fn info() -> Info {
    Info::new(ID, "Title Screen", Category::Client, "Mors' own main menu.")
        .on()
        .safe()
        .setting(Setting::bool("sounds", "Click sounds", true))
        .setting(Setting::bool("panels", "Side panels", true).help("Your name, the version and the modules that are on."))
}
