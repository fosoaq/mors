//! Auto Brewer: an open brewing stand brews the chosen potion over and over from your inventory:
//! the finished bottles taken out, water bottles put in, blaze powder as fuel, then each
//! ingredient in turn once the last is used up (the potion, longer or stronger, splash and
//! lingering, off when out of items, close when done).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_brewer";

/// The potions and what follows the nether wart (an awkward potion) for each; weakness starts
/// from water.
pub const POTIONS: &[(&str, &[&str])] = &[
    ("strength", &["nether_wart", "blaze_powder"]),
    ("swiftness", &["nether_wart", "sugar"]),
    ("fire_resistance", &["nether_wart", "magma_cream"]),
    ("healing", &["nether_wart", "glistering_melon_slice"]),
    ("regeneration", &["nether_wart", "ghast_tear"]),
    ("night_vision", &["nether_wart", "golden_carrot"]),
    ("invisibility", &["nether_wart", "golden_carrot", "fermented_spider_eye"]),
    ("water_breathing", &["nether_wart", "pufferfish"]),
    ("leaping", &["nether_wart", "rabbit_foot"]),
    ("slow_falling", &["nether_wart", "phantom_membrane"]),
    ("turtle_master", &["nether_wart", "turtle_helmet"]),
    ("poison", &["nether_wart", "spider_eye"]),
    ("harming", &["nether_wart", "spider_eye", "fermented_spider_eye"]),
    ("slowness", &["nether_wart", "sugar", "fermented_spider_eye"]),
    ("weakness", &["fermented_spider_eye"]),
    ("wind_charged", &["nether_wart", "breeze_rod"]),
    ("weaving", &["nether_wart", "cobweb"]),
    ("oozing", &["nether_wart", "slime_block"]),
    ("infested", &["nether_wart", "stone"]),
];

/// The potions' names, as the choice lists them (the same order as `POTIONS`).
pub const NAMES: &[&str] = &[
    "strength",
    "swiftness",
    "fire_resistance",
    "healing",
    "regeneration",
    "night_vision",
    "invisibility",
    "water_breathing",
    "leaping",
    "slow_falling",
    "turtle_master",
    "poison",
    "harming",
    "slowness",
    "weakness",
    "wind_charged",
    "weaving",
    "oozing",
    "infested",
];

pub fn info() -> Info {
    Info::new(ID, "Auto Brewer", Category::World, "Brews the potion you choose in the stand you open.")
        .setting(Setting::choice("potion", "Potion", NAMES, "strength"))
        .setting(
            Setting::choice("modifier", "Modifier", &["none", "longer", "stronger"], "none")
                .help("Redstone or glowstone after the potion."),
        )
        .setting(
            Setting::choice("form", "Form", &["drink", "splash", "lingering"], "drink")
                .help("Gunpowder, then dragon's breath for lingering."),
        )
        .setting(Setting::bool("off", "Off when out of items", true))
        .setting(Setting::bool("close", "Close when out of items", false))
}

/// Every ingredient in order for `potion` with `modifier` (none, longer, stronger) and `form`
/// (drink, splash, lingering).
pub fn ingredients(potion: &str, modifier: &str, form: &str) -> Vec<&'static str> {
    let mut v = POTIONS.iter().find(|p| p.0 == potion).map_or_else(Vec::new, |p| p.1.to_vec());
    match modifier {
        "longer" => v.push("redstone"),
        "stronger" => v.push("glowstone_dust"),
        _ => {}
    }
    if form != "drink" {
        v.push("gunpowder");
    }
    if form == "lingering" {
        v.push("dragon_breath");
    }
    v
}

/// Where Auto Brewer is with the open stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// The stand's bottles shift-clicked out.
    #[default]
    Take,
    /// Water bottles put in.
    Fill,
    /// The ingredient with this index next, once the stand's ingredient slot is empty.
    Add(usize),
}

#[cfg(test)]
mod tests {
    #[test]
    fn recipes() {
        assert!(super::NAMES.iter().zip(super::POTIONS).all(|(n, p)| *n == p.0));
        assert_eq!(
            super::ingredients("strength", "longer", "splash"),
            ["nether_wart", "blaze_powder", "redstone", "gunpowder"]
        );
        assert_eq!(
            super::ingredients("weakness", "none", "lingering"),
            ["fermented_spider_eye", "gunpowder", "dragon_breath"]
        );
    }
}
