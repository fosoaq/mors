//! Better Tab: the player list as numbers (ping in milliseconds, coloured); more rows and friends
//! highlighted wait for a hook.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "better_tab";

pub fn info() -> Info {
    Info::new(ID, "Better Tab", Category::Client, "Shows each player's ping as a number in the player list.")
        .safe()
        .setting(Setting::bool("ping", "Ping numbers", true))
}

/// The ping's text and colour (ARGB): green to red.
pub fn ping(ms: i32) -> (String, u32) {
    let color = match ms {
        i32::MIN..=-1 => 0xff8a8a8a,
        0..=80 => 0xff5dff8a,
        81..=150 => 0xffd8e04a,
        151..=300 => 0xffffa040,
        _ => 0xffff5d5d,
    };
    let text = if ms < 0 { "?".to_owned() } else { format!("{ms}ms") };
    (text, color)
}

#[cfg(test)]
mod tests {
    #[test]
    fn colours() {
        assert_eq!(super::ping(40).0, "40ms");
        assert_eq!(super::ping(40).1, 0xff5dff8a);
        assert_eq!(super::ping(500).1, 0xffff5d5d);
        assert_eq!(super::ping(-1).0, "?");
    }
}
