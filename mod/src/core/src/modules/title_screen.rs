//! Title Screen: Mors' own main menu over the game's (`crate::title`).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "title_screen";

pub fn info() -> Info {
    Info::new(ID, "Title Screen", Category::Client, "Mors' own main menu: a black hole behind, the last server a click away.")
        .on()
        .safe()
        .setting(Setting::bool("morse", "Morse sound", true).help("\"MORS\" in Morse code as the menu first opens."))
        .setting(Setting::bool("track", "Now playing", true).help("The track playing in Spotify or Music (macOS), or any player (Linux)."))
}
