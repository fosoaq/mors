//! Potion Spoof: effects you don't have, given on this client (night vision to see, dolphin's
//! grace and slow falling to move as with them): effects, level.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "potion_spoof";
pub const EFFECTS: &[&str] = &[
    "night_vision",
    "haste",
    "jump_boost",
    "slow_falling",
    "dolphins_grace",
    "conduit_power",
    "water_breathing",
    "fire_resistance",
];

pub fn info() -> Info {
    Info::new(ID, "Potion Spoof", Category::Player, "Gives you effects on your side only.")
        .setting(Setting::multi("effects", "Effects", EFFECTS, &["night_vision"]))
        .setting(Setting::int("level", "Level", 1, 1, 5))
}
