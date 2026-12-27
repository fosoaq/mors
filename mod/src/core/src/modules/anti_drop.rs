//! Anti Drop: the items you name can't be dropped, neither with the drop key nor thrown out of an
//! inventory screen (items list, override bind).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_drop";

pub fn info() -> Info {
    Info::new(ID, "Anti Drop", Category::Player, "Keeps the items you name from being dropped.")
        .setting(
            Setting::list(
                "items",
                "Items",
                &["totem_of_undying", "netherite_sword", "elytra", "enchanted_golden_apple"],
            )
            .of(crate::setting::Ids::Items)
            .help("Item ids (diamond_sword, minecraft:elytra…)."),
        )
        .setting(Setting::bool("all", "Every item", false).help("Nothing drops at all."))
        .setting(Setting::bool("sneak_bypass", "Sneak to drop", true).help("Holding sneak drops anyway."))
}

/// Whether `item` (`minecraft:elytra`) is kept by the list (or `all`).
pub fn keeps(all: bool, list: &[String], item: &str) -> bool {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    all || list.iter().map(|l| l.trim()).any(|l| !l.is_empty() && l.strip_prefix("minecraft:").unwrap_or(l) == short)
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps() {
        let l = vec!["elytra".to_string(), "minecraft:totem_of_undying".to_string()];
        assert!(super::keeps(false, &l, "minecraft:elytra"));
        assert!(super::keeps(false, &l, "minecraft:totem_of_undying"));
        assert!(!super::keeps(false, &l, "minecraft:dirt"));
        assert!(super::keeps(true, &[], "minecraft:dirt"));
    }
}
