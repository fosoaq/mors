//! Quiver: shoots your own tipped arrows straight up so they land on you and give you their
//! effects (effects, check effects, charge delay, only when the effect is missing). It turns
//! itself off when every wanted arrow is shot.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "quiver";

pub const EFFECTS: &[&str] = &[
    "strength",
    "speed",
    "fire_resistance",
    "regeneration",
    "jump_boost",
    "slow_falling",
    "invisibility",
    "night_vision",
    "water_breathing",
    "resistance",
    "instant_health",
];

pub fn info() -> Info {
    Info::new(ID, "Quiver", Category::Combat, "Shoots your own tipped arrows up so their effects land on you.")
        .setting(Setting::multi(
            "effects",
            "Effects",
            EFFECTS,
            &["strength", "speed", "fire_resistance", "regeneration"],
        ))
        .setting(Setting::bool("missing", "Only missing", true).help("Not an effect you already have."))
        .setting(Setting::int("charge", "Charge", 6, 3, 20).unit(" ticks").help("How long the bow is drawn."))
}

/// The effects an arrow's potion (`minecraft:long_swiftness`) gives.
pub fn effects_of(potion: &str) -> Vec<&'static str> {
    let p = potion.strip_prefix("minecraft:").unwrap_or(potion);
    let p = p.strip_prefix("long_").or_else(|| p.strip_prefix("strong_")).unwrap_or(p);
    match p {
        "swiftness" => vec!["speed"],
        "leaping" => vec!["jump_boost"],
        "healing" => vec!["instant_health"],
        "turtle_master" => vec!["resistance"],
        "strength" => vec!["strength"],
        "fire_resistance" => vec!["fire_resistance"],
        "regeneration" => vec!["regeneration"],
        "slow_falling" => vec!["slow_falling"],
        "invisibility" => vec!["invisibility"],
        "night_vision" => vec!["night_vision"],
        "water_breathing" => vec!["water_breathing"],
        _ => Vec::new(),
    }
}

/// Where Quiver is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    /// The bow drawn (the use button held); the hotbar slot held before, ticks so far.
    Drawing { before: usize, ticks: u32 },
    /// The button let go: the game releases the bow on its next tick.
    Releasing { before: usize },
    /// After a shot: ticks left before the next.
    Waiting(u32),
}

#[cfg(test)]
mod tests {
    #[test]
    fn potions() {
        assert_eq!(super::effects_of("minecraft:long_swiftness"), vec!["speed"]);
        assert_eq!(super::effects_of("minecraft:strong_strength"), vec!["strength"]);
        assert!(super::effects_of("minecraft:poison").is_empty());
    }
}
