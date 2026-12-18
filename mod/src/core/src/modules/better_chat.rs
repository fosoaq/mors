//! Better Chat: timestamps, repeated lines dropped, a longer history, lines with words you name
//! hidden, a prefix and suffix on what you send and a guard against sending your coordinates
//! (timestamps, show seconds, anti spam depth, filter, longer history, extra lines, prefix,
//! suffix, coords protection).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "better_chat";

pub fn info() -> Info {
    Info::new(ID, "Better Chat", Category::Client, "Timestamps, no repeated lines, a longer history and more.")
        .safe()
        .setting(Setting::bool("timestamps", "Timestamps", true))
        .setting(Setting::bool("seconds", "Seconds", false).shown_when("timestamps", &["on"]))
        .setting(
            Setting::bool("anti_spam", "Anti spam", true)
                .help("A line equal to one of the last few is not shown again."),
        )
        .setting(Setting::int("depth", "Depth", 4, 1, 20).shown_when("anti_spam", &["on"]))
        .setting(Setting::bool("longer", "Longer history", true))
        .setting(Setting::int("lines", "History lines", 1000, 100, 10000).step(100.0).shown_when("longer", &["on"]))
        .setting(Setting::list("filter", "Filter", &[]).help("Lines holding any of these words are hidden."))
        .setting(Setting::text("prefix", "Prefix", "").help("Put before what you send (not commands)."))
        .setting(Setting::text("suffix", "Suffix", "").help("Put after what you send (not commands)."))
        .setting(
            Setting::bool("coords", "Coords protection", true)
                .help("Refuses to send a chat line holding your coordinates (commands pass)."),
        )
}

/// The time put before a line: `[12:05]` or `[12:05:09]`.
pub fn stamp(h: u32, m: u32, s: u32, seconds: bool) -> String {
    if seconds { format!("[{h:02}:{m:02}:{s:02}] ") } else { format!("[{h:02}:{m:02}] ") }
}

/// Whether `text` holds a word of `filter` (any case).
pub fn filtered(filter: &[String], text: &str) -> bool {
    let low = text.to_lowercase();
    filter.iter().map(|w| w.trim().to_lowercase()).any(|w| !w.is_empty() && low.contains(&w))
}

/// What goes out for a line typed: the prefix and suffix around it (a server command stays as typed).
pub fn outgoing(text: &str, prefix: &str, suffix: &str) -> String {
    if text.starts_with('/') { text.to_owned() } else { format!("{prefix}{text}{suffix}") }
}

/// Whether `text` gives the block position `at`: two of its three numbers, as whole words.
pub fn gives_coords(text: &str, at: [i32; 3]) -> bool {
    let numbers: Vec<i64> =
        text.split(|c: char| !(c.is_ascii_digit() || c == '-')).filter_map(|w| w.parse().ok()).collect();
    let near = |n: i64, c: i32| (n - i64::from(c)).abs() <= 1;
    let x = numbers.iter().any(|&n| near(n, at[0]) && at[0].abs() > 16);
    let z = numbers.iter().any(|&n| near(n, at[2]) && at[2].abs() > 16);
    x && z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_filters_and_outgoing_lines() {
        assert_eq!(stamp(9, 5, 3, false), "[09:05] ");
        assert_eq!(stamp(23, 59, 7, true), "[23:59:07] ");
        let f = vec!["Discord.gg".to_owned(), " ".to_owned()];
        assert!(filtered(&f, "join discord.gg/x"));
        assert!(!filtered(&f, "hello there"));
        assert_eq!(outgoing("hi", "> ", " :)"), "> hi :)");
        assert_eq!(outgoing("/spawn", "> ", " :)"), "/spawn");
    }

    #[test]
    fn coordinates_are_seen_by_x_and_z() {
        assert!(gives_coords("base at 1200 64 -3400", [1200, 64, -3401]));
        assert!(gives_coords("1200, -3400", [1200, 70, -3400]));
        assert!(!gives_coords("1200 only", [1200, 64, -3400]));
        // Near spawn every small number would match: not counted.
        assert!(!gives_coords("3 5", [3, 64, 5]));
    }
}
