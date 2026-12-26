//! Title Screen: Mors' own main menu over the game's (`crate::title`). Off, the game's menu
//! shows, with Mors' buttons in its corner; the last of them switches between the two.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "title_screen";

/// What the game's own text is drawn in.
pub const GAME_FONTS: &[&str] = &["Mors", "Minecraft"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Title Screen",
        Category::Client,
        "Mors' own main menu, a black hole behind. Off: the game's menu, with Mors' buttons in its corner.",
    )
    .on()
    .safe()
    .setting(Setting::choice("typeface", "Font", crate::kit::FONT_NAMES, "Inter").help(
        "The letters of everything Mors adds: its menus, windows and HUD, and the game's own screens when Game font is Mors.",
    ))
    .setting(
        Setting::bool("screens", "Game screens", true)
            .help("Mors' panorama, buttons and font on the game's own screens."),
    )
    .setting(
        Setting::choice("game_font", "Game font", GAME_FONTS, "Mors")
            .help("Minecraft: the game's own screens, chat and text keep the game's font; Mors' own stay in Font.")
            .shown_when("screens", &["true"]),
    )
    .setting(Setting::bool("morse", "Morse sound", true).help("\"MORS\" in Morse code as the menu first opens."))
    .setting(
        Setting::bool("track", "Now playing", true)
            .help("The track playing in Spotify or Music (macOS), or any player (Linux)."),
    )
}
