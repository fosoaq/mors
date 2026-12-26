//! Fast Use: uses and places with less of the game's 4-tick wait while the use key is held
//! (cooldown, all or some items).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "fast_use";

pub fn info() -> Info {
    Info::new(ID, "Fast Use", Category::Player, "Places blocks and uses items faster while you hold the use key.")
        .setting(Setting::int("cooldown", "Cooldown", 0, 0, 3).unit("ticks").help("The game waits 4."))
        .setting(
            Setting::list("items", "Only items", &[])
                .of(crate::setting::Ids::Items)
                .help("Item ids (minecraft:obsidian…); empty: every item."),
        )
}

/// Whether Fast Use speeds up the held item (`items` empty = all; ids with or without `minecraft:`).
pub fn applies(items: &[String], held: Option<&str>) -> bool {
    if items.is_empty() {
        return true;
    }
    let Some(held) = held else { return false };
    let short = held.strip_prefix("minecraft:").unwrap_or(held);
    items.iter().any(|i| {
        let i = i.trim();
        i == held || i.strip_prefix("minecraft:").unwrap_or(i) == short
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn items() {
        assert!(super::applies(&[], None));
        let only = vec!["obsidian".to_string()];
        assert!(super::applies(&only, Some("minecraft:obsidian")));
        assert!(!super::applies(&only, Some("minecraft:stone")));
        assert!(!super::applies(&only, None));
    }
}
