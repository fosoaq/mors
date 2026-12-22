//! Name Protect: your name (and your friends', if asked) replaced wherever the client shows it:
//! chat, the player list, name tags, Mors' Nametags (the replacement, friends with their own
//! replacement, more names, each with its own alias as `name=alias`, everyone on the server).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "name_protect";

pub fn info() -> Info {
    Info::new(ID, "Name Protect", Category::Render, "Hides your name in chat, the player list and name tags.")
        .setting(Setting::text("name", "Name", "Me").help("Shown in place of your name."))
        .setting(Setting::bool("friends", "Friends too", false))
        .setting(Setting::text("friend_name", "Friend name", "Friend").shown_when("friends", &["on"]))
        .setting(Setting::list("others", "Other names", &[]).help("A name, or name=alias."))
        .setting(Setting::bool("everyone", "Everyone", false).help("Every name in the player list."))
        .setting(Setting::text("everyone_name", "Everyone's name", "Player").shown_when("everyone", &["on"]))
}

/// The most player list names Everyone hides.
pub const MAX_EVERYONE: usize = 500;

/// The pairs of `others` entries (`name` alone takes `fallback`), then of `everyone` with
/// `everyone_alias`; added after the own name's and the friends'.
pub fn more(
    pairs: &mut Vec<(String, String)>,
    others: &[String],
    fallback: &str,
    everyone: &[String],
    everyone_alias: &str,
) {
    let mut add = |n: &str, a: &str| {
        let n = n.trim();
        if n.len() >= 2 && !pairs.iter().any(|(m, _)| m == n) {
            pairs.push((n.to_string(), a.trim().to_string()));
        }
    };
    for o in others {
        match o.split_once('=') {
            Some((n, a)) => add(n, a),
            None => add(o, fallback),
        }
    }
    // A server lists as many names as it likes: a bounded number, and no very short ones.
    for e in everyone.iter().filter(|e| e.trim().len() >= 3).take(MAX_EVERYONE) {
        add(e, everyone_alias);
    }
    pairs.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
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
    out.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
    out
}

/// `text` with the names replaced, if any was in it.
pub fn replace(text: &str, pairs: &[(String, String)]) -> Option<String> {
    if !pairs.iter().any(|(n, _)| text.contains(n.as_str())) {
        return None;
    }
    // One pass over the text, the longest name first at each place (pairs come longest first);
    // an alias is never looked at again, so one can't grow into another.
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        match pairs.iter().find(|(n, _)| rest.starts_with(n.as_str())) {
            Some((n, a)) => {
                out.push_str(a);
                rest = &rest[n.len()..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    Some(out)
}

/// What Name Protect knows of the game: the player's own name.
#[derive(Default)]
pub struct State {
    pub own: String,
    /// The names in the server's player list (for Everyone).
    pub listed: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_stay() {
        // An alias holding another name is left as it is.
        let p = vec![("Steve".to_string(), "Alex Alex".to_string()), ("Alex".to_string(), "Steve".to_string())];
        assert_eq!(replace("Steve and Alex", &p).as_deref(), Some("Alex Alex and Steve"));
    }

    #[test]
    fn more_names() {
        let mut p = pairs("Me", "You", &[], "F");
        more(
            &mut p,
            &["Steve=S".to_string(), "Alex".to_string()],
            "Hidden",
            &["Me".to_string(), "Herobrine".to_string()],
            "P",
        );
        assert!(p.contains(&("Steve".to_string(), "S".to_string())));
        assert!(p.contains(&("Alex".to_string(), "Hidden".to_string())));
        assert!(p.contains(&("Herobrine".to_string(), "P".to_string())));
        assert_eq!(p.iter().filter(|(n, _)| n == "Me").count(), 1);
    }

    #[test]
    fn replaces() {
        let p = pairs("Steve", "Me", &["Alex".into()], "Friend");
        assert_eq!(replace("<Steve> hi Alex", &p).as_deref(), Some("<Me> hi Friend"));
        assert_eq!(replace("nobody", &p), None);
        assert!(pairs("", "Me", &[], "F").is_empty());
    }
}
