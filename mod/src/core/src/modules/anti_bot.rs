//! Anti Bot: players that are not really players (a server's NPCs, an anticheat's bots) are left
//! alone by Kill Aura, Trigger Bot and the ESPs (not on the player list, a duplicate of a listed
//! name, no game mode).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_bot";

pub fn info() -> Info {
    Info::new(ID, "Anti Bot", Category::Combat, "Ignores fake players (bots and NPCs).")
        .setting(Setting::bool("tab", "Not on the player list", true))
        .setting(
            Setting::bool("name", "Odd names", true)
                .help("Names a real account cannot have (spaces, colour codes, too long)."),
        )
}

/// Whether a player entity is a bot by these checks.
pub fn bot(listed: bool, name: Option<&str>, check_tab: bool, check_name: bool) -> bool {
    if check_tab && !listed {
        return true;
    }
    if check_name && let Some(n) = name {
        let fine = (1..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        return !fine;
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn bots() {
        assert!(super::bot(false, Some("Steve"), true, true));
        assert!(!super::bot(true, Some("Steve"), true, true));
        assert!(super::bot(true, Some("§cShop"), true, true));
        assert!(super::bot(true, Some("Shop keeper"), false, true));
        assert!(!super::bot(false, Some("Steve"), false, true));
    }
}
