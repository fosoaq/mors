//! Auto Login: logs in on servers that ask for a password (AuthMe's `/login`). The password stays
//! in your profile file in plain text.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_login";

pub fn info() -> Info {
    Info::new(ID, "Auto Login", Category::Server, "Types /login with your password when you join.")
        .setting(Setting::text("password", "Password", ""))
        .setting(Setting::text("command", "Command", "/login"))
        .setting(Setting::int("delay", "Delay", 20, 0, 200).unit("ticks"))
        .setting(Setting::list("servers", "Servers", &[]).help(
            "Server addresses it logs in on (play.example.net or play.example.net:25566); none: it sends nothing.",
        ))
}

/// The host and port of an address, lowercased, the port 25565 when none is given.
fn host_port(address: &str) -> Option<(String, u16)> {
    let a = address.trim().trim_end_matches('.').to_lowercase();
    if a.is_empty() {
        return None;
    }
    match a.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => Some((h.trim_end_matches('.').to_owned(), p.parse().ok()?)),
        _ => Some((a, 25565)),
    }
}

/// Whether the password may go to `address`: only to a server listed exactly (host and port),
/// never to one that merely contains a listed name.
pub fn allowed(servers: &[String], address: &str) -> bool {
    let Some(here) = host_port(address) else { return false };
    servers.iter().filter_map(|s| host_port(s)).any(|s| s == here)
}

#[derive(Default)]
pub struct State {
    /// Ticks since joining (None: not in a world).
    pub joined: Option<u32>,
    pub done: bool,
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_listed_servers() {
        let list = vec!["play.example.net".to_string(), "mc.other.org:25570".to_string()];
        assert!(allowed(&list, "play.example.net"));
        assert!(allowed(&list, "Play.Example.net:25565"));
        assert!(allowed(&list, "mc.other.org:25570"));
        assert!(!allowed(&list, "mc.other.org"));
        assert!(!allowed(&list, "play.example.net.evil.com"));
        assert!(!allowed(&list, "evilplay.example.net"));
        assert!(!allowed(&[], "play.example.net"));
    }
}
