//! Title Screen: Mors' own main menu over the game's (`crate::title`). Off, the game's menu
//! shows, with Mors' buttons in its corner; the last of them switches between the two.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "title_screen";

pub fn info() -> Info {
    Info::new(
        ID,
        "Title Screen",
        Category::Client,
        "Mors' own main menu, a black hole behind. Off: the game's menu, with Mors' buttons in its corner.",
    )
    .on()
    .safe()
    .setting(
        Setting::choice("typeface", "Font", crate::kit::FONT_NAMES, "Inter")
            .help("The letters of Mors' menus, the HUD and the game's own screens."),
    )
    .setting(
        Setting::bool("screens", "Game screens", true)
            .help("Mors' panorama, buttons and font on the game's own screens."),
    )
    .setting(Setting::bool("morse", "Morse sound", true).help("\"MORS\" in Morse code as the menu first opens."))
    .setting(
        Setting::bool("track", "Now playing", true)
            .help("The track playing in Spotify or Music (macOS), or any player (Linux)."),
    )
}
