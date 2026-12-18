//! Backtrack: while a player you hit is near, what the server sends is held back a moment, so
//! they stay where they were a few ticks ago and your blows meet them there (range, delay in ms,
//! how long after a hit it works; chat, keep-alives and pings pass at once; a teleport or your
//! death lets everything through).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "backtrack";

pub fn info() -> Info {
    Info::new(ID, "Backtrack", Category::Combat, "Holds the server's packets back a moment while you fight.")
        .setting(Setting::float("range", "Range", 6.0, 1.0, 10.0, 0.5).unit(" m"))
        .setting(Setting::int("delay", "Delay", 120, 20, 1000).unit(" ms"))
        .setting(
            Setting::int("window", "After a hit", 1000, 100, 5000)
                .unit(" ms")
                .help("How long it keeps working after your last hit."),
        )
        .setting(Setting::bool("mobs", "Hostile mobs too", false))
}

/// The player last hit and when (ms).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub target: Option<(u32, u64)>,
}
