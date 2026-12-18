//! Ping Spoof: the server's keep-alives and pings are answered late, so it sees a higher ping
//! (delay; real incoming/outgoing lag is Fake Lag's and Blink's job here).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "ping_spoof";

pub fn info() -> Info {
    Info::new(ID, "Ping Spoof", Category::Server, "Makes your ping look higher to the server.").setting(
        Setting::int("delay", "Delay", 250, 0, 5000)
            .unit(" ms")
            .help("Added to every keep-alive and ping answer. Over ~15 s the server disconnects you."),
    )
}
