//! No Status Effects: chosen effects taken off on this client, so they don't slow or lift you
//! here (blocked effects). Blindness and the like are Anti Blind's.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_status_effects";
pub const EFFECTS: &[&str] = &[
    "slowness",
    "mining_fatigue",
    "levitation",
    "slow_falling",
    "jump_boost",
    "weakness",
    "glowing",
    "poison",
    "wither",
    "hunger",
    "darkness",
];

pub fn info() -> Info {
    Info::new(ID, "No Status Effects", Category::Player, "Takes the effects you choose off on your side.").setting(
        Setting::multi("effects", "Effects", EFFECTS, &["slowness", "mining_fatigue", "levitation", "darkness"]),
    )
}

/// The attribute an effect changes through its own modifier (`minecraft:effect.<id>`), if it does.
pub fn attribute(effect: &str) -> Option<&'static str> {
    match effect {
        "slowness" => Some("minecraft:movement_speed"),
        "mining_fatigue" => Some("minecraft:block_break_speed"),
        "weakness" => Some("minecraft:attack_damage"),
        "jump_boost" => Some("minecraft:safe_fall_distance"),
        _ => None,
    }
}
