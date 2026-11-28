//! Auto Login: logs in on servers that ask for a password (AuthMe's `/login`). The password stays
//! in your profile file in plain text.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "auto_login";

pub fn info() -> Info {
    Info::new(ID, "Auto Login", Category::Server, "Types /login with your password when you join.")
        .setting(Setting::text("password", "Password", ""))
        .setting(Setting::text("command", "Command", "/login"))
        .setting(Setting::int("delay", "Delay", 20, 0, 200).unit("ticks"))
        .setting(Setting::text("servers", "Only on", "").help("Part of the server address; empty: every server."))
}

#[derive(Default)]
pub struct State {
    /// Ticks since joining (None: not in a world).
    pub joined: Option<u32>,
    pub done: bool,
}
