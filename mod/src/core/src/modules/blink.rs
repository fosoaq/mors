//! Blink: holds back your movement; others see you where you were until it ends (then you move
//! there at once). Pulse delay (let go every so often), a limit on held packets, cancel instead
//! of send.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "blink";
pub const ENDS: &[&str] = &["send", "cancel"];

pub fn info() -> Info {
    Info::new(ID, "Blink", Category::Movement, "Holds your movement back from the server until it is turned off.")
        .setting(
            Setting::choice("end", "On turning off", ENDS, "send")
                .help("Send: the moves go out. Cancel: they are dropped (you go back)."),
        )
        .setting(
            Setting::int("pulse", "Pulse every", 0, 0, 200)
                .unit("ticks")
                .help("Lets the held moves go every so often (0: never)."),
        )
        .setting(
            Setting::int("limit", "Hold at most", 400, 20, 2000)
                .unit("packets")
                .help("Lets them go once this many are held."),
        )
}
