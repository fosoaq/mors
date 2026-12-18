//! Spammer: sends lines to chat (messages, delay, random order, anti-spam suffix).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "spammer";

pub fn info() -> Info {
    Info::new(ID, "Spammer", Category::Client, "Sends your lines to chat, one every so often.")
        .setting(Setting::list("lines", "Lines", &["Mors on top"]))
        .setting(Setting::int("delay", "Every", 30, 1, 600).unit(" s"))
        .setting(Setting::bool("random", "Random order", false))
        .setting(
            Setting::bool("suffix", "Random suffix", false)
                .help("Adds a few random letters (servers drop repeated lines)."),
        )
}

/// Which line goes next, and the next counter.
pub fn next(count: usize, n: u64, random: bool, seed: u64) -> usize {
    if count == 0 {
        return 0;
    }
    if random {
        (seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) as usize % count
    } else {
        n as usize % count
    }
}
