//! Skin Changer: players drawn in one of the game's nine default skins, you, the others or
//! everyone (a skin the server never sent; only this client sees it). A skin file of your own is
//! not loaded here: the default skins are already in the atlas, so the swap costs nothing.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "skin_changer";

const SKINS: [&str; 9] = ["Steve", "Alex", "Ari", "Efe", "Kai", "Makena", "Noor", "Sunny", "Zuri"];

pub fn info() -> Info {
    Info::new(ID, "Skin Changer", Category::Render, "Draws players in a default skin of your choice (only you see it).")
        .setting(Setting::choice("who", "Whose", &["You", "Others", "Everyone"], "You"))
        .setting(Setting::choice("skin", "Skin", &SKINS, "Steve"))
        .setting(Setting::choice("model", "Arms", &["Wide", "Slim"], "Wide"))
}

/// The skin (an atlas key) and whether it is slim, for the player; `None` leaves theirs.
pub fn skin(r: &Registry, ours: bool) -> Option<(String, bool)> {
    if !r.is_on(ID) || r.panicked() {
        return None;
    }
    let wanted = match r.choice(ID, "who") {
        "You" => ours,
        "Others" => !ours,
        _ => true,
    };
    wanted.then(|| {
        let slim = r.choice(ID, "model") == "Slim";
        (format!("entity/player/{}/{}", if slim { "slim" } else { "wide" }, r.choice(ID, "skin").to_lowercase()), slim)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_skin_names_are_the_games() {
        // The nine names the game's `default_skin` picks from.
        for s in SKINS {
            assert!(
                ["alex", "ari", "efe", "kai", "makena", "noor", "steve", "sunny", "zuri"]
                    .contains(&s.to_lowercase().as_str())
            );
        }
    }
}
