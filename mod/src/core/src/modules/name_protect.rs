//! Name Protect: your name (and your friends', if asked) replaced wherever the client shows it:
//! chat, the player list, name tags, Mors' Nametags (the replacement, friends with their own
//! replacement).

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "name_protect";

pub fn info() -> Info {
    Info::new(ID, "Name Protect", Category::Render, "Hides your name in chat, the player list and name tags.")
        .setting(Setting::text("name", "Name", "Me").help("Shown in place of your name."))
        .setting(Setting::bool("friends", "Friends too", false))
        .setting(Setting::text("friend_name", "Friend name", "Friend").shown_when("friends", &["on"]))
}

/// The names to hide and what replaces each, longest first (so a name inside another goes last).
pub fn pairs(own: &str, alias: &str, friends: &[String], friend_alias: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    if own.len() >= 2 {
        out.push((own.to_string(), alias.to_string()));
    }
    for f in friends {
        if f.len() >= 2 && f != own {
            out.push((f.clone(), friend_alias.to_string()));
        }
    }
    out.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    out
}

/// `text` with the names replaced, if any was in it.
pub fn replace(text: &str, pairs: &[(String, String)]) -> Option<String> {
    if !pairs.iter().any(|(n, _)| text.contains(n.as_str())) {
        return None;
    }
    let mut s = text.to_string();
    for (n, a) in pairs {
        s = s.replace(n.as_str(), a);
    }
    Some(s)
}

/// What Name Protect knows of the game: the player's own name.
#[derive(Default)]
pub struct State {
    pub own: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces() {
        let p = pairs("Steve", "Me", &["Alex".into()], "Friend");
        assert_eq!(replace("<Steve> hi Alex", &p).as_deref(), Some("<Me> hi Friend"));
        assert_eq!(replace("nobody", &p), None);
        assert!(pairs("", "Me", &[], "F").is_empty());
    }
}
