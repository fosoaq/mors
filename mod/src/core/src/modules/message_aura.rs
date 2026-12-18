//! Message Aura: messages every player who comes near (message, ignore friends).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "message_aura";

pub fn info() -> Info {
    Info::new(ID, "Message Aura", Category::Server, "Sends a private message to each player who comes into view.")
        .setting(Setting::text("message", "Message", "Hello!"))
        .setting(Setting::text("command", "Command", "/msg").help("The server's private message command."))
        .setting(Setting::bool("friends", "Skip friends", true))
}

/// The line for `name`.
pub fn line(command: &str, name: &str, message: &str) -> String {
    format!("{} {name} {message}", command.trim())
}

#[derive(Default)]
pub struct State {
    pub greeted: Vec<String>,
}
