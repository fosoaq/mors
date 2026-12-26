//! Item Highlight: the items you list get a coloured shade over their icon wherever items are
//! drawn: the hotbar, inventories, containers (items, color).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "item_highlight";

pub fn info() -> Info {
    Info::new(ID, "Item Highlight", Category::Render, "Shades the items you list in inventories and the hotbar.")
        .setting(
            Setting::list("items", "Items", &["totem_of_undying", "enchanted_golden_apple", "end_crystal"])
                .of(crate::setting::Ids::Items),
        )
        .setting(Setting::color("color", "Color", 0x22DD_5566))
}

/// Whether item id `item` (with or without `minecraft:`) is in the list.
pub fn listed(list: &[String], item: &str) -> bool {
    let short = |s: &str| s.trim().trim_start_matches("minecraft:").to_ascii_lowercase();
    let item = short(item);
    list.iter().any(|l| short(l) == item)
}

#[cfg(test)]
mod tests {
    #[test]
    fn listed_with_or_without_namespace() {
        let list = vec!["minecraft:totem_of_undying".to_string(), "end_crystal".to_string()];
        assert!(super::listed(&list, "totem_of_undying"));
        assert!(super::listed(&list, "minecraft:end_crystal"));
        assert!(!super::listed(&list, "minecraft:stick"));
    }
}
