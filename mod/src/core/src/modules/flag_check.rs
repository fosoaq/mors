//! Flag Check: tells you when the server pulls you back (a setback, the usual sign an anticheat
//! flagged a move) and how often (chat message, notification, after joining).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "flag_check";

pub fn info() -> Info {
    Info::new(ID, "Flag Check", Category::Server, "Tells you when the server pulls you back.")
        .safe()
        .setting(Setting::bool("chat", "Chat message", true))
        .setting(Setting::bool("notification", "Notification", false))
        .setting(
            Setting::int("after", "After joining", 40, 0, 400)
                .unit("ticks")
                .help("Teleports this soon after joining or after a command you send are not flags."),
        )
}

#[derive(Default)]
pub struct State {
    /// Ticks in the world since joining (or since the player's last command).
    pub ticks: u32,
    /// Setbacks counted in this world.
    pub flags: u32,
}

/// The line for setback number `n`, `distance` blocks from where the client was.
pub fn line(n: u32, distance: f64) -> String {
    crate::lang::trf("Setback #{n} ({d} blocks)", &[("n", &n.to_string()), ("d", &format!("{distance:.1}"))])
}
