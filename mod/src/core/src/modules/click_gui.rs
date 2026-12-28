//! Click GUI: the menu itself (`crate::gui`) is opened by this module's bind; it is never "on".

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "click_gui";

pub fn info() -> Info {
    Info::new(ID, "Click GUI", Category::Client, "The menu: every module and its settings. Right Shift opens it.")
        .safe()
        .bind("rshift")
        .setting(
            Setting::int("size", "Size", 100, 70, 150)
                .step(5.0)
                .unit("%")
                .on_release()
                .help("How large the menu, the HUD editor and the other Mors screens are drawn."),
        )
        .setting(
            Setting::choice("language", "Language", &crate::lang::CHOICES, "Auto")
                .help("The words of the menu and the other Mors screens. Auto follows the game's language."),
        )
}
