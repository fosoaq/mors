//! Name Collector: every player name seen on a server's player list, written to a file per
//! server (`names/<server>.txt` in Mors' folder).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "name_collector";

pub fn info() -> Info {
    Info::new(ID, "Name Collector", Category::Server, "Writes down every player name a server's list shows.")
        .safe()
        .setting(Setting::bool("notify", "Notify new names", false))
}

/// A server's address as a file name.
pub fn file_name(address: &str) -> String {
    let clean: String =
        address.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    format!("{}.txt", if clean.is_empty() { "unknown" } else { &clean })
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_names_keep_only_plain_characters() {
        assert_eq!(super::file_name("play.horizon-smp.net:25565"), "play.horizon-smp.net_25565.txt");
        assert_eq!(super::file_name(""), "unknown.txt");
    }
}
