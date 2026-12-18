//! Offhand: keeps an item in the off hand (crystal, golden apple, totem, shield…; golden apple
//! while holding a sword; totem below a health, on an elytra, falling) — the totem half is Auto
//! Totem's, which comes first.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "offhand";
pub const ITEMS: &[&str] =
    &["golden_apple", "end_crystal", "shield", "firework_rocket", "totem_of_undying", "experience_bottle"];

pub fn info() -> Info {
    Info::new(ID, "Offhand", Category::Combat, "Keeps the item you choose in your off hand.")
        .setting(Setting::choice("item", "Item", ITEMS, "golden_apple"))
        .setting(
            Setting::bool("sword_gap", "Apple with a sword", false)
                .help("Golden apples whenever a sword is held, whatever the item."),
        )
        .setting(Setting::bool("hotbar", "From the hotbar", false).help("Also takes it from the hotbar."))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks"))
}

/// The item wanted in the off hand now.
pub fn wanted(item: &str, sword_gap: bool, holding_sword: bool) -> String {
    let short = if sword_gap && holding_sword { "golden_apple" } else { item };
    format!("minecraft:{short}")
}

/// Whether a stack of `have` already serves (an enchanted golden apple serves for a golden one).
pub fn serves(have: &str, want: &str) -> bool {
    have == want || (want == "minecraft:golden_apple" && have == "minecraft:enchanted_golden_apple")
}

#[cfg(test)]
mod tests {
    #[test]
    fn wanted_items() {
        assert_eq!(super::wanted("end_crystal", true, true), "minecraft:golden_apple");
        assert_eq!(super::wanted("end_crystal", true, false), "minecraft:end_crystal");
        assert!(super::serves("minecraft:enchanted_golden_apple", "minecraft:golden_apple"));
        assert!(!super::serves("minecraft:shield", "minecraft:golden_apple"));
    }
}
