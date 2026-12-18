//! Auto Sign: writes your text on every sign you place (the text of the last sign you wrote, or a
//! set text).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_sign";
pub const MODES: &[&str] = &["last", "text"];

pub fn info() -> Info {
    Info::new(ID, "Auto Sign", Category::World, "Writes text on signs you place, without the editor.")
        .setting(
            Setting::choice("mode", "Text", MODES, "last")
                .help("Last: the last sign you wrote. Text: the lines below."),
        )
        .setting(Setting::text("line1", "Line 1", "").shown_when("mode", &["text"]))
        .setting(Setting::text("line2", "Line 2", "").shown_when("mode", &["text"]))
        .setting(Setting::text("line3", "Line 3", "").shown_when("mode", &["text"]))
        .setting(Setting::text("line4", "Line 4", "").shown_when("mode", &["text"]))
}
