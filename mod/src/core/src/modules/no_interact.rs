//! No Interact: right clicks on chosen blocks and mobs, and hits on chosen mobs, never reach the
//! server (block interact, entity hit, entity interact, friends, babies, nametagged).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_interact";

pub fn info() -> Info {
    Info::new(ID, "No Interact", Category::Player, "Keeps you from using the blocks and mobs you name.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["minecraft:anvil", "minecraft:chipped_anvil", "minecraft:damaged_anvil"],
            )
            .of(crate::setting::Ids::Blocks)
            .help("Right clicks on these blocks are dropped."),
        )
        .setting(
            Setting::list("mobs", "Mobs", &["minecraft:villager"])
                .of(crate::setting::Ids::Mobs)
                .help("Right clicks on these mobs are dropped."),
        )
        .setting(Setting::bool("hit_friends", "No hitting friends", true))
        .setting(Setting::bool("hit_babies", "No hitting babies", false))
        .setting(Setting::bool("hit_named", "No hitting named mobs", false))
}

/// Whether `id` is in `list` (with or without its `minecraft:`).
pub fn listed(list: &[String], id: &str) -> bool {
    let short = id.strip_prefix("minecraft:").unwrap_or(id);
    list.iter().map(|n| n.trim()).any(|n| n == id || n == short)
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_match_with_or_without_the_namespace() {
        let l = vec!["villager".to_owned(), "minecraft:anvil".to_owned()];
        assert!(super::listed(&l, "minecraft:villager"));
        assert!(super::listed(&l, "minecraft:anvil"));
        assert!(!super::listed(&l, "minecraft:cow"));
    }
}
