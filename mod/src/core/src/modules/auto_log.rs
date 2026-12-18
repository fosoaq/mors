//! Auto Log: leaves the server when in danger (health, players in render distance, after a totem
//! pop, turn Auto Reconnect off, only trusted friends near).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_log";

pub fn info() -> Info {
    Info::new(ID, "Auto Log", Category::Combat, "Disconnects you when your health is low or a stranger comes near.")
        .setting(Setting::int("health", "Below health", 6, 0, 19).help("Half hearts; 0 never."))
        .setting(Setting::bool("players", "On a player in sight", false).help("Any player who is not a friend."))
        .setting(Setting::bool("no_reconnect", "Turn Auto Reconnect off", true))
        .setting(Setting::bool("once", "Turn off after", true))
}
