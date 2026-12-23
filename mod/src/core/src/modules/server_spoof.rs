//! Server Spoof: the brand the server is told (vanilla at first) and outgoing plugin channels
//! dropped (spoof brand, brand, block channels and their keywords; the resource pack spoof is
//! Mors' Packet Canceller's job). On a Horizon server the rest of the handshake is not a setting: the
//! game's own build name is the latest official Horizon build's (`.github/official-build.txt`), always.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "server_spoof";

pub fn info() -> Info {
    Info::new(ID, "Server Spoof", Category::Server, "Tells the server a client brand of your choice. A Horizon server is always told the official Horizon build's name.")
        .setting(
            Setting::text("brand", "Brand", "vanilla")
                .help("Sent when joining a server; takes effect on the next join. Official Horizon sends vanilla: keep it on Horizon servers."),
        )
        .setting(
            Setting::bool("block_channels", "Block channels", true)
                .help("Plugin messages on a listed channel never go."),
        )
        .setting(
            Setting::list("channels", "Channels", &["fabric", "minecraft:register"])
                .help("Keywords: a channel containing one is blocked."),
        )
}

/// Whether a channel is blocked by one of the keywords.
pub fn blocked(keywords: &[String], channel: &str) -> bool {
    keywords.iter().map(|k| k.trim()).any(|k| !k.is_empty() && channel.contains(k))
}

#[cfg(test)]
mod tests {
    #[test]
    fn keywords_match_inside_channels() {
        let k = vec!["fabric".to_string(), " ".to_string()];
        assert!(super::blocked(&k, "fabric:registry/sync"));
        assert!(!super::blocked(&k, "minecraft:brand"));
    }
}
