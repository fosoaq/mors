//! Packet Logger: every play packet in and out, written to `packets.log` in Mors' data folder
//! (incoming, outgoing, a filter).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "packet_logger";

pub fn info() -> Info {
    Info::new(ID, "Packet Logger", Category::Client, "Writes the packets the game sends and receives to packets.log.")
        .safe()
        .setting(Setting::bool("incoming", "Incoming", true))
        .setting(Setting::bool("outgoing", "Outgoing", true))
        .setting(
            Setting::list("only", "Only", &[])
                .of(crate::setting::Ids::Packets)
                .help("Packet names to keep (MovePlayerPos…); empty: all."),
        )
        .setting(
            Setting::list(
                "skip",
                "Leave out",
                &["KeepAlive", "MovePlayerPos", "MovePlayerPosRot", "MovePlayerRot", "ClientTickEnd"],
            )
            .of(crate::setting::Ids::Packets),
        )
}

/// The packet's name from its debug text (`SetTime(SetTime { .. })` → `SetTime`).
pub fn name(debug: &str) -> &str {
    debug.split(['(', ' ', '{']).next().unwrap_or(debug)
}

/// Whether a packet named `n` is logged.
pub fn kept(only: &[String], skip: &[String], n: &str) -> bool {
    (only.is_empty() || only.iter().any(|o| o.trim() == n)) && !skip.iter().any(|s| s.trim() == n)
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::name("SetTime(SetTime { a: 1 })"), "SetTime");
        assert_eq!(super::name("Pong"), "Pong");
        let skip = vec!["KeepAlive".to_string()];
        assert!(!super::kept(&[], &skip, "KeepAlive"));
        assert!(super::kept(&[], &skip, "SetTime"));
        assert!(!super::kept(&["Pong".to_string()], &skip, "SetTime"));
    }
}
