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

/// Whether `text` (a chat line as the client got it, in its debug form) holds a line Spammer sends:
/// its own repeats are what it is for, so Better Chat's anti spam leaves them in the chat.
pub fn is_own_line(lines: &[String], text: &str) -> bool {
    lines.iter().map(|l| l.trim()).any(|l| !l.is_empty() && text.contains(l))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_it_sends_comes_back_as_its_own_and_other_talk_does_not() {
        let lines = vec!["Mors on top".to_owned(), "  ".to_owned()];
        assert!(is_own_line(&lines, "Literal(\"<Me> Mors on top\")"));
        assert!(!is_own_line(&lines, "Literal(\"<Other> hello\")"));
        assert!(!is_own_line(&[], "anything"));
    }
}
