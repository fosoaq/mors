//! Packet Canceller: keeps chosen packets from going to the server (a list of packets).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "packet_canceller";

pub fn info() -> Info {
    Info::new(ID, "Packet Canceller", Category::Client, "Keeps the packets you name from being sent or received.")
        .setting(
            Setting::list("outgoing", "Outgoing", &[])
                .help("Packet names as Packet Logger shows them (Swing, PlayerCommand…)."),
        )
        .setting(
            Setting::list("incoming", "Incoming", &[])
                .help("Packets from the server the game never sees (SetHeldSlot, SetEntityMotion…)."),
        )
}
